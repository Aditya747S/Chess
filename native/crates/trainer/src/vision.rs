//! Board Vision drill helpers, board-attack analysis shared with game-derived
//! drills, bundled `.dkv`/`.vis`/`.mfn` helpers and personal-best state.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use chess_core::shakmaty::attacks::{
    bishop_attacks, king_attacks, knight_attacks, pawn_attacks, queen_attacks, rook_attacks,
};
use chess_core::{Color, GamePosition, Piece, Role, Square};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use crate::formats::{
    GameRecord, GlancePositionEntry, is_fen_like, parse_board_at_a_glance_vis,
    parse_find_all_moves_dkv, parse_games_mfn,
};

pub const FILES: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "h"];
pub const ALL_SQUARES: [&str; 64] = [
    "a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "b1", "b2", "b3", "b4", "b5", "b6",
    "b7", "b8", "c1", "c2", "c3", "c4", "c5", "c6", "c7", "c8", "d1", "d2", "d3", "d4",
    "d5", "d6", "d7", "d8", "e1", "e2", "e3", "e4", "e5", "e6", "e7", "e8", "f1", "f2",
    "f3", "f4", "f5", "f6", "f7", "f8", "g1", "g2", "g3", "g4", "g5", "g6", "g7", "g8",
    "h1", "h2", "h3", "h4", "h5", "h6", "h7", "h8",
];
pub const EMPTY_BOARD_FEN: &str = "8/8/8/8/8/8/8/8 w - - 0 1";
pub const COORDINATE_ROUND_SECONDS: u32 = 30;

pub const FIND_MOVES_POSITIONS: [&str; 4] = [
    "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4",
    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
    "6k1/5ppp/8/8/8/8/5PPP/6K1 w - - 0 1",
    "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1",
];

pub const GLANCE_POSITIONS: [&str; 3] = [
    "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4",
    "6k1/5ppp/8/8/8/8/5PPP/6K1 w - - 0 1",
    "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1",
];

pub const BETWEEN_START_FEN: &str =
    "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4";

pub const MEMORY_FALLBACK_FEN: &str =
    "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4";
pub const VISION_BEST_SCORES_STORAGE_KEY: &str = "wb-vision-best-scores";
pub const RECALL_PLIES: usize = 12;
pub const TRAINING_INVALID_MOVE: &str = "Training.InvalidMove";
pub const RECALL_START_FEN: &str =
    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
pub const RECALL_FALLBACK_MOVES: [&str; 12] = [
    "e2e4", "e7e5", "g1f3", "b8c6", "f1b5", "a7a6", "b5a4", "g8f6", "e1g1", "f8e7",
    "d2d3", "d7d6",
];

fn pick_index(rng: &mut impl FnMut() -> f64, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let roll = rng();
    let roll = if roll.is_finite() { roll } else { 0.0 };
    let index = (roll * len as f64).floor() as i64;
    index.clamp(0, len as i64 - 1) as usize
}

fn pick_ref<'a, T>(items: &'a [T], rng: &mut impl FnMut() -> f64) -> Option<&'a T> {
    if items.is_empty() {
        None
    } else {
        items.get(pick_index(rng, items.len()))
    }
}

fn shuffle_refs<T: Clone>(items: &[T], rng: &mut impl FnMut() -> f64) -> Vec<T> {
    let mut out = items.to_vec();
    for index in (1..out.len()).rev() {
        let target = pick_index(rng, index + 1);
        out.swap(index, target);
    }
    out
}

pub fn format_clock(total_seconds: f64, count_up: bool) -> String {
    let seconds = if total_seconds.is_finite() {
        total_seconds.max(0.0).floor() as i64
    } else {
        0
    };
    let minutes = seconds / 60;
    let rest = seconds % 60;
    let clock = format!("{minutes}:{rest:02}");
    if count_up {
        format!("+{clock}")
    } else {
        clock
    }
}

pub fn random_square(rng: &mut impl FnMut() -> f64) -> String {
    pick_ref(&ALL_SQUARES, rng)
        .copied()
        .unwrap_or("a1")
        .to_owned()
}

pub fn square_coords(square: &str) -> Option<(i32, i32)> {
    let bytes = square.as_bytes();
    if bytes.len() < 2 {
        return None;
    }
    let file = i32::from(bytes[0]).checked_sub(97)?;
    let rank = i32::from(bytes[1]).checked_sub(49)?;
    if (0..8).contains(&file) && (0..8).contains(&rank) {
        Some((file, rank))
    } else {
        None
    }
}

pub fn square_color(square: &str) -> Option<&'static str> {
    let (file, rank) = square_coords(square)?;
    Some(if (file + rank) % 2 == 0 {
        "dark"
    } else {
        "light"
    })
}

const KNIGHT_OFFSETS: [(i32, i32); 8] = [
    (1, 2),
    (2, 1),
    (2, -1),
    (1, -2),
    (-1, -2),
    (-2, -1),
    (-2, 1),
    (-1, 2),
];

pub fn knight_moves(square: &str) -> Vec<String> {
    let Some((file, rank)) = square_coords(square) else {
        return Vec::new();
    };
    KNIGHT_OFFSETS
        .iter()
        .filter_map(|(df, dr)| {
            let f = file + df;
            let r = rank + dr;
            if (0..8).contains(&f) && (0..8).contains(&r) {
                Some(format!("{}{}", FILES[f as usize], r + 1))
            } else {
                None
            }
        })
        .collect()
}

pub fn knight_path(from: &str, to: &str) -> Vec<String> {
    if from == to {
        return vec![from.to_owned()];
    }
    if square_coords(from).is_none() || square_coords(to).is_none() {
        return Vec::new();
    }
    let mut previous: BTreeMap<String, String> = BTreeMap::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut queue = VecDeque::new();
    queue.push_back(from.to_owned());
    seen.insert(from.to_owned());
    while let Some(current) = queue.pop_front() {
        for next in knight_moves(&current) {
            if seen.contains(&next) {
                continue;
            }
            seen.insert(next.clone());
            previous.insert(next.clone(), current.clone());
            if next == to {
                let mut path = vec![to.to_owned()];
                let mut step = to.to_owned();
                while step != from {
                    let Some(prev) = previous.get(&step) else {
                        return Vec::new();
                    };
                    step = prev.clone();
                    path.push(step.clone());
                }
                path.reverse();
                return path;
            }
            queue.push_back(next);
        }
    }
    Vec::new()
}

pub fn knight_distance(from: &str, to: &str) -> Option<u32> {
    let path = knight_path(from, to);
    if path.is_empty() {
        None
    } else {
        Some((path.len() - 1) as u32)
    }
}

