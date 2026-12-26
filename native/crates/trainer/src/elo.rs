//! Rated-game Elo flavours, ranges and recorded Elo game databases.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

pub const ELO_FLAVOURS_KEY: &str = "elo-flavours";
pub const ELO_RANGES_KEY: &str = "elo-flavour-ranges";
pub const ELO_FLAVOUR_SELECTED_KEY: &str = "elo-flavour-selected";
pub const ELO_FLAVOURS_VERSION: u32 = 1;
pub const HISTORY_LIMIT: usize = 100;
pub const DEFAULT_START_RATING: i32 = 1200;
pub const MIN_RATING: i32 = 0;
pub const MAX_RATING: i32 = 4000;
pub const ELO_GAMES_ROOT: &str = "/training/elo";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EloFlavour {
    Lichess,
    Fide,
    Fics,
}

impl EloFlavour {
    pub const ALL: [EloFlavour; 3] = [EloFlavour::Lichess, EloFlavour::Fide, EloFlavour::Fics];

    pub const fn id(self) -> &'static str {
        match self {
            EloFlavour::Lichess => "lichess",
            EloFlavour::Fide => "fide",
            EloFlavour::Fics => "fics",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            EloFlavour::Lichess => "Lichess",
            EloFlavour::Fide => "FIDE",
            EloFlavour::Fics => "FICS",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "lichess" => Some(EloFlavour::Lichess),
            "fide" => Some(EloFlavour::Fide),
            "fics" => Some(EloFlavour::Fics),
            _ => None,
        }
    }
}

