//! Blindfold calculation training: evaluates a user-entered move list against
//! the real board (including captures, castling, en passant and promotions)
//! and keeps cursor/peek/check state without any UI dependency.

use chess_core::{Color, GamePosition, Move, Role, Square, Variant};
use serde::{Deserialize, Serialize};

pub const CALCULATION_INVALID_SQUARE: &str = "Calculation.Training.InvalidSquare";
pub const CALCULATION_EARLIER_ILLEGAL: &str = "Calculation.Training.EarlierMoveIllegal";
pub const CALCULATION_ILLEGAL_FROM_POSITION: &str = "Calculation.Training.IllegalFromPosition";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawMove {
    pub from: String,
    pub to: String,
    pub promotion: Option<Role>,
    pub role: Option<Role>,
}

impl RawMove {
    pub fn normal(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
            promotion: None,
            role: None,
        }
    }

    pub fn with_promotion(mut self, promotion: Role) -> Self {
        self.promotion = Some(promotion);
        self
    }

    pub fn drop_piece(role: Role, to: impl Into<String>) -> Self {
        Self {
            from: format!("@{}", role_name(role)),
            to: to.into(),
            promotion: None,
            role: Some(role),
        }
    }
}

pub fn role_name(role: Role) -> &'static str {
    match role {
        Role::Pawn => "pawn",
        Role::Knight => "knight",
        Role::Bishop => "bishop",
        Role::Rook => "rook",
        Role::Queen => "queen",
        Role::King => "king",
    }
}

fn role_from_name(name: &str) -> Option<Role> {
    match name.trim().to_ascii_lowercase().as_str() {
        "pawn" | "p" => Some(Role::Pawn),
        "knight" | "n" => Some(Role::Knight),
        "bishop" | "b" => Some(Role::Bishop),
        "rook" | "r" => Some(Role::Rook),
        "queen" | "q" => Some(Role::Queen),
        "king" | "k" => Some(Role::King),
        _ => None,
    }
}