pub fn knight_hint(from: &str, to: &str) -> Option<String> {
    let path = knight_path(from, to);
    if path.len() > 1 {
        Some(path[1].clone())
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnightRound {
    pub start: String,
    pub targets: Vec<String>,
}

pub fn make_knight_round(
    rng: &mut impl FnMut() -> f64,
    target_count: usize,
) -> KnightRound {
    let start = random_square(rng);
    let mut targets = Vec::new();
    let mut square = start.clone();
    while targets.len() < target_count {
        let far: Vec<&'static str> = ALL_SQUARES
            .iter()
            .copied()
            .filter(|sq| {
                *sq != square.as_str()
                    && knight_distance(&square, *sq).is_some_and(|distance| distance >= 2)
            })
            .collect();
        let fallback: Vec<&'static str> = ALL_SQUARES
            .iter()
            .copied()
            .filter(|sq| *sq != square.as_str())
            .collect();
        let pool = if far.is_empty() { &fallback } else { &far };
        let Some(target) = pick_ref(pool, rng).copied() else {
            break;
        };
        targets.push(target.to_owned());
        square = target.to_owned();
    }
    KnightRound { start, targets }
}

pub fn knight_round_minimum(round: &KnightRound) -> Option<u32> {
    let mut total = 0u32;
    let mut square = round.start.as_str();
    for target in &round.targets {
        total = total.saturating_add(knight_distance(square, target)?);
        square = target.as_str();
    }
    Some(total)
}

pub fn fen_from_pieces(pieces: &BTreeMap<String, String>) -> String {
    let mut ranks = Vec::with_capacity(8);
    for rank in (1..=8).rev() {
        let mut out = String::new();
        let mut empty = 0u32;
        for file in FILES {
            let square = format!("{file}{rank}");
            if let Some(piece) = pieces.get(&square) {
                if empty > 0 {
                    out.push_str(&empty.to_string());
                    empty = 0;
                }
                out.push_str(piece);
            } else {
                empty += 1;
            }
        }
        if empty > 0 {
            out.push_str(&empty.to_string());
        }
        ranks.push(if out.is_empty() { "8".to_owned() } else { out });
    }
    format!("{} w - - 0 1", ranks.join("/"))
}

pub fn pieces_from_fen(fen: &str) -> BTreeMap<String, String> {
    let mut pieces = BTreeMap::new();
    let placement = fen.split_whitespace().next().unwrap_or("");
    let ranks: Vec<&str> = placement.split('/').collect();
    if ranks.len() != 8 {
        return pieces;
    }
    for (index, row) in ranks.iter().enumerate() {
        let rank = 8 - index as i32;
        let mut file = 0usize;
        for ch in row.chars() {
            if ('1'..='8').contains(&ch) {
                file += ch.to_digit(10).unwrap_or(0) as usize;
            } else if matches!(
                ch,
                'r' | 'n' | 'b' | 'q' | 'k' | 'p' | 'R' | 'N' | 'B' | 'Q' | 'K' | 'P'
            ) {
                if file < 8 {
                    pieces.insert(format!("{}{rank}", FILES[file]), ch.to_string());
                }
                file += 1;
            }
        }
    }
    pieces
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacementCheck {
    pub correct: Vec<String>,
    pub wrong: Vec<String>,
}

pub fn check_placement(
    target_fen: &str,
    placed: &BTreeMap<String, String>,
) -> PlacementCheck {
    let target = pieces_from_fen(target_fen);
    let mut correct = Vec::new();
    let mut wrong = Vec::new();
    let mut seen = BTreeSet::new();
    for square in target.keys().chain(placed.keys()) {
        if !seen.insert(square.clone()) {
            continue;
        }
        let expected = target.get(square);
        let actual = placed.get(square);
        if expected.is_some() && expected == actual {
            correct.push(square.clone());
        } else {
            wrong.push(square.clone());
        }
    }
    PlacementCheck { correct, wrong }
}

pub fn memory_display_seconds(piece_count: u32) -> u32 {
    let value = (2.0 + f64::from(piece_count) * 0.3).round();
    value.clamp(3.0, 10.0) as u32
}

pub fn glance_display_seconds(piece_count: u32) -> u32 {
    let value = (2.0 + f64::from(piece_count) * 0.15).round();
    value.clamp(2.0, 8.0) as u32
}

pub fn count_pieces(fen: &str) -> usize {
    fen.split_whitespace()
        .next()
        .unwrap_or("")
        .chars()
        .filter(|ch| ch.is_ascii_alphabetic())
        .count()
}

// ------------------------------------------------------------------ attacks

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThreatStatus {
    Hanging,
    Attacked,
    Defended,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreatenedSquareInfo {
    pub square: String,
    pub role: Role,
    pub color: Color,
    pub attackers: u32,
    pub defenders: u32,
    pub status: ThreatStatus,
}

pub fn count_attackers(pos: &GamePosition, sq: Square, by_color: Color) -> u32 {
    let board = pos.board();
    let occupied = board.occupied();
    let pieces_for = |role: Role| board.by_piece(Piece {
        color: by_color,
        role,
    });
    let mut count = 0u32;
    count += pawn_attacks(by_color.other(), sq)
        .intersect(pieces_for(Role::Pawn))
        .count() as u32;
    count += knight_attacks(sq)
        .intersect(pieces_for(Role::Knight))
        .count() as u32;
    count += bishop_attacks(sq, occupied)
        .intersect(pieces_for(Role::Bishop))
        .count() as u32;
    count += rook_attacks(sq, occupied)
        .intersect(pieces_for(Role::Rook))
        .count() as u32;
    count += queen_attacks(sq, occupied)
        .intersect(pieces_for(Role::Queen))
        .count() as u32;
    count += king_attacks(sq)
        .intersect(pieces_for(Role::King))
        .count() as u32;
    count
}

pub fn threatened_squares(pos: &GamePosition) -> Vec<ThreatenedSquareInfo> {
    let board = pos.board();
    let mut results = Vec::new();
    for sq in board.occupied() {
        let Some(piece) = board.piece_at(sq) else {
            continue;
        };
        if piece.role == Role::King {
            continue;
        }
        let opponent = piece.color.other();
        let attackers = count_attackers(pos, sq, opponent);
        if attackers == 0 {
            continue;
        }
        let defenders = count_attackers(pos, sq, piece.color);
        let status = if defenders == 0 {
            ThreatStatus::Hanging
        } else if attackers > defenders {
            ThreatStatus::Attacked
        } else {
            ThreatStatus::Defended
        };
        results.push(ThreatenedSquareInfo {
            square: sq.to_string(),
            role: piece.role,
            color: piece.color,
            attackers,
            defenders,
            status,
        });
    }
    results
}

pub fn get_threatened_squares(fen: &str) -> Vec<ThreatenedSquareInfo> {
    GamePosition::from_fen(fen)
        .map(|pos| threatened_squares(&pos))
        .unwrap_or_default()
}

pub fn get_attack_count(fen: &str, square: &str, by: Color) -> u32 {
    let Ok(sq) = square.parse::<Square>() else {
        return 0;
    };
    let Ok(pos) = GamePosition::from_fen(fen) else {
        return 0;
    };
    count_attackers(&pos, sq, by)
}

// ------------------------------------------------------------------ find moves

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveTarget {
    pub key: String,
    pub san: String,
    pub from: String,
    pub to: String,
}

pub fn pick_find_moves_position(rng: &mut impl FnMut() -> f64) -> &'static str {
    pick_ref(&FIND_MOVES_POSITIONS, rng)
        .copied()
        .unwrap_or(FIND_MOVES_POSITIONS[0])
}

pub fn list_move_targets(fen: &str) -> Vec<MoveTarget> {
    let Ok(pos) = GamePosition::from_fen(fen) else {
        return Vec::new();
    };
    let mut seen = BTreeSet::new();
    let mut targets = Vec::new();
    for mv in pos.legal_moves().iter().copied() {
        let to = mv.to().to_string();
        let from = mv
            .from()
            .map(|square| square.to_string())
            .unwrap_or_else(|| to.clone());
        let uci = pos.uci(mv);
        let key = if from == to {
            uci.clone()
        } else {
            format!("{from}{to}")
        };
        if !seen.insert(key.clone()) {
            continue;
        }
        targets.push(MoveTarget {
            key,
            san: pos.san(mv),
            from,
            to,
        });
    }
    targets
}

pub fn remaining_targets(targets: &[MoveTarget], found: &[String]) -> Vec<MoveTarget> {
    let done: BTreeSet<&str> = found.iter().map(String::as_str).collect();
    targets
        .iter()
        .filter(|target| !done.contains(target.key.as_str()))
        .cloned()
        .collect()
}

pub fn side_to_move(fen: &str) -> Color {
    if fen.split_whitespace().nth(1) == Some("b") {
        Color::Black
    } else {
        Color::White
    }
}

// ------------------------------------------------------------------ glance

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GlanceQuestion {
    Color {
        square: String,
        answer: &'static str,
    },
    Attacked {
        square: String,
        by: Color,
        answer: bool,
    },
    Defended {
        square: String,
        role: Role,
        answer: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GlanceAnswer<'a> {
    Text(&'a str),
    Bool(bool),
}

pub fn pick_glance_position(rng: &mut impl FnMut() -> f64) -> &'static str {
    pick_ref(&GLANCE_POSITIONS, rng)
        .copied()
        .unwrap_or(GLANCE_POSITIONS[0])
}

pub fn build_glance_questions(
    fen: &str,
    rng: &mut impl FnMut() -> f64,
    count: usize,
) -> Vec<GlanceQuestion> {
    let Ok(pos) = GamePosition::from_fen(fen) else {
        return Vec::new();
    };
    let threatened = threatened_squares(&pos);
    let mut squares = shuffle_refs(&ALL_SQUARES, rng);
    let mut questions = Vec::new();
    for square in squares.drain(..) {
        if questions.len() >= count {
            break;
        }
        let sq = square.parse::<Square>().ok();
        let piece = sq.and_then(|sq| pos.piece_at(sq));
        let mut kinds: Vec<&str> = vec!["color", "attacked"];
        if piece.is_some_and(|piece| piece.role != Role::King) {
            kinds.push("defended");
        }
        let Some(kind) = pick_ref(&kinds, rng).copied() else {
            continue;
        };
        match kind {
            "color" => {
                questions.push(GlanceQuestion::Color {
                    square: square.to_owned(),
                    answer: square_color(square).unwrap_or("light"),
                });
            }
            "attacked" => {
                let by = if rng() < 0.5 {
                    Color::White
                } else {
                    Color::Black
                };
                let answer = sq.is_some_and(|sq| count_attackers(&pos, sq, by) > 0);
                questions.push(GlanceQuestion::Attacked {
                    square: square.to_owned(),
                    by,
                    answer,
                });
            }
            _ => {
                if let (Some(sq), Some(piece)) = (sq, piece) {
                    let defenders = threatened
                        .iter()
                        .find(|entry| entry.square == square)
                        .map(|entry| entry.defenders)
                        .unwrap_or_else(|| count_attackers(&pos, sq, piece.color));
                    questions.push(GlanceQuestion::Defended {
                        square: square.to_owned(),
                        role: piece.role,
                        answer: defenders > 0,
                    });
                }
            }
        }
    }
    questions
}

pub fn glance_answer_is_correct(question: &GlanceQuestion, answer: GlanceAnswer<'_>) -> bool {
    match (question, answer) {
        (GlanceQuestion::Color { answer: expected, .. }, GlanceAnswer::Text(got)) => {
            *expected == got
        }
        (GlanceQuestion::Attacked { answer: expected, .. }, GlanceAnswer::Bool(got))
        | (GlanceQuestion::Defended { answer: expected, .. }, GlanceAnswer::Bool(got)) => {
            *expected == got
        }
        _ => false,
    }
}

// ------------------------------------------------------------------ move sequences

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveSequencePuzzle {
    pub start_fen: String,
    pub target_fen: String,
    pub solution: Vec<String>,
}

pub fn make_move_sequence(
    start_fen: &str,
    rng: &mut impl FnMut() -> f64,
    plies: usize,
) -> Option<MoveSequencePuzzle> {
    let mut current = GamePosition::from_fen(start_fen).ok()?;
    let mut solution = Vec::new();
    for _ in 0..plies {
        let moves: Vec<_> = current.legal_moves().iter().copied().collect();
        let Some(mv) = pick_ref(&moves, rng).copied() else {
            break;
        };
        solution.push(current.uci(mv));
        current.play_unchecked(mv);
    }
    if solution.is_empty() {
        return None;
    }
    Some(MoveSequencePuzzle {
        start_fen: start_fen.to_owned(),
        target_fen: current.to_fen(),
        solution,
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppliedMove {
    pub fen: String,
    pub san: String,
    pub uci: String,
}

pub fn apply_move_input(fen: &str, input: &str) -> Option<AppliedMove> {
    let mut pos = GamePosition::from_fen(fen).ok()?;
    let text = input.trim();
    if text.is_empty() {
        return None;
    }
    let mut parsed = pos.parse_san(text).ok().filter(|mv| pos.is_legal(*mv));
    if parsed.is_none() {
        let without_suffix = text.trim_end_matches(['+', '#']);
        parsed = pos
            .parse_san(without_suffix)
            .ok()
            .filter(|mv| pos.is_legal(*mv));
    }
    if parsed.is_none() {
        let compact: String = text
            .chars()
            .filter(|ch| !ch.is_whitespace() && *ch != '-')
            .collect();
        if let Ok(mv) = pos.parse_uci(&compact)
            && pos.is_legal(mv)
        {
            parsed = Some(mv);
        }
        if parsed.is_none()
            && compact.len() == 4
            && compact.as_bytes()[0].is_ascii_alphabetic()
            && compact.as_bytes()[1].is_ascii_digit()
            && compact.as_bytes()[2].is_ascii_alphabetic()
            && compact.as_bytes()[3].is_ascii_digit()
        {
            let with_queen = format!("{compact}q");
            if let Ok(mv) = pos.parse_uci(&with_queen)
                && pos.is_legal(mv)
            {
                parsed = Some(mv);
            }
        }
    }
    let mv = parsed?;
    if !pos.is_legal(mv) {
        return None;
    }
    let san = pos.san(mv);
    let uci = pos.uci(mv);
    pos.play_unchecked(mv);
    Some(AppliedMove {
        fen: pos.to_fen(),
        san,
        uci,
    })
}

pub fn same_position(a: &str, b: &str) -> bool {
    let key = |fen: &str| {
        fen.split_whitespace()
            .take(2)
            .collect::<Vec<_>>()
            .join(" ")
    };
    key(a) == key(b)
}

// ------------------------------------------------------------------ replay/games

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameWindow {
    pub start_fen: String,
    pub target_fen: String,
    pub moves: Vec<String>,
}

pub fn pick_game_window(
    game: &GameRecord,
    rng: &mut impl FnMut() -> f64,
    plies: usize,
) -> Option<GameWindow> {
    let moves = &game.moves;
    if moves.len() < plies {
        return None;
    }
    let span = moves.len() - plies + 1;
    let roll = rng();
    let roll = if roll.is_finite() { roll.clamp(0.0, 1.0) } else { 0.0 };
    let start = ((roll * span as f64).floor() as usize).min(span.saturating_sub(1));
    // Standard initial position, matching `Chess.default()`.
    let mut current = GamePosition::from_fen(
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
    )
    .ok()?;
    for uci in moves.iter().take(start) {
        let mv = current.parse_uci(uci).ok()?;
        if !current.is_legal(mv) {
            return None;
        }
        current.play_unchecked(mv);
    }
    let start_fen = current.to_fen();
    let mut window_moves = Vec::with_capacity(plies);
    for uci in moves.iter().skip(start).take(plies) {
        let mv = current.parse_uci(uci).ok()?;
        if !current.is_legal(mv) {
            return None;
        }
        window_moves.push(uci.clone());
        current.play_unchecked(mv);
    }
    Some(GameWindow {
        start_fen,
        target_fen: current.to_fen(),
        moves: window_moves,
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecallStep {
    pub fen: String,
    pub san: String,
    pub uci: String,
    pub fen_after: String,
}

pub fn build_move_recall_line(game: &GameRecord, plies: usize) -> Vec<RecallStep> {
    let Some(mut pos) = GamePosition::from_fen(
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
    )
    .ok() else {
        return Vec::new();
    };
    let mut steps = Vec::new();
    for uci in game.moves.iter().take(plies) {
        let Ok(mv) = pos.parse_uci(uci) else {
            break;
        };
        if !pos.is_legal(mv) {
            break;
        }
        let fen = pos.to_fen();
        let san = pos.san(mv);
        pos.play_unchecked(mv);
        steps.push(RecallStep {
            fen,
            san,
            uci: uci.clone(),
            fen_after: pos.to_fen(),
        });
    }
    steps
}

pub fn pick_memory_fen(entries: &[crate::formats::FnsEntry], rng: &mut impl FnMut() -> f64) -> String {
    let candidates: Vec<&crate::formats::FnsEntry> = entries
        .iter()
        .filter(|entry| {
            let pieces = count_pieces(&entry.fen);
            (6..=24).contains(&pieces)
        })
        .collect();
    let pool: Vec<&crate::formats::FnsEntry> = if candidates.is_empty() {
        entries.iter().collect()
    } else {
        candidates
    };
    pick_ref(&pool, rng)
        .map(|entry| entry.fen.clone())
        .unwrap_or_else(|| MEMORY_FALLBACK_FEN.to_owned())
}

pub fn pick_recall_line(games: &[GameRecord], rng: &mut impl FnMut() -> f64) -> Vec<RecallStep> {
    for _ in 0..8 {
        if games.is_empty() {
            break;
        }
        let Some(game) = pick_ref(games, rng) else {
            break;
        };
        let line = build_move_recall_line(game, RECALL_PLIES);
        if line.len() >= 6 {
            return line;
        }
    }
    build_move_recall_line(
        &GameRecord {
            headers: BTreeMap::new(),
            moves: RECALL_FALLBACK_MOVES.iter().map(|s| (*s).to_owned()).collect(),
        },
        RECALL_PLIES,
    )
}

// ------------------------------------------------------------------ drill states

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinateDrillState {
    pub prompt: String,
    pub score: u32,
    pub errors: u32,
    pub seconds_left: u32,
    pub running: bool,
    pub last_click: Option<String>,
}

pub fn create_coordinate_drill(rng: &mut impl FnMut() -> f64) -> CoordinateDrillState {
    CoordinateDrillState {
        prompt: random_square(rng),
        score: 0,
        errors: 0,
        seconds_left: COORDINATE_ROUND_SECONDS,
        running: true,
        last_click: None,
    }
}

impl CoordinateDrillState {
    pub fn tick(&mut self) {
        if !self.running {
            return;
        }
        if self.seconds_left <= 1 {
            self.seconds_left = 0;
            self.running = false;
        } else {
            self.seconds_left -= 1;
        }
    }

    pub fn answer(&mut self, square: &str, rng: &mut impl FnMut() -> f64) {
        if !self.running {
            return;
        }
        self.last_click = Some(square.to_owned());
        if square == self.prompt {
            self.score = self.score.saturating_add(1);
            self.prompt = random_square(rng);
        } else {
            self.errors = self.errors.saturating_add(1);
            self.running = false;
        }
    }

    pub fn restart(&mut self, rng: &mut impl FnMut() -> f64) {
        *self = create_coordinate_drill(rng);
    }
}

pub fn find_moves_position(
    levels: &[Vec<String>],
    rng: &mut impl FnMut() -> f64,
) -> String {
    for _ in 0..6 {
        if levels.is_empty() {
            break;
        }
        let level = &levels[pick_index(rng, levels.len())];
        if level.is_empty() {
            continue;
        }
        let candidate = &level[pick_index(rng, level.len())];
        if !list_move_targets(candidate).is_empty() {
            return candidate.clone();
        }
    }
    pick_find_moves_position(rng).to_owned()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FindMovesDrillState {
    pub fen: String,
    pub targets: Vec<MoveTarget>,
    pub found: Vec<String>,
    pub errors: u32,
    pub done: bool,
    pub flash: Option<(String, String, bool)>,
}

pub fn create_find_moves_drill(
    levels: &[Vec<String>],
    rng: &mut impl FnMut() -> f64,
) -> FindMovesDrillState {
    let fen = find_moves_position(levels, rng);
    let targets = list_move_targets(&fen);
    FindMovesDrillState {
        fen,
        targets,
        found: Vec::new(),
        errors: 0,
        done: false,
        flash: None,
    }
}

impl FindMovesDrillState {
    pub fn restart(&mut self, levels: &[Vec<String>], rng: &mut impl FnMut() -> f64) {
        *self = create_find_moves_drill(levels, rng);
    }

    pub fn remaining(&self) -> Vec<MoveTarget> {
        remaining_targets(&self.targets, &self.found)
    }

    pub fn play(&mut self, from: &str, to: &str) {
        if self.done {
            return;
        }
        let key = format!("{from}{to}");
        let exists = self.targets.iter().any(|target| target.key == key);
        if !exists || self.found.iter().any(|found| found == &key) {
            self.errors = self.errors.saturating_add(1);
            self.flash = Some((from.to_owned(), to.to_owned(), false));
            return;
        }
        self.flash = Some((from.to_owned(), to.to_owned(), true));
        self.found.push(key);
        if self.found.len() >= self.targets.len() {
            self.done = true;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnightDrillState {
    pub round: KnightRound,
    pub square: String,
    pub target_index: usize,
    pub moves: u32,
    pub hints: u32,
    pub hint: Option<String>,
    pub done: bool,
}

pub fn create_knight_drill(rng: &mut impl FnMut() -> f64) -> KnightDrillState {
    let round = make_knight_round(rng, 3);
    KnightDrillState {
        square: round.start.clone(),
        round,
        target_index: 0,
        moves: 0,
        hints: 0,
        hint: None,
        done: false,
    }
}

impl KnightDrillState {
    pub fn restart(&mut self, rng: &mut impl FnMut() -> f64) {
        *self = create_knight_drill(rng);
    }

    pub fn target(&self) -> Option<&str> {
        self.round.targets.get(self.target_index).map(String::as_str)
    }

    pub fn play(&mut self, from: &str, to: &str) {
        if self.done || from != self.square {
            return;
        }
        self.square = to.to_owned();
        self.moves = self.moves.saturating_add(1);
        self.hint = None;
        let Some(target) = self.target().map(str::to_owned) else {
            return;
        };
        if to == target {
            if self.target_index + 1 >= self.round.targets.len() {
                self.done = true;
            } else {
                self.target_index += 1;
            }
        }
    }

    pub fn show_hint(&mut self) {
        if self.done {
            return;
        }
        let Some(target) = self.target().map(str::to_owned) else {
            return;
        };
        if let Some(next) = knight_hint(&self.square, &target) {
            self.hint = Some(next);
            self.hints = self.hints.saturating_add(1);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GlancePhase {
    Show,
    Quiz,
    Done,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlanceDrillState {
    pub position: String,
    pub phase: GlancePhase,
    pub show_seconds: u32,
    pub questions: Vec<GlanceQuestion>,
    pub index: usize,
    pub correct: u32,
    pub wrong: u32,
    pub last_answer: Option<bool>,
}

pub fn create_glance_drill_begin(position: &str) -> GlanceDrillState {
    GlanceDrillState {
        position: position.to_owned(),
        phase: GlancePhase::Show,
        show_seconds: glance_display_seconds(count_pieces(position) as u32),
        questions: Vec::new(),
        index: 0,
        correct: 0,
        wrong: 0,
        last_answer: None,
    }
}

pub fn create_glance_drill(
    entries: &[GlancePositionEntry],
    rng: &mut impl FnMut() -> f64,
) -> GlanceDrillState {
    let mut next = None;
    if !entries.is_empty() {
        let entry = &entries[pick_index(rng, entries.len())];
        if !entry.fens.is_empty() {
            let candidate = &entry.fens[pick_index(rng, entry.fens.len())];
            if !build_glance_questions(candidate, rng, 1).is_empty() {
                next = Some(candidate.clone());
            }
        }
    }
    create_glance_drill_begin(
        next.as_deref().unwrap_or_else(|| pick_glance_position(rng)),
    )
}

impl GlanceDrillState {
    pub fn restart(
        &mut self,
        entries: &[GlancePositionEntry],
        rng: &mut impl FnMut() -> f64,
    ) {
        *self = create_glance_drill(entries, rng);
    }

    pub fn tick(&mut self, rng: &mut impl FnMut() -> f64) {
        if self.phase != GlancePhase::Show {
            return;
        }
        if self.show_seconds <= 1 {
            self.show_seconds = 0;
            self.questions = build_glance_questions(&self.position, rng, 4);
            self.phase = GlancePhase::Quiz;
        } else {
            self.show_seconds -= 1;
        }
    }

    pub fn answer(&mut self, answer: GlanceAnswer<'_>) -> Option<bool> {
        if self.phase != GlancePhase::Quiz {
            return None;
        }
        let question = self.questions.get(self.index)?.clone();
        let ok = glance_answer_is_correct(&question, answer);
        self.last_answer = Some(ok);
        if ok {
            self.correct = self.correct.saturating_add(1);
        } else {
            self.wrong = self.wrong.saturating_add(1);
        }
        if self.index + 1 >= self.questions.len() {
            self.phase = GlancePhase::Done;
        } else {
            self.index += 1;
        }
        Some(ok)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BetweenDrillState {
    pub puzzle: Option<MoveSequencePuzzle>,
    pub fen: String,
    pub sans: Vec<String>,
    pub errors: u32,
    pub solved: bool,
    pub message: Option<String>,
}

pub fn create_between_drill(
    games: &[GameRecord],
    rng: &mut impl FnMut() -> f64,
) -> BetweenDrillState {
    let mut puzzle = None;
    for _ in 0..8 {
        if games.is_empty() {
            break;
        }
        let game = &games[pick_index(rng, games.len())];
        if let Some(window) = pick_game_window(game, rng, 10) {
            puzzle = Some(MoveSequencePuzzle {
                start_fen: window.start_fen,
                target_fen: window.target_fen,
                solution: window.moves,
            });
            break;
        }
    }
    if puzzle.is_none() {
        puzzle = make_move_sequence(BETWEEN_START_FEN, rng, 3);
    }
    let fen = puzzle
        .as_ref()
        .map(|puzzle| puzzle.start_fen.clone())
        .unwrap_or_else(|| BETWEEN_START_FEN.to_owned());
    BetweenDrillState {
        puzzle,
        fen,
        sans: Vec::new(),
        errors: 0,
        solved: false,
        message: None,
    }
}

impl BetweenDrillState {
    pub fn restart(&mut self, games: &[GameRecord], rng: &mut impl FnMut() -> f64) {
        *self = create_between_drill(games, rng);
    }

    pub fn submit(&mut self, input: &str) {
        if self.solved || self.puzzle.is_none() {
            return;
        }
        let Some(applied) = apply_move_input(&self.fen, input) else {
            self.errors = self.errors.saturating_add(1);
            self.message = Some(TRAINING_INVALID_MOVE.to_owned());
            return;
        };
        let solved = self
            .puzzle
            .as_ref()
            .is_some_and(|puzzle| same_position(&applied.fen, &puzzle.target_fen));
        self.fen = applied.fen;
        self.sans.push(applied.san);
        self.message = None;
        if solved {
            self.solved = true;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemoryPhase {
    Show,
    Rebuild,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryDrillState {
    pub target: String,
    pub phase: MemoryPhase,
    pub show_seconds: u32,
    pub placed: BTreeMap<String, String>,
    pub selected_square: Option<String>,
    pub selected_piece: Option<String>,
    pub check: Option<PlacementCheck>,
    pub done: bool,
}

pub fn create_memory_drill(
    entries: &[crate::formats::FnsEntry],
    rng: &mut impl FnMut() -> f64,
) -> MemoryDrillState {
    let target = pick_memory_fen(entries, rng);
    MemoryDrillState {
        show_seconds: memory_display_seconds(count_pieces(&target) as u32),
        target,
        phase: MemoryPhase::Show,
        placed: BTreeMap::new(),
        selected_square: None,
        selected_piece: None,
        check: None,
        done: false,
    }
}

impl MemoryDrillState {
    pub fn restart(
        &mut self,
        entries: &[crate::formats::FnsEntry],
        rng: &mut impl FnMut() -> f64,
    ) {
        *self = create_memory_drill(entries, rng);
    }

    pub fn tick(&mut self) {
        if self.phase != MemoryPhase::Show {
            return;
        }
        if self.show_seconds <= 1 {
            self.show_seconds = 0;
            self.phase = MemoryPhase::Rebuild;
        } else {
            self.show_seconds -= 1;
        }
    }

    pub fn start_round(&mut self, target: String) {
        self.show_seconds = memory_display_seconds(count_pieces(&target) as u32);
        self.target = target;
        self.phase = MemoryPhase::Show;
        self.placed.clear();
        self.selected_square = None;
        self.selected_piece = None;
        self.check = None;
        self.done = false;
    }

    pub fn place(&mut self, square: &str, piece: &str) {
        self.placed.insert(square.to_owned(), piece.to_owned());
        self.check = None;
        self.done = false;
    }

    pub fn select(&mut self, square: &str) {
        if let Some(piece) = self.selected_piece.clone()
            && !self.placed.contains_key(square)
        {
            self.place(square, &piece);
            return;
        }
        self.selected_square = Some(square.to_owned());
    }

    pub fn palette(&mut self, piece: &str) {
        self.selected_piece = Some(piece.to_owned());
        if let Some(square) = self.selected_square.clone() {
            self.place(&square, piece);
            self.selected_square = None;
        }
    }

    pub fn right_click(&mut self, square: &str) {
        self.placed.remove(square);
        self.selected_square = Some(square.to_owned());
        self.selected_piece = None;
        self.check = None;
        self.done = false;
    }

    pub fn run_check(&mut self) -> PlacementCheck {
        let result = check_placement(&self.target, &self.placed);
        if result.wrong.is_empty() {
            self.done = true;
        }
        self.check = Some(result.clone());
        result
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecallDrillState {
    pub line: Vec<RecallStep>,
    pub index: usize,
    pub errors: u32,
    pub hints: u32,
    pub hint: Option<String>,
    pub message: Option<bool>,
    pub done: bool,
}

pub fn create_recall_drill(
    games: &[GameRecord],
    rng: &mut impl FnMut() -> f64,
) -> RecallDrillState {
    RecallDrillState {
        line: pick_recall_line(games, rng),
        index: 0,
        errors: 0,
        hints: 0,
        hint: None,
        message: None,
        done: false,
    }
}

impl RecallDrillState {
    pub fn restart(&mut self, games: &[GameRecord], rng: &mut impl FnMut() -> f64) {
        *self = create_recall_drill(games, rng);
    }

    pub fn current_step(&self) -> Option<&RecallStep> {
        self.line.get(self.index)
    }

    pub fn submit(&mut self, input: &str) {
        if self.done {
            return;
        }
        let Some(step) = self.current_step().cloned() else {
            return;
        };
        let Some(applied) = apply_move_input(&step.fen, input) else {
            self.errors = self.errors.saturating_add(1);
            self.message = Some(false);
            return;
        };
        if !same_position(&applied.fen, &step.fen_after) {
            self.errors = self.errors.saturating_add(1);
            self.message = Some(false);
            return;
        }
        self.hint = None;
        self.message = Some(true);
        if self.index + 1 >= self.line.len() {
            self.done = true;
        } else {
            self.index += 1;
        }
    }

    pub fn show_hint(&mut self) {
        if let Some(step) = self.current_step() {
            self.hint = Some(step.san.clone());
            self.hints = self.hints.saturating_add(1);
        }
    }
}

// ------------------------------------------------------------------ best scores

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VisionDrillId {
    Coordinates,
    FindMoves,
    Knight,
    Glance,
    Between,
    Memory,
    Recall,
}

pub type VisionBestScores = BTreeMap<VisionDrillId, f64>;

pub fn update_best_score(
    best: &mut VisionBestScores,
    drill: VisionDrillId,
    value: f64,
) -> bool {
    let current = best.get(&drill).copied().unwrap_or(0.0);
    if value.is_finite() && value > current {
        best.insert(drill, value);
        true
    } else {
        false
    }
}

pub fn update_best_time(
    best: &mut VisionBestScores,
    drill: VisionDrillId,
    seconds: f64,
) -> bool {
    let replace = match best.get(&drill).copied() {
        None => seconds.is_finite(),
        Some(current) => seconds.is_finite() && seconds < current,
    };
    if replace {
        best.insert(drill, seconds);
    }
    replace
}

pub fn normalize_vision_best_scores(raw: &Value) -> VisionBestScores {
    let mut scores = VisionBestScores::new();
    let Some(object) = raw.as_object() else {
        return scores;
    };
    let pairs = [
        ("coordinates", VisionDrillId::Coordinates),
        ("findMoves", VisionDrillId::FindMoves),
        ("knight", VisionDrillId::Knight),
        ("glance", VisionDrillId::Glance),
        ("between", VisionDrillId::Between),
        ("memory", VisionDrillId::Memory),
        ("recall", VisionDrillId::Recall),
    ];
    for (key, drill) in pairs {
        if let Some(value) = object.get(key).and_then(Value::as_f64)
            && value.is_finite()
            && value >= 0.0
        {
            scores.insert(drill, value);
        }
    }
    scores
}

pub fn load_vision_best_scores(json: &str) -> VisionBestScores {
    serde_json::from_str::<Value>(json)
        .map(|value| normalize_vision_best_scores(&value))
        .unwrap_or_default()
}

pub fn save_vision_best_scores(scores: &VisionBestScores) -> String {
    serde_json::to_string(scores).unwrap_or_else(|_| "{}".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::FnsEntry;

    fn seeded(seed: u32) -> impl FnMut() -> f64 {
        let mut state = seed;
        move || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            f64::from(state) / 4_294_967_296.0
        }
    }

    #[test]
    fn square_and_knight_helpers() {
        assert_eq!(square_color("a1"), Some("dark"));
        assert_eq!(square_color("h1"), Some("light"));
        assert_eq!(square_color("h8"), Some("dark"));
        assert_eq!(square_color("e4"), Some("light"));
        assert_eq!(ALL_SQUARES.len(), 64);
        assert_eq!(knight_moves("d4").len(), 8);
        assert_eq!(knight_moves("a1").len(), 2);
        assert_eq!(knight_distance("a1", "h8"), Some(6));
        let path = knight_path("a1", "h8");
        assert_eq!(path.len(), 7);
        assert_eq!(path.first().map(String::as_str), Some("a1"));
        assert_eq!(path.last().map(String::as_str), Some("h8"));
        assert!(knight_hint("a1", "a1").is_none());
        assert_eq!(format_clock(30.0, false), "0:30");
        assert_eq!(format_clock(65.0, false), "1:05");
        assert_eq!(format_clock(5.0, true), "+0:05");
        assert_eq!(format_clock(-2.0, false), "0:00");
    }

    #[test]
    fn knight_round_keeps_legs_and_minimum() {
        let mut rng = seeded(7);
        let round = make_knight_round(&mut rng, 3);
        assert_eq!(round.targets.len(), 3);
        let mut square = round.start.clone();
        for target in &round.targets {
            assert!(knight_distance(&square, target).unwrap_or(0) >= 2);
            square = target.clone();
        }
        assert!(knight_round_minimum(&round).unwrap_or(0) >= 6);
    }

    #[test]
    fn find_moves_and_remaining() {
        let targets = list_move_targets(
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
        );
        assert_eq!(targets.len(), 20);
        let unique: BTreeSet<_> = targets.iter().map(|t| t.key.as_str()).collect();
        assert_eq!(unique.len(), 20);
        assert!(targets.iter().any(|t| t.san == "e4" && t.from == "e2" && t.to == "e4"));
        let found = vec![targets[0].key.clone(), targets[1].key.clone()];
        assert_eq!(remaining_targets(&targets, &found).len(), targets.len() - 2);
        assert!(list_move_targets("not a fen").is_empty());
    }

    #[test]
    fn glance_questions_are_truthful_and_bounded() {
        let fen = "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4";
        let mut rng = seeded(3);
        let questions = build_glance_questions(fen, &mut rng, 6);
        assert_eq!(questions.len(), 6);
        for question in &questions {
            match question {
                GlanceQuestion::Color { square, answer } => {
                    assert!(glance_answer_is_correct(
                        question,
                        GlanceAnswer::Text(square_color(square).unwrap_or(""))
                    ));
                    let _ = answer;
                }
                GlanceQuestion::Attacked { answer, .. } => {
                    assert!(glance_answer_is_correct(
                        question,
                        GlanceAnswer::Bool(*answer)
                    ));
                    assert!(!glance_answer_is_correct(
                        question,
                        GlanceAnswer::Bool(!*answer)
                    ));
                }
                GlanceQuestion::Defended { answer, .. } => {
                    assert!(glance_answer_is_correct(
                        question,
                        GlanceAnswer::Bool(*answer)
                    ));
                }
            }
        }
        assert!(count_pieces(fen) > 20);
        assert!(build_glance_questions("nope", &mut seeded(1), 4).is_empty());
        assert_eq!(glance_display_seconds(2), 2);
        assert_eq!(glance_display_seconds(80), 8);
    }

    #[test]
    fn board_helpers_and_memory() {
        let mut pieces = BTreeMap::new();
        pieces.insert("e4".into(), "N".into());
        pieces.insert("g1".into(), "K".into());
        assert_eq!(fen_from_pieces(&pieces), "8/8/8/8/4N3/8/8/6K1 w - - 0 1");
        assert_eq!(fen_from_pieces(&BTreeMap::new()), EMPTY_BOARD_FEN);
        assert_eq!(pieces_from_fen("not a fen").len(), 0);

        let target = "8/8/8/8/8/8/8/R3K2R w KQ - 0 1";
        let exact = check_placement(target, &[
            ("a1".into(), "R".into()),
            ("e1".into(), "K".into()),
            ("h1".into(), "R".into()),
        ].into_iter().collect());
        assert_eq!(exact.wrong.len(), 0);
        assert_eq!(exact.correct.len(), 3);
        let rebuilt = check_placement(target, &[
            ("a1".into(), "R".into()),
            ("e1".into(), "Q".into()),
            ("h1".into(), "R".into()),
            ("d4".into(), "P".into()),
        ].into_iter().collect());
        assert!(rebuilt.correct.contains(&"a1".to_owned()));
        assert!(rebuilt.wrong.contains(&"e1".to_owned()));
        assert!(rebuilt.wrong.contains(&"d4".to_owned()));

        assert_eq!(memory_display_seconds(1), 3);
        assert_eq!(memory_display_seconds(80), 10);
        assert_eq!(side_to_move(BETWEEN_START_FEN), Color::White);
        assert_eq!(side_to_move("8/8/8/8/8/8/8/K6k b - - 0 1"), Color::Black);
    }

    #[test]
    fn move_input_and_sequences() {
        let san = apply_move_input(BETWEEN_START_FEN, "d3").unwrap();
        let uci = apply_move_input(BETWEEN_START_FEN, "d2d3").unwrap();
        let spaced = apply_move_input(BETWEEN_START_FEN, "d2 d3").unwrap();
        assert_eq!(san.fen, uci.fen);
        assert_eq!(spaced.fen, san.fen);
        assert_eq!(san.san, "d3");
        assert!(apply_move_input(BETWEEN_START_FEN, "e5").is_none());
        assert!(apply_move_input("bad fen", "e4").is_none());

        let mut rng = seeded(11);
        let puzzle = make_move_sequence(BETWEEN_START_FEN, &mut rng, 3).unwrap();
        assert_eq!(puzzle.solution.len(), 3);
        assert!(!same_position(&puzzle.start_fen, &puzzle.target_fen));
        let mut fen = puzzle.start_fen.clone();
        for mv in &puzzle.solution {
            fen = apply_move_input(&fen, mv).unwrap().fen;
        }
        assert!(same_position(&fen, &puzzle.target_fen));
        assert!(same_position(
            "4k3/8/8/8/8/8/8/4K3 w - - 0 1",
            "4k3/8/8/8/8/8/8/4K3 w - - 9 42"
        ));
        assert!(!same_position(
            "4k3/8/8/8/8/8/8/4K3 w - - 0 1",
            "4k3/8/8/8/8/8/8/4K3 b - - 0 1"
        ));
    }

    #[test]
    fn game_window_and_recall_replay() {
        let game = GameRecord {
            headers: BTreeMap::new(),
            moves: [
                "e2e4", "e7e5", "g1f3", "b8c6", "f1b5", "a7a6", "b5a4", "g8f6", "e1g1",
                "f8e7", "d2d3", "d7d6",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        };
        let first = pick_game_window(&game, &mut || 0.0, 10).unwrap();
        assert_eq!(first.start_fen, "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1");
        assert_eq!(first.moves, game.moves[..10]);
        let late = pick_game_window(&game, &mut || 0.999, 10).unwrap();
        assert_eq!(late.moves, game.moves[2..]);
        assert!(pick_game_window(&GameRecord { headers: BTreeMap::new(), moves: vec!["e2e4".into()] }, &mut || 0.0, 10).is_none());

        let steps = build_move_recall_line(&game, 4);
        assert_eq!(steps.iter().map(|s| s.san.as_str()).collect::<Vec<_>>(), vec!["e4", "e5", "Nf3", "Nc6"]);
        assert_eq!(steps[1].fen, steps[0].fen_after);
        let illegal = build_move_recall_line(&GameRecord {
            headers: BTreeMap::new(),
            moves: vec!["e2e4".into(), "e7e5".into(), "e7e5".into()],
        }, 5);
        assert_eq!(illegal.len(), 2);
    }

    #[test]
    fn parsers_and_best_scores() {
        let levels = parse_find_all_moves_dkv("[[\"8/8/8/8/8/8/8/K6k w - -\"]]");
        assert_eq!(levels.len(), 1);
        assert_eq!(parse_board_at_a_glance_vis("L|8/8/8/8/8/8/8/K6k w - - 0 1").len(), 1);
        assert_eq!(parse_games_mfn("Event T||e2e4||1").len(), 1);

        let mut best = VisionBestScores::new();
        assert!(update_best_score(&mut best, VisionDrillId::Coordinates, 12.0));
        assert!(!update_best_score(&mut best, VisionDrillId::Coordinates, 8.0));
        assert!(update_best_score(&mut best, VisionDrillId::Coordinates, 15.0));
        assert_eq!(best[&VisionDrillId::Coordinates], 15.0);
        assert!(update_best_time(&mut best, VisionDrillId::Between, 40.0));
        assert!(!update_best_time(&mut best, VisionDrillId::Between, 55.0));
        assert!(update_best_time(&mut best, VisionDrillId::Between, 22.0));
        assert_eq!(best[&VisionDrillId::Between], 22.0);

        let picked = pick_memory_fen(
            &[FnsEntry {
                fen: "8/8/8/8/8/8/8/K6k w - - 0 1".into(),
                label: String::new(),
                solution: String::new(),
            }],
            &mut || 0.0,
        );
        assert_eq!(picked, "8/8/8/8/8/8/8/K6k w - - 0 1");
    }

    #[test]
    fn attack_helpers_find_hanging_piece() {
        let pos = GamePosition::from_fen("4k3/n7/8/8/R7/8/8/4K3 w - - 0 1").unwrap();
        let threatened = threatened_squares(&pos);
        let a7 = threatened.iter().find(|t| t.square == "a7").unwrap();
        assert_eq!(a7.status, ThreatStatus::Hanging);
        assert_eq!(a7.attackers, 1);
        assert_eq!(a7.defenders, 0);
        assert_eq!(
            get_attack_count("4k3/n7/8/8/R7/8/8/4K3 w - - 0 1", "a7", Color::White),
            1
        );
    }
    #[test]
    fn drill_states_follow_countdown_and_submit_rules() {
        let mut rng = seeded(5);
        let mut coordinate = create_coordinate_drill(&mut rng);
        let prompt = coordinate.prompt.clone();
        let wrong = if prompt == "a1" { "h8" } else { "a1" };
        coordinate.answer(wrong, &mut rng);
        assert_eq!(coordinate.errors, 1);
        assert!(!coordinate.running);
        coordinate.restart(&mut rng);
        assert_eq!(coordinate.seconds_left, COORDINATE_ROUND_SECONDS);
        for _ in 0..COORDINATE_ROUND_SECONDS {
            coordinate.tick();
        }
        assert_eq!(coordinate.seconds_left, 0);
        assert!(!coordinate.running);

        let mut find = create_find_moves_drill(&[], &mut || 0.0);
        let target = find.targets[0].clone();
        find.play(&target.from, &target.to);
        assert_eq!(find.found, vec![target.key.clone()]);
        find.play(&target.from, &target.to);
        assert_eq!(find.errors, 1);
        find.restart(&[], &mut || 0.0);
        assert!(find.found.is_empty());

        let mut knight = create_knight_drill(&mut rng);
        assert_eq!(knight.square, knight.round.start);
        knight.show_hint();
        assert!(knight.hints == 1 || knight.hint.is_none());
        knight.restart(&mut rng);
        assert_eq!(knight.moves, 0);

        let mut glance = create_glance_drill_begin(GLANCE_POSITIONS[0]);
        let show = glance.show_seconds;
        for _ in 0..show {
            glance.tick(&mut rng);
        }
        assert_eq!(glance.phase, GlancePhase::Quiz);
        assert_eq!(glance.questions.len(), 4);
        let first_answer = match &glance.questions[0] {
            GlanceQuestion::Color { answer, .. } => GlanceAnswer::Text(*answer),
            GlanceQuestion::Attacked { answer, .. } | GlanceQuestion::Defended { answer, .. } => {
                GlanceAnswer::Bool(*answer)
            }
        };
        assert_eq!(glance.answer(first_answer), Some(true));
        assert_eq!(glance.correct, 1);
        glance.restart(&[], &mut rng);
        assert_eq!(glance.phase, GlancePhase::Show);

        let mut between = BetweenDrillState {
            puzzle: make_move_sequence(BETWEEN_START_FEN, &mut rng, 3),
            fen: BETWEEN_START_FEN.to_owned(),
            sans: Vec::new(),
            errors: 0,
            solved: false,
            message: None,
        };
        between.submit("not a move");
        assert_eq!(between.errors, 1);
        assert_eq!(between.message.as_deref(), Some(TRAINING_INVALID_MOVE));
        between.restart(&[], &mut rng);
        assert_eq!(between.errors, 0);

        let mut memory = create_memory_drill(&[], &mut rng);
        assert_eq!(memory.target, MEMORY_FALLBACK_FEN);
        let show = memory.show_seconds;
        for _ in 0..show {
            memory.tick();
        }
        assert_eq!(memory.phase, MemoryPhase::Rebuild);
        memory.place("e4", "N");
        assert!(memory.run_check().wrong.contains(&"e4".to_owned()));
        memory.restart(&[], &mut rng);
        assert!(memory.placed.is_empty());

        let mut recall = create_recall_drill(&[], &mut rng);
        assert_eq!(recall.line.len(), RECALL_PLIES);
        recall.show_hint();
        assert_eq!(recall.hints, 1);
        assert!(recall.hint.is_some());
        recall.submit("not a move");
        assert_eq!(recall.errors, 1);
        assert_eq!(recall.message, Some(false));
        recall.restart(&[], &mut rng);
        assert_eq!(recall.errors, 0);
        assert_eq!(recall.index, 0);
    }

}
