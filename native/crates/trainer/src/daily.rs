//! Daily test / Challenge 101 / strength estimate helpers on top of the
//! shared history and deterministic RNG in `progress`.

use std::collections::BTreeSet;

use chess_core::{GamePosition, Variant};
use serde::{Deserialize, Serialize};

use crate::formats::{GameRecord, parse_fns};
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

pub fn seeded_shuffle<T: Clone>(items: &[T], seed: u32) -> Vec<T> {
    let mut rng = SeededRng::new(seed);
    let mut out = items.to_vec();
    rng.shuffle(&mut out);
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
}