fn role_letter(role: Role) -> char {
    match role {
        Role::Pawn => 'p',
        Role::Knight => 'n',
        Role::Bishop => 'b',
        Role::Rook => 'r',
        Role::Queen => 'q',
        Role::King => 'k',
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CalcLineError {
    InvalidSquare,
    EarlierMoveIllegal,
    IllegalFromPosition,
}

impl CalcLineError {
    pub const fn key(self) -> &'static str {
        match self {
            CalcLineError::InvalidSquare => CALCULATION_INVALID_SQUARE,
            CalcLineError::EarlierMoveIllegal => CALCULATION_EARLIER_ILLEGAL,
            CalcLineError::IllegalFromPosition => CALCULATION_ILLEGAL_FROM_POSITION,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalcMoveEntry {
    pub from: String,
    pub to: String,
    pub uci: String,
    pub san: String,
    pub legal: bool,
    pub error: Option<CalcLineError>,
    pub resulting_fen: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalcLineEvaluation {
    pub entries: Vec<CalcMoveEntry>,
    pub final_fen: String,
    pub all_legal: bool,
    pub illegal_count: u32,
    pub turn: Color,
}

fn parse_variant(variant: Option<&str>) -> Option<Variant> {
    variant.and_then(Variant::from_name)
}

/// Evaluates a calculation line on the real board, mirroring the UI's
/// `evaluateCalculatedLine`. Illegal moves are recorded and set a `broken`
/// latch for each following entry, which reports `EarlierMoveIllegal`.
pub fn evaluate_calculated_line(
    start_fen: &str,
    raw_moves: &[RawMove],
) -> CalcLineEvaluation {
    evaluate_calculated_line_variant(start_fen, raw_moves, None)
}

pub fn evaluate_calculated_line_variant(
    start_fen: &str,
    raw_moves: &[RawMove],
    variant: Option<&str>,
) -> CalcLineEvaluation {
    let parsed = match parse_variant(variant) {
        Some(variant) => GamePosition::from_fen_variant(start_fen, variant),
        None => GamePosition::from_fen(start_fen),
    };
    let Ok(mut pos) = parsed else {
        return CalcLineEvaluation {
            entries: Vec::new(),
            final_fen: start_fen.to_owned(),
            all_legal: false,
            illegal_count: 0,
            turn: Color::White,
        };
    };

    let mut entries = Vec::new();
    let mut broken = false;
    let mut illegal_count = 0u32;

    for raw in raw_moves {
        let attempted = if raw.role.is_some() {
            format!("{}@{}", raw.from.trim_start_matches('@'), raw.to)
        } else {
            format!("{}{}", raw.from, raw.to)
        };
        let current_fen = pos.to_fen();
        let to_sq = raw.to.parse::<Square>().ok();
        if to_sq.is_none() || broken {
            illegal_count += 1;
            entries.push(CalcMoveEntry {
                from: raw.from.clone(),
                to: raw.to.clone(),
                uci: attempted.clone(),
                san: attempted,
                legal: false,
                error: Some(if broken {
                    CalcLineError::EarlierMoveIllegal
                } else {
                    CalcLineError::InvalidSquare
                }),
                resulting_fen: current_fen,
            });
            continue;
        }
        let to_sq = to_sq.expect("checked above");

        let move_result: Result<Move, ()> = if let Some(role) = raw.role {
            let uci = format!("{}@{}", role_letter(role).to_ascii_uppercase(), to_sq);
            pos.parse_uci(&uci).map_err(|_| ())
        } else {
            let from_sq = raw.from.parse::<Square>().ok();
            let Some(from_sq) = from_sq else {
                illegal_count += 1;
                entries.push(CalcMoveEntry {
                    from: raw.from.clone(),
                    to: raw.to.clone(),
                    uci: attempted.clone(),
                    san: attempted,
                    legal: false,
                    error: Some(CalcLineError::InvalidSquare),
                    resulting_fen: current_fen,
                });
                continue;
            };
            let needs_promo = pos
                .piece_at(from_sq)
                .is_some_and(|piece| piece.role == Role::Pawn)
                && matches!(to_sq.rank().to_u32(), 0 | 7);
            let promotion = if needs_promo {
                raw.promotion.unwrap_or(Role::Queen)
            } else {
                Role::Queen
            };
            let suffix = if needs_promo {
                role_letter(promotion).to_string()
            } else {
                String::new()
            };
            let uci = format!("{}{}{}", from_sq, to_sq, suffix);
            pos.parse_uci(&uci).map_err(|_| ())
        };

        let Ok(mv) = move_result else {
            broken = true;
            illegal_count += 1;
            entries.push(CalcMoveEntry {
                from: raw.from.clone(),
                to: raw.to.clone(),
                uci: attempted.clone(),
                san: format!("{}-{}?", raw.from, raw.to),
                legal: false,
                error: Some(CalcLineError::IllegalFromPosition),
                resulting_fen: current_fen,
            });
            continue;
        };

        if !pos.is_legal(mv) {
            broken = true;
            illegal_count += 1;
            entries.push(CalcMoveEntry {
                from: raw.from.clone(),
                to: raw.to.clone(),
                uci: attempted.clone(),
                san: format!("{}-{}?", raw.from, raw.to),
                legal: false,
                error: Some(CalcLineError::IllegalFromPosition),
                resulting_fen: current_fen,
            });
            continue;
        }

        let san = pos.san(mv);
        let uci = pos.uci(mv);
        pos.play_unchecked(mv);
        entries.push(CalcMoveEntry {
            from: raw.from.clone(),
            to: raw.to.clone(),
            uci,
            san,
            legal: true,
            error: None,
            resulting_fen: pos.to_fen(),
        });
    }

    CalcLineEvaluation {
        entries,
        final_fen: pos.to_fen(),
        all_legal: illegal_count == 0,
        illegal_count,
        turn: pos.turn(),
    }
}

/// `1. e4 e5 2. Nf3` copyable notation for the calculated line.
pub fn format_calculated_line(entries: &[CalcMoveEntry]) -> String {
    entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            if index % 2 == 0 {
                format!("{}. {}", index / 2 + 1, entry.san)
            } else {
                entry.san.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Parses a drop role name used by the pocket rail (`queen`, `rook`, ...).
pub fn parse_calculation_role(name: &str) -> Option<Role> {
    role_from_name(name)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalcCheckStatus {
    Empty,
    AllLegal(usize),
    IllegalFound(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalculationTrainingState {
    pub start_fen: String,
    pub variant: Option<String>,
    pub raw_moves: Vec<RawMove>,
    pub cursor: usize,
    pub checked: bool,
    pub peek_board: bool,
    pub drop_role: Option<Role>,
}

impl CalculationTrainingState {
    pub fn new(start_fen: impl Into<String>, variant: Option<String>) -> Self {
        Self {
            start_fen: start_fen.into(),
            variant,
            raw_moves: Vec::new(),
            cursor: 0,
            checked: false,
            peek_board: false,
            drop_role: None,
        }
    }

    pub fn evaluate(&self) -> CalcLineEvaluation {
        evaluate_calculated_line_variant(
            &self.start_fen,
            &self.raw_moves,
            self.variant.as_deref(),
        )
    }

    pub fn current_real_fen(&self, evaluated: &CalcLineEvaluation) -> String {
        if self.cursor == 0 {
            self.start_fen.clone()
        } else {
            evaluated
                .entries
                .get(self.cursor - 1)
                .map(|entry| entry.resulting_fen.clone())
                .unwrap_or_else(|| self.start_fen.clone())
        }
    }

    pub fn current_turn(&self, evaluated: &CalcLineEvaluation) -> Color {
        if self.cursor == 0 {
            GamePosition::from_fen(&self.start_fen)
                .map(|pos| pos.turn())
                .unwrap_or(Color::White)
        } else {
            evaluated
                .entries
                .get(self.cursor - 1)
                .and_then(|entry| GamePosition::from_fen(&entry.resulting_fen).ok())
                .map(|pos| pos.turn())
                .unwrap_or(Color::White)
        }
    }

    pub fn push_raw_move(&mut self, mv: RawMove) {
        self.raw_moves.truncate(self.cursor);
        self.raw_moves.push(mv);
        self.cursor = self.raw_moves.len();
        self.checked = false;
    }

    pub fn push_drop(&mut self, role: Role, to: impl Into<String>) {
        self.push_raw_move(RawMove::drop_piece(role, to));
        self.drop_role = None;
    }

    pub fn step_back(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub fn step_forward(&mut self) {
        self.cursor = (self.cursor + 1).min(self.raw_moves.len());
    }

    pub fn first(&mut self) {
        self.cursor = 0;
    }

    pub fn remove_last(&mut self) {
        let next_len = self.cursor.saturating_sub(1);
        self.raw_moves.truncate(next_len);
        self.cursor = next_len;
        self.checked = false;
    }

    pub fn reset(&mut self) {
        self.raw_moves.clear();
        self.cursor = 0;
        self.checked = false;
        self.peek_board = false;
    }

    pub fn check_legality(&mut self) -> (CalcCheckStatus, CalcLineEvaluation) {
        self.checked = true;
        let evaluated = self.evaluate();
        let status = if self.raw_moves.is_empty() {
            CalcCheckStatus::Empty
        } else if evaluated.all_legal {
            CalcCheckStatus::AllLegal(self.raw_moves.len())
        } else {
            CalcCheckStatus::IllegalFound(evaluated.illegal_count)
        };
        (status, evaluated)
    }

    pub fn copy_line(&self) -> String {
        format_calculated_line(&self.evaluate().entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

    #[test]
    fn evaluates_legal_line_and_notation() {
        let moves = vec![
            RawMove::normal("e2", "e4"),
            RawMove::normal("e7", "e5"),
            RawMove::normal("g1", "f3"),
        ];
        let evaluated = evaluate_calculated_line(START, &moves);
        assert!(evaluated.all_legal);
        assert_eq!(evaluated.illegal_count, 0);
        assert_eq!(evaluated.entries.len(), 3);
        assert_eq!(evaluated.entries[0].san, "e4");
        assert_eq!(evaluated.entries[1].san, "e5");
        assert_eq!(evaluated.entries[2].san, "Nf3");
        assert_eq!(evaluated.entries[2].uci, "g1f3");
        assert_eq!(evaluated.turn, Color::Black);
        assert_eq!(format_calculated_line(&evaluated.entries), "1. e4 e5 2. Nf3");
        assert_eq!(evaluated.entries[2].resulting_fen, evaluated.final_fen);
    }

    #[test]
    fn marks_illegal_moves_and_following_entries() {
        let moves = vec![
            RawMove::normal("e2", "e4"),
            RawMove::normal("e7", "e5"),
            RawMove::normal("d2", "d5"),
            RawMove::normal("z9", "e5"),
            RawMove::normal("a2", "a3"),
        ];
        let evaluated = evaluate_calculated_line(START, &moves);
        assert!(!evaluated.all_legal);
        assert_eq!(evaluated.illegal_count, 3);
        assert!(evaluated.entries[0].legal);
        assert!(evaluated.entries[1].legal);
        assert!(!evaluated.entries[2].legal);
        assert_eq!(evaluated.entries[2].error, Some(CalcLineError::IllegalFromPosition));
        assert_eq!(evaluated.entries[2].san, "d2-d5?");
        assert!(!evaluated.entries[3].legal);
        assert_eq!(evaluated.entries[3].error, Some(CalcLineError::EarlierMoveIllegal));
        assert!(!evaluated.entries[4].legal);
        assert_eq!(evaluated.entries[4].error, Some(CalcLineError::EarlierMoveIllegal));
        assert_eq!(evaluated.entries[3].resulting_fen, evaluated.entries[2].resulting_fen);
        assert_eq!(evaluated.final_fen, evaluated.entries[1].resulting_fen);
    }

    #[test]
    fn auto_promotes_to_queen_or_uses_selected_role() {
        let fen = "4k3/P7/8/8/8/8/8/4K3 w - - 0 1";
        let auto = evaluate_calculated_line(fen, &[RawMove::normal("a7", "a8")]);
        assert!(auto.entries[0].legal);
        assert_eq!(auto.entries[0].uci, "a7a8q");
        assert_eq!(auto.entries[0].san, "a8=Q+");
        let knight = evaluate_calculated_line(
            fen,
            &[RawMove::normal("a7", "a8").with_promotion(Role::Knight)],
        );
        assert_eq!(knight.entries[0].uci, "a7a8n");
        assert_eq!(knight.entries[0].san, "a8=N");
    }

    #[test]
    fn state_cursor_peek_and_remove_behaviour() {
        let mut state = CalculationTrainingState::new(START, None);
        state.push_raw_move(RawMove::normal("e2", "e4"));
        state.push_raw_move(RawMove::normal("e7", "e5"));
        assert_eq!(state.cursor, 2);
        let evaluated = state.evaluate();
        assert!(state.current_real_fen(&evaluated).contains("4P3"));
        state.step_back();
        assert_eq!(state.cursor, 1);
        assert_eq!(state.current_real_fen(&evaluated).split(' ').nth(1), Some("b"));
        state.push_raw_move(RawMove::normal("d2", "d4"));
        assert_eq!(state.raw_moves.len(), 2);
        assert_eq!(state.raw_moves[1].from, "d2");
        assert!(!state.checked);
        let (status, _) = state.check_legality();
        assert_eq!(status, CalcCheckStatus::IllegalFound(1));
        state.peek_board = true;
        state.remove_last();
        assert_eq!(state.raw_moves.len(), 1);
        assert!(!state.checked);
        state.reset();
        assert!(state.raw_moves.is_empty());
        assert!(!state.peek_board);
        assert_eq!(state.check_legality().0, CalcCheckStatus::Empty);
        assert_eq!(parse_calculation_role("queen"), Some(Role::Queen));
    }

    #[test]
    fn invalid_start_fen_returns_empty_evaluation() {
        let evaluated = evaluate_calculated_line("not a fen", &[RawMove::normal("e2", "e4")]);
        assert!(evaluated.entries.is_empty());
        assert!(!evaluated.all_legal);
        assert_eq!(evaluated.illegal_count, 0);
        assert_eq!(evaluated.final_fen, "not a fen");
        assert_eq!(evaluated.turn, Color::White);
    }
}
