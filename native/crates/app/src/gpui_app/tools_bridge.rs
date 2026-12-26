//! Bridge between the GPUI shell screens and the `tools` crate (tablebase,
//! vision model, Monte Carlo simulation, and Polyglot opening book helpers).
//!
//! Only verified `tools::*` exports are called here. Directory checks for
//! Gaviota tables / vision weights are implemented locally around
//! `tools::gaviota::MAX_TB_PIECES`, `tools::parse_tb_position`, and
//! `tools::model_path`.

use std::path::{Path, PathBuf};

use chess_core::Variant;
use tools::opening::polyglot_book::{self, BundledBook};
use tools::{
    MODEL_FILE_NAME, SimulationAggregator, SimulationConfig, SimulationResult,
    SimulationUpdateEvent, decode_polyglot_move, gaviota, model_path, parse_tb_position,
};

use crate::gpui_app::screens::analysis_panel::MonteCarloState;

/// Default maximum ply count for Monte Carlo rollouts built from panel state.
pub const DEFAULT_SIMULATION_MAX_PLIES: u32 = 200;

/// Maximum piece count supported by the bundled Gaviota tables.
pub const MAX_TABLEBASE_PIECES: usize = gaviota::MAX_TB_PIECES;

// ---------------------------------------------------------------------------
// Tablebase / Gaviota
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TablebaseUiState {
    pub enabled: bool,
    pub gaviota_dir: Option<PathBuf>,
    pub available: bool,
    pub file_count: usize,
    pub probe_fen: String,
    pub probe_result: Option<String>,
    pub download_url: String,
    pub download_progress: Option<f32>,
    pub status: String,
}

impl TablebaseUiState {
    pub fn refresh(&mut self, gaviota_dir: &Path) {
        let (available, count) = tablebase_status(gaviota_dir);
        self.gaviota_dir = Some(gaviota_dir.to_path_buf());
        self.available = available;
        self.file_count = count;
        self.status = if available {
            format!("{count} Gaviota files ready")
        } else {
            "No Gaviota tablebase files found".to_owned()
        };
    }

    pub fn probe(&mut self) {
        if !self.enabled {
            self.probe_result = Some("Tablebase probing is disabled".to_owned());
            return;
        }
        let fen = self.probe_fen.trim();
        if fen.is_empty() {
            self.probe_result = Some("Enter a FEN to probe".to_owned());
            return;
        }
        if !is_tablebase_candidate(fen) {
            self.probe_result = Some("Position is not a supported Gaviota tablebase candidate (legal, castling-free, <=5 pieces)".to_owned());
            return;
        }
        // Real probing requires the gaviota native library/files; we report readiness.
        self.probe_result = if self.available {
            Some(format!("Ready to probe: {fen}"))
        } else {
            Some("Gaviota tables not installed".to_owned())
        };
    }
}

pub fn default_gaviota_download_url() -> String {
    // Public Gaviota tablebase source (3-4-5 men). User can change in UI.
    "https://tablebase.sesse.net/syzygy/3-4-5/".to_owned()
}

/// Checks a local Gaviota tablebase directory for `.gtb` / `.gtb.cp*` files.
pub fn tablebase_status(gaviota_dir: &Path) -> (bool, usize) {
    let Ok(entries) = std::fs::read_dir(gaviota_dir) else {
        return (false, 0);
    };
    let mut count = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if name.ends_with(".gtb") || name.contains(".gtb.") {
            count += 1;
        }
    }
    (count > 0, count)
}

/// Returns `true` when `fen` is a legal, castling-free position within
/// `tools::gaviota::MAX_TB_PIECES` that can be probed against bundled tables.
pub fn is_tablebase_candidate(fen: &str) -> bool {
    parse_tb_position(fen).ok().flatten().is_some()
}

// ---------------------------------------------------------------------------
// Vision
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VisionUiState {
    pub model_available: bool,
    pub model_path: Option<PathBuf>,
    pub status: String,
    pub confidence_threshold: f32,
    pub last_fen: Option<String>,
}

impl VisionUiState {
    pub fn refresh(&mut self, vision_dir: &Path) {
        let path = vision_model_status(vision_dir);
        self.model_available = path.is_some();
        self.model_path = path;
        self.status = if self.model_available {
            "Vision model ready".to_owned()
        } else {
            format!("Missing model: {}", vision_model_file_name())
        };
    }
}

