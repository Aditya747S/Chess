//! Engine score values and the shared evaluation helpers from v0.3.3
//! `src/utils/score.ts`.
//!
//! Perspective conventions preserved from v0.3.3:
//! - `GameReport` engine lines are White-relative before `to_mover_score`.
//! - `annotatedPgn` and `autoAnalysis` line scores are side-to-move relative.
//! - `BestMoves` from the backend are White-relative.
//!
//! The helpers here intentionally keep the same input contract as the TS code.

use chess_core::{Color, GamePosition, Variant};
use serde::{Deserialize, Serialize};

/// Score value matching the app's bindings (`{ type: "cp" | "mate" | "dtz", value }`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "lowercase")]
pub enum ScoreValue {
    Cp(i32),
    Mate(i32),
    Dtz(i32),
}

impl ScoreValue {
    pub const fn value(self) -> i32 {
        match self {
            Self::Cp(value) | Self::Mate(value) | Self::Dtz(value) => value,
        }
    }

    pub const fn is_mate(self) -> bool {
        matches!(self, Self::Mate(_))
    }

    pub fn negate(self) -> Self {
        match self {
            Self::Cp(value) => Self::Cp(-value),
            Self::Mate(value) => Self::Mate(-value),
            Self::Dtz(value) => Self::Dtz(-value),
        }
    }

    /// Reverses the perspective when `color` is Black.
    pub fn from_perspective(self, color: Color) -> Self {
        if color.is_white() { self } else { self.negate() }
    }
}

impl From<engine::Score> for ScoreValue {
    fn from(score: engine::Score) -> Self {
        match score {
            engine::Score::Cp(value) => Self::Cp(value),
            engine::Score::Mate(value) => Self::Mate(value),
        }
    }
}

impl From<ScoreValue> for Option<engine::Score> {
    fn from(score: ScoreValue) -> Self {
        match score {
            ScoreValue::Cp(value) => Some(engine::Score::Cp(value)),
            ScoreValue::Mate(value) => Some(engine::Score::Mate(value)),
            ScoreValue::Dtz(_) => None,
        }
    }
}

pub const CP_CEILING: i32 = 1000;
pub const MATE_CP: i32 = 10_000;
pub const MATE_STEP: i32 = 10;

/// Text for a score in the app's notation (`+0.30`, `-M3`, `DTZ4`).
pub fn format_score_precision(score: ScoreValue, precision: usize) -> String {
    let value = score.value();
    match score {
        ScoreValue::Cp(_) => {
            let magnitude = format!("{:.*}", precision, f64::from(value.abs()) / 100.0);
            if value > 0 {
                format!("+{magnitude}")
            } else if value < 0 {
                format!("-{magnitude}")
            } else {
                magnitude
            }
        }
        ScoreValue::Mate(_) => {
            let text = format!("M{}", value.abs());
            if value > 0 {
                format!("+{text}")
            } else if value < 0 {
                format!("-{text}")
            } else {
                text
            }
        }
        ScoreValue::Dtz(_) => format!("DTZ{}", value.abs()),
    }
}

/// `formatScore(score, precision = 2)`.
pub fn format_score(score: ScoreValue) -> String {
    format_score_precision(score, 2)
}

/// Win probability in percent for a centipawn evaluation.
pub fn get_win_chance(centipawns: f64) -> f64 {
    50.0 + 50.0 * (2.0 / (1.0 + (-0.00368208 * centipawns).exp()) - 1.0)
}

/// A mate-aware centipawn fold matching `scoreToCp`: mate 0 is a loss for the
/// side to move, closer mates score larger magnitudes, and the sign is kept.
pub fn score_to_cp(score: ScoreValue) -> i32 {
    match score {
        ScoreValue::Mate(0) => -MATE_CP,
        ScoreValue::Mate(mate) => {
            let distance = mate.abs().min(99);
            let magnitude = MATE_CP - distance * MATE_STEP;
            if mate > 0 { magnitude } else { -magnitude }
        }
        ScoreValue::Cp(cp) | ScoreValue::Dtz(cp) => cp,
    }
}

/// Lichess-style accuracy from centipawns before and after a move.
pub fn move_accuracy(before_cp: f64, after_cp: f64) -> f64 {
    let drop = get_win_chance(before_cp) - get_win_chance(after_cp);
    (103.1668 * (-0.04354 * drop).exp() - 3.1669 + 1.0).clamp(0.0, 100.0)
}

