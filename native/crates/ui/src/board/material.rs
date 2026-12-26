//! Pure material balance / captured-piece model matching `getMaterialDiff` in
//! `src/utils/chess.ts` and `ShowMaterial.tsx` (`diff` / `all` / `none`).

use chess_core::{Board, Color, GamePosition, Role};

/// Standard starting counts, excluding kings: pawns 8, knights 2, bishops 2,
/// rooks 2, queens 1.
pub const STARTING_PAWN: i32 = 8;
pub const STARTING_KNIGHT: i32 = 2;
pub const STARTING_BISHOP: i32 = 2;
pub const STARTING_ROOK: i32 = 2;
pub const STARTING_QUEEN: i32 = 1;

/// Persisted `material-display` setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MaterialDisplayMode {
    #[default]
    Diff,
    All,
    None,
}

impl MaterialDisplayMode {
    pub const ALL: [Self; 3] = [Self::Diff, Self::All, Self::None];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Diff => "diff",
            Self::All => "all",
            Self::None => "none",
        }
    }

    pub fn parse_stored(raw: &str) -> Self {
        match raw.trim() {
            "all" => Self::All,
            "none" => Self::None,
            _ => Self::Diff,
        }
    }
}

/// Counts for pawns, knights, bishops, rooks and queens (kings are implied).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PieceCounts {
    pub pawn: i32,
    pub knight: i32,
    pub bishop: i32,
    pub rook: i32,
    pub queen: i32,
}

impl PieceCounts {
    pub const ZERO: Self = Self {
        pawn: 0,
        knight: 0,
        bishop: 0,
        rook: 0,
        queen: 0,
    };

    pub const fn new(pawn: i32, knight: i32, bishop: i32, rook: i32, queen: i32) -> Self {
        Self {
            pawn,
            knight,
            bishop,
            rook,
            queen,
        }
    }

    pub fn is_zero(&self) -> bool {
        self.pawn == 0
            && self.knight == 0
            && self.bishop == 0
            && self.rook == 0
            && self.queen == 0
    }

    pub fn total(&self) -> i32 {
        self.pawn + self.knight + self.bishop + self.rook + self.queen
    }

    pub fn abs(&self) -> Self {
        Self {
            pawn: self.pawn.abs(),
            knight: self.knight.abs(),
            bishop: self.bishop.abs(),
            rook: self.rook.abs(),
            queen: self.queen.abs(),
        }
    }

    /// Count for a role, or 0 for kings.
    pub const fn get(&self, role: Role) -> i32 {
        match role {
            Role::Pawn => self.pawn,
            Role::Knight => self.knight,
            Role::Bishop => self.bishop,
            Role::Rook => self.rook,
            Role::Queen => self.queen,
            Role::King => 0,
        }
    }
}

/// Material difference exactly as `getMaterialDiff(fen)` computes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MaterialDiff {
    /// White count minus black count for each role.
    pub pieces: PieceCounts,
    /// Black pieces missing from the starting count (captured by White).
    pub white_captured: PieceCounts,
    /// White pieces missing from the starting count (captured by Black).
    pub black_captured: PieceCounts,
    /// Pawn=1, Knight/Bishop=3, Rook=5, Queen=9.
    pub diff: i32,
}

impl MaterialDiff {
    pub fn from_position(pos: &GamePosition) -> Self {
        Self::from_board(pos.board())
    }

    pub fn from_board(board: &Board) -> Self {
        let count = |color: Color, role: Role| -> i32 {
            (board.by_color(color) & board.by_role(role)).count() as i32
        };
        let role_pairs = [
            (Role::Pawn, STARTING_PAWN),
            (Role::Knight, STARTING_KNIGHT),
            (Role::Bishop, STARTING_BISHOP),
            (Role::Rook, STARTING_ROOK),
            (Role::Queen, STARTING_QUEEN),
        ];
        let mut pieces = PieceCounts::ZERO;
        let mut white_captured = PieceCounts::ZERO;
        let mut black_captured = PieceCounts::ZERO;
        for (role, starting) in role_pairs {
            let white = count(Color::White, role);
            let black = count(Color::Black, role);
            let set = |counts: &mut PieceCounts, value: i32| match role {
                Role::Pawn => counts.pawn = value,
                Role::Knight => counts.knight = value,
                Role::Bishop => counts.bishop = value,
                Role::Rook => counts.rook = value,
                Role::Queen => counts.queen = value,
                Role::King => {}
            };
            set(&mut pieces, white - black);
            set(&mut white_captured, (starting - black).max(0));
            set(&mut black_captured, (starting - white).max(0));
        }
        let diff = pieces.pawn
            + pieces.knight * 3
            + pieces.bishop * 3
            + pieces.rook * 5
            + pieces.queen * 9;
        Self {
            pieces,
            white_captured,
            black_captured,
            diff,
        }
    }

