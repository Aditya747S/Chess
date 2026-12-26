//! Dataset scanning and batch-analysis pipeline ported from v0.3.3
//! `src/components/workbench/DatasetAnalysisModal.tsx`.
//!
//! The orchestration is synchronous and engine-agnostic: page reads, engine
//! analysis and serialized DB writes are supplied as callbacks so the app can
//! route them through `db` and `engine::EngineSupervisor` workers. Cancellation
//! keeps already-written games and reports the same saved/skipped/failed
//! counts and buckets as the source modal.

use std::collections::HashMap;
use std::time::Instant;

use db::NormalizedGame;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::dataset_analysis::{
    DatasetAnalysisConfig, DatasetBucket, DatasetError, DatasetFilters, DatasetPageRequest,
    DatasetStreamOptions, DatasetSummary, FeasibilityResult, SystemResources, game_variant_name,
    inject_analysis_into_game_pgn, is_game_analyzed, matches_dataset_filters,
    stream_dataset_games, summarize_dataset_buckets, validate_analysis_resources,
    variant_key, MoveAnalysis,
};
use crate::progress::{CancelToken, ProgressStore};

pub const STARTING_WORKERS_KEY: &str = "DatasetAnalysis.StartingWorkers";
pub const CANCELLED_TITLE_KEY: &str = "DatasetAnalysis.CancelledTitle";
pub const COMPLETE_TITLE_KEY: &str = "DatasetAnalysis.CompleteTitle";
pub const SAVED_GAMES_KEY: &str = "DatasetAnalysis.SavedGames";
pub const SAVED_GAMES_FAILED_KEY: &str = "DatasetAnalysis.SavedGamesFailed";

#[derive(Debug, Error)]
pub enum DatasetPipelineError {
    #[error("dataset analysis resource request is not feasible: {0}")]
    NotFeasible(String),
    #[error("no engine selected")]
    NoEngine,
    #[error(transparent)]
    Dataset(#[from] DatasetError),
}

impl DatasetPipelineError {
    pub fn translation_key(&self) -> Option<&'static str> {
        match self {
            Self::NotFeasible(_) => Some("Insights.Dataset.Error.NotFeasible"),
            Self::NoEngine => Some("Insights.Dataset.Error.NoEngine"),
            Self::Dataset(error) => error.translation_key(),
        }
    }
}

/// Streaming dataset scan state (`buckets`, seen count and monotonic percent).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetScanner {
    pub buckets: HashMap<String, DatasetBucket>,
    pub seen: u64,
    pub expected_total: u64,
    pub progress: u32,
    #[serde(skip)]
    last_pct: Option<u32>,
}

impl DatasetScanner {
    pub fn new(expected_total: u64) -> Self {
        Self {
            expected_total,
            ..Self::default()
        }
    }

    /// Records one scanned game; returns true when the integer percent changed.
    pub fn observe(&mut self, game: &NormalizedGame) -> bool {
        self.seen += 1;
        let key = crate::dataset_analysis::dataset_bucket_key(game);
        let plies = game.ply_count.unwrap_or(70).max(0) as u64;
        let entry = self.buckets.entry(key).or_default();
        entry.games += 1;
        if is_game_analyzed(&game.moves) {
            entry.analyzed += 1;
        }
        entry.plies += plies;
        let pct = if self.expected_total > 0 {
            ((self.seen as f64 / self.expected_total as f64) * 100.0)
                .floor()
                .min(100.0) as u32
        } else {
            0
        };
        let changed = self.last_pct != Some(pct);
        if changed {
            self.last_pct = Some(pct);
            self.progress = pct;
        }
        changed
    }

    pub fn summary(&self, filters: &DatasetFilters) -> DatasetSummary {
        summarize_dataset_buckets(&self.buckets, filters)
    }

    /// Applies the modal's post-batch update: `analyzed = min(games, analyzed + added)`.
    pub fn apply_analyzed_buckets(&mut self, added: &HashMap<String, u64>) {
        for (key, count) in added {
            let bucket = self.buckets.entry(key.clone()).or_default();
            bucket.analyzed = (bucket.analyzed + *count).min(bucket.games);
        }
    }
}

