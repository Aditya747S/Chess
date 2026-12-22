use serde::{Deserialize, Serialize};
use shakmaty::{variant::Variant, Color, Role};
use specta::Type;

use crate::engine::{variant_from_name, GamePosition};

const CP_CEILING: f64 = 1000.0;
/// TS `INITIAL_SCORE` centipawns, used as the evaluation before the first move.
const INITIAL_CP: i32 = 15;

#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct InsightGameInput {
    pub id: i64,
    pub moves: String,
    pub fen: String,
    pub variant: Option<String>,
}

/// Mirrors the TS `ScoreValue` (`{ type: "cp" | "mate", value }`).
#[derive(Debug, Clone, Serialize, Type)]
pub struct InsightScore {
    #[serde(rename = "type")]
    pub score_type: String,
    pub value: i32,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct InsightPly {
    pub ply: u32,
    pub color: String,
    pub san: String,
    pub eval_after: Option<InsightScore>,
    pub quality: Option<String>,
    pub clock_sec: Option<f64>,
    pub piece: String,
    pub to_square: Option<String>,
    pub phase: String,
    pub cp_loss: Option<f64>,
    pub accuracy: Option<f64>,
    pub win_chance_after: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct InsightGamePlies {
    pub id: i64,
    pub plies: Vec<InsightPly>,
}

struct RawPly {
    color: Color,
    san: String,
    quality: Option<String>,
    eval_after: Option<InsightScore>,
    clock_sec: Option<f64>,
}

fn is_result_token(token: &str) -> bool {
    matches!(token, "1-0" | "0-1" | "1/2-1/2" | "*")
}

fn nag_to_quality(token: &str) -> Option<&'static str> {
    Some(match token {
        "$3" | "!!" => "brilliant",
        "$1" | "!" => "good",
        "$5" | "!?" => "interesting",
        "$6" | "?!" => "inaccuracy",
        "$2" | "?" => "mistake",
        "$4" | "??" => "blunder",
        _ => return None,
    })
}

fn split_san_quality(token: &str) -> (String, Option<String>) {
    for suffix in ["!!", "??", "!?", "?!", "!", "?"] {
        if let Some(san) = token.strip_suffix(suffix) {
            if !san.is_empty() {
                return (san.to_string(), nag_to_quality(suffix).map(str::to_string));
            }
        }
    }
    (token.to_string(), None)
}

fn parse_eval_tag(comment: &str) -> Option<InsightScore> {
    let lower = comment.to_ascii_lowercase();
    let start = lower.find("[%eval")? + "[%eval".len();
    let rest = comment[start..].trim_start();
    let token = rest
        .split(|c: char| c.is_whitespace() || c == ']' || c == '}')
        .next()?;
    let raw = token.split(',').next()?.trim();
    if raw.is_empty() {
        return None;
    }
    let (sign, digits) = match raw.strip_prefix('-') {
        Some(digits) => (-1, digits),
        None => (1, raw.strip_prefix('+').unwrap_or(raw)),
    };
    let mate = digits
        .strip_prefix('#')
        .or_else(|| digits.strip_prefix('M'))
        .or_else(|| digits.strip_prefix('m'));
    if let Some(mate) = mate {
        let value: i32 = mate.parse().ok()?;
        let signed = if value < 0 { value } else { value * sign };
        return Some(InsightScore {
            score_type: "mate".to_string(),
            value: signed,
        });
    }
    let pawns: f64 = raw.parse().ok()?;
    Some(InsightScore {
        score_type: "cp".to_string(),
        value: (pawns * 100.0).round() as i32,
    })
}

fn parse_clock_tag(comment: &str) -> Option<f64> {
    let lower = comment.to_ascii_lowercase();
    let start = lower.find("[%clk")? + "[%clk".len();
    let end = comment[start..].find(']')? + start;
    let mut parts = comment[start..end].trim().split(':');
    let hours: f64 = parts.next()?.parse().ok()?;
    let minutes: f64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    Some(hours * 3600.0 + minutes * 60.0 + seconds)
}

fn parse_moves(moves: &str) -> Vec<RawPly> {
    let mut plies: Vec<RawPly> = Vec::new();
    let mut next_color = Color::White;
    let mut variation_depth = 0usize;
    let bytes = moves.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        let ch = bytes[i] as char;
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch == '{' {
            let end = moves[i + 1..].find('}').map(|offset| i + 1 + offset);
            let comment = match end {
                Some(end) => &moves[i + 1..end],
                None => &moves[i + 1..],
            };
            if variation_depth == 0 {
                if let Some(last) = plies.last_mut() {
                    if let Some(score) = parse_eval_tag(comment) {
                        last.eval_after = Some(score);
                    }
                    if let Some(clock) = parse_clock_tag(comment) {
                        last.clock_sec = Some(clock);
                    }
                }
            }
            i = end.map(|end| end + 1).unwrap_or(len);
            continue;
        }
        if ch == '(' {
            variation_depth += 1;
            i += 1;
            continue;
        }
        if ch == ')' {
            variation_depth = variation_depth.saturating_sub(1);
            i += 1;
            continue;
        }
        if variation_depth > 0 {
            i += 1;
            continue;
        }
        if ch == ';' {
            i = moves[i..]
                .find('\n')
                .map(|offset| i + offset + 1)
                .unwrap_or(len);
            continue;
        }
        if ch == '[' {
            i = moves[i..]
                .find(']')
                .map(|offset| i + offset + 1)
                .unwrap_or(len);
            continue;
        }

        let start = i;
        while i < len
            && !matches!(
                bytes[i] as char,
                ' ' | '\t' | '\n' | '\r' | '{' | '}' | '(' | ')' | '[' | ']' | ';'
            )
        {
            i += 1;
        }
        let token = &moves[start..i];
        if token.is_empty() || is_result_token(token) {
            continue;
        }

        let only_digits = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
        if let Some(number) = token.strip_suffix("...") {
            if only_digits(number) {
                next_color = Color::Black;
                continue;
            }
        }
        if let Some(number) = token.strip_suffix('.') {
            if only_digits(number) {
                next_color = Color::White;
                continue;
            }
        }

        let mut move_token = token;
        if let Some(dot) = token.find("...") {
            if only_digits(&token[..dot]) {
                next_color = Color::Black;
                move_token = &token[dot + 3..];
            }
        } else if let Some(dot) = token.find('.') {
            if only_digits(&token[..dot]) {
                next_color = Color::White;
                move_token = &token[dot + 1..];
            }
        }

        if move_token.starts_with('$') {
            if let Some(last) = plies.last_mut() {
                if last.quality.is_none() {
                    last.quality = nag_to_quality(move_token).map(str::to_string);
                }
            }
            continue;
        }
        if is_result_token(move_token) || move_token == "..." {
            continue;
        }

        let (san, quality) = split_san_quality(move_token);
        if san.is_empty() {
            continue;
        }
        plies.push(RawPly {
            color: next_color,
            san,
            quality,
            eval_after: None,
            clock_sec: None,
        });
        next_color = if next_color == Color::White {
            Color::Black
        } else {
            Color::White
        };
    }
    plies
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::King => "king",
        Role::Queen => "queen",
        Role::Rook => "rook",
        Role::Bishop => "bishop",
        Role::Knight => "knight",
        Role::Pawn => "pawn",
    }
}

