use shakmaty::{
    fen::Fen,
    san::{San, SanPlus},
    uci::UciMove,
    variant::{Variant, VariantPosition},
    Bitboard, CastlingMode, Color, EnPassantMode, KnownOutcome, Outcome, Position, Role, Square,
};

use super::types::EngineOption;
use crate::error::Error;

/// Unified position wrapper supporting every Lichess variant (and Chess960,
/// which is standard chess with Chess960 castling rights).
#[derive(Clone, Debug)]
pub struct GamePosition {
    pos: VariantPosition,
    variant: Variant,
}

impl GamePosition {
    #[cfg(test)]
    pub fn parse_fen(fen: &str, antichess: bool) -> Result<Self, Error> {
        Self::parse_fen_with_variant(
            fen,
            if antichess {
                Variant::Antichess
            } else {
                Variant::Chess
            },
        )
    }

    pub fn parse_fen_with_variant(fen: &str, variant: Variant) -> Result<Self, Error> {
        let fen: Fen = fen.parse()?;
        let mut setup = fen.as_setup().clone();
        if matches!(variant, Variant::Antichess | Variant::RacingKings) {
            // These variants have no castling; tolerate standard FEN castling rights.
            setup.castling_rights = Bitboard::EMPTY;
        }
        let mode = CastlingMode::detect(&setup);
        match VariantPosition::from_setup(variant, setup, mode) {
            Ok(pos) => Ok(Self { pos, variant }),
            Err(e) => Ok(Self {
                pos: e.ignore_too_much_material()?,
                variant,
            }),
        }
    }

    pub fn variant(&self) -> Variant {
        self.variant
    }

    pub fn is_antichess(&self) -> bool {
        self.variant == Variant::Antichess
    }

    pub fn as_position(&self) -> &VariantPosition {
        &self.pos
    }

    pub fn turn(&self) -> Color {
        self.pos.turn()
    }

    pub fn halfmoves(&self) -> u32 {
        self.pos.halfmoves()
    }

    pub fn legal_moves_len(&self) -> usize {
        self.pos.legal_moves().len()
    }

    pub fn to_fen_string(&self) -> String {
        Fen::from_position(&self.pos, EnPassantMode::Legal).to_string()
    }

    pub fn position_key(&self) -> String {
        let full = self.to_fen_string();
        full.split_whitespace().take(4).collect::<Vec<_>>().join(" ")
    }

    pub fn uci_to_san_and_play(&mut self, uci: &UciMove) -> Result<SanPlus, Error> {
        let mv = uci.to_move(&self.pos)?;
        Ok(SanPlus::from_move_and_play_unchecked(&mut self.pos, mv))
    }

    pub fn uci_to_san_preview(&self, uci: &UciMove) -> Result<SanPlus, Error> {
        let mut clone = self.clone();
        clone.uci_to_san_and_play(uci)
    }

    pub fn is_valid_uci(&self, uci: &UciMove) -> bool {
        uci.to_move(&self.pos).is_ok()
    }

    pub fn play_uci(&mut self, uci: &UciMove) -> Result<(), Error> {
        let mv = uci.to_move(&self.pos)?;
        self.pos.play_unchecked(mv);
        Ok(())
    }

    /// Plays a SAN move, returning its role and destination square.
    pub fn play_san(&mut self, san: &str) -> Result<(Role, Square), Error> {
        let san = San::from_ascii(san.as_bytes())?;
        let mv = san.to_move(&self.pos)?;
        let role = mv.role();
        let to = mv.to();
        self.pos.play_unchecked(mv);
        Ok((role, to))
    }

    pub fn is_checkmate(&self) -> bool {
        !self.is_antichess() && self.pos.is_checkmate()
    }

    pub fn is_stalemate(&self) -> bool {
        !self.is_antichess() && self.pos.is_stalemate()
    }

    pub fn is_insufficient_material(&self) -> bool {
        self.pos.is_insufficient_material()
    }

    pub fn is_game_over(&self) -> bool {
        self.variant_outcome().is_some() || self.pos.legal_moves().is_empty()
    }

    pub fn variant_outcome(&self) -> Option<KnownOutcome> {
        if self.is_antichess() {
            // In Giveaway the side that loses all pieces wins, and a
            // stalemated player also wins (unlike standard chess).
            if self.pos.board().by_color(Color::White).is_empty() {
                return Some(KnownOutcome::Decisive {
                    winner: Color::White,
                });
            }
            if self.pos.board().by_color(Color::Black).is_empty() {
                return Some(KnownOutcome::Decisive {
                    winner: Color::Black,
                });
            }
            if self.pos.legal_moves().is_empty() {
                return Some(KnownOutcome::Decisive {
                    winner: self.pos.turn(),
                });
            }
            return if self.pos.is_insufficient_material() {
                Some(KnownOutcome::Draw)
            } else {
                None
            };
        }
        match self.pos.outcome() {
            Outcome::Known(known) => Some(known),
            Outcome::Unknown => None,
        }
    }
}

