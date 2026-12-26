//! Mate-line helpers (replayed from `lines`), mate-course re-exports and the
//! Mate 15 (`mate.15`) drill session.

use std::sync::Arc;

use chess_core::GamePosition;
use serde::{Deserialize, Serialize};

pub use crate::formats::{Mate15Record, parse_mate15, parse_mate15_dict};
pub use crate::lines::{
    MATE_MAX_PLIES, MATE_NODE_BUDGET, MateLineStep, find_mate_line, find_mate_line_default,
    legal_line, pick_defender_move, play_uci, resolve_alternatives, san_token, solution_to_uci,
    strip_variations, uci_line_to_san,
};
pub use crate::mate_course::{
    MATE_COURSE_STORAGE_KEY, MateLevel, begin_mate_block, build_mate_course, build_mate_levels,
    complete_mate_block, empty_mate_course_progress, first_unpassed_block, format_mate_line,
    is_level_unlocked, load_mate_course_progress, mate_entries_from_fns,
    normalize_mate_course_progress, record_mate_error, save_mate_course_progress,
};
use crate::progress::SeededRng;

pub const MATE15_TIME_BUDGET_MS: u64 = 15_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mate15Phase {
    Key,
    Answer,
    Solved,
    Failed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mate15Stats {
    pub solved: u32,
    pub played: u32,
    pub total_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mate15Session {
    pub records: Arc<[Mate15Record]>,
    pub index: usize,
    pub seed: u32,
    pub fen: String,
    pub phase: Mate15Phase,
    pub key_move: String,
    pub defense: Option<String>,
    pub answer: Option<String>,
    pub last_move: Option<String>,
    pub tries: u32,
    pub started_at: i64,
    pub elapsed_ms: u64,
    pub within_budget: Option<bool>,
    pub stats: Mate15Stats,
}

pub fn pick_defense(record: &Mate15Record, seed: u32) -> Option<&str> {
    if record.replies.is_empty() {
        return None;
    }
    let mut rng = SeededRng::new(seed);
    let roll = rng.next_f64();
    let index = ((roll * record.replies.len() as f64).floor() as usize)
        .min(record.replies.len() - 1);
    record.replies.get(index).map(|(reply, _)| reply.as_str())
}

pub fn response_for<'a>(record: &'a Mate15Record, reply: &str) -> Option<&'a str> {
    record
        .replies
        .iter()
        .find(|(key, _)| key == reply)
        .map(|(_, value)| value.as_str())
}

pub fn create_mate15_session(
    records: Arc<[Mate15Record]>,
    index: usize,
    seed: u32,
    now_ms: i64,
    stats: Mate15Stats,
) -> Option<Mate15Session> {
    let record = records.get(index)?;
    let fen = record.fen.clone();
    let key_move = record.key_move.clone();
    Some(Mate15Session {
        records,
        index,
        seed,
        fen,
        phase: Mate15Phase::Key,
        key_move,
        defense: None,
        answer: None,
        last_move: None,
        tries: 0,
        started_at: now_ms,
        elapsed_ms: 0,
        within_budget: None,
        stats,
    })
}

pub fn next_mate15_position(session: &Mate15Session, now_ms: i64) -> Option<Mate15Session> {
    create_mate15_session(
        Arc::clone(&session.records),
        session.index + 1,
        session.seed,
        now_ms,
        session.stats,
    )
}

pub fn mate15_elapsed(session: &Mate15Session, now_ms: i64) -> i64 {
    match session.phase {
        Mate15Phase::Solved | Mate15Phase::Failed => session.elapsed_ms as i64,
        _ => (now_ms - session.started_at).max(0),
    }
}

pub fn mate15_remaining(session: &Mate15Session, now_ms: i64) -> i64 {
    (MATE15_TIME_BUDGET_MS as i64 - mate15_elapsed(session, now_ms)).max(0)
}

pub fn format_mate15_seconds(ms: i64) -> String {
    format!("{:.1}", ms as f64 / 1000.0)
}

