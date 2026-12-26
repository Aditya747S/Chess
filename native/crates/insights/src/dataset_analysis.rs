//! Dataset batch-analysis domain ported from v0.3.3
//! `src/utils/datasetAnalysis.ts` and `src/utils/variants.ts` (variant keys).

use std::collections::{BTreeMap, HashMap};

use chess_core::{Color, GameTree, Variant};
use coach::model::{EngineLine, EngineOption};
use coach::score::{
    format_score, get_annotation, get_win_chance, move_accuracy, ScoreValue,
};
use db::NormalizedGame;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::lucas_analysis::{
    AnalysisIndices, analysis_indices, classify_gap, cp_to_wdl, elo_factor, eval_info, evaluate_dif,
    move_elo,
};

pub const DATASET_PAGE_SIZE: usize = 500;

// ------------------------------------------------------------------ errors

#[derive(Debug, Error)]
pub enum DatasetError {
    #[error(transparent)]
    Pgn(#[from] chess_core::PgnError),
    #[error(transparent)]
    Core(#[from] chess_core::CoreError),
    #[error("invalid elo range min must not exceed max")]
    InvalidRange,
    #[error("tournament needs at least two engines")]
    TournamentTooSmall,
    #[error("tournament has no game rule")]
    NoGameRule,
    #[error("tournament has no playable pairings")]
    NoPairings,
    #[error("tournament pairing must use two different selected engines")]
    InvalidPairing,
    #[error("cannot apply tournament handicap: {piece} is missing from its starting rank")]
    MissingHandicapPiece { piece: char },
    #[error("analysis cancelled")]
    Cancelled,
    #[error("tournament pairing is missing while advancing the run")]
    MissingPairing,
}

impl DatasetError {
    pub fn translation_key(&self) -> Option<&'static str> {
        match self {
            Self::Pgn(_) | Self::Core(_) => None,
            Self::InvalidRange => Some("Insights.Dataset.Error.InvalidRange"),
            Self::TournamentTooSmall => Some("Insights.Dataset.Error.TournamentTooSmall"),
            Self::NoGameRule => Some("Insights.Dataset.Error.NoGameRule"),
            Self::NoPairings => Some("Insights.Dataset.Error.NoPairings"),
            Self::InvalidPairing => Some("Insights.Dataset.Error.InvalidPairing"),
            Self::MissingHandicapPiece { .. } => {
                Some("Insights.Dataset.Error.MissingHandicapPiece")
            }
            Self::Cancelled => Some("Insights.Dataset.Error.Cancelled"),
            Self::MissingPairing => Some("Insights.Dataset.Error.MissingPairing"),
        }
    }
}

// ------------------------------------------------------------------ speed

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GameSpeed {
    Bullet,
    Blitz,
    Rapid,
    Classical,
    Correspondence,
    Unknown,
}

impl GameSpeed {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bullet => "bullet",
            Self::Blitz => "blitz",
            Self::Rapid => "rapid",
            Self::Classical => "classical",
            Self::Correspondence => "correspondence",
            Self::Unknown => "unknown",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "bullet" => Self::Bullet,
            "blitz" => Self::Blitz,
            "rapid" => Self::Rapid,
            "classical" => Self::Classical,
            "correspondence" => Self::Correspondence,
            "unknown" => Self::Unknown,
            _ => return None,
        })
    }
}

impl std::fmt::Display for GameSpeed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

pub const GAME_SPEEDS: &[GameSpeed] = &[
    GameSpeed::Bullet,
    GameSpeed::Blitz,
    GameSpeed::Rapid,
    GameSpeed::Classical,
    GameSpeed::Correspondence,
];

pub const GAME_SPEED_KEYS: &[(&str, &str)] = &[
    ("bullet", "TimeControl.Bullet"),
    ("blitz", "TimeControl.Blitz"),
    ("rapid", "TimeControl.Rapid"),
    ("classical", "TimeControl.Classical"),
    ("correspondence", "TimeControl.Correspondence"),
    ("unknown", "Common.Unknown"),
];

pub fn game_speed_key(speed: GameSpeed) -> &'static str {
    GAME_SPEED_KEYS
        .iter()
        .find(|(key, _)| *key == speed.as_str())
        .map(|(_, key)| *key)
        .unwrap_or("Common.Unknown")
}

pub fn game_variant_name(game: &NormalizedGame) -> String {
    game.other
        .as_ref()
        .and_then(|other| other.get("Variant").or_else(|| other.get("variant")))
        .cloned()
        .unwrap_or_else(|| "Standard".to_string())
}

/// `variantKey` from `src/utils/variants.ts`.
pub fn variant_key(name: Option<&str>) -> &'static str {
    let normalized: String = name
        .unwrap_or("")
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
        .collect();
    match normalized.as_str() {
        "chess960" => "chess960",
        "antichess" | "giveaway" | "giveawaychess" | "giveaway(antichess)" | "suicide" => {
            "antichess"
        }
        "atomic" => "atomic",
        "crazyhouse" => "crazyhouse",
        "horde" => "horde",
        "kingofthehill" => "kingOfTheHill",
        "racingkings" => "racingKings",
        "threecheck" | "3check" => "threeCheck",
        _ => "standard",
    }
}

pub fn variant_from_label(name: Option<&str>) -> Variant {
    let key = variant_key(name);
    match key {
        "chess960" => Variant::Chess960,
        "antichess" => Variant::Antichess,
        "atomic" => Variant::Atomic,
        "crazyhouse" => Variant::Crazyhouse,
        "horde" => Variant::Horde,
        "kingOfTheHill" => Variant::KingOfTheHill,
        "racingKings" => Variant::RacingKings,
        "threeCheck" => Variant::ThreeCheck,
        _ => Variant::Standard,
    }
}

pub fn speed_from_text(text: &str) -> Option<GameSpeed> {
    if text.contains("correspondence") {
        Some(GameSpeed::Correspondence)
    } else if text.contains("bullet") {
        Some(GameSpeed::Bullet)
    } else if text.contains("blitz") {
        Some(GameSpeed::Blitz)
    } else if text.contains("rapid") {
        Some(GameSpeed::Rapid)
    } else if text.contains("classical") {
        Some(GameSpeed::Classical)
    } else {
        None
    }
}

pub fn speed_from_seconds(base_seconds: f64, increment_seconds: f64) -> GameSpeed {
    let estimated = base_seconds.max(0.0) + increment_seconds.max(0.0) * 40.0;
    if estimated < 180.0 {
        GameSpeed::Bullet
    } else if estimated < 480.0 {
        GameSpeed::Blitz
    } else if estimated < 1500.0 {
        GameSpeed::Rapid
    } else {
        GameSpeed::Classical
    }
}

pub fn game_speed(game: &NormalizedGame) -> GameSpeed {
    let event = game.event.to_lowercase();
    if let Some(speed) = speed_from_text(&event) {
        return speed;
    }
    let tc = game
        .time_control
        .clone()
        .or_else(|| {
            game.other
                .as_ref()
                .and_then(|other| other.get("TimeControl").cloned())
        })
        .unwrap_or_default();
    let tc = tc.trim();
    if !tc.is_empty() && tc != "-" {
        let last = tc.split(':').last().unwrap_or(tc);
        let mut parts = last.split('+');
        let base: f64 = parts
            .next()
            .and_then(|part| part.trim().parse().ok())
            .unwrap_or(0.0);
        let increment: f64 = parts
            .next()
            .and_then(|part| part.trim().parse().ok())
            .unwrap_or(0.0);
        if base.is_finite() && base > 0.0 {
            return speed_from_seconds(base, if increment.is_finite() { increment } else { 0.0 });
        }
    }
    GameSpeed::Unknown
}

