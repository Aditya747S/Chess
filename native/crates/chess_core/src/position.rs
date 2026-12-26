//! Variant-agnostic position wrapper over shakmaty's variant position types.
//! Portions adapted from the v0.3.3 app's `GamePosition` and Disservin/fast
//! (GPL-3.0-or-later).

use shakmaty::{
    Bitboard, Board, ByColor, ByRole, CastlingMode, Color, EnPassantMode, KnownOutcome, Move,
    MoveList, Outcome, Piece, Position, Rank, RemainingChecks, Role, Setup, Square,
    fen::Fen,
    san::{San, SanPlus},
    uci::UciMove,
    variant::VariantPosition,
    zobrist::Zobrist64,
};

use crate::{CoreError, Variant};

/// Why a decisive game ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WinReason {
    Checkmate,
    /// Antichess: losing all pieces or being stalemated wins.
    Antichess,
    /// Atomic: a king was exploded.
    AtomicExplosion,
    /// Horde: one side lost every piece.
    HordeElimination,
    KingOfTheHill,
    RacingKings,
    /// Three-check: three checks were given.
    ThreeCheck,
}

/// Why a game was drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawReason {
    Stalemate,
    InsufficientMaterial,
    /// Racing Kings: both kings reached the eighth rank.
    RacingKings,
    /// A variant-specific draw such as an empty Horde board.
    VariantRule,
}

/// Result of a position, including variant-specific endings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameOutcome {
    Ongoing,
    Win { winner: Color, reason: WinReason },
    Draw { reason: DrawReason },
}

impl GameOutcome {
    /// True once the game has a winner or is a draw.
    pub const fn is_over(self) -> bool {
        !matches!(self, GameOutcome::Ongoing)
    }

    /// The winning side, if any.
    pub const fn winner(self) -> Option<Color> {
        match self {
            GameOutcome::Win { winner, .. } => Some(winner),
            _ => None,
        }
    }

    /// True for any draw.
    pub const fn is_draw(self) -> bool {
        matches!(self, GameOutcome::Draw { .. })
    }
}

/// A legal position in any supported variant, with its variant metadata.
///
/// Equality and hashing use shakmaty's repetition rules (board, pockets,
/// turn, castling, legal en passant and Three-check counters), ignoring move
/// counters.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GamePosition {
    pos: VariantPosition,
    variant: Variant,
}

impl GamePosition {
    /// Starts a new game from `variant`'s initial position.
    pub fn start(variant: Variant) -> Self {
        match variant {
            Variant::Chess960 => {
                Self::from_fen_variant(&crate::chess960::start_fen(518), variant)
                    .expect("every Chess960 start position is legal")
            }
            _ => Self {
                pos: VariantPosition::new(variant.shakmaty_variant()),
                variant,
            },
        }
    }

    /// Parses a FEN, detecting the variant from its features (pockets,
    /// Three-check counters, Horde/Racing start boards or Chess960 castling).
    pub fn from_fen(fen: &str) -> Result<Self, CoreError> {
        let variant = Variant::from_fen(fen).unwrap_or_default();
        Self::from_fen_variant(fen, variant)
    }

    /// Parses a FEN with an explicit variant. Antichess and Racing Kings
    /// tolerate and discard castling rights; unreachable material is ignored
    /// like the v0.3.3 backend does for analysis of composed positions.
    pub fn from_fen_variant(fen: &str, variant: Variant) -> Result<Self, CoreError> {
        let parsed: Fen = fen.trim().parse()?;
        Self::from_setup(variant, parsed.into_setup(), false)
    }

    /// Like [`GamePosition::from_fen_variant`], also dropping invalid en passant
    /// squares, impossible checks and invalid castling rights. Used by EPD.
    pub fn from_fen_relaxed(fen: &str, variant: Variant) -> Result<Self, CoreError> {
        let parsed: Fen = fen.trim().parse()?;
        Self::from_setup(variant, parsed.into_setup(), true)
    }

