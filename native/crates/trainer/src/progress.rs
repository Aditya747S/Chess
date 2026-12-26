//! Compact progress models for campaigns, daily tests, mate courses, tutor
//! games and deterministic daily selection. Semantics mirror v0.3.3's pure
//! TypeScript helpers.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const HISTORY_CAP: usize = 30;
pub const DAILY_TEST_COUNT: usize = 5;
pub const CHALLENGE_101_COUNT: usize = 10;
pub const STRENGTH_SAMPLE_SIZE: usize = 8;
pub const WASH_CYCLES_REQUIRED: u32 = 2;
pub const UNLOCK_THRESHOLD: u32 = 60;
pub const PLANNED_TASKS_PER_LEVEL: usize = 26;
pub const CP_LOSS_PER_POINT: f64 = 10.0;
pub const CP_CEILING: i32 = 1000;
pub const SOLVE_CP_LOSS: f64 = 100.0;

/// Per-node progress shared by campaigns and Path to 2000.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskProgress {
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub attempts: u32,
    #[serde(default)]
    pub best: u32,
}

pub type TaskProgressMap = BTreeMap<String, TaskProgress>;

/// Score for a task attempt: 100 minus 20 per error, never negative.
pub fn task_score(correct: bool, errors: u32) -> u32 {
    if correct {
        100u32.saturating_sub(errors.saturating_mul(20))
    } else {
        0
    }
}

/// Records one attempt: done is sticky, attempts always grows, best keeps max.
pub fn record_task_attempt(
    progress: &mut TaskProgressMap,
    task_id: &str,
    correct: bool,
    errors: u32,
) -> TaskProgress {
    let entry = progress.entry(task_id.to_owned()).or_default();
    entry.done |= correct;
    entry.attempts = entry.attempts.saturating_add(1);
    entry.best = entry.best.max(task_score(correct, errors));
    *entry
}

pub fn task_done(progress: &TaskProgressMap, task_id: &str) -> bool {
    progress.get(task_id).is_some_and(|entry| entry.done)
}

pub fn completion_percent(progress: &TaskProgressMap, prefix: &str) -> u32 {
    let done = progress
        .iter()
        .filter(|(id, entry)| id.starts_with(prefix) && entry.done)
        .count();
    // Path to 2000 computes the level card percentage against the planned task count.
    ((done as f64 / PLANNED_TASKS_PER_LEVEL as f64) * 100.0)
        .round()
        .min(100.0) as u32
}

pub fn path_level_completion(
    progress: &TaskProgressMap,
    _level: u32,
    task_ids: &[String],
) -> u32 {
    if task_ids.is_empty() {
        return 0;
    }
    let done = task_ids
        .iter()
        .filter(|id| task_done(progress, id))
        .count();
    ((done as f64 / task_ids.len() as f64) * 100.0).round() as u32
}

pub fn path_level_unlocked(
    progress: &TaskProgressMap,
    levels: &[(u32, Vec<String>)],
    level_number: u32,
) -> bool {
    if level_number <= 1 {
        return true;
    }
    let Some((_, ids)) = levels.iter().find(|(number, _)| *number == level_number - 1) else {
        return false;
    };
    path_level_completion(progress, level_number - 1, ids) >= UNLOCK_THRESHOLD
}

pub fn path_campaign_completion(
    progress: &TaskProgressMap,
    levels: &[(u32, Vec<String>)],
) -> u32 {
    let total: usize = levels.iter().map(|(_, ids)| ids.len()).sum();
    if total == 0 {
        return 0;
    }
    let done: usize = levels
        .iter()
        .flat_map(|(_, ids)| ids.iter())
        .filter(|id| task_done(progress, id))
        .count();
    ((done as f64 / total as f64) * 100.0).round() as u32
}

/// Washing machine queue item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WashItem {
    pub node_id: String,
    pub campaign: String,
    pub label: String,
    #[serde(default)]
    pub cycles: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WashQueue {
    pub items: Vec<WashItem>,
}

impl WashQueue {
    /// Queues an errored position; a duplicate keeps its existing clean cycles.
    pub fn enqueue(&mut self, item: WashItem) {
        if self.items.iter().any(|entry| entry.node_id == item.node_id) {
            return;
        }
        let mut item = item;
        item.cycles = 0;
        self.items.push(item);
    }

    /// A clean cycle increments; reaching the requirement removes the item.
    /// A dirty cycle resets it to zero.
    pub fn record_cycle(&mut self, node_id: &str, clean: bool) {
        self.items.retain_mut(|entry| {
            if entry.node_id != node_id {
                return true;
            }
            if !clean {
                entry.cycles = 0;
                return true;
            }
            entry.cycles = entry.cycles.saturating_add(1);
            entry.cycles < WASH_CYCLES_REQUIRED
        });
    }

