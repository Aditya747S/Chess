//! Mate course: levels from endingsM.ini plus Mate in 8/9 `.fns`, line replay,
//! progress normalization and block sessions.

use chess_core::{Color, GamePosition};
use serde_json::Value;

use crate::formats::{IniEndingEntry, parse_endings_ini, parse_fns};
use crate::lines::{
    MateLineStep, build_mate_line as build_line, format_mate_line as format_line,
    solution_to_uci,
};
use crate::progress::{
    MATE_BLOCK_SIZE, MATE_SECTION_IDS, MateBlockProgress, MateCourseProgress,
};

pub const MATE_COURSE_STORAGE_KEY: &str = "mate-course-progress-v1";

/// Timer formatting used by the mate-course UI (`m:ss` or `Ns`).
pub fn format_duration(ms: u64) -> String {
    let total_seconds = ms / 1000;
    let minutes = total_seconds / 60;
    let seconds = total_seconds % 60;
    if minutes > 0 {
        format!("{minutes}:{seconds:02}")
    } else {
        format!("{seconds}s")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MateLevel {
    pub id: String,
    pub positions: Vec<IniEndingEntry>,
    pub blocks: Vec<Vec<IniEndingEntry>>,
}

pub fn build_mate_levels(entries: Vec<IniEndingEntry>) -> Vec<MateLevel> {
    let mut levels = Vec::new();
    for id in MATE_SECTION_IDS {
        let positions: Vec<IniEndingEntry> = entries
            .iter()
            .filter(|entry| entry.section.as_str() == id)
            .cloned()
            .collect();
        if positions.is_empty() {
            continue;
        }
        let blocks = positions
            .chunks(MATE_BLOCK_SIZE)
            .map(|chunk| chunk.to_vec())
            .collect();
        levels.push(MateLevel {
            id: id.to_owned(),
            positions,
            blocks,
        });
    }
    levels
}

pub fn mate_entries_from_fns(text: &str, section: &str) -> Vec<IniEndingEntry> {
    let mut entries = Vec::new();
    for entry in parse_fns(text) {
        let moves = solution_to_uci(&entry.fen, &entry.solution);
        if moves.is_empty() {
            continue;
        }
        entries.push(IniEndingEntry {
            section: section.to_owned(),
            fen: entry.fen,
            label: entry.label,
            moves,
        });
    }
    entries
}

pub fn build_mate_line(entry: &IniEndingEntry) -> Vec<MateLineStep> {
    build_line(&entry.fen, &entry.moves)
}

pub fn format_mate_line(entry: &IniEndingEntry) -> String {
    format_line(&entry.fen, &entry.moves)
}

pub fn build_mate_course(
    endings_m_ini: &str,
    mate8_fns: &str,
    mate9_fns: &str,
) -> Vec<MateLevel> {
    let mut entries = parse_endings_ini(endings_m_ini);
    entries.extend(mate_entries_from_fns(mate8_fns, "M8"));
    entries.extend(mate_entries_from_fns(mate9_fns, "M9"));
    build_mate_levels(entries)
}

pub fn empty_mate_course_progress(levels: &[MateLevel]) -> MateCourseProgress {
    let mut blocks = std::collections::BTreeMap::new();
    for level in levels {
        blocks.insert(
            level.id.clone(),
            vec![MateBlockProgress::default(); level.blocks.len()],
        );
    }
    MateCourseProgress { version: 1, blocks }
}

pub fn normalize_mate_course_progress(
    levels: &[MateLevel],
    saved: &Value,
) -> MateCourseProgress {
    let mut progress = empty_mate_course_progress(levels);
    let Some(root) = saved.as_object() else {
        return progress;
    };
    let Some(saved_blocks) = root.get("blocks").and_then(Value::as_object) else {
        return progress;
    };
    for level in levels {
        let Some(raw_blocks) = saved_blocks.get(&level.id).and_then(Value::as_array) else {
            continue;
        };
        let Some(block_list) = progress.blocks.get_mut(&level.id) else {
            continue;
        };
        for (index, block) in block_list.iter_mut().enumerate() {
            let Some(raw) = raw_blocks.get(index).and_then(Value::as_object) else {
                continue;
            };
            let passed = raw.get("passed").and_then(Value::as_bool).unwrap_or(false);
            let errors = raw
                .get("errors")
                .and_then(Value::as_f64)
                .filter(|value| value.is_finite())
                .map(|value| value.max(0.0).floor().min(f64::from(u32::MAX)) as u32)
                .unwrap_or(0);
            let best_raw = raw.get("bestTimeMs").or_else(|| raw.get("best_time_ms"));
            let best_time_ms = best_raw
                .and_then(Value::as_f64)
                .filter(|value| value.is_finite() && *value > 0.0)
                .map(|value| value.floor() as u64);
            *block = MateBlockProgress {
                passed,
                errors,
                best_time_ms,
            };
        }
    }
    progress
}

pub fn load_mate_course_progress(json: &str, levels: &[MateLevel]) -> MateCourseProgress {
    match serde_json::from_str::<Value>(json) {
        Ok(value) => normalize_mate_course_progress(levels, &value),
        Err(_) => empty_mate_course_progress(levels),
    }
}

pub fn save_mate_course_progress(progress: &MateCourseProgress) -> String {
    serde_json::to_string(progress).unwrap_or_else(|_| "{\"version\":1,\"blocks\":{}}".to_owned())
}

pub fn is_level_unlocked(
    progress: &MateCourseProgress,
    levels: &[MateLevel],
    level_index: usize,
) -> bool {
    if level_index == 0 {
        return true;
    }
    let Some(previous) = levels.get(level_index - 1) else {
        return false;
    };
    let Some(blocks) = progress.blocks.get(&previous.id) else {
        return false;
    };
    !blocks.is_empty() && blocks.iter().all(|block| block.passed)
}

pub fn first_unpassed_block(progress: &MateCourseProgress, level_id: &str) -> Option<usize> {
    progress
        .blocks
        .get(level_id)?
        .iter()
        .position(|block| !block.passed)
}

pub fn begin_mate_block(
    progress: &MateCourseProgress,
    level_id: &str,
    block_index: usize,
) -> MateCourseProgress {
    let mut next = progress.clone();
    next.begin_block(level_id, block_index);
    next
}

pub fn record_mate_error(
    progress: &MateCourseProgress,
    level_id: &str,
    block_index: usize,
) -> MateCourseProgress {
    let mut next = progress.clone();
    next.record_error(level_id, block_index);
    next
}

pub fn complete_mate_block(
    progress: &MateCourseProgress,
    level_id: &str,
    block_index: usize,
    elapsed_ms: u64,
) -> (MateCourseProgress, bool) {
    let mut next = progress.clone();
    let passed = next.complete_block(level_id, block_index, elapsed_ms);
    (next, passed)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MateCourseSession {
    pub level_id: String,
    pub block_index: usize,
    pub position_index: usize,
    pub entry: IniEndingEntry,
    pub line: Vec<MateLineStep>,
    pub ply: usize,
    pub fen: String,
    pub orientation: Color,
    pub errors: u32,
    pub started_at: i64,
    pub elapsed_ms: Option<u64>,
    pub position_done: bool,
    pub block_done: bool,
    pub passed: bool,
    pub message: Option<String>,
    pub help_line: Option<String>,
    pub board_key: u64,
}

impl MateCourseSession {
    pub fn new(level_id: impl Into<String>, block_index: usize, started_at: i64) -> Self {
        Self {
            level_id: level_id.into(),
            block_index,
            position_index: 0,
            entry: IniEndingEntry {
                section: String::new(),
                fen: String::new(),
                label: String::new(),
                moves: Vec::new(),
            },
            line: Vec::new(),
            ply: 0,
            fen: String::new(),
            orientation: Color::White,
            errors: 0,
            started_at,
            elapsed_ms: None,
            position_done: false,
            block_done: false,
            passed: false,
            message: None,
            help_line: None,
            board_key: 0,
        }
    }
}

pub fn start_mate_block(
    levels: &[MateLevel],
    progress: &MateCourseProgress,
    level_id: &str,
    block_index: usize,
    now_ms: i64,
) -> Option<(MateCourseProgress, MateCourseSession)> {
    let level = levels.iter().find(|item| item.id == level_id)?;
    let entry = level.blocks.get(block_index)?.first()?.clone();
    let updated = begin_mate_block(progress, level_id, block_index);
    let orientation = GamePosition::from_fen(&entry.fen)
        .map(|pos| pos.turn())
        .unwrap_or(Color::White);
    let line = build_mate_line(&entry);
    let session = MateCourseSession {
        level_id: level_id.to_owned(),
        block_index,
        position_index: 0,
        entry,
        line,
        ply: 0,
        fen: String::new(),
        orientation,
        errors: 0,
        started_at: now_ms,
        elapsed_ms: None,
        position_done: false,
        block_done: false,
        passed: false,
        message: None,
        help_line: None,
        board_key: 0,
    };
    let mut session = session;
    session.fen = session.entry.fen.clone();
    Some((updated, session))
}

pub fn play_mate_session_move(
    progress: &MateCourseProgress,
    session: &MateCourseSession,
    from: &str,
    to: &str,
    _now_ms: i64,
) -> (MateCourseProgress, MateCourseSession) {
    if session.position_done || session.block_done {
        return (progress.clone(), session.clone());
    }
    let Some(expected) = session.line.get(session.ply) else {
        return (progress.clone(), session.clone());
    };
    let played = format!("{from}{to}");
    let expected_squares = expected.uci.get(..4).unwrap_or("");
    if played.len() != 4 || played != expected_squares {
        let updated = record_mate_error(progress, &session.level_id, session.block_index);
        let mut next = session.clone();
        next.errors = next.errors.saturating_add(1);
        next.ply = 0;
        next.fen = session.entry.fen.clone();
        next.position_done = false;
        next.message = Some("Training.WrongMoveRepeat".to_owned());
        next.help_line = None;
        next.board_key = next.board_key.saturating_add(1);
        return (updated, next);
    }
    let Ok(mut pos) = GamePosition::from_fen(&session.fen) else {
        return (progress.clone(), session.clone());
    };
    let Ok(mv) = pos.parse_uci(&expected.uci) else {
        return (progress.clone(), session.clone());
    };
    if !pos.is_legal(mv) {
        return (progress.clone(), session.clone());
    }
    pos.play_unchecked(mv);
    let mut ply = session.ply + 1;
    if ply < session.line.len() {
        if let Ok(reply) = pos.parse_uci(&session.line[ply].uci)
            && pos.is_legal(reply)
        {
            pos.play_unchecked(reply);
            ply += 1;
        }
    }
    let mut next = session.clone();
    next.fen = pos.to_fen();
    next.ply = ply;
    next.position_done = ply >= session.line.len();
    next.message = next
        .position_done
        .then(|| "Training.PositionSolved".to_owned());
    next.help_line = None;
    (progress.clone(), next)
}

pub fn next_mate_session_position(
    levels: &[MateLevel],
    progress: &MateCourseProgress,
    session: &MateCourseSession,
    now_ms: i64,
) -> (MateCourseProgress, Option<MateCourseSession>) {
    let Some(level) = levels.iter().find(|item| item.id == session.level_id) else {
        return (progress.clone(), Some(session.clone()));
    };
    let Some(block) = level.blocks.get(session.block_index) else {
        return (progress.clone(), Some(session.clone()));
    };
    let next_index = session.position_index + 1;
    if next_index >= block.len() {
        let elapsed_ms = (now_ms - session.started_at).max(0) as u64;
        let (updated, passed) =
            complete_mate_block(progress, &session.level_id, session.block_index, elapsed_ms);
        let mut next = session.clone();
        next.block_done = true;
        next.passed = passed;
        next.elapsed_ms = Some(elapsed_ms);
        next.message = Some(if passed {
            "Training.BlockPassed".to_owned()
        } else {
            "Training.BlockFailed".to_owned()
        });
        return (updated, Some(next));
    }
    let Some(entry) = block.get(next_index).cloned() else {
        return (progress.clone(), Some(session.clone()));
    };
    let orientation = GamePosition::from_fen(&entry.fen)
        .map(|pos| pos.turn())
        .unwrap_or(session.orientation);
    let line = build_mate_line(&entry);
    let mut next = session.clone();
    next.position_index = next_index;
    next.fen = entry.fen.clone();
    next.entry = entry;
    next.line = line;
    next.ply = 0;
    next.orientation = orientation;
    next.position_done = false;
    next.message = None;
    next.help_line = None;
    next.board_key = next.board_key.saturating_add(1);
    (progress.clone(), Some(next))
}

pub fn next_mate_session_block(
    levels: &[MateLevel],
    progress: &MateCourseProgress,
    session: &MateCourseSession,
    now_ms: i64,
) -> Option<(MateCourseProgress, MateCourseSession)> {
    let level = levels.iter().find(|item| item.id == session.level_id)?;
    if session.block_index + 1 < level.blocks.len() {
        return start_mate_block(
            levels,
            progress,
            &level.id,
            session.block_index + 1,
            now_ms,
        );
    }
    let next_index = levels.iter().position(|item| item.id == level.id)? + 1;
    let next_level = levels.get(next_index)?;
    start_mate_block(levels, progress, &next_level.id, 0, now_ms)
}

pub fn show_mate_session_help(
    progress: &MateCourseProgress,
    session: &MateCourseSession,
) -> (MateCourseProgress, MateCourseSession) {
    let updated = record_mate_error(progress, &session.level_id, session.block_index);
    let mut next = session.clone();
    next.errors = next.errors.saturating_add(1);
    next.message = Some("Training.HelpAddsError".to_owned());
    next.help_line = Some(format_mate_line(&session.entry));
    (updated, next)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(section: &str, fen: &str, moves: &[&str]) -> IniEndingEntry {
        IniEndingEntry {
            section: section.to_owned(),
            fen: fen.to_owned(),
            label: String::new(),
            moves: moves.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    #[test]
    fn levels_group_and_chunk_in_course_order() {
        let mut entries: Vec<IniEndingEntry> = (0..11)
            .map(|i| {
                entry(
                    "M4",
                    &format!("8/8/8/8/8/8/8/K6k w - - 0 {}", i + 1),
                    &[],
                )
            })
            .collect();
        entries.push(entry("M3", "8/8/8/8/8/8/8/K6k w - - 0 1", &[]));
        entries.push(entry("M5", "8/8/8/8/8/8/8/K6k w - - 0 1", &[]));
        let levels = build_mate_levels(entries);
        assert_eq!(
            levels.iter().map(|level| level.id.as_str()).collect::<Vec<_>>(),
            vec!["M3", "M4", "M5"]
        );
        assert_eq!(levels[1].positions.len(), 11);
        assert_eq!(
            levels[1].blocks.iter().map(Vec::len).collect::<Vec<_>>(),
            vec![10, 1]
        );
    }

    #[test]
    fn progress_passes_clean_timed_blocks_and_unlocks() {
        let mut entries: Vec<IniEndingEntry> = (0..12)
            .map(|index| entry("M3", &format!("8/8/8/8/8/8/8/K6k w - - 0 {}", index + 1), &[]))
            .collect();
        entries.push(entry("M4", "8/8/8/8/8/8/8/K6k w - - 0 1", &[]));
        let levels = build_mate_levels(entries);
        assert_eq!(levels[0].blocks.len(), 2);
        let progress = empty_mate_course_progress(&levels);
        let (progress, passed) = complete_mate_block(&progress, "M3", 0, 0);
        assert!(!passed);
        let progress = record_mate_error(&progress, "M3", 0);
        let (progress, passed) = complete_mate_block(&progress, "M3", 0, 1200);
        assert!(!passed);
        assert_eq!(progress.blocks["M3"][0].errors, 1);
        let progress = begin_mate_block(&progress, "M3", 0);
        assert_eq!(progress.blocks["M3"][0].errors, 0);
        let (progress, passed) = complete_mate_block(&progress, "M3", 0, 900);
        assert!(passed);
        assert_eq!(progress.blocks["M3"][0].best_time_ms, Some(900));
        let (progress, _) = complete_mate_block(&progress, "M3", 0, 1500);
        assert_eq!(progress.blocks["M3"][0].best_time_ms, Some(900));
        assert_eq!(first_unpassed_block(&progress, "M3"), Some(1));
        assert!(is_level_unlocked(&progress, &levels, 0));
        assert!(!is_level_unlocked(&progress, &levels, 1));
        let (progress, _) = complete_mate_block(&progress, "M3", 1, 700);
        assert!(is_level_unlocked(&progress, &levels, 1));
        assert_eq!(first_unpassed_block(&progress, "M3"), None);
    }

    #[test]
    fn normalization_and_json_round_trip() {
        let entries: Vec<IniEndingEntry> = (0..11)
            .map(|index| entry("M3", &format!("8/8/8/8/8/8/8/K6k w - - 0 {}", index + 1), &[]))
            .collect();
        let levels = build_mate_levels(entries);
        assert_eq!(levels[0].blocks.len(), 2);
        let progress = normalize_mate_course_progress(
            &levels,
            &serde_json::json!({
                "blocks": {
                    "M3": [
                        { "passed": true, "errors": -2, "bestTimeMs": 0 },
                        { "passed": "yes", "errors": 2.7, "bestTimeMs": 1234.9 },
                        { "passed": true, "errors": 0, "bestTimeMs": 10 }
                    ],
                    "ZZ": [{ "passed": true }]
                }
            }),
        );
        assert_eq!(progress.blocks["M3"][0], MateBlockProgress { passed: true, errors: 0, best_time_ms: None });
        assert_eq!(progress.blocks["M3"][1], MateBlockProgress { passed: false, errors: 2, best_time_ms: Some(1234) });
        assert!(!progress.blocks.contains_key("ZZ"));
        let json = save_mate_course_progress(&progress);
        assert!(json.contains("bestTimeMs"));
        assert_eq!(load_mate_course_progress(&json, &levels), progress);
        assert_eq!(load_mate_course_progress("{not json", &levels), empty_mate_course_progress(&levels));
    }

    #[test]
    fn session_plays_expected_moves_and_records_errors() {
        let entries = vec![
            entry("M3", "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1", &["d1d8"]),
            entry("M3", "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1", &["d1d8"]),
        ];
        let levels = build_mate_levels(entries);
        let progress = empty_mate_course_progress(&levels);
        let (progress, session) = start_mate_block(&levels, &progress, "M3", 0, 1_000).unwrap();
        let (progress, session) = play_mate_session_move(&progress, &session, "d1", "d7", 1_100);
        assert_eq!(session.errors, 1);
        assert_eq!(session.fen, session.entry.fen);
        assert_eq!(session.message.as_deref(), Some("Training.WrongMoveRepeat"));
        let (progress, session) = play_mate_session_move(&progress, &session, "d1", "d8", 1_200);
        assert!(session.position_done);
        assert_eq!(session.message.as_deref(), Some("Training.PositionSolved"));
        let (progress, next_session) =
            next_mate_session_position(&levels, &progress, &session, 2_200);
        assert_eq!(next_session.unwrap().position_index, 1);
        assert_eq!(progress.blocks["M3"][0].errors, 1);
    }
    #[test]
    fn duration_formatting_and_help_message() {
        assert_eq!(format_duration(0), "0s");
        assert_eq!(format_duration(59_900), "59s");
        assert_eq!(format_duration(60_000), "1:00");
        assert_eq!(format_duration(125_500), "2:05");
        let entries = vec![entry("M3", "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1", &["d1d8"])];
        let levels = build_mate_levels(entries);
        let progress = empty_mate_course_progress(&levels);
        let (progress, session) = start_mate_block(&levels, &progress, "M3", 0, 0).unwrap();
        let (_, session) = show_mate_session_help(&progress, &session);
        assert_eq!(session.message.as_deref(), Some("Training.HelpAddsError"));
        assert_eq!(session.help_line.as_deref(), Some("Rd8#"));
    }

}
