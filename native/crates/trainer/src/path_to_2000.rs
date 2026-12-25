//! Path to 2000 (Lucas Chess): 6 levels, each a 64-cell campaign board with
//! openings, tactics, endings and mini-game tasks, plus transport board state.

use chess_core::GamePosition;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::formats::{OpeningLine, parse_fns};
pub use crate::formats::parse_opening_lines;
use crate::lines::{
    find_mate_line_default, legal_line, play_uci, solution_to_uci, uci_line_to_san,
};
use crate::progress::{
    TaskProgress, TaskProgressMap, record_task_attempt, task_done as progress_task_done,
};

pub use crate::lines::{
    find_mate_line, pick_defender_move, strip_variations,
};

pub const DATA_ROOT: &str = "/training/path-to-2000";
pub const LEVEL_COUNT: u32 = 6;
pub const UNLOCK_THRESHOLD: u32 = 60;
pub const TASK_MIX_OPENINGS: usize = 8;
pub const TASK_MIX_PUZZLES: usize = 12;
pub const TASK_MIX_ENDINGS: usize = 6;
pub const PLANNED_TASKS_PER_LEVEL: usize = 26;
pub const FEN_START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

pub const LEVEL_NAMES: [&str; 6] = [
    "Beginner",
    "Amateur",
    "Club player",
    "Tournament player",
    "Candidate master",
    "Expert",
];

pub const LEVEL_ICONS: [&str; 6] = [
    "run.svg",
    "miniatura.svg",
    "finales.svg",
    "bateria.svg",
    "doma.svg",
    "certificado.svg",
];

pub const TRANSPORT_HORSE_COST: u32 = 3;
pub const TRANSPORT_BISHOP_COST: u32 = 4;
pub const TRANSPORT_ROOK_COST: u32 = 5;
pub const INITIAL_CREDITS: u32 = 10;

pub fn icon_for_kind(kind: PathTaskKind) -> &'static str {
    match kind {
        PathTaskKind::Opening | PathTaskKind::Unscramble => "unscramblemoves.svg",
        PathTaskKind::Ending => "finales.svg",
        PathTaskKind::Tamer
        | PathTaskKind::Puzzle
        | PathTaskKind::Lights
        | PathTaskKind::Exit => "turnonlights.svg",
        PathTaskKind::Miniature => "miniatura.svg",
        PathTaskKind::Play => "play.svg",
        PathTaskKind::Replay => "replay.svg",
        PathTaskKind::Coordinates => "coordinates.svg",
        PathTaskKind::Writing => "escribir.svg",
    }
}

