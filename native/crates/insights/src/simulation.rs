//! Monte Carlo self-play simulation ported from v0.3.3
//! `src-tauri/src/simulation.rs`.
//!
//! Engine process ownership stays with `engine::EngineSupervisor`; callers
//! pass a [`SimulationEngine`] adapter (or a fake in tests). Everything else
//! is synchronous, deterministic for a given seed, and bounded.

use std::collections::HashMap;

use chess_core::shakmaty::fen::Fen;
use chess_core::{CastlingMode, Color, GamePosition, GameOutcome as PositionOutcome, Variant};
use coach::model::EngineOption;
use engine::{Score, UciLine};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::progress::CancelToken;

/// Centipawn magnitude assigned to mate scores (before clamping).
pub const MATE_CP: i32 = 100_000;
/// `|cp|` at or beyond which a ply-capped game is adjudicated for the side ahead.
pub const ADJUDICATION_CP: i32 = 700;
/// Centipawn clamp applied to scores used as sampling weights.
pub const WEIGHT_CP_CLAMP: i32 = 1000;
/// Exponent clamp so the softmax weights never overflow `f64`.
pub const WEIGHT_EXP_CLAMP: f64 = 700.0;
/// Number of piece transitions kept in the final result.
pub const MAX_PIECE_PATHS: usize = 40;
/// Halfmove clock (in plies) that ends the game by the 50-move rule.
pub const FIFTY_MOVE_PLIES: u32 = 100;
/// Occurrences of a position that end the game by threefold repetition.
pub const REPETITION_LIMIT: u32 = 3;
/// Seed used when a caller does not provide one, so default runs are repeatable.
pub const DEFAULT_SIMULATION_SEED: u64 = 0x5eed_5eed_1234_5678;