/// Splits the shipped `event,year,player` info string.
pub fn mate15_info_parts(info: &str) -> (String, String, String) {
    let mut parts = info.splitn(3, ',');
    let event = parts.next().unwrap_or("").trim().to_owned();
    let year = parts.next().unwrap_or("").trim().to_owned();
    let player = parts.collect::<Vec<_>>().join(",").trim().to_owned();
    (event, year, player)
}

pub fn mate15_show_hint(session: &Mate15Session) -> Option<String> {
    (session.tries >= 2)
        .then(|| mate15_hint_san(session))
        .flatten()
}

pub fn mate15_average_ms(stats: &Mate15Stats) -> f64 {
    if stats.solved == 0 {
        0.0
    } else {
        stats.total_ms as f64 / f64::from(stats.solved)
    }
}

pub fn mate15_hint(session: &Mate15Session) -> Option<&str> {
    match session.phase {
        Mate15Phase::Key => Some(&session.key_move),
        Mate15Phase::Answer => session.answer.as_deref(),
        _ => None,
    }
}

pub fn mate15_hint_san(session: &Mate15Session) -> Option<String> {
    let hint = mate15_hint(session)?;
    let pos = GamePosition::from_fen(&session.fen).ok()?;
    let mv = pos.parse_uci(hint).ok()?;
    if !pos.is_legal(mv) {
        return None;
    }
    Some(pos.san(mv))
}

fn finish_mate15(
    mut session: Mate15Session,
    fen: String,
    last_move: String,
    now_ms: i64,
) -> Mate15Session {
    let elapsed_ms = (now_ms - session.started_at).max(0) as u64;
    let within_budget = elapsed_ms <= MATE15_TIME_BUDGET_MS;
    session.fen = fen;
    session.phase = Mate15Phase::Solved;
    session.last_move = Some(last_move);
    session.elapsed_ms = elapsed_ms;
    session.within_budget = Some(within_budget);
    session.stats.played = session.stats.played.saturating_add(1);
    if within_budget {
        session.stats.solved = session.stats.solved.saturating_add(1);
        session.stats.total_ms = session.stats.total_ms.saturating_add(elapsed_ms);
    }
    session
}

fn fail_mate15(mut session: Mate15Session, now_ms: i64) -> Mate15Session {
    let elapsed_ms = ((now_ms - session.started_at).max(0) as u64).min(MATE15_TIME_BUDGET_MS);
    session.phase = Mate15Phase::Failed;
    session.elapsed_ms = elapsed_ms;
    session.within_budget = Some(false);
    session.stats.played = session.stats.played.saturating_add(1);
    session
}

pub fn expire_mate15(session: &Mate15Session, now_ms: i64) -> Mate15Session {
    match session.phase {
        Mate15Phase::Key | Mate15Phase::Answer => {
            if now_ms - session.started_at < MATE15_TIME_BUDGET_MS as i64 {
                session.clone()
            } else {
                fail_mate15(session.clone(), now_ms)
            }
        }
        _ => session.clone(),
    }
}

