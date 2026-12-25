//! Mate course: levels built from endingsM.ini plus the shipped Mate in 8/9
//! `.fns` collections, line replay, progress normalization and block sessions.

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MateLevel {
    pub id: String,
    pub positions: Vec<IniEndingEntry>,
    pub blocks: Vec<Vec<IniEndingEntry>>,
}

/// Active block session state for the Mate course trainer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MateCourseSession {
    pub level_id: String,
    pub block_index: usize,
    pub position_index: usize,
    pub errors: u32,
    pub started_at_ms: i64,
    pub completed: bool,
}

impl MateCourseSession {
    pub fn new(level_id: impl Into<String>, block_index: usize, started_at_ms: i64) -> Self {
        Self {
            level_id: level_id.into(),
            block_index,
            position_index: 0,
            errors: 0,
            started_at_ms,
            completed: false,
        }
    }
}

/// Builds the M3..M9 course levels and their ten-position blocks.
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

/// Converts a shipped mate `.fns` collection into course entries.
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

/// Loads the three shipped mate sources (endingsM.ini + Mate in 8/9 .fns).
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

/// Keeps valid saved fields, clamps malformed numbers and drops entries that
/// no longer exist (unknown levels and extra blocks).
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
            block.passed = raw.get("passed").and_then(Value::as_bool).unwrap_or(false);
            block.errors = raw
                .get("errors")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(0);
            block.best_time_ms = raw
                .get("bestTimeMs")
                .or_else(|| raw.get("best_time_ms"))
                .and_then(Value::as_u64)
                .filter(|v| *v > 0);
        }
    }
    progress
}

pub fn begin_mate_block(progress: &mut MateCourseProgress, level_id: &str, block_index: usize) -> bool {
    progress.begin_block(level_id, block_index)
}

pub fn record_mate_error(progress: &mut MateCourseProgress, level_id: &str, block_index: usize) -> bool {
    progress.record_error(level_id, block_index)
}

pub fn complete_mate_block(
    progress: &mut MateCourseProgress,
    level_id: &str,
    block_index: usize,
    elapsed_ms: u64,
) -> bool {
    progress.complete_block(level_id, block_index, elapsed_ms)
}

pub fn is_level_unlocked(progress: &MateCourseProgress, levels: &[MateLevel], level_index: usize) -> bool {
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
    progress.first_unpassed_block(level_id)
}

/// Loads mate-course progress from a JSON value (no filesystem).
pub fn load_mate_course_progress(levels: &[MateLevel], saved: &Value) -> MateCourseProgress {
    normalize_mate_course_progress(levels, saved)
}

/// Serializes mate-course progress to a JSON value (no filesystem).
pub fn save_mate_course_progress(progress: &MateCourseProgress) -> Value {
    serde_json::to_value(progress).unwrap_or_else(|_| Value::Object(Default::default()))
}