pub fn is_elo_flavour(value: &str) -> bool {
    EloFlavour::parse(value).is_some()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EloResult {
    Win,
    Draw,
    Loss,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EloHistoryEntry {
    pub date: String,
    pub rating: i32,
    pub delta: i32,
    pub opponent_elo: i32,
    pub result: EloResult,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EloProfile {
    pub rating: i32,
    pub games: u32,
    pub peak: i32,
    #[serde(default)]
    pub history: Vec<EloHistoryEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EloFlavoursState {
    pub version: u32,
    pub profiles: BTreeMap<EloFlavour, EloProfile>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RatingBand {
    pub min: i32,
    pub max: i32,
    pub label: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlavourPool {
    pub min: i32,
    pub max: i32,
    pub step: i32,
    pub seed: i32,
    pub bands: &'static [RatingBand],
}

const LICHESS_BANDS: [RatingBand; 5] = [
    RatingBand { min: 800, max: 1199, label: "Beginner" },
    RatingBand { min: 1200, max: 1599, label: "Intermediate" },
    RatingBand { min: 1600, max: 1999, label: "Advanced" },
    RatingBand { min: 2000, max: 2299, label: "Expert" },
    RatingBand { min: 2300, max: 2699, label: "Master" },
];

const FIDE_BANDS: [RatingBand; 7] = [
    RatingBand { min: 1000, max: 1199, label: "Beginner" },
    RatingBand { min: 1200, max: 1599, label: "Club" },
    RatingBand { min: 1600, max: 1999, label: "Advanced" },
    RatingBand { min: 2000, max: 2199, label: "Candidate Master" },
    RatingBand { min: 2200, max: 2399, label: "Master" },
    RatingBand { min: 2400, max: 2499, label: "International Master" },
    RatingBand { min: 2500, max: 2899, label: "Grandmaster" },
];

const FICS_BANDS: [RatingBand; 7] = [
    RatingBand { min: 900, max: 1199, label: "Beginner" },
    RatingBand { min: 1200, max: 1599, label: "Intermediate" },
    RatingBand { min: 1600, max: 1999, label: "Advanced" },
    RatingBand { min: 2000, max: 2199, label: "Expert" },
    RatingBand { min: 2200, max: 2399, label: "Master" },
    RatingBand { min: 2400, max: 2499, label: "International Master" },
    RatingBand { min: 2500, max: 2799, label: "Grandmaster" },
];

pub fn flavour_pool(flavour: EloFlavour) -> FlavourPool {
    match flavour {
        EloFlavour::Lichess => FlavourPool {
            min: 800,
            max: 2699,
            step: 1,
            seed: 1600,
            bands: &LICHESS_BANDS,
        },
        EloFlavour::Fide => FlavourPool {
            min: 1000,
            max: 2899,
            step: 1,
            seed: 1600,
            bands: &FIDE_BANDS,
        },
        EloFlavour::Fics => FlavourPool {
            min: 900,
            max: 2799,
            step: 1,
            seed: 1200,
            bands: &FICS_BANDS,
        },
    }
}

pub fn flavour_label(flavour: EloFlavour) -> &'static str {
    flavour.label()
}

pub fn clamp_to_pool(elo: f64, flavour: EloFlavour) -> i32 {
    let pool = flavour_pool(flavour);
    let value = if elo.is_finite() { elo } else { pool.seed as f64 };
    value
        .round()
        .clamp(pool.min as f64, pool.max as f64) as i32
}

pub fn flavour_band(flavour: EloFlavour, elo: i32) -> RatingBand {
    let pool = flavour_pool(flavour);
    let value = clamp_to_pool(elo as f64, flavour);
    pool.bands
        .iter()
        .copied()
        .find(|band| value >= band.min && value <= band.max)
        .unwrap_or(pool.bands[0])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EloRange {
    pub min: i32,
    pub max: i32,
}

pub type EloRanges = BTreeMap<EloFlavour, EloRange>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum EloRangeError {
    #[error("Elo range min must not exceed max")]
    InvalidRange,
}

impl EloRangeError {
    pub const fn translation_key(self) -> &'static str {
        "Trainer.Error.EloRangeMinMax"
    }
}

pub fn is_valid_range(range: EloRange) -> bool {
    range.min <= range.max
}

fn snap_to_step(value: f64, step: i32) -> f64 {
    if step <= 0 {
        return value.round();
    }
    (value / f64::from(step)).round() * f64::from(step)
}

pub fn clamp_range(range: EloRange, flavour: EloFlavour) -> Result<EloRange, EloRangeError> {
    if !is_valid_range(range) {
        return Err(EloRangeError::InvalidRange);
    }
    let pool = flavour_pool(flavour);
    let snap = |value: i32| -> i32 {
        snap_to_step(value as f64, pool.step)
            .round()
            .clamp(pool.min as f64, pool.max as f64) as i32
    };
    let min = snap(range.min);
    let max = snap(range.max);
    Ok(EloRange {
        min: min.min(max),
        max: min.max(max),
    })
}

pub fn default_range(flavour: EloFlavour) -> EloRange {
    let pool = flavour_pool(flavour);
    clamp_range(
        EloRange {
            min: pool.seed - 200,
            max: pool.seed + 200,
        },
        flavour,
    )
    .unwrap_or(EloRange {
        min: pool.seed,
        max: pool.seed,
    })
}

pub fn hundred_bands(flavour: EloFlavour) -> Vec<EloRange> {
    let pool = flavour_pool(flavour);
    let mut bands = Vec::new();
    let start = ((pool.min as f64) / 100.0).ceil() as i32 * 100;
    let mut cursor = start;
    while cursor + 99 <= pool.max {
        bands.push(EloRange {
            min: cursor,
            max: cursor + 99,
        });
        cursor += 100;
    }
    bands
}

pub fn opponent_bands(flavour: EloFlavour, rating: i32) -> Vec<EloRange> {
    let pool = flavour_pool(flavour);
    let level_min = ((pool.min as f64) / 100.0).ceil() as i32 * 100;
    let level_max = ((pool.max as f64) / 100.0).floor() as i32 * 100;
    let elo = rating;
    let (mut min_elo, mut max_elo) = if elo < level_min {
        (level_min, (elo + 400).max(level_min + 99))
    } else if elo > level_max {
        ((elo - 400).min(level_max), level_max + 99)
    } else {
        ((elo - 400).max(level_min), (elo + 400).min(level_max))
    };
    if min_elo > max_elo {
        std::mem::swap(&mut min_elo, &mut max_elo);
    }
    hundred_bands(flavour)
        .into_iter()
        .filter(|band| band.min >= min_elo && band.max <= max_elo)
        .collect()
}

pub fn default_ranges() -> EloRanges {
    let mut ranges = EloRanges::new();
    for flavour in EloFlavour::ALL {
        ranges.insert(flavour, default_range(flavour));
    }
    ranges
}

pub fn pick_target(range: EloRange, rng: &mut impl FnMut() -> f64) -> Result<i32, EloRangeError> {
    if !is_valid_range(range) {
        return Err(EloRangeError::InvalidRange);
    }
    let roll = rng();
    let t = if roll.is_finite() { roll.clamp(0.0, 1.0) } else { 0.0 };
    let value = (f64::from(range.min) + t * f64::from(range.max - range.min)).round();
    Ok((value as i32).clamp(range.min, range.max))
}

pub fn recommended_opponent_in_range(
    profile: &EloProfile,
    flavour: EloFlavour,
    range: EloRange,
) -> i32 {
    let clamped = clamp_range(range, flavour).unwrap_or_else(|_| default_range(flavour));
    recommended_opponent(profile, flavour).clamp(clamped.min, clamped.max)
}

pub fn format_range_label(range: EloRange, flavour: EloFlavour) -> String {
    format!(
        "{}-{} ({})",
        range.min,
        range.max,
        flavour_label(flavour)
    )
}

pub fn parse_elo_ranges(raw: &Value) -> EloRanges {
    let mut ranges = default_ranges();
    let Some(object) = raw.as_object() else {
        return ranges;
    };
    for flavour in EloFlavour::ALL {
        let Some(entry) = object.get(flavour.id()).and_then(Value::as_object) else {
            continue;
        };
        let (Some(min), Some(max)) = (
            entry.get("min").and_then(Value::as_f64),
            entry.get("max").and_then(Value::as_f64),
        ) else {
            continue;
        };
        if !min.is_finite() || !max.is_finite() {
            continue;
        }
        let range = EloRange {
            min: min.round() as i32,
            max: max.round() as i32,
        };
        if !is_valid_range(range) {
            continue;
        }
        if let Ok(clamped) = clamp_range(range, flavour) {
            ranges.insert(flavour, clamped);
        }
    }
    ranges
}

pub fn empty_elo_profile(seed: i32) -> EloProfile {
    let rating = seed.clamp(MIN_RATING, MAX_RATING);
    EloProfile {
        rating,
        games: 0,
        peak: rating,
        history: Vec::new(),
    }
}

pub fn empty_elo_flavours() -> EloFlavoursState {
    let mut profiles = BTreeMap::new();
    for flavour in EloFlavour::ALL {
        profiles.insert(
            flavour,
            empty_elo_profile(flavour_pool(flavour).seed),
        );
    }
    EloFlavoursState {
        version: ELO_FLAVOURS_VERSION,
        profiles,
    }
}

pub fn k_factor(rating: i32, opponent_elo: i32) -> i32 {
    if rating <= 1200 {
        40
    } else if rating <= 2100 {
        32
    } else if opponent_elo < 2400 {
        24
    } else {
        16
    }
}

pub fn expected_score(rating: f64, opponent_elo: f64) -> f64 {
    1.0 / (1.0 + 10.0_f64.powf((opponent_elo - rating) / 400.0))
}

pub fn result_from_score(score: f64) -> EloResult {
    if score >= 1.0 {
        EloResult::Win
    } else if score <= 0.0 {
        EloResult::Loss
    } else {
        EloResult::Draw
    }
}

pub fn rating_delta(profile: &EloProfile, opponent_elo: i32, score: f64) -> i32 {
    let clamped = score.clamp(0.0, 1.0);
    (f64::from(k_factor(profile.rating, opponent_elo))
        * (clamped - expected_score(profile.rating as f64, opponent_elo as f64)))
        .trunc() as i32
}

pub fn update_rating(
    profile: &EloProfile,
    opponent_elo: i32,
    score: f64,
    date: &str,
) -> EloProfile {
    let clamped = score.clamp(0.0, 1.0);
    let delta = rating_delta(profile, opponent_elo, clamped);
    let rating = (profile.rating + delta).clamp(MIN_RATING, MAX_RATING);
    let entry = EloHistoryEntry {
        date: date.to_owned(),
        rating,
        delta: rating - profile.rating,
        opponent_elo: opponent_elo,
        result: result_from_score(clamped),
    };
    let mut history = profile.history.clone();
    history.push(entry);
    if history.len() > HISTORY_LIMIT {
        let excess = history.len() - HISTORY_LIMIT;
        history.drain(..excess);
    }
    EloProfile {
        rating,
        games: profile.games.saturating_add(1),
        peak: profile.peak.max(rating),
        history,
    }
}

pub fn recommended_opponent(profile: &EloProfile, flavour: EloFlavour) -> i32 {
    let pool = flavour_pool(flavour);
    let rounded = snap_to_step(profile.rating as f64, pool.step);
    clamp_to_pool(rounded, flavour)
}

pub fn format_rating(rating: f64) -> String {
    format!("{}", rating.round() as i64)
}

pub fn format_delta(delta: f64) -> String {
    let value = delta.round() as i64;
    if value > 0 {
        format!("+{value}")
    } else {
        value.to_string()
    }
}

pub fn format_expected_score(score: f64) -> String {
    let clamped = score.clamp(0.0, 1.0);
    format!("{}%", (clamped * 100.0).round() as i64)
}

fn parse_history_entry(raw: &Value) -> Option<EloHistoryEntry> {
    let object = raw.as_object()?;
    let rating = object.get("rating").and_then(Value::as_f64).filter(|v| v.is_finite())?;
    let delta = object.get("delta").and_then(Value::as_f64).filter(|v| v.is_finite())?;
    let opponent_elo = object
        .get("opponentElo")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())?;
    let result = match object.get("result").and_then(Value::as_str) {
        Some("win") => EloResult::Win,
        Some("loss") => EloResult::Loss,
        _ => EloResult::Draw,
    };
    Some(EloHistoryEntry {
        date: object
            .get("date")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        rating: rating.round() as i32,
        delta: delta.round() as i32,
        opponent_elo: opponent_elo.round() as i32,
        result,
    })
}

fn parse_profile(raw: Option<&Value>, flavour: EloFlavour) -> EloProfile {
    let pool = flavour_pool(flavour);
    let Some(object) = raw.and_then(Value::as_object) else {
        return empty_elo_profile(pool.seed);
    };
    let finite = |key: &str, fallback: f64| {
        object
            .get(key)
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite())
            .unwrap_or(fallback)
    };
    let rating = finite("rating", pool.seed as f64)
        .round()
        .clamp(MIN_RATING as f64, MAX_RATING as f64) as i32;
    let games = finite("games", 0.0).max(0.0).floor().min(f64::from(u32::MAX)) as u32;
    let peak = rating.max(finite("peak", rating as f64).round() as i32);
    let mut history = Vec::new();
    if let Some(items) = object.get("history").and_then(Value::as_array) {
        for item in items {
            if let Some(entry) = parse_history_entry(item) {
                history.push(entry);
            }
        }
        if history.len() > HISTORY_LIMIT {
            let excess = history.len() - HISTORY_LIMIT;
            history.drain(..excess);
        }
    }
    EloProfile {
        rating,
        games,
        peak,
        history,
    }
}

pub fn parse_elo_flavours(raw: &Value) -> EloFlavoursState {
    let Some(object) = raw.as_object() else {
        return empty_elo_flavours();
    };
    if object
        .get("version")
        .and_then(Value::as_f64)
        .is_none_or(|version| version != f64::from(ELO_FLAVOURS_VERSION))
    {
        return empty_elo_flavours();
    }
    let Some(profiles_raw) = object.get("profiles").and_then(Value::as_object) else {
        return empty_elo_flavours();
    };
    let mut profiles = BTreeMap::new();
    for flavour in EloFlavour::ALL {
        profiles.insert(
            flavour,
            parse_profile(profiles_raw.get(flavour.id()), flavour),
        );
    }
    EloFlavoursState {
        version: ELO_FLAVOURS_VERSION,
        profiles,
    }
}

pub fn load_elo_flavours(json: &str) -> EloFlavoursState {
    serde_json::from_str::<Value>(json)
        .map(|raw| parse_elo_flavours(&raw))
        .unwrap_or_else(|_| empty_elo_flavours())
}

pub fn save_elo_flavours(state: &EloFlavoursState) -> String {
    serde_json::to_string(state).unwrap_or_else(|_| "{}".to_owned())
}

pub fn reset_elo_flavours() -> EloFlavoursState {
    empty_elo_flavours()
}

pub trait EloEngine {
    fn is_local(&self) -> bool;
    fn supports_variant(&self, variant: Option<&str>) -> bool;
    fn is_loaded(&self) -> bool;
}

pub fn elo_opponent_engines<'a, T: EloEngine>(
    engines: &'a [T],
    variant: Option<&str>,
) -> Vec<&'a T> {
    let mut out: Vec<&T> = engines
        .iter()
        .filter(|engine| engine.is_local() && engine.supports_variant(variant))
        .collect();
    out.sort_by(|a, b| b.is_loaded().cmp(&a.is_loaded()));
    out
}

/// Time-control presets shown by the rated-game setup dialog.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RatedTimePreset {
    pub label: &'static str,
    pub minutes: f64,
    pub inc: f64,
}

