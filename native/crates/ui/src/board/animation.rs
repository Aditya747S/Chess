//! Pure board animation state: piece-move/fade plans matching chessground's
//! `computePlan`, the persisted `piece-animation` speed setting, and Atomic
//! explosion stages.

use chess_core::{Bitboard, Piece, Square};

/// Chessground `pieceAnimation` durations from `src/chessground/Chessground.tsx`.
pub const ANIMATION_FAST_MS: u32 = 120;
pub const ANIMATION_NORMAL_MS: u32 = 200;
pub const ANIMATION_SLOW_MS: u32 = 400;
/// Chessground disables animations shorter than this (`config.ts`).
pub const MIN_ANIMATION_MS: u32 = 70;
/// Atomic blast stages last 120ms each (`explosion.ts` / CSS keyframes).
pub const EXPLOSION_STAGE_MS: u32 = 120;
pub const EXPLOSION_TOTAL_MS: u32 = 240;

/// Persisted `piece-animation` setting: none / fast / normal / slow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnimationSpeed {
    None,
    Fast,
    #[default]
    Normal,
    Slow,
}

impl AnimationSpeed {
    pub const ALL: [Self; 4] = [Self::None, Self::Fast, Self::Normal, Self::Slow];

    pub const fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Fast => "fast",
            Self::Normal => "normal",
            Self::Slow => "slow",
        }
    }

    pub fn parse_stored(raw: &str) -> Self {
        match raw.trim() {
            "none" => Self::None,
            "fast" => Self::Fast,
            "slow" => Self::Slow,
            _ => Self::Normal,
        }
    }

    pub const fn duration_ms(self) -> u32 {
        match self {
            Self::None => 0,
            Self::Fast => ANIMATION_FAST_MS,
            Self::Normal => ANIMATION_NORMAL_MS,
            Self::Slow => ANIMATION_SLOW_MS,
        }
    }
}

/// Per-board animation override plus the persisted speed. Editing mode and
/// views that pass `animation.enabled = false` (puzzle/editor boards) disable
/// movement animation exactly like the v0.3.3 `Chessground` wrapper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnimationSettings {
    pub speed: AnimationSpeed,
    pub enabled: bool,
}

impl Default for AnimationSettings {
    fn default() -> Self {
        Self {
            speed: AnimationSpeed::Normal,
            enabled: true,
        }
    }
}

impl AnimationSettings {
    pub const fn new(speed: AnimationSpeed) -> Self {
        Self {
            speed,
            enabled: true,
        }
    }

    pub const fn disabled() -> Self {
        Self {
            speed: AnimationSpeed::None,
            enabled: false,
        }
    }

    pub const fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Effective animation duration in ms. Returns 0 when disabled, editing,
    /// `None`, or shorter than chessground's 70ms cutoff.
    pub const fn effective_duration_ms(self, editing: bool) -> u32 {
        if !self.enabled || editing {
            return 0;
        }
        let duration = self.speed.duration_ms();
        if duration < MIN_ANIMATION_MS {
            0
        } else {
            duration
        }
    }

    /// `animation.enabled` combined with editor override, matching
    /// `pieceAnimation()` before chessground's duration cutoff.
    pub const fn piece_animation_enabled(self, board_enabled: bool) -> bool {
        self.enabled && board_enabled && self.speed.duration_ms() > 0
    }
}

/// One piece sliding from `from` to its new square `to`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoveAnimation {
    pub from: Square,
    pub to: Square,
    pub piece: Piece,
}

/// A captured/replaced piece left at its old square while the move animates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FadingPiece {
    pub square: Square,
    pub piece: Piece,
}

pub const MAX_ANIMATIONS: usize = 8;
pub const MAX_FADINGS: usize = 16;

/// Fixed-capacity animation plan computed once when a position changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnimationPlan {
    moving: [Option<MoveAnimation>; MAX_ANIMATIONS],
    moving_len: usize,
    fading: [Option<FadingPiece>; MAX_FADINGS],
    fading_len: usize,
}

impl Default for AnimationPlan {
    fn default() -> Self {
        Self {
            moving: [None; MAX_ANIMATIONS],
            moving_len: 0,
            fading: [None; MAX_FADINGS],
            fading_len: 0,
        }
    }
}

impl AnimationPlan {
    pub const fn empty() -> Self {
        Self {
            moving: [None; MAX_ANIMATIONS],
            moving_len: 0,
            fading: [None; MAX_FADINGS],
            fading_len: 0,
        }
    }

    pub fn clear(&mut self) {
        *self = Self::empty();
    }

    pub fn is_empty(&self) -> bool {
        self.moving_len == 0 && self.fading_len == 0
    }