    pub fn is_even(&self) -> bool {
        self.diff == 0
    }

    pub fn leader(&self) -> Option<Color> {
        match self.diff.signum() {
            1 => Some(Color::White),
            -1 => Some(Color::Black),
            _ => None,
        }
    }

    /// Capture counts for the side that made the captures: White's captured
    /// pieces are black pieces missing; Black's captured pieces are white ones.
    pub fn captured_by(&self, color: Color) -> PieceCounts {
        match color {
            Color::White => self.white_captured,
            Color::Black => self.black_captured,
        }
    }

    /// One side's row in `<ShowMaterial fen color mode />`.
    pub fn row(&self, mode: MaterialDisplayMode, color: Color) -> Option<MaterialRow> {
        if mode == MaterialDisplayMode::None {
            return None;
        }
        let source = match mode {
            MaterialDisplayMode::All => self.captured_by(color),
            MaterialDisplayMode::Diff => self.pieces,
            MaterialDisplayMode::None => return None,
        };
        let should_show = |value: i32| -> bool {
            match mode {
                MaterialDisplayMode::All => value > 0,
                MaterialDisplayMode::Diff => match color {
                    Color::White => value > 0,
                    Color::Black => value < 0,
                },
                MaterialDisplayMode::None => false,
            }
        };
        let compare = match color {
            Color::White => self.diff > 0,
            Color::Black => self.diff < 0,
        };
        let mut visible = PieceCounts::ZERO;
        for role in [Role::Pawn, Role::Knight, Role::Bishop, Role::Rook, Role::Queen] {
            let value = source.get(role);
            if should_show(value) {
                match role {
                    Role::Pawn => visible.pawn = value.abs(),
                    Role::Knight => visible.knight = value.abs(),
                    Role::Bishop => visible.bishop = value.abs(),
                    Role::Rook => visible.rook = value.abs(),
                    Role::Queen => visible.queen = value.abs(),
                    Role::King => {}
                }
            }
        }
        if visible.is_zero() && !compare {
            return None;
        }
        Some(MaterialRow {
            mode,
            color,
            counts: visible,
            lead: compare.then_some(self.diff.unsigned_abs()),
        })
    }
}

/// Resolved display row for one side (`ShowMaterial`'s piece groups plus `+N`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaterialRow {
    pub mode: MaterialDisplayMode,
    pub color: Color,
    /// Non-negative counts to paint, grouped by role.
    pub counts: PieceCounts,
    /// `Some(abs(diff))` when this side is ahead.
    pub lead: Option<u32>,
}

impl MaterialRow {
    pub fn is_empty(&self) -> bool {
        self.counts.is_zero() && self.lead.is_none()
    }

    /// Roles in `ShowMaterial` render order: pawns, knights, bishops, rooks,
    /// queens.
    pub fn roles(&self) -> impl Iterator<Item = (Role, u32)> {
        [
            (Role::Pawn, self.counts.pawn),
            (Role::Knight, self.counts.knight),
            (Role::Bishop, self.counts.bishop),
            (Role::Rook, self.counts.rook),
            (Role::Queen, self.counts.queen),
        ]
        .into_iter()
        .filter_map(|(role, count)| (count > 0).then_some((role, count as u32)))
    }
}