pub const TIME_PRESETS: [RatedTimePreset; 4] = [
    RatedTimePreset { label: "3 + 0", minutes: 3.0, inc: 0.0 },
    RatedTimePreset { label: "5 + 0", minutes: 5.0, inc: 0.0 },
    RatedTimePreset { label: "10 + 0", minutes: 10.0, inc: 0.0 },
    RatedTimePreset { label: "15 + 10", minutes: 15.0, inc: 10.0 },
];

pub const WEAKENING_OPTIONS: [&str; 3] = ["uci_limitstrength", "uci_elo", "skill level"];
pub const RESISTANCE_BAR_RANGE_CP: f64 = 400.0;

/// Sanitizes the rated setup time control exactly like `confirmSetup`.
pub fn sanitize_rated_time(minutes: f64, increment_sec: f64) -> (f64, f64) {
    let minutes = if minutes == 0.0 || !minutes.is_finite() {
        5.0
    } else {
        minutes.clamp(0.5, 180.0)
    };
    let inc = if increment_sec == 0.0 || !increment_sec.is_finite() {
        0.0
    } else {
        increment_sec.floor().clamp(0.0, 120.0)
    };
    (minutes, inc)
}

pub fn rated_time_preset(minutes: f64, inc: f64) -> RatedTimePreset {
    let minutes = if minutes == 0.0 { 5.0 } else { minutes };
    let label = if minutes.fract() == 0.0 && inc.fract() == 0.0 {
        format!("{} + {}", minutes as i64, inc as i64)
    } else {
        format!("{} + {}", minutes, inc)
    };
    RatedTimePreset {
        label: Box::leak(label.into_boxed_str()),
        minutes,
        inc,
    }
}