    pub fn moving(&self) -> impl Iterator<Item = MoveAnimation> + '_ {
        self.moving[..self.moving_len]
            .iter()
            .filter_map(|entry| *entry)
    }

    pub fn fading(&self) -> impl Iterator<Item = FadingPiece> + '_ {
        self.fading[..self.fading_len]
            .iter()
            .filter_map(|entry| *entry)
    }

    pub fn moving_to(&self, square: Square) -> Option<MoveAnimation> {
        self.moving().find(|animation| animation.to == square)
    }

    pub fn is_fading(&self, square: Square) -> Option<FadingPiece> {
        self.fading().find(|fading| fading.square == square)
    }

    fn push_moving(&mut self, animation: MoveAnimation) {
        if self.moving_len < MAX_ANIMATIONS {
            self.moving[self.moving_len] = Some(animation);
            self.moving_len += 1;
        }
    }

    fn push_fading(&mut self, fading: FadingPiece) {
        if self.fading_len < MAX_FADINGS {
            self.fading[self.fading_len] = Some(fading);
            self.fading_len += 1;
        }
    }
}

fn same_piece(a: Piece, b: Piece) -> bool {
    a.color == b.color && a.role == b.role
}

fn distance_sq(a: Square, b: Square) -> i32 {
    let dx = a.file().to_u32() as i32 - b.file().to_u32() as i32;
    let dy = a.rank().to_u32() as i32 - b.rank().to_u32() as i32;
    dx * dx + dy * dy
}

/// Port of chessground `anim.ts::computePlan`: newly appeared/changed pieces
/// match the nearest missing piece of the same colour+role; unmatched missing
/// pieces fade out at their old square. Castling therefore animates both the
/// king and the rook; a promotion fades the pawn and shows the new piece.
pub fn compute_plan(
    previous: &[Option<Piece>; 64],
    current: &[Option<Piece>; 64],
) -> AnimationPlan {
    let mut plan = AnimationPlan::empty();
    let mut missing: [Option<(Square, Piece)>; 64] = [None; 64];
    let mut missing_len = 0usize;
    let mut news: [Option<(Square, Piece)>; 64] = [None; 64];
    let mut news_len = 0usize;

    for index in 0..64usize {
        let square = Square::new(index as u32);
        let old = previous[index];
        let new = current[index];
        match (old, new) {
            (Some(old), Some(new)) if !same_piece(old, new) => {
                missing[missing_len] = Some((square, old));
                missing_len += 1;
                news[news_len] = Some((square, new));
                news_len += 1;
            }
            (None, Some(new)) => {
                news[news_len] = Some((square, new));
                news_len += 1;
            }
            (Some(old), None) => {
                missing[missing_len] = Some((square, old));
                missing_len += 1;
            }
            _ => {}
        }
    }

    let mut used = [false; 64];
    for new_index in 0..news_len {
        let Some((to, piece)) = news[new_index] else {
            continue;
        };
        let mut best: Option<(usize, i32)> = None;
        for missing_index in 0..missing_len {
            if used[missing_index] {
                continue;
            }
            let Some((from, old_piece)) = missing[missing_index] else {
                continue;
            };
            if !same_piece(piece, old_piece) {
                continue;
            }
            let distance = distance_sq(from, to);
            if best.is_none_or(|(_, best_distance)| distance < best_distance) {
                best = Some((missing_index, distance));
            }
        }
        if let Some((missing_index, _)) = best {
            used[missing_index] = true;
            if let Some((from, _)) = missing[missing_index] {
                plan.push_moving(MoveAnimation { from, to, piece });
            }
        }
    }

    for missing_index in 0..missing_len {
        if used[missing_index] {
            continue;
        }
        if let Some((square, piece)) = missing[missing_index] {
            plan.push_fading(FadingPiece { square, piece });
        }
    }

    plan
}

/// Atomic explosion overlay state: squares blast through two 120ms stages
/// (`exploding1`, then `exploding2`, then gone).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExplosionState {
    pub squares: Bitboard,
    /// 1 for the first 120ms, 2 for the second 120ms.
    pub stage: u8,
}

impl ExplosionState {
    pub fn new(squares: Bitboard) -> Self {
        Self { squares, stage: 1 }
    }

    pub fn is_active(&self) -> bool {
        self.squares.any() && (self.stage == 1 || self.stage == 2)
    }