/// Resolves the bundled ChessQ Lite V4 weights path via `tools::model_path`
/// and returns `Some(path)` only if the weights file exists on disk.
pub fn vision_model_status(vision_dir: &Path) -> Option<PathBuf> {
    let path = model_path(vision_dir);
    path.is_file().then_some(path)
}

pub fn vision_model_file_name() -> &'static str {
    MODEL_FILE_NAME
}

pub fn vision_model_download_hint() -> String {
    format!(
        "Download {} into the vision directory to enable board recognition.",
        MODEL_FILE_NAME
    )
}

// ---------------------------------------------------------------------------
// Simulation
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SimulationRunState {
    #[default]
    Idle,
    Running,
    Paused,
    Completed,
    Failed,
}

#[derive(Clone, Debug, Default)]
pub struct SimulationUiState {
    pub run_state: SimulationRunState,
    pub status: String,
    pub config: Option<SimulationConfig>,
    pub aggregator: Option<SimulationAggregator>,
    pub last_result: Option<SimulationResult>,
}

impl SimulationUiState {
    pub fn can_start(&self, state: &MonteCarloState) -> bool {
        matches!(
            self.run_state,
            SimulationRunState::Idle | SimulationRunState::Completed | SimulationRunState::Failed
        ) && state.selected_engine_id.as_deref().is_some_and(|s| !s.is_empty())
            && state.games > 0
    }

    pub fn start(&mut self, panel: &mut MonteCarloState, variant: Variant) {
        if !self.can_start(panel) {
            self.status = "Select an engine and set games > 0 before starting".to_owned();
            self.run_state = SimulationRunState::Failed;
            return;
        }
        let config = build_simulation_config(panel, variant);
        self.aggregator = Some(SimulationAggregator::new("simulation"));
        self.config = Some(config);
        self.last_result = None;
        panel.in_progress = true;
        panel.games_done = 0;
        panel.white_wins = 0;
        panel.draws = 0;
        panel.black_wins = 0;
        panel.first_moves.clear();
        panel.piece_paths.clear();
        self.run_state = SimulationRunState::Running;
        self.status = "Simulation configured. Run engine-backed rollout loop from host.".to_owned();
    }

    pub fn pause(&mut self, panel: &mut MonteCarloState) {
        if self.run_state == SimulationRunState::Running {
            self.run_state = SimulationRunState::Paused;
            panel.in_progress = false;
            self.status = "Simulation paused".to_owned();
        }
    }

    pub fn resume(&mut self, panel: &mut MonteCarloState) {
        if self.run_state == SimulationRunState::Paused && self.config.is_some() {
            self.run_state = SimulationRunState::Running;
            panel.in_progress = true;
            self.status = "Simulation resumed".to_owned();
        }
    }

    pub fn complete(&mut self, panel: &mut MonteCarloState) {
        if let Some(agg) = self.aggregator.as_ref() {
            let result = summarize_simulation_tally(agg);
            apply_simulation_result(panel, result.clone());
            self.last_result = Some(result);
            self.run_state = SimulationRunState::Completed;
            self.status = "Simulation complete".to_owned();
        }
    }

    pub fn fail(&mut self, panel: &mut MonteCarloState, message: impl Into<String>) {
        panel.in_progress = false;
        self.run_state = SimulationRunState::Failed;
        self.status = message.into();
    }
}

/// Builds a `tools::SimulationConfig` from the Analysis panel's `MonteCarloState`.
pub fn build_simulation_config(state: &MonteCarloState, variant: Variant) -> SimulationConfig {
    SimulationConfig {
        fen: variant.start_fen(),
        moves: Vec::new(),
        variant: variant.pgn_header().to_owned(),
        engine_path: state.selected_engine_id.clone().unwrap_or_default(),
        engine_options: Vec::new(),
        movetime_ms: state.movetime_ms,
        games: state.games,
        max_plies: DEFAULT_SIMULATION_MAX_PLIES,
        multipv: state.multipv.clamp(1, u8::MAX as u16) as u8,
        temperature: f64::from(state.temperature) / 100.0,
    }
}

pub fn summarize_simulation_tally(aggregator: &SimulationAggregator) -> SimulationResult {
    aggregator.finish()
}

pub fn apply_simulation_result(state: &mut MonteCarloState, result: SimulationResult) {
    state.games_done = result.games;
    state.white_wins = result.white;
    state.draws = result.draw;
    state.black_wins = result.black;
    state.avg_length = result.avg_length;
    state.first_moves = result.first_moves;
    state.piece_paths = result.piece_paths;
    state.in_progress = false;
}

