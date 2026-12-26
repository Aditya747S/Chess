//! Daily test / Challenge 101 / strength estimate helpers on top of the
//! shared history and deterministic RNG in `progress`.

use std::collections::BTreeSet;

use chess_core::{GamePosition, Role, Square, Variant};
use serde::{Deserialize, Serialize};

use crate::formats::{GameRecord, parse_fns, parse_games_mfn};
use crate::lines::solution_to_uci;
use crate::progress::{SeededRng, difficulty_from_label, hash_string};

pub use crate::progress::{
    CHALLENGE_101_COUNT, CP_CEILING, CP_LOSS_PER_POINT, DAILY_TEST_COUNT, DayResult,
    EngineScore as ScoreKind, HISTORY_CAP, HistoryMap, STRENGTH_SAMPLE_SIZE, StrengthAttempt,
    average_score, average_time, centipawn_loss, challenge_day_score, challenge_points,
    estimate_elo, history_entries, pick_challenge_indices, pick_daily_indices, pick_indices,
    position_score, record_history, record_strength_attempt, score_to_centipawns, solve_rate,
};

pub const DAILY_TEST_STORAGE_KEY: &str = "daily-test-history-v1";
pub const CHALLENGE_101_STORAGE_KEY: &str = "challenge-101-history-v1";
pub const STRENGTH_STORAGE_KEY: &str = "strength-attempts-v1";

pub const TACTICS_FILES: [&str; 10] = [
    "/training/library/Tactics/Tactics by Uwe Auerswald/Different themes_0.fns",
    "/training/library/Tactics/Tactics by Uwe Auerswald/Different themes_1.fns",
    "/training/library/Tactics/Tactics by Uwe Auerswald/Different themes_2.fns",
    "/training/library/Tactics/Tactics by Uwe Auerswald/Different themes_3.fns",
    "/training/library/Tactics/Tactics by Uwe Auerswald/Different themes_4.fns",
    "/training/library/Tactics/Tactics by Uwe Auerswald/Pin_0.fns",
    "/training/library/Tactics/Tactics by Uwe Auerswald/Pin_1.fns",
    "/training/library/Tactics/Tactics by Uwe Auerswald/Decoy_0.fns",
    "/training/library/Tactics/Tactics by Uwe Auerswald/Deflection_0.fns",
    "/training/library/Tactics/Tactics by Uwe Auerswald/Removal_0.fns",
];

pub const GAMES_FILE: &str = "/training/games/positions-games.mfn";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PoolPosition {
    pub id: String,
    pub fen: String,
    pub solution: Vec<String>,
    pub label: String,
    pub difficulty: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrengthPosition {
    pub id: String,
    pub fen: String,
}

pub fn date_key(year: i32, month: u32, day: u32) -> String {
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn seeded_rng(seed: u32) -> impl FnMut() -> f64 {
    let mut rng = SeededRng::new(seed);
    move || rng.next_f64()
}

pub fn seeded_shuffle<T: Clone>(items: &[T], rng: &mut impl FnMut() -> f64) -> Vec<T> {
    let mut out = items.to_vec();
    for index in (1..out.len()).rev() {
        let roll = rng();
        let roll = if roll.is_finite() { roll.clamp(0.0, 1.0) } else { 0.0 };
        let target = ((roll * (index + 1) as f64).floor() as usize).min(index);
        out.swap(index, target);
    }
    out
}

fn pick_positions<'a>(
    pool: &'a [PoolPosition],
    count: usize,
    seed_key: &str,
) -> Vec<&'a PoolPosition> {
    let mut order: Vec<usize> = (0..pool.len()).collect();
    let mut rng = SeededRng::new(hash_string(seed_key));
    rng.shuffle(&mut order);
    order
        .into_iter()
        .take(count.min(pool.len()))
        .filter_map(|index| pool.get(index))
        .collect()
}

pub fn pick_daily_positions<'a>(
    pool: &'a [PoolPosition],
    key: &str,
    count: usize,
) -> Vec<&'a PoolPosition> {
    pick_positions(pool, count, &format!("daily:{key}"))
}

pub fn pick_challenge_positions<'a>(
    pool: &'a [PoolPosition],
    key: &str,
    count: usize,
) -> Vec<&'a PoolPosition> {
    pick_positions(pool, count, &format!("challenge:{key}"))
}

/// FEN after `ply` moves of a standard game, or `None` when illegal.
pub fn position_at_ply(moves: &[String], ply: usize) -> Option<String> {
    let mut pos = GamePosition::start(Variant::Standard);
    for uci in moves.iter().take(ply) {
        let mv = pos.parse_uci(uci).ok()?;
        if !pos.is_legal(mv) {
            return None;
        }
        pos.play_unchecked(mv);
    }
    Some(pos.to_fen())
}