/// Mate 0 has no sign in the stored score; resolve the winner from the
/// position without changing the stored value.
pub fn resolve_mate_score(
    score: ScoreValue,
    fen: &str,
    variant: Option<Variant>,
) -> ScoreValue {
    if score != ScoreValue::Mate(0) {
        return score;
    }
    let parsed = match variant {
        Some(variant) => GamePosition::from_fen_variant(fen, variant),
        None => GamePosition::from_fen(fen),
    };
    let Ok(position) = parsed else {
        return score;
    };
    if !position.is_checkmate() {
        return score;
    }
    ScoreValue::Mate(if position.turn().is_white() { -1 } else { 1 })
}

/// `normalizeScore`: flip to `color`'s perspective, fold mate to ±1000 and
/// clamp.
pub fn normalize_score(score: ScoreValue, color: Color) -> i32 {
    let mut cp = score.value();
    if color.is_black() {
        cp = -cp;
    }
    if score.is_mate() {
        cp = CP_CEILING * cp.signum();
    }
    cp.clamp(-CP_CEILING, CP_CEILING)
}

fn normalize_scores(prev: ScoreValue, next: ScoreValue, color: Color) -> (i32, i32) {
    (
        normalize_score(prev, color),
        normalize_score(next, color),
    )
}

/// `getAccuracy` from `score.ts`.
pub fn get_accuracy(prev: ScoreValue, next: ScoreValue, color: Color) -> f64 {
    let (prev_cp, next_cp) = normalize_scores(prev, next, color);
    (103.1668
        * (-0.04354
            * (get_win_chance(f64::from(prev_cp)) - get_win_chance(f64::from(next_cp))))
        .exp()
        - 3.1669
        + 1.0)
        .clamp(0.0, 100.0)
}

/// `getCPLoss` from `score.ts`.
pub fn get_cp_loss(prev: ScoreValue, next: ScoreValue, color: Color) -> i32 {
    let (prev_cp, next_cp) = normalize_scores(prev, next, color);
    (prev_cp - next_cp).max(0)
}