    fn from_setup(variant: Variant, mut setup: Setup, relaxed: bool) -> Result<Self, CoreError> {
        if matches!(variant, Variant::Antichess | Variant::RacingKings) {
            // These variants have no castling; tolerate standard FEN rights.
            setup.castling_rights = Bitboard::EMPTY;
        }
        let mode = if variant == Variant::Chess960 {
            CastlingMode::Chess960
        } else {
            CastlingMode::detect(&setup)
        };
        let result = VariantPosition::from_setup(variant.shakmaty_variant(), setup, mode);
        let pos = match result {
            Ok(pos) => pos,
            Err(err) => {
                let recovered = if relaxed {
                    err.ignore_invalid_castling_rights()
                        .or_else(|err| err.ignore_invalid_ep_square())
                        .or_else(|err| err.ignore_too_much_material())
                        .or_else(|err| err.ignore_impossible_check())
                } else {
                    err.ignore_too_much_material()
                };
                recovered.map_err(|err| CoreError::Position(err.to_string()))?
            }
        };
        Ok(Self { pos, variant })
    }

    /// The variant of this game.
    pub fn variant(&self) -> Variant {
        self.variant
    }

    /// Borrow the underlying shakmaty variant position.
    pub fn as_position(&self) -> &VariantPosition {
        &self.pos
    }

    /// Borrow the position as a trait object.
    pub fn as_dyn(&self) -> &dyn Position {
        self.pos.as_dyn()
    }

    /// Castling notation mode (Chess960 uses king-takes-rook UCI notation).
    pub fn castling_mode(&self) -> CastlingMode {
        if self.variant == Variant::Chess960 {
            CastlingMode::Chess960
        } else {
            self.pos.castles().mode()
        }
    }

    /// Side to move.
    pub fn turn(&self) -> Color {
        self.pos.turn()
    }

    /// Piece placement.
    pub fn board(&self) -> &Board {
        self.pos.board()
    }

    /// Piece on `square`, if any.
    pub fn piece_at(&self, square: Square) -> Option<Piece> {
        self.pos.board().piece_at(square)
    }

    /// Role on `square`, if any.
    pub fn role_at(&self, square: Square) -> Option<Role> {
        self.pos.board().role_at(square)
    }

    /// Crazyhouse pockets.
    pub fn pockets(&self) -> Option<&ByColor<ByRole<u8>>> {
        self.pos.pockets()
    }

    /// Pocket contents for `color` in Crazyhouse.
    pub fn pocket(&self, color: Color) -> Option<&ByRole<u8>> {
        self.pos.pockets().map(|pockets| pockets.get(color))
    }

    /// Three-check remaining checks for both sides.
    pub fn remaining_checks(&self) -> Option<&ByColor<RemainingChecks>> {
        self.pos.remaining_checks()
    }

    /// Remaining checks for `color` in Three-check.
    pub fn remaining_checks_for(&self, color: Color) -> Option<RemainingChecks> {
        self.pos.remaining_checks().map(|checks| checks[color])
    }

    /// Crazyhouse promoted-piece squares.
    pub fn promoted(&self) -> Bitboard {
        self.pos.promoted()
    }

    /// Half-move clock.
    pub fn halfmoves(&self) -> u32 {
        self.pos.halfmoves()
    }

    /// Full-move number (starts at 1).
    pub fn fullmoves(&self) -> std::num::NonZeroU32 {
        self.pos.fullmoves()
    }

    /// All legal moves in this position.
    pub fn legal_moves(&self) -> MoveList {
        self.pos.legal_moves()
    }

    /// Number of legal moves without allocating.
    pub fn legal_moves_len(&self) -> usize {
        self.legal_moves().len()
    }

    /// Whether `mv` is legal here.
    pub fn is_legal(&self, mv: Move) -> bool {
        self.pos.is_legal(mv)
    }

    /// Plays a legal move, rejecting illegal ones.
    pub fn play(&mut self, mv: Move) -> Result<(), CoreError> {
        if !self.is_legal(mv) {
            return Err(CoreError::Move(format!("illegal move {mv}")));
        }
        self.pos.play_unchecked(mv);
        Ok(())
    }

    /// Plays `mv`, which the caller must already know is legal.
    pub fn play_unchecked(&mut self, mv: Move) {
        self.pos.play_unchecked(mv);
    }

    /// Plays a legal move and returns its SAN with check/mate suffix.
    pub fn play_and_san(&mut self, mv: Move) -> String {
        SanPlus::from_move_and_play_unchecked(&mut self.pos, mv).to_string()
    }