    pub fn remaining(&self) -> u32 {
        self.items
            .iter()
            .map(|entry| WASH_CYCLES_REQUIRED.saturating_sub(entry.cycles))
            .sum()
    }
}

// --------------------------------------------------------------------------- daily

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DayResult {
    pub date: String,
    pub score: u32,
    #[serde(default)]
    pub avg_time_ms: u64,
    #[serde(default)]
    pub positions: u32,
}

pub type HistoryMap = BTreeMap<String, DayResult>;

/// Replaces one day and keeps the newest `cap` dates.
pub fn record_history(history: &mut HistoryMap, result: DayResult, cap: usize) {
    history.insert(result.date.clone(), result);
    let cap = cap.max(1);
    while history.len() > cap {
        let Some(oldest) = history.keys().next().cloned() else {
            break;
        };
        history.remove(&oldest);
    }
}

/// Newest first.
pub fn history_entries(history: &HistoryMap) -> Vec<&DayResult> {
    let mut entries: Vec<&DayResult> = history.values().collect();
    entries.sort_by(|a, b| b.date.cmp(&a.date));
    entries
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StrengthAttempt {
    pub date: String,
    pub elo: i32,
    pub avg_cp_loss: f64,
    pub solve_rate: f64,
    pub positions: u32,
}

pub fn record_strength_attempt(
    attempts: &mut Vec<StrengthAttempt>,
    attempt: StrengthAttempt,
    cap: usize,
) {
    attempts.insert(0, attempt);
    attempts.truncate(cap.max(1));
}

/// Engine score, from the side to move as UCI reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EngineScore {
    Cp(i32),
    Mate(i32),
}

/// Centipawns from `color`'s point of view; mate folds to ±1000.
pub fn score_to_centipawns(score: EngineScore, color: crate::repertoire::Side) -> i32 {
    let mut cp = match score {
        EngineScore::Cp(value) => value,
        EngineScore::Mate(value) => {
            if value == 0 {
                0
            } else if value > 0 {
                CP_CEILING
            } else {
                -CP_CEILING
            }
        }
    };
    if color == crate::repertoire::Side::Black {
        cp = -cp;
    }
    cp.clamp(-CP_CEILING, CP_CEILING)
}

pub fn centipawn_loss(best_cp: i32, played_cp: i32) -> i32 {
    (best_cp - played_cp).max(0)
}

pub fn position_score(cp_loss: i32) -> u32 {
    let score = (100.0 - (cp_loss.max(0) as f64) / CP_LOSS_PER_POINT).round();
    score.clamp(0.0, 100.0) as u32
}

pub fn average_score(scores: &[i32]) -> u32 {
    if scores.is_empty() {
        return 0;
    }
    (scores.iter().sum::<i32>() as f64 / scores.len() as f64).round() as u32
}

pub fn average_time(times_ms: &[u64]) -> u64 {
    if times_ms.is_empty() {
        return 0;
    }
    (times_ms.iter().sum::<u64>() as f64 / times_ms.len() as f64).round() as u64
}

pub fn challenge_points(difficulty: u32) -> u32 {
    difficulty.clamp(1, 5) * 10
}

pub fn challenge_day_score(earned: u32, possible: u32) -> u32 {
    if possible == 0 {
        return 0;
    }
    ((earned as f64 / possible as f64) * 100.0)
        .round()
        .clamp(0.0, 100.0) as u32
}

/// Heuristic difficulty from a `.fns` label and solution length.
pub fn difficulty_from_label(label: &str, solution_length: usize) -> u32 {
    let lower = label.to_ascii_lowercase();
    let stars = lower
        .split("difficulty")
        .nth(1)
        .map(|rest| rest.trim_start().chars().take_while(|ch| *ch == '*').count() as u32)
        .unwrap_or(0);
    let star_value = if stars > 0 { stars } else { 1 };
    let mate_value = lower
        .split("mate in")
        .nth(1)
        .and_then(|rest| rest.trim_start().chars().next())
        .and_then(|ch| ch.to_digit(10))
        .map(|depth| depth.saturating_sub(1).min(3))
        .unwrap_or(0);
    let length_value = (solution_length / 4).min(2) as u32;
    (star_value + mate_value + length_value).clamp(1, 5)
}