/// Convenience: material row for a position without building `MaterialDiff`
/// in the caller. Returns `None` if the mode/color has nothing to display.
pub fn material_row_for(
    pos: &GamePosition,
    mode: MaterialDisplayMode,
    color: Color,
) -> Option<MaterialRow> {
    MaterialDiff::from_position(pos).row(mode, color)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chess_core::Variant;

    fn position(fen: &str) -> GamePosition {
        GamePosition::from_fen_variant(fen, Variant::Standard).unwrap()
    }

    #[test]
    fn material_diff_matches_get_material_diff() {
        let start = GamePosition::start(Variant::Standard);
        let diff = MaterialDiff::from_position(&start);
        assert_eq!(diff.diff, 0);
        assert_eq!(diff.pieces, PieceCounts::ZERO);
        assert_eq!(diff.white_captured, PieceCounts::ZERO);
        assert_eq!(diff.black_captured, PieceCounts::ZERO);
        assert_eq!(diff.leader(), None);
        assert!(diff.row(MaterialDisplayMode::Diff, Color::White).is_none());
        assert!(diff.row(MaterialDisplayMode::Diff, Color::Black).is_none());
        assert!(diff.row(MaterialDisplayMode::All, Color::White).is_none());

        // Black's queen is missing (white_captured.queen = 1), no white piece missing.
        let pos = position("rnb1kbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1");
        let diff = MaterialDiff::from_position(&pos);
        assert_eq!(diff.white_captured.queen, 1);
        assert_eq!(diff.white_captured.pawn, 0);
        assert_eq!(diff.pieces.queen, 1);
        assert_eq!(diff.diff, 9);
        assert_eq!(diff.leader(), Some(Color::White));
        let row = diff.row(MaterialDisplayMode::All, Color::White).unwrap();
        assert_eq!(row.counts.queen, 1);
        assert_eq!(row.lead, Some(9));
        assert!(diff.row(MaterialDisplayMode::All, Color::Black).is_none());
    }

    #[test]
    fn rows_follow_show_material_diff_all_none_logic() {
        // White captured black queen (d8 empty) and black captured white pawn (e2 empty).
        // White: Q at d1, black: q missing => pieces.queen = 1; pieces.pawn = -1.
        let pos = position("rnb1kbnr/pppppppp/8/8/8/8/PPPP1PPP/RNBQKBNR w KQkq - 0 1");
        let diff = MaterialDiff::from_position(&pos);
        assert_eq!(diff.pieces.queen, 1);
        assert_eq!(diff.pieces.pawn, -1);
        assert_eq!(diff.diff, 8);
        assert_eq!(diff.black_captured.pawn, 1);
        assert_eq!(diff.white_captured.queen, 1);

        // Diff mode: White sees the queen (+9) minus missing pawn (so only +9 queen counts,
        // pawn pieces value is -1 so hidden for White); lead +8.
        let white_diff = diff.row(MaterialDisplayMode::Diff, Color::White).unwrap();
        assert_eq!(white_diff.counts.queen, 1);
        assert_eq!(white_diff.counts.pawn, 0);
        assert_eq!(white_diff.lead, Some(8));
        assert_eq!(white_diff.roles().collect::<Vec<_>>(), vec![(Role::Queen, 1)]);

        // Black has an extra pawn even though White leads overall (+8).
        let black_diff = diff.row(MaterialDisplayMode::Diff, Color::Black).unwrap();
        assert_eq!(black_diff.counts.pawn, 1);
        assert_eq!(black_diff.lead, None);

        // All mode: White sees captured black queen; Black sees captured white pawn.
        let white_all = diff.row(MaterialDisplayMode::All, Color::White).unwrap();
        assert_eq!(white_all.counts.queen, 1);
        assert_eq!(white_all.counts.pawn, 0);
        assert_eq!(white_all.lead, Some(8));
        let black_all = diff.row(MaterialDisplayMode::All, Color::Black).unwrap();
        assert_eq!(black_all.counts.pawn, 1);
        assert_eq!(black_all.counts.queen, 0);
        assert_eq!(black_all.lead, None);

        assert!(diff.row(MaterialDisplayMode::None, Color::White).is_none());
        assert!(material_row_for(&pos, MaterialDisplayMode::All, Color::Black).is_some());
        assert_eq!(MaterialDisplayMode::parse_stored("all"), MaterialDisplayMode::All);
        assert_eq!(MaterialDisplayMode::parse_stored("none"), MaterialDisplayMode::None);
        assert_eq!(MaterialDisplayMode::parse_stored("x"), MaterialDisplayMode::Diff);
        for mode in MaterialDisplayMode::ALL {
            assert_eq!(MaterialDisplayMode::parse_stored(mode.key()), mode);
        }
    }

    #[test]
    fn black_ahead_shows_lead_and_captured_white_pieces() {
        // Black captured White's d1 queen (white queen missing).
        let pos = position("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNB1KBNR w KQkq - 0 1");
        let diff = MaterialDiff::from_position(&pos);
        assert_eq!(diff.pieces.queen, -1);
        assert_eq!(diff.diff, -9);
        assert_eq!(diff.leader(), Some(Color::Black));
        assert!(diff.row(MaterialDisplayMode::Diff, Color::White).is_none());
        let black = diff.row(MaterialDisplayMode::Diff, Color::Black).unwrap();
        assert_eq!(black.counts.queen, 1);
        assert_eq!(black.lead, Some(9));
        let black_all = diff.row(MaterialDisplayMode::All, Color::Black).unwrap();
        assert_eq!(black_all.counts.queen, 1);
        assert_eq!(black_all.lead, Some(9));
    }
}
