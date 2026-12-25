//! Path to 2000 (Lucas Chess): 6 levels, each a 64-cell campaign board with
//! openings, tactics, endings and mini-game tasks, plus transport board state.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::formats::OpeningLine;
pub use crate::formats::parse_opening_lines;
use chess_core::{GamePosition, Role};
use crate::lines::play_uci;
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
    progress.best.min(100)
}

pub fn is_task_done(progress: &TaskProgressMap, task_id: &str) -> bool {
    progress_task_done(progress, task_id)
}

pub fn record_task(progress: &mut TaskProgressMap, task_id: &str, score: f64) {
    let correct = score >= 1.0;
    record_task_attempt(progress, task_id, correct, 0);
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

// ------------------------------------------------------------------ runner state

pub const PATH_MESSAGE_WRONG_MOVE: &str = "PathTo2000.WrongMove";
pub const PATH_MESSAGE_STALEMATE: &str = "PathTo2000.Stalemate";
pub const PATH_MESSAGE_MATED: &str = "PathTo2000.Mated";
pub const PATH_MESSAGE_SOLVED: &str = "PathTo2000.Solved";
pub const PATH_MESSAGE_HINT_FALLBACK: &str = "PathTo2000.HintFallback";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathRunState {
    pub fen: String,
    pub index: usize,
    pub last_move: Option<String>,
    pub errors: u32,
    pub solved: bool,
    pub message: Option<String>,
    pub hint: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathMoveOutcome {
    Ignored,
    Wrong,
    Accepted,
    NeedsDefense,
    NeedsSolutionReply,
    Solved,
    Stalemate,
    Mated,
}

pub fn is_path_line_task(kind: PathTaskKind) -> bool {
    matches!(
        kind,
        PathTaskKind::Opening
            | PathTaskKind::Play
            | PathTaskKind::Replay
            | PathTaskKind::Miniature
            | PathTaskKind::Unscramble
            | PathTaskKind::Writing
    )
}

pub fn is_path_puzzle_task(kind: PathTaskKind) -> bool {
    matches!(kind, PathTaskKind::Puzzle | PathTaskKind::Tamer)
}

pub fn is_path_coord_task(kind: PathTaskKind) -> bool {
    matches!(kind, PathTaskKind::Coordinates | PathTaskKind::Lights)
}

fn initial_board(task: &PathTask) -> (String, usize) {
    let mut fen = task.start_fen.clone();
    let mut index = 0usize;
    for uci in &task.prefix {
        let Some(next) = play_uci(&fen, uci) else {
            break;
        };
        fen = next;
        index += 1;
    }
    (fen, index)
}

pub fn create_path_run(task: &PathTask) -> PathRunState {
    let (fen, index) = initial_board(task);
    PathRunState {
        fen,
        index,
        last_move: task.prefix.last().cloned(),
        errors: 0,
        solved: false,
        message: None,
        hint: None,
    }
}

/// Mirrors the TS `expectedMove` helper (note: in line tasks every solution
/// ply, in puzzles only even plies).
pub fn path_expected_move(task: &PathTask, run: &PathRunState) -> Option<String> {
    if is_path_coord_task(task.kind) || is_path_line_task(task.kind) {
        return task.solution.get(run.index).cloned();
    }
    if run.index % 2 != 0 {
        return None;
    }
    task.solution.get(run.index).cloned()
}

pub fn path_can_user_move(task: &PathTask, run: &PathRunState) -> bool {
    if run.solved {
        return false;
    }
    if is_path_coord_task(task.kind) || is_path_line_task(task.kind) {
        return run.index < task.solution.len();
    }
    if is_path_puzzle_task(task.kind) {
        return run.index < task.solution.len() && run.index % 2 == 0;
    }
    let user_color = GamePosition::from_fen(&task.start_fen)
        .map(|pos| pos.turn())
        .unwrap_or(chess_core::Color::White);
    GamePosition::from_fen(&run.fen)
        .map(|pos| pos.turn() == user_color)
        .unwrap_or(false)
}

fn move_from_squares(fen: &str, from: &str, to: &str) -> Option<String> {
    let mut pos = GamePosition::from_fen(fen).ok()?;
    let from_sq = from.parse::<chess_core::Square>().ok()?;
    let to_sq = to.parse::<chess_core::Square>().ok()?;
    let piece = pos.piece_at(from_sq)?;
    let last_rank = if pos.turn().is_white() { b'8' } else { b'1' };
    let promotion = if piece.role == Role::Pawn
        && to.as_bytes().get(1) == Some(&last_rank)
    {
        "q"
    } else {
        ""
    };
    let uci = format!("{from_sq}{to_sq}{promotion}");
    let mv = pos.parse_uci(&uci).ok()?;
    if !pos.is_legal(mv) {
        return None;
    }
    Some(pos.uci(mv))
}

pub fn path_handle_move(
    task: &PathTask,
    run: &mut PathRunState,
    from: &str,
    to: &str,
    engine_available: bool,
) -> PathMoveOutcome {
    if !path_can_user_move(task, run) {
        return PathMoveOutcome::Ignored;
    }
    if is_path_coord_task(task.kind) {
        let picked = to.to_lowercase();
        let expected = task
            .solution
            .get(run.index)
            .map(|s| s.to_lowercase())
            .unwrap_or_default();
        if picked != expected {
            run.errors = run.errors.saturating_add(1);
            run.message = Some(PATH_MESSAGE_WRONG_MOVE.to_owned());
            return PathMoveOutcome::Wrong;
        }
        run.index += 1;
        run.last_move = Some(picked);
        run.message = None;
        if run.index >= task.solution.len() {
            run.solved = true;
            run.message = Some(PATH_MESSAGE_SOLVED.to_owned());
            return PathMoveOutcome::Solved;
        }
        return PathMoveOutcome::Accepted;
    }
    let Some(uci) = move_from_squares(&run.fen, from, to) else {
        return PathMoveOutcome::Ignored;
    };
    let strict = is_path_line_task(task.kind)
        || is_path_puzzle_task(task.kind)
        || (task.kind == PathTaskKind::Ending
            && !task.solution.is_empty()
            && !engine_available);
    let expected = path_expected_move(task, run);
    if strict && expected.as_deref().is_some_and(|exp| exp != uci) {
        run.errors = run.errors.saturating_add(1);
        run.message = Some(PATH_MESSAGE_WRONG_MOVE.to_owned());
        if run.errors >= 2 {
            run.hint = expected;
        }
        return PathMoveOutcome::Wrong;
    }
    let Some(next_fen) = play_uci(&run.fen, &uci) else {
        return PathMoveOutcome::Ignored;
    };
    let Ok(child) = GamePosition::from_fen(&next_fen) else {
        return PathMoveOutcome::Ignored;
    };
    run.message = None;
    run.hint = None;
    run.last_move = Some(uci);
    let next_index = run.index + 1;
    if child.is_checkmate() {
        run.fen = next_fen;
        run.index = next_index;
        run.solved = true;
        run.message = Some(PATH_MESSAGE_SOLVED.to_owned());
        return PathMoveOutcome::Solved;
    }
    if child.is_stalemate() {
        run.message = Some(PATH_MESSAGE_STALEMATE.to_owned());
        return PathMoveOutcome::Stalemate;
    }
    run.fen = next_fen;
    run.index = next_index;
    if is_path_line_task(task.kind) {
        if run.index >= task.solution.len() {
            run.solved = true;
            run.message = Some(PATH_MESSAGE_SOLVED.to_owned());
            return PathMoveOutcome::Solved;
        }
        return PathMoveOutcome::Accepted;
    }
    if task.kind == PathTaskKind::Ending && engine_available {
        return PathMoveOutcome::NeedsDefense;
    }
    if !task.solution.is_empty() {
        if run.index >= task.solution.len() {
            run.solved = true;
            run.message = Some(PATH_MESSAGE_SOLVED.to_owned());
            return PathMoveOutcome::Solved;
        }
        return PathMoveOutcome::NeedsSolutionReply;
    }
    if task.kind == PathTaskKind::Ending {
        return PathMoveOutcome::NeedsDefense;
    }
    PathMoveOutcome::Accepted
}

/// Applies an engine-chosen (or `pick_defender_move`) defender reply for an
/// ending task.
pub fn path_apply_defense_move(run: &mut PathRunState, uci: &str) -> PathMoveOutcome {
    if run.solved {
        return PathMoveOutcome::Ignored;
    }
    let Some(next_fen) = play_uci(&run.fen, uci) else {
        return PathMoveOutcome::Ignored;
    };
    run.fen = next_fen;
    run.index += 1;
    run.last_move = Some(uci.to_owned());
    if let Ok(child) = GamePosition::from_fen(&run.fen) {
        if child.is_checkmate() {
            run.message = Some(PATH_MESSAGE_MATED.to_owned());
            return PathMoveOutcome::Mated;
        }
        if child.is_stalemate() {
            run.message = Some(PATH_MESSAGE_STALEMATE.to_owned());
            return PathMoveOutcome::Stalemate;
        }
    }
    PathMoveOutcome::Accepted
}

/// Convenience defense using the no-engine heuristic.
pub fn path_auto_defense(run: &mut PathRunState) -> PathMoveOutcome {
    let Some(uci) = pick_defender_move(&run.fen) else {
        return PathMoveOutcome::Ignored;
    };
    path_apply_defense_move(run, &uci)
}

/// Plays the stored opponent solution reply after a puzzle/ending user move.
pub fn path_apply_solution_reply(
    task: &PathTask,
    run: &mut PathRunState,
) -> PathMoveOutcome {
    if run.solved {
        return PathMoveOutcome::Ignored;
    }
    let Some(reply) = task.solution.get(run.index).cloned() else {
        return PathMoveOutcome::Ignored;
    };
    let Some(next_fen) = play_uci(&run.fen, &reply) else {
        return PathMoveOutcome::Ignored;
    };
    run.fen = next_fen;
    run.index += 1;
    run.last_move = Some(reply);
    if let Ok(child) = GamePosition::from_fen(&run.fen) {
        if child.is_checkmate() {
            run.message = Some(PATH_MESSAGE_MATED.to_owned());
            return PathMoveOutcome::Mated;
        }
    }
    if run.index >= task.solution.len() {
        run.solved = true;
        run.message = Some(PATH_MESSAGE_SOLVED.to_owned());
        return PathMoveOutcome::Solved;
    }
    PathMoveOutcome::Accepted
}

pub fn path_show_hint(
    task: &PathTask,
    run: &mut PathRunState,
    engine_available: bool,
) -> Option<String> {
    if let Some(expected) = path_expected_move(task, run) {
        run.hint = Some(expected.clone());
        return Some(expected);
    }
    if task.kind == PathTaskKind::Ending && engine_available {
        return None;
    }
    run.message = Some(
        task.hint
            .clone()
            .unwrap_or_else(|| PATH_MESSAGE_HINT_FALLBACK.to_owned()),
    );
    None
}

pub fn path_retry(task: &PathTask, run: &mut PathRunState) {
    *run = create_path_run(task);
}

#[cfg(test)]
mod tests {
    use super::*;

    const MATE_FEN: &str = "6k1/5ppp/8/8/8/8/8/R6K w - - 0 1";
    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

    fn task(kind: PathTaskKind, start_fen: &str, solution: &[&str]) -> PathTask {
        build_path_task(
            "t",
            kind,
            1,
            start_fen,
            "label",
            solution.iter().map(|s| (*s).to_owned()).collect(),
        )
    }

    #[test]
    fn coord_task_checks_squares_and_tracks_wrong() {
        let t = task(PathTaskKind::Coordinates, START, &["e4", "c6"]);
        let mut run = create_path_run(&t);
        assert_eq!(path_handle_move(&t, &mut run, "a1", "oops", false), PathMoveOutcome::Wrong);
        assert_eq!(run.errors, 1);
        assert_eq!(run.message.as_deref(), Some(PATH_MESSAGE_WRONG_MOVE));
        assert_eq!(path_handle_move(&t, &mut run, "a1", "E4", true), PathMoveOutcome::Accepted);
        assert_eq!(run.index, 1);
        assert_eq!(path_handle_move(&t, &mut run, "a1", "c6", true), PathMoveOutcome::Solved);
        assert!(run.solved);
        assert_eq!(run.message.as_deref(), Some(PATH_MESSAGE_SOLVED));
    }

    #[test]
    fn line_task_applies_prefix_and_requires_every_ply() {
        let mut t = task(
            PathTaskKind::Opening,
            START,
            &["e2e4", "e7e5", "g1f3"],
        );
        t.prefix = vec!["e2e4".to_owned(), "e7e5".to_owned()];
        let mut run = create_path_run(&t);
        assert_eq!(run.index, 2);
        assert_eq!(run.last_move.as_deref(), Some("e7e5"));
        assert_eq!(path_handle_move(&t, &mut run, "g1", "f3", false), PathMoveOutcome::Solved);
        assert!(run.solved);
    }

    #[test]
    fn puzzle_task_interleaves_solution_reply() {
        let t = task(PathTaskKind::Puzzle, MATE_FEN, &["a1a8"]);
        let mut run = create_path_run(&t);
        assert_eq!(
            path_handle_move(&t, &mut run, "a1", "a7", false),
            PathMoveOutcome::Wrong
        );
        assert_eq!(
            path_handle_move(&t, &mut run, "a1", "a8", false),
            PathMoveOutcome::Solved
        );
        assert!(run.solved);

        let t = task(
            PathTaskKind::Puzzle,
            "2r3k1/1Q3p1p/p5P1/8/Pp4q1/3P1pP1/1PP1nP2/2R2K2 b - - 1 38",
            &["g4h3", "f1e1", "h3h1", "e1d2", "h1c1"],
        );
        let mut run = create_path_run(&t);
        assert!(path_can_user_move(&t, &run));
        assert_eq!(path_expected_move(&t, &run).as_deref(), Some("g4h3"));
        assert_eq!(
            path_handle_move(&t, &mut run, "g4", "h3", false),
            PathMoveOutcome::NeedsSolutionReply
        );
        assert_eq!(run.index, 1);
        assert!(!path_can_user_move(&t, &run));
        assert_eq!(path_apply_solution_reply(&t, &mut run), PathMoveOutcome::Accepted);
        assert_eq!(run.index, 2);
        assert!(path_can_user_move(&t, &run));
        assert_eq!(
            path_handle_move(&t, &mut run, "h3", "h1", false),
            PathMoveOutcome::NeedsSolutionReply
        );
        assert_eq!(path_apply_solution_reply(&t, &mut run), PathMoveOutcome::Accepted);
        assert_eq!(
            path_handle_move(&t, &mut run, "h1", "c1", false),
            PathMoveOutcome::Solved
        );
        assert!(run.solved);
    }

    #[test]
    fn ending_task_without_engine_uses_solution_defense() {
        let t = task(
            PathTaskKind::Ending,
            "8/8/8/8/8/2k5/8/4K3 w - - 0 1",
            &["e1f2", "c3d3"],
        );
        let mut run = create_path_run(&t);
        assert_eq!(
            path_handle_move(&t, &mut run, "e1", "f2", false),
            PathMoveOutcome::NeedsSolutionReply
        );
        assert_eq!(
            path_apply_solution_reply(&t, &mut run),
            PathMoveOutcome::Solved
        );
        assert_eq!(run.index, 2);
        assert!(run.solved);
        assert!(!path_can_user_move(&t, &run));
        assert_eq!(path_show_hint(&t, &mut run, false), None);
        assert_eq!(run.message.as_deref(), Some(PATH_MESSAGE_SOLVED));
    }

    #[test]
    fn ending_task_with_engine_requests_defense() {
        let t = task(
            PathTaskKind::Ending,
            "8/8/8/8/8/2k5/8/4K3 w - - 0 1",
            &[],
        );
        let mut run = create_path_run(&t);
        assert_eq!(
            path_handle_move(&t, &mut run, "e1", "f2", true),
            PathMoveOutcome::NeedsDefense
        );
        assert_eq!(run.index, 1);
        assert_eq!(path_show_hint(&t, &mut run, true), None);
        let outcome = path_auto_defense(&mut run);
        assert!(matches!(outcome, PathMoveOutcome::Accepted | PathMoveOutcome::Stalemate | PathMoveOutcome::Mated));
        assert_eq!(run.index, 2);
        path_retry(&t, &mut run);
        assert_eq!(run.index, 0);
        assert!(!run.solved);
    }
}
