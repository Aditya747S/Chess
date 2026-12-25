//! Resistance drill state (survive a target number of plies above an eval
//! threshold) and the persisted best/last-run record.

use chess_core::Color;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::progress::EngineScore;

pub const MATE_CP: i32 = 10_000;
pub const RESISTANCE_RECORD_KEY: &str = "resistance-record";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResistanceConfig {
    pub threshold_cp: i32,
    pub strike_limit: u32,
    pub target_plies: u32,
}

impl Default for ResistanceConfig {
    fn default() -> Self {
        Self {
            threshold_cp: -100,
            strike_limit: 3,
            target_plies: 60,
        }
    }
}

pub const DEFAULT_RESISTANCE_CONFIG: ResistanceConfig = ResistanceConfig {
    threshold_cp: -100,
    strike_limit: 3,
    target_plies: 60,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResistanceState {
    pub current_cp: Option<i32>,
    pub min_cp: Option<i32>,
    pub strikes: u32,
    pub plies: u32,
    pub longest_plies: u32,
    pub failed: bool,
    pub won: bool,
    pub last_ply: i32,
}

pub fn create_resistance_state(best_plies: u32) -> ResistanceState {
    ResistanceState {
        current_cp: None,
        min_cp: None,
        strikes: 0,
        plies: 0,
        longest_plies: best_plies,
        failed: false,
        won: false,
        last_ply: -1,
    }
}

pub fn normalize_score_to_user(
    score: EngineScore,
    mover: Color,
    user: Color,
) -> EngineScore {
    let sign = if mover == user { 1 } else { -1 };
    match score {
        EngineScore::Cp(value) => EngineScore::Cp(value.saturating_mul(sign)),
        EngineScore::Mate(value) => EngineScore::Mate(value.saturating_mul(sign)),
    }
}

/// Folds mate scores to the sentinel and clamp CP.
pub fn score_to_cp(score: EngineScore) -> i32 {
    match score {
        EngineScore::Mate(value) => {
            if value == 0 {
                0
            } else {
                value.signum() * MATE_CP
            }
        }
        EngineScore::Cp(value) => value.clamp(-MATE_CP, MATE_CP),
    }
}

/// Folds one evaluation into the resistance run. `score_cp` is from the user's
/// point of view; repeated updates for the same ply do not double-count.
pub fn evaluate_resistance(
    state: &ResistanceState,
    score_cp: Option<i32>,
    ply: i32,
    config: &ResistanceConfig,
) -> ResistanceState {
    if state.failed || state.won {
        return state.clone();
    }
    let Some(score_cp) = score_cp else {
        return state.clone();
    };
    if ply < state.last_ply {
        return state.clone();
    }
    let min_cp = Some(match state.min_cp {
        Some(current) => current.min(score_cp),
        None => score_cp,
    });
    if ply == state.last_ply {
        let mut next = state.clone();
        next.current_cp = Some(score_cp);
        next.min_cp = min_cp;
        return next;
    }
    let strikes = if score_cp < config.threshold_cp {
        state.strikes.saturating_add(1)
    } else {
        0
    };
    let plies = state.plies.saturating_add(1);
    let failed = strikes >= config.strike_limit;
    let won = !failed && plies >= config.target_plies;
    ResistanceState {
        current_cp: Some(score_cp),
        min_cp,
        strikes,
        plies,
        longest_plies: state.longest_plies.max(plies),
        failed,
        won,
        last_ply: ply,
    }
}

pub fn format_resistance_score(cp: Option<i32>) -> String {
    let Some(cp) = cp else {
        return "-".to_owned();
    };
    if cp.abs() >= MATE_CP {
        return if cp > 0 { "M+" } else { "M-" }.to_owned();
    }
    let pawns = f64::from(cp) / 100.0;
    let sign = if pawns >= 0.0 { "+" } else { "-" };
    format!("{sign}{:.2}", pawns.abs())
}

pub fn format_resistance_summary(
    state: &ResistanceState,
    config: &ResistanceConfig,
) -> String {
    let status = if state.failed {
        "failed"
    } else if state.won {
        "survived"
    } else {
        "running"
    };
    format!(
        "{status} {} (min {}) {}/{} strikes {}/{} plies",
        format_resistance_score(state.current_cp),
        format_resistance_score(state.min_cp),
        state.strikes,
        config.strike_limit,
        state.plies,
        config.target_plies
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResistanceResult {
    Won,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResistanceRecord {
    #[serde(default)]
    pub best_plies: u32,
    #[serde(default)]
    pub last_result: Option<ResistanceResult>,
    #[serde(default)]
    pub last_plies: u32,
}

impl Default for ResistanceRecord {
    fn default() -> Self {
        Self {
            best_plies: 0,
            last_result: None,
            last_plies: 0,
        }
    }
}

pub fn record_resistance_result(
    previous: &ResistanceRecord,
    plies: u32,
    won: bool,
) -> ResistanceRecord {
    ResistanceRecord {
        best_plies: previous.best_plies.max(plies),
        last_result: Some(if won {
            ResistanceResult::Won
        } else {
            ResistanceResult::Failed
        }),
        last_plies: plies,
    }
}

pub fn normalize_resistance_record(raw: &Value) -> ResistanceRecord {
    let Some(object) = raw.as_object() else {
        return ResistanceRecord::default();
    };
    let best_plies = object
        .get("bestPlies")
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite())
        .map(|value| value.max(0.0).floor().min(f64::from(u32::MAX)) as u32)
        .unwrap_or(0);
    let last_plies = object
        .get("lastPlies")
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite())
        .map(|value| value.max(0.0).floor().min(f64::from(u32::MAX)) as u32)
        .unwrap_or(0);
    let last_result = match object.get("lastResult").and_then(Value::as_str) {
        Some("won") => Some(ResistanceResult::Won),
        Some("failed") => Some(ResistanceResult::Failed),
        _ => None,
    };
    ResistanceRecord {
        best_plies,
        last_result,
        last_plies,
    }
}

pub fn load_resistance_record(json: &str) -> ResistanceRecord {
    serde_json::from_str::<Value>(json)
        .map(|value| normalize_resistance_record(&value))
        .unwrap_or_default()
}

pub fn save_resistance_record(record: &ResistanceRecord) -> String {
    serde_json::to_string(record).unwrap_or_else(|_| "{}".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_normalization_and_mate_folding() {
        assert_eq!(
            normalize_score_to_user(EngineScore::Cp(120), Color::White, Color::White),
            EngineScore::Cp(120)
        );
        assert_eq!(
            normalize_score_to_user(EngineScore::Cp(120), Color::White, Color::Black),
            EngineScore::Cp(-120)
        );
        assert_eq!(
            normalize_score_to_user(EngineScore::Mate(3), Color::White, Color::Black),
            EngineScore::Mate(-3)
        );
        assert_eq!(
            normalize_score_to_user(EngineScore::Mate(-2), Color::White, Color::Black),
            EngineScore::Mate(2)
        );
        assert_eq!(score_to_cp(EngineScore::Cp(-45)), -45);
        assert_eq!(score_to_cp(EngineScore::Mate(2)), MATE_CP);
        assert_eq!(score_to_cp(EngineScore::Mate(-2)), -MATE_CP);
        assert_eq!(score_to_cp(EngineScore::Mate(0)), 0);
    }

    #[test]
    fn resistance_strikes_failure_and_survival() {
        let config = ResistanceConfig {
            threshold_cp: -100,
            strike_limit: 3,
            target_plies: 5,
        };
        let mut state = create_resistance_state(0);
        state = evaluate_resistance(&state, Some(-150), 0, &config);
        assert_eq!(state.strikes, 1);
        state = evaluate_resistance(&state, Some(-200), 1, &config);
        assert_eq!(state.strikes, 2);
        state = evaluate_resistance(&state, Some(20), 2, &config);
        assert_eq!(state.strikes, 0);
        state = evaluate_resistance(&state, Some(-120), 3, &config);
        assert_eq!(state.strikes, 1);
        assert!(!state.failed);

        let mut failed = create_resistance_state(0);
        for ply in 0..3 {
            failed = evaluate_resistance(&failed, Some(-150), ply, &config);
        }
        assert!(failed.failed);
        assert!(!failed.won);
        assert_eq!(failed.strikes, 3);
        assert_eq!(evaluate_resistance(&failed, Some(500), 4, &config), failed);

        let mut won = create_resistance_state(0);
        for ply in 0..4 {
            won = evaluate_resistance(&won, Some(30), ply, &config);
            assert!(!won.won);
        }
        won = evaluate_resistance(&won, Some(30), 4, &config);
        assert!(won.won);
        assert!(!won.failed);
        assert_eq!(won.plies, 5);
    }

    #[test]
    fn repeated_ply_updates_and_missing_eval() {
        let mut state = create_resistance_state(0);
        state = evaluate_resistance(&state, Some(-150), 0, &ResistanceConfig::default());
        state = evaluate_resistance(&state, Some(-160), 0, &ResistanceConfig::default());
        assert_eq!(state.plies, 1);
        assert_eq!(state.strikes, 1);
        assert_eq!(state.current_cp, Some(-160));
        let before = state.clone();
        assert_eq!(
            evaluate_resistance(&state, None, 1, &ResistanceConfig::default()),
            before
        );
    }

    #[test]
    fn longest_plies_monotonic_and_min_tracking() {
        let long_config = ResistanceConfig {
            threshold_cp: -100,
            strike_limit: 3,
            target_plies: 100,
        };
        let mut state = create_resistance_state(10);
        state = evaluate_resistance(&state, Some(0), 0, &long_config);
        assert_eq!(state.longest_plies, 10);
        for ply in 1..5 {
            state = evaluate_resistance(&state, Some(0), ply, &long_config);
        }
        assert_eq!(state.longest_plies, 10);
        state = evaluate_resistance(&state, Some(-500), 5, &long_config);
        state = evaluate_resistance(&state, Some(-500), 6, &long_config);
        state = evaluate_resistance(&state, Some(-500), 7, &long_config);
        assert!(state.failed);
        assert_eq!(state.longest_plies, 10);
        assert_eq!(state.plies, 8);

        let mut min_state = create_resistance_state(0);
        min_state = evaluate_resistance(&min_state, Some(40), 0, &long_config);
        min_state = evaluate_resistance(&min_state, Some(-80), 1, &long_config);
        min_state = evaluate_resistance(&min_state, Some(10), 2, &long_config);
        assert_eq!(min_state.min_cp, Some(-80));
        assert_eq!(min_state.current_cp, Some(10));
    }

    #[test]
    fn formatting_and_record_persistence() {
        assert_eq!(format_resistance_score(None), "-");
        assert_eq!(format_resistance_score(Some(35)), "+0.35");
        assert_eq!(format_resistance_score(Some(-120)), "-1.20");
        assert_eq!(format_resistance_score(Some(MATE_CP)), "M+");
        assert_eq!(format_resistance_score(Some(-MATE_CP)), "M-");
        let mut state = create_resistance_state(0);
        state = evaluate_resistance(&state, Some(-150), 0, &DEFAULT_RESISTANCE_CONFIG);
        let summary = format_resistance_summary(&state, &DEFAULT_RESISTANCE_CONFIG);
        assert!(summary.contains("1/3 strikes"));
        assert!(summary.contains("1/60 plies"));

        let record = record_resistance_result(&ResistanceRecord::default(), 12, true);
        assert_eq!(record.best_plies, 12);
        assert_eq!(record.last_result, Some(ResistanceResult::Won));
        let json = save_resistance_record(&record);
        assert!(json.contains("\"bestPlies\":12"));
        assert_eq!(load_resistance_record(&json), record);
        let normalized = normalize_resistance_record(&serde_json::json!({
            "bestPlies": 7.9,
            "lastResult": "nope",
            "lastPlies": -2
        }));
        assert_eq!(normalized.best_plies, 7);
        assert_eq!(normalized.last_result, None);
        assert_eq!(normalized.last_plies, 0);
    }
}
