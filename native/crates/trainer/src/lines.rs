//! Motion-free conversion/replay helpers shared by tactics collections,
//! campaigns, Path to 2000, mate courses and half-mate drills.

use std::collections::HashMap;

use chess_core::{GamePosition, Move, Role, Variant};
use serde::{Deserialize, Serialize};

pub const MATE_MAX_PLIES: usize = 5;
pub const MATE_NODE_BUDGET: u32 = 20_000;

/// Removes parenthesised variations, keeping the main line.
pub fn strip_variations(pgn: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for ch in pgn.chars() {
        match ch {
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

fn strip_move_number(token: &str) -> &str {
    let bytes = token.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b'.' {
        i += 1;
        if i + 1 < bytes.len() && bytes[i] == b'.' && bytes[i + 1] == b'.' {
            i += 2;
        }
    }
    &token[i..]
}

fn strip_dollar_commands(token: &str) -> String {
    let mut out = String::new();
    let mut chars = token.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '$' {
            while let Some(next) = chars.peek() {
                if next.is_ascii_digit() {
                    chars.next();
                } else {
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn is_result_or_number(san: &str) -> bool {
    matches!(san, "1-0" | "0-1" | "1/2-1/2" | "*" | "..." | "e.p.")
        || (!san.is_empty() && san.chars().all(|ch| ch.is_ascii_digit() || ch == '.'))
}

/// Normalizes one PGN fragment token into SAN, or `None` for move numbers
/// and results.
pub fn san_token(token: &str) -> Option<String> {
    let base = strip_move_number(token.trim());
    let without_commands = strip_dollar_commands(base);
    let san = without_commands.trim_end_matches(['!', '?']).trim();
    if san.is_empty() || is_result_or_number(san) {
        return None;
    }
    let mut san = san.to_owned();
    let check_end = san.trim_end_matches(['+', '#']).len();
    if check_end < san.len() {
        let suffix = &san[check_end..];
        let marker = if suffix.contains('#') { "#" } else { "+" };
        san.truncate(check_end);
        san.push_str(marker);
    }
    if san.starts_with("0-0-0") {
        san = format!("O-O-O{}", &san[5..]);
    } else if san.starts_with("0-0") {
        san = format!("O-O{}", &san[3..]);
    }
    Some(san)
}

/// Converts a `.fns` solution PGN fragment into UCI moves from `fen`.
pub fn solution_to_uci(fen: &str, solution: &str) -> Vec<String> {
    let Ok(mut pos) = GamePosition::from_fen(fen) else {
        return Vec::new();
    };
    let first = solution.split('|').next().unwrap_or("");
    let main_line = strip_variations(first);
    let mut moves = Vec::new();
    for token in main_line.split_whitespace() {
        let Some(san) = san_token(token) else {
            continue;
        };
        let parsed = pos.parse_san(&san).or_else(|_| {
            let without_suffix = san.trim_end_matches(['+', '#']);
            pos.parse_san(without_suffix)
        });
        let Ok(mv) = parsed else {
            break;
        };
        let uci = pos.uci(mv);
        pos.play_unchecked(mv);
        moves.push(uci);
    }
    moves
}

/// Applies one UCI move, returning the new FEN or `None` when illegal.
pub fn play_uci(fen: &str, uci: &str) -> Option<String> {
    let mut pos = GamePosition::from_fen(fen).ok()?;
    let mv = pos.parse_uci(uci).ok()?;
    if !pos.is_legal(mv) {
        return None;
    }
    pos.play_unchecked(mv);
    Some(pos.to_fen())
}

/// UCI moves of a line that are actually legal, cut at the first illegal one.
pub fn legal_line(fen: &str, moves: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = fen.to_owned();
    for uci in moves {
        let Some(next) = play_uci(&current, uci) else {
            break;
        };
        out.push(uci.clone());
        current = next;
    }
    out
}

/// SAN line for a UCI move list, used for readable opening task labels.
pub fn uci_line_to_san(fen: &str, moves: &[String]) -> Vec<String> {
    let Ok(mut pos) = GamePosition::from_fen(fen) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut number = pos.fullmoves().get();
    for uci in moves {
        let Ok(mv) = pos.parse_uci(uci) else {
            break;
        };
        if !pos.is_legal(mv) || matches!(mv, Move::Put { .. }) {
            break;
        }
        let san = pos.san(mv);
        let label = if pos.turn().is_white() {
            format!("{number}. {san}")
        } else {
            san
        };
        out.push(label);
        if pos.turn().is_black() {
            number = number.saturating_add(1);
        }
        pos.play_unchecked(mv);
    }
    out
}

/// Resolves `a1a2-b1b2` alternatives, keeping the first legal move per token.
pub fn resolve_alternatives(fen: &str, tokens: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = fen.to_owned();
    for token in tokens {
        for alternative in token.split('-') {
            if let Some(next) = play_uci(&current, alternative) {
                out.push(alternative.to_owned());
                current = next;
                break;
            }
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MateLineStep {
    pub uci: String,
    pub san: String,
}

/// Replays a solution line. Tokens may hold hyphenated alternatives; the
/// first legal alternative is used.
pub fn build_mate_line(fen: &str, moves: &[String]) -> Vec<MateLineStep> {
    let Ok(mut pos) = GamePosition::from_fen(fen) else {
        return Vec::new();
    };
    let mut steps = Vec::new();
    for token in moves {
        for alternative in token.split('-') {
            let Ok(mv) = pos.parse_uci(alternative) else {
                continue;
            };
            if !pos.is_legal(mv) {
                continue;
            }
            let uci = pos.uci(mv);
            let san = pos.san(mv);
            pos.play_unchecked(mv);
            steps.push(MateLineStep { uci, san });
            break;
        }
    }
    steps
}

pub fn format_mate_line(fen: &str, moves: &[String]) -> String {
    build_mate_line(fen, moves)
        .into_iter()
        .map(|step| step.san)
        .collect::<Vec<_>>()
        .join(" ")
}

fn legal_moves_for_mate(pos: &GamePosition) -> Vec<Move> {
    pos.legal_moves()
        .iter()
        .copied()
        .filter(|mv| match mv.promotion() {
            Some(Role::Queen) | Some(Role::Knight) | None => true,
            Some(_) => false,
        })
        .collect()
}

fn mate_line(
    pos: &GamePosition,
    plies: usize,
    budget: &mut u32,
    memo: &mut HashMap<String, Option<Vec<String>>>,
) -> Option<Vec<String>> {
    if plies == 0 || *budget == 0 {
        return None;
    }
    let key = format!("{}|{plies}", pos.to_fen());
    if let Some(cached) = memo.get(&key) {
        return cached.clone();
    }
    *budget = budget.saturating_sub(1);
    memo.insert(key.clone(), None);
    for mv in legal_moves_for_mate(pos) {
        let uci = pos.uci(mv);
        let mut child = pos.clone();
        child.play_unchecked(mv);
        if child.is_checkmate() {
            let line = vec![uci];
            memo.insert(key, Some(line.clone()));
            return Some(line);
        }
        if plies < 3 || child.is_stalemate() || child.is_insufficient_material() {
            continue;
        }
        let replies = legal_moves_for_mate(&child);
        if replies.is_empty() {
            continue;
        }
        let mut all_mated = true;
        let mut worst: Option<Vec<String>> = None;
        for reply in replies {
            let mut grand = child.clone();
            grand.play_unchecked(reply);
            let Some(line) = mate_line(&grand, plies - 2, budget, memo) else {
                all_mated = false;
                break;
            };
            let candidate_len = line.len() + 1;
            if worst.as_ref().is_none_or(|existing| candidate_len > existing.len()) {
                let mut candidate = Vec::with_capacity(candidate_len);
                candidate.push(child.uci(reply));
                candidate.extend(line);
                worst = Some(candidate);
            }
        }
        if all_mated && let Some(worst) = worst {
            let mut line = Vec::with_capacity(1 + worst.len());
            line.push(uci);
            line.extend(worst);
            memo.insert(key, Some(line.clone()));
            return Some(line);
        }
    }
    None
}

/// A forced-mate line from the winning position, shortest practical depth.
pub fn find_mate_line(fen: &str, max_plies: usize) -> Option<Vec<String>> {
    let pos = GamePosition::from_fen_variant(fen, Variant::Standard).ok()?;
    let mut budget = MATE_NODE_BUDGET;
    mate_line(&pos, max_plies, &mut budget, &mut HashMap::new())
}

pub fn find_mate_line_default(fen: &str) -> Option<Vec<String>> {
    find_mate_line(fen, MATE_MAX_PLIES)
}

fn piece_value(role: Role) -> i32 {
    match role {
        Role::Pawn => 1,
        Role::Knight | Role::Bishop => 3,
        Role::Rook => 5,
        Role::Queen => 9,
        Role::King => 0,
    }
}

/// Cheap defensive reply when no engine is available: captures and checks,
/// ties broken by lexicographically smallest UCI.
pub fn pick_defender_move(fen: &str) -> Option<String> {
    let pos = GamePosition::from_fen(fen).ok()?;
    let mut best: Option<(i32, String)> = None;
    for mv in pos
        .legal_moves()
        .iter()
        .copied()
        .filter(|mv| matches!(mv.promotion(), None | Some(Role::Queen) | Some(Role::Knight)))
    {
        let captured = pos.piece_at(mv.to());
        let mut child = pos.clone();
        child.play_unchecked(mv);
        let mut score = captured
            .map(|piece| piece_value(piece.role) * 10)
            .unwrap_or(0);
        if child.is_check() {
            score += 3;
        }
        if let Some(promotion) = mv.promotion() {
            score += piece_value(promotion);
        }
        let uci = pos.uci(mv);
        let replace = match &best {
            None => true,
            Some((best_score, best_uci)) => {
                score > *best_score || (score == *best_score && uci < *best_uci)
            }
        };
        if replace {
            best = Some((score, uci));
        }
    }
    best.map(|(_, uci)| uci)
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

    #[test]
    fn strip_variations_removes_nested_sidelines() {
        assert_eq!(
            strip_variations("1. e4 (1. d4 (1... d5) 2. c4) e5"),
            "1. e4  e5"
        );
    }

    #[test]
    fn solution_to_uci_parses_main_line_numbers_and_themes() {
        assert_eq!(
            solution_to_uci(START, "1. e4 e5 2. Nf3 (2. d4 d5) Nc6")
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            vec!["e2e4", "e7e5", "g1f3", "b8c6"]
        );
        let fen = "6k1/5ppp/8/8/8/8/8/R6K w - - 0 1";
        assert_eq!(
            solution_to_uci(fen, " 52. Ra8# ( 52. Rb1 )|mate backRankMate"),
            vec!["a1a8"]
        );
        assert_eq!(solution_to_uci(START, "1. e4 nonsense e5"), vec!["e2e4"]);
    }

    #[test]
    fn legal_line_and_uci_san_helpers() {
        assert_eq!(
            legal_line(START, &["e2e4".to_owned(), "e7e5".to_owned(), "e2e4".to_owned()])
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            vec!["e2e4", "e7e5"]
        );
        assert_eq!(
            uci_line_to_san(
                START,
                &["e2e4".to_owned(), "e7e5".to_owned(), "g1f3".to_owned()]
            ),
            vec!["1. e4", "e5", "2. Nf3"]
        );
        assert_eq!(
            resolve_alternatives(START, &["e2e5-e2e4".to_owned()]),
            vec!["e2e4"]
        );
    }

    #[test]
    fn mate_lines_and_alternatives_replay() {
        let steps = build_mate_line(
            "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1",
            &["d1d8".to_owned()],
        );
        assert_eq!(steps.len(), 1);
        assert!(steps[0].san.contains('#'));
        let alternatives = build_mate_line(
            "5k2/5b2/1p1PPK2/2p4p/p1P5/3B4/8/8 w - - 0 61",
            &[
                "e6f7-d6d7".to_owned(),
                "b6b5".to_owned(),
                "d6d7".to_owned(),
                "b5c4".to_owned(),
                "d7d8q-d7d8r".to_owned(),
            ],
        );
        assert!(alternatives.iter().any(|step| step.uci == "d7d8q"));
        assert!(!alternatives.iter().any(|step| step.uci == "d7d8r"));
        assert_eq!(
            format_mate_line(
                "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1",
                &["d1d8".to_owned()]
            ),
            "Rd8#"
        );
    }

    #[test]
    fn find_mate_line_finds_mate_in_one_and_rejects_quiet_position() {
        assert_eq!(
            find_mate_line_default("6k1/5ppp/8/8/8/8/8/R6K w - - 0 1"),
            Some(vec!["a1a8".to_owned()])
        );
        assert_eq!(
            find_mate_line_default("8/8/8/4k3/8/8/8/4K3 w - - 0 1"),
            None
        );
    }

    #[test]
    fn defender_prefers_captures_and_checks() {
        assert_eq!(
            pick_defender_move("4k3/8/8/8/8/8/8/4K2R b - - 0 1"),
            Some("e8d7".to_owned())
        );
    }
}