pub fn task_icon(task: &PathTask) -> &'static str {
    icon_for_kind(task.kind)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PathTaskKind {
    Opening,
    Puzzle,
    Ending,
    Play,
    Replay,
    Tamer,
    Miniature,
    Coordinates,
    Writing,
    Unscramble,
    Lights,
    Exit,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathPlayer {
    pub name: String,
    pub date: String,
    pub rating: f64,
    pub style: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathTask {
    pub id: String,
    pub kind: PathTaskKind,
    pub level: u32,
    pub start_fen: String,
    pub prefix: Vec<String>,
    pub solution: Vec<String>,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CellStatus {
    Pending,
    Open,
    Solved,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CellState {
    pub cell_id: u8,
    pub task: Option<PathTask>,
    pub status: CellStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransportKind {
    Horse,
    Bishop,
    Rook,
}

impl TransportKind {
    pub const fn cost(self) -> u32 {
        match self {
            TransportKind::Horse => TRANSPORT_HORSE_COST,
            TransportKind::Bishop => TRANSPORT_BISHOP_COST,
            TransportKind::Rook => TRANSPORT_ROOK_COST,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransportState {
    pub credits: u32,
    pub active: TransportKind,
}

impl Default for TransportState {
    fn default() -> Self {
        Self {
            credits: INITIAL_CREDITS,
            active: TransportKind::Horse,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathLevel {
    pub number: u32,
    pub name: String,
    pub icon: String,
    pub sparring: PathPlayer,
    pub tasks: Vec<PathTask>,
    pub cells: Vec<CellState>,
    pub exits: (u8, u8),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathCampaign {
    pub levels: Vec<PathLevel>,
}

pub fn level_name(level: u32) -> &'static str {
    LEVEL_NAMES
        .get(level.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("Level")
}

pub fn level_icon(level: u32) -> &'static str {
    LEVEL_ICONS
        .get(level.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("run.svg")
}

pub fn default_sparring(level: u32) -> PathPlayer {
    PathPlayer {
        name: format!("Sparring {}", level_name(level)),
        date: "1970-01-01".to_owned(),
        rating: 800.0 + (level as f64 - 1.0) * 200.0,
        style: "balanced".to_owned(),
    }
}

pub fn level_unlocked(level: u32, progress: &TaskProgressMap) -> bool {
    if level <= 1 {
        return true;
    }
    let prev = (level - 1).to_string();
    progress
        .get(&prev)
        .map(|p| completion_percent(p) >= UNLOCK_THRESHOLD)
        .unwrap_or(false)
}

pub fn completion_percent(progress: &TaskProgress) -> u32 {
    // Path uses score as 0..100 progress points when recorded by host.
    (progress.score.max(0.0) as u32).min(100)
}

pub fn is_task_done(progress: &TaskProgressMap, task_id: &str) -> bool {
    progress.get(task_id).is_some_and(progress_task_done)
}

pub fn record_task(progress: &mut TaskProgressMap, task_id: &str, score: f64) {
    record_task_attempt(progress, task_id, score, None);
}

/// Board transport legality/cost.
pub fn transport_cost(kind: TransportKind) -> u32 {
    kind.cost()
}

pub fn is_legal_transport_move(kind: TransportKind, from: u8, to: u8) -> bool {
    let (fx, fy) = ((from % 8) as i8, (from / 8) as i8);
    let (tx, ty) = ((to % 8) as i8, (to / 8) as i8);
    let (dx, dy) = ((tx - fx).abs(), (ty - fy).abs());
    match kind {
        TransportKind::Horse => (dx == 1 && dy == 2) || (dx == 2 && dy == 1),
        TransportKind::Bishop => dx == dy && dx > 0,
        TransportKind::Rook => (dx == 0) != (dy == 0),
    }
}

pub fn can_use_transport(state: &TransportState, from: u8, to: u8) -> bool {
    state.credits >= state.active.cost() && is_legal_transport_move(state.active, from, to)
}

pub fn parse_players_csv(text: &str) -> Vec<PathPlayer> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split(',');
        let Some(name) = parts.next() else { continue };
        let Some(date) = parts.next() else { continue };
        let Some(rating) = parts.next() else { continue };
        let style = parts.next().unwrap_or("balanced");
        let Ok(rating) = rating.trim().parse::<f64>() else { continue };
        out.push(PathPlayer {
            name: name.trim().to_owned(),
            date: date.trim().to_owned(),
            rating,
            style: style.trim().to_owned(),
        });
    }
    out
}

pub fn build_path_task(
    id: impl Into<String>,
    kind: PathTaskKind,
    level: u32,
    start_fen: impl Into<String>,
    label: impl Into<String>,
    solution: Vec<String>,
) -> PathTask {
    let start_fen = start_fen.into();
    let prefix = Vec::new();
    PathTask {
        id: id.into(),
        kind,
        level,
        start_fen,
        prefix,
        solution,
        label: label.into(),
        hint: None,
        prompt: None,
        data: None,
    }
}

/// Builds a minimal campaign skeleton from supplied tasks per level.
/// Hosts can replace/extend task generation; this keeps shape/transport stable.
pub fn build_campaign(level_tasks: Vec<Vec<PathTask>>, players: &[PathPlayer]) -> PathCampaign {
    let mut levels = Vec::new();
    for level in 1..=LEVEL_COUNT {
        let tasks = level_tasks
            .get((level - 1) as usize)
            .cloned()
            .unwrap_or_default();
        let sparring = players
            .get((level - 1) as usize)
            .cloned()
            .unwrap_or_else(|| default_sparring(level));
        let mut cells = Vec::with_capacity(64);
        for cell_id in 0..64u8 {
            let task = tasks.get(cell_id as usize).cloned();
            let status = if cell_id == 0 { CellStatus::Open } else { CellStatus::Pending };
            cells.push(CellState { cell_id, task, status });
        }
        levels.push(PathLevel {
            number: level,
            name: level_name(level).to_owned(),
            icon: level_icon(level).to_owned(),
            sparring,
            tasks,
            cells,
            exits: (56, 63),
        });
    }
    PathCampaign { levels }
}

pub fn load_progress_map(value: &Value) -> TaskProgressMap {
    serde_json::from_value(value.clone()).unwrap_or_default()
}

pub fn save_progress_map(progress: &TaskProgressMap) -> Value {
    serde_json::to_value(progress).unwrap_or_else(|_| Value::Object(Default::default()))
}

/// Convenience wrapper matching older call sites.
pub fn transport_cost_for(kind: TransportKind) -> u32 {
    transport_cost(kind)
}

pub fn parse_opening_line_structs(text: &str) -> Vec<OpeningLine> {
    parse_opening_lines(text)
}

pub fn play_uci_fen(fen: &str, uci: &str) -> Option<String> {
    play_uci(fen, uci)
}