pub fn format_rated_clock(ms: i64) -> String {
    let safe = (ms.max(0) as f64 / 1000.0).floor() as i64;
    format!("{}:{:02}", safe / 60, safe % 60)
}

pub fn resistance_bar_percent(cp: f64) -> f64 {
    let clamped = cp.clamp(-RESISTANCE_BAR_RANGE_CP, RESISTANCE_BAR_RANGE_CP);
    ((clamped + RESISTANCE_BAR_RANGE_CP) / (2.0 * RESISTANCE_BAR_RANGE_CP)) * 100.0
}

pub fn build_max_strength_options(
    settings: &[crate::training_levels::EngineSetting],
) -> Vec<crate::training_levels::EngineSetting> {
    let mut base: Vec<crate::training_levels::EngineSetting> = settings
        .iter()
        .filter(|option| {
            let name = option.name.trim().to_lowercase();
            !WEAKENING_OPTIONS.contains(&name.as_str())
        })
        .cloned()
        .collect();
    base.push(crate::training_levels::EngineSetting {
        name: "UCI_LimitStrength".to_owned(),
        value: "false".to_owned(),
    });
    base
}

/// Updates one bound of a range, ordering it before clamping like the UI.
pub fn set_range_bound(
    range: EloRange,
    bound_min: bool,
    value: f64,
    flavour: EloFlavour,
) -> EloRange {
    let pool = flavour_pool(flavour);
    let raw = if value.is_finite() { value } else { pool.seed as f64 };
    let next = if bound_min {
        EloRange {
            min: raw.min(f64::from(range.max)).round() as i32,
            max: range.max,
        }
    } else {
        EloRange {
            min: range.min,
            max: raw.max(f64::from(range.min)).round() as i32,
        }
    };
    clamp_range(next, flavour).unwrap_or_else(|_| default_range(flavour))
}

/// Opponent bands, optionally limited to bands that have a recorded game file.
pub fn available_opponent_bands(
    flavour: EloFlavour,
    rating: i32,
    game_index: Option<&[EloGameIndexEntry]>,
    source_is_game: bool,
) -> Vec<EloRange> {
    opponent_bands(flavour, rating)
        .into_iter()
        .filter(|band| {
            !source_is_game
                || game_index.is_none_or(|entries| {
                    entries
                        .iter()
                        .any(|entry| i64::from(entry.level) == i64::from(elo_band_level(band.min)))
                })
        })
        .collect()
}

// ------------------------------------------------------------------ eloGames.ts

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EloGameFlavour {
    Fide,
    Fics,
    Lichess,
}

