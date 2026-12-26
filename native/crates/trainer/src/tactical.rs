//! Jump-drill tactical repetition state from v0.3.3 (deterministic seeded
//! shuffles and reinforcement cycles).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const TACTICAL_JUMP_SCHEDULE: [usize; 4] = [3, 5, 9, 17];
pub const TACTICAL_REINFORCEMENT_THRESHOLD: usize = 10;
pub const TACTICAL_REPETITION_VERSION: u32 = 1;
pub const TACTICAL_REPETITION_STORAGE_KEY: &str = "tactical-repetition-v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TacticalDrillMode {
    Attack,
    Defence,
    Check,
    Mate,
}

impl TacticalDrillMode {
    pub const fn default_collection_id(self) -> &'static str {
        match self {
            TacticalDrillMode::Attack => "pin",
            TacticalDrillMode::Defence => "removal-of-defence",
            TacticalDrillMode::Check | TacticalDrillMode::Mate => "mate-1",
        }
    }
}

fn next_seed(seed: u32) -> u32 {
    seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223)
}

/// Deterministic Fisher-Yates shuffle matching `shuffleTacticalIds`.
pub fn shuffle_tactical_ids(ids: &[String], seed: u32) -> Vec<String> {
    let mut result = ids.to_vec();
    let mut state = seed;
    for index in (1..result.len()).rev() {
        state = next_seed(state);
        let target = (state as usize) % (index + 1);
        result.swap(index, target);
    }
    result
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TacticalRepetitionPhase {
    #[default]
    Main,
    RepeatOriginal,
    RepeatRandom,
    Reinforcement,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TacticalReinforcement {
    pub ids: Vec<String>,
    pub cursor: usize,
    /// 1-based clean cycle being attempted.
    pub cycle: u32,
    /// Clean solves completed in the current cycle.
    pub clean: u32,
}

/// Resumable jump-drill state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TacticalRepetitionState {
    #[serde(default = "version")]
    pub version: u32,
    pub order: Vec<String>,
    pub cursor: usize,
    pub jump_step: u32,
    pub visited: Vec<usize>,
    #[serde(default)]
    pub errors: BTreeMap<String, u32>,
    pub errored: Vec<String>,
    #[serde(default)]
    pub phase: TacticalRepetitionPhase,
    pub repeat_queue: Vec<String>,
    pub repeat_cursor: usize,
    pub reinforcement: Option<TacticalReinforcement>,
    pub reinforced_at: u32,
    pub seed: u32,
}

fn version() -> u32 {
    TACTICAL_REPETITION_VERSION
}

impl TacticalRepetitionState {
    pub fn new(order: &[String], seed: u32) -> Self {
        Self {
            version: TACTICAL_REPETITION_VERSION,
            order: order.to_vec(),
            cursor: 0,
            jump_step: 0,
            visited: Vec::new(),
            errors: BTreeMap::new(),
            errored: Vec::new(),
            phase: TacticalRepetitionPhase::Main,
            repeat_queue: Vec::new(),
            repeat_cursor: 0,
            reinforcement: None,
            reinforced_at: 0,
            seed,
        }
    }

    pub fn current_id(&self) -> Option<&str> {
        if let Some(reinforcement) = &self.reinforcement {
            return reinforcement
                .ids
                .get(reinforcement.cursor)
                .map(String::as_str);
        }
        match self.phase {
            TacticalRepetitionPhase::Main => self.order.get(self.cursor).map(String::as_str),
            TacticalRepetitionPhase::RepeatOriginal
            | TacticalRepetitionPhase::RepeatRandom
            | TacticalRepetitionPhase::Reinforcement => {
                self.repeat_queue.get(self.repeat_cursor).map(String::as_str)
            }
        }
    }

    pub fn error_total(&self) -> u32 {
        self.errors.values().sum()
    }

    pub fn rewind_for_error(total_errors: u32, position_count: usize) -> usize {
        if position_count == 0 {
            return 1;
        }
        let scaled = (total_errors as usize)
            .saturating_mul(4)
            .div_ceil(position_count);
        scaled.clamp(1, 4)
    }

    fn record_error(&mut self, correct: bool) {
        if correct {
            return;
        }
        let Some(id) = self.current_id().map(str::to_owned) else {
            return;
        };
        *self.errors.entry(id.clone()).or_insert(0) += 1;
        if !self.errored.iter().any(|entry| entry == &id) {
            self.errored.push(id);
        }
    }

    pub fn advance(&mut self, correct: bool) {
        self.record_error(correct);

        if self.phase == TacticalRepetitionPhase::Reinforcement
            && let Some(mut reinforcement) = self.reinforcement.take()
        {
            if correct {
                reinforcement.cursor += 1;
                reinforcement.clean += 1;
                let length = reinforcement.ids.len();
                if reinforcement.cursor >= length {
                    reinforcement.cursor = 0;
                    if reinforcement.clean >= length as u32 {
                        reinforcement.cycle += 1;
                        reinforcement.clean = 0;
                    } else {
                        reinforcement.clean = 0;
                    }
                }
                if reinforcement.cycle > 2 {
                    self.phase = TacticalRepetitionPhase::Main;
                    self.cursor = 0;
                    self.jump_step = 0;
                    self.repeat_queue.clear();
                    self.repeat_cursor = 0;
                } else {
                    self.reinforcement = Some(reinforcement);
                }
            } else {
                reinforcement.cursor = 0;
                reinforcement.cycle = 1;
                reinforcement.clean = 0;
                self.reinforcement = Some(reinforcement);
            }
        } else if matches!(
            self.phase,
            TacticalRepetitionPhase::RepeatOriginal | TacticalRepetitionPhase::RepeatRandom
        ) {
            if correct {
                let cursor = self.repeat_cursor + 1;
                if cursor < self.repeat_queue.len() {
                    self.repeat_cursor = cursor;
                } else if self.phase == TacticalRepetitionPhase::RepeatOriginal {
                    self.phase = TacticalRepetitionPhase::RepeatRandom;
                    self.repeat_queue = shuffle_tactical_ids(&self.order, self.seed);
                    self.repeat_cursor = 0;
                    self.seed = next_seed(self.seed);
                } else {
                    self.phase = TacticalRepetitionPhase::Main;
                    self.cursor = 0;
                    self.jump_step = 0;
                    self.visited.clear();
                    self.repeat_queue.clear();
                    self.repeat_cursor = 0;
                }
            } else {
                let rewind =
                    Self::rewind_for_error(self.error_total(), self.order.len());
                self.repeat_cursor = self.repeat_cursor.saturating_sub(rewind);
            }
        } else if correct {
            if !self.visited.contains(&self.cursor) {
                self.visited.push(self.cursor);
            }
            let jump = TACTICAL_JUMP_SCHEDULE
                [(self.jump_step as usize) % TACTICAL_JUMP_SCHEDULE.len()];
            let next_cursor =
                (self.cursor + jump) % self.order.len().max(1);
            let all_seen = !self.order.is_empty() && self.visited.len() >= self.order.len();
            if all_seen {
                self.phase = TacticalRepetitionPhase::RepeatOriginal;
                self.repeat_queue = self.order.clone();
                self.repeat_cursor = 0;
            }
            self.jump_step = self.jump_step.saturating_add(1);
            self.cursor = next_cursor;
        } else {
            let rewind = Self::rewind_for_error(self.error_total(), self.order.len());
            self.cursor = self.cursor.saturating_sub(rewind);
        }

        if self.errored.len() >= TACTICAL_REINFORCEMENT_THRESHOLD
            && self.errored.len() as u32 > self.reinforced_at
            && self.reinforcement.is_none()
        {
            self.phase = TacticalRepetitionPhase::Reinforcement;
            self.reinforcement = Some(TacticalReinforcement {
                ids: self.errored.clone(),
                cursor: 0,
                cycle: 1,
                clean: 0,
            });
            self.reinforced_at = self.errored.len() as u32;
        }
    }
}

pub fn create_tactical_repetition(order: &[String], seed: u32) -> TacticalRepetitionState {
    TacticalRepetitionState::new(order, seed)
}

pub fn current_tactical_id(state: &TacticalRepetitionState) -> Option<&str> {
    state.current_id()
}

pub fn error_total(state: &TacticalRepetitionState) -> u32 {
    state.error_total()
}

pub fn rewind_for_error(total_errors: u32, position_count: usize) -> usize {
    TacticalRepetitionState::rewind_for_error(total_errors, position_count)
}

pub fn advance_tactical(
    state: &TacticalRepetitionState,
    correct: bool,
) -> TacticalRepetitionState {
    let mut next = state.clone();
    next.advance(correct);
    next
}

fn clamp_index(value: Option<&Value>, length: usize) -> usize {
    let Some(number) = value.and_then(Value::as_f64).filter(|value| value.is_finite()) else {
        return 0;
    };
    if length == 0 {
        return 0;
    }
    (number.floor().max(0.0) as usize).min(length - 1)
}

fn js_to_u32(number: f64) -> u32 {
    if !number.is_finite() {
        return 1;
    }
    number.trunc().rem_euclid(4_294_967_296.0) as u32
}

/// Validates persisted repetition state against the current collection order.
pub fn normalize_tactical_repetition(
    order: &[String],
    saved: &Value,
) -> TacticalRepetitionState {
    let base = TacticalRepetitionState::new(order, 1);
    let Some(object) = saved.as_object() else {
        return base;
    };
    let saved_order = object.get("order").and_then(Value::as_array);
    let Some(saved_order) = saved_order else {
        return base;
    };
    if saved_order.len() != order.len()
        || saved_order
            .iter()
            .enumerate()
            .any(|(index, value)| value.as_str() != Some(order[index].as_str()))
    {
        return base;
    }
    let mut errors = BTreeMap::new();
    if let Some(raw_errors) = object.get("errors").and_then(Value::as_object) {
        for id in order {
            if let Some(count) = raw_errors
                .get(id)
                .and_then(Value::as_f64)
                .filter(|value| value.is_finite() && *value > 0.0)
            {
                errors.insert(id.clone(), count.floor().min(f64::from(u32::MAX)) as u32);
            }
        }
    }
    let in_order = |id: &str| order.iter().any(|entry| entry == id);
    let errored: Vec<String> = object
        .get("errored")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .filter(|id| in_order(id))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let visited: Vec<usize> = object
        .get("visited")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_f64)
                .filter(|value| value.is_finite() && *value >= 0.0 && (*value as usize) < order.len())
                .map(|value| value.floor() as usize)
                .collect()
        })
        .unwrap_or_default();
    let mut phase = match object.get("phase").and_then(Value::as_str) {
        Some("repeat-original") => TacticalRepetitionPhase::RepeatOriginal,
        Some("repeat-random") => TacticalRepetitionPhase::RepeatRandom,
        Some("reinforcement") => TacticalRepetitionPhase::Reinforcement,
        _ => TacticalRepetitionPhase::Main,
    };
    let repeat_queue: Vec<String> = object
        .get("repeatQueue")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .filter(|id| in_order(id))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let mut reinforcement = None;
    if let Some(raw) = object.get("reinforcement").and_then(Value::as_object) {
        if let Some(ids_raw) = raw.get("ids").and_then(Value::as_array) {
            let ids: Vec<String> = ids_raw
                .iter()
                .filter_map(Value::as_str)
                .filter(|id| in_order(id))
                .map(str::to_owned)
                .collect();
            if !ids.is_empty() {
                let cursor = clamp_index(raw.get("cursor"), ids.len());
                let cycle = raw
                    .get("cycle")
                    .and_then(Value::as_f64)
                    .filter(|value| value.is_finite() && *value > 0.0)
                    .map(|value| value.floor().min(2.0) as u32)
                    .unwrap_or(1);
                let clean = raw
                    .get("clean")
                    .and_then(Value::as_f64)
                    .filter(|value| value.is_finite() && *value >= 0.0)
                    .map(|value| (value.floor() as usize).min(ids.len()) as u32)
                    .unwrap_or(0);
                reinforcement = Some(TacticalReinforcement {
                    ids,
                    cursor,
                    cycle,
                    clean,
                });
                phase = TacticalRepetitionPhase::Reinforcement;
            }
        }
    }
    if phase == TacticalRepetitionPhase::Reinforcement && reinforcement.is_none() {
        phase = TacticalRepetitionPhase::Main;
    }
    if matches!(
        phase,
        TacticalRepetitionPhase::RepeatOriginal | TacticalRepetitionPhase::RepeatRandom
    ) && repeat_queue.is_empty()
    {
        phase = TacticalRepetitionPhase::Main;
    }
    let seed = object
        .get("seed")
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite())
        .map(js_to_u32)
        .unwrap_or(1);
    TacticalRepetitionState {
        version: TACTICAL_REPETITION_VERSION,
        order: order.to_vec(),
        cursor: clamp_index(object.get("cursor"), order.len()),
        jump_step: object
            .get("jumpStep")
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite() && *value >= 0.0)
            .map(|value| value.floor().min(f64::from(u32::MAX)) as u32)
            .unwrap_or(0),
        visited,
        errors,
        errored,
        phase,
        repeat_queue,
        repeat_cursor: clamp_index(
            object.get("repeatCursor"),
            object
                .get("repeatQueue")
                .and_then(Value::as_array)
                .map(Vec::len)
                .unwrap_or(0)
                .max(1),
        ),
        reinforcement,
        reinforced_at: object
            .get("reinforcedAt")
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite() && *value >= 0.0)
            .map(|value| value.floor().min(f64::from(u32::MAX)) as u32)
            .unwrap_or(0),
        seed,
    }
}

