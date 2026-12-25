//! Dataset batch analysis configuration, speed classification, feasibility
//! checks and time estimation ported from v0.3.3 `src/utils/datasetAnalysis.ts`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const DATASET_PAGE_SIZE: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResourceSource {
    Tauri,
    Native,
    Browser,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemResources {
    pub cpu_cores: usize,
    pub total_ram_mb: u64,
    pub usable_ram_mb: u64,
    pub source: ResourceSource,
}

impl SystemResources {
    pub fn detect() -> Self {
        let cpu_cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        // Conservative default when OS RAM query isn't supplied by caller.
        let total_ram_mb = 8192;
        let usable_ram_mb = (total_ram_mb * 3) / 4;
        Self {
            cpu_cores,
            total_ram_mb,
            usable_ram_mb,
            source: ResourceSource::Native,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", content = "c")]
pub enum DatasetGoMode {
    Depth(u32),
    Time(u64),
    Nodes(u64),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetAnalysisConfig {
    pub database_file: String,
    pub engine_id: String,
    pub cores_per_analysis: usize,
    pub ram_per_analysis_mb: u64,
    pub parallel_analyses: usize,
    pub go_mode: DatasetGoMode,
    pub skip_already_analyzed: bool,
    pub annotate_variations: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FeasibilityResult {
    pub ok: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub total_cores_requested: usize,
    pub total_ram_requested_mb: u64,
    pub cpu_utilization_pct: f64,
    pub ram_utilization_pct: f64,
}

/// Validates requested parallelism against detected system resources.
pub fn check_feasibility(
    config: &DatasetAnalysisConfig,
    resources: &SystemResources,
) -> FeasibilityResult {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    let total_cores = config
        .cores_per_analysis
        .saturating_mul(config.parallel_analyses.max(1));
    let total_ram = config
        .ram_per_analysis_mb
        .saturating_mul(config.parallel_analyses.max(1) as u64);

    let cpu_pct = if resources.cpu_cores > 0 {
        (total_cores as f64 / resources.cpu_cores as f64) * 100.0
    } else {
        100.0
    };
    let ram_pct = if resources.usable_ram_mb > 0 {
        (total_ram as f64 / resources.usable_ram_mb as f64) * 100.0
    } else {
        100.0
    };

    if config.database_file.trim().is_empty() {
        errors.push("No database selected.".to_owned());
    }
    if config.engine_id.trim().is_empty() {
        errors.push("No engine selected.".to_owned());
    }
    if config.cores_per_analysis == 0 || config.parallel_analyses == 0 {
        errors.push("Cores and parallel analyses must be at least 1.".to_owned());
    }
    if total_cores > resources.cpu_cores {
        errors.push(format!(
            "Requested {total_cores} CPU cores, but only {} are available.",
            resources.cpu_cores
        ));
    } else if cpu_pct >= 85.0 {
        warnings.push("High CPU utilization may slow down the desktop UI.".to_owned());
    }

    if total_ram > resources.usable_ram_mb {
        errors.push(format!(
            "Requested {total_ram} MB RAM, exceeding usable {} MB.",
            resources.usable_ram_mb
        ));
    } else if ram_pct >= 85.0 {
        warnings.push("High memory utilization may trigger swapping.".to_owned());
    }

    FeasibilityResult {
        ok: errors.is_empty(),
        errors,
        warnings,
        total_cores_requested: total_cores,
        total_ram_requested_mb: total_ram,
        cpu_utilization_pct: cpu_pct,
        ram_utilization_pct: ram_pct,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DatasetTimeEstimate {
    pub total_seconds: f64,
    pub per_game_seconds: f64,
    pub total_positions: usize,
    pub formatted: String,
}

pub fn format_duration(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m {s}s")
    } else {
        format!("{s}s")
    }
}

/// Estimates batch runtime from game count, average plies, go mode and workers.
pub fn estimate_dataset_time(
    games: usize,
    avg_plies: f64,
    go_mode: &DatasetGoMode,
    parallel_analyses: usize,
) -> DatasetTimeEstimate {
    let per_pos_seconds = match go_mode {
        DatasetGoMode::Time(ms) => (*ms as f64 / 1000.0).max(0.05),
        DatasetGoMode::Depth(d) => (1.38_f64.powf((*d as f64 - 8.0).max(0.0)) * 0.08).max(0.05),
        DatasetGoMode::Nodes(n) => (*n as f64 / 500_000.0).max(0.05),
    };
    let workers = parallel_analyses.max(1) as f64;
    let total_positions = (games as f64 * avg_plies.max(1.0)).round() as usize;
    let total_seconds = (total_positions as f64 * per_pos_seconds) / workers;
    let per_game_seconds = if games > 0 {
        total_seconds / games as f64
    } else {
        0.0
    };
    DatasetTimeEstimate {
        total_seconds,
        per_game_seconds,
        total_positions,
        formatted: format_duration(total_seconds),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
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
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Bullet => "TimeControl.Bullet",
            Self::Blitz => "TimeControl.Blitz",
            Self::Rapid => "TimeControl.Rapid",
            Self::Classical => "TimeControl.Classical",
            Self::Correspondence => "TimeControl.Correspondence",
            Self::Unknown => "Common.Unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VariantFilter {
    All,
    Standard,
    Variants,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetFilters {
    pub variants: VariantFilter,
    /// Empty means every speed.
    pub speeds: Vec<GameSpeed>,
}

impl Default for DatasetFilters {
    fn default() -> Self {
        Self {
            variants: VariantFilter::All,
            speeds: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetStreamOptions {
    /// Inclusive date bounds in `YYYY.MM.DD` format.
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    /// Stream only the most recent N games, newest first.
    pub last_n: Option<usize>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetBucket {
    pub games: usize,
    pub analyzed: usize,
    pub plies: usize,
}

pub fn game_variant_name<'a>(other: &'a BTreeMap<String, String>) -> &'a str {
    other
        .get("Variant")
        .or_else(|| other.get("variant"))
        .map(String::as_str)
        .unwrap_or("Standard")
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

pub fn speed_from_text(text: &str) -> Option<GameSpeed> {
    let lower = text.to_lowercase();
    if lower.contains("ultrabullet") || lower.contains("bullet") {
        Some(GameSpeed::Bullet)
    } else if lower.contains("blitz") {
        Some(GameSpeed::Blitz)
    } else if lower.contains("rapid") {
        Some(GameSpeed::Rapid)
    } else if lower.contains("classical") {
        Some(GameSpeed::Classical)
    } else if lower.contains("correspondence") || lower.contains("daily") {
        Some(GameSpeed::Correspondence)
    } else {
        None
    }
}

pub fn game_speed(event: Option<&str>, time_control: Option<&str>) -> GameSpeed {
    if let Some(ev) = event {
        if let Some(s) = speed_from_text(ev) {
            return s;
        }
    }
    if let Some(tc) = time_control.map(str::trim) {
        if !tc.is_empty() && tc != "-" {
            let tail = tc.rsplit(':').next().unwrap_or(tc);
            let mut parts = tail.split('+');
            if let Some(base) = parts.next().and_then(|p| p.parse::<f64>().ok()) {
                if base.is_finite() && base > 0.0 {
                    let inc = parts
                        .next()
                        .and_then(|p| p.parse::<f64>().ok())
                        .filter(|v| v.is_finite())
                        .unwrap_or(0.0);
                    return speed_from_seconds(base, inc);
                }
            }
        }
    }
    GameSpeed::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_time_control_speeds() {
        assert_eq!(game_speed(None, Some("60+0")), GameSpeed::Bullet);
        assert_eq!(game_speed(None, Some("180+2")), GameSpeed::Blitz);
        assert_eq!(game_speed(None, Some("600+5")), GameSpeed::Rapid);
        assert_eq!(game_speed(None, Some("1800+30")), GameSpeed::Classical);
        assert_eq!(
            game_speed(Some("Rated Daily game"), None),
            GameSpeed::Correspondence
        );
    }

    #[test]
    fn checks_feasibility_against_resources() {
        let res = SystemResources {
            cpu_cores: 8,
            total_ram_mb: 16384,
            usable_ram_mb: 12288,
            source: ResourceSource::Native,
        };
        let cfg = DatasetAnalysisConfig {
            database_file: "games.duckdb".to_owned(),
            engine_id: "sf".to_owned(),
            cores_per_analysis: 2,
            ram_per_analysis_mb: 1024,
            parallel_analyses: 2,
            go_mode: DatasetGoMode::Time(250),
            skip_already_analyzed: true,
            annotate_variations: false,
        };
        let check = check_feasibility(&cfg, &res);
        assert!(check.ok);
        assert_eq!(check.total_cores_requested, 4);
    }
}