fn piece_from_san(san: &str) -> &'static str {
    if san.starts_with("O-O") {
        return "king";
    }
    match san.chars().next() {
        Some('K') => "king",
        Some('Q') => "queen",
        Some('R') => "rook",
        Some('B') => "bishop",
        Some('N') => "knight",
        _ => "pawn",
    }
}

fn phase_for_ply(ply: u32) -> &'static str {
    if ply <= 24 {
        "opening"
    } else if ply <= 60 {
        "middlegame"
    } else {
        "endgame"
    }
}

fn resolve_mate_zero(score: InsightScore, color: Color) -> InsightScore {
    if score.score_type == "mate" && score.value == 0 {
        return InsightScore {
            score_type: "mate".to_string(),
            value: if color == Color::White { 1 } else { -1 },
        };
    }
    score
}

/// Side-to-move POV centipawns: mate scores become a signed ceiling.
fn normalized_cp(score: &InsightScore, color: Color) -> f64 {
    let mut cp = score.value as f64;
    if color == Color::Black {
        cp = -cp;
    }
    if score.score_type == "mate" {
        cp = CP_CEILING * cp.signum();
    }
    cp.clamp(-CP_CEILING, CP_CEILING)
}

fn win_chance(centipawns: f64) -> f64 {
    50.0 + 50.0 * (2.0 / (1.0 + (-0.00368208 * centipawns).exp()) - 1.0)
}

fn accuracy(prev: &InsightScore, next: &InsightScore, color: Color) -> f64 {
    let prev_cp = normalized_cp(prev, color);
    let next_cp = normalized_cp(next, color);
    (103.1668 * (-0.04354 * (win_chance(prev_cp) - win_chance(next_cp))).exp() - 3.1669 + 1.0)
        .clamp(0.0, 100.0)
}

fn cp_loss(prev: &InsightScore, next: &InsightScore, color: Color) -> f64 {
    (normalized_cp(prev, color) - normalized_cp(next, color)).max(0.0)
}

fn classify_by_win_chance_drop(
    prev: &InsightScore,
    next: &InsightScore,
    color: Color,
) -> Option<&'static str> {
    let drop = win_chance(normalized_cp(prev, color)) - win_chance(normalized_cp(next, color));
    if drop > 20.0 {
        Some("blunder")
    } else if drop > 10.0 {
        Some("mistake")
    } else if drop > 5.0 {
        Some("inaccuracy")
    } else {
        None
    }
}