/// `getAnnotation` from `score.ts`: returns the NAG glyph or `""`.
pub fn get_annotation(
    prevprev: Option<ScoreValue>,
    prev: Option<ScoreValue>,
    next: ScoreValue,
    color: Color,
    prev_moves: &[crate::model::EngineLine],
    is_sacrifice: bool,
    played_san: Option<&str>,
) -> &'static str {
    let zero = ScoreValue::Cp(0);
    let (prev_cp, next_cp) = normalize_scores(prev.unwrap_or(zero), next, color);
    let win_chance_diff = get_win_chance(f64::from(prev_cp)) - get_win_chance(f64::from(next_cp));

    if win_chance_diff > 20.0 {
        return "??";
    }
    if win_chance_diff > 10.0 {
        return "?";
    }
    if win_chance_diff > 5.0 {
        return "?!";
    }

    if prev_moves.len() > 1 {
        let (prev_move_cp, second_move_cp) = normalize_scores(
            prev_moves[0].score,
            prev_moves[1].score,
            color,
        );
        let first_san = prev_moves[0].san_moves.first().map(String::as_str);
        if get_win_chance(f64::from(prev_move_cp)) - get_win_chance(f64::from(second_move_cp))
            > 10.0
            && played_san.is_some()
            && played_san == first_san
        {
            let (before_cp, after_cp) =
                normalize_scores(prevprev.unwrap_or(zero), prev_moves[0].score, color);
            if is_sacrifice {
                return "!!";
            }
            if get_win_chance(f64::from(after_cp)) - get_win_chance(f64::from(before_cp)) > 5.0 {
                return "!";
            }
        } else if is_sacrifice && next_cp > -200 {
            return "!?";
        }
    }
    ""
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_scores_like_v033() {
        assert_eq!(format_score(ScoreValue::Cp(50)), "+0.50");
        assert_eq!(format_score(ScoreValue::Cp(-50)), "-0.50");
        assert_eq!(format_score(ScoreValue::Cp(0)), "0.00");
        assert_eq!(format_score(ScoreValue::Mate(5)), "+M5");
        assert_eq!(format_score(ScoreValue::Mate(-5)), "-M5");
        assert_eq!(format_score(ScoreValue::Mate(0)), "M0");
        assert_eq!(format_score(ScoreValue::Dtz(-4)), "DTZ4");
        assert_eq!(format_score_precision(ScoreValue::Cp(123), 1), "+1.2");
    }

    #[test]
    fn win_chance_and_cp_normalization() {
        assert!((get_win_chance(0.0) - 50.0).abs() < 1e-9);
        assert!((get_win_chance(100.0) - 59.1).abs() < 0.2);
        assert!((get_win_chance(-500.0) - 13.69).abs() < 0.2);

        assert_eq!(normalize_score(ScoreValue::Cp(1500), Color::White), 1000);
        assert_eq!(normalize_score(ScoreValue::Cp(-1500), Color::White), -1000);
        assert_eq!(normalize_score(ScoreValue::Cp(1500), Color::Black), -1000);
        assert_eq!(normalize_score(ScoreValue::Mate(3), Color::White), 1000);
        assert_eq!(normalize_score(ScoreValue::Mate(-3), Color::Black), 1000);
        assert_eq!(normalize_score(ScoreValue::Mate(0), Color::White), 0);
    }

    #[test]
    fn score_to_cp_ranks_mates_and_handles_mate_zero() {
        assert_eq!(score_to_cp(ScoreValue::Cp(120)), 120);
        assert_eq!(score_to_cp(ScoreValue::Cp(-120)), -120);
        assert!(score_to_cp(ScoreValue::Mate(1)) > 9000);
        assert!(score_to_cp(ScoreValue::Mate(3)) < score_to_cp(ScoreValue::Mate(1)));
        assert!(score_to_cp(ScoreValue::Mate(-2)) < -9000);
        assert_eq!(score_to_cp(ScoreValue::Mate(0)), -10000);
    }

    #[test]
    fn accuracy_and_cp_loss_match_score_ts() {
        assert_eq!(
            get_accuracy(ScoreValue::Cp(0), ScoreValue::Cp(0), Color::White),
            100.0
        );
        assert!(
            (get_accuracy(
                ScoreValue::Cp(0),
                ScoreValue::Cp(-500),
                Color::White
            ) - 19.07)
                .abs()
                < 0.2
        );
        assert_eq!(
            get_cp_loss(ScoreValue::Cp(0), ScoreValue::Cp(50), Color::Black),
            50
        );
        assert_eq!(
            get_cp_loss(
                ScoreValue::Mate(-1),
                ScoreValue::Cp(0),
                Color::Black
            ),
            1000
        );
        assert_eq!(
            move_accuracy(0.0, 0.0),
            100.0
        );
    }

    #[test]
    fn annotations_follow_win_chance_thresholds() {
        let empty: Vec<crate::model::EngineLine> = Vec::new();
        assert_eq!(
            get_annotation(None, None, ScoreValue::Cp(-500), Color::White, &empty, false, None),
            "??"
        );
        assert_eq!(
            get_annotation(None, None, ScoreValue::Cp(500), Color::Black, &empty, false, None),
            "??"
        );
        assert_eq!(
            get_annotation(None, None, ScoreValue::Cp(-200), Color::White, &empty, false, None),
            "?"
        );
        assert_eq!(
            get_annotation(None, None, ScoreValue::Cp(100), Color::Black, &empty, false, None),
            "?!"
        );
        assert_eq!(
            get_annotation(None, None, ScoreValue::Cp(-50), Color::White, &empty, false, None),
            ""
        );
    }

    #[test]
    fn annotations_detect_blunder_sacrifice_and_great_move() {
        use crate::model::EngineLine;
        let lines = vec![
            EngineLine {
                score: ScoreValue::Cp(400),
                san_moves: vec!["Qh4".into()],
                ..EngineLine::default()
            },
            EngineLine {
                score: ScoreValue::Cp(100),
                san_moves: vec!["Nf3".into()],
                ..EngineLine::default()
            },
        ];
        assert_eq!(
            get_annotation(
                Some(ScoreValue::Cp(0)),
                Some(ScoreValue::Cp(200)),
                ScoreValue::Cp(200),
                Color::White,
                &lines,
                true,
                Some("Qh4")
            ),
            "!!"
        );
        assert_eq!(
            get_annotation(
                Some(ScoreValue::Cp(0)),
                Some(ScoreValue::Cp(200)),
                ScoreValue::Cp(200),
                Color::White,
                &lines,
                false,
                Some("Qh4")
            ),
            "!"
        );
    }

    #[test]
    fn income_mate_zero_resolves_from_position() {
        let mate = "7k/6Q1/5K2/8/8/8/8/8 b - - 0 1";
        assert_eq!(
            resolve_mate_score(ScoreValue::Mate(0), mate, None),
            ScoreValue::Mate(1)
        );
        let not_mate = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        assert_eq!(
            resolve_mate_score(ScoreValue::Mate(0), not_mate, None),
            ScoreValue::Mate(0)
        );
        assert_eq!(
            resolve_mate_score(
                ScoreValue::Mate(0),
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR[Q] w - - 0 1",
                Some(Variant::Crazyhouse)
            ),
            ScoreValue::Mate(0)
        );
    }
}