pub fn estimate_elo(avg_cp_loss: f64, solve_rate: f64) -> i32 {
    let rate = solve_rate.clamp(0.0, 1.0);
    (1000.0 + 1000.0 * rate - 1.2 * avg_cp_loss.max(0.0))
        .round()
        .clamp(400.0, 2800.0) as i32
}

pub fn solve_rate(losses: &[f64]) -> f64 {
    if losses.is_empty() {
        return 0.0;
    }
    losses.iter().filter(|loss| **loss <= SOLVE_CP_LOSS).count() as f64 / losses.len() as f64
}

// --------------------------------------------------------------------------- RNG

/// FNV-1a hash used by the current app for stable date/label seeds.
pub fn hash_string(text: &str) -> u32 {
    let mut hash: u32 = 2_166_136_261;
    for unit in text.encode_utf16() {
        hash ^= u32::from(unit);
        hash = hash.wrapping_mul(16_777_619);
    }
    hash
}

/// Deterministic Mulberry32 generator (same sequence as the current app).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeededRng {
    state: u32,
}

impl SeededRng {
    pub fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    pub fn from_label(label: &str) -> Self {
        Self::new(hash_string(label))
    }

    pub fn next_f64(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x6d2b_79f5);
        let mut t = self.state;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for index in (1..items.len()).rev() {
            let roll = self.next_f64();
            let target = ((roll * (index + 1) as f64).floor() as usize).min(index);
            items.swap(index, target);
        }
    }
}

/// Deterministic Fisher-Yates index selection for date/seed keys.
pub fn pick_indices(len: usize, count: usize, key: &str) -> Vec<usize> {
    let mut indices: Vec<usize> = (0..len).collect();
    let mut rng = SeededRng::from_label(key);
    rng.shuffle(&mut indices);
    indices.truncate(count.min(len));
    indices
}

pub fn pick_daily_indices(len: usize, date: &str) -> Vec<usize> {
    pick_indices(len, DAILY_TEST_COUNT, &format!("daily:{date}"))
}

pub fn pick_challenge_indices(len: usize, date: &str) -> Vec<usize> {
    pick_indices(len, CHALLENGE_101_COUNT, &format!("challenge:{date}"))
}

// --------------------------------------------------------------------------- mate course

