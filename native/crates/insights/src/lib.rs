//! Dataset insights & batch analysis crate (ported from v0.3.3
//! `src/utils/databaseInsights.ts` and `src/utils/datasetAnalysis.ts`).

pub mod batch;
pub mod database_insights;
pub mod dataset_analysis;

pub use batch::{
    DatabaseInsightsAccumulator, DatabaseInsightsSummary, RatingBandStat,
    compute_database_insights,
};

pub use database_insights::{
    CLOCK_BUCKET_KEYS, GameAccuracySummary, GameLengthStats, InsightGameRecord, MoveQualityCounts,
    OpeningPerformance, PhaseAccuracy, PlayerCount, PlayerInsights, RatingPoint, SideRecord,
    SpeedPerformance, TerminationStat, TREND_LABEL_KEYS, compute_player_insights,
    format_insights_date, get_opening_label, list_players_from_games, parse_insights_date,
    time_control_seconds,
};
pub use dataset_analysis::{
    DATASET_PAGE_SIZE, DatasetAnalysisConfig, DatasetBucket, DatasetFilters, DatasetGoMode,
    DatasetStreamOptions, DatasetTimeEstimate, FeasibilityResult, GameSpeed, ResourceSource,
    SystemResources, VariantFilter, check_feasibility, estimate_dataset_time, format_duration,
    game_speed, game_variant_name, speed_from_seconds, speed_from_text,
};