/// Streams a dataset and folds it into a [`DatasetScanner`] without retaining
/// games. Loader errors are propagated (the modal shows no scan result).
pub fn scan_dataset_buckets<L, E>(
    stream_options: &DatasetStreamOptions,
    load_page: L,
) -> Result<DatasetScanner, E>
where
    L: FnMut(&DatasetPageRequest) -> Result<Vec<NormalizedGame>, E>,
{
    // Expected total is the lastN bound when present (source modal). Without
    // it the caller can pass the database game count separately; use 0 here so
    // progress stays meaningful (0 until count known).
    let expected_total = stream_options.last_n.unwrap_or(0) as u64;
    let mut scanner = DatasetScanner::new(expected_total);
    stream_dataset_games::<_, _, E>(stream_options, None, load_page, |game| {
        scanner.observe(game);
        Ok(())
    })?;
    Ok(scanner)
}

/// Same scan with an explicit expected total (the database's game count).
pub fn scan_dataset_buckets_with_total<L, E>(
    stream_options: &DatasetStreamOptions,
    expected_total: u64,
    mut load_page: L,
    mut on_progress: impl FnMut(u32),
) -> Result<DatasetScanner, E>
where
    L: FnMut(&DatasetPageRequest) -> Result<Vec<NormalizedGame>, E>,
{
    let total = stream_options.last_n.map(u64::from).unwrap_or(expected_total);
    let mut scanner = DatasetScanner::new(total);
    stream_dataset_games::<_, _, E>(stream_options, None, &mut load_page, |game| {
        if scanner.observe(game) {
            on_progress(scanner.progress);
        }
        Ok(())
    })?;
    Ok(scanner)
}

// ---------------------------------------------------------------- progress

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetAnalysisProgress {
    pub total: u64,
    pub completed: u64,
    pub skipped: u64,
    pub failed: u64,
    pub current_label: String,
    pub elapsed_sec: u64,
}

impl DatasetAnalysisProgress {
    pub fn processed(&self) -> u64 {
        self.completed + self.failed + self.skipped
    }

    /// Modal `progressPct`: rounded share of processed + active job progress.
    pub fn progress_pct(&self, active_work: f64) -> u32 {
        if self.total == 0 {
            return 0;
        }
        let value = ((self.processed() as f64 + active_work) / self.total as f64) * 100.0;
        (value + 0.5).floor().clamp(0.0, 100.0) as u32
    }
}

pub fn sum_active_progress(values: impl IntoIterator<Item = f64>) -> f64 {
    values.into_iter().sum()
}

/// Job id format used by the modal: `dataset_{workerId}_{game.id}_{timestamp}`.
pub fn dataset_job_id(worker_id: u32, game_id: i32, timestamp_ms: u64) -> String {
    format!("dataset_{worker_id}_{game_id}_{timestamp_ms}")
}

/// Modal `canStart` expression (without collecting UI widget values).
#[allow(clippy::too_many_arguments)]
pub fn can_start_dataset_analysis(
    running: bool,
    scanning: bool,
    scanned: bool,
    games_to_analyze: u64,
    has_engine: bool,
    split_engines: bool,
    has_variant_engine: bool,
    engines_conflict: bool,
    engine_cannot_analyze_variants: bool,
    feasibility_ok: bool,
) -> bool {
    !running
        && !scanning
        && scanned
        && games_to_analyze > 0
        && has_engine
        && (!split_engines || has_variant_engine)
        && !engines_conflict
        && !engine_cannot_analyze_variants
        && feasibility_ok
}

/// Modal `engineForGame`: split engines picks by standard/variant, otherwise
/// the single selected engine handles everything.
pub fn engine_for_game<'a>(
    game: &NormalizedGame,
    selected_engine: &'a str,
    variant_engine: &'a str,
    split_engines: bool,
) -> &'a str {
    if split_engines {
        if variant_key(Some(&game_variant_name(game))) == "standard" {
            selected_engine
        } else {
            variant_engine
        }
    } else {
        selected_engine
    }
}

