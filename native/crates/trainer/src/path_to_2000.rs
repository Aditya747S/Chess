//! Path to 2000 (Lucas Chess): 6 levels, each a 64-cell campaign board with
//! openings, tactics, endings and mini-game tasks, plus transport board state.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::formats::{OpeningLine, parse_fns};
pub use crate::formats::parse_opening_lines;
use chess_core::{GamePosition, Role};
pub use crate::lines::{
    find_mate_line, legal_line, pick_defender_move, play_uci, solution_to_uci,
    strip_variations, uci_line_to_san,
};
use crate::progress::{
    TaskProgress, TaskProgressMap, record_task_attempt, task_done as progress_task_done,
};

pub const DATA_ROOT: &str = "/training/path-to-2000";
pub const PATH_PROGRESS_STORAGE_KEY: &str = "path-to-2000-progress";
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathExits {
    pub white: u8,
    pub black: u8,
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
    pub exits: PathExits,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathCampaign {
    pub levels: Vec<PathLevel>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathSource {
    pub openings_text: String,
    pub players_json: String,
    pub puzzle_texts: Vec<String>,
    pub ending_texts: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathBoardState {
    pub active_cell: u8,
    pub transport: TransportState,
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

/// Legacy level-only unlock check using the planned prefix heuristic; when
/// the full [`PathLevel`] list is available prefer [`is_level_unlocked`].
pub fn level_unlocked(level: u32, progress: &TaskProgressMap) -> bool {
    if level <= 1 {
        return true;
    }
    completion_from_progress(progress, level - 1) >= UNLOCK_THRESHOLD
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
    if from == to || to > 63 {
        return false;
    }
    let (fx, fy) = ((from % 8) as i8, (from / 8) as i8);
    let (tx, ty) = ((to % 8) as i8, (to / 8) as i8);
    let (dx, dy) = ((tx - fx).abs(), (ty - fy).abs());
    match kind {
        TransportKind::Horse => (dx == 1 && dy == 2) || (dx == 2 && dy == 1),
        TransportKind::Bishop => dx == dy && dx > 0,
        TransportKind::Rook => (dx == 0) != (dy == 0),
    }
}

pub fn transport_destinations(kind: TransportKind, from: u8) -> Vec<u8> {
    (0..64u8)
        .filter(|to| is_legal_transport_move(kind, from, *to))
        .collect()
}

pub fn can_use_transport(state: &TransportState, from: u8, to: u8) -> bool {
    state.credits >= state.active.cost() && is_legal_transport_move(state.active, from, to)
}

pub fn can_afford_move(transport: &TransportState) -> bool {
    transport.credits >= transport.active.cost()
}

pub fn consume_move(transport: &TransportState) -> TransportState {
    TransportState {
        credits: transport.credits.saturating_sub(transport.active.cost()),
        active: transport.active,
    }
}

pub fn add_credits(transport: &TransportState, amount: u32) -> TransportState {
    TransportState {
        credits: transport.credits.saturating_add(amount),
        active: transport.active,
    }
}

pub fn cell_to_a1h8(cell_id: u8) -> String {
    let row = cell_id / 8;
    let col = cell_id % 8;
    format!("{}{}", (b'a' + col) as char, row + 1)
}

pub fn a1h8_to_cell(square: &str) -> Option<u8> {
    if square.len() < 2 {
        return None;
    }
    let bytes = square.as_bytes();
    let col = (bytes[0].to_ascii_lowercase() as i32) - (b'a' as i32);
    let row = (bytes[1] as char).to_digit(10)? as i32 - 1;
    if !(0..8).contains(&col) || !(0..8).contains(&row) {
        return None;
    }
    Some((row * 8 + col) as u8)
}

/// Parses `k30_players.json` tuples: `[name, date, rating, style]`.
pub fn parse_players(json: &str) -> Vec<PathPlayer> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in items {
        let Some(tuple) = entry.as_array() else {
            continue;
        };
        if tuple.len() < 4 {
            continue;
        }
        let (Some(name), Some(date), Some(rating), Some(style)) = (
            tuple[0].as_str(),
            tuple[1].as_str(),
            tuple[2].as_f64(),
            tuple[3].as_str(),
        ) else {
            continue;
        };
        out.push(PathPlayer {
            name: name.to_owned(),
            date: date.to_owned(),
            rating,
            style: style.to_owned(),
        });
    }
    out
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
/// Kept for hosts that precompute tasks; the Lucas resource builder is
/// [`build_campaign`] / [`build_campaign_from_sources`].
pub fn build_campaign_from_tasks(level_tasks: Vec<Vec<PathTask>>, players: &[PathPlayer]) -> PathCampaign {
    let mut levels = Vec::new();
    for level in 1..=LEVEL_COUNT {
        let tasks = level_tasks
            .get((level - 1) as usize)
            .cloned()
            .unwrap_or_default();
        let sparring = players
            .get((level - 1) as usize)
            .cloned()
            .unwrap_or_else(|| sparring_for(players, level));
        let level_board = build_level_board(level, tasks);
        levels.push(PathLevel {
            sparring,
            ..level_board
        });
    }
    PathCampaign { levels }
}

/// Evenly spaced sample; matches the TS `sampleEvenly`.
pub fn sample_evenly<T: Clone>(items: &[T], count: usize) -> Vec<T> {
    if count >= items.len() {
        return items.to_vec();
    }
    if count == 0 {
        return Vec::new();
    }
    let step = items.len() as f64 / count as f64;
    (0..count)
        .filter_map(|index| items.get((index as f64 * step).floor() as usize).cloned())
        .collect()
}

fn humanize_tag(tag: &str) -> String {
    let mut spaced = String::new();
    let mut previous_lower = false;
    for ch in tag.chars() {
        if ch.is_ascii_uppercase() && previous_lower {
            spaced.push(' ');
        }
        previous_lower = ch.is_ascii_lowercase();
        spaced.push(ch);
    }
    let mut out = String::new();
    let mut last_sep = false;
    for ch in spaced.chars() {
        if ch == '_' || ch == '-' {
            if !last_sep {
                out.push(' ');
            }
            last_sep = true;
        } else {
            out.push(ch);
            last_sep = false;
        }
    }
    out.to_lowercase()
}

fn puzzle_label(solution: &str, index: usize) -> String {
    let tags: Vec<&str> = solution
        .split('|')
        .nth(1)
        .unwrap_or("")
        .split_whitespace()
        .filter(|tag| !tag.is_empty())
        .collect();
    if tags.is_empty() {
        format!("Puzzle {}", index + 1)
    } else {
        tags.iter()
            .take(3)
            .map(|tag| humanize_tag(tag))
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

fn sparring_for(players: &[PathPlayer], level: u32) -> PathPlayer {
    let fallback = PathPlayer {
        name: "Sparring Partner".to_owned(),
        date: String::new(),
        rating: 800.0 + level as f64 * 200.0,
        style: "balanced".to_owned(),
    };
    if players.is_empty() {
        return fallback;
    }
    let index = (((level - 1) as f64 / (LEVEL_COUNT - 1) as f64)
        * (players.len() - 1) as f64)
        .round() as usize;
    players.get(index).cloned().unwrap_or(fallback)
}

fn next_task_id(level: u32, kind: &str, counter: &mut u32) -> String {
    let id = format!("{level}-{kind}-{counter}");
    *counter += 1;
    id
}

fn opening_task(id: String, kind: PathTaskKind, level: u32, start_fen: &str, legal: &[String], label: String, hint: Option<String>, prompt: Option<String>, data: Option<Vec<String>>) -> PathTask {
    PathTask {
        id,
        kind,
        level,
        start_fen: start_fen.to_owned(),
        prefix: if kind == PathTaskKind::Opening {
            legal[..legal.len().saturating_sub(1)].to_vec()
        } else {
            Vec::new()
        },
        solution: legal.to_vec(),
        label,
        hint,
        prompt,
        data,
    }
}

fn opening_tasks(lines: &[OpeningLine], level: u32, counter: &mut u32) -> Vec<PathTask> {
    let candidates: Vec<Vec<String>> = lines
        .iter()
        .map(|line| legal_line(FEN_START, &line.moves))
        .filter(|legal| legal.len() >= 2)
        .collect();
    let mut tasks = Vec::new();
    for legal in sample_evenly(&candidates, TASK_MIX_OPENINGS) {
        let san = uci_line_to_san(FEN_START, &legal);
        let last: Vec<String> = san.iter().rev().take(2).rev().cloned().collect();
        let label = last.join(" ");
        let id = next_task_id(level, "opening", counter);
        tasks.push(opening_task(
            id,
            PathTaskKind::Opening,
            level,
            FEN_START,
            &legal,
            label.clone(),
            Some(format!("Continue the line: {label}")),
            None,
            None,
        ));
    }
    tasks
}

fn play_tasks(lines: &[OpeningLine], level: u32, counter: &mut u32) -> Vec<PathTask> {
    let candidates: Vec<Vec<String>> = lines
        .iter()
        .map(|line| legal_line(FEN_START, &line.moves))
        .filter(|legal| legal.len() >= 4)
        .collect();
    let mut tasks = Vec::new();
    for legal in sample_evenly(&candidates, 6) {
        let san = uci_line_to_san(FEN_START, &legal);
        let label = format!(
            "Play: {}",
            san.iter().take(2).cloned().collect::<Vec<_>>().join(" ")
        );
        let id = next_task_id(level, "play", counter);
        tasks.push(opening_task(
            id,
            PathTaskKind::Play,
            level,
            FEN_START,
            &legal,
            label,
            Some("Play the opening line.".to_owned()),
            None,
            None,
        ));
    }
    tasks
}

fn replay_tasks(lines: &[OpeningLine], level: u32, counter: &mut u32) -> Vec<PathTask> {
    let candidates: Vec<Vec<String>> = lines
        .iter()
        .map(|line| legal_line(FEN_START, &line.moves))
        .filter(|legal| legal.len() >= 3)
        .collect();
    let mut tasks = Vec::new();
    for legal in sample_evenly(&candidates, 4) {
        let label = format!("Replay line ({} moves)", legal.len());
        let id = next_task_id(level, "replay", counter);
        tasks.push(opening_task(
            id,
            PathTaskKind::Replay,
            level,
            FEN_START,
            &legal,
            label,
            Some("Replay the moves in order.".to_owned()),
            None,
            None,
        ));
    }
    tasks
}

fn unscramble_tasks(lines: &[OpeningLine], level: u32, counter: &mut u32) -> Vec<PathTask> {
    let candidates: Vec<Vec<String>> = lines
        .iter()
        .map(|line| legal_line(FEN_START, &line.moves))
        .filter(|legal| legal.len() >= 4)
        .collect();
    let mut tasks = Vec::new();
    for legal in sample_evenly(&candidates, 4) {
        let san = uci_line_to_san(FEN_START, &legal);
        let mut data = san.clone();
        data.sort();
        let id = next_task_id(level, "unscramble", counter);
        tasks.push(opening_task(
            id,
            PathTaskKind::Unscramble,
            level,
            FEN_START,
            &legal,
            "Unscramble moves".to_owned(),
            None,
            Some("Put the moves in the right order.".to_owned()),
            Some(data),
        ));
    }
    tasks
}

fn puzzle_tasks(text: &str, level: u32, counter: &mut u32) -> Vec<PathTask> {
    let mut usable = Vec::new();
    for entry in parse_fns(text) {
        let solution = solution_to_uci(&entry.fen, &entry.solution);
        if solution.is_empty() {
            continue;
        }
        let id = next_task_id(level, "tamer", counter);
        usable.push(PathTask {
            id,
            kind: PathTaskKind::Tamer,
            level,
            start_fen: entry.fen.clone(),
            prefix: Vec::new(),
            solution,
            label: puzzle_label(&entry.solution, usable.len()),
            hint: None,
            prompt: None,
            data: None,
        });
    }
    sample_evenly(&usable, TASK_MIX_PUZZLES)
}

fn ending_tasks(text: &str, level: u32, counter: &mut u32) -> Vec<PathTask> {
    let entries: Vec<_> = parse_fns(text)
        .into_iter()
        .filter(|entry| GamePosition::from_fen(&entry.fen).is_ok())
        .collect();
    let mut tasks = Vec::new();
    for entry in sample_evenly(&entries, TASK_MIX_ENDINGS) {
        let solution = find_mate_line(&entry.fen, crate::lines::MATE_MAX_PLIES).unwrap_or_default();
        let label = if entry.label.is_empty() {
            format!("Endgame {}", tasks.len() + 1)
        } else {
            entry.label.clone()
        };
        let hint = if let Some(first) = solution.first() {
            format!("Try {first}")
        } else {
            "Look for checks and forcing moves.".to_owned()
        };
        let id = next_task_id(level, "ending", counter);
        tasks.push(PathTask {
            id,
            kind: PathTaskKind::Ending,
            level,
            start_fen: entry.fen,
            prefix: Vec::new(),
            solution,
            label,
            hint: Some(hint),
            prompt: None,
            data: None,
        });
    }
    tasks
}

fn coordinates_tasks(level: u32, counter: &mut u32) -> Vec<PathTask> {
    let squares = ["e4", "d4", "c5", "f5", "g6", "b3", "a7", "h2", "c1", "f8"];
    sample_evenly(&squares, 4)
        .into_iter()
        .map(|sq| {
            let id = next_task_id(level, "coordinates", counter);
            PathTask {
                id,
                kind: PathTaskKind::Coordinates,
                level,
                start_fen: FEN_START.to_owned(),
                prefix: Vec::new(),
                solution: vec![sq.to_owned()],
                label: format!("Find {}", sq.to_uppercase()),
                hint: None,
                prompt: Some(format!("Click square {}.", sq.to_uppercase())),
                data: Some(vec![sq.to_owned()]),
            }
        })
        .collect()
}

fn writing_tasks(lines: &[OpeningLine], level: u32, counter: &mut u32) -> Vec<PathTask> {
    let candidates: Vec<Vec<String>> = lines
        .iter()
        .map(|line| legal_line(FEN_START, &line.moves))
        .filter(|legal| legal.len() >= 4)
        .collect();
    let mut tasks = Vec::new();
    for legal in sample_evenly(&candidates, 4) {
        let san = uci_line_to_san(FEN_START, &legal);
        let id = next_task_id(level, "writing", counter);
        tasks.push(opening_task(
            id,
            PathTaskKind::Writing,
            level,
            FEN_START,
            &legal,
            "Write the moves".to_owned(),
            None,
            Some("Replay the line from memory.".to_owned()),
            Some(san),
        ));
    }
    tasks
}

fn lights_tasks(level: u32, counter: &mut u32) -> Vec<PathTask> {
    let patterns: [&[&str]; 4] = [
        &["e4", "d5", "c6", "f3"],
        &["a1", "h1", "a8", "h8"],
        &["d4", "e4", "d5", "e5"],
        &["b2", "g2", "b7", "g7"],
    ];
    sample_evenly(&patterns, 4)
        .into_iter()
        .enumerate()
        .map(|(index, pattern)| {
            let id = next_task_id(level, "lights", counter);
            let data: Vec<String> = pattern.iter().map(|sq| sq.to_string()).collect();
            PathTask {
                id,
                kind: PathTaskKind::Lights,
                level,
                start_fen: FEN_START.to_owned(),
                prefix: Vec::new(),
                solution: data.clone(),
                label: format!("Turn on lights {}", index + 1),
                hint: None,
                prompt: Some("Visit all target squares with a knight.".to_owned()),
                data: Some(data),
            }
        })
        .collect()
}

fn miniature_tasks(lines: &[OpeningLine], level: u32, counter: &mut u32) -> Vec<PathTask> {
    let candidates: Vec<Vec<String>> = lines
        .iter()
        .map(|line| legal_line(FEN_START, &line.moves))
        .filter(|legal| legal.len() >= 6)
        .collect();
    let mut tasks = Vec::new();
    for legal in sample_evenly(&candidates, 6) {
        let san = uci_line_to_san(FEN_START, &legal);
        let label = format!("Miniature: {}", san.first().cloned().unwrap_or_default());
        let id = next_task_id(level, "miniature", counter);
        tasks.push(opening_task(
            id,
            PathTaskKind::Miniature,
            level,
            FEN_START,
            &legal,
            label,
            Some("Play through the miniature.".to_owned()),
            None,
            None,
        ));
    }
    tasks
}

pub fn build_level_board(level: u32, tasks: Vec<PathTask>) -> PathLevel {
    let exits = PathExits { white: 4, black: 60 };
    let mut cells: Vec<CellState> = (0..64u8)
        .map(|cell_id| CellState {
            cell_id,
            task: None,
            status: CellStatus::Pending,
        })
        .collect();
    for exit_cell in [exits.white, exits.black] {
        cells[exit_cell as usize] = CellState {
            cell_id: exit_cell,
            task: Some(PathTask {
                id: format!("{level}-exit-{exit_cell}"),
                kind: PathTaskKind::Exit,
                level,
                start_fen: FEN_START.to_owned(),
                prefix: Vec::new(),
                solution: Vec::new(),
                label: if exit_cell == exits.white {
                    "White exit".to_owned()
                } else {
                    "Black exit".to_owned()
                },
                hint: None,
                prompt: None,
                data: None,
            }),
            status: CellStatus::Open,
        };
    }
    let mut ordered: Vec<u8> = (0..64u8)
        .filter(|id| *id != exits.white && *id != exits.black)
        .collect();
    ordered.sort_by_key(|id| (u32::from(*id) * 17 + level * 13) % 64);
    for (index, cell_id) in ordered.into_iter().enumerate() {
        if index >= tasks.len() {
            break;
        }
        cells[cell_id as usize] = CellState {
            cell_id,
            task: Some(tasks[index].clone()),
            status: CellStatus::Pending,
        };
    }
    let start = 3usize;
    if cells[start].task.is_some() {
        cells[start].status = CellStatus::Open;
    }
    for id in [1u8, 2, 3, 5, 6, 8, 9, 10, 11, 12] {
        let cell = &mut cells[id as usize];
        if cell.task.is_some() && cell.status == CellStatus::Pending {
            cell.status = CellStatus::Open;
        }
    }
    PathLevel {
        number: level,
        name: LEVEL_NAMES
            .get((level.saturating_sub(1)) as usize)
            .copied()
            .unwrap_or("Level")
            .to_owned(),
        icon: LEVEL_ICONS
            .get((level.saturating_sub(1)) as usize)
            .copied()
            .unwrap_or("run.svg")
            .to_owned(),
        sparring: PathPlayer {
            name: "Sparring Partner".to_owned(),
            date: String::new(),
            rating: 800.0 + level as f64 * 200.0,
            style: "balanced".to_owned(),
        },
        tasks,
        cells,
        exits,
    }
}

/// Builds all six levels from already-loaded native file contents.
pub fn build_campaign(source: &PathSource) -> PathCampaign {
    let players = parse_players(&source.players_json);
    let opening_lines = parse_opening_lines(&source.openings_text);
    let mut levels = Vec::new();
    for number in 1..=LEVEL_COUNT {
        let mut counter = 0u32;
        let level_openings: Vec<OpeningLine> = opening_lines
            .iter()
            .filter(|line| line.level == number)
            .cloned()
            .collect();
        let mut tasks = Vec::new();
        tasks.extend(opening_tasks(&level_openings, number, &mut counter));
        tasks.extend(play_tasks(&level_openings, number, &mut counter));
        tasks.extend(replay_tasks(&level_openings, number, &mut counter));
        tasks.extend(unscramble_tasks(&level_openings, number, &mut counter));
        tasks.extend(puzzle_tasks(
            source.puzzle_texts.get((number - 1) as usize).map(String::as_str).unwrap_or(""),
            number,
            &mut counter,
        ));
        tasks.extend(ending_tasks(
            source.ending_texts.get((number - 1) as usize).map(String::as_str).unwrap_or(""),
            number,
            &mut counter,
        ));
        tasks.extend(miniature_tasks(&level_openings, number, &mut counter));
        tasks.extend(coordinates_tasks(number, &mut counter));
        tasks.extend(writing_tasks(&level_openings, number, &mut counter));
        tasks.extend(lights_tasks(number, &mut counter));
        let mut level = build_level_board(number, tasks);
        level.sparring = sparring_for(&players, number);
        levels.push(level);
    }
    PathCampaign { levels }
}

pub fn build_campaign_from_sources(
    openings_text: &str,
    players_json: &str,
    puzzle_texts: Vec<String>,
    ending_texts: Vec<String>,
) -> PathCampaign {
    build_campaign(&PathSource {
        openings_text: openings_text.to_owned(),
        players_json: players_json.to_owned(),
        puzzle_texts,
        ending_texts,
    })
}

/// Pure loader matching `loadPathTo2000` with the host supplying file text.
pub fn load_path_to_2000_with(
    mut read_text: impl FnMut(&str) -> Option<String>,
) -> Option<PathCampaign> {
    let openings_text = read_text(&format!("{DATA_ROOT}/list_level_openings.txt"))?;
    let players_json = read_text(&format!("{DATA_ROOT}/k30_players.json"))?;
    let mut puzzle_texts = Vec::new();
    let mut ending_texts = Vec::new();
    for level in 1..=LEVEL_COUNT {
        puzzle_texts.push(
            read_text(&format!("{DATA_ROOT}/puzzles/Puzzles_level_{level}.fns"))
                .unwrap_or_default(),
        );
        ending_texts.push(
            read_text(&format!("{DATA_ROOT}/endings/Endings_level_{level}.fns"))
                .unwrap_or_default(),
        );
    }
    Some(build_campaign(&PathSource {
        openings_text,
        players_json,
        puzzle_texts,
        ending_texts,
    }))
}

pub fn load_progress_json(json: &str) -> TaskProgressMap {
    serde_json::from_str::<TaskProgressMap>(json).unwrap_or_default()
}

pub fn save_progress_json(progress: &TaskProgressMap) -> String {
    serde_json::to_string(progress).unwrap_or_else(|_| "{}".to_owned())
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

pub fn level_completion(level: &PathLevel, progress: &TaskProgressMap) -> u32 {
    if level.tasks.is_empty() {
        return 0;
    }
    let done = level
        .tasks
        .iter()
        .filter(|task| progress_task_done(progress, &task.id))
        .count();
    ((done as f64 / level.tasks.len() as f64) * 100.0).round() as u32
}

pub fn is_level_unlocked(
    levels: &[PathLevel],
    progress: &TaskProgressMap,
    level_number: u32,
) -> bool {
    if level_number <= 1 {
        return true;
    }
    let Some(previous) = levels.iter().find(|level| level.number == level_number - 1) else {
        return false;
    };
    level_completion(previous, progress) >= UNLOCK_THRESHOLD
}

pub fn record_attempt(
    progress: &TaskProgressMap,
    task_id: &str,
    correct: bool,
    errors: u32,
) -> TaskProgressMap {
    let mut next = progress.clone();
    record_task_attempt(&mut next, task_id, correct, errors);
    next
}

pub fn next_unfinished_task<'a>(
    level: &'a PathLevel,
    progress: &TaskProgressMap,
) -> Option<&'a PathTask> {
    level
        .tasks
        .iter()
        .find(|task| !progress_task_done(progress, &task.id))
}

pub fn completion_from_progress(progress: &TaskProgressMap, level_number: u32) -> u32 {
    let prefix = format!("{level_number}-");
    crate::progress::completion_percent(progress, &prefix)
}

pub fn campaign_completion(levels: &[PathLevel], progress: &TaskProgressMap) -> u32 {
    let total: usize = levels.iter().map(|level| level.tasks.len()).sum();
    if total == 0 {
        return 0;
    }
    let done: usize = levels
        .iter()
        .flat_map(|level| level.tasks.iter())
        .filter(|task| progress_task_done(progress, &task.id))
        .count();
    ((done as f64 / total as f64) * 100.0).round() as u32
}

pub fn resolve_path_start_task(
    level: &PathLevel,
    progress: &TaskProgressMap,
    selected_task_id: Option<&str>,
) -> Option<String> {
    if let Some(task_id) = selected_task_id {
        return Some(task_id.to_owned());
    }
    next_unfinished_task(level, progress)
        .map(|task| task.id.clone())
        .or_else(|| level.tasks.first().map(|task| task.id.clone()))
}

pub fn level_task_count(level: &PathLevel) -> usize {
    level.tasks.len()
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
    let pos = GamePosition::from_fen(fen).ok()?;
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
        assert_eq!(run.message.as_deref(), Some(PATH_MESSAGE_SOLVED));
        assert!(!path_can_user_move(&t, &run));
        assert_eq!(path_show_hint(&t, &mut run, false), None);
        assert_eq!(run.message.as_deref(), Some(PATH_MESSAGE_HINT_FALLBACK));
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
    #[test]
    fn parses_players_opening_lines_and_samples_transport() {
        let players = parse_players(
            r#"[["Ana","2024-01-02",1200,"tactical"],["Bo"],"nope",["Cid","2024-03-04","1500","positional"],["Dee","2024-05-06",1700,"balanced"]]"#,
        );
        assert_eq!(players.len(), 2);
        assert_eq!(players[0].name, "Ana");
        assert_eq!(players[1].style, "balanced");
        assert!(parse_players("not json").is_empty());

        let lines = parse_opening_lines("1|e2e4 e7e5\n2|d2d4\n# comment\nx|a2a3\n1|");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].level, 1);
        assert_eq!(lines[1].moves, vec!["d2d4"]);

        assert_eq!(sample_evenly(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9], 4), vec![0, 2, 5, 7]);
        assert_eq!(sample_evenly(&[1, 2], 5), vec![1, 2]);
        assert!(sample_evenly(&[1, 2], 0).is_empty());

        assert_eq!(cell_to_a1h8(0), "a1");
        assert_eq!(cell_to_a1h8(63), "h8");
        assert_eq!(a1h8_to_cell("E2"), Some(12));
        assert_eq!(a1h8_to_cell("z9"), None);
        assert!(!is_legal_transport_move(TransportKind::Horse, 4, 4));
        assert!(is_legal_transport_move(TransportKind::Horse, 0, 17));
        assert_eq!(transport_destinations(TransportKind::Horse, 0), vec![10, 17]);
        let transport = TransportState::default();
        assert!(can_afford_move(&transport));
        let after = consume_move(&transport);
        assert_eq!(after.credits, 7);
        assert_eq!(add_credits(&after, 5).credits, 12);
    }

    #[test]
    fn builds_full_campaign_from_sources_like_reference() {
        let source = PathSource {
            openings_text: "1|e2e4 e7e5 g1f3 b8c6\n1|d2d4 d7d5 c2c4\n2|e2e4 c7c5 g1f3 d7d6".into(),
            players_json: r#"[["Ana","2024-01-02",1200,"tactical"],["Dee","2024-05-06",1700,"balanced"]]"#.into(),
            puzzle_texts: vec!["6k1/5ppp/8/8/8/8/8/R6K w - - 0 1|x|1. Ra8#|mate".into(), String::new(), String::new(), String::new(), String::new(), String::new()],
            ending_texts: vec!["6k1/5ppp/8/8/8/8/8/R6K w - - 0 1".into(), String::new(), String::new(), String::new(), String::new(), String::new()],
        };
        let campaign = build_campaign(&source);
        assert_eq!(campaign.levels.len(), 6);
        let first = &campaign.levels[0];
        assert_eq!(first.name, "Beginner");
        assert_eq!(first.sparring.name, "Ana");
        assert_eq!(first.cells.len(), 64);
        assert_eq!(first.exits, PathExits { white: 4, black: 60 });
        assert_eq!(first.cells[4].task.as_ref().unwrap().kind, PathTaskKind::Exit);
        assert_eq!(first.cells[60].task.as_ref().unwrap().kind, PathTaskKind::Exit);
        assert!(first.tasks.len() > 10);
        for kind in [
            PathTaskKind::Opening,
            PathTaskKind::Tamer,
            PathTaskKind::Ending,
            PathTaskKind::Coordinates,
            PathTaskKind::Writing,
            PathTaskKind::Lights,
        ] {
            assert!(first.tasks.iter().any(|task| task.kind == kind), "missing {kind:?}");
        }
        assert_eq!(campaign.levels[5].sparring.name, "Dee");
        let tamer = first.tasks.iter().find(|task| task.kind == PathTaskKind::Tamer).unwrap();
        assert_eq!(tamer.label, "mate");
        assert_eq!(tamer.solution, vec!["a1a8"]);
        let opening = first.tasks.iter().find(|task| task.kind == PathTaskKind::Opening).unwrap();
        assert_eq!(opening.prefix.len(), opening.solution.len().saturating_sub(1));
    }

    #[test]
    fn path_level_progress_unlock_and_completions() {
        let task = |id: &str| PathTask {
            id: id.to_owned(),
            kind: PathTaskKind::Puzzle,
            level: 1,
            start_fen: FEN_START.to_owned(),
            prefix: Vec::new(),
            solution: Vec::new(),
            label: id.to_owned(),
            hint: None,
            prompt: None,
            data: None,
        };
        let mut level1 = build_level_board(1, ["a", "b", "c", "d"].iter().map(|id| task(id)).collect());
        level1.tasks = ["a", "b", "c", "d"].iter().map(|id| task(id)).collect();
        let level2 = build_level_board(2, vec![task("e")]);
        let levels = vec![level1, level2];
        let mut progress = TaskProgressMap::new();
        assert_eq!(level_completion(&levels[0], &progress), 0);
        assert!(is_level_unlocked(&levels, &progress, 1));
        assert!(!is_level_unlocked(&levels, &progress, 2));
        progress = record_attempt(&progress, "a", false, 2);
        progress = record_attempt(&progress, "a", true, 1);
        progress = record_attempt(&progress, "a", false, 5);
        assert_eq!(progress["a"], TaskProgress { done: true, attempts: 3, best: 80 });
        assert_eq!(next_unfinished_task(&levels[0], &progress).unwrap().id, "b");
        progress = record_attempt(&progress, "b", true, 0);
        assert_eq!(level_completion(&levels[0], &progress), 50);
        assert!(!is_level_unlocked(&levels, &progress, 2));
        progress = record_attempt(&progress, "c", true, 0);
        assert_eq!(level_completion(&levels[0], &progress), 75);
        assert!(is_level_unlocked(&levels, &progress, 2));
        assert_eq!(completion_from_progress(&progress, 1), 0);
        let mut prefixed = TaskProgressMap::new();
        prefixed.insert(
            "1-opening-0".to_owned(),
            TaskProgress { done: true, attempts: 1, best: 100 },
        );
        assert_eq!(completion_from_progress(&prefixed, 1), 4);
        assert_eq!(campaign_completion(&levels, &progress), 60);
        let mut all = progress.clone();
        for id in ["d", "e"] {
            all = record_attempt(&all, id, true, 0);
        }
        assert_eq!(campaign_completion(&levels, &all), 100);
        assert!(next_unfinished_task(&levels[0], &all).is_none());
    }

}