/// Maps app/engine variant names (Lichess names, UCI names and aliases) to a
/// shakmaty variant. Giveaway is the app's name for Antichess.
pub fn variant_from_name(name: &str) -> Option<Variant> {
    let trimmed = name.trim();
    if trimmed.eq_ignore_ascii_case("giveaway")
        || trimmed.eq_ignore_ascii_case("giveaway chess")
        || trimmed.eq_ignore_ascii_case("giveaway (antichess)")
        || trimmed.eq_ignore_ascii_case("suicide")
    {
        return Some(Variant::Antichess);
    }
    Variant::from_ascii(trimmed.as_bytes()).ok()
}

pub fn variant_from_options(options: &[EngineOption]) -> Variant {
    options
        .iter()
        .find_map(|option| {
            if option.name.eq_ignore_ascii_case("UCI_Variant") {
                variant_from_name(&option.value)
            } else {
                None
            }
        })
        .unwrap_or(Variant::Chess)
}

#[cfg(test)]
pub fn is_antichess_option_value(name: &str, value: &str) -> bool {
    name.eq_ignore_ascii_case("UCI_Variant")
        && variant_from_name(value) == Some(Variant::Antichess)
}

pub fn parse_fen_to_position(fen: &str) -> Result<shakmaty::Chess, Error> {
    let fen: Fen = fen.parse()?;
    let setup = fen.as_setup().clone();
    let castling_mode = CastlingMode::detect(&setup);
    match setup.position(castling_mode) {
        Ok(p) => Ok(p),
        Err(e) => Ok(e.ignore_too_much_material()?),
    }
}

pub fn parse_game_position_and_apply_moves(
    fen: &str,
    moves: &[String],
    variant: Variant,
) -> Result<GamePosition, Error> {
    let mut pos = GamePosition::parse_fen_with_variant(fen, variant)?;
    for m in moves {
        let uci = UciMove::from_ascii(m.as_bytes())?;
        pos.play_uci(&uci)?;
    }
    Ok(pos)
}

pub fn normalize_uci_moves_for_fen(
    fen: &str,
    moves: &[String],
    variant: Variant,
) -> Result<Vec<String>, Error> {
    let mut pos = GamePosition::parse_fen_with_variant(fen, variant)?;
    let castling_mode = pos.as_position().castles().mode();
    let mut normalized_moves = Vec::with_capacity(moves.len());
    for m in moves {
        let uci = UciMove::from_ascii(m.as_bytes())?;
        let mv = uci.to_move(pos.as_position())?;
        normalized_moves.push(UciMove::from_move(mv, castling_mode).to_string());
        pos.play_uci(&uci)?;
    }
    Ok(normalized_moves)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAPTURE_ONLY_FEN: &str = "4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1";
    const STANDARD_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

    #[test]
    fn recognizes_antichess_variant_option() {
        assert!(is_antichess_option_value("UCI_Variant", "antichess"));
        assert!(is_antichess_option_value("uci_variant", "Giveaway"));
        assert!(!is_antichess_option_value("UCI_Variant", "chess"));
    }

    #[test]
    fn antichess_position_enforces_mandatory_capture() {
        let pos = GamePosition::parse_fen(CAPTURE_ONLY_FEN, true).unwrap();
        assert_eq!(pos.legal_moves_len(), 1);
    }

    #[test]
    fn standard_position_is_parsed_as_standard() {
        let pos = GamePosition::parse_fen(STANDARD_FEN, false).unwrap();
        assert_eq!(pos.variant(), Variant::Chess);
        assert!(!pos.is_antichess());
    }

    #[test]
    fn antichess_positions_standard_chess_rejects_still_normalize() {
        // Two white kings are legal after antichess promotions but not in standard chess.
        let fen = "4k3/8/8/8/8/8/8/K1K5 w - - 0 1";
        let moves = vec!["a1b1".to_string()];
        assert!(normalize_uci_moves_for_fen(fen, &moves, Variant::Chess).is_err());
        assert_eq!(
            normalize_uci_moves_for_fen(fen, &moves, Variant::Antichess).unwrap(),
            moves
        );
    }

    #[test]
    fn antichess_ignores_standard_castling_rights() {
        assert!(GamePosition::parse_fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1", true).is_ok());
    }

    #[test]
    fn racing_kings_ignores_standard_castling_rights() {
        assert!(GamePosition::parse_fen_with_variant(
            "8/8/8/8/8/8/krbnNBRK/qrbnNBRQ w KQkq - 0 1",
            Variant::RacingKings
        )
        .is_ok());
    }

    #[test]
    fn antichess_stalemate_is_a_win_for_the_stalemated_side() {
        // White's only piece is a blocked pawn, so White has no legal move.
        let game = GamePosition::parse_fen("8/8/8/8/8/p7/P7/8 w - - 0 1", true).unwrap();
        assert!(matches!(
            game.variant_outcome(),
            Some(KnownOutcome::Decisive {
                winner: Color::White
            })
        ));
    }

    #[test]
    fn parses_every_lichess_variant_start_position() {
        for variant in Variant::ALL {
            let fen = Fen::from_position(&VariantPosition::new(variant), EnPassantMode::Legal)
                .to_string();
            assert!(
                GamePosition::parse_fen_with_variant(&fen, variant).is_ok(),
                "failed to parse {variant:?}: {fen}"
            );
        }
    }
}