    /// Parses a SAN move in this position, including Crazyhouse drops.
    pub fn parse_san(&self, san: &str) -> Result<Move, CoreError> {
        let san = san.trim();
        let cleaned = san.trim_end_matches(['!', '?']);
        let parsed = San::from_ascii(cleaned.as_bytes())
            .map_err(|err| CoreError::San(format!("{san}: {err}")))?;
        parsed
            .to_move(&self.pos)
            .map_err(|err| CoreError::Move(format!("{san}: {err}")))
    }

    /// Parses a UCI move in this position, including Crazyhouse drops.
    pub fn parse_uci(&self, uci: &str) -> Result<Move, CoreError> {
        let uci = uci.trim();
        let parsed: UciMove = uci
            .parse()
            .map_err(|err: shakmaty::uci::ParseUciMoveError| CoreError::Uci(err.to_string()))?;
        parsed
            .to_move(&self.pos)
            .map_err(|err| CoreError::Move(format!("{uci}: {err}")))
    }

    /// Plays a SAN move and returns the parsed move.
    pub fn play_san(&mut self, san: &str) -> Result<Move, CoreError> {
        let mv = self.parse_san(san)?;
        self.pos.play_unchecked(mv);
        Ok(mv)
    }

    /// Plays a UCI move and returns the parsed move.
    pub fn play_uci(&mut self, uci: &str) -> Result<Move, CoreError> {
        let mv = self.parse_uci(uci)?;
        self.pos.play_unchecked(mv);
        Ok(mv)
    }

    /// Plays a UCI move and returns its SAN with check/mate suffix, matching
    /// how engine principal variations are converted.
    pub fn play_uci_and_san(&mut self, uci: &str) -> Result<String, CoreError> {
        let mv = self.parse_uci(uci)?;
        Ok(self.play_and_san(mv))
    }

    /// Whether a standard engine needs `UCI_Chess960 true` for this position.
    pub fn needs_uci_chess960(&self) -> bool {
        self.castling_mode().is_chess960()
    }

    /// SAN with suffix for a move in this position.
    pub fn san(&self, mv: Move) -> String {
        SanPlus::from_move(self.pos.clone(), mv).to_string()
    }

    /// UCI text for a move in this position (Chess960 uses king-takes-rook).
    pub fn uci(&self, mv: Move) -> String {
        UciMove::from_move(mv, self.castling_mode()).to_string()
    }

    /// Full FEN of this position (Legal en passant mode).
    pub fn to_fen(&self) -> String {
        Fen::from_position(&self.pos, EnPassantMode::Legal).to_string()
    }

    /// Four-field EPD / position identity string.
    pub fn to_epd(&self) -> String {
        let fen = self.to_fen();
        fen.split_whitespace().take(4).collect::<Vec<_>>().join(" ")
    }

    /// Four-field position identity string (board, turn, castling, ep).
    pub fn position_key(&self) -> String {
        self.to_epd()
    }

    /// Stable Zobrist hash for transposition lookups.
    pub fn position_hash(&self) -> u64 {
        let hash: Zobrist64 = self.pos.zobrist_hash(EnPassantMode::Legal);
        hash.0
    }

    /// Whether the side to move is in check.
    pub fn is_check(&self) -> bool {
        self.pos.is_check()
    }

    /// Squares of pieces giving check.
    pub fn checkers(&self) -> Bitboard {
        self.pos.checkers()
    }

    /// Standard checkmate (variant endings are in [`GamePosition::outcome`]).
    pub fn is_checkmate(&self) -> bool {
        self.pos.is_checkmate()
    }

    /// Standard stalemate.
    pub fn is_stalemate(&self) -> bool {
        self.pos.is_stalemate()
    }

    /// Insufficient material according to the variant.
    pub fn is_insufficient_material(&self) -> bool {
        self.pos.is_insufficient_material()
    }

    /// Whether a variant-specific end condition holds.
    pub fn is_variant_end(&self) -> bool {
        self.pos.is_variant_end()
    }

    /// Whether no further play is possible.
    pub fn is_game_over(&self) -> bool {
        self.pos.is_game_over()
    }

    /// Game result with variant-aware reason.
    pub fn outcome(&self) -> GameOutcome {
        if self.variant == Variant::Antichess {
            return self.antichess_outcome();
        }
        match self.pos.outcome() {
            Outcome::Unknown => GameOutcome::Ongoing,
            Outcome::Known(KnownOutcome::Decisive { winner }) => GameOutcome::Win {
                winner,
                reason: self.decisive_reason(winner),
            },
            Outcome::Known(KnownOutcome::Draw) => GameOutcome::Draw {
                reason: self.draw_reason(),
            },
        }
    }