pub fn play_mate15_move(session: &Mate15Session, uci: &str, now_ms: i64) -> Mate15Session {
    if !matches!(session.phase, Mate15Phase::Key | Mate15Phase::Answer) {
        return session.clone();
    }
    let Ok(pos) = GamePosition::from_fen(&session.fen) else {
        return session.clone();
    };
    let Ok(mv) = pos.parse_uci(uci) else {
        return session.clone();
    };
    if !pos.is_legal(mv) {
        return session.clone();
    }
    let Some(record) = session.records.get(session.index) else {
        return session.clone();
    };
    if session.phase == Mate15Phase::Key {
        if uci == record.key_move {
            let mut after_key = pos.clone();
            after_key.play_unchecked(mv);
            let after_key_fen = after_key.to_fen();
            if after_key.is_checkmate() {
                return finish_mate15(session.clone(), after_key_fen, uci.to_owned(), now_ms);
            }
            let defense = pick_defense(record, session.seed.wrapping_add(session.index as u32));
            let Some(defense) = defense.map(str::to_owned) else {
                return fail_mate15(session.clone(), now_ms);
            };
            let Ok(def_mv) = after_key.parse_uci(&defense) else {
                return fail_mate15(session.clone(), now_ms);
            };
            if !after_key.is_legal(def_mv) {
                return fail_mate15(session.clone(), now_ms);
            }
            after_key.play_unchecked(def_mv);
            let mut next = session.clone();
            next.fen = after_key.to_fen();
            next.phase = Mate15Phase::Answer;
            next.answer = response_for(record, &defense).map(str::to_owned);
            next.defense = Some(defense.clone());
            next.last_move = Some(defense);
            return next;
        }
        let mut mate_check = pos.clone();
        mate_check.play_unchecked(mv);
        if mate_check.is_checkmate() {
            return finish_mate15(session.clone(), mate_check.to_fen(), uci.to_owned(), now_ms);
        }
        let mut next = session.clone();
        next.tries = next.tries.saturating_add(1);
        return next;
    }
    if session.answer.as_deref() == Some(uci) {
        let mut after = pos.clone();
        after.play_unchecked(mv);
        return finish_mate15(session.clone(), after.to_fen(), uci.to_owned(), now_ms);
    }
    let mut next = session.clone();
    next.tries = next.tries.saturating_add(1);
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST_LINE: &str = "8/4K1P1/4B3/4k3/4r3/4R3/8/6Q1 w - - 0 1|Shahmat besteciliyi,2006,ABDULLAYEV Elmar|g1e1|{'e5f4': 'e1g3', 'e4e3': 'e1e3', 'e5d4': 'e1c3'}";

    #[test]
    fn mate15_parses_and_solves_with_seeded_defense() {
        let records: Arc<[Mate15Record]> = Arc::from(parse_mate15(FIRST_LINE));
        assert_eq!(records.len(), 1);
        let session = create_mate15_session(Arc::clone(&records), 0, 5, 0, Mate15Stats::default()).unwrap();
        assert_eq!(session.phase, Mate15Phase::Key);
        assert_eq!(mate15_hint_san(&session).as_deref(), Some("Qe1"));
        let after_key = play_mate15_move(&session, &records[0].key_move, 1000);
        assert_eq!(after_key.phase, Mate15Phase::Answer);
        let defense = after_key.defense.clone().unwrap();
        assert_eq!(after_key.answer.as_deref(), response_for(&records[0], &defense));
        let legal: Vec<String> = GamePosition::from_fen(&after_key.fen)
            .unwrap()
            .legal_moves()
            .iter()
            .map(|mv| {
                let pos = GamePosition::from_fen(&after_key.fen).unwrap();
                pos.uci(*mv)
            })
            .collect();
        let wrong_move = legal
            .into_iter()
            .find(|uci| Some(uci.as_str()) != after_key.answer.as_deref())
            .unwrap();
        let wrong_state = play_mate15_move(&after_key, &wrong_move, 1500);
        assert_eq!(wrong_state.tries, 1);
        let answer = after_key.answer.clone().unwrap();
        let solved = play_mate15_move(&wrong_state, &answer, 3000);
        assert_eq!(solved.phase, Mate15Phase::Solved);
        assert_eq!(solved.within_budget, Some(true));
        assert_eq!(solved.stats, Mate15Stats { solved: 1, played: 1, total_ms: 3000 });
        assert_eq!(expire_mate15(&session, MATE15_TIME_BUDGET_MS as i64).phase, Mate15Phase::Failed);
    }

    #[test]
    fn mate15_accepts_immediate_mate_and_advances() {
        let record = Mate15Record {
            fen: "7k/5Q2/6K1/8/8/8/8/8 w - - 0 1".into(),
            info: String::new(),
            key_move: "f7f1".into(),
            replies: vec![("h8g8".into(), "f1f8".into())],
        };
        let records: Arc<[Mate15Record]> = Arc::from(vec![record]);
        let session = create_mate15_session(records.clone(), 0, 1, 0, Mate15Stats::default()).unwrap();
        let solved = play_mate15_move(&session, "f7f8", 1000);
        assert_eq!(solved.phase, Mate15Phase::Solved);
        assert!(next_mate15_position(&session, 500).is_none());
    }
}