pub fn load_tactical_repetition(json: &str, order: &[String]) -> TacticalRepetitionState {
    serde_json::from_str::<Value>(json)
        .map(|value| normalize_tactical_repetition(order, &value))
        .unwrap_or_else(|_| TacticalRepetitionState::new(order, 1))
}

pub fn save_tactical_repetition(state: &TacticalRepetitionState) -> String {
    serde_json::to_string(state).unwrap_or_else(|_| "{}".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(count: usize) -> Vec<String> {
        (0..count).map(|index| format!("p{index}")).collect()
    }

    #[test]
    fn shuffle_is_deterministic_for_seed() {
        let ids = order(10);
        let a = shuffle_tactical_ids(&ids, 1);
        let b = shuffle_tactical_ids(&ids, 1);
        assert_eq!(a, b);
        assert_ne!(a, ids);
        let mut sorted = a.clone();
        sorted.sort();
        assert_eq!(sorted, ids);
        assert_ne!(shuffle_tactical_ids(&ids, 2), a);
    }

    #[test]
    fn jump_schedule_visits_positions_and_enters_repeat_phase() {
        let mut state = TacticalRepetitionState::new(&order(5), 1);
        // len 5, jumps 3, 5->0, 9->9%5=4, 17->17%5=2, ...
        assert_eq!(state.current_id(), Some("p0"));
        state.advance(true);
        assert_eq!(state.cursor, 3);
        assert_eq!(state.jump_step, 1);
        assert_eq!(state.visited, vec![0]);
        state.advance(true); // 3 + 5 = 8 % 5 = 3 (already visited)
        assert_eq!(state.cursor, 3);
        state.advance(true); // 3 + 9 = 12 % 5 = 2
        assert_eq!(state.cursor, 2);
        state.advance(true); // 2 + 17 = 19 % 5 = 4
        assert_eq!(state.cursor, 4);
        state.advance(true); // 4 + 3 = 7 % 5 = 2; all 5? visited {0,3,2,4}=4
        assert_eq!(state.cursor, 2);
        // cursor 2 visited; next jump 5 -> 2; then 9 -> 1; all 5 visited -> repeat.
        state.advance(true);
        state.advance(true);
        assert_eq!(state.phase, TacticalRepetitionPhase::RepeatOriginal);
        assert_eq!(state.repeat_queue, state.order);
        assert_eq!(state.repeat_cursor, 0);
    }

    #[test]
    fn errors_rewind_cursor_and_start_reinforcement_after_threshold() {
        let mut state = TacticalRepetitionState::new(&order(4), 1);
        state.advance(true);
        let before = state.cursor;
        state.advance(false);
        let rewind = TacticalRepetitionState::rewind_for_error(state.error_total(), 4);
        assert_eq!(state.cursor, before.saturating_sub(rewind));
        assert_eq!(state.errors["p3"], 1);
        assert_eq!(state.errored, vec!["p3"]);

        // Erroring ten distinct positions triggers reinforcement once.
        let ids = order(12);
        let mut state = TacticalRepetitionState::new(&ids, 7);
        for index in 0..10 {
            state.cursor = index;
            state.advance(false);
        }
        assert_eq!(state.errored.len(), 10);
        assert_eq!(state.phase, TacticalRepetitionPhase::Reinforcement);
        let reinforcement = state.reinforcement.clone().unwrap();
        assert_eq!(reinforcement.ids.len(), 10);
        assert_eq!(reinforcement.cursor, 0);
        assert_eq!(reinforcement.cycle, 1);
        assert_eq!(state.reinforced_at, 10);
        // A wrong answer restarts the clean cycle.
        state.advance(false);
        assert_eq!(state.reinforcement.as_ref().unwrap().cycle, 1);
        // Solve two full clean cycles to exit reinforcement.
        for _ in 0..20 {
            state.advance(true);
        }
        assert_eq!(state.phase, TacticalRepetitionPhase::Main);
        assert!(state.reinforcement.is_none());
    }

    #[test]
    fn repetition_state_round_trips_serialization() {
        let mut state = TacticalRepetitionState::new(&order(10), 42);
        state.advance(true);
        state.advance(false);
        let restored: TacticalRepetitionState =
            serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
        assert_eq!(restored, state);
        assert_eq!(TacticalRepetitionState::rewind_for_error(0, 10), 1);
        assert_eq!(TacticalRepetitionState::rewind_for_error(10, 10), 4);
        assert_eq!(TacticalRepetitionState::rewind_for_error(5, 0), 1);
    }
    #[test]
    fn normalize_persisted_repetition_preserves_known_fields_and_resets_mismatch() {
        let ids = order(4);
        let misc = serde_json::json!({
            "version": 1,
            "order": ["p0", "p1", "p2", "p3"],
            "cursor": 9,
            "jumpStep": 2,
            "visited": [0, 2, 9, -1],
            "errors": {"p0": 2.7, "p1": -1, "unknown": 4},
            "errored": ["p0", "unknown"],
            "phase": "repeat-random",
            "repeatQueue": ["p1", "unknown", "p3"],
            "repeatCursor": 5,
            "reinforcement": null,
            "reinforcedAt": 3,
            "seed": -1
        });
        let normalized = normalize_tactical_repetition(&ids, &misc);
        assert_eq!(normalized.cursor, 3);
        assert_eq!(normalized.jump_step, 2);
        assert_eq!(normalized.visited, vec![0, 2]);
        assert_eq!(normalized.errors.get("p0"), Some(&2));
        assert!(!normalized.errors.contains_key("p1"));
        assert_eq!(normalized.errored, vec!["p0"]);
        assert_eq!(normalized.phase, TacticalRepetitionPhase::RepeatRandom);
        assert_eq!(normalized.repeat_queue, vec!["p1", "p3"]);
        assert_eq!(normalized.repeat_cursor, 1);
        assert_eq!(normalized.seed, u32::MAX);
        let restored = load_tactical_repetition(&save_tactical_repetition(&normalized), &ids);
        assert_eq!(restored, normalized);
        let mismatch = normalize_tactical_repetition(&ids, &serde_json::json!({"order": ["p1"]}));
        assert_eq!(mismatch, TacticalRepetitionState::new(&ids, 1));
        assert_eq!(load_tactical_repetition("{broken", &ids), TacticalRepetitionState::new(&ids, 1));
    }

    #[test]
    fn free_wrappers_and_drill_modes_match_reference_api() {
        let ids = order(4);
        let mut state = create_tactical_repetition(&ids, 1);
        assert_eq!(current_tactical_id(&state), Some("p0"));
        assert_eq!(error_total(&state), 0);
        state = advance_tactical(&state, true);
        assert_eq!(state.cursor, 3);
        state = advance_tactical(&state, false);
        assert_eq!(error_total(&state), 1);
        assert_eq!(rewind_for_error(4, 4), 4);
        assert_eq!(TacticalDrillMode::Attack.default_collection_id(), "pin");
        assert_eq!(TacticalDrillMode::Defence.default_collection_id(), "removal-of-defence");
        assert_eq!(TacticalDrillMode::Mate.default_collection_id(), "mate-1");
    }

}