    fn antichess_outcome(&self) -> GameOutcome {
        // Losing all pieces wins; the side that still has pieces when
        // stalemated also wins.
        if self.board().by_color(Color::White).is_empty() {
            return GameOutcome::Win {
                winner: Color::White,
                reason: WinReason::Antichess,
            };
        }
        if self.board().by_color(Color::Black).is_empty() {
            return GameOutcome::Win {
                winner: Color::Black,
                reason: WinReason::Antichess,
            };
        }
        if self.legal_moves().is_empty() {
            return GameOutcome::Win {
                winner: self.turn(),
                reason: WinReason::Antichess,
            };
        }
        if self.is_insufficient_material() {
            return GameOutcome::Draw {
                reason: DrawReason::InsufficientMaterial,
            };
        }
        GameOutcome::Ongoing
    }

    fn decisive_reason(&self, winner: Color) -> WinReason {
        match self.variant {
            Variant::Antichess => WinReason::Antichess,
            Variant::Atomic
                if (self.board().by_color(winner.other()) & self.board().kings()).is_empty() =>
            {
                WinReason::AtomicExplosion
            }
            Variant::KingOfTheHill
                if (self.board().kings() & Bitboard::CENTER).any() =>
            {
                WinReason::KingOfTheHill
            }
            Variant::RacingKings if (self.board().kings() & Rank::Eighth).any() => {
                WinReason::RacingKings
            }
            Variant::ThreeCheck
                if self
                    .pos
                    .remaining_checks()
                    .is_some_and(|checks| checks.white.is_zero() || checks.black.is_zero()) =>
            {
                WinReason::ThreeCheck
            }
            Variant::Horde if self.board().by_color(winner.other()).is_empty() => {
                WinReason::HordeElimination
            }
            _ => WinReason::Checkmate,
        }
    }

    fn draw_reason(&self) -> DrawReason {
        if self.variant == Variant::RacingKings && self.is_variant_end() {
            return DrawReason::RacingKings;
        }
        if self.variant == Variant::Horde && self.is_variant_end() {
            return DrawReason::VariantRule;
        }
        if self.legal_moves().is_empty() && !self.is_check() {
            DrawReason::Stalemate
        } else {
            DrawReason::InsufficientMaterial
        }
    }
}

