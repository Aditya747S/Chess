//! Daily Test, Challenge 101 and Strength test helpers ported from v0.3.3
//! `src/utils/dailyTest.ts` (backed by the shared math in `crate::progress`).

pub use crate::progress::{
    CHALLENGE_101_COUNT, CP_CEILING, CP_LOSS_PER_POINT, DAILY_TEST_COUNT, DayResult,
    EngineScore as ScoreKind, HISTORY_CAP, HistoryMap, STRENGTH_SAMPLE_SIZE, SeededRng,
    StrengthAttempt, average_score, average_time, centipawn_loss, challenge_day_score,
    challenge_points, difficulty_from_label, estimate_elo, hash_string, history_entries,
    pick_challenge_indices, pick_daily_indices, pick_indices, position_score, record_history,
    record_strength_attempt, score_to_centipawns, solve_rate,
};

pub const DAILY_TEST_STORAGE_KEY: &str = "daily-test-history-v1";
pub const CHALLENGE_101_STORAGE_KEY: &str = "challenge-101-history-v1";
pub const STRENGTH_STORAGE_KEY: &str = "strength-attempts-v1";
pub const GAMES_FILE: &str = "/training/games/positions-games.mfn";

pub const TACTICS_FILES: &[&str] = &[
    "/training/tactics/mate.fns",
    "/training/tactics/tactic1.fns",
    "/training/tactics/tactic2.fns",
    "/training/tactics/tactic3.fns",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoolPosition {
    pub id: String,
    pub fen: String,
    pub label: String,
    pub answer: String,
    pub difficulty: u32,
}

/// Deterministic Fisher-Yates shuffle using [`SeededRng`].
pub fn seeded_shuffle<T: Clone>(items: &[T], seed: u32) -> Vec<T> {
    let mut rng = SeededRng::new(seed);
    let mut out = items.to_vec();
    let len = out.len();
    for i in (1..len).rev() {
        let j = rng.next_index(i + 1);
        out.swap(i, j);
    }
    out
}

/// Picks `count` unique items deterministically for a date key string.
pub fn pick_daily_positions<'a>(
    pool: &'a [PoolPosition],
    date_key: &str,
    count: usize,
) -> Vec<&'a PoolPosition> {
    pick_indices(pool.len(), count, hash_string(date_key))
        .into_iter()
        .filter_map(|idx| pool.get(idx))
        .collect()
}

pub fn pick_challenge_positions<'a>(
    pool: &'a [PoolPosition],
    date_key: &str,
) -> Vec<&'a PoolPosition> {
    pick_challenge_indices(pool.len(), hash_string(date_key))
        .into_iter()
        .filter_map(|idx| pool.get(idx))
        .collect()
}

pub fn pick_strength_positions<'a>(
    pool: &'a [PoolPosition],
    seed_key: &str,
) -> Vec<&'a PoolPosition> {
    pick_indices(pool.len(), STRENGTH_SAMPLE_SIZE, hash_string(seed_key))
        .into_iter()
        .filter_map(|idx| pool.get(idx))
        .collect()
}