fn parse_insight_game(game: InsightGameInput) -> InsightGamePlies {
    let variant = game
        .variant
        .as_deref()
        .and_then(variant_from_name)
        .unwrap_or(Variant::Chess);
    let mut position = GamePosition::parse_fen_with_variant(&game.fen, variant).ok();
    let raws = parse_moves(&game.moves);

    let mut plies = Vec::with_capacity(raws.len());
    let mut prev_eval: Option<InsightScore> = None;

    for (index, raw) in raws.into_iter().enumerate() {
        let (piece, to_square) = match position
            .as_mut()
            .and_then(|pos| pos.play_san(&raw.san).ok())
        {
            Some((role, square)) => (role_name(role).to_string(), Some(square.to_string())),
            None => (piece_from_san(&raw.san).to_string(), None),
        };

        let eval_after = raw
            .eval_after
            .map(|score| resolve_mate_zero(score, raw.color));
        let eval_before = prev_eval.clone().or_else(|| {
            if index == 0 && eval_after.is_some() {
                Some(InsightScore {
                    score_type: "cp".to_string(),
                    value: INITIAL_CP,
                })
            } else {
                None
            }
        });

        let (loss, acc, chance) = match (&eval_before, &eval_after) {
            (Some(before), Some(after)) => (
                Some(cp_loss(before, after, raw.color)),
                Some(accuracy(before, after, raw.color)),
                Some(win_chance(normalized_cp(after, raw.color))),
            ),
            _ => (None, None, None),
        };
        let ply = (index + 1) as u32;
        plies.push(InsightPly {
            ply,
            color: if raw.color == Color::White {
                "white".to_string()
            } else {
                "black".to_string()
            },
            san: raw.san,
            eval_after,
            quality: raw.quality,
            clock_sec: raw.clock_sec,
            piece,
            to_square,
            phase: phase_for_ply(ply).to_string(),
            cp_loss: loss,
            accuracy: acc,
            win_chance_after: chance,
        });
        prev_eval = plies.last().and_then(|row| row.eval_after.clone());
    }

    InsightGamePlies { id: game.id, plies }
}

#[tauri::command]
#[specta::specta]
pub fn parse_insight_games(games: Vec<InsightGameInput>) -> Vec<InsightGamePlies> {
    games.into_iter().map(parse_insight_game).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_evals_clocks_and_nags() {
        let plies = parse_moves(
            "1. e4 {[%eval 0.28] [%clk 0:03:00]} e5 {[%eval 0.30]} (1... c5 {[%eval 0.10] $3}) 2. Nf3! {[%eval 0.35,18]} Nc6 $6 {[%eval 1.10]} 3. Bb5?? {[%eval -4.50]} 1-0",
        );
        assert_eq!(plies.len(), 5);
        assert_eq!(plies[0].san, "e4");
        assert_eq!(plies[0].eval_after.as_ref().unwrap().value, 28);
        assert_eq!(plies[0].clock_sec, Some(180.0));
        assert_eq!(plies[1].eval_after.as_ref().unwrap().value, 30);
        assert_eq!(plies[2].san, "Nf3");
        assert_eq!(plies[2].quality.as_deref(), Some("good"));
        assert_eq!(plies[3].quality.as_deref(), Some("inaccuracy"));
        assert_eq!(plies[4].quality.as_deref(), Some("blunder"));
    }

    #[test]
    fn score_math_matches_the_frontend() {
        let prev = InsightScore {
            score_type: "cp".into(),
            value: 20,
        };
        let next = InsightScore {
            score_type: "cp".into(),
            value: -150,
        };
        let loss = cp_loss(&prev, &next, Color::White);
        assert!((loss - 170.0).abs() < 1e-9);
        let acc = accuracy(&prev, &next, Color::White);
        assert!(acc > 0.0 && acc < 100.0);
        // Same move from Black's POV is a gain, so no loss.
        assert_eq!(cp_loss(&prev, &next, Color::Black), 0.0);
    }

    #[test]
    fn replays_a_game_and_attributes_pieces() {
        let game = InsightGameInput {
            id: 7,
            fen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".into(),
            moves: "1. e4 {[%eval 0.20]} e5 {[%eval 0.25]} 2. Nf3 {[%eval 0.25]} Nc6 {[%eval 1.50]} 1-0".into(),
            variant: None,
        };
        let rows = parse_insight_game(game).plies;
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].piece, "pawn");
        assert_eq!(rows[0].to_square.as_deref(), Some("e4"));
        assert_eq!(rows[2].piece, "knight");
        assert_eq!(rows[2].phase, "opening");
        assert!(rows[3].cp_loss.is_some());
    }
}