// ------------------------------------------------------------- filters

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VariantFilter {
    #[default]
    All,
    Standard,
    Variants,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetFilters {
    pub variants: VariantFilter,
    pub speeds: Vec<GameSpeed>,
}

pub const DEFAULT_DATASET_FILTERS: DatasetFilters = DatasetFilters {
    variants: VariantFilter::All,
    speeds: Vec::new(),
};

pub fn matches_bucket_key(key: &str, filters: &DatasetFilters) -> bool {
    let mut parts = key.split('|');
    let variant = parts.next().unwrap_or("");
    let speed = parts.next().unwrap_or("");
    if filters.variants == VariantFilter::Standard && variant != "standard" {
        return false;
    }
    if filters.variants == VariantFilter::Variants && variant == "standard" {
        return false;
    }
    if !filters.speeds.is_empty() {
        let speed = GameSpeed::parse(speed);
        if !speed.is_some_and(|speed| filters.speeds.contains(&speed)) {
            return false;
        }
    }
    true
}

pub fn matches_dataset_filters(game: &NormalizedGame, filters: &DatasetFilters) -> bool {
    let variant = variant_key(Some(&game_variant_name(game)));
    if filters.variants == VariantFilter::Standard && variant != "standard" {
        return false;
    }
    if filters.variants == VariantFilter::Variants && variant == "standard" {
        return false;
    }
    if !filters.speeds.is_empty() && !filters.speeds.contains(&game_speed(game)) {
        return false;
    }
    true
}

pub fn dataset_bucket_key(game: &NormalizedGame) -> String {
    format!(
        "{}|{}",
        variant_key(Some(&game_variant_name(game))),
        game_speed(game).as_str()
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetBucket {
    pub games: u64,
    pub analyzed: u64,
    pub plies: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetSummary {
    pub total_games: u64,
    pub already_analyzed: u64,
    pub avg_plies: u64,
}

fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

pub fn summarize_dataset_buckets(
    buckets: &HashMap<String, DatasetBucket>,
    filters: &DatasetFilters,
) -> DatasetSummary {
    let mut total_games = 0u64;
    let mut already_analyzed = 0u64;
    let mut total_plies = 0u64;
    for (key, bucket) in buckets {
        if !matches_bucket_key(key, filters) {
            continue;
        }
        total_games += bucket.games;
        already_analyzed += bucket.analyzed;
        total_plies += bucket.plies;
    }
    DatasetSummary {
        total_games,
        already_analyzed,
        avg_plies: if total_games > 0 {
            (js_round(total_plies as f64 / total_games as f64) as u64).max(10)
        } else {
            70
        },
    }
}

pub fn dataset_buckets_include_variants(
    buckets: &HashMap<String, DatasetBucket>,
    filters: &DatasetFilters,
) -> bool {
    buckets.keys().any(|key| {
        let variant = key.split('|').next().unwrap_or("");
        variant != "standard" && matches_bucket_key(key, filters)
    })
}

// ----------------------------------------------------------- streaming

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetStreamOptions {
    /// Inclusive date bounds in the database's `YYYY.MM.DD` format.
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub last_n: Option<u32>,
}

impl Default for DatasetStreamOptions {
    fn default() -> Self {
        Self {
            start_date: None,
            end_date: None,
            last_n: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DatasetSort {
    Id,
    Date,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DatasetSortDirection {
    Asc,
    Desc,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetPageRequest {
    pub page: u32,
    pub page_size: u32,
    pub skip_count: bool,
    pub sort: DatasetSort,
    pub direction: DatasetSortDirection,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
}

pub fn dataset_page_request(options: &DatasetStreamOptions, page: u32) -> DatasetPageRequest {
    let last_n = options.last_n.filter(|value| *value > 0);
    let non_empty = |value: &Option<String>| {
        value
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    DatasetPageRequest {
        page,
        page_size: DATASET_PAGE_SIZE as u32,
        skip_count: page > 1,
        sort: if last_n.is_some() {
            DatasetSort::Date
        } else {
            DatasetSort::Id
        },
        direction: if last_n.is_some() {
            DatasetSortDirection::Desc
        } else {
            DatasetSortDirection::Asc
        },
        start_date: non_empty(&options.start_date),
        end_date: non_empty(&options.end_date),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetStreamStats {
    pub pages: u32,
    pub seen: u32,
    pub yielded: u32,
}

/// Streams a database page by page so huge datasets never sit in memory.
/// `load_page` returns at most `DATASET_PAGE_SIZE` games for one request; the
/// callback receives borrowed games from the current page and may stop early
/// by returning an error (e.g. cancellation).
pub fn stream_dataset_games<L, G, E>(
    options: &DatasetStreamOptions,
    filter: Option<&dyn Fn(&NormalizedGame) -> bool>,
    mut load_page: L,
    mut on_game: G,
) -> Result<DatasetStreamStats, E>
where
    L: FnMut(&DatasetPageRequest) -> Result<Vec<NormalizedGame>, E>,
    G: FnMut(&NormalizedGame) -> Result<(), E>,
{
    let last_n = options.last_n.filter(|value| *value > 0);
    let mut page: u32 = 1;
    let mut seen = 0u32;
    let mut yielded = 0u32;
    let mut pages = 0u32;
    loop {
        let request = dataset_page_request(options, page);
        let data = load_page(&request)?;
        pages = pages.saturating_add(1);
        if data.is_empty() {
            break;
        }
        for game in &data {
            if last_n.is_some_and(|limit| seen >= limit) {
                return Ok(DatasetStreamStats { pages, seen, yielded });
            }
            seen += 1;
            if filter.is_none_or(|predicate| predicate(game)) {
                on_game(game)?;
                yielded += 1;
            }
        }
        if data.len() < DATASET_PAGE_SIZE {
            break;
        }
        page = page.saturating_add(1);
    }
    Ok(DatasetStreamStats { pages, seen, yielded })
}

// ---------------------------------------------------------- resources

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResourceSource {
    Tauri,
    Native,
    Browser,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemResources {
    pub cpu_cores: u32,
    pub total_ram_mb: u64,
    pub usable_ram_mb: u64,
    pub source: ResourceSource,
}

impl SystemResources {
    /// Platform discovery. CPU count is native; RAM uses `/proc/meminfo` on
    /// Linux and falls back to the v0.3.3 browser default of 8 GB elsewhere.
    pub fn detect() -> Self {
        let cpu_cores = std::thread::available_parallelism()
            .map(|value| value.get() as u32)
            .unwrap_or(4)
            .max(1);
        let total_ram_mb = linux_total_ram_mb().unwrap_or(8192);
        let usable_ram_mb = (total_ram_mb * 4 / 5).max(512);
        Self {
            cpu_cores,
            total_ram_mb,
            usable_ram_mb,
            source: ResourceSource::Native,
        }
    }
}

fn linux_total_ram_mb() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let text = std::fs::read_to_string("/proc/meminfo").ok()?;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("MemTotal:") {
                let kib = rest
                    .split_whitespace()
                    .next()
                    .and_then(|value| value.parse::<u64>().ok())?;
                return Some(kib / 1024);
            }
        }
        None
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeasibilityResult {
    pub ok: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub total_cores_requested: u32,
    pub total_ram_requested_mb: u64,
    pub cpu_utilization_pct: i64,
    pub ram_utilization_pct: i64,
}

pub fn format_ram(mb: f64) -> String {
    if mb >= 1024.0 {
        let gb = mb / 1024.0;
        if gb.fract() == 0.0 {
            format!("{} GB", gb as i64)
        } else {
            format!("{gb:.1} GB")
        }
    } else {
        format!("{} MB", js_round(mb) as i64)
    }
}

pub fn format_duration(total_seconds: f64) -> String {
    if !total_seconds.is_finite() || total_seconds <= 0.0 {
        return "0s".to_string();
    }
    let rounded = total_seconds.ceil() as u64;
    let days = rounded / 86_400;
    let hours = (rounded % 86_400) / 3600;
    let minutes = (rounded % 3600) / 60;
    let seconds = rounded % 60;
    if days > 0 {
        if hours > 0 {
            format!("{days}d {hours}h")
        } else {
            format!("{days}d")
        }
    } else if hours > 0 {
        if minutes > 0 {
            format!("{hours}h {minutes}m")
        } else {
            format!("{hours}h")
        }
    } else if minutes > 0 {
        if seconds > 0 {
            format!("{minutes}m {seconds}s")
        } else {
            format!("{minutes}m")
        }
    } else {
        format!("{seconds}s")
    }
}

/// Validates the numeric resource request exactly like
/// `validateAnalysisResources` in `datasetAnalysis.ts`.
pub fn validate_analysis_resources(
    cores_per_analysis: f64,
    ram_per_analysis_mb: f64,
    parallel_analyses: f64,
    resources: &SystemResources,
) -> FeasibilityResult {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let cores = cores_per_analysis.floor();
    let ram = ram_per_analysis_mb.floor();
    let parallel = parallel_analyses.floor();

    if !cores.is_finite() || cores < 1.0 {
        errors.push("Cores per analysis must be at least 1.".to_string());
    }
    if !parallel.is_finite() || parallel < 1.0 {
        errors.push("Parallel analyses must be at least 1.".to_string());
    }
    if !ram.is_finite() || ram < 16.0 {
        errors.push("RAM (Hash) per analysis must be at least 16 MB.".to_string());
    }
    if ram > 65536.0 {
        errors.push("RAM per analysis cannot exceed 65,536 MB (64 GB).".to_string());
    }
    let safe_cores = if cores.is_finite() { cores.max(0.0) } else { 0.0 };
    let safe_parallel = if parallel.is_finite() { parallel.max(0.0) } else { 0.0 };
    let safe_ram = if ram.is_finite() { ram.max(0.0) } else { 0.0 };
    let total_cores = (safe_cores * safe_parallel) as u64;
    let total_ram = (safe_ram * safe_parallel) as u64;
    let cpu_util_pct = if resources.cpu_cores > 0 {
        js_round(total_cores as f64 / resources.cpu_cores as f64 * 100.0) as i64
    } else {
        0
    };
    let ram_util_pct = if resources.usable_ram_mb > 0 {
        js_round(total_ram as f64 / resources.usable_ram_mb as f64 * 100.0) as i64
    } else {
        0
    };
    if total_cores > resources.cpu_cores as u64 {
        errors.push(format!(
            "Requested {total_cores} CPU cores ({} × {} parallel), but only {} cores are available.",
            safe_cores as u64, safe_parallel as u64, resources.cpu_cores
        ));
    } else if total_cores == resources.cpu_cores as u64 && resources.cpu_cores >= 2 {
        warnings.push(format!(
            "Using all {} CPU cores leaves no headroom for the UI or OS.",
            resources.cpu_cores
        ));
    }
    if total_ram > resources.usable_ram_mb {
        errors.push(format!(
            "Requested {} ({} × {} parallel), exceeding safe usable RAM ({} of {} total).",
            format_ram(total_ram as f64),
            format_ram(safe_ram),
            safe_parallel as u64,
            format_ram(resources.usable_ram_mb as f64),
            format_ram(resources.total_ram_mb as f64)
        ));
    } else if (total_ram as f64) > resources.usable_ram_mb as f64 * 0.75 {
        warnings.push(format!(
            "Using {ram_util_pct}% of safe usable RAM ({} / {}). System may slow down.",
            format_ram(total_ram as f64),
            format_ram(resources.usable_ram_mb as f64)
        ));
    }
    if safe_parallel > 1.0
        && safe_cores >= 4.0
        && total_cores <= resources.cpu_cores as u64
    {
        warnings.push(format!(
            "Running {} parallel engines with {} threads each may cause heavy cache contention.",
            safe_parallel as u64, safe_cores as u64
        ));
    }
    FeasibilityResult {
        ok: errors.is_empty(),
        errors,
        warnings,
        total_cores_requested: total_cores as u32,
        total_ram_requested_mb: total_ram,
        cpu_utilization_pct: cpu_util_pct,
        ram_utilization_pct: ram_util_pct,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", content = "c")]
pub enum DatasetGoMode {
    Time(u32),
    Depth(u32),
    Nodes(u32),
}

impl DatasetGoMode {
    pub fn from_go_mode(mode: coach::model::GoMode) -> Option<Self> {
        match mode {
            coach::model::GoMode::Time(ms) => Some(Self::Time(ms)),
            coach::model::GoMode::Depth(depth) => Some(Self::Depth(depth)),
            coach::model::GoMode::Nodes(nodes) => Some(Self::Nodes(nodes)),
            _ => None,
        }
    }

    pub fn to_go_mode(self) -> coach::model::GoMode {
        match self {
            Self::Time(ms) => coach::model::GoMode::Time(ms),
            Self::Depth(depth) => coach::model::GoMode::Depth(depth),
            Self::Nodes(nodes) => coach::model::GoMode::Nodes(nodes),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetTimeEstimate {
    pub total_seconds: f64,
    pub per_game_seconds: f64,
    pub total_positions: u64,
    pub formatted: String,
}

pub fn estimate_dataset_analysis_time(
    games_to_analyze: f64,
    avg_plies_per_game: f64,
    go_mode: &DatasetGoMode,
    parallel_analyses: f64,
    cores_per_analysis: f64,
) -> DatasetTimeEstimate {
    let games = games_to_analyze.max(0.0).floor();
    let plies = avg_plies_per_game.max(1.0);
    let parallel = parallel_analyses.max(1.0).floor();
    let cores = cores_per_analysis.max(1.0).floor();
    let total_positions = js_round(games * plies) as u64;
    if games == 0.0 {
        return DatasetTimeEstimate {
            total_seconds: 0.0,
            per_game_seconds: 0.0,
            total_positions: 0,
            formatted: "0s".to_string(),
        };
    }
    let seconds_per_position = match go_mode {
        DatasetGoMode::Time(ms) => (0.05_f64).max(*ms as f64 / 1000.0) + 0.03,
        DatasetGoMode::Depth(depth) => {
            let depth = (*depth).max(1);
            let single_thread = if depth <= 8 {
                0.04 * (depth as f64 / 8.0)
            } else {
                0.06 * 1.42_f64.powf(depth.min(34) as f64 - 8.0)
            };
            let thread_speedup = 1.0 + 0.55 * cores.log2();
            (0.03_f64).max(single_thread / thread_speedup) + 0.02
        }
        DatasetGoMode::Nodes(nodes) => {
            let nodes = (*nodes).max(1000) as f64;
            let nps = 650_000.0 * (1.0 + 0.6 * cores.log2());
            (0.03_f64).max(nodes / nps) + 0.02
        }
    };
    let per_game_seconds = plies * seconds_per_position + 0.35;
    let parallel_efficiency = if parallel == 1.0 { 1.0 } else { 0.92 };
    let total_seconds = (games * per_game_seconds) / (parallel * parallel_efficiency);
    DatasetTimeEstimate {
        total_seconds,
        per_game_seconds,
        total_positions,
        formatted: format_duration(total_seconds),
    }
}

// -------------------------------------------------------- analysis meta

pub fn is_game_analyzed(moves_pgn: &str) -> bool {
    let lower = moves_pgn.to_ascii_lowercase();
    let mut from = 0usize;
    while let Some(found) = lower[from..].find("[%eval") {
        let mut index = from + found + "[%eval".len();
        let bytes = lower.as_bytes();
        let ws_start = index;
        while index < bytes.len() && (bytes[index] as char).is_whitespace() {
            index += 1;
        }
        if index == ws_start {
            from += found + 6;
            continue;
        }
        if index < bytes.len() && matches!(bytes[index], b'#' | b'+' | b'-') {
            index += 1;
        }
        if index < bytes.len() && bytes[index].is_ascii_digit() {
            return true;
        }
        from += found + 6;
    }
    false
}

pub fn build_engine_uci_options(
    base_settings: Option<&[EngineOption]>,
    cores_per_analysis: f64,
    ram_per_analysis_mb: f64,
) -> Vec<EngineOption> {
    // JS Map semantics: updating an existing key keeps its position.
    let mut order: Vec<String> = Vec::new();
    let mut map: HashMap<String, String> = HashMap::new();
    let mut set = |name: String, value: String| {
        if !map.contains_key(&name) {
            order.push(name.clone());
        }
        map.insert(name, value);
    };
    for setting in base_settings.unwrap_or(&[]) {
        set(setting.name.clone(), setting.value.clone());
    }
    set(
        "Threads".to_string(),
        format!("{}", 1.0_f64.max(cores_per_analysis.floor()) as i64),
    );
    set(
        "Hash".to_string(),
        format!("{}", 16.0_f64.max(ram_per_analysis_mb.floor()) as i64),
    );
    drop(set);
    order
        .into_iter()
        .map(|name| {
            let value = map.remove(&name).unwrap_or_default();
            EngineOption::new(name, value)
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameHeaders {
    pub id: i32,
    pub fen: String,
    pub event: String,
    pub site: String,
    pub date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
    pub round: String,
    pub white: String,
    pub white_elo: Option<i32>,
    pub black: String,
    pub black_elo: Option<i32>,
    pub result: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_control: Option<String>,
    pub other: Option<BTreeMap<String, String>>,
}

pub fn build_game_headers(game: &NormalizedGame) -> GameHeaders {
    let non_empty_or = |value: &str, fallback: &str| {
        if value.is_empty() {
            fallback.to_string()
        } else {
            value.to_string()
        }
    };
    GameHeaders {
        id: game.id,
        fen: game.fen.clone(),
        event: non_empty_or(&game.event, "?"),
        site: non_empty_or(&game.site, "?"),
        date: game.date.clone().unwrap_or_else(|| "????.??.??".to_string()),
        time: game.time.clone(),
        round: game.round.clone().unwrap_or_else(|| "?".to_string()),
        white: non_empty_or(&game.white, "?"),
        white_elo: game.white_elo,
        black: non_empty_or(&game.black, "?"),
        black_elo: game.black_elo,
        result: game.result.as_str().to_string(),
        time_control: game.time_control.clone(),
        other: game.other.clone(),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveAnalysisMeta {
    pub engine: Option<String>,
    pub depth: Option<u32>,
    pub nodes: Option<u64>,
    pub nps: Option<f64>,
    pub multipv: Option<u32>,
    pub best_move: Option<String>,
    pub best_san: Option<String>,
    pub best_cp: Option<f64>,
    pub played_cp: Option<f64>,
    pub cp_loss: Option<f64>,
    pub accuracy: Option<f64>,
    pub win_chance: Option<f64>,
    pub move_elo: Option<f64>,
    pub classification: Option<String>,
    pub elo_factor: Option<f64>,
    pub wdl: Option<[f64; 3]>,
    pub wdl_engine: Option<[f64; 3]>,
    pub indices: Option<AnalysisIndices>,
}

fn meta_text(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .filter(|c| !matches!(c, ']' | '{' | '}'))
        .collect();
    cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn js_number(value: f64, decimals: u32) -> String {
    if !value.is_finite() {
        return String::new();
    }
    let factor = 10f64.powi(decimals as i32);
    let rounded = js_round(value * factor) / factor;
    if rounded.fract() == 0.0 {
        return format!("{}", rounded as i64);
    }
    let mut text = format!("{:.*}", decimals as usize, rounded);
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    text
}

fn push_tag(tags: &mut Vec<String>, key: &str, value: Option<String>) {
    if let Some(value) = value {
        if !value.is_empty() {
            tags.push(format!("[%wb{key} {value}]"));
        }
    }
}

/// Serializes the analysis metadata as `[%wbKey value]` PGN tags, exact tag
/// order and number rounding of `formatAnalysisMeta`.
pub fn format_analysis_meta(meta: &MoveAnalysisMeta) -> String {
    let mut tags = Vec::new();
    let text = |value: &Option<String>| {
        value
            .as_deref()
            .map(meta_text)
            .filter(|text| !text.is_empty())
    };
    push_tag(&mut tags, "Engine", text(&meta.engine));
    push_tag(&mut tags, "Depth", meta.depth.map(|v| v.to_string()));
    push_tag(&mut tags, "Nodes", meta.nodes.map(|v| v.to_string()));
    push_tag(&mut tags, "Nps", meta.nps.map(|v| js_number(v, 0)));
    push_tag(&mut tags, "MultiPv", meta.multipv.map(|v| v.to_string()));
    push_tag(&mut tags, "Best", text(&meta.best_move));
    push_tag(&mut tags, "BestSan", text(&meta.best_san));
    push_tag(&mut tags, "BestCp", meta.best_cp.map(|v| js_number(v, 0)));
    push_tag(&mut tags, "PlayedCp", meta.played_cp.map(|v| js_number(v, 0)));
    push_tag(&mut tags, "CpLoss", meta.cp_loss.map(|v| js_number(v, 0)));
    push_tag(&mut tags, "Accuracy", meta.accuracy.map(|v| js_number(v, 1)));
    push_tag(&mut tags, "WinChance", meta.win_chance.map(|v| js_number(v, 1)));
    push_tag(&mut tags, "MoveElo", meta.move_elo.map(|v| js_number(v, 0)));
    push_tag(&mut tags, "Class", text(&meta.classification));
    push_tag(&mut tags, "EloFactor", meta.elo_factor.map(|v| js_number(v, 0)));
    if let Some(wdl) = meta.wdl {
        push_tag(
            &mut tags,
            "Wdl",
            Some(
                wdl.iter()
                    .map(|v| js_number(*v, 0))
                    .collect::<Vec<_>>()
                    .join(","),
            ),
        );
    }
    if let Some(wdl) = meta.wdl_engine {
        push_tag(
            &mut tags,
            "WdlEngine",
            Some(
                wdl.iter()
                    .map(|v| js_number(*v, 0))
                    .collect::<Vec<_>>()
                    .join(","),
            ),
        );
    }
    if let Some(indices) = &meta.indices {
        for (key, value) in [
            ("Complexity", indices.complexity),
            ("EfficientMobility", indices.efficient_mobility),
            ("Narrowness", indices.narrowness),
            ("PiecesActivity", indices.pieces_activity),
            ("ExchangeTendency", indices.exchange_tendency),
            ("WinProbability", indices.win_probability),
            ("PositionalPressure", indices.positional_pressure),
            ("MaterialAsymmetry", indices.material_asymmetry),
            ("GameStage", indices.game_stage),
        ] {
            push_tag(&mut tags, key, Some(js_number(value, 1)));
        }
    }
    tags.join(" ")
}

fn is_wb_tag_name_char(byte: u8) -> bool {
    byte.is_ascii_alphabetic()
}

/// Removes a previous run's `[%wb...]` metadata tags and normalizes spaces.
pub fn strip_analysis_meta(comment: &str) -> String {
    let bytes = comment.as_bytes();
    let mut out = String::with_capacity(comment.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"[%wb") {
            let mut cursor = i + 4;
            let name_start = cursor;
            while cursor < bytes.len() && is_wb_tag_name_char(bytes[cursor]) {
                cursor += 1;
            }
            if cursor > name_start && cursor < bytes.len() && (bytes[cursor] as char).is_whitespace()
            {
                let mut end = cursor;
                while end < bytes.len() && bytes[end] != b']' {
                    end += 1;
                }
                if end < bytes.len() {
                    out.push(' ');
                    i = end + 1;
                    continue;
                }
            }
        }
        if !comment.is_char_boundary(i) {
            // Byte inside a multi-byte UTF-8 sequence; advance whole char below.
            let ch = comment[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        let ch = comment[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn merge_analysis_meta(comment: &str, meta: &str) -> String {
    let stripped = strip_analysis_meta(comment);
    let meta = meta.trim();
    match (stripped.is_empty(), meta.is_empty()) {
        (true, true) => String::new(),
        (true, false) => meta.to_string(),
        (false, true) => stripped,
        (false, false) => format!("{stripped} {meta}"),
    }
}

// ------------------------------------------------------- tree injection

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveAnalysis {
    #[serde(default)]
    pub best: Vec<EngineLine>,
    #[serde(default)]
    pub novelty: bool,
    #[serde(default)]
    pub is_sacrifice: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InjectOptions {
    pub show_variations: bool,
    pub engine_name: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisSummary {
    pub accuracy_total: f64,
    pub accuracy_white: f64,
    pub accuracy_black: f64,
    pub moves: u32,
    pub themes: Vec<String>,
}

fn annotation_nag(annotation: &str) -> Option<u8> {
    Some(match annotation {
        "!!" => 3,
        "!" => 1,
        "!?" => 5,
        "??" => 4,
        "?" => 2,
        "?!" => 6,
        _ => return None,
    })
}

fn strip_eval_tags(comment: &str) -> String {
    // Remove `[%eval ...]` engine markup so re-injection replaces it. Other
    // comments and `[%clk]`/`[%emt]` keep their order.
    let mut out = String::with_capacity(comment.len());
    let bytes = comment.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"[%eval") {
            if let Some(end) = comment[i..].find(']') {
                i += end + 1;
                continue;
            }
        }
        let ch = comment[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn eval_command(score: ScoreValue, depth: u32) -> String {
    match score {
        ScoreValue::Cp(_) => format!("[%eval {},{}]", format_score(score), depth),
        ScoreValue::Mate(mate) => format!("[%eval #{mate},{depth}]"),
        ScoreValue::Dtz(value) => format!("[%eval DTZ{value},{depth}]"),
    }
}

fn eval_line(score: ScoreValue, depth: Option<u32>) -> String {
    let depth = depth.unwrap_or(0);
    eval_command(score, depth)
}

fn negate_score(score: ScoreValue) -> ScoreValue {
    score.negate()
}

fn add_theme(themes: &mut Vec<String>, theme: &str) {
    if !themes.iter().any(|existing| existing == theme) {
        themes.push(theme.to_string());
    }
}

/// Injects evaluations, NAG annotations, `[%wb...]` metadata and optional
/// best-move variations into a native game tree. The native `GameTree` stores
/// evaluations in comments (the v0.3.3 `TreeNode.score`/`depth` fields are
/// represented as `[%eval cp,depth]` in the comment), so `write_pgn` persists
/// the same data.
pub fn inject_analysis_into_tree(
    tree: &mut GameTree,
    analysis: &[MoveAnalysis],
    options: &InjectOptions,
) -> AnalysisSummary {
    let mut total = 0.0f64;
    let mut white = 0.0f64;
    let mut black = 0.0f64;
    let mut moves_count = 0u32;
    let mut white_moves = 0u32;
    let mut black_moves = 0u32;
    let mut themes: Vec<String> = Vec::new();

    let mut cur = GameTree::ROOT;
    let mut parent: Option<u32> = None;
    let mut i = 0usize;
    while i < analysis.len() {
        let node = tree.node(cur).clone();
        let pos = node.pos.clone();
        if !pos.outcome().is_over() && !analysis[i].best.is_empty() {
            let best_line = analysis[i].best[0].clone();
            let cur_score = best_line.score;
            let cur_depth = best_line.depth;

            let prev_score = if i > 0 {
                analysis[i - 1].best.first().map(|line| line.score)
            } else {
                None
            };
            let prev_moves: &[EngineLine] = if i > 0 {
                &analysis[i - 1].best
            } else {
                &[]
            };
            let prevprev_score = if i > 1 {
                analysis[i - 2].best.first().map(|line| line.score)
            } else {
                None
            };
            let color = if node.ply % 2 == 1 {
                Color::White
            } else {
                Color::Black
            };
            let played_san = if node.san.is_empty() {
                None
            } else {
                Some(node.san.as_ref())
            };
            let annotation = get_annotation(
                prevprev_score,
                prev_score,
                cur_score,
                color,
                prev_moves,
                analysis[i].is_sacrifice,
                played_san,
            );
            if let Some(nag) = annotation_nag(annotation) {
                let nags = &mut tree.node_mut(cur).nags;
                if !nags.contains(&nag) {
                    nags.push(nag);
                    nags.sort_unstable();
                }
            }

            if i > 0 {
                let before = &analysis[i - 1].best;
                let after = &analysis[i].best;
                let best = before.first();
                let after_line = after.first();
                let played_uci = node.mv.map(|mv| tree.uci(mv));
                let played_line = played_uci
                    .as_deref()
                    .and_then(|uci| {
                        before
                            .iter()
                            .find(|line| line.uci_moves.first().map(String::as_str) == Some(uci))
                    });
                let best_info = best.map(|line| eval_info(line.score));
                let played_info = played_line
                    .map(|line| eval_info(line.score))
                    .or_else(|| {
                        after_line.map(|line| eval_info(negate_score(line.score)))
                    });
                let best_cp = best_info.map(|info| info.cp as f64);
                let played_cp = played_info.map(|info| info.cp as f64);
                let dif = match (best_info, played_info) {
                    (Some(best_info), Some(played_info)) => Some(evaluate_dif(best_info, played_info)),
                    _ => None,
                };
                let classification = dif.and_then(classify_gap);
                let cp_loss = match (best_cp, played_cp) {
                    (Some(best_cp), Some(played_cp)) => Some((best_cp - played_cp).max(0.0)),
                    _ => None,
                };
                let accuracy_value = match (best_cp, played_cp) {
                    (Some(best_cp), Some(played_cp)) => Some(move_accuracy(best_cp, played_cp)),
                    _ => None,
                };
                if let Some(accuracy) = accuracy_value {
                    total += accuracy;
                    moves_count += 1;
                    if color == Color::White {
                        white += accuracy;
                        white_moves += 1;
                    } else {
                        black += accuracy;
                        black_moves += 1;
                    }
                }
                if !node.san.is_empty() {
                    let san: &str = &node.san;
                    if san.contains('#') {
                        add_theme(&mut themes, "mate");
                    } else if san.contains('+') {
                        add_theme(&mut themes, "check");
                    }
                    if san.contains('=') {
                        add_theme(&mut themes, "promotion");
                    }
                    if san.starts_with("O-O") {
                        add_theme(&mut themes, "castle");
                    }
                    if san.contains('x') {
                        add_theme(&mut themes, "capture");
                    }
                }
                if analysis[i].is_sacrifice {
                    add_theme(&mut themes, "sacrifice");
                }
                let parent_node = parent.map(|id| tree.node(id).clone());
                let wdl = match (&parent_node, played_info) {
                    (Some(parent_node), Some(played_info)) => {
                        let fen = parent_node.pos.to_fen();
                        let wdl = cp_to_wdl(played_info.cp as f64, played_info.mate, &fen);
                        Some([wdl[0] as f64, wdl[1] as f64, wdl[2] as f64])
                    }
                    _ => None,
                };
                let wdl_engine = best_line
                    .wdl
                    .map(|values| [values[0] as f64, values[1] as f64, values[2] as f64]);
                let indices = match (&parent_node, best) {
                    (Some(parent_node), Some(_)) => {
                        let fen = parent_node.pos.to_fen();
                        Some(analysis_indices(
                            &fen,
                            color == Color::White,
                            &before.iter().map(|line| line.score).collect::<Vec<_>>(),
                        ))
                    }
                    _ => None,
                };
                let meta = format_analysis_meta(&MoveAnalysisMeta {
                    engine: options.engine_name.clone(),
                    depth: best.map(|line| line.depth),
                    nodes: best.map(|line| line.nodes),
                    nps: best.map(|line| line.nps as f64),
                    multipv: if before.is_empty() {
                        None
                    } else {
                        Some(before.len() as u32)
                    },
                    best_move: best.and_then(|line| line.uci_moves.first().cloned()),
                    best_san: best.and_then(|line| line.san_moves.first().cloned()),
                    best_cp,
                    played_cp,
                    cp_loss,
                    accuracy: accuracy_value,
                    win_chance: played_cp.map(get_win_chance),
                    move_elo: dif.map(|d| f64::from(move_elo(d))),
                    classification: classification.map(|value| value.as_str().to_string()),
                    elo_factor: Some(elo_factor(classification) as f64),
                    wdl,
                    wdl_engine,
                    indices,
                });
                let existing_comment: &str = &node.comment;
                let remaining = strip_eval_tags(existing_comment);
                let merged = merge_analysis_meta(&remaining, &meta);
                let eval = eval_line(cur_score, Some(cur_depth));
                let new_comment = if merged.is_empty() {
                    eval
                } else {
                    format!("{eval} {merged}")
                };
                tree.node_mut(cur).comment = new_comment.into();
            } else {
                // Root position: keep the evaluation command in its comment.
                let existing_comment: &str = &node.comment;
                let remaining = strip_eval_tags(existing_comment);
                let eval = eval_line(cur_score, Some(cur_depth));
                let new_comment = if remaining.is_empty() {
                    eval
                } else {
                    format!("{eval} {remaining}")
                };
                tree.node_mut(cur).comment = new_comment.into();
            }

            if options.show_variations
                && matches!(annotation, "??" | "?" | "?!")
                && i > 0
                && !analysis[i - 1].best.is_empty()
            {
                if let Some(parent_id) = parent {
                    let best_move_uci = analysis[i - 1].best[0].uci_moves.first().cloned();
                    if let Some(best_move_uci) = best_move_uci {
                        if let Ok(best_move) = tree.node(parent_id).pos.parse_uci(&best_move_uci) {
                            let exists = tree
                                .node(parent_id)
                                .children
                                .iter()
                                .any(|&child| tree.node(child).mv == Some(best_move));
                            if !exists {
                                let var_node = tree.add_move(parent_id, best_move);
                                let pv = analysis[i - 1].best[0].uci_moves.clone();
                                let mut cursor = var_node;
                                for pv_move in pv.iter().skip(1).take(7) {
                                    let Ok(next_move) = tree.node(cursor).pos.parse_uci(pv_move)
                                    else {
                                        break;
                                    };
                                    let next_node = tree.add_move(cursor, next_move);
                                    cursor = next_node;
                                }
                            }
                        }
                    }
                }
            }
        }
        parent = Some(cur);
        let next = tree.node(cur).children.first().copied();
        match next {
            Some(child) => {
                cur = child;
                i += 1;
            }
            None => break,
        }
    }

    AnalysisSummary {
        accuracy_total: if moves_count > 0 {
            total / moves_count as f64
        } else {
            0.0
        },
        accuracy_white: if white_moves > 0 {
            white / white_moves as f64
        } else {
            0.0
        },
        accuracy_black: if black_moves > 0 {
            black / black_moves as f64
        } else {
            0.0
        },
        moves: moves_count,
        themes,
    }
}

pub fn parse_game_tree_for_analysis(game: &NormalizedGame) -> Result<GameTree, DatasetError> {
    let trimmed = game.moves.trim_start();
    if trimmed.starts_with('[') {
        let versions = chess_core::parse_pgn(&game.moves)?;
        if let Some(tree) = versions.into_iter().next() {
            return Ok(tree);
        }
    }
    let variant = variant_from_label(Some(&game_variant_name(game)));
    let fen = game.fen.trim();
    let default_fen = Variant::Standard.start_fen();
    if game.moves.trim().is_empty() {
        return Ok(GameTree::from_fen_variant(
            if fen.is_empty() { default_fen.as_str() } else { fen },
            variant,
        )?);
    }
    let mut pgn = String::with_capacity(game.moves.len() + fen.len() + 64);
    if !fen.is_empty() && fen != default_fen.as_str() {
        pgn.push_str("[SetUp \"1\"]\n[FEN \"");
        pgn.push_str(fen);
        pgn.push_str("\"]\n");
        if variant != Variant::Standard {
            pgn.push_str("[Variant \"");
            pgn.push_str(variant.pgn_header());
            pgn.push_str("\"]\n");
        }
    }
    pgn.push('\n');
    pgn.push_str(&game.moves);
    let versions = chess_core::parse_pgn(&pgn)?;
    if let Some(tree) = versions.into_iter().next() {
        return Ok(tree);
    }
    Ok(GameTree::from_fen_variant(
        if fen.is_empty() { default_fen.as_str() } else { fen },
        variant,
    )?)
}

fn apply_headers(tree: &mut GameTree, headers: &GameHeaders) {
    let mut other = headers.other.clone().unwrap_or_default();
    other.insert("Event".to_string(), headers.event.clone());
    other.insert("Site".to_string(), headers.site.clone());
    other.insert("Date".to_string(), headers.date.clone());
    other.insert("Round".to_string(), headers.round.clone());
    other.insert("White".to_string(), headers.white.clone());
    other.insert("Black".to_string(), headers.black.clone());
    other.insert("Result".to_string(), headers.result.clone());
    if let Some(time) = &headers.time {
        other.insert("UTCTime".to_string(), time.clone());
    }
    if let Some(elo) = headers.white_elo {
        other.insert("WhiteElo".to_string(), elo.to_string());
    }
    if let Some(elo) = headers.black_elo {
        other.insert("BlackElo".to_string(), elo.to_string());
    }
    if let Some(tc) = &headers.time_control {
        other.insert("TimeControl".to_string(), tc.clone());
    }
    let roster = ["Event", "Site", "Date", "Round", "White", "Black", "Result"];
    let mut ordered = Vec::with_capacity(other.len());
    for key in roster {
        if let Some(value) = other.remove(key) {
            ordered.push((key.to_string(), value));
        }
    }
    for (key, value) in other {
        ordered.push((key, value));
    }
    tree.headers = ordered;
}

/// Parses the game's movetext, injects analysis and returns the persisted PGN.
pub fn inject_analysis_into_game_pgn(
    game: &NormalizedGame,
    analysis: &[MoveAnalysis],
    options: &InjectOptions,
) -> Result<String, DatasetError> {
    let mut tree = parse_game_tree_for_analysis(game)?;
    let summary = inject_analysis_into_tree(&mut tree, analysis, options);
    let mut headers = build_game_headers(game);
    let mut other = headers.other.take().unwrap_or_default();
    if summary.moves > 0 {
        other.insert(
            "WhiteAccuracy".to_string(),
            format!("{:.2}", summary.accuracy_white),
        );
        other.insert(
            "BlackAccuracy".to_string(),
            format!("{:.2}", summary.accuracy_black),
        );
        other.insert(
            "TotalAccuracy".to_string(),
            format!("{:.2}", summary.accuracy_total),
        );
    }
    if !summary.themes.is_empty() {
        other.insert("TacticThemes".to_string(), summary.themes.join(","));
    }
    headers.other = Some(other);
    apply_headers(&mut tree, &headers);
    let mut pgn = chess_core::write_pgn(&tree);
    if !pgn.ends_with('\n') {
        pgn.push('\n');
    }
    Ok(pgn)
}

/// Mainline UCI moves of a stored game, used as the `analyzeGame` input.
pub fn game_mainline_ucis(game: &NormalizedGame) -> Result<Vec<String>, DatasetError> {
    let tree = parse_game_tree_for_analysis(game)?;
    Ok(extract_mainline_ucis_from_root(&tree))
}

pub fn extract_mainline_ucis_from_root(tree: &GameTree) -> Vec<String> {
    tree.mainline()
        .into_iter()
        .filter_map(|id| tree.node(id).mv.map(|mv| tree.uci(mv)))
        .collect()
}

/// Validates resource request against a [`DatasetAnalysisConfig`].
pub fn check_feasibility(
    config: &DatasetAnalysisConfig,
    resources: &SystemResources,
) -> FeasibilityResult {
    validate_analysis_resources(
        config.cores_per_analysis as f64,
        config.ram_per_analysis_mb as f64,
        config.parallel_analyses as f64,
        resources,
    )
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetAnalysisConfig {
    pub database_file: String,
    pub engine_id: String,
    pub cores_per_analysis: u32,
    pub ram_per_analysis_mb: u64,
    pub parallel_analyses: u32,
    pub go_mode: DatasetGoMode,
    pub skip_already_analyzed: bool,
    pub annotate_variations: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use coach::model::{EngineLine, EngineOption};
    use coach::score::ScoreValue;
    use db::Outcome;

    fn game(id: i32, overrides: impl FnOnce(&mut NormalizedGame)) -> NormalizedGame {
        let mut game = NormalizedGame {
            id,
            fen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".into(),
            event: "Rated Blitz game".into(),
            site: "lichess.org".into(),
            date: Some("2024.01.01".into()),
            time: None,
            round: None,
            white: "Alice".into(),
            white_elo: Some(1800),
            black: "Bob".into(),
            black_elo: Some(1750),
            result: Outcome::WhiteWin,
            ply_count: Some(10),
            moves: String::new(),
            time_control: Some("180+0".into()),
            other: None,
        };
        overrides(&mut game);
        game
    }

    #[test]
    fn speed_and_filter_rules_match_source() {
        assert_eq!(
            game_speed(&game(1, |g| {
                g.event = "Rated game".into();
                g.time_control = Some("60+0".into());
            })),
            GameSpeed::Bullet
        );
        assert_eq!(
            game_speed(&game(2, |g| {
                g.event = "Rated game".into();
                g.time_control = Some("180+0".into());
            })),
            GameSpeed::Blitz
        );
        assert_eq!(
            game_speed(&game(3, |g| {
                g.event = "Rated game".into();
                g.time_control = Some("600+5".into());
            })),
            GameSpeed::Rapid
        );
        assert_eq!(
            game_speed(&game(4, |g| {
                g.event = "Rated game".into();
                g.time_control = Some("1800+0".into());
            })),
            GameSpeed::Classical
        );
        assert_eq!(
            game_speed(&game(5, |g| g.event = "Rated Correspondence game".into())),
            GameSpeed::Correspondence
        );
        assert_eq!(
            game_speed(&game(6, |g| {
                g.event = "Rated Blitz game".into();
                g.time_control = Some("60+0".into());
            })),
            GameSpeed::Blitz
        );
        let standard = game(1, |g| {
            g.time_control = Some("300+0".into());
            g.other = Some([("Variant".into(), "Standard".into())].into());
        });
        let variant = game(2, |g| {
            g.time_control = Some("300+0".into());
            g.other = Some([("Variant".into(), "Crazyhouse".into())].into());
        });
        assert!(matches_dataset_filters(&standard, &DatasetFilters { variants: VariantFilter::Standard, speeds: vec![] }));
        assert!(!matches_dataset_filters(&variant, &DatasetFilters { variants: VariantFilter::Standard, speeds: vec![] }));
        assert!(matches_dataset_filters(&variant, &DatasetFilters { variants: VariantFilter::Variants, speeds: vec![] }));
        assert!(matches_dataset_filters(&variant, &DatasetFilters { variants: VariantFilter::All, speeds: vec![GameSpeed::Blitz] }));
        assert!(!matches_dataset_filters(&standard, &DatasetFilters { variants: VariantFilter::All, speeds: vec![GameSpeed::Rapid] }));
        let chess960 = game(3, |g| {
            g.other = Some([("Variant".into(), "Chess960".into())].into());
        });
        assert!(matches_dataset_filters(&chess960, &DatasetFilters { variants: VariantFilter::Variants, speeds: vec![] }));
        assert!(!matches_dataset_filters(&chess960, &DatasetFilters { variants: VariantFilter::Standard, speeds: vec![] }));
    }

    #[test]
    fn bucket_summaries_match_source() {
        let mut buckets = HashMap::new();
        buckets.insert("standard|blitz".to_string(), DatasetBucket { games: 3, analyzed: 1, plies: 210 });
        buckets.insert("antichess|rapid".to_string(), DatasetBucket { games: 2, analyzed: 2, plies: 180 });
        let all = summarize_dataset_buckets(&buckets, &DatasetFilters::default());
        assert_eq!(all, DatasetSummary { total_games: 5, already_analyzed: 3, avg_plies: 78 });
        let variants = summarize_dataset_buckets(
            &buckets,
            &DatasetFilters { variants: VariantFilter::Variants, speeds: vec![] },
        );
        assert_eq!(variants, DatasetSummary { total_games: 2, already_analyzed: 2, avg_plies: 90 });
        assert!(!dataset_buckets_include_variants(
            &buckets,
            &DatasetFilters { variants: VariantFilter::Standard, speeds: vec![] }
        ));
        assert!(dataset_buckets_include_variants(
            &buckets,
            &DatasetFilters { variants: VariantFilter::All, speeds: vec![] }
        ));
    }

    #[test]
    fn streaming_pages_filters_and_last_n() {
        let page1: Vec<NormalizedGame> = (1..=500).map(|id| game(id, |_| {})).collect();
        let page2 = vec![game(501, |_| {}), game(502, |_| {})];
        let mut requests = Vec::new();
        let mut seen = Vec::new();
        let stats = stream_dataset_games::<_, _, ()>(
            &DatasetStreamOptions::default(),
            None,
            |request| {
                requests.push(request.clone());
                Ok(if request.page == 1 { page1.clone() } else { page2.clone() })
            },
            |game| {
                seen.push(game.id);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(stats.yielded, 502);
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].page, 1);
        assert!(!requests[0].skip_count);
        assert_eq!(requests[1].page, 2);
        assert!(requests[1].skip_count);

        let filtered = stream_dataset_games::<_, _, ()>(
            &DatasetStreamOptions::default(),
            Some(&|g: &NormalizedGame| g.id != 2),
            |_| Ok(vec![game(1, |_| {}), game(2, |_| {}), game(3, |_| {})]),
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(filtered.yielded, 2);

        let mut last_requests = Vec::new();
        let last = stream_dataset_games::<_, _, ()>(
            &DatasetStreamOptions { last_n: Some(2), ..Default::default() },
            None,
            |request| {
                last_requests.push(request.clone());
                Ok(vec![game(10, |_| {}), game(9, |_| {}), game(8, |_| {})])
            },
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(last.yielded, 2);
        assert_eq!(last_requests[0].sort, DatasetSort::Date);
        assert_eq!(last_requests[0].direction, DatasetSortDirection::Desc);
    }

    #[test]
    fn resources_and_time_estimates_match_source() {
        let resources = SystemResources {
            cpu_cores: 8,
            total_ram_mb: 8192,
            usable_ram_mb: 6553,
            source: ResourceSource::Native,
        };
        let ok = validate_analysis_resources(1.0, 256.0, 2.0, &resources);
        assert!(ok.ok);
        assert_eq!(ok.total_cores_requested, 2);
        assert_eq!(ok.total_ram_requested_mb, 512);
        assert_eq!(ok.cpu_utilization_pct, 25);
        let bad = validate_analysis_resources(0.0, 8.0, 2.0, &resources);
        assert!(!bad.ok);
        assert!(bad.errors.iter().any(|e| e.contains("Cores per analysis")));
        assert!(bad.errors.iter().any(|e| e.contains("RAM (Hash)")));
        let huge = validate_analysis_resources(4.0, 128.0, 4.0, &resources);
        assert!(!huge.ok);
        assert!(huge.errors.iter().any(|e| e.contains("Requested 16 CPU cores")));

        assert_eq!(format_duration(0.0), "0s");
        assert_eq!(format_duration(90.0), "1m 30s");
        assert_eq!(format_duration(3661.0), "1h 1m");
        assert_eq!(format_duration(90_000.0), "1d 1h");
        let estimate = estimate_dataset_analysis_time(
            10.0,
            70.0,
            &DatasetGoMode::Time(300),
            2.0,
            1.0,
        );
        assert_eq!(estimate.total_positions, 700);
        assert!(estimate.total_seconds > 0.0);
        assert_eq!(
            estimate_dataset_analysis_time(0.0, 70.0, &DatasetGoMode::Time(300), 2.0, 1.0),
            DatasetTimeEstimate { total_seconds: 0.0, per_game_seconds: 0.0, total_positions: 0, formatted: "0s".into() }
        );
    }

    #[test]
    fn analysis_metadata_merges_without_duplication() {
        let meta = format_analysis_meta(&MoveAnalysisMeta {
            engine: Some("Stockfish 17".into()),
            depth: Some(22),
            nodes: Some(1_234_567),
            nps: Some(250_000.4),
            multipv: Some(3),
            best_move: Some("e2e4".into()),
            best_cp: Some(40.0),
            played_cp: Some(34.0),
            cp_loss: Some(6.0),
            accuracy: Some(94.23),
            win_chance: Some(52.34),
            wdl: Some([450.0, 400.0, 150.0]),
            ..Default::default()
        });
        assert!(meta.contains("[%wbEngine Stockfish 17]"));
        assert!(meta.contains("[%wbDepth 22]"));
        assert!(meta.contains("[%wbAccuracy 94.2]"));
        assert!(meta.contains("[%wbWdl 450,400,150]"));
        let once = merge_analysis_meta("A user comment", &meta);
        let twice = merge_analysis_meta(&once, &meta);
        assert_eq!(twice, once);
        assert_eq!(strip_analysis_meta(&twice), "A user comment");
    }

    #[test]
    fn injects_metadata_and_variations_idempotently() {
        let game = game(1, |g| {
            g.moves = "1. e4 e5 1-0".into();
        });
        let line = |cp: i32, depth: u32| EngineLine {
            score: ScoreValue::Cp(cp),
            uci_moves: vec!["e2e4".into()],
            san_moves: vec!["e4".into()],
            depth,
            nodes: 1000,
            nps: 500,
            multipv: 1,
            ..EngineLine::default()
        };
        // analysis[0] = root before e4, analysis[1] = after e4, analysis[2] = after e5
        let analysis = vec![
            MoveAnalysis { best: vec![line(20, 20)], novelty: false, is_sacrifice: false },
            MoveAnalysis { best: vec![line(10, 18)], novelty: false, is_sacrifice: false },
            MoveAnalysis { best: vec![line(-5, 17)], novelty: false, is_sacrifice: false },
        ];
        let options = InjectOptions { show_variations: false, engine_name: Some("Stockfish 17".into()) };
        let pgn = inject_analysis_into_game_pgn(&game, &analysis, &options).unwrap();
        assert!(pgn.contains("[%wbDepth 20]"));
        assert!(pgn.contains("[%wbEngine Stockfish 17]"));
        assert!(pgn.contains("[%wbBestSan e4]"));
        assert!(pgn.contains("[%wbAccuracy"));
        assert!(pgn.contains("[%eval"));
        assert_eq!(pgn.matches("[%wbDepth").count(), 2);
        let pgn2 = inject_analysis_into_game_pgn(&game, &analysis, &options).unwrap();
        assert_eq!(pgn2.matches("[%wbDepth").count(), 2);
    }

    #[test]
    fn extracts_mainline_ucis_and_builds_headers() {
        let mut tree = GameTree::new();
        let e4 = tree.add_san(GameTree::ROOT, "e4").unwrap();
        let _ = tree.add_san(e4, "e5").unwrap();
        assert_eq!(extract_mainline_ucis_from_root(&tree), vec!["e2e4", "e7e5"]);
        let headers = build_game_headers(&game(1, |g| {
            g.event.clear();
            g.black = String::new();
        }));
        assert_eq!(headers.event, "?");
        assert_eq!(headers.black, "?");
        assert_eq!(headers.round, "?");
        let opts = build_engine_uci_options(
            Some(&[
                EngineOption::new("Threads", "1"),
                EngineOption::new("Hash", "32"),
                EngineOption::new("Contempt", "0"),
            ]),
            4.0,
            256.0,
        );
        assert_eq!(opts[0], EngineOption::new("Threads", "4"));
        assert_eq!(opts[1], EngineOption::new("Hash", "256"));
        assert_eq!(opts[2], EngineOption::new("Contempt", "0"));
        assert!(is_game_analyzed("1. e4 {[%eval 0.2]}"));
        assert!(!is_game_analyzed("1. e4 {[%clk 0:03:00]}"));
    }
}