    /// Advances to the next stage; returns false once the blast has finished.
    pub fn advance(&mut self) -> bool {
        match self.stage {
            1 => {
                self.stage = 2;
                true
            }
            2 => {
                self.squares = Bitboard::EMPTY;
                self.stage = 0;
                false
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chess_core::{Color, Role, Square};

    fn piece(color: Color, role: Role) -> Piece {
        Piece { color, role }
    }

    #[test]
    fn speed_durations_and_disabled_rules_match_chessground() {
        assert_eq!(AnimationSpeed::parse_stored("none"), AnimationSpeed::None);
        assert_eq!(AnimationSpeed::parse_stored("fast"), AnimationSpeed::Fast);
        assert_eq!(AnimationSpeed::parse_stored("slow"), AnimationSpeed::Slow);
        assert_eq!(AnimationSpeed::parse_stored("weird"), AnimationSpeed::Normal);
        assert_eq!(AnimationSpeed::None.duration_ms(), 0);
        assert_eq!(AnimationSpeed::Fast.duration_ms(), 120);
        assert_eq!(AnimationSpeed::Normal.duration_ms(), 200);
        assert_eq!(AnimationSpeed::Slow.duration_ms(), 400);
        for speed in AnimationSpeed::ALL {
            assert_eq!(AnimationSpeed::parse_stored(speed.key()), speed);
        }

        let settings = AnimationSettings::new(AnimationSpeed::Normal);
        assert_eq!(settings.effective_duration_ms(false), 200);
        assert_eq!(settings.effective_duration_ms(true), 0);
        assert!(!settings.piece_animation_enabled(false));
        assert!(settings.piece_animation_enabled(true));
        assert_eq!(
            AnimationSettings::new(AnimationSpeed::None).effective_duration_ms(false),
            0
        );
        assert_eq!(
            AnimationSettings::disabled().effective_duration_ms(false),
            0
        );
        // A raw duration below 70ms is disabled like chessground config.
        let raw = AnimationSettings {
            speed: AnimationSpeed::Fast,
            enabled: true,
        };
        assert_eq!(raw.effective_duration_ms(false), 120);
        assert_eq!(
            AnimationSettings {
                speed: AnimationSpeed::None,
                enabled: true,
            }
            .piece_animation_enabled(true),
            false
        );
    }

    #[test]
    fn move_plan_matches_simple_move_and_castling() {
        let mut before = [None; 64];
        let mut after = [None; 64];
        before[Square::E2.to_u32() as usize] = Some(piece(Color::White, Role::Pawn));
        after[Square::E4.to_u32() as usize] = Some(piece(Color::White, Role::Pawn));
        let plan = compute_plan(&before, &after);
        let moving: Vec<_> = plan.moving().collect();
        assert_eq!(moving.len(), 1);
        assert_eq!(moving[0].from, Square::E2);
        assert_eq!(moving[0].to, Square::E4);
        assert_eq!(moving[0].piece.role, Role::Pawn);
        assert_eq!(plan.fading().count(), 0);
        assert!(plan.moving_to(Square::E4).is_some());

        // Castling animates both king and rook.
        let mut before = [None; 64];
        let mut after = [None; 64];
        before[Square::E1.to_u32() as usize] = Some(piece(Color::White, Role::King));
        before[Square::H1.to_u32() as usize] = Some(piece(Color::White, Role::Rook));
        after[Square::G1.to_u32() as usize] = Some(piece(Color::White, Role::King));
        after[Square::F1.to_u32() as usize] = Some(piece(Color::White, Role::Rook));
        let plan = compute_plan(&before, &after);
        assert_eq!(plan.moving().count(), 2);
        assert!(plan.moving().any(|m| m.from == Square::E1 && m.to == Square::G1));
        assert!(plan.moving().any(|m| m.from == Square::H1 && m.to == Square::F1));
        assert_eq!(plan.fading().count(), 0);
    }

    #[test]
    fn capture_fades_and_promotion_fades_pawn_without_move() {
        let mut before = [None; 64];
        let mut after = [None; 64];
        before[Square::E4.to_u32() as usize] = Some(piece(Color::White, Role::Pawn));
        before[Square::D5.to_u32() as usize] = Some(piece(Color::Black, Role::Pawn));
        after[Square::D5.to_u32() as usize] = Some(piece(Color::White, Role::Pawn));
        let plan = compute_plan(&before, &after);
        let moving: Vec<_> = plan.moving().collect();
        assert_eq!(moving.len(), 1);
        assert_eq!((moving[0].from, moving[0].to), (Square::E4, Square::D5));
        // The captured pawn stays as a fading ghost under the capturing piece.
        assert_eq!(
            plan.is_fading(Square::D5).map(|fading| fading.piece.color),
            Some(Color::Black)
        );

        let mut before = [None; 64];
        let mut after = [None; 64];
        before[Square::A7.to_u32() as usize] = Some(piece(Color::White, Role::Pawn));
        after[Square::A8.to_u32() as usize] = Some(piece(Color::White, Role::Queen));
        let plan = compute_plan(&before, &after);
        assert_eq!(plan.moving().count(), 0);
        assert_eq!(plan.fading().count(), 1);
        let fading = plan.fading().next().unwrap();
        assert_eq!(fading.square, Square::A7);
        assert_eq!(fading.piece.role, Role::Pawn);

        // Captured piece becomes a fading ghost at its old square.
        let mut before = [None; 64];
        let mut after = [None; 64];
        before[Square::D5.to_u32() as usize] = Some(piece(Color::Black, Role::Pawn));
        let plan = compute_plan(&before, &after);
        assert!(plan.is_fading(Square::D5).is_some());
        assert!(plan.is_empty() == false);
    }

    #[test]
    fn explosion_has_two_stages_then_clears() {
        let squares = Bitboard::CENTER;
        let mut explosion = ExplosionState::new(squares);
        assert!(explosion.is_active());
        assert_eq!(explosion.stage, 1);
        assert!(explosion.advance());
        assert_eq!(explosion.stage, 2);
        assert!(explosion.is_active());
        assert!(!explosion.advance());
        assert_eq!(explosion.stage, 0);
        assert_eq!(explosion.squares, Bitboard::EMPTY);
        assert!(!explosion.is_active());
        assert_eq!(EXPLOSION_STAGE_MS * 2, EXPLOSION_TOTAL_MS);
    }
}