#[derive(Debug, Error)]
pub enum SimulationError {
    #[error(transparent)]
    Fen(#[from] chess_core::shakmaty::fen::ParseFenError),
    #[error(transparent)]
    Core(#[from] chess_core::CoreError),
    #[error("invalid uci move: {0}")]
    Uci(String),
    #[error("engine error: {0}")]
    Engine(String),
    #[error("analysis cancelled")]
    Cancelled,
    #[error("{0}")]
    Config(String),
}

impl SimulationError {
    pub fn translation_key(&self) -> Option<&'static str> {
        match self {
            Self::Fen(_) | Self::Core(_) | Self::Config(_) => None,
            Self::Uci(_) => Some("Insights.Simulation.Error.Uci"),
            Self::Engine(_) => Some("Insights.Simulation.Error.Engine"),
            Self::Cancelled => Some("Insights.Simulation.Error.Cancelled"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SimulationConfig {
    pub fen: String,
    pub moves: Vec<String>,
    /// Variant header of the current tab ("Standard", "Atomic", ...).
    pub variant: String,
    pub engine_path: String,
    pub engine_options: Vec<EngineOption>,
    pub movetime_ms: u32,
    pub games: u32,
    pub max_plies: u32,
    pub multipv: u8,
    pub temperature: f64,
    /// Optional deterministic seed (defaults to [`DEFAULT_SIMULATION_SEED`]).
    #[serde(default)]
    pub seed: Option<u64>,
}

impl Default for SimulationConfig {
    fn default() -> Self {
        Self {
            fen: chess_core::Variant::Standard.start_fen(),
            moves: Vec::new(),
            variant: "Standard".to_string(),
            engine_path: String::new(),
            engine_options: Vec::new(),
            movetime_ms: 100,
            games: 40,
            max_plies: 150,
            multipv: 4,
            temperature: 60.0,
            seed: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SimulationFirstMove {
    pub uci: String,
    pub san: String,
    pub total: u32,
    pub white: u32,
    pub draw: u32,
    pub black: u32,
    pub avg_length: f64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PiecePath {
    pub from: String,
    pub to: String,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SimulationResult {
    pub games: u32,
    pub white: u32,
    pub draw: u32,
    pub black: u32,
    pub avg_length: f64,
    pub first_moves: Vec<SimulationFirstMove>,
    pub piece_paths: Vec<PiecePath>,
}

impl SimulationResult {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimulationUpdateEvent {
    pub id: String,
    pub games_done: u32,
    pub white: u32,
    pub draw: u32,
    pub black: u32,
}

/// One MultiPV line of the current position: its first move and the engine
/// score converted to WHITE point of view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PvLine {
    pub uci: String,
    pub cp_white: i32,
}

/// Handle for a running simulation, mirroring v0.3.3 `SimulationHandle`:
/// cancelling sets the shared flag polled between plies/games.
#[derive(Clone, Debug, Default)]
pub struct SimulationHandle {
    pub cancel: CancelToken,
}

impl SimulationHandle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }
}

/// Bounded registry of running simulations (v0.3.3 `AppState.simulations`).
/// Removing by id checks pointer identity so a restart cannot remove a newer
/// run's handle.
#[derive(Debug)]
pub struct SimulationRegistry {
    handles: std::sync::Mutex<std::collections::VecDeque<(String, std::sync::Arc<SimulationHandle>)>>,
    capacity: usize,
}

pub const MAX_SIMULATION_HANDLES: usize = 64;

impl Default for SimulationRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl SimulationRegistry {
    pub fn new() -> Self {
        Self {
            handles: std::sync::Mutex::new(std::collections::VecDeque::new()),
            capacity: MAX_SIMULATION_HANDLES,
        }
    }

    pub fn insert(&self, id: String, handle: std::sync::Arc<SimulationHandle>) {
        let mut handles = self.handles.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(slot) = handles.iter_mut().find(|(existing, _)| existing == &id) {
            slot.1 = handle;
            return;
        }
        while handles.len() >= self.capacity.max(1) {
            handles.pop_front();
        }
        handles.push_back((id, handle));
    }

    pub fn cancel(&self, id: &str) -> bool {
        let handles = self.handles.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, handle)) = handles.iter().find(|(existing, _)| existing == id) {
            handle.cancel();
            return true;
        }
        false
    }

    /// Removes only if the stored handle is the same allocation.
    pub fn remove_if(
        &self,
        id: &str,
        handle: &std::sync::Arc<SimulationHandle>,
    ) -> Option<std::sync::Arc<SimulationHandle>> {
        let mut handles = self.handles.lock().unwrap_or_else(|e| e.into_inner());
        let index = handles.iter().position(|(existing, stored)| {
            existing == id && std::sync::Arc::ptr_eq(stored, handle)
        })?;
        handles.remove(index).map(|(_, removed)| removed)
    }

    pub fn len(&self) -> usize {
        let handles = self.handles.lock().unwrap_or_else(|e| e.into_inner());
        handles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Abstract, synchronous engine adapter. The real process is owned by
/// `engine::EngineSupervisor`; the app layer turns supervisor search events
/// into `Vec<PvLine>` for each position.
pub trait SimulationEngine {
    fn analyze_position(
        &mut self,
        fen: &str,
        moves: &[String],
        multipv: u8,
        movetime_ms: u32,
        variant: Variant,
    ) -> Result<Vec<PvLine>, SimulationError>;

    /// Called on every exit path. Default no-op for fake engines.
    fn quit(&mut self) {}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimulationOutcome {
    White,
    Draw,
    Black,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimulatedGame {
    pub outcome: SimulationOutcome,
    pub plies: u32,
    pub first_move: Option<(String, String)>,
    pub transitions: Vec<(String, String)>,
}

#[derive(Clone, Debug)]
struct FirstMoveStats {
    san: String,
    total: u32,
    white: u32,
    draw: u32,
    black: u32,
    plies_sum: u64,
}

impl Default for FirstMoveStats {
    fn default() -> Self {
        Self {
            san: String::new(),
            total: 0,
            white: 0,
            draw: 0,
            black: 0,
            plies_sum: 0,
        }
    }
}

// ------------------------------------------------------------------ engine

/// Resolves the v0.3.3 variant names to native rules. Chess960 maps to
/// standard chess with castling detected from the FEN, matching shakmaty's
/// `Variant::Chess` used by v0.3.3's `variant_from_name`.
pub fn variant_from_name(name: &str) -> Option<Variant> {
    match Variant::from_name(name) {
        Some(Variant::Chess960) => Some(Variant::Standard),
        other => other,
    }
}

pub fn castling_mode_for_fen(fen: &str) -> Result<CastlingMode, SimulationError> {
    let parsed: Fen = fen.trim().parse()?;
    Ok(CastlingMode::detect(&parsed.as_setup()))
}

/// UCI options applied by `simulate` before the first game: base options
/// minus MultiPV/Chess960/Variant, then the variant, castling and MultiPV
/// choices from the config.
pub fn prepare_simulation_options(
    config: &SimulationConfig,
    castling_mode: CastlingMode,
    variant: Variant,
) -> Vec<EngineOption> {
    let mut options: Vec<EngineOption> = config
        .engine_options
        .iter()
        .filter(|option| {
            !option.name_matches("MultiPV")
                && !option.name_matches("UCI_Chess960")
                && !option.name_matches("UCI_Variant")
        })
        .cloned()
        .collect();
    if variant == Variant::Standard {
        options.push(EngineOption::new(
            "UCI_Chess960",
            if castling_mode.is_chess960() {
                "true"
            } else {
                "false"
            },
        ));
    } else {
        options.push(EngineOption::new("UCI_Variant", variant.uci_variant()));
        options.push(EngineOption::new("UCI_Chess960", "false"));
    }
    options.push(EngineOption::new("MultiPV", config.multipv.max(1).to_string()));
    options
}

/// Converts an engine score (side-to-move POV) to WHITE-POV centipawns; mate
/// scores map onto a large magnitude beyond the adjudication and clamping
/// thresholds.
pub fn score_value_to_cp_white(value: Score, white_to_move: bool) -> i32 {
    let cp_mover = match value {
        Score::Cp(cp) => cp,
        Score::Mate(mate) => {
            if mate > 0 {
                MATE_CP - mate
            } else {
                -MATE_CP - mate
            }
        }
    };
    if white_to_move { cp_mover } else { -cp_mover }
}

/// Collects MultiPV `info` lines from UCI output until `bestmove`, matching
/// `analyze_position` in v0.3.3. Bounds/lowerbound lines are ignored.
pub struct PvCollector {
    lines: Vec<Option<PvLine>>,
    white_to_move: bool,
}

impl PvCollector {
    pub fn new(multipv: u8, white_to_move: bool) -> Self {
        Self {
            lines: vec![None; multipv.max(1) as usize],
            white_to_move,
        }
    }

    /// Returns `true` when a `bestmove` line was received.
    pub fn ingest_line(&mut self, line: &str) -> bool {
        match engine::parse_line(line) {
            UciLine::Info(info) => {
                if info.bound {
                    return false;
                }
                let Some(score) = info.score else {
                    return false;
                };
                let Some(first) = info.pv.first() else {
                    return false;
                };
                let index = info.multipv.max(1) as usize;
                if index >= 1 && index <= self.lines.len() {
                    self.lines[index - 1] = Some(PvLine {
                        uci: first.clone(),
                        cp_white: score_value_to_cp_white(score, self.white_to_move),
                    });
                }
                false
            }
            UciLine::BestMove { .. } => true,
            _ => false,
        }
    }

    pub fn into_lines(self) -> Vec<PvLine> {
        self.lines.into_iter().flatten().collect()
    }
}

// --------------------------------------------------------------------- rng

/// Small deterministic PRNG (SplitMix64) used for reproducible simulations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimulationRng {
    state: u64,
}

impl SimulationRng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) / ((1u64 << 53) as f64)
    }

    pub fn gen_index(&mut self, upper: usize) -> usize {
        if upper == 0 {
            return 0;
        }
        ((self.next_f64() * upper as f64).floor() as usize).min(upper - 1)
    }
}

/// Softmax weight of a move scored `cp_mover` (side-to-move POV, centipawns)
/// at the given temperature, with clamps that keep the exponent finite.
pub fn move_weight(cp_mover: i32, temperature: f64) -> f64 {
    let clamped = cp_mover.clamp(-WEIGHT_CP_CLAMP, WEIGHT_CP_CLAMP) as f64;
    let temp = if temperature > 0.0 {
        temperature
    } else {
        f64::MIN_POSITIVE
    };
    (clamped / temp)
        .clamp(-WEIGHT_EXP_CLAMP, WEIGHT_EXP_CLAMP)
        .exp()
}

/// Pick an index proportionally to `weights`.
pub fn sample_weighted(weights: &[f64], rng: &mut SimulationRng) -> usize {
    if weights.is_empty() {
        return 0;
    }
    let total: f64 = weights.iter().sum();
    if !total.is_finite() || total <= 0.0 {
        return rng.gen_index(weights.len());
    }
    let mut target = rng.next_f64() * total;
    for (index, weight) in weights.iter().enumerate() {
        if target < *weight {
            return index;
        }
        target -= weight;
    }
    weights.len() - 1
}

/// Softmax-sample among the MultiPV first moves by score (side-to-move POV,
/// temperature-scaled); falls back to uniformly random legal move when no
/// engine line is playable.
pub fn choose_move(
    lines: &[PvLine],
    pos: &GamePosition,
    temperature: f64,
    rng: &mut SimulationRng,
) -> String {
    let white_to_move = pos.turn() == Color::White;
    let mut candidates: Vec<(String, f64)> = Vec::new();
    for line in lines {
        if pos.parse_uci(&line.uci).is_err() {
            continue;
        }
        let cp_mover = if white_to_move {
            line.cp_white
        } else {
            -line.cp_white
        };
        candidates.push((line.uci.clone(), move_weight(cp_mover, temperature)));
    }
    if candidates.is_empty() {
        let legal: Vec<chess_core::Move> = pos.legal_moves().into_iter().collect();
        if legal.is_empty() {
            return String::new();
        }
        let index = rng.gen_index(legal.len());
        return pos.uci(legal[index]);
    }
    let weights: Vec<f64> = candidates.iter().map(|(_, weight)| *weight).collect();
    let index = sample_weighted(&weights, rng);
    candidates[index].0.clone()
}

// ------------------------------------------------------------- game rules

pub fn parse_game_position_and_apply_moves(
    fen: &str,
    moves: &[String],
    variant: Variant,
) -> Result<GamePosition, SimulationError> {
    let mut pos = GamePosition::from_fen_variant(fen, variant)?;
    for uci in moves {
        pos.play_uci(uci)?;
    }
    Ok(pos)
}

/// FEN fields that identify a position for repetition, without the clocks.
/// Keeps pockets and Three-check remaining checks.
pub fn repetition_key(pos: &GamePosition) -> String {
    let fen = pos.to_fen();
    let fields: Vec<&str> = fen.split_whitespace().collect();
    fields[..fields.len().saturating_sub(2)].join(" ")
}

/// Natural game end of the current position, using variant-aware rules plus
/// the 50-move rule and threefold repetition.
pub fn natural_end(
    pos: &GamePosition,
    repetitions: &HashMap<String, u32>,
) -> Option<SimulationOutcome> {
    match pos.outcome() {
        PositionOutcome::Win { winner, .. } => {
            return Some(if winner == Color::White {
                SimulationOutcome::White
            } else {
                SimulationOutcome::Black
            });
        }
        PositionOutcome::Draw { .. } => return Some(SimulationOutcome::Draw),
        PositionOutcome::Ongoing => {}
    }
    if pos.halfmoves() >= FIFTY_MOVE_PLIES {
        return Some(SimulationOutcome::Draw);
    }
    if repetitions.get(&repetition_key(pos)).copied().unwrap_or(0) >= REPETITION_LIMIT {
        return Some(SimulationOutcome::Draw);
    }
    None
}

/// Adjudicate a ply-capped game from the last engine evaluation: decisive
/// for the side ahead at `|cp| >= 700`, a draw otherwise.
pub fn adjudicate(last_cp_white: Option<i32>) -> SimulationOutcome {
    match last_cp_white {
        Some(cp) if cp >= ADJUDICATION_CP => SimulationOutcome::White,
        Some(cp) if cp <= -ADJUDICATION_CP => SimulationOutcome::Black,
        _ => SimulationOutcome::Draw,
    }
}

/// Plays one game from the config position with the given engine and RNG.
pub fn simulate_game<E: SimulationEngine>(
    config: &SimulationConfig,
    engine: &mut E,
    token: &CancelToken,
    variant: Variant,
    rng: &mut SimulationRng,
) -> Result<SimulatedGame, SimulationError> {
    let mut pos = parse_game_position_and_apply_moves(&config.fen, &config.moves, variant)?;
    let mut moves_so_far = config.moves.clone();
    let mut repetitions: HashMap<String, u32> = HashMap::new();
    repetitions.insert(repetition_key(&pos), 1);
    let mut transitions: Vec<(String, String)> = Vec::new();
    let mut first_move: Option<(String, String)> = None;
    let mut last_cp_white: Option<i32> = None;
    let mut plies: u32 = 0;
    let mut outcome = natural_end(&pos, &repetitions);

    while outcome.is_none() && plies < config.max_plies {
        if token.is_cancelled() {
            return Err(SimulationError::Cancelled);
        }
        let lines = engine.analyze_position(
            &config.fen,
            &moves_so_far,
            config.multipv.max(1),
            config.movetime_ms,
            variant,
        )?;
        if token.is_cancelled() {
            return Err(SimulationError::Cancelled);
        }
        last_cp_white = lines.first().map(|line| line.cp_white);
        let uci = choose_move(&lines, &pos, config.temperature, rng);
        if uci.is_empty() {
            break;
        }
        let san = pos
            .play_uci_and_san(&uci)
            .map_err(|error| SimulationError::Uci(error.to_string()))?;
        if plies == 0 {
            first_move = Some((uci.clone(), san));
        }
        if let Some((piece, square)) = uci.split_once('@') {
            transitions.push((piece.to_string(), square.to_string()));
        } else if uci.len() >= 4 {
            transitions.push((uci[0..2].to_string(), uci[2..4].to_string()));
        }
        moves_so_far.push(uci);
        *repetitions.entry(repetition_key(&pos)).or_insert(0) += 1;
        plies += 1;
        outcome = natural_end(&pos, &repetitions);
    }

    Ok(SimulatedGame {
        outcome: outcome.unwrap_or_else(|| adjudicate(last_cp_white)),
        plies,
        first_move,
        transitions,
    })
}

/// Runs all games of a simulation, emitting the same per-game progress events
/// as v0.3.3. Cancellation is checked between plies and between games, and
/// partial games are not included in the result (source behaviour).
pub fn run_simulation_with_observer<E, F>(
    id: &str,
    config: &SimulationConfig,
    engine: &mut E,
    token: &CancelToken,
    on_update: F,
) -> Result<SimulationResult, SimulationError>
where
    E: SimulationEngine,
    F: FnMut(&SimulationUpdateEvent, f32, bool),
{
    run_simulation(id, config, engine, token, on_update)
}

fn run_games<E, F>(
    config: &SimulationConfig,
    engine: &mut E,
    token: &CancelToken,
    variant: Variant,
    mut emit: F,
) -> Result<SimulationResult, SimulationError>
where
    E: SimulationEngine,
    F: FnMut(&SimulationUpdateEvent, f32),
{
    let games = config.games;
    let seed = config.seed.unwrap_or(DEFAULT_SIMULATION_SEED);
    let mut rng = SimulationRng::new(seed);
    let mut white_wins = 0u32;
    let mut draws = 0u32;
    let mut black_wins = 0u32;
    let mut total_plies = 0u64;
    let mut first_move_stats: HashMap<String, FirstMoveStats> = HashMap::new();
    let mut path_counts: HashMap<(String, String), u32> = HashMap::new();

    for g in 0..games {
        if token.is_cancelled() {
            return Err(SimulationError::Cancelled);
        }
        let game = simulate_game(config, engine, token, variant, &mut rng)?;
        total_plies += game.plies as u64;
        for (from, to) in game.transitions {
            *path_counts.entry((from, to)).or_insert(0) += 1;
        }
        match game.outcome {
            SimulationOutcome::White => white_wins += 1,
            SimulationOutcome::Draw => draws += 1,
            SimulationOutcome::Black => black_wins += 1,
        }
        if let Some((uci, san)) = &game.first_move {
            let stats = first_move_stats.entry(uci.clone()).or_default();
            stats.san = san.clone();
            stats.total += 1;
            match game.outcome {
                SimulationOutcome::White => stats.white += 1,
                SimulationOutcome::Draw => stats.draw += 1,
                SimulationOutcome::Black => stats.black += 1,
            }
            stats.plies_sum += game.plies as u64;
        }
        let event = SimulationUpdateEvent {
            id: String::new(),
            games_done: g + 1,
            white: white_wins,
            draw: draws,
            black: black_wins,
        };
        let progress = if games > 0 {
            ((g + 1) as f32 / games as f32) * 100.0
        } else {
            100.0
        };
        emit(&event, progress);
    }

    let mut first_moves: Vec<SimulationFirstMove> = first_move_stats
        .into_iter()
        .map(|(uci, stats)| SimulationFirstMove {
            uci,
            san: stats.san,
            total: stats.total,
            white: stats.white,
            draw: stats.draw,
            black: stats.black,
            avg_length: if stats.total > 0 {
                stats.plies_sum as f64 / stats.total as f64
            } else {
                0.0
            },
        })
        .collect();
    first_moves.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.uci.cmp(&b.uci)));

    let mut piece_paths: Vec<PiecePath> = path_counts
        .into_iter()
        .map(|((from, to), count)| PiecePath { from, to, count })
        .collect();
    piece_paths.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.from.cmp(&b.from))
            .then_with(|| a.to.cmp(&b.to))
    });
    piece_paths.truncate(MAX_PIECE_PATHS);

    Ok(SimulationResult {
        games,
        white: white_wins,
        draw: draws,
        black: black_wins,
        avg_length: if games > 0 {
            total_plies as f64 / games as f64
        } else {
            0.0
        },
        first_moves,
        piece_paths,
    })
}

/// Convenience wrapper used by the app layer with the id applied to every
/// emitted update event.
pub fn run_simulation<E, F>(
    id: &str,
    config: &SimulationConfig,
    engine: &mut E,
    token: &CancelToken,
    mut on_update: F,
) -> Result<SimulationResult, SimulationError>
where
    E: SimulationEngine,
    F: FnMut(&SimulationUpdateEvent, f32, bool),
{
    let variant = variant_from_name(&config.variant).unwrap_or(Variant::Standard);
    let result = run_games_named(id, config, engine, token, variant, &mut on_update);
    engine.quit();
    match result {
        Ok(result) => {
            let done = SimulationUpdateEvent {
                id: id.to_string(),
                games_done: config.games,
                white: result.white,
                draw: result.draw,
                black: result.black,
            };
            on_update(&done, 100.0, true);
            Ok(result)
        }
        Err(error) => Err(error),
    }
}

fn run_games_named<E, F>(
    id: &str,
    config: &SimulationConfig,
    engine: &mut E,
    token: &CancelToken,
    variant: Variant,
    emit: &mut F,
) -> Result<SimulationResult, SimulationError>
where
    E: SimulationEngine,
    F: FnMut(&SimulationUpdateEvent, f32, bool),
{
    run_games(config, engine, token, variant, |event, progress| {
        let mut named = event.clone();
        named.id = id.to_string();
        emit(&named, progress, false);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use coach::model::EngineOption;

    const START_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

    struct FakeEngine {
        lines: Vec<PvLine>,
        positions: Vec<Vec<String>>,
    }

    impl FakeEngine {
        fn new(lines: Vec<PvLine>) -> Self {
            Self {
                lines,
                positions: Vec::new(),
            }
        }
    }

    impl SimulationEngine for FakeEngine {
        fn analyze_position(
            &mut self,
            _fen: &str,
            moves: &[String],
            _multipv: u8,
            _movetime_ms: u32,
            _variant: Variant,
        ) -> Result<Vec<PvLine>, SimulationError> {
            self.positions.push(moves.to_vec());
            Ok(self.lines.clone())
        }
    }

    fn pos(fen: &str, variant: Variant) -> GamePosition {
        GamePosition::from_fen_variant(fen, variant).unwrap()
    }

    #[test]
    fn weights_are_positive_and_finite() {
        assert_eq!(move_weight(0, 60.0), 1.0);
        assert!(move_weight(-1000, 60.0) > 0.0);
        assert!(move_weight(1_000_000, 60.0).is_finite());
        assert!(move_weight(-1_000_000, 0.001).is_finite());
    }

    #[test]
    fn best_move_dominates_at_low_temperature() {
        let best = move_weight(100, 0.01);
        let worse = move_weight(-100, 0.01);
        assert!(best / worse > 1e100);
    }

    #[test]
    fn weighted_sampling_follows_weights_and_handles_degenerate() {
        let mut rng = SimulationRng::new(42);
        let mut first = 0;
        for _ in 0..1000 {
            if sample_weighted(&[0.9, 0.1], &mut rng) == 0 {
                first += 1;
            }
        }
        assert!((800..=1000).contains(&first), "picked first {first}");
        assert_eq!(sample_weighted(&[], &mut rng), 0);
        assert!(sample_weighted(&[0.0, 0.0], &mut rng) < 2);
    }

    #[test]
    fn cp_conversion_is_white_pov_and_mates_exceed_adjudication() {
        assert_eq!(score_value_to_cp_white(Score::Cp(50), true), 50);
        assert_eq!(score_value_to_cp_white(Score::Cp(50), false), -50);
        assert!(score_value_to_cp_white(Score::Mate(1), true) > ADJUDICATION_CP);
        assert!(score_value_to_cp_white(Score::Mate(-3), false) > ADJUDICATION_CP);
        assert!(score_value_to_cp_white(Score::Mate(2), false) < -ADJUDICATION_CP);
    }

    #[test]
    fn pv_collector_reads_multipv_bound_and_drops() {
        let mut collector = PvCollector::new(3, true);
        assert!(!collector.ingest_line(
            "info depth 10 multipv 1 score cp 30 pv e2e4 e7e5"
        ));
        assert!(!collector.ingest_line(
            "info depth 10 multipv 2 score cp 20 upperbound pv d2d4"
        ));
        assert!(collector.ingest_line("info depth 12 multipv 2 score mate 2 pv Q@e4"));
        assert!(collector.ingest_line("bestmove e2e4"));
        let lines = collector.into_lines();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], PvLine { uci: "e2e4".into(), cp_white: 30 });
        assert_eq!(lines[1].uci, "Q@e4");
        assert_eq!(lines[1].cp_white, MATE_CP - 2);
    }

    #[test]
    fn natural_ends_match_rules() {
        let start = pos(START_FEN, Variant::Standard);
        assert_eq!(natural_end(&start, &HashMap::new()), None);
        let fool = pos(
            "rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3",
            Variant::Standard,
        );
        assert_eq!(
            natural_end(&fool, &HashMap::new()),
            Some(SimulationOutcome::Black)
        );
        let mut repetitions = HashMap::new();
        repetitions.insert(repetition_key(&start), 3);
        assert_eq!(
            natural_end(&start, &repetitions),
            Some(SimulationOutcome::Draw)
        );
        let koth = pos("8/8/8/8/4K3/8/8/4k3 w - - 0 1", Variant::KingOfTheHill);
        assert_eq!(
            natural_end(&koth, &HashMap::new()),
            Some(SimulationOutcome::White)
        );
        assert_eq!(adjudicate(Some(800)), SimulationOutcome::White);
        assert_eq!(adjudicate(Some(-900)), SimulationOutcome::Black);
        assert_eq!(adjudicate(Some(100)), SimulationOutcome::Draw);
        assert_eq!(adjudicate(None), SimulationOutcome::Draw);
    }

    #[test]
    fn variant_names_map_and_uci_names_round_trip() {
        assert_eq!(variant_from_name("Standard"), Some(Variant::Standard));
        assert_eq!(variant_from_name("Chess960"), Some(Variant::Standard));
        assert_eq!(variant_from_name("Giveaway"), Some(Variant::Antichess));
        assert_eq!(
            variant_from_name("King of the Hill"),
            Some(Variant::KingOfTheHill)
        );
        assert_eq!(variant_from_name("Three-check"), Some(Variant::ThreeCheck));
        assert_eq!(
            variant_from_name("Racing Kings"),
            Some(Variant::RacingKings)
        );
        assert_eq!(variant_from_name("Crazyhouse"), Some(Variant::Crazyhouse));
        assert_eq!(variant_from_name("Horde"), Some(Variant::Horde));
        assert_eq!(variant_from_name("Atomic"), Some(Variant::Atomic));
        for variant in Variant::ALL {
            let name = variant.uci_variant();
            let mapped = variant_from_name(name).unwrap();
            if variant != Variant::Chess960 {
                assert_eq!(mapped, variant, "engine would not understand {name}");
            }
        }
    }

    #[test]
    fn crazyhouse_drop_and_repetition_key_keep_variant_state() {
        let fen = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR[Q] w KQkq - 0 1";
        let mut position = pos(fen, Variant::Crazyhouse);
        let next = parse_game_position_and_apply_moves(fen, &["Q@d4".to_string()], Variant::Crazyhouse).unwrap();
        assert_eq!(next.turn(), Color::Black);
        assert!(!next.to_fen().contains("[Q]"));
        assert!(position.parse_uci("Q@d4").is_ok());
        let checks_a = pos(
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 3+3 0 1",
            Variant::ThreeCheck,
        );
        let checks_b = pos(
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 2+3 0 1",
            Variant::ThreeCheck,
        );
        assert_ne!(repetition_key(&checks_a), repetition_key(&checks_b));
    }

    #[test]
    fn deterministic_games_and_result_sorting() {
        // A one-move forced finish: white plays e2e4 and the engine always picks e7e5;
        // max_plies=2 adjudicates from the last cp score.
        let config = SimulationConfig {
            fen: START_FEN.to_string(),
            moves: Vec::new(),
            variant: "Standard".to_string(),
            engine_path: String::new(),
            engine_options: vec![EngineOption::new("Threads", "1")],
            movetime_ms: 10,
            games: 3,
            max_plies: 2,
            multipv: 1,
            temperature: 60.0,
            seed: Some(7),
        };
        let mut engine = FakeEngine::new(vec![PvLine { uci: "e2e4".into(), cp_white: 800 }]);
        let token = CancelToken::new();
        let result = run_simulation("sim", &config, &mut engine, &token, |_, _, _| {}).unwrap();
        assert_eq!(result.games, 3);
        assert_eq!(result.white, 3);
        assert_eq!(result.avg_length, 2.0);
        assert_eq!(result.first_moves[0].uci, "e2e4");
        assert_eq!(result.first_moves[0].san, "e4");
        assert_eq!(result.first_moves[0].total, 3);
        assert!(result.piece_paths.len() <= MAX_PIECE_PATHS);

        // Same seed reproduces the exact result and JSON round-trips.
        let mut engine2 = FakeEngine::new(vec![PvLine { uci: "e2e4".into(), cp_white: 800 }]);
        let result2 = run_simulation("sim", &config, &mut engine2, &token, |_, _, _| {}).unwrap();
        assert_eq!(result, result2);
        let parsed: SimulationResult = serde_json::from_str(&result.to_json()).unwrap();
        assert_eq!(parsed, result);

        // Cancellation before the first game returns Cancelled.
        token.cancel();
        let mut engine3 = FakeEngine::new(vec![PvLine { uci: "e2e4".into(), cp_white: 800 }]);
        assert!(matches!(
            run_simulation("sim", &config, &mut engine3, &token, |_, _, _| {}),
            Err(SimulationError::Cancelled)
        ));
    }

    #[test]
    fn options_prepare_variant_castling_and_multipv() {
        let config = SimulationConfig {
            engine_options: vec![
                EngineOption::new("Threads", "1"),
                EngineOption::new("MultiPV", "9"),
                EngineOption::new("UCI_Variant", "crazyhouse"),
                EngineOption::new("UCI_Chess960", "true"),
                EngineOption::new("Hash", "32"),
            ],
            multipv: 4,
            ..SimulationConfig::default()
        };
        let options = prepare_simulation_options(
            &config,
            CastlingMode::Standard,
            Variant::Standard,
        );
        assert_eq!(options[0], EngineOption::new("Threads", "1"));
        assert_eq!(options[1], EngineOption::new("Hash", "32"));
        assert_eq!(options[2], EngineOption::new("UCI_Chess960", "false"));
        assert_eq!(options[3], EngineOption::new("MultiPV", "4"));
        let ant = prepare_simulation_options(&config, CastlingMode::Standard, Variant::Antichess);
        assert!(ant.iter().any(|option| option.name == "UCI_Variant" && option.value == "antichess"));
        assert!(ant.iter().any(|option| option.name == "UCI_Chess960" && option.value == "false"));
    }

    #[test]
    fn simulation_registry_cancels_and_removes_only_same_handle() {
        let registry = SimulationRegistry::new();
        let first = std::sync::Arc::new(SimulationHandle::new());
        registry.insert("sim".into(), first.clone());
        assert!(registry.cancel("sim"));
        assert!(first.is_cancelled());
        let replacement = std::sync::Arc::new(SimulationHandle::new());
        registry.insert("sim".into(), replacement.clone());
        assert!(registry.remove_if("sim", &first).is_none());
        assert_eq!(registry.len(), 1);
        assert_eq!(registry.remove_if("sim", &replacement).unwrap().cancel.is_cancelled(), false);
        assert!(registry.is_empty());
    }

    #[test]
    fn start_position_has_legal_fallback_and_zero_games() {
        let mut rng = SimulationRng::new(1);
        let position = pos(START_FEN, Variant::Standard);
        let uci = choose_move(&[], &position, 60.0, &mut rng);
        assert!(position.parse_uci(&uci).is_ok());
        let config = SimulationConfig {
            games: 0,
            ..SimulationConfig::default()
        };
        let mut engine = FakeEngine::new(vec![]);
        let token = CancelToken::new();
        let mut events = 0;
        let result = run_simulation("sim", &config, &mut engine, &token, |_, progress, finished| {
            if finished {
                assert_eq!(progress, 100.0);
                events += 1;
            }
        })
        .unwrap();
        assert_eq!(result.games, 0);
        assert_eq!(result.avg_length, 0.0);
        assert_eq!(events, 1);
    }
}