/// Random middlegame positions from a game collection, one per game.
pub fn pick_strength_positions(
    games: &[GameRecord],
    key: &str,
    count: usize,
) -> Vec<StrengthPosition> {
    let mut rng = SeededRng::new(hash_string(&format!("strength:{key}")));
    let mut order: Vec<usize> = (0..games.len()).collect();
    rng.shuffle(&mut order);
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for index in order {
        if out.len() >= count {
            break;
        }
        let Some(game) = games.get(index) else {
            continue;
        };
        if game.moves.len() <= 10 {
            continue;
        }
        let last = (game.moves.len() - 1).min(100);
        if last < 10 {
            continue;
        }
        let roll = rng.next_f64();
        let ply = 10 + ((roll * (last - 10 + 1) as f64).floor() as usize);
        let Some(fen) = position_at_ply(&game.moves, ply) else {
            continue;
        };
        if !seen.insert(fen.clone()) {
            continue;
        }
        out.push(StrengthPosition {
            id: format!("strength-{}", out.len()),
            fen,
        });
    }
    out
}

/// A short game for the miniature card, or `None` when the collection has none.
pub fn pick_miniature<'a>(
    games: &'a [GameRecord],
    key: &str,
) -> Option<&'a GameRecord> {
    let short: Vec<&GameRecord> = games
        .iter()
        .filter(|game| (10..=50).contains(&game.moves.len()))
        .collect();
    if short.is_empty() {
        return None;
    }
    let index = (hash_string(&format!("miniature:{key}")) as usize) % short.len();
    short.get(index).copied()
}

/// Auto-queen move built from board squares, matching the daily/challenge
/// modal `moveUci` helper.
pub fn move_uci_auto_queen(fen: &str, orig: &str, dest: &str) -> Option<String> {
    let mut pos = GamePosition::from_fen(fen).ok()?;
    let from = orig.parse::<Square>().ok()?;
    let to = dest.parse::<Square>().ok()?;
    let promotion = pos
        .piece_at(from)
        .is_some_and(|piece| piece.role == Role::Pawn)
        && matches!(to.rank().to_u32(), 0 | 7);
    let suffix = if promotion { "q" } else { "" };
    let uci = format!("{from}{to}{suffix}");
    let mv = pos.parse_uci(&uci).ok()?;
    if !pos.is_legal(mv) {
        return None;
    }
    Some(pos.uci(mv))
}

/// Centipawn loss for a daily-test move (best/after are for the mover).
pub fn daily_move_loss(best_cp: Option<i32>, after_cp: Option<i32>, solved: bool) -> i32 {
    match (best_cp, after_cp) {
        (Some(best), Some(after)) => centipawn_loss(best, -after),
        _ if solved => 0,
        _ => 300,
    }
}

/// Centipawn loss for a strength-test move (falls back to a fixed 500 cp loss).
pub fn strength_move_loss(best_cp: Option<i32>, after_cp: Option<i32>) -> i32 {
    match (best_cp, after_cp) {
        (Some(best), Some(after)) => centipawn_loss(best, -after),
        _ => 500,
    }
}

pub fn daily_day_result(
    date: &str,
    losses: &[i32],
    times_ms: &[u64],
    positions: usize,
) -> DayResult {
    let scores: Vec<i32> = losses.iter().map(|loss| position_score(*loss) as i32).collect();
    DayResult {
        date: date.to_owned(),
        score: average_score(&scores),
        avg_time_ms: average_time(times_ms),
        positions: positions as u32,
    }
}

