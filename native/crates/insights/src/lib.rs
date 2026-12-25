#![recursion_limit = "256"]

//! Dataset insights & batch analysis crate (ported from v0.3.3
//! `src/utils/databaseInsights.ts`, `src/utils/datasetAnalysis.ts`,
//! `src-tauri/src/insights.rs`, `src-tauri/src/insights_dataset.rs`, and
//! `src-tauri/src/lucas_formulas.rs`).

pub mod database_insights;
pub mod dataset_analysis;
pub mod elo;
pub mod insights;
pub mod insights_dataset;
pub mod lucas_analysis;
pub mod lucas_formulas;

pub use database_insights::{
    CLOCK_BUCKET_KEYS, GameAccuracySummary, GameLengthStats, MoveQualityCounts,
    OpeningPerformance, PhaseAccuracy, PlayerCount, SideRecord, SpeedPerformance,
    TerminationStat, TREND_LABEL_KEYS, format_insights_date, get_opening_label,
    list_players_from_games, parse_insights_date, time_control_seconds,
};
pub use dataset_analysis::{
    DATASET_PAGE_SIZE, DatasetAnalysisConfig, DatasetBucket, DatasetFilters, DatasetGoMode,
    DatasetStreamOptions, DatasetTimeEstimate, FeasibilityResult, GameSpeed, ResourceSource,
    SystemResources, VariantFilter, check_feasibility, estimate_dataset_analysis_time,
    format_duration, game_speed, game_variant_name, speed_from_seconds, speed_from_text,
};