// ------------------------------------------------------------------ batch

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetAnalyzeRequest {
    pub job_id: String,
    pub engine_id: String,
    pub go_mode: crate::dataset_analysis::DatasetGoMode,
    pub fen: String,
    pub moves: Vec<String>,
    pub annotate_novelties: bool,
    pub reversed: bool,
    pub engine_options: Vec<coach::model::EngineOption>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetAnalyzeResult {
    pub analysis: Vec<MoveAnalysis>,
    pub engine_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetBatchNotification {
    pub title_key: String,
    pub message_key: String,
    pub completed: u64,
    pub failed: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetBatchReport {
    pub cancelled: bool,
    pub completed: u64,
    pub skipped: u64,
    pub failed: u64,
    pub total: u64,
    pub analyzed_buckets: HashMap<String, u64>,
    pub progress: DatasetAnalysisProgress,
    pub notification: DatasetBatchNotification,
}

impl DatasetBatchReport {
    pub fn apply_to_scanner(&self, scanner: &mut DatasetScanner) {
        scanner.apply_analyzed_buckets(&self.analyzed_buckets);
    }
}

/// Runs the batch analysis sequentially. Read errors end the batch with one
/// failed count (source worker catch); analyzer/writer failures increment
/// `failed` and continue unless cancelled. Progress snapshots are emitted via
/// `on_progress` (and mirrored into an optional [`ProgressStore`]).
pub fn run_dataset_analysis<L, A, W, E>(
    config: &DatasetAnalysisConfig,
    filters: &DatasetFilters,
    stream_options: &DatasetStreamOptions,
    resources: &SystemResources,
    total_games: u64,
    cancel: &CancelToken,
    mut load_page: L,
    mut analyze: A,
    mut write_game: W,
    progress_store: Option<&ProgressStore>,
    on_progress: &mut dyn FnMut(&DatasetAnalysisProgress),
) -> Result<DatasetBatchReport, DatasetPipelineError>
where
    L: FnMut(&DatasetPageRequest) -> Result<Vec<NormalizedGame>, E>,
    A: FnMut(&DatasetAnalyzeRequest) -> Result<DatasetAnalyzeResult, E>,
    W: FnMut(i32, &str) -> Result<(), E>,
{
    if config.engine_id.trim().is_empty() {
        return Err(DatasetPipelineError::NoEngine);
    }
    let feasibility: FeasibilityResult = validate_analysis_resources(
        config.cores_per_analysis as f64,
        config.ram_per_analysis_mb as f64,
        config.parallel_analyses as f64,
        resources,
    );
    if !feasibility.ok {
        return Err(DatasetPipelineError::NotFeasible(
            feasibility.errors.join("; "),
        ));
    }

    let started = Instant::now();
    let mut progress = DatasetAnalysisProgress {
        total: total_games,
        completed: 0,
        skipped: 0,
        failed: 0,
        current_label: STARTING_WORKERS_KEY.to_string(),
        elapsed_sec: 0,
    };
    let emit = |progress: &DatasetAnalysisProgress,
                store: Option<&ProgressStore>,
                on_progress: &mut dyn FnMut(&DatasetAnalysisProgress)| {
        if let Some(store) = store {
            store.update_progress(
                "dataset-analysis".to_string(),
                progress.progress_pct(0.0) as f32,
                false,
            );
        }
        on_progress(progress);
    };
    emit(&progress, progress_store, &mut *on_progress);

    let mut completed = 0u64;
    let mut skipped = 0u64;
    let mut failed = 0u64;
    let mut analyzed_buckets: HashMap<String, u64> = HashMap::new();
    let mut job_sequence = 0u64;
    let mut current_label = STARTING_WORKERS_KEY.to_string();
    progress.current_label = current_label.clone();

    let mut process_game = |game: &NormalizedGame,
                            job_sequence: &mut u64,
                            completed: &mut u64,
                            skipped: &mut u64,
                            failed: &mut u64,
                            analyzed_buckets: &mut HashMap<String, u64>,
                            current_label: &mut String|
     -> bool {
        if cancel.is_cancelled() {
            return false;
        }
        if config.skip_already_analyzed && is_game_analyzed(&game.moves) {
            *skipped += 1;
            progress.skipped = *skipped;
            progress.elapsed_sec = started.elapsed().as_secs();
            emit(&progress, progress_store, &mut *on_progress);
            return true;
        }
        if config.engine_id.trim().is_empty() {
            *failed += 1;
            progress.failed = *failed;
            emit(&progress, progress_store, &mut *on_progress);
            return true;
        }
        let job_id = dataset_job_id(1, game.id, *job_sequence);
        *job_sequence += 1;
        let label = format!(
            "{} vs {}",
            if game.white.is_empty() { "?" } else { &game.white },
            if game.black.is_empty() { "?" } else { &game.black }
        );
        *current_label = label;
        progress.current_label = current_label.clone();
        progress.elapsed_sec = started.elapsed().as_secs();
        emit(&progress, progress_store, &mut *on_progress);

        let ucis = match crate::dataset_analysis::game_mainline_ucis(game) {
            Ok(ucis) => ucis,
            Err(_) => {
                *failed += 1;
                progress.failed = *failed;
                progress.elapsed_sec = started.elapsed().as_secs();
                emit(&progress, progress_store, &mut *on_progress);
                return true;
            }
        };
        if ucis.is_empty() {
            *skipped += 1;
            progress.skipped = *skipped;
            progress.elapsed_sec = started.elapsed().as_secs();
            emit(&progress, progress_store, &mut *on_progress);
            return true;
        }
        if cancel.is_cancelled() {
            return false;
        }
        let tree = match crate::dataset_analysis::parse_game_tree_for_analysis(game) {
            Ok(tree) => tree,
            Err(_) => {
                *failed += 1;
                progress.failed = *failed;
                emit(&progress, progress_store, &mut *on_progress);
                return true;
            }
        };
        let request = DatasetAnalyzeRequest {
            job_id,
            engine_id: config.engine_id.clone(),
            go_mode: config.go_mode.clone(),
            fen: tree.fen(chess_core::GameTree::ROOT),
            moves: ucis.clone(),
            annotate_novelties: false,
            reversed: true,
            engine_options: crate::dataset_analysis::build_engine_uci_options(
                None,
                f64::from(config.cores_per_analysis),
                config.ram_per_analysis_mb as f64,
            ),
        };
        let result = match analyze(&request) {
            Ok(result) => result,
            Err(_) => {
                if cancel.is_cancelled() {
                    return false;
                }
                *failed += 1;
                progress.failed = *failed;
                progress.elapsed_sec = started.elapsed().as_secs();
                emit(&progress, progress_store, &mut *on_progress);
                return true;
            }
        };
        if cancel.is_cancelled() {
            return false;
        }
        if result.analysis.is_empty() {
            *failed += 1;
            progress.failed = *failed;
            progress.elapsed_sec = started.elapsed().as_secs();
            emit(&progress, progress_store, &mut *on_progress);
            return true;
        }
        let updated = match inject_analysis_into_game_pgn(
            game,
            &result.analysis,
            &crate::dataset_analysis::InjectOptions {
                show_variations: config.annotate_variations,
                engine_name: result.engine_name,
            },
        ) {
            Ok(pgn) => pgn,
            Err(_) => {
                if cancel.is_cancelled() {
                    return false;
                }
                *failed += 1;
                progress.failed = *failed;
                progress.elapsed_sec = started.elapsed().as_secs();
                emit(&progress, progress_store, &mut *on_progress);
                return true;
            }
        };
        match write_game(game.id, &updated) {
            Ok(()) => {
                *completed += 1;
                let key = crate::dataset_analysis::dataset_bucket_key(game);
                *analyzed_buckets.entry(key).or_insert(0) += 1;
            }
            Err(_) => {
                *failed += 1;
            }
        }
        progress.completed = *completed;
        progress.failed = *failed;
        progress.elapsed_sec = started.elapsed().as_secs();
        emit(&progress, progress_store, &mut *on_progress);
        true
    };

    enum PipelineStreamError<E> {
        Load(E),
        Stop,
    }
    let stream_result = stream_dataset_games::<_, _, PipelineStreamError<E>>(
        stream_options,
        Some(&|game: &NormalizedGame| matches_dataset_filters(game, filters)),
        |request| load_page(request).map_err(PipelineStreamError::Load),
        |game| {
            if cancel.is_cancelled() {
                return Err(PipelineStreamError::Stop);
            }
            let ok = process_game(
                game,
                &mut job_sequence,
                &mut completed,
                &mut skipped,
                &mut failed,
                &mut analyzed_buckets,
                &mut current_label,
            );
            if ok {
                Ok(())
            } else {
                Err(PipelineStreamError::Stop)
            }
        },
    );
    match stream_result {
        Ok(_) => {}
        Err(PipelineStreamError::Stop) => {}
        Err(PipelineStreamError::Load(_)) => {
            if !cancel.is_cancelled() {
                failed += 1;
            }
        }
    }
    drop(process_game);

    progress.completed = completed;
    progress.skipped = skipped;
    progress.failed = failed;
    progress.elapsed_sec = started.elapsed().as_secs();
    let cancelled = cancel.is_cancelled();
    let notification = DatasetBatchNotification {
        title_key: if cancelled {
            CANCELLED_TITLE_KEY.to_string()
        } else {
            COMPLETE_TITLE_KEY.to_string()
        },
        message_key: if failed > 0 {
            SAVED_GAMES_FAILED_KEY.to_string()
        } else {
            SAVED_GAMES_KEY.to_string()
        },
        completed,
        failed,
    };
    Ok(DatasetBatchReport {
        cancelled,
        completed,
        skipped,
        failed,
        total: total_games,
        analyzed_buckets,
        progress,
        notification,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use db::Outcome;
    use crate::dataset_analysis::DatasetGoMode;
    use coach::model::EngineLine;
    use coach::score::ScoreValue;

    fn game(id: i32, moves: &str) -> NormalizedGame {
        NormalizedGame {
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
            moves: moves.into(),
            time_control: Some("180+0".into()),
            other: None,
        }
    }

    fn config() -> DatasetAnalysisConfig {
        DatasetAnalysisConfig {
            database_file: "dataset.duckdb".into(),
            engine_id: "engine".into(),
            cores_per_analysis: 1,
            ram_per_analysis_mb: 256,
            parallel_analyses: 1,
            go_mode: DatasetGoMode::Time(300),
            skip_already_analyzed: true,
            annotate_variations: false,
        }
    }

    fn resources() -> SystemResources {
        SystemResources {
            cpu_cores: 4,
            total_ram_mb: 8192,
            usable_ram_mb: 6553,
            source: crate::dataset_analysis::ResourceSource::Native,
        }
    }

    #[test]
    fn scanner_tracks_buckets_and_progress() {
        let mut scanner = DatasetScanner::new(2);
        assert!(scanner.observe(&game(1, "1. e4 {[%eval 0.2]} e5 1-0")));
        assert_eq!(scanner.progress, 50);
        assert_eq!(scanner.seen, 1);
        let bucket = scanner.buckets.get("standard|blitz").unwrap();
        assert_eq!(bucket.games, 1);
        assert_eq!(bucket.analyzed, 1);
        assert_eq!(bucket.plies, 10);
        assert!(scanner.observe(&game(2, "1. d4 d5")));
        assert_eq!(scanner.progress, 100);
        let mut added = HashMap::new();
        added.insert("standard|blitz".to_string(), 2u64);
        scanner.apply_analyzed_buckets(&added);
        assert_eq!(scanner.buckets.get("standard|blitz").unwrap().analyzed, 2);
        let summary = scanner.summary(&DatasetFilters::default());
        assert_eq!(summary.total_games, 2);
    }

    #[test]
    fn can_start_matches_modal_conditions() {
        assert!(can_start_dataset_analysis(
            false, false, true, 5, true, true, true, false, false, true
        ));
        assert!(!can_start_dataset_analysis(
            true, false, true, 5, true, false, false, false, false, true
        ));
        assert!(!can_start_dataset_analysis(
            false, false, true, 0, true, false, false, false, false, true
        ));
        assert!(!can_start_dataset_analysis(
            false, false, true, 5, true, true, false, false, false, true
        ));
        assert!(!can_start_dataset_analysis(
            false, false, true, 5, true, true, true, true, false, true
        ));
        assert!(!can_start_dataset_analysis(
            false, false, true, 5, true, true, true, false, true, true
        ));
        assert!(!can_start_dataset_analysis(
            false, false, true, 5, true, true, true, false, false, false
        ));
    }

    #[test]
    fn batch_skips_analyzed_counts_failures_and_cancels() {
        let analyzed_moves = "1. e4 {[%eval 0.2]} e5 1-0";
        let fresh = "1. e4 e5 1-0";
        let fail = "1. d4 d5 1-0";
        let page = vec![
            game(1, analyzed_moves),
            game(2, fresh),
            game(3, fail),
        ];
        let mut progress_events = Vec::new();
        let analysis = vec![
            crate::dataset_analysis::MoveAnalysis {
                best: vec![EngineLine {
                    score: ScoreValue::Cp(20),
                    uci_moves: vec!["e2e4".into()],
                    san_moves: vec!["e4".into()],
                    depth: 10,
                    nodes: 100,
                    nps: 50,
                    multipv: 1,
                    ..EngineLine::default()
                }],
                novelty: false,
                is_sacrifice: false,
            },
            crate::dataset_analysis::MoveAnalysis {
                best: vec![EngineLine {
                    score: ScoreValue::Cp(10),
                    uci_moves: vec!["e7e5".into()],
                    san_moves: vec!["e5".into()],
                    depth: 10,
                    nodes: 100,
                    nps: 50,
                    multipv: 1,
                    ..EngineLine::default()
                }],
                novelty: false,
                is_sacrifice: false,
            },
        ];
        let mut written = Vec::new();
        let token = CancelToken::new();
        let mut loader_calls = 0;
        let report = run_dataset_analysis::<_, _, _, ()>(
            &config(),
            &DatasetFilters::default(),
            &DatasetStreamOptions::default(),
            &resources(),
            3,
            &token,
            |_request| {
                loader_calls += 1;
                Ok(page.clone())
            },
            |request| {
                if request.moves.is_empty() {
                    return Ok(DatasetAnalyzeResult::default());
                }
                // game 3 (d4) fails analysis (empty result)
                if request.moves.first().map(String::as_str) == Some("d2d4") {
                    return Ok(DatasetAnalyzeResult::default());
                }
                Ok(DatasetAnalyzeResult {
                    analysis: analysis.clone(),
                    engine_name: Some("Stockfish".into()),
                })
            },
            |id, pgn| {
                written.push((id, pgn.to_string()));
                Ok(())
            },
            None,
            &mut |progress| progress_events.push(progress.clone()),
        )
        .unwrap();
        assert_eq!(loader_calls, 1);
        assert_eq!(report.skipped, 1);
        assert_eq!(report.completed, 1);
        assert_eq!(report.failed, 1);
        assert_eq!(report.total, 3);
        assert!(!report.cancelled);
        assert_eq!(written.len(), 1);
        assert_eq!(written[0].0, 2);
        assert!(written[0].1.contains("[%wbDepth 10]"));
        assert_eq!(report.analyzed_buckets.get("standard|blitz"), Some(&1));
        assert_eq!(report.notification.title_key, COMPLETE_TITLE_KEY);
        assert_eq!(report.notification.message_key, SAVED_GAMES_FAILED_KEY);
        assert!(progress_events.len() >= 4);
        assert_eq!(report.progress.completed, 1);
    }

    #[test]
    fn batch_cancellation_keeps_completed_and_stops() {
        let token = CancelToken::new();
        let cancel_clone = token.clone();
        let mut analyzed = 0;
        let result = run_dataset_analysis::<_, _, _, ()>(
            &config(),
            &DatasetFilters::default(),
            &DatasetStreamOptions::default(),
            &resources(),
            2,
            &token,
            |_| Ok(vec![game(1, "1. e4 e5 1-0"), game(2, "1. d4 d5 1-0")]),
            |_| {
                analyzed += 1;
                cancel_clone.cancel();
                Ok(DatasetAnalyzeResult {
                    analysis: vec![crate::dataset_analysis::MoveAnalysis {
                        best: vec![EngineLine {
                            score: ScoreValue::Cp(20),
                            uci_moves: vec!["e2e4".into()],
                            san_moves: vec!["e4".into()],
                            depth: 10,
                            ..EngineLine::default()
                        }],
                        novelty: false,
                        is_sacrifice: false,
                    }],
                    engine_name: None,
                })
            },
            |_, _| Ok(()),
            None,
            &mut |_| {},
        )
        .unwrap();
        assert!(result.cancelled);
        assert_eq!(result.completed, 0);
        assert_eq!(analyzed, 1);
        assert_eq!(result.notification.title_key, CANCELLED_TITLE_KEY);
    }

    #[test]
    fn job_ids_and_progress_pct_match_source() {
        assert_eq!(dataset_job_id(2, 42, 123), "dataset_2_42_123");
        let progress = DatasetAnalysisProgress {
            total: 10,
            completed: 2,
            skipped: 1,
            failed: 1,
            current_label: String::new(),
            elapsed_sec: 0,
        };
        assert_eq!(progress.processed(), 4);
        assert_eq!(progress.progress_pct(1.0), 50);
        assert_eq!(sum_active_progress([0.25, 0.5]), 0.75);
        assert_eq!(engine_for_game(&game(1, ""), "std", "var", true), "std");
        let variant_game = game(2, "");
        let mut g = variant_game;
        g.other = Some([("Variant".into(), "Atomic".into())].into());
        assert_eq!(engine_for_game(&g, "std", "var", true), "var");
    }
}