pub fn strength_attempt_for(date: &str, losses: &[i32], positions: usize) -> StrengthAttempt {
    let as_f64: Vec<f64> = losses.iter().map(|loss| f64::from(*loss)).collect();
    let avg_cp_loss = if as_f64.is_empty() {
        0.0
    } else {
        (as_f64.iter().sum::<f64>() / as_f64.len() as f64).round()
    };
    let rate = solve_rate(&as_f64);
    StrengthAttempt {
        date: date.to_owned(),
        elo: estimate_elo(avg_cp_loss, rate),
        avg_cp_loss,
        solve_rate: rate,
        positions: positions as u32,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Challenge101State {
    pub earned: u32,
    pub possible: u32,
    pub solved: u32,
}

impl Challenge101State {
    pub fn record_answer(&mut self, difficulty: u32, correct: bool) -> u32 {
        let points = challenge_points(difficulty);
        self.possible = self.possible.saturating_add(points);
        if correct {
            self.earned = self.earned.saturating_add(points);
            self.solved = self.solved.saturating_add(1);
        }
        points
    }

    pub fn day_result(&self, date: &str, positions: usize) -> DayResult {
        DayResult {
            date: date.to_owned(),
            score: challenge_day_score(self.earned, self.possible),
            avg_time_ms: 0,
            positions: positions as u32,
        }
    }
}

/// `.fns` text -> playable positions with their UCI solutions.
pub fn pool_from_fns_text(text: &str, source: &str) -> Vec<PoolPosition> {
    let mut pool = Vec::new();
    for (index, entry) in parse_fns(text).into_iter().enumerate() {
        if GamePosition::from_fen(&entry.fen).is_err() {
            continue;
        }
        let solution = solution_to_uci(&entry.fen, &entry.solution);
        if solution.is_empty() {
            continue;
        }
        pool.push(PoolPosition {
            id: format!("{source}#{index}"),
            fen: entry.fen,
            difficulty: difficulty_from_label(&entry.label, solution.len()),
            solution,
            label: entry.label,
        });
    }
    pool
}

/// Loads all bundled tactic texts supplied by the host reader callback.
pub fn load_tactics_pool_with(
    mut read_text: impl FnMut(&str) -> Option<String>,
) -> Vec<PoolPosition> {
    let mut pool = Vec::new();
    for file in TACTICS_FILES {
        if let Some(text) = read_text(file) {
            pool.extend(pool_from_fns_text(&text, file));
        }
    }
    pool
}

/// Loads the bundled game collection through the host's text reader.
pub fn load_games_with(mut read_text: impl FnMut(&str) -> Option<String>) -> Vec<GameRecord> {
    read_text(GAMES_FILE)
        .map(|text| parse_games_mfn(&text))
        .unwrap_or_default()
}

/// Synchronous text form of `loadTacticsPool` for already-read files.
pub fn load_tactics_pool_from_texts(texts: &[String]) -> Vec<PoolPosition> {
    let mut pool = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        let source = TACTICS_FILES
            .get(index)
            .copied()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("tactics#{index}"));
        pool.extend(pool_from_fns_text(text, &source));
    }
    pool
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

    fn pool(size: usize) -> Vec<PoolPosition> {
        (0..size)
            .map(|i| PoolPosition {
                id: format!("p{i}"),
                fen: START.to_owned(),
                solution: vec!["e2e4".to_owned()],
                label: format!("position {i}"),
                difficulty: 1 + (i as u32 % 5),
            })
            .collect()
    }

    #[test]
    fn date_and_deterministic_selection() {
        assert_eq!(date_key(2026, 1, 5), "2026-01-05");
        assert_eq!(date_key(2026, 12, 23), "2026-12-23");
        let positions = pool(40);
        let first = pick_daily_positions(&positions, "2026-12-23", DAILY_TEST_COUNT);
        let same = pick_daily_positions(&positions, "2026-12-23", DAILY_TEST_COUNT);
        assert_eq!(
            first.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            same.iter().map(|p| p.id.as_str()).collect::<Vec<_>>()
        );
        let next = pick_daily_positions(&positions, "2026-12-24", DAILY_TEST_COUNT);
        assert_ne!(
            first.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            next.iter().map(|p| p.id.as_str()).collect::<Vec<_>>()
        );
        let challenge =
            pick_challenge_positions(&positions, "2026-12-23", CHALLENGE_101_COUNT);
        assert_eq!(challenge.len(), 10);
        let unique: BTreeSet<_> = challenge.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(unique.len(), 10);
    }

    #[test]
    fn position_replay_and_strength_positions() {
        assert_eq!(position_at_ply(&[], 0).as_deref(), Some(START));
        assert!(position_at_ply(&["e2e4".into()], 1).unwrap().contains("4P3"));
        assert!(position_at_ply(&["e2e5".into()], 1).is_none());

        let game = GameRecord {
            headers: Default::default(),
            moves: [
                "e2e4", "e7e5", "g1f3", "b8c6", "f1c4", "g8f6", "d2d3", "f8c5",
                "c2c3", "d7d6", "e1g1",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        };
        let positions = pick_strength_positions(&[game.clone()], "seed", 3);
        assert_eq!(positions.len(), 1);
        assert_eq!(positions[0].fen.split(' ').count(), 6);
        assert_eq!(positions, pick_strength_positions(&[game], "seed", 3));
    }

    #[test]
    fn miniature_and_fns_pool() {
        let short = GameRecord {
            headers: [
                ("White".to_owned(), "A".to_owned()),
                ("Black".to_owned(), "B".to_owned()),
            ]
            .into_iter()
            .collect(),
            moves: vec!["e2e4".to_owned(); 20],
        };
        let long = GameRecord {
            headers: [("White".to_owned(), "B".to_owned())].into_iter().collect(),
            moves: vec!["e2e4".to_owned(); 120],
        };
        assert_eq!(
            pick_miniature(&[long.clone(), short.clone()], "day")
                .and_then(|g| g.headers.get("White"))
                .map(String::as_str),
            Some("A")
        );
        assert!(pick_miniature(&[long], "day").is_none());

        let entries = pool_from_fns_text(
            "6k1/5ppp/8/8/8/8/8/R6K w - - 0 1|back rank<br>Difficulty **|1. Ra8#|mate\n8/8/8/8/8/8/8/K6k w - - 0 1|nothing playable|\n",
            "sample.fns",
        );
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].fen, "6k1/5ppp/8/8/8/8/8/R6K w - - 0 1");
        assert_eq!(entries[0].solution, vec!["a1a8"]);
        assert_eq!(entries[0].difficulty, 2);
    }

    #[test]
    fn shared_history_storage_caps_apply() {
        let mut history = HistoryMap::new();
        for day in 1..=5 {
            record_history(
                &mut history,
                DayResult {
                    date: format!("2026-01-0{day}"),
                    score: day * 10,
                    avg_time_ms: 1000,
                    positions: 5,
                },
                3,
            );
        }
        assert_eq!(history.len(), 3);
        let mut attempts = Vec::new();
        for elo in [1200, 1400, 1600] {
            record_strength_attempt(
                &mut attempts,
                StrengthAttempt {
                    date: "2026-01-01".into(),
                    elo,
                    avg_cp_loss: 10.0,
                    solve_rate: 0.5,
                    positions: 8,
                },
                2,
            );
        }
        assert_eq!(attempts.len(), 2);
        assert_eq!(attempts[0].elo, 1600);
    }
    #[test]
    fn seeded_rng_shuffle_and_text_loaders() {
        let mut a = seeded_rng(123);
        let mut b = seeded_rng(123);
        assert_eq!(a(), b());
        assert_eq!(a(), b());
        let mut rng = seeded_rng(7);
        let shuffled = seeded_shuffle(&[1, 2, 3, 4, 5], &mut rng);
        let mut sorted = shuffled.clone();
        sorted.sort();
        assert_eq!(sorted, vec![1, 2, 3, 4, 5]);

        let entries = load_tactics_pool_from_texts(&[
            "6k1/5ppp/8/8/8/8/8/R6K w - - 0 1|back rank|1. Ra8#".to_owned(),
            "8/8/8/8/8/8/8/K6k w - - 0 1|nothing|".to_owned(),
        ]);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, format!("{}#0", TACTICS_FILES[0]));
        let loaded = load_tactics_pool_with(|file| {
            (file == TACTICS_FILES[0]).then(|| {
                "6k1/5ppp/8/8/8/8/8/R6K w - - 0 1|back rank|1. Ra8#".to_owned()
            })
        });
        assert_eq!(loaded.len(), 1);
        let games = load_games_with(|file| {
            (file == GAMES_FILE).then(|| "Event T||e2e4 e7e5||1".to_owned())
        });
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].moves, vec!["e2e4", "e7e5"]);
    }

    #[test]
    fn modal_loss_fallbacks_and_summaries() {
        assert_eq!(daily_move_loss(None, None, true), 0);
        assert_eq!(daily_move_loss(None, None, false), 300);
        assert_eq!(daily_move_loss(Some(100), Some(-40), false), 60);
        assert_eq!(strength_move_loss(None, Some(0)), 500);
        assert_eq!(strength_move_loss(Some(100), Some(-20)), 80);
        let result = daily_day_result("2026-01-01", &[0, 250], &[1000, 3000], 2);
        assert_eq!(result.score, 88);
        assert_eq!(result.avg_time_ms, 2000);
        assert_eq!(result.positions, 2);
        let attempt = strength_attempt_for("2026-01-01", &[0, 50, 400], 3);
        assert_eq!(attempt.avg_cp_loss, 150.0);
        assert!((attempt.solve_rate - 2.0 / 3.0).abs() < 1e-12);
        assert_eq!(move_uci_auto_queen(START, "e2", "e4").as_deref(), Some("e2e4"));
        assert!(move_uci_auto_queen(START, "e2", "e5").is_none());
        assert_eq!(
            move_uci_auto_queen("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", "a7", "a8").as_deref(),
            Some("a7a8q")
        );
        let mut challenge = Challenge101State::default();
        assert_eq!(challenge.record_answer(2, true), 20);
        assert_eq!(challenge.record_answer(4, false), 40);
        assert_eq!(challenge.earned, 20);
        assert_eq!(challenge.possible, 60);
        assert_eq!(challenge.solved, 1);
        assert_eq!(challenge.day_result("2026-01-01", 2).score, 33);
    }

}