pub const MATE_SECTION_IDS: [&str; 7] = ["M3", "M4", "M5", "M6", "M7", "M8", "M9"];
pub const MATE_BLOCK_SIZE: usize = 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MateBlockProgress {
    #[serde(default)]
    pub passed: bool,
    #[serde(default)]
    pub errors: u32,
    #[serde(default)]
    pub best_time_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MateCourseProgress {
    #[serde(default = "mate_version")]
    pub version: u32,
    #[serde(default)]
    pub blocks: BTreeMap<String, Vec<MateBlockProgress>>,
}

fn mate_version() -> u32 {
    1
}

impl Default for MateCourseProgress {
    fn default() -> Self {
        Self {
            version: 1,
            blocks: BTreeMap::new(),
        }
    }
}

impl MateCourseProgress {
    /// Creates empty blocks for the listed levels and block counts.
    pub fn empty(levels: &[(&str, usize)]) -> Self {
        let mut blocks = BTreeMap::new();
        for (level_id, count) in levels {
            blocks.insert(
                (*level_id).to_owned(),
                vec![MateBlockProgress::default(); *count],
            );
        }
        Self { version: 1, blocks }
    }

    fn update_block(
        &mut self,
        level_id: &str,
        block_index: usize,
        update: impl FnOnce(MateBlockProgress) -> MateBlockProgress,
    ) -> bool {
        let Some(blocks) = self.blocks.get_mut(level_id) else {
            return false;
        };
        let Some(block) = blocks.get_mut(block_index) else {
            return false;
        };
        *block = update(*block);
        true
    }

    pub fn begin_block(&mut self, level_id: &str, block_index: usize) -> bool {
        self.update_block(level_id, block_index, |mut block| {
            block.errors = 0;
            block
        })
    }

    pub fn record_error(&mut self, level_id: &str, block_index: usize) -> bool {
        self.update_block(level_id, block_index, |mut block| {
            block.errors = block.errors.saturating_add(1);
            block
        })
    }

    /// Completes a block; only zero errors and a non-zero time passes it.
    pub fn complete_block(
        &mut self,
        level_id: &str,
        block_index: usize,
        elapsed_ms: u64,
    ) -> bool {
        let mut passed = false;
        self.update_block(level_id, block_index, |mut block| {
            passed = block.errors == 0 && elapsed_ms > 0;
            block.passed |= passed;
            if passed {
                block.errors = 0;
                block.best_time_ms = Some(match block.best_time_ms {
                    Some(best) if best <= elapsed_ms => best,
                    _ => elapsed_ms,
                });
            }
            block
        });
        passed
    }

    pub fn is_level_unlocked(&self, level_order: &[&str], level_index: usize) -> bool {
        if level_index == 0 {
            return true;
        }
        let Some(previous_id) = level_order.get(level_index - 1) else {
            return false;
        };
        let Some(blocks) = self.blocks.get(*previous_id) else {
            return false;
        };
        !blocks.is_empty() && blocks.iter().all(|block| block.passed)
    }

    pub fn first_unpassed_block(&self, level_id: &str) -> Option<usize> {
        self.blocks
            .get(level_id)?
            .iter()
            .position(|block| !block.passed)
    }

    pub fn blocks_for(&self, level_id: &str) -> &[MateBlockProgress] {
        self.blocks.get(level_id).map(Vec::as_slice).unwrap_or(&[])
    }
}

// --------------------------------------------------------------------------- tutor

pub const TUTOR_PROGRESS_KEY: &str = "tutor-progress";
pub const TUTOR_PROGRESS_VERSION: u32 = 1;
pub const DEFAULT_RIVAL_ELO: u32 = 1500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TutorGrade {
    pub id: &'static str,
    pub label: &'static str,
    pub level: u32,
    pub hints: u32,
    pub points: u32,
}

pub const TUTOR_GRADES: [TutorGrade; 6] = [
    TutorGrade { id: "beginner", label: "Beginner", level: 1, hints: 7, points: 5 },
    TutorGrade { id: "amateur", label: "Amateur", level: 2, hints: 5, points: 10 },
    TutorGrade { id: "candidate-master", label: "Candidate Master", level: 3, hints: 3, points: 20 },
    TutorGrade { id: "master", label: "Master", level: 4, hints: 2, points: 40 },
    TutorGrade { id: "candidate-gm", label: "Candidate GM", level: 5, hints: 1, points: 80 },
    TutorGrade { id: "gm", label: "GM", level: 6, hints: 0, points: 160 },
];

pub fn tutor_grade(id: &str) -> TutorGrade {
    TUTOR_GRADES
        .iter()
        .copied()
        .find(|grade| grade.id == id)
        .unwrap_or(TUTOR_GRADES[0])
}

pub fn grade_by_id(id: &str) -> TutorGrade {
    tutor_grade(id)
}

pub fn remaining_hints(id: &str, hints_used: u32) -> u32 {
    tutor_grade(id).hints.saturating_sub(hints_used)
}

pub fn grade_level_points(id: &str) -> u32 {
    let grade = tutor_grade(id);
    grade.level.saturating_mul(grade.points)
}

/// Points needed to play a rival of this Elo.
pub fn required_points_for_elo(elo: i32) -> u32 {
    if elo < 2000 {
        0
    } else if elo <= 2400 {
        600
    } else if elo <= 2599 {
        1800
    } else if elo <= 2799 {
        3600
    } else {
        6000
    }
}

pub fn is_rival_unlocked(elo: i32, points: u32) -> bool {
    points >= required_points_for_elo(elo)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TutorGradeProgress {
    #[serde(default)]
    pub white_won: bool,
    #[serde(default)]
    pub black_won: bool,
    #[serde(default)]
    pub hints_used: u32,
    #[serde(default)]
    pub points: u32,
}

impl TutorGradeProgress {
    pub fn level_passed(&self) -> bool {
        self.white_won && self.black_won
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TutorProgress {
    #[serde(default = "tutor_version")]
    pub version: u32,
    #[serde(default)]
    pub rivals: BTreeMap<String, BTreeMap<String, TutorGradeProgress>>,
}

fn tutor_version() -> u32 {
    TUTOR_PROGRESS_VERSION
}

impl Default for TutorProgress {
    fn default() -> Self {
        Self {
            version: TUTOR_PROGRESS_VERSION,
            rivals: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TutorSummary {
    pub points: u32,
    pub passed_levels: u32,
    pub hints_used: u32,
}

impl TutorProgress {
    pub fn get_grade(&self, rival_id: &str, grade_id: &str) -> TutorGradeProgress {
        self.rivals
            .get(rival_id)
            .and_then(|grades| grades.get(grade_id))
            .copied()
            .unwrap_or_default()
    }

    /// Records a finished tutor game; points are awarded once when both
    /// colours have been won.
    pub fn record_game(
        &mut self,
        rival_id: &str,
        grade_id: &str,
        user_white: bool,
        won: bool,
        hints_used: u32,
    ) -> bool {
        let grade = tutor_grade(grade_id);
        let before = self.get_grade(rival_id, grade.id);
        let mut next = before;
        next.hints_used = next.hints_used.saturating_add(hints_used);
        if won {
            if user_white {
                next.white_won = true;
            } else {
                next.black_won = true;
            }
        }
        if next.points == 0 && next.level_passed() {
            next.points = grade.level * grade.points;
        }
        if next == before {
            return false;
        }
        self.rivals
            .entry(rival_id.to_owned())
            .or_default()
            .insert(grade.id.to_owned(), next);
        true
    }

    pub fn total_points(&self) -> u32 {
        self.rivals
            .values()
            .flat_map(|grades| grades.values())
            .map(|record| record.points)
            .sum()
    }

    pub fn summary(&self) -> TutorSummary {
        let mut summary = TutorSummary::default();
        for grades in self.rivals.values() {
            for record in grades.values() {
                summary.points = summary.points.saturating_add(record.points);
                summary.hints_used = summary.hints_used.saturating_add(record.hints_used);
                if record.level_passed() {
                    summary.passed_levels = summary.passed_levels.saturating_add(1);
                }
            }
        }
        summary
    }

    pub fn remaining_hints(grade_id: &str, hints_used: u32) -> u32 {
        tutor_grade(grade_id).hints.saturating_sub(hints_used)
    }
}

pub fn empty_grade_progress() -> TutorGradeProgress {
    TutorGradeProgress::default()
}

pub fn empty_tutor_progress() -> TutorProgress {
    TutorProgress::default()
}

pub fn get_grade_progress(
    progress: &TutorProgress,
    rival_id: &str,
    grade_id: &str,
) -> TutorGradeProgress {
    progress.get_grade(rival_id, grade_id)
}

pub fn level_passed(record: &TutorGradeProgress) -> bool {
    record.level_passed()
}

pub fn total_tutor_points(progress: &TutorProgress) -> u32 {
    progress.total_points()
}

pub fn summarize_tutor_progress(progress: &TutorProgress) -> TutorSummary {
    progress.summary()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TutorGameColor {
    White,
    Black,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TutorGameInput {
    pub rival_id: String,
    pub grade_id: String,
    pub color: TutorGameColor,
    pub won: bool,
    #[serde(default)]
    pub hints_used: u32,
}

pub fn record_tutor_game(progress: &TutorProgress, input: &TutorGameInput) -> TutorProgress {
    let mut next = progress.clone();
    next.record_game(
        &input.rival_id,
        &input.grade_id,
        input.color == TutorGameColor::White,
        input.won,
        input.hints_used,
    );
    next
}

pub fn reset_tutor_progress() -> TutorProgress {
    empty_tutor_progress()
}

pub fn clear_tutor_progress() -> TutorProgress {
    empty_tutor_progress()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TutorRival {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub elo: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TutorRivalSource {
    pub id: String,
    pub name: String,
    pub elo: Option<i32>,
}

/// Turns local-engine rows into the tutor catalog (default Elo 1500).
pub fn tutor_rivals_from_sources(sources: &[TutorRivalSource]) -> Vec<TutorRival> {
    sources
        .iter()
        .map(|source| TutorRival {
            id: source.id.clone(),
            name: (!source.name.is_empty()).then(|| source.name.clone()),
            elo: source.elo.unwrap_or(DEFAULT_RIVAL_ELO as i32),
        })
        .collect()
}

/// First unlocked rival that still has an unpassed grade, ascending Elo.
pub fn next_recommended_rival(
    rivals: &[TutorRival],
    progress: &TutorProgress,
) -> Option<TutorRival> {
    let points = progress.total_points();
    let mut ordered = rivals.to_vec();
    ordered.sort_by_key(|rival| rival.elo);
    for rival in ordered {
        if !is_rival_unlocked(rival.elo, points) {
            continue;
        }
        let complete = TUTOR_GRADES.iter().all(|grade| {
            progress
                .get_grade(&rival.id, grade.id)
                .level_passed()
        });
        if !complete {
            return Some(rival);
        }
    }
    None
}

/// Validates persisted tutor progress exactly like `parseTutorProgress`.
pub fn parse_tutor_progress(raw: &Value) -> TutorProgress {
    let empty = TutorProgress::default();
    let Some(object) = raw.as_object() else {
        return empty;
    };
    if object
        .get("version")
        .and_then(Value::as_f64)
        .is_none_or(|version| version != f64::from(TUTOR_PROGRESS_VERSION))
    {
        return empty;
    }
    let Some(rivals_obj) = object.get("rivals").and_then(Value::as_object) else {
        return empty;
    };
    let mut rivals = BTreeMap::new();
    for (rival_id, raw_grades) in rivals_obj {
        let Some(raw_grades) = raw_grades.as_object() else {
            continue;
        };
        let mut grades = BTreeMap::new();
        for (grade_id, raw_record) in raw_grades {
            let Some(record) = raw_record.as_object() else {
                continue;
            };
            let white_won = record.get("whiteWon").and_then(Value::as_bool) == Some(true);
            let black_won = record.get("blackWon").and_then(Value::as_bool) == Some(true);
            let hints_used = record
                .get("hintsUsed")
                .and_then(Value::as_f64)
                .filter(|value| value.is_finite())
                .map(|value| value.max(0.0).floor().min(f64::from(u32::MAX)) as u32)
                .unwrap_or(0);
            let points = record
                .get("points")
                .and_then(Value::as_f64)
                .filter(|value| value.is_finite())
                .map(|value| value.max(0.0).floor().min(f64::from(u32::MAX)) as u32)
                .unwrap_or(0);
            grades.insert(
                grade_id.clone(),
                TutorGradeProgress {
                    white_won,
                    black_won,
                    hints_used,
                    points,
                },
            );
        }
        rivals.insert(rival_id.clone(), grades);
    }
    TutorProgress {
        version: TUTOR_PROGRESS_VERSION,
        rivals,
    }
}

pub fn load_tutor_progress(json: &str) -> TutorProgress {
    serde_json::from_str::<Value>(json)
        .map(|value| parse_tutor_progress(&value))
        .unwrap_or_default()
}

pub fn save_tutor_progress(progress: &TutorProgress) -> String {
    serde_json::to_string(progress).unwrap_or_else(|_| "{\"version\":1,\"rivals\":{}}".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repertoire::Side;

    #[test]
    fn task_progress_is_sticky_and_keeps_best() {
        let mut progress = TaskProgressMap::new();
        let first = record_task_attempt(&mut progress, "a", false, 2);
        assert_eq!(first, TaskProgress { done: false, attempts: 1, best: 0 });
        let second = record_task_attempt(&mut progress, "a", true, 1);
        assert_eq!(second, TaskProgress { done: true, attempts: 2, best: 80 });
        let third = record_task_attempt(&mut progress, "a", false, 5);
        assert_eq!(third, TaskProgress { done: true, attempts: 3, best: 80 });
        assert_eq!(task_score(true, 10), 0);
    }

    #[test]
    fn path_completion_and_unlock_match_threshold() {
        let levels = vec![
            (1, vec!["a".to_owned(), "b".to_owned(), "c".to_owned(), "d".to_owned()]),
            (2, vec!["e".to_owned()]),
        ];
        let mut progress = TaskProgressMap::new();
        assert_eq!(path_level_completion(&progress, 1, &levels[0].1), 0);
        assert!(path_level_unlocked(&progress, &levels, 1));
        assert!(!path_level_unlocked(&progress, &levels, 2));
        record_task_attempt(&mut progress, "a", true, 0);
        record_task_attempt(&mut progress, "b", true, 0);
        record_task_attempt(&mut progress, "c", true, 0);
        assert_eq!(path_level_completion(&progress, 1, &levels[0].1), 75);
        assert!(path_level_unlocked(&progress, &levels, 2));
        record_task_attempt(&mut progress, "e", true, 0);
        assert_eq!(path_campaign_completion(&progress, &levels), 80);
        assert_eq!(completion_percent(&progress, "nope"), 0);
    }

    #[test]
    fn wash_queue_cycles_and_remaining() {
        let mut queue = WashQueue::default();
        queue.enqueue(WashItem {
            node_id: "n1".into(),
            campaign: "map".into(),
            label: "x".into(),
            cycles: 1,
        });
        assert_eq!(queue.items[0].cycles, 0);
        queue.enqueue(WashItem {
            node_id: "n1".into(),
            campaign: "map".into(),
            label: "dup".into(),
            cycles: 0,
        });
        assert_eq!(queue.items.len(), 1);
        queue.record_cycle("n1", true);
        assert_eq!(queue.remaining(), 1);
        queue.record_cycle("n1", false);
        assert_eq!(queue.items[0].cycles, 0);
        queue.record_cycle("n1", true);
        queue.record_cycle("n1", true);
        assert!(queue.items.is_empty());
    }

    #[test]
    fn daily_history_and_strength_attempts_are_capped_and_sorted() {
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
        assert_eq!(
            history_entries(&history)
                .iter()
                .map(|entry| entry.date.as_str())
                .collect::<Vec<_>>(),
            vec!["2026-01-05", "2026-01-04", "2026-01-03"]
        );
        // Re-recording replaces the day.
        record_history(
            &mut history,
            DayResult {
                date: "2026-01-05".into(),
                score: 99,
                avg_time_ms: 0,
                positions: 5,
            },
            3,
        );
        assert_eq!(history["2026-01-05"].score, 99);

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
        assert_eq!(attempts[1].elo, 1400);
    }

    #[test]
    fn daily_scoring_matches_reference() {
        assert_eq!(score_to_centipawns(EngineScore::Cp(120), Side::White), 120);
        assert_eq!(score_to_centipawns(EngineScore::Cp(120), Side::Black), -120);
        assert_eq!(score_to_centipawns(EngineScore::Mate(3), Side::White), 1000);
        assert_eq!(score_to_centipawns(EngineScore::Mate(-3), Side::White), -1000);
        assert_eq!(score_to_centipawns(EngineScore::Mate(3), Side::Black), -1000);
        assert_eq!(centipawn_loss(100, 60), 40);
        assert_eq!(centipawn_loss(50, 80), 0);
        assert_eq!(position_score(0), 100);
        assert_eq!(position_score(250), 75);
        assert_eq!(position_score(5000), 0);
        assert_eq!(average_score(&[100, 80, 60]), 80);
        assert_eq!(average_score(&[]), 0);
        assert_eq!(average_time(&[1000, 3000]), 2000);
        assert_eq!(challenge_points(1), 10);
        assert_eq!(challenge_points(5), 50);
        assert_eq!(challenge_day_score(30, 50), 60);
        assert_eq!(challenge_day_score(0, 0), 0);
        assert_eq!(difficulty_from_label("Pin: x<br>Difficulty *", 0), 1);
        assert_eq!(difficulty_from_label("Difficulty ***", 0), 3);
        assert!(difficulty_from_label("Mate in 3", 0) > difficulty_from_label("Mate in 1", 0));
        assert!(difficulty_from_label("plain", 10) > difficulty_from_label("plain", 0));
        assert_eq!(difficulty_from_label("Difficulty *****", 10), 5);
    }

    #[test]
    fn elo_estimate_is_monotonic() {
        assert!(estimate_elo(100.0, 0.5) > estimate_elo(200.0, 0.5));
        assert!(estimate_elo(100.0, 0.8) > estimate_elo(100.0, 0.4));
        assert_eq!(estimate_elo(0.0, 0.0), 1000);
        assert_eq!(estimate_elo(0.0, 1.0), 2000);
        assert_eq!(estimate_elo(100_000.0, 0.0), 400);
        assert!((solve_rate(&[0.0, 50.0, 400.0]) - 2.0 / 3.0).abs() < 1e-12);
        assert_eq!(solve_rate(&[]), 0.0);
    }

    #[test]
    fn seeded_selection_is_deterministic_and_unique() {
        let rng_a = SeededRng::from_label("seed");
        let rng_b = SeededRng::from_label("seed");
        assert_eq!(rng_a, rng_b);
        assert_eq!(
            pick_daily_indices(40, "2026-12-23"),
            pick_daily_indices(40, "2026-12-23")
        );
        assert_ne!(
            pick_daily_indices(40, "2026-12-23"),
            pick_daily_indices(40, "2026-12-24")
        );
        let picked = pick_challenge_indices(30, "2026-12-23");
        assert_eq!(picked.len(), CHALLENGE_101_COUNT);
        let unique: std::collections::HashSet<_> = picked.iter().copied().collect();
        assert_eq!(unique.len(), picked.len());
        assert!(picked.iter().all(|index| *index < 30));
    }

    #[test]
    fn mate_course_passes_only_clean_timed_blocks_and_unlocks_levels() {
        let mut progress = MateCourseProgress::empty(&[("M3", 2), ("M4", 1)]);
        assert!(!progress.complete_block("M3", 0, 0));
        assert!(progress.record_error("M3", 0));
        assert!(!progress.complete_block("M3", 0, 1200));
        assert_eq!(progress.blocks_for("M3")[0].errors, 1);
        assert!(progress.begin_block("M3", 0));
        assert!(progress.complete_block("M3", 0, 900));
        assert_eq!(
            progress.blocks_for("M3")[0],
            MateBlockProgress {
                passed: true,
                errors: 0,
                best_time_ms: Some(900)
            }
        );
        // Slower retry keeps best time and passed state.
        assert!(progress.complete_block("M3", 0, 1500));
        assert_eq!(progress.blocks_for("M3")[0].best_time_ms, Some(900));
        // Failed retry cannot clear passed state.
        progress.record_error("M3", 0);
        assert!(!progress.complete_block("M3", 0, 500));
        assert!(progress.blocks_for("M3")[0].passed);
        assert_eq!(progress.first_unpassed_block("M3"), Some(1));
        let order = ["M3", "M4"];
        assert!(progress.is_level_unlocked(&order, 0));
        assert!(!progress.is_level_unlocked(&order, 1));
        assert!(progress.complete_block("M3", 1, 700));
        assert!(progress.is_level_unlocked(&order, 1));
        assert_eq!(progress.first_unpassed_block("M3"), None);

        let restored: MateCourseProgress =
            serde_json::from_str(&serde_json::to_string(&progress).unwrap()).unwrap();
        assert_eq!(restored, progress);
    }

    #[test]
    fn tutor_points_award_once_after_both_colours() {
        let mut progress = TutorProgress::default();
        assert!(progress.record_game("rival", "beginner", true, true, 2));
        let record = progress.get_grade("rival", "beginner");
        assert!(record.white_won && !record.black_won);
        assert_eq!(record.points, 0);
        assert_eq!(record.hints_used, 2);
        assert_eq!(progress.total_points(), 0);
        assert!(progress.record_game("rival", "beginner", false, true, 1));
        let record = progress.get_grade("rival", "beginner");
        assert_eq!(record.points, 5);
        assert_eq!(record.hints_used, 3);
        assert_eq!(progress.total_points(), 5);
        assert_eq!(progress.summary().passed_levels, 1);
        // Subsequent games do not award points again.
        progress.record_game("rival", "beginner", true, true, 0);
        assert_eq!(progress.get_grade("rival", "beginner").points, 5);
        assert_eq!(required_points_for_elo(1500), 0);
        assert_eq!(required_points_for_elo(2000), 600);
        assert_eq!(required_points_for_elo(2400), 600);
        assert_eq!(required_points_for_elo(2401), 1800);
        assert_eq!(required_points_for_elo(2800), 6000);
        assert!(is_rival_unlocked(2400, 600));
        assert!(!is_rival_unlocked(2800, 5999));
        assert_eq!(TutorProgress::remaining_hints("beginner", 8), 0);
        assert_eq!(TutorProgress::remaining_hints("gm", 1), 0);

        let restored: TutorProgress =
            serde_json::from_str(&serde_json::to_string(&progress).unwrap()).unwrap();
        assert_eq!(restored, progress);
    }

    #[test]
    fn progress_maps_round_trip_json() {
        let mut progress = TaskProgressMap::new();
        record_task_attempt(&mut progress, "1-opening-0", true, 0);
        record_task_attempt(&mut progress, "1-opening-1", false, 2);
        let back: TaskProgressMap =
            serde_json::from_str(&serde_json::to_string(&progress).unwrap()).unwrap();
        assert_eq!(back, progress);
    }
    #[test]
    fn tutor_wrappers_persist_and_points_match_prices() {
        assert_eq!(grade_level_points("beginner"), 5);
        assert_eq!(grade_level_points("amateur"), 20);
        assert_eq!(grade_level_points("gm"), 960);
        let mut progress = empty_tutor_progress();
        progress = record_tutor_game(
            &progress,
            &TutorGameInput {
                rival_id: "rival".into(),
                grade_id: "gm".into(),
                color: TutorGameColor::White,
                won: true,
                hints_used: 0,
            },
        );
        progress = record_tutor_game(
            &progress,
            &TutorGameInput {
                rival_id: "rival".into(),
                grade_id: "gm".into(),
                color: TutorGameColor::Black,
                won: true,
                hints_used: 1,
            },
        );
        assert!(level_passed(&get_grade_progress(&progress, "rival", "gm")));
        assert_eq!(total_tutor_points(&progress), 960);
        let summary = summarize_tutor_progress(&progress);
        assert_eq!(summary.passed_levels, 1);
        assert_eq!(summary.hints_used, 1);
        let saved = save_tutor_progress(&progress);
        assert!(saved.contains("\"blackWon\":true"));
        assert_eq!(load_tutor_progress(&saved), progress);
        assert_eq!(parse_tutor_progress(&serde_json::json!({"version": 1.0, "rivals": {}})), empty_tutor_progress());
        assert_eq!(reset_tutor_progress(), empty_tutor_progress());
    }

}