/// Stable Zobrist hash for a position.
pub fn position_hash(pos: &GamePosition) -> u64 {
    pos.position_hash()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Move, Piece, Role, Square, Variant};

    fn position(fen: &str, variant: Variant) -> GamePosition {
        GamePosition::from_fen_variant(fen, variant).unwrap()
    }

    #[test]
    fn standard_moves_san_uci_fen_and_outcome() {
        let mut pos = GamePosition::start(Variant::Standard);
        assert_eq!(pos.legal_moves().len(), 20);
        assert_eq!(pos.turn(), Color::White);
        let e4 = pos.parse_san("e4").unwrap();
        assert_eq!(pos.uci(e4), "e2e4");
        assert_eq!(pos.san(e4), "e4");
        assert!(!pos.needs_uci_chess960());
        pos.play(e4).unwrap();
        assert_eq!(pos.turn(), Color::Black);
        assert_eq!(pos.piece_at(Square::E4).unwrap().role, Role::Pawn);
        assert_eq!(pos.piece_at(Square::E4).unwrap().color, Color::White);
        let e5 = pos.parse_uci("e7e5").unwrap();
        pos.play(e5).unwrap();
        assert_eq!(pos.to_fen(), "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2");
        assert!(GamePosition::from_fen(&pos.to_fen()).unwrap() == pos);

        let mate = position("7k/6Q1/5K2/8/8/8/8/8 b - - 0 1", Variant::Standard);
        assert_eq!(
            mate.outcome(),
            GameOutcome::Win {
                winner: Color::White,
                reason: WinReason::Checkmate
            }
        );
        assert!(mate.is_checkmate());
        assert_eq!(mate.legal_moves_len(), 0);
    }

    #[test]
    fn promotion_and_underpromotion_parse_and_play() {
        let mut pos = position("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", Variant::Standard);
        assert!(pos.legal_moves().iter().any(|mv| {
            mv.promotion() == Some(Role::Knight) && mv.from() == Some(Square::A7)
        }));
        let mv = pos.parse_san("a8=N").unwrap();
        assert_eq!(mv.promotion(), Some(Role::Knight));
        pos.play(mv).unwrap();
        assert_eq!(
            pos.piece_at(Square::A8),
            Some(Piece {
                color: Color::White,
                role: Role::Knight
            })
        );
        let mut pos = position("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", Variant::Standard);
        let mv = pos.parse_uci("a7a8q").unwrap();
        assert_eq!(mv.promotion(), Some(Role::Queen));
        assert_eq!(pos.san(mv), "a8=Q+");
        pos.play(mv).unwrap();
        assert!(pos.is_check());
    }

    #[test]
    fn standard_castling_uses_king_destination_uci() {
        let pos = position(
            "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1",
            Variant::Standard,
        );
        let mv = pos.parse_san("O-O").unwrap();
        assert_eq!(pos.uci(mv), "e1g1");
        let mut after = pos.clone();
        after.play(mv).unwrap();
        assert_eq!(after.piece_at(Square::G1).unwrap().role, Role::King);
        assert_eq!(after.piece_at(Square::F1).unwrap().role, Role::Rook);
    }

    #[test]
    fn chess960_castling_uses_king_takes_rook_uci() {
        let pos = position("4k3/8/8/8/8/8/8/R5KR w HA - 0 1", Variant::Chess960);
        assert_eq!(pos.variant(), Variant::Chess960);
        assert_eq!(pos.castling_mode(), CastlingMode::Chess960);
        assert!(pos.needs_uci_chess960());
        let mut pv_pos = pos.clone();
        assert_eq!(pv_pos.play_uci_and_san("g1h1").unwrap(), "O-O");
        let mv = pos.parse_san("O-O").unwrap();
        assert_eq!(pos.uci(mv), "g1h1");
        let mut after = pos.clone();
        after.play(mv).unwrap();
        assert_eq!(after.piece_at(Square::G1).unwrap().role, Role::King);
        assert_eq!(after.piece_at(Square::F1).unwrap().role, Role::Rook);
        assert_eq!(pos.parse_uci("g1h1").unwrap(), mv);
    }

    #[test]
    fn antichess_forces_captures_and_inverts_win_conditions() {
        let pos = position("4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1", Variant::Antichess);
        let moves = pos.legal_moves();
        assert_eq!(moves.len(), 1);
        assert_eq!(pos.san(moves[0]), "exd5");
        assert_eq!((moves[0].from(), moves[0].to()), (Some(Square::E4), Square::D5));

        // Losing every piece wins.
        let empty_white = position("4k3/8/8/8/8/8/8/8 w - - 0 1", Variant::Antichess);
        assert_eq!(
            empty_white.outcome(),
            GameOutcome::Win {
                winner: Color::White,
                reason: WinReason::Antichess
            }
        );

        // Being stalemated wins for the stalemated side.
        let stalemate = position("8/8/8/8/8/p7/P7/8 w - - 0 1", Variant::Antichess);
        assert_eq!(
            stalemate.outcome(),
            GameOutcome::Win {
                winner: Color::White,
                reason: WinReason::Antichess
            }
        );

        // Promotions may choose a king.
        let promo = position("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", Variant::Antichess);
        let king_promo = promo
            .legal_moves()
            .iter()
            .copied()
            .find(|mv| mv.promotion() == Some(Role::King))
            .expect("antichess king promotion");
        assert_eq!(promo.parse_uci("a7a8k").unwrap(), king_promo);
    }

    #[test]
    fn antichess_ignores_standard_castling_rights() {
        let pos = position(
            "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1",
            Variant::Antichess,
        );
        assert!(pos.as_position().castles().castling_rights().is_empty());
    }

    #[test]
    fn atomic_capture_explodes_adjacent_pieces_and_king() {
        let mut pos = position("4k3/4p3/8/8/8/8/8/4R1K1 w - - 0 1", Variant::Atomic);
        let mv = pos.parse_uci("e1e7").unwrap();
        assert!(pos.san(mv).starts_with("Rxe7"));
        pos.play(mv).unwrap();
        // Both the capturing rook and the adjacent black king exploded.
        assert!(pos.piece_at(Square::E7).is_none());
        assert!(pos.piece_at(Square::E8).is_none());
        assert_eq!(
            pos.outcome(),
            GameOutcome::Win {
                winner: Color::White,
                reason: WinReason::AtomicExplosion
            }
        );
    }

    #[test]
    fn crazyhouse_captures_enter_pockets_and_drops_are_legal() {
        let mut pos = GamePosition::start(Variant::Crazyhouse);
        for uci in ["e2e4", "d7d5", "e4d5", "d8d5"] {
            pos.play_uci(uci).unwrap();
        }
        assert_eq!(pos.pocket(Color::White).unwrap().pawn, 1);
        assert_eq!(pos.pocket(Color::Black).unwrap().pawn, 1);
        // White can drop the captured pawn; black's is on its own turn.
        assert!(pos.legal_moves().iter().any(|mv| matches!(
            *mv,
            Move::Put {
                role: Role::Pawn,
                ..
            }
        )));

        let mut drop = position("4k3/8/8/8/8/8/8/4K3[Q] w - - 0 1", Variant::Crazyhouse);
        assert_eq!(drop.pocket(Color::White).unwrap().queen, 1);
        assert_eq!(drop.pocket(Color::Black).unwrap().queen, 0);
        let mv = drop.parse_san("Q@a1").unwrap();
        assert_eq!(
            mv,
            Move::Put {
                role: Role::Queen,
                to: Square::A1
            }
        );
        assert_eq!(drop.uci(mv), "Q@a1");
        drop.play(mv).unwrap();
        assert_eq!(drop.pocket(Color::White).unwrap().queen, 0);
        assert_eq!(
            drop.piece_at(Square::A1),
            Some(Piece {
                color: Color::White,
                role: Role::Queen
            })
        );
    }

    #[test]
    fn crazyhouse_pawn_drops_are_bounded_and_fen_round_trips_pockets() {
        let pos = position("4k3/8/8/8/8/8/8/4K3[P] w - - 0 1", Variant::Crazyhouse);
        assert_eq!(pos.pocket(Color::White).unwrap().pawn, 1);
        assert!(pos.parse_uci("P@e4").is_ok());
        assert!(pos.parse_uci("P@a8").is_err());
        let pawn_drop = pos.parse_san("@e4").unwrap();
        assert_eq!(
            pawn_drop,
            Move::Put {
                role: Role::Pawn,
                to: Square::E4
            }
        );
        assert_eq!(pos.uci(pawn_drop), "P@e4");
        assert!(pos.to_fen().contains("[P]"));
        assert_eq!(
            GamePosition::from_fen_variant(&pos.to_fen(), Variant::Crazyhouse)
                .unwrap()
                .pocket(Color::White)
                .unwrap()
                .pawn,
            1
        );
    }

    #[test]
    fn crazyhouse_capturing_a_promoted_piece_returns_a_pawn() {
        let mut pos = position("4k3/8/8/4p3/3Q~4/8/8/4K3 b - - 0 1", Variant::Crazyhouse);
        assert!(pos.promoted().contains(Square::D4));
        pos.play_san("exd4").unwrap();
        assert_eq!(pos.pocket(Color::Black).unwrap().pawn, 1);
        assert_eq!(pos.pocket(Color::Black).unwrap().queen, 0);
        assert!(pos.piece_at(Square::D4).is_some());
    }

    #[test]
    fn horde_has_no_white_king_and_variant_endings() {
        let pos = GamePosition::start(Variant::Horde);
        assert!(pos.board().king_of(Color::White).is_none());
        assert_eq!(pos.board().white().count(), 36);
        assert!(!pos.legal_moves().is_empty());
        assert_eq!(
            pos.to_fen(),
            "rnbqkbnr/pppppppp/8/1PP2PP1/PPPPPPPP/PPPPPPPP/PPPPPPPP/PPPPPPPP w kq - 0 1"
        );

        let white_wins = position("8/8/8/8/8/8/8/4K3 w - - 0 1", Variant::Horde);
        assert_eq!(
            white_wins.outcome(),
            GameOutcome::Win {
                winner: Color::White,
                reason: WinReason::HordeElimination
            }
        );
        let black_wins = position("4k3/8/8/8/8/8/8/8 w - - 0 1", Variant::Horde);
        assert_eq!(
            black_wins.outcome(),
            GameOutcome::Win {
                winner: Color::Black,
                reason: WinReason::HordeElimination
            }
        );
    }

    #[test]
    fn king_of_the_hill_wins_by_entering_the_centre() {
        let mut pos = position("4k3/8/8/8/8/3K4/8/8 w - - 0 1", Variant::KingOfTheHill);
        assert_eq!(pos.outcome(), GameOutcome::Ongoing);
        pos.play_san("Kd4").unwrap();
        assert_eq!(
            pos.outcome(),
            GameOutcome::Win {
                winner: Color::White,
                reason: WinReason::KingOfTheHill
            }
        );
        assert!(pos.legal_moves().is_empty());
        assert_eq!(pos.piece_at(Square::D4).unwrap().role, Role::King);
    }

    #[test]
    fn racing_kings_forbids_check_and_ends_at_the_eighth_rank() {
        let pos = position("8/7k/8/8/8/8/8/R3K3 w - - 0 1", Variant::RacingKings);
        assert!(!pos.legal_moves().is_empty());
        assert!(pos.parse_uci("a1a2").is_ok());
        // Ra7+ would give check, which Racing Kings forbids.
        assert!(pos.parse_uci("a1a7").is_err());
        for mv in pos.legal_moves() {
            let mut after = pos.clone();
            after.play(mv).unwrap();
            assert!(!after.is_check(), "legal move gave check: {mv}");
        }

        let goal = position("7K/8/8/8/8/8/k7/8 w - - 0 1", Variant::RacingKings);
        assert_eq!(
            goal.outcome(),
            GameOutcome::Win {
                winner: Color::White,
                reason: WinReason::RacingKings
            }
        );
        let both = position("K6k/8/8/8/8/8/8/8 w - - 0 1", Variant::RacingKings);
        assert_eq!(
            both.outcome(),
            GameOutcome::Draw {
                reason: DrawReason::RacingKings
            }
        );
    }

    #[test]
    fn racing_kings_ignores_standard_castling_rights() {
        let pos = position(
            "8/8/8/8/8/8/krbnNBRK/qrbnNBRQ w KQkq - 0 1",
            Variant::RacingKings,
        );
        assert_eq!(
            pos.to_fen(),
            "8/8/8/8/8/8/krbnNBRK/qrbnNBRQ w - - 0 1"
        );
    }

    #[test]
    fn three_check_tracks_checks_and_wins_at_zero() {
        let mut pos = position("4k3/8/8/8/8/8/8/4K2R w - - 3+3 0 1", Variant::ThreeCheck);
        assert_eq!(pos.remaining_checks_for(Color::White), Some(RemainingChecks::new(3)));
        assert_eq!(pos.remaining_checks_for(Color::Black), Some(RemainingChecks::new(3)));
        let mv = pos.parse_uci("h1h8").unwrap();
        assert_eq!(pos.san(mv), "Rh8+");
        pos.play(mv).unwrap();
        assert!(pos.is_check());
        assert_eq!(pos.remaining_checks_for(Color::White), Some(RemainingChecks::new(2)));
        assert_eq!(pos.remaining_checks_for(Color::Black), Some(RemainingChecks::new(3)));
        assert_eq!(pos.outcome(), GameOutcome::Ongoing);

        let mut win = position("4k3/8/8/8/8/8/8/4K2R w - - 1+3 0 1", Variant::ThreeCheck);
        assert!(win.to_fen().contains("1+3"));
        let mv = win.parse_uci("h1h8").unwrap();
        assert!(win.san(mv).starts_with("Rh8"));
        win.play(mv).unwrap();
        assert_eq!(win.remaining_checks_for(Color::White), Some(RemainingChecks::new(0)));
        assert_eq!(
            win.outcome(),
            GameOutcome::Win {
                winner: Color::White,
                reason: WinReason::ThreeCheck
            }
        );

        // Pockets/checks FEN round-trip.
        let parsed = GamePosition::from_fen(&win.to_fen()).unwrap();
        assert_eq!(parsed.variant(), Variant::ThreeCheck);
        assert_eq!(parsed.remaining_checks_for(Color::White), Some(RemainingChecks::new(0)));
    }

    #[test]
    fn illegal_moves_and_bad_inputs_are_errors() {
        let mut pos = GamePosition::start(Variant::Standard);
        assert!(pos.play_san("e5").is_err());
        assert!(pos.parse_uci("e2e5").is_err());
        assert!(pos.parse_uci("not-a-move").is_err());
        assert!(GamePosition::from_fen_variant("not a fen", Variant::Standard).is_err());
    }
}