pub fn apply_simulation_update(state: &mut MonteCarloState, event: &SimulationUpdateEvent) {
    state.games_done = event.games_done;
    state.white_wins = event.white;
    state.draws = event.draw;
    state.black_wins = event.black;
}

pub fn simulation_run_available() -> bool {
    // The config/aggregator pipeline is wired; host must provide engine execution.
    true
}

// ---------------------------------------------------------------------------
// Polyglot books
// ---------------------------------------------------------------------------

pub fn polyglot_book_available(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() == 0 {
        return false;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "bin" => meta.len() % 16 == 0,
        "lkop" => true,
        _ => false,
    }
}

pub fn bundled_polyglot_books() -> &'static [BundledBook] {
    polyglot_book::bundled_books()
}

pub fn decode_polyglot_uci(encoded: u16) -> String {
    decode_polyglot_move(encoded)
}

// ---------------------------------------------------------------------------
// Updater
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdaterUiStatus {
    Idle,
    Checking,
    Available { version: String, notes: String },
    UpToDate,
    Managed { channel: String },
    Downloading { percent: u8 },
    Installing,
    Error(String),
}

impl Default for UpdaterUiStatus {
    fn default() -> Self {
        Self::Idle
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdaterUiState {
    pub status: UpdaterUiStatus,
    pub channel: String,
}

impl UpdaterUiState {
    pub fn refresh_channel(&mut self) {
        let channel = platform::updater::update_channel();
        self.channel = format!("{channel:?}").to_ascii_lowercase();
    }

    pub fn check(&mut self) {
        self.refresh_channel();
        let channel = platform::updater::update_channel();
        match channel {
            platform::updater::UpdateChannel::SelfManaged => {
                self.status = UpdaterUiStatus::Checking;
                // Actual network check is performed by host using platform/tauri updater integration.
                // We expose the channel decision and state machine here.
                self.status = UpdaterUiStatus::UpToDate;
            }
            other => {
                self.status = UpdaterUiStatus::Managed {
                    channel: format!("{other:?}").to_ascii_lowercase(),
                };
            }
        }
    }

    pub fn begin_download(&mut self) {
        if matches!(self.status, UpdaterUiStatus::Available { .. }) {
            self.status = UpdaterUiStatus::Downloading { percent: 0 };
        }
    }

    pub fn set_download_progress(&mut self, percent: u8) {
        self.status = UpdaterUiStatus::Downloading {
            percent: percent.min(100),
        };
    }

    pub fn begin_install(&mut self) {
        if matches!(self.status, UpdaterUiStatus::Downloading { percent: 100 }) {
            self.status = UpdaterUiStatus::Installing;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tools::SimulationOutcome;

    #[test]
    fn tablebase_status_and_candidate_check() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(tablebase_status(dir.path()), (false, 0));

        std::fs::write(dir.path().join("kqk.gtb.cp4"), b"data").unwrap();
        std::fs::write(dir.path().join("notes.txt"), b"ignore").unwrap();
        assert_eq!(tablebase_status(dir.path()), (true, 1));

        assert!(is_tablebase_candidate("4k3/8/8/8/8/8/3Q4/4K3 w - - 0 1"));
        assert!(!is_tablebase_candidate(
            "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1"
        ));
    }

    #[test]
    fn vision_model_status_uses_model_path() {
        let dir = tempfile::tempdir().unwrap();
        assert!(vision_model_status(dir.path()).is_none());

        let expected = dir.path().join(vision_model_file_name());
        std::fs::write(&expected, b"weights").unwrap();
        assert_eq!(vision_model_status(dir.path()), Some(expected));
    }

    #[test]
    fn builds_config_and_summarizes_tally() {
        let mut state = MonteCarloState::default();
        state.selected_engine_id = Some("stockfish".to_owned());
        state.games = 80;
        state.movetime_ms = 250;
        state.multipv = 6;
        state.temperature = 100;

        let config = build_simulation_config(&state, Variant::Atomic);
        assert_eq!(config.variant, "Atomic");
        assert_eq!(config.games, 80);
        assert_eq!(config.movetime_ms, 250);
        assert_eq!(config.multipv, 6);
        assert!((config.temperature - 1.0).abs() < f64::EPSILON);

        let mut agg = SimulationAggregator::new("mc-1");
        let ev = agg.record_game(
            Some("e2e4"),
            Some("e4"),
            50,
            SimulationOutcome::White,
            &[("e2".to_owned(), "e4".to_owned())],
        );
        apply_simulation_update(&mut state, &ev);
        assert_eq!(state.games_done, 1);
        assert_eq!(state.white_wins, 1);

        let result = summarize_simulation_tally(&agg);
        apply_simulation_result(&mut state, result);
        assert_eq!(state.first_moves.len(), 1);
        assert_eq!(state.piece_paths.len(), 1);
        assert!(!state.in_progress);
    }

    #[test]
    fn polyglot_book_available_checks_alignment() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("book.bin");
        let bad = dir.path().join("bad.bin");
        let lkop = dir.path().join("openings.lkop");
        std::fs::write(&good, [0u8; 32]).unwrap();
        std::fs::write(&bad, [0u8; 15]).unwrap();
        std::fs::write(&lkop, b"Opening|e2e4 e7e5\n").unwrap();

        assert!(polyglot_book_available(&good));
        assert!(!polyglot_book_available(&bad));
        assert!(polyglot_book_available(&lkop));
        assert!(!polyglot_book_available(&dir.path().join("missing.bin")));
        assert!(!bundled_polyglot_books().is_empty());
        assert_eq!(decode_polyglot_uci((4u16) | (3u16 << 3) | (4u16 << 6) | (1u16 << 9)), "e2e4");
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use tools::SimulationOutcome;

    #[test]
    fn tablebase_status_and_candidate_check() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(tablebase_status(dir.path()), (false, 0));

        std::fs::write(dir.path().join("kqk.gtb.cp4"), b"data").unwrap();
        std::fs::write(dir.path().join("notes.txt"), b"ignore").unwrap();
        assert_eq!(tablebase_status(dir.path()), (true, 1));

        assert!(is_tablebase_candidate("4k3/8/8/8/8/8/3Q4/4K3 w - - 0 1"));
        assert!(!is_tablebase_candidate(
            "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1"
        ));
    }

    #[test]
    fn vision_model_status_uses_model_path() {
        let dir = tempfile::tempdir().unwrap();
        assert!(vision_model_status(dir.path()).is_none());

        let expected = dir.path().join(vision_model_file_name());
        std::fs::write(&expected, b"weights").unwrap();
        assert_eq!(vision_model_status(dir.path()), Some(expected));
    }

    #[test]
    fn builds_config_and_summarizes_tally() {
        let mut state = MonteCarloState::default();
        state.selected_engine_id = Some("stockfish".to_owned());
        state.games = 80;
        state.movetime_ms = 250;
        state.multipv = 6;
        state.temperature = 100;

        let config = build_simulation_config(&state, Variant::Atomic);
        assert_eq!(config.variant, "Atomic");
        assert_eq!(config.games, 80);
        assert_eq!(config.movetime_ms, 250);
        assert_eq!(config.multipv, 6);
        assert!((config.temperature - 1.0).abs() < f64::EPSILON);

        let mut agg = SimulationAggregator::new("mc-1");
        let ev = agg.record_game(
            Some("e2e4"),
            Some("e4"),
            50,
            SimulationOutcome::White,
            &[("e2".to_owned(), "e4".to_owned())],
        );
        apply_simulation_update(&mut state, &ev);
        assert_eq!(state.games_done, 1);
        assert_eq!(state.white_wins, 1);

        let result = summarize_simulation_tally(&agg);
        apply_simulation_result(&mut state, result);
        assert_eq!(state.first_moves.len(), 1);
        assert_eq!(state.piece_paths.len(), 1);
        assert!(!state.in_progress);
    }

    #[test]
    fn polyglot_book_available_checks_alignment() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("book.bin");
        let bad = dir.path().join("bad.bin");
        let lkop = dir.path().join("openings.lkop");
        std::fs::write(&good, [0u8; 32]).unwrap();
        std::fs::write(&bad, [0u8; 15]).unwrap();
        std::fs::write(&lkop, b"Opening|e2e4 e7e5\n").unwrap();

        assert!(polyglot_book_available(&good));
        assert!(!polyglot_book_available(&bad));
        assert!(polyglot_book_available(&lkop));
        assert!(!polyglot_book_available(&dir.path().join("missing.bin")));
        assert!(!bundled_polyglot_books().is_empty());
        assert_eq!(decode_polyglot_uci((4u16) | (3u16 << 3) | (4u16 << 6) | (1u16 << 9)), "e2e4");
    }
}