impl EloGameFlavour {
    pub const fn id(self) -> &'static str {
        match self {
            EloGameFlavour::Fide => "fide",
            EloGameFlavour::Fics => "fics",
            EloGameFlavour::Lichess => "lichess",
        }
    }
}

pub fn elo_game_flavour(flavour: &str) -> Option<EloGameFlavour> {
    match flavour {
        "fide" => Some(EloGameFlavour::Fide),
        "fics" => Some(EloGameFlavour::Fics),
        "lichess" => Some(EloGameFlavour::Lichess),
        _ => None,
    }
}

pub fn elo_band_level(min_elo: i32) -> i32 {
    (f64::from(min_elo) / 100.0).floor() as i32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EloGameSide {
    White,
    Black,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EloGameRecord {
    pub moves: Vec<String>,
    pub white: String,
    pub black: String,
    pub white_elo: Option<i32>,
    pub black_elo: Option<i32>,
    pub result: String,
    pub opening: String,
    pub side: EloGameSide,
    #[serde(default)]
    pub fen: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EloGameIndexEntry {
    pub level: u32,
    pub count: u32,
}

fn is_uci_move(token: &str) -> bool {
    let bytes = token.as_bytes();
    if bytes.len() != 4 && bytes.len() != 5 {
        return false;
    }
    (b'a'..=b'h').contains(&bytes[0])
        && (b'1'..=b'8').contains(&bytes[1])
        && (b'a'..=b'h').contains(&bytes[2])
        && (b'1'..=b'8').contains(&bytes[3])
        && (bytes.len() == 4 || matches!(bytes[4], b'q' | b'r' | b'b' | b'n'))
}

fn parse_elo_game_record(raw: &Value) -> Option<EloGameRecord> {
    let object = raw.as_object()?;
    let m = object.get("m").and_then(Value::as_str)?;
    let moves: Vec<String> = m.trim().split_whitespace().map(str::to_owned).collect();
    if moves.is_empty() || !moves.iter().all(|mv| is_uci_move(mv)) {
        return None;
    }
    let side = match object.get("s").and_then(Value::as_str) {
        Some("white") => EloGameSide::White,
        Some("black") => EloGameSide::Black,
        _ => return None,
    };
    let fen = object
        .get("f")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|fen| !fen.is_empty())
        .map(str::to_owned);
    let optional_elo = |key: &str| {
        object
            .get(key)
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite())
            .map(|value| value.round() as i32)
    };
    Some(EloGameRecord {
        moves,
        white: object.get("w").and_then(Value::as_str).unwrap_or("").to_owned(),
        black: object.get("b").and_then(Value::as_str).unwrap_or("").to_owned(),
        white_elo: optional_elo("we"),
        black_elo: optional_elo("be"),
        result: object.get("r").and_then(Value::as_str).unwrap_or("*").to_owned(),
        opening: object.get("o").and_then(Value::as_str).unwrap_or("").to_owned(),
        side,
        fen,
    })
}

pub fn load_elo_game_records_from_json(text: &str) -> Vec<EloGameRecord> {
    serde_json::from_str::<Value>(text)
        .map(|raw| parse_elo_game_records(&raw))
        .unwrap_or_default()
}

pub fn parse_elo_game_records(raw: &Value) -> Vec<EloGameRecord> {
    let Some(items) = raw.as_array() else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(parse_elo_game_record)
        .collect()
}

pub fn load_elo_game_index_from_json(text: &str) -> Vec<EloGameIndexEntry> {
    serde_json::from_str::<Value>(text)
        .map(|raw| parse_elo_game_index(&raw))
        .unwrap_or_default()
}

pub fn parse_elo_game_index(raw: &Value) -> Vec<EloGameIndexEntry> {
    let Some(object) = raw.as_object() else {
        return Vec::new();
    };
    let Some(levels) = object.get("levels").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for entry in levels {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let (Some(level), Some(count)) = (
            obj.get("level").and_then(Value::as_f64),
            obj.get("count").and_then(Value::as_f64),
        ) else {
            continue;
        };
        if !level.is_finite() || !count.is_finite() || count <= 0.0 {
            continue;
        }
        entries.push(EloGameIndexEntry {
            level: level.floor().max(0.0) as u32,
            count: count.floor().min(f64::from(u32::MAX)) as u32,
        });
    }
    entries.sort_by_key(|entry| entry.level);
    entries
}

pub fn load_elo_game_index_with(
    flavour: EloGameFlavour,
    mut read_json: impl FnMut(&str) -> Option<String>,
) -> Vec<EloGameIndexEntry> {
    read_json(&format!("{ELO_GAMES_ROOT}/{}/index.json", flavour.id()))
        .map(|text| load_elo_game_index_from_json(&text))
        .unwrap_or_default()
}

pub fn load_elo_games_with(
    flavour: EloGameFlavour,
    level: i32,
    mut read_json: impl FnMut(&str) -> Option<String>,
) -> Vec<EloGameRecord> {
    read_json(&format!("{ELO_GAMES_ROOT}/{}/{level}.json", flavour.id()))
        .map(|text| load_elo_game_records_from_json(&text))
        .unwrap_or_default()
}

pub fn opponent_elo_for(record: &EloGameRecord, player_side: EloGameSide) -> Option<i32> {
    match player_side {
        EloGameSide::White => record.black_elo,
        EloGameSide::Black => record.white_elo,
    }
}

fn start_turn(fen: Option<&str>) -> EloGameSide {
    match fen.and_then(|fen| fen.split_whitespace().nth(1)) {
        Some("b") => EloGameSide::Black,
        _ => EloGameSide::White,
    }
}

pub fn opponent_moves_for(record: &EloGameRecord, player_side: EloGameSide) -> Vec<String> {
    let opponent_side = match player_side {
        EloGameSide::White => EloGameSide::Black,
        EloGameSide::Black => EloGameSide::White,
    };
    let first = start_turn(record.fen.as_deref());
    record
        .moves
        .iter()
        .enumerate()
        .filter(|(ply, _)| {
            let side = if ply % 2 == 0 {
                first
            } else {
                match first {
                    EloGameSide::White => EloGameSide::Black,
                    EloGameSide::Black => EloGameSide::White,
                }
            };
            side == opponent_side
        })
        .map(|(_, mv)| mv.clone())
        .collect()
}

pub fn elo_game_fen(record: &EloGameRecord) -> String {
    record.fen.clone().unwrap_or_else(|| {
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".to_owned()
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RatedReplay {
    pub moves: Vec<String>,
    pub side: EloGameSide,
    pub result: String,
    pub index: usize,
}

impl RatedReplay {
    pub fn new(record: &EloGameRecord, player_side: EloGameSide) -> Self {
        Self {
            moves: opponent_moves_for(record, player_side),
            side: player_side,
            result: record.result.clone(),
            index: 0,
        }
    }

    /// Next recorded opponent move, advancing the cursor.
    pub fn next_move(&mut self) -> Option<String> {
        let mv = self.moves.get(self.index).cloned()?;
        self.index += 1;
        Some(mv)
    }

    pub fn winner(&self) -> Option<EloGameSide> {
        match self.result.as_str() {
            "1-0" => Some(EloGameSide::White),
            "0-1" => Some(EloGameSide::Black),
            _ => None,
        }
    }
}

/// Rating game score (1 / 0.5 / 0) for the player from the winner side.
pub fn rated_score(winner: Option<EloGameSide>, player_side: EloGameSide) -> f64 {
    match winner {
        Some(winner) if winner == player_side => 1.0,
        Some(_) => 0.0,
        None => 0.5,
    }
}

/// Side that wins when the player to move flags.
pub fn timeout_winner(side_to_move: EloGameSide) -> EloGameSide {
    match side_to_move {
        EloGameSide::White => EloGameSide::Black,
        EloGameSide::Black => EloGameSide::White,
    }
}

pub fn pick_elo_game<'a>(
    games: &'a [EloGameRecord],
    player_side: EloGameSide,
    rng: &mut impl FnMut() -> f64,
) -> Option<&'a EloGameRecord> {
    if games.is_empty() {
        return None;
    }
    let same_side: Vec<&EloGameRecord> =
        games.iter().filter(|game| game.side == player_side).collect();
    let pool: Vec<&EloGameRecord> = if same_side.is_empty() {
        games.iter().collect()
    } else {
        same_side
    };
    let roll = rng();
    let roll = if roll.is_finite() { roll.clamp(0.0, 1.0) } else { 0.0 };
    let index = ((roll * pool.len() as f64).floor() as usize)
        .min(pool.len() - 1);
    pool.get(index).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn elo_rating_updates_and_history_cap() {
        let profile = empty_elo_profile(1200);
        let win = update_rating(&profile, 1200, 1.0, "2026-01-01T00:00:00.000Z");
        assert_eq!(win.rating, 1220);
        assert_eq!(win.games, 1);
        assert_eq!(win.history[0].delta, 20);
        assert_eq!(win.history[0].result, EloResult::Win);
        let loss = update_rating(&profile, 1200, 0.0, "date");
        assert_eq!(loss.rating, 1180);
        assert_eq!(loss.history[0].result, EloResult::Loss);
        let draw = update_rating(&profile, 1200, 0.5, "date");
        assert_eq!(draw.rating, 1200);
        assert_eq!(draw.history[0].result, EloResult::Draw);
        assert!(update_rating(&profile, 1600, 0.5, "date").rating > profile.rating);
        let mut latest = profile.clone();
        for i in 0..HISTORY_LIMIT + 5 {
            latest = update_rating(&latest, 1200, if i % 2 == 0 { 1.0 } else { 0.0 }, "date");
        }
        assert_eq!(latest.games, (HISTORY_LIMIT + 5) as u32);
        assert_eq!(latest.history.len(), HISTORY_LIMIT);
        assert_eq!(k_factor(1200, 1500), 40);
        assert_eq!(k_factor(1201, 1500), 32);
        assert_eq!(k_factor(2100, 1500), 32);
        assert_eq!(k_factor(2101, 2399), 24);
        assert_eq!(k_factor(2101, 2400), 16);
        assert!(expected_score(1200.0, 1600.0) < expected_score(1200.0, 800.0));
    }

    #[test]
    fn pools_ranges_bands_and_targets() {
        let pool = flavour_pool(EloFlavour::Lichess);
        assert_eq!(clamp_to_pool(-500.0, EloFlavour::Lichess), pool.min);
        assert_eq!(clamp_to_pool(9999.0, EloFlavour::Lichess), pool.max);
        assert_eq!(clamp_range(EloRange { min: 1002, max: 1799 }, EloFlavour::Lichess).unwrap(), EloRange { min: 1002, max: 1799 });
        assert_eq!(clamp_range(EloRange { min: 3000, max: 3200 }, EloFlavour::Fide).unwrap(), EloRange { min: 2899, max: 2899 });
        assert!(clamp_range(EloRange { min: 1800, max: 1500 }, EloFlavour::Lichess).is_err());
        assert!(pick_target(EloRange { min: 1800, max: 1500 }, &mut || 0.0).is_err());
        let range = EloRange { min: 1500, max: 1800 };
        assert_eq!(pick_target(range, &mut || 0.0).unwrap(), 1500);
        assert_eq!(pick_target(range, &mut || 1.0).unwrap(), 1800);
        assert_eq!(recommended_opponent_in_range(&empty_elo_profile(1200), EloFlavour::Lichess, range), 1500);
        assert_eq!(recommended_opponent_in_range(&empty_elo_profile(2500), EloFlavour::Lichess, range), 1800);
        assert_eq!(recommended_opponent_in_range(&empty_elo_profile(1650), EloFlavour::Lichess, range), 1650);
        let bands = hundred_bands(EloFlavour::Lichess);
        assert_eq!(bands[0], EloRange { min: 800, max: 899 });
        assert!(bands.iter().all(|band| band.max - band.min == 99));
        let fide_bands = opponent_bands(EloFlavour::Fide, 1600);
        assert_eq!(fide_bands[0], EloRange { min: 1200, max: 1299 });
        assert_eq!(fide_bands.last().copied(), Some(EloRange { min: 1900, max: 1999 }));
        assert_eq!(opponent_bands(EloFlavour::Fide, 500), vec![EloRange { min: 1000, max: 1099 }]);
        assert_eq!(opponent_bands(EloFlavour::Fide, 2890).last().copied(), Some(EloRange { min: 2800, max: 2899 }));
        assert_eq!(format_rating(1499.6), "1500");
        assert_eq!(format_delta(12.0), "+12");
        assert_eq!(format_delta(-8.0), "-8");
        assert_eq!(format_delta(0.0), "0");
        assert_eq!(format_expected_score(0.5), "50%");
        assert_eq!(format_expected_score(2.0), "100%");
        assert_eq!(format_range_label(EloRange { min: 1400, max: 1800 }, EloFlavour::Lichess), "1400-1800 (Lichess)");
        assert_eq!(flavour_band(EloFlavour::Lichess, 1500).label, "Intermediate");
    }

    #[test]
    fn persisted_elo_flavours_and_ranges_validate() {
        let state = empty_elo_flavours();
        let saved = save_elo_flavours(&state);
        assert!(saved.contains("\"version\":1"));
        assert_eq!(load_elo_flavours(&saved), state);
        assert!(load_elo_flavours("not json").profiles.len() == 3);
        assert_eq!(parse_elo_flavours(&json!({"version": 0, "profiles": {}})), empty_elo_flavours());
        assert_eq!(parse_elo_flavours(&json!({"version": 1, "profiles": "nope"})), empty_elo_flavours());
        let parsed = parse_elo_flavours(&json!({
            "version": 1,
            "profiles": {
                "lichess": {"rating": "high", "games": -3, "peak": 900, "history": [{"rating": 1}]},
                "fide": {"rating": 1550, "games": 4, "peak": 1500, "history": []}
            }
        }));
        assert_eq!(parsed.profiles[&EloFlavour::Lichess].rating, flavour_pool(EloFlavour::Lichess).seed);
        assert_eq!(parsed.profiles[&EloFlavour::Lichess].games, 0);
        assert_eq!(parsed.profiles[&EloFlavour::Lichess].peak, 1600);
        assert!(parsed.profiles[&EloFlavour::Lichess].history.is_empty());
        assert_eq!(parsed.profiles[&EloFlavour::Fide].rating, 1550);
        assert_eq!(parsed.profiles[&EloFlavour::Fide].peak, 1550);

        let ranges = default_ranges();
        assert_eq!(ranges.len(), 3);
        let parsed_ranges = parse_elo_ranges(&json!({
            "fide": {"min": 2000, "max": 2200},
            "lichess": {"min": 1900, "max": 1700},
            "fics": {"min": "high", "max": 1500}
        }));
        assert_eq!(parsed_ranges[&EloFlavour::Fide], EloRange { min: 2000, max: 2200 });
        assert_eq!(parsed_ranges[&EloFlavour::Lichess], default_range(EloFlavour::Lichess));
        assert_eq!(parse_elo_ranges(&json!(null)), default_ranges());
    }

    #[derive(Clone)]
    struct Engine(bool, bool, bool);
    impl EloEngine for Engine {
        fn is_local(&self) -> bool { self.0 }
        fn supports_variant(&self, _variant: Option<&str>) -> bool { self.1 }
        fn is_loaded(&self) -> bool { self.2 }
    }

    #[test]
    fn elo_opponent_engine_filter_and_games() {
        let engines = vec![Engine(true, true, false), Engine(true, true, true), Engine(false, true, true), Engine(true, false, true)];
        let picked = elo_opponent_engines(&engines, None);
        assert_eq!(picked.len(), 2);
        assert!(picked[0].is_loaded());

        let sample = json!([
            {"m": "e2e4 e7e5 g1f3 b8c6 f1b5", "w": "White", "b": "Black", "we": 1510, "be": 1602, "r": "1-0", "o": "Ruy Lopez", "s": "white"},
            {"m": "bad", "s": "white"},
            {"m": "e2e4", "s": "nobody"}
        ]);
        let records = parse_elo_game_records(&sample);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].moves.len(), 5);
        assert_eq!(records[0].white_elo, Some(1510));
        assert_eq!(records[0].fen, None);
        assert_eq!(opponent_elo_for(&records[0], EloGameSide::White), Some(1602));
        assert_eq!(opponent_elo_for(&records[0], EloGameSide::Black), Some(1510));
        assert_eq!(opponent_moves_for(&records[0], EloGameSide::White), vec!["e7e5", "b8c6"]);
        assert_eq!(opponent_moves_for(&records[0], EloGameSide::Black), vec!["e2e4", "g1f3", "f1b5"]);
        assert_eq!(elo_band_level(1500), 15);
        assert_eq!(elo_band_level(1599), 15);
        assert_eq!(records[0].result, "1-0");
        assert_eq!(elo_game_flavour("fide"), Some(EloGameFlavour::Fide));
        assert_eq!(elo_game_flavour("chesscom"), None);

        let fen_record = parse_elo_game_records(&json!([{
            "m": "e1g1 e7e5 f1c4", "w": "A", "b": "B", "we": 1500, "be": 1500, "r": "*", "o": "",
            "s": "white", "f": "rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 0 2"
        }]))
        .remove(0);
        assert_eq!(opponent_moves_for(&fen_record, EloGameSide::White), vec!["e7e5"]);
        assert_eq!(opponent_moves_for(&fen_record, EloGameSide::Black), vec!["e1g1", "f1c4"]);

        let index = parse_elo_game_index(&json!({"levels": [
            {"level": 15, "count": 3},
            {"level": "x", "count": 3},
            {"level": 14, "count": 0},
            {"level": 13, "count": 2}
        ]}));
        assert_eq!(index, vec![
            EloGameIndexEntry { level: 13, count: 2 },
            EloGameIndexEntry { level: 15, count: 3 }
        ]);
        assert!(parse_elo_game_records(&json!("nope")).is_empty());
        let same = elo_game_fen(&records[0]);
        assert!(same.starts_with("rnbqkbnr"));
        assert_eq!(
            pick_elo_game(&records, EloGameSide::White, &mut || 0.0).map(|r| r.white.as_str()),
            Some("White")
        );
        assert_eq!(
            pick_elo_game(&records, EloGameSide::Black, &mut || 0.0).map(|r| r.white.as_str()),
            Some("White")
        );
    }
    #[test]
    fn rated_setup_helpers_and_game_json_loaders() {
        assert_eq!(elo_band_level(1500), 15);
        assert_eq!(elo_band_level(-1), -1);
        let (minutes, inc) = sanitize_rated_time(0.0, 0.0);
        assert_eq!((minutes, inc), (5.0, 0.0));
        assert_eq!(sanitize_rated_time(0.1, 200.9), (0.5, 120.0));
        assert_eq!(sanitize_rated_time(300.0, -2.0), (180.0, 0.0));
        let preset = rated_time_preset(3.0, 2.0);
        assert_eq!(preset.label, "3 + 2");
        assert_eq!(format_rated_clock(65_400), "1:05");
        assert_eq!(format_rated_clock(-5), "0:00");
        assert_eq!(resistance_bar_percent(0.0), 50.0);
        assert_eq!(resistance_bar_percent(900.0), 100.0);
        assert_eq!(resistance_bar_percent(-900.0), 0.0);
        let options = build_max_strength_options(&[
            crate::training_levels::EngineSetting { name: "Threads".into(), value: "1".into() },
            crate::training_levels::EngineSetting { name: "UCI_Elo".into(), value: "900".into() },
            crate::training_levels::EngineSetting { name: "Skill Level".into(), value: "1".into() },
        ]);
        assert_eq!(options.len(), 2);
        assert!(options.iter().any(|o| o.name == "Threads"));
        assert!(options.iter().any(|o| o.name == "UCI_LimitStrength" && o.value == "false"));
        let changed = set_range_bound(EloRange { min: 1500, max: 1800 }, true, 1900.0, EloFlavour::Lichess);
        assert_eq!(changed.max, 1800);
        assert!(changed.min <= changed.max);
        assert_eq!(
            available_opponent_bands(
                EloFlavour::Fide,
                1600,
                Some(&[EloGameIndexEntry { level: 13, count: 2 }]),
                true
            ),
            vec![EloRange { min: 1300, max: 1399 }]
        );
        assert_eq!(
            load_elo_game_records_from_json(
                r#"[{"m":"e2e4","w":"A","b":"B","we":1500,"be":1600,"r":"*","o":"","s":"white"}]"#
            )
            .len(),
            1
        );
        assert_eq!(
            load_elo_game_index_from_json(r#"{"levels":[{"level":15,"count":3}]}"#),
            vec![EloGameIndexEntry { level: 15, count: 3 }]
        );
    }

    #[test]
    fn callback_game_loaders_use_flavour_paths() {
        let index = load_elo_game_index_with(EloGameFlavour::Fide, |path| {
            assert_eq!(path, "/training/elo/fide/index.json");
            Some(r#"{"levels":[{"level":15,"count":2}]}"#.to_owned())
        });
        assert_eq!(index, vec![EloGameIndexEntry { level: 15, count: 2 }]);
        let games = load_elo_games_with(EloGameFlavour::Lichess, 15, |path| {
            assert_eq!(path, "/training/elo/lichess/15.json");
            Some(r#"[{"m":"e2e4","w":"A","b":"B","we":1500,"be":1600,"r":"*","o":"","s":"white"}]"#.to_owned())
        });
        assert_eq!(games.len(), 1);
        assert!(load_elo_games_with(EloGameFlavour::Fics, 15, |_| None).is_empty());
    }

}
