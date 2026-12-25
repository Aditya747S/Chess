use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    fmt::Display,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use dashmap::DashMap;
use derivative::Derivative;
use governor::{Quota, RateLimiter};
use log::{info, warn};
use nonzero_ext::*;
use serde::{Deserialize, Serialize};
use shakmaty::{
    fen::Fen, uci::UciMove, variant::Variant, ByColor, CastlingMode, Chess, Color, Position, Role,
};
use specta::Type;
use tauri_specta::Event;
use tokio::sync::{watch, Mutex};
use vampirc_uci::{
    parse_one,
    uci::{Score, ScoreValue},
    UciInfoAttribute, UciMessage, UciOptionConfig,
};

use crate::{
    db::{is_position_in_db, GameQuery, PositionQueryJs},
    engine::{
        engine_move_to_uci, parse_fen_to_position, parse_game_position_and_apply_moves,
        parse_uci_line, variant_from_options, BaseEngine, EngineLog, EngineOption, EngineReader,
        GamePosition, GoMode,
    },
    error::Error,
    progress::update_progress,
    AppState,
};

pub struct EngineProcess {
    base: BaseEngine,
    last_depth: u32,
    best_moves: Vec<BestMoves>,
    last_best_moves: Vec<BestMoves>,
    last_progress: f32,
    options: EngineOptions,
    go_mode: GoMode,
    /// Side to move for the current search, used to estimate time-based progress.
    search_turn: Color,
    running: bool,
    real_multipv: u16,
    start: Instant,
    /// Set while a game owns the process, so analysis leaves the UCI stream alone.
    game_owner: Option<String>,
    /// True while the game's ownership is only a speculative ponder search.
    pondering: bool,
    /// Number of bestmoves still expected from searches stopped by `stop`.
    pending_stop_acks: u32,
    /// Game whose move search analysis preempted; analysis runs a bounded search
    /// with that game's go mode so the game still receives its move.
    deferred_game: Option<(String, GoMode)>,
    /// MultiPV most recently requested by analysis, so a game search keeps
    /// producing full lines while Explain Moves is open.
    analysis_multipv: u16,
    best_move_tx: watch::Sender<Option<EngineBestMove>>,
    last_score_cp: Option<i32>,
}

#[derive(Clone, Debug)]
pub struct EngineBestMove {
    pub uci: String,
    pub score_cp: Option<i32>,
    /// The engine's expected reply, used to ponder on the opponent's turn.
    pub ponder: Option<String>,
    /// True when this bestmove only acknowledges a stop, not a completed search.
    pub stopped: bool,
}

impl EngineProcess {
    async fn new(path: PathBuf) -> Result<(Self, EngineReader), Error> {
        let mut base = BaseEngine::spawn(path).await?;
        base.init_uci().await?;
        let reader = base.take_reader().ok_or(Error::EngineDisconnected)?;
        let (best_move_tx, _) = watch::channel(None);

        Ok((
            Self {
                base,
                last_depth: 0,
                best_moves: Vec::new(),
                last_best_moves: Vec::new(),
                last_progress: 0.0,
                options: EngineOptions::default(),
                real_multipv: 0,
                go_mode: GoMode::Infinite,
                search_turn: Color::White,
                running: false,
                start: Instant::now(),
                game_owner: None,
                pondering: false,
                pending_stop_acks: 0,
                deferred_game: None,
                analysis_multipv: 1,
                best_move_tx,
                last_score_cp: None,
            },
            reader,
        ))
    }

    async fn set_option<T>(&mut self, name: &str, value: T) -> Result<(), Error>
    where
        T: Display,
    {
        self.base.set_option(name, value).await
    }

    async fn set_options(&mut self, options: EngineOptions) -> Result<(), Error> {
        let fen_changed = options.fen != self.options.fen;
        let variant = variant_from_options(&options.extra_options);
        let was_variant = variant_from_options(&self.options.extra_options);
        let pos = parse_game_position_and_apply_moves(&options.fen, &options.moves, variant)?;

        if variant != was_variant {
            if variant == Variant::Chess {
                self.set_option("UCI_Variant", "chess").await?;
            } else {
                self.set_option("UCI_Variant", variant.uci()).await?;
            }
        }

        if variant == Variant::Chess {
            if fen_changed || was_variant != Variant::Chess {
                let fen: Fen = options.fen.parse()?;
                let castling_mode = CastlingMode::detect(fen.as_setup());
                if castling_mode.is_chess960() {
                    self.set_option("UCI_Chess960", "true").await?;
                } else {
                    self.set_option("UCI_Chess960", "false").await?;
                }
            }
        } else if variant != was_variant {
            self.set_option("UCI_Chess960", "false").await?;
        }

        let multipv = options
            .extra_options
            .iter()
            .find(|x| x.name == "MultiPV")
            .map(|x| x.value.parse().unwrap_or(1))
            .unwrap_or(1);

        self.real_multipv = multipv.min(pos.legal_moves_len() as u16);
        self.search_turn = pos.turn();

        for option in &options.extra_options {
            if !self.options.extra_options.contains(option)
                && option.name != "UCI_Chess960"
                && !option.name.eq_ignore_ascii_case("UCI_Variant")
            {
                self.set_option(&option.name, &option.value).await?;
            }
        }

        if fen_changed || options.moves != self.options.moves || variant != was_variant {
            self.set_position(&options.fen, &options.moves, variant)
                .await?;
        }
        self.last_depth = 0;
        self.options = options.clone();
        self.best_moves.clear();
        self.last_best_moves.clear();
        self.last_progress = 0.0;
        Ok(())
    }

    async fn set_position(
        &mut self,
        fen: &str,
        moves: &[String],
        variant: Variant,
    ) -> Result<(), Error> {
        self.base.set_position(fen, moves, variant).await?;
        self.options.fen = fen.to_string();
        self.options.moves = moves.to_owned();
        Ok(())
    }

    async fn go(&mut self, mode: &GoMode) -> Result<(), Error> {
        self.go_mode = mode.clone();
        self.last_score_cp = None;
        self.base.go(mode).await?;
        self.running = true;
        self.start = Instant::now();
        Ok(())
    }

    pub(crate) async fn stop(&mut self) -> Result<(), Error> {
        // Verified against Stockfish: the stopped search always prints its
        // bestmove before the next `go` starts producing lines, even when
        // position/setoption are sent immediately after `stop`.
        if self.running {
            self.pending_stop_acks = self.pending_stop_acks.saturating_add(1);
        }
        self.deferred_game = None;
        self.base.stop().await?;
        self.running = false;
        self.pondering = false;
        Ok(())
    }

    async fn kill(&mut self) -> Result<(), Error> {
        let result = self.base.quit().await;
        // Do not rely on the engine honoring `quit` while busy.
        self.base.kill();
        self.running = false;
        self.pondering = false;
        self.game_owner = None;
        self.deferred_game = None;
        result
    }

    pub(crate) fn get_logs(&self) -> Vec<EngineLog> {
        self.base.get_logs()
    }

    /// Claim the process for a game search and start it immediately. Stopping a
    /// previous search is tracked by pending stop acknowledgements, so there is
    /// no gap in which analysis could claim the process first.
    pub(crate) async fn game_begin_search(
        &mut self,
        game_id: &str,
        mut options: EngineOptions,
        go_mode: &GoMode,
    ) -> Result<watch::Receiver<Option<EngineBestMove>>, Error> {
        self.game_owner = Some(game_id.to_string());
        self.pondering = false;
        self.deferred_game = None;
        let requested = requested_multipv(&options).max(1);
        let multipv = requested.max(self.analysis_multipv).max(1);
        if multipv != requested {
            options
                .extra_options
                .retain(|o| !o.name.eq_ignore_ascii_case("MultiPV"));
            options.extra_options.push(EngineOption {
                name: "MultiPV".to_string(),
                value: multipv.to_string(),
            });
        }
        self.stop().await?;
        self.set_options(options).await?;
        let rx = self.best_move_tx.subscribe();
        self.best_move_tx.send_replace(None);
        self.go(go_mode).await?;
        Ok(rx)
    }

    /// Whether the game still owns this process (analysis did not take it over).
    pub(crate) fn game_owner_is(&self, game_id: &str) -> bool {
        self.game_owner.as_deref() == Some(game_id)
    }

    /// True while an analysis search (not a game) runs on this process.
    pub(crate) fn is_analysis_running(&self) -> bool {
        self.running && self.game_owner.is_none()
    }

    /// Start pondering the opponent's expected reply. The process stays owned by
    /// the game until the ponder is stopped or hits.
    pub(crate) async fn game_ponder(
        &mut self,
        game_id: &str,
        options: EngineOptions,
        go_mode: &GoMode,
    ) -> Result<watch::Receiver<Option<EngineBestMove>>, Error> {
        self.game_owner = Some(game_id.to_string());
        self.pondering = false;
        if self.running {
            self.stop().await?;
        }
        self.deferred_game = None;
        self.set_options(options).await?;
        let rx = self.best_move_tx.subscribe();
        self.best_move_tx.send_replace(None);
        self.go_mode = go_mode.clone();
        self.last_score_cp = None;
        self.base.send(&go_mode.to_ponder_uci_string()).await?;
        self.running = true;
        self.pondering = true;
        self.start = Instant::now();
        Ok(rx)
    }

    /// The opponent played the pondered move: keep searching and turn it into a real search.
    pub(crate) async fn ponder_hit(&mut self) -> Result<(), Error> {
        self.pondering = false;
        self.base.send("ponderhit").await
    }

    /// Release the process back to analysis. Only the game that owns it may do this.
    pub(crate) async fn game_finish(&mut self, game_id: &str) {
        if self
            .deferred_game
            .as_ref()
            .is_some_and(|(id, _)| id == game_id)
        {
            self.deferred_game = None;
        }
        if self.game_owner.as_deref() != Some(game_id) {
            return;
        }
        self.game_owner = None;
        self.pondering = false;
        if self.running {
            let _ = self.stop().await;
        }
    }
}

#[derive(Clone, Serialize, Debug, Derivative, Type)]
#[derivative(Default)]
pub struct BestMoves {
    // u64 because a long search passes u32::MAX nodes. The TypeScript type
    // stays `number`, which holds the count exactly up to 2^53.
    #[specta(type = f64)]
    nodes: u64,
    depth: u32,
    score: Score,
    #[serde(rename = "uciMoves")]
    uci_moves: Vec<String>,
    #[serde(rename = "sanMoves")]
    san_moves: Vec<String>,
    #[derivative(Default(value = "1"))]
    multipv: u16,
    nps: u32,
}

#[derive(Serialize, Debug, Clone, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct BestMovesPayload {
    pub best_lines: Vec<BestMoves>,
    pub engine: String,
    pub tab: String,
    pub fen: String,
    pub moves: Vec<String>,
    pub progress: f64,
}

fn invert_score(score: Score) -> Score {
    let new_value = match score.value {
        ScoreValue::Cp(x) => ScoreValue::Cp(-x),
        ScoreValue::Mate(x) => ScoreValue::Mate(-x),
    };
    let new_wdl = score.wdl.map(|(w, d, l)| (l, d, w));
    Score {
        value: new_value,
        wdl: new_wdl,
        ..score
    }
}

fn score_to_cp(score: &Score) -> Option<i32> {
    match &score.value {
        ScoreValue::Cp(cp) => Some(*cp),
        ScoreValue::Mate(mate) => Some(if *mate > 0 {
            100_000
        } else if *mate < 0 {
            -100_000
        } else {
            0
        }),
    }
}

fn requested_multipv(options: &EngineOptions) -> u16 {
    options
        .extra_options
        .iter()
        .find(|o| o.name.eq_ignore_ascii_case("MultiPV"))
        .and_then(|o| o.value.parse().ok())
        .unwrap_or(1)
}

fn parse_uci_attrs(
    attrs: Vec<UciInfoAttribute>,
    fen: &str,
    moves: &[String],
    variant: Variant,
) -> Result<BestMoves, Error> {
    let mut best_moves = BestMoves::default();

    let mut pos = parse_game_position_and_apply_moves(fen, moves, variant)?;
    let turn = pos.turn();

    for a in attrs {
        match a {
            UciInfoAttribute::Pv(m) => {
                for mv in m {
                    // Keep the valid prefix: one unparsable tail move (variant
                    // notation, null move, ...) must not discard the whole line.
                    let Ok(uci) = engine_move_to_uci(mv).parse::<UciMove>() else {
                        break;
                    };
                    let Ok(san) = pos.uci_to_san_and_play(&uci) else {
                        break;
                    };
                    best_moves.san_moves.push(san.to_string());
                    best_moves.uci_moves.push(uci.to_string());
                }
            }
            UciInfoAttribute::Nps(nps) => {
                best_moves.nps = nps as u32;
            }
            UciInfoAttribute::Nodes(nodes) => {
                best_moves.nodes = nodes;
            }
            UciInfoAttribute::Depth(depth) => {
                best_moves.depth = depth;
            }
            UciInfoAttribute::MultiPv(multipv) => {
                best_moves.multipv = multipv;
            }
            UciInfoAttribute::Score(score) => {
                best_moves.score = score;
            }
            _ => (),
        }
    }

    if best_moves.san_moves.is_empty() {
        return Err(Error::NoMovesFound);
    }

    if turn == Color::Black {
        best_moves.score = invert_score(best_moves.score);
    }

    Ok(best_moves)
}

#[derive(Deserialize, Debug, Clone, Type, Derivative, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
#[derivative(Default)]
pub struct EngineOptions {
    pub fen: String,
    pub moves: Vec<String>,
    pub extra_options: Vec<EngineOption>,
}

#[tauri::command]
#[specta::specta]
pub async fn kill_engines(tab: String, state: tauri::State<'_, AppState>) -> Result<(), Error> {
    // Engine keys are the tab id itself, or "<tab>-<suffix>" for tab-owned games.
    let tab_prefix = format!("{tab}-");
    let keys: Vec<_> = state
        .engine_processes
        .iter()
        .filter(|entry| {
            let owner = entry.key().0.as_str();
            owner == tab || owner.starts_with(&tab_prefix)
        })
        .map(|entry| entry.key().clone())
        .collect();
    let mut first_error = None;
    for key in keys {
        // Take the process out first so the tab's engines are always released,
        // even when one of them fails to quit cleanly.
        let Some(process) = state
            .engine_processes
            .remove(&key)
            .map(|(_, process)| process)
        else {
            continue;
        };
        let mut process = process.lock().await;
        if let Err(error) = process.kill().await {
            first_error.get_or_insert(error);
        }
    }
    match first_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

#[tauri::command]
#[specta::specta]
pub async fn kill_all_engine_processes(state: tauri::State<'_, AppState>) -> Result<(), Error> {
    for flag in state.analysis_cancel_flags.iter() {
        flag.value().store(true, Ordering::SeqCst);
    }
    let keys: Vec<_> = state
        .engine_processes
        .iter()
        .map(|entry| entry.key().clone())
        .collect();
    let mut first_error = None;
    for key in keys {
        let Some(process) = state
            .engine_processes
            .remove(&key)
            .map(|(_, process)| process)
        else {
            continue;
        };
        if let Ok(mut guard) = process.try_lock() {
            if let Err(error) = guard.kill().await {
                first_error.get_or_insert(error);
            }
        };
        // Locked by a busy task: drop our Arc; PID backstop below still kills it.
    }
    crate::engine::kill_all_engines();
    match first_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

#[tauri::command]
#[specta::specta]
pub async fn kill_engine(
    engine: String,
    tab: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), Error> {
    let key = (tab, engine);
    let Some(process) = state
        .engine_processes
        .remove(&key)
        .map(|(_, process)| process)
    else {
        return Ok(());
    };
    let mut process = process.lock().await;
    process.kill().await
}
#[tauri::command]
#[specta::specta]
pub async fn stop_engine(
    engine: String,
    tab: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), Error> {
    let key = (tab, engine);
    if let Some(process) = state.engine_processes.get(&key) {
        let mut process = process.lock().await;
        process.stop().await?;
    }
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn get_engine_logs(
    engine: String,
    tab: String,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<EngineLog>, Error> {
    let key = (tab, engine);
    if let Some(process) = state.engine_processes.get(&key) {
        let process = process.lock().await;
        Ok(process.base.get_logs())
    } else {
        Ok(Vec::new())
    }
}

pub(crate) async fn ensure_engine_process(
    processes: &Arc<DashMap<(String, String), Arc<Mutex<EngineProcess>>>>,
    app: &tauri::AppHandle,
    tab: &str,
    id: &str,
    path: &str,
) -> Result<Arc<Mutex<EngineProcess>>, Error> {
    let key = (tab.to_string(), id.to_string());
    if let Some(process) = processes.get(&key) {
        return Ok(process.value().clone());
    }

    let (process, reader) = EngineProcess::new(PathBuf::from(path)).await?;
    let process = Arc::new(Mutex::new(process));

    match processes.entry(key) {
        dashmap::mapref::entry::Entry::Occupied(existing) => Ok(existing.get().clone()),
        dashmap::mapref::entry::Entry::Vacant(slot) => {
            slot.insert(process.clone());
            spawn_engine_reader(
                app.clone(),
                id.to_string(),
                tab.to_string(),
                process.clone(),
                reader,
                processes.clone(),
            );
            Ok(process)
        }
    }
}

/// Reads the engine's UCI stream for the whole life of the process. The game and
/// the analysis panel share this one process, so all lines (and therefore logs,
/// eval and coach suggestions) come from the same source.
fn spawn_engine_reader(
    app: tauri::AppHandle,
    id: String,
    tab: String,
    process: Arc<Mutex<EngineProcess>>,
    mut reader: EngineReader,
    processes: Arc<DashMap<(String, String), Arc<Mutex<EngineProcess>>>>,
) {
    tokio::spawn(async move {
        let lim = RateLimiter::direct(Quota::per_second(nonzero!(5u32)));
        loop {
            let line = match reader.next_line().await {
                Ok(Some(line)) => line,
                _ => break,
            };
            let mut proc = process.lock().await;
            match parse_uci_line(&line) {
                UciMessage::Info(attrs) => {
                    if proc.pending_stop_acks > 0 {
                        proc.base.log_engine(&line);
                        continue;
                    }
                    match parse_uci_attrs(
                        attrs,
                        &proc.options.fen,
                        &proc.options.moves,
                        variant_from_options(&proc.options.extra_options),
                    ) {
                        Ok(best_moves) => {
                            if best_moves.score.lower_bound == Some(true)
                                || best_moves.score.upper_bound == Some(true)
                            {
                                proc.base.log_engine(&line);
                                continue;
                            }
                            let multipv = best_moves.multipv;
                            let cur_depth = best_moves.depth;
                            let cur_nodes = best_moves.nodes;
                            if multipv as usize == proc.best_moves.len() + 1 {
                                proc.best_moves.push(best_moves);
                                if multipv == proc.real_multipv {
                                    if proc.best_moves.iter().all(|x| x.depth == cur_depth)
                                        && cur_depth >= proc.last_depth
                                    {
                                        let progress = match &proc.go_mode {
                                            GoMode::Depth(depth) => {
                                                (cur_depth as f64 / *depth as f64) * 100.0
                                            }
                                            GoMode::Time(time) => {
                                                (proc.start.elapsed().as_millis() as f64
                                                    / *time as f64)
                                                    * 100.0
                                            }
                                            GoMode::Nodes(nodes) => {
                                                (cur_nodes as f64 / *nodes as f64) * 100.0
                                            }
                                            GoMode::PlayersTime(pt) => {
                                                // No exact budget is known; estimate the
                                                // usual clock/30 + increment so the bar moves
                                                // instead of sitting at 99.99%.
                                                let (clock, inc) =
                                                    if proc.search_turn == Color::White {
                                                        (pt.white, pt.winc)
                                                    } else {
                                                        (pt.black, pt.binc)
                                                    };
                                                let budget = ((clock / 30) + inc).max(200) as f64;
                                                ((proc.start.elapsed().as_millis() as f64 / budget)
                                                    * 100.0)
                                                    .min(99.0)
                                            }
                                            GoMode::Infinite => 99.99,
                                        };
                                        proc.last_depth = cur_depth;
                                        proc.last_score_cp = proc
                                            .best_moves
                                            .first()
                                            .and_then(|m| score_to_cp(&m.score));
                                        // Move the completed set instead of cloning it on
                                        // every info burst; best_moves is cleared below.
                                        proc.last_best_moves = std::mem::take(&mut proc.best_moves);
                                        proc.last_progress = progress as f32;
                                        if lim.check().is_ok() {
                                            let payload = BestMovesPayload {
                                                best_lines: proc.last_best_moves.clone(),
                                                engine: id.clone(),
                                                tab: tab.clone(),
                                                fen: proc.options.fen.clone(),
                                                moves: proc.options.moves.clone(),
                                                progress,
                                            };
                                            if let Err(err) = payload.emit(&app) {
                                                warn!("Failed to emit engine lines: {:?}", err);
                                            }
                                        }
                                    }
                                    proc.best_moves.clear();
                                }
                            }
                        }
                        Err(e) => match e {
                            Error::NoMovesFound => {}
                            _ => {
                                warn!("Failed to parse info line: {}, error: {:?}", line, e);
                            }
                        },
                    }
                }
                UciMessage::BestMove {
                    best_move, ponder, ..
                } => {
                    if proc.pending_stop_acks > 0 {
                        proc.pending_stop_acks -= 1;
                        proc.best_move_tx.send_replace(Some(EngineBestMove {
                            uci: engine_move_to_uci(best_move),
                            score_cp: proc.last_score_cp,
                            ponder: ponder.map(engine_move_to_uci),
                            stopped: true,
                        }));
                        proc.base.log_engine(&line);
                        continue;
                    }
                    let payload = BestMovesPayload {
                        best_lines: proc.last_best_moves.clone(),
                        engine: id.clone(),
                        tab: tab.clone(),
                        fen: proc.options.fen.clone(),
                        moves: proc.options.moves.clone(),
                        progress: 100.0,
                    };
                    if let Err(err) = payload.emit(&app) {
                        warn!("Failed to emit engine best move: {:?}", err);
                    }
                    proc.deferred_game = None;
                    proc.last_progress = 100.0;
                    proc.running = false;
                    proc.best_move_tx.send_replace(Some(EngineBestMove {
                        uci: engine_move_to_uci(best_move),
                        score_cp: proc.last_score_cp,
                        ponder: ponder.map(engine_move_to_uci),
                        stopped: false,
                    }));
                }
                _ => {}
            }
            proc.base.log_engine(&line);
        }

        {
            let mut proc = process.lock().await;
            proc.running = false;
            proc.pending_stop_acks = 0;
            proc.deferred_game = None;
            proc.best_move_tx.send_replace(Some(EngineBestMove {
                uci: String::new(),
                score_cp: None,
                ponder: None,
                stopped: false,
            }));
        }

        let key = (tab, id);
        let is_same = processes
            .get(&key)
            .map(|entry| Arc::ptr_eq(entry.value(), &process))
            .unwrap_or(false);
        if is_same {
            processes.remove(&key);
        }
        info!("Engine process finished: tab: {}, engine: {}", key.0, key.1);
    });
}

/// Spawns a throwaway engine process and plays a very short search on a
/// variant position. Catches engines that advertise a variant but crash or
/// reject its FEN/drop notation, without touching any game or analysis process.
#[tauri::command]
#[specta::specta]
pub async fn probe_engine_variant(
    engine: String,
    fen: String,
    uci_options: Vec<EngineOption>,
    movetime_ms: Option<u32>,
) -> Result<(), Error> {
    let variant = variant_from_options(&uci_options);
    // Validate the FEN locally first: no process is spawned for a bad input.
    let position = GamePosition::parse_fen_with_variant(&fen, variant)?;
    if position.legal_moves_len() == 0 {
        return Ok(());
    }

    let mut proc = BaseEngine::spawn(PathBuf::from(&engine)).await?;
    proc.init_uci().await?;

    for option in &uci_options {
        if option.name.eq_ignore_ascii_case("MultiPV") {
            continue;
        }
        proc.set_option(&option.name, &option.value).await?;
    }

    let castling_mode = fen
        .parse::<Fen>()
        .map(|parsed| CastlingMode::detect(parsed.as_setup()))
        .unwrap_or(CastlingMode::Standard);
    if variant == Variant::Chess {
        let _ = proc
            .set_option(
                "UCI_Chess960",
                if castling_mode.is_chess960() {
                    "true"
                } else {
                    "false"
                },
            )
            .await;
    }

    proc.set_position(&fen, &[], variant).await?;
    proc.send("isready").await?;
    proc.wait_for("readyok").await?;

    let movetime = movetime_ms.unwrap_or(150).clamp(50, 2_000);
    proc.send(&format!("go movetime {movetime}")).await?;

    let reader = proc.reader_mut().ok_or(Error::EngineDisconnected)?;
    let wait_for_bestmove = async {
        while let Some(line) = reader.next_line().await? {
            if line.starts_with("bestmove") {
                return Ok::<(), Error>(());
            }
        }
        Err(Error::EngineDisconnected)
    };
    tokio::time::timeout(
        Duration::from_millis(u64::from(movetime) + 5_000),
        wait_for_bestmove,
    )
    .await
    .map_err(|_| Error::EngineTimeout("variant dry run timed out".to_string()))??;

    let _ = proc.stop().await;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn get_best_moves(
    id: String,
    engine: String,
    tab: String,
    go_mode: GoMode,
    options: EngineOptions,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Option<(f32, Vec<BestMoves>)>, Error> {
    let variant = variant_from_options(&options.extra_options);
    let setup_validation =
        parse_game_position_and_apply_moves(&options.fen, &options.moves, variant);
    if let Err(e) = setup_validation {
        warn!("Invalid position for engine: {:?}", e);
        let process = state
            .engine_processes
            .get(&(tab.clone(), id.clone()))
            .map(|process| process.value().clone());
        if let Some(process) = process {
            process.lock().await.stop().await?;
        }
        return Ok(None);
    }

    let process = ensure_engine_process(&state.engine_processes, &app, &tab, &id, &engine).await?;
    let requested = requested_multipv(&options).max(1);
    let target = parse_game_position_and_apply_moves(&options.fen, &options.moves, variant)?;
    let target_multipv = requested.min(target.legal_moves_len().max(1) as u16);

    let mut process = process.lock().await;
    process.analysis_multipv = requested;

    if process.game_owner.is_some() {
        if process.pondering {
            // Never take the ponder away for an analysis of another variant:
            // the game would be left waiting for a bestmove that never comes.
            if variant_from_options(&process.options.extra_options) != target.variant() {
                return Ok(None);
            }
            // A game only ponders on the opponent's turn, so the visible analysis
            // wins: stop the speculative search and release the game's ownership.
            process.stop().await?;
            process.game_owner = None;
        } else if process.running {
            let current_same = parse_game_position_and_apply_moves(
                &process.options.fen,
                &process.options.moves,
                variant_from_options(&process.options.extra_options),
            )
            .map(|p| p.variant() == target.variant() && p.position_key() == target.position_key())
            .unwrap_or(false);
            if !current_same {
                return Ok(None);
            }
            let same_key =
                process.options.fen == options.fen && process.options.moves == options.moves;
            if same_key && process.real_multipv >= target_multipv {
                return Ok(Some((
                    process.last_progress,
                    process.last_best_moves.clone(),
                )));
            }
            // Take over the game's search without freezing it: keep the game's
            // go mode so the same search still delivers the game's move.
            let (game_id, deferred_go) = match process.deferred_game.clone() {
                Some((id, go)) => (id, go),
                None => (
                    process.game_owner.clone().unwrap_or_default(),
                    process.go_mode.clone(),
                ),
            };
            process.stop().await?;
            process.deferred_game = Some((game_id, deferred_go.clone()));
            process.set_options(options).await?;
            process.go(&deferred_go).await?;
            return Ok(None);
        } else {
            // The game's search just finished; let the game loop consume it.
            return Ok(None);
        }
    }

    if options == process.options && go_mode == process.go_mode && process.running {
        return Ok(Some((
            process.last_progress,
            process.last_best_moves.clone(),
        )));
    }
    if process.running {
        process.stop().await?;
    }
    process.set_options(options).await?;
    process.go(&go_mode).await?;
    Ok(None)
}

#[derive(Serialize, Debug, Default, Type)]
pub struct MoveAnalysis {
    best: Vec<BestMoves>,
    novelty: bool,
    is_sacrifice: bool,
}

#[derive(Deserialize, Debug, Default, Type)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisOptions {
    pub fen: String,
    pub moves: Vec<String>,
    pub annotate_novelties: bool,
    pub reference_db: Option<PathBuf>,
    pub reversed: bool,
}

#[derive(Deserialize, Debug, Clone, Type)]
#[serde(rename_all = "camelCase")]
pub struct DeepAnalysisOptions {
    pub branch_factors: Vec<u8>,
    pub branch_side: String,
    pub variation_length: u8,
    pub eval_window_cp: u32,
    pub cut_bad_lines: bool,
    pub search_mode: String,
    pub total_time_minutes: u32,
    pub time_seconds: u32,
    pub depth_moves: u32,
    pub root_extra_time_seconds: u32,
    pub root_extra_depth_moves: u32,
    /// Analysis paths (SAN moves joined by spaces) to skip entirely.
    #[serde(default)]
    pub ignore_paths: Vec<String>,
    /// Analysis paths whose children bypass the evaluation-window cut.
    #[serde(default)]
    pub force_expand_paths: Vec<String>,
}

#[derive(Serialize, Debug, Clone, Type)]
#[serde(rename_all = "camelCase")]
pub struct DeepAnalysisNode {
    pub path: Vec<String>,
    pub ply: u8,
    pub best: Vec<BestMoves>,
    pub cut_lines: u16,
}

#[derive(Serialize, Debug, Clone, Type)]
#[serde(rename_all = "camelCase")]
pub struct DeepAnalysisResult {
    pub nodes: Vec<DeepAnalysisNode>,
    pub truncated: bool,
}

/// One completed node, streamed while a Deep Analysis run is still going.
/// `id` is the command id, `${runId}-${engineId}`.
#[derive(Clone, Debug, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct DeepAnalysisNodeEvent {
    pub id: String,
    pub node: DeepAnalysisNode,
}

#[derive(Clone)]
struct PendingDeepNode {
    moves: Vec<String>,
    path: Vec<String>,
    ply: u8,
}

fn deep_branch_factor(options: &DeepAnalysisOptions, ply: usize, turn: Color) -> usize {
    let side_can_branch = match options.branch_side.as_str() {
        "white" => turn == Color::White,
        "black" => turn == Color::Black,
        _ => true,
    };
    if !side_can_branch {
        return 1;
    }
    options
        .branch_factors
        .get(ply.min(3))
        .copied()
        .unwrap_or(1)
        .clamp(1, 10) as usize
}

fn deep_node_budget(options: &DeepAnalysisOptions) -> usize {
    let mut frontier = 1usize;
    let mut total = 1usize;
    for ply in 0..usize::from(options.variation_length.min(12)) {
        frontier = frontier.saturating_mul(
            options
                .branch_factors
                .get(ply.min(3))
                .copied()
                .unwrap_or(1)
                .clamp(1, 10) as usize,
        );
        total = total.saturating_add(frontier);
        if total >= 2_000 {
            return 2_000;
        }
    }
    total.max(1)
}

fn deep_go_mode(options: &DeepAnalysisOptions, ply: u8, budget: usize) -> GoMode {
    match options.search_mode.as_str() {
        "totalTime" => {
            let total_ms = u64::from(options.total_time_minutes.max(1)) * 60_000;
            let per_position = (total_ms / budget.max(1) as u64).clamp(50, u64::from(u32::MAX));
            let root_extra = if ply == 0 {
                u64::from(options.root_extra_time_seconds) * 1_000
            } else {
                0
            };
            GoMode::Time(
                per_position
                    .saturating_add(root_extra)
                    .min(u64::from(u32::MAX)) as u32,
            )
        }
        "depth" => {
            let moves = options.depth_moves.max(1)
                + if ply == 0 {
                    options.root_extra_depth_moves
                } else {
                    0
                };
            GoMode::Depth(moves.saturating_mul(2))
        }
        _ => {
            let seconds = options.time_seconds.max(1)
                + if ply == 0 {
                    options.root_extra_time_seconds
                } else {
                    0
                };
            GoMode::Time(seconds.saturating_mul(1_000))
        }
    }
}

async fn deep_search_position(
    proc: &mut EngineProcess,
    reader: &mut EngineReader,
    fen: &str,
    moves: &[String],
    go_mode: GoMode,
    uci_options: &[EngineOption],
    multipv: usize,
    cancel_flag: &AtomicBool,
) -> Result<Vec<BestMoves>, Error> {
    let mut extra_options = uci_options.to_vec();
    let multipv_option = EngineOption {
        name: "MultiPV".to_string(),
        value: multipv.max(1).to_string(),
    };
    if let Some(option) = extra_options
        .iter_mut()
        .find(|option| option.name == "MultiPV")
    {
        *option = multipv_option;
    } else {
        extra_options.push(multipv_option);
    }
    proc.set_options(EngineOptions {
        fen: fen.to_string(),
        moves: moves.to_vec(),
        extra_options,
    })
    .await?;
    proc.go(&go_mode).await?;

    let target = usize::from(proc.real_multipv.max(1));
    let mut latest = BTreeMap::<u16, BestMoves>::new();
    let mut complete = Vec::new();
    let mut stop_sent = false;
    loop {
        tokio::select! {
            result = reader.next_line() => {
                let line = result?.ok_or(Error::EngineDisconnected)?;
                proc.base.log_engine(&line);
                match parse_uci_line(&line) {
                    UciMessage::Info(attrs) => {
                        if let Ok(best) = parse_uci_attrs(attrs, fen, moves, variant_from_options(uci_options)) {
                            latest.insert(best.multipv.max(1), best);
                            if latest.len() >= target {
                                let mut lines = latest.values().cloned().take(target).collect::<Vec<_>>();
                                lines.sort_by_key(|line| line.multipv);
                                if lines.len() == target && lines.iter().all(|line| line.depth == lines[0].depth) {
                                    complete = lines;
                                }
                            }
                        }
                    }
                    UciMessage::BestMove { .. } => break,
                    _ => {}
                }
            }
            _ = tokio::time::sleep(std::time::Duration::from_millis(100)), if !stop_sent => {
                if cancel_flag.load(Ordering::SeqCst) {
                    proc.stop().await?;
                    stop_sent = true;
                }
            }
        }
    }
    if cancel_flag.load(Ordering::SeqCst) {
        return Err(Error::AnalysisCancelled);
    }
    if complete.is_empty() {
        complete = latest.into_values().collect();
        complete.sort_by_key(|line| line.multipv);
    }
    Ok(complete)
}

#[tauri::command]
#[specta::specta]
pub async fn deep_analyze(
    id: String,
    engine: String,
    fen: String,
    moves: Vec<String>,
    options: DeepAnalysisOptions,
    uci_options: Vec<EngineOption>,
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<DeepAnalysisResult, Error> {
    if options.branch_factors.len() < 4
        || options.variation_length == 0
        || options.variation_length > 12
        || options.eval_window_cp > 5_000
    {
        return Err(Error::InvalidAnalysisOptions);
    }
    let cancel_flag = Arc::new(AtomicBool::new(false));
    state
        .analysis_cancel_flags
        .insert(id.clone(), cancel_flag.clone());
    let mut proc = match EngineProcess::new(PathBuf::from(engine)).await {
        Ok((proc, reader)) => (proc, reader),
        Err(error) => {
            state.analysis_cancel_flags.remove(&id);
            state.deep_ignored.remove(&id);
            state.deep_forced.remove(&id);
            return Err(error);
        }
    };
    let budget = deep_node_budget(&options);
    let max_nodes = 2_000usize;
    let mut queue = VecDeque::from([PendingDeepNode {
        moves,
        path: Vec::new(),
        ply: 0,
    }]);
    let mut result = Vec::new();
    let mut visited = 0usize;
    let mut truncated = false;
    // Transpositions: the same position reached by another move order is
    // analyzed once, like ECA's unique nodes.
    let mut seen_positions = HashSet::new();

    let analysis_result: Result<(), Error> = async {
        while let Some(node) = queue.pop_front() {
            if cancel_flag.load(Ordering::SeqCst) {
                return Err(Error::AnalysisCancelled);
            }
            if visited >= max_nodes {
                truncated = true;
                break;
            }
            let path_key = node.path.join(" ");
            let ignored = state
                .deep_ignored
                .get(&id)
                .map(|paths| paths.value().clone())
                .unwrap_or_default();
            let forced = state
                .deep_forced
                .get(&id)
                .map(|paths| paths.value().clone())
                .unwrap_or_default();
            if options
                .ignore_paths
                .iter()
                .chain(ignored.iter())
                .any(|path| path == &path_key)
            {
                continue;
            }
            let force_expand = options
                .force_expand_paths
                .iter()
                .chain(forced.iter())
                .any(|path| path == &path_key);
            let variant = variant_from_options(&uci_options);
            let position = parse_game_position_and_apply_moves(&fen, &node.moves, variant)?;
            if !seen_positions.insert(position.to_fen_string()) {
                continue;
            }
            let multipv = deep_branch_factor(&options, usize::from(node.ply), position.turn());
            let best = deep_search_position(
                &mut proc.0,
                &mut proc.1,
                &fen,
                &node.moves,
                deep_go_mode(&options, node.ply, budget),
                &uci_options,
                multipv,
                &cancel_flag,
            )
            .await?;
            visited += 1;
            update_progress(
                &state.progress_state,
                &app,
                id.clone(),
                (visited as f32 / budget as f32 * 100.0).min(99.0),
                false,
            )?;

            let best_score = best.first().and_then(best_score_cp);
            let mut cut_lines = 0u16;
            result.push(DeepAnalysisNode {
                path: node.path.clone(),
                ply: node.ply,
                best: best.clone(),
                cut_lines: 0,
            });

            if node.ply < options.variation_length.min(12) && !position.is_game_over() {
                for candidate in best.iter().take(multipv) {
                    let Some(uci) = candidate.uci_moves.first() else {
                        continue;
                    };
                    if options.cut_bad_lines && !force_expand {
                        if let (Some(best_score), Some(score)) = (best_score, best_score_cp(candidate))
                        {
                            let loss = match position.turn() {
                                Color::White => best_score - score,
                                Color::Black => score - best_score,
                            };
                            if loss > options.eval_window_cp as i32 {
                                cut_lines = cut_lines.saturating_add(1);
                                continue;
                            }
                        }
                    }
                    let uci_move = UciMove::from_ascii(uci.as_bytes())?;
                    let mut child_position = position.clone();
                    let san = child_position.uci_to_san_and_play(&uci_move)?.to_string();
                    let mut child_moves = node.moves.clone();
                    child_moves.push(uci.clone());
                    let mut child_path = node.path.clone();
                    child_path.push(san);
                    queue.push_back(PendingDeepNode {
                        moves: child_moves,
                        path: child_path,
                        ply: node.ply.saturating_add(1),
                    });
                }
            }
            if let Some(last) = result.last_mut() {
                last.cut_lines = cut_lines;
                // Stream the finished node; a failed emit costs live updates, not the run.
                let _ = DeepAnalysisNodeEvent {
                    id: id.clone(),
                    node: last.clone(),
                }
                .emit(&app);
            }
        }
        Ok(())
    }
    .await;

    match analysis_result {
        Ok(()) => {
            let _ = proc.0.kill().await;
            update_progress(&state.progress_state, &app, id.clone(), 100.0, true)?;
            state.analysis_cancel_flags.remove(&id);
            state.deep_ignored.remove(&id);
            state.deep_forced.remove(&id);
            Ok(DeepAnalysisResult {
                nodes: result,
                truncated,
            })
        }
        Err(error) => {
            let _ = proc.0.kill().await;
            state.analysis_cancel_flags.remove(&id);
            state.deep_ignored.remove(&id);
            state.deep_forced.remove(&id);
            if matches!(&error, Error::AnalysisCancelled) {
                let _ = update_progress(&state.progress_state, &app, id.clone(), 0.0, true);
            }
            Err(error)
        }
    }
}

fn best_score_cp(best: &BestMoves) -> Option<i32> {
    match &best.score.value {
        ScoreValue::Cp(value) => Some(*value),
        ScoreValue::Mate(value) => Some(100_000 * value.signum()),
    }
}

#[tauri::command]
#[specta::specta]
pub async fn cancel_analysis(id: String, state: tauri::State<'_, AppState>) -> Result<(), Error> {
    if let Some(flag) = state.analysis_cancel_flags.get(&id) {
        flag.store(true, Ordering::SeqCst);
    }
    Ok(())
}

/// Steering for a running Deep Analysis: paths to skip and paths to keep
/// expanding past the evaluation window. Replaces the previous sets.
#[tauri::command]
#[specta::specta]
pub fn set_deep_steering(
    id: String,
    ignore: Vec<String>,
    force: Vec<String>,
    state: tauri::State<'_, AppState>,
) {
    state.deep_ignored.insert(id.clone(), ignore);
    state.deep_forced.insert(id, force);
}

/// Floor for one position in a batch analysis: slow machines and long fixed-depth
/// searches are not cut off, while a hung engine still gets stopped.
const MIN_POSITION_DEADLINE: Duration = Duration::from_secs(300);

/// Five times the per-move budget leaves headroom for a hard position. Time
/// searches state their budget; depth/node searches use the observed move time.
fn position_deadline(go_mode: &GoMode, observed_move_time: Option<Duration>) -> Duration {
    let budget = match go_mode {
        GoMode::Time(ms) => Some(Duration::from_millis(u64::from(*ms))),
        GoMode::Infinite => None,
        _ => observed_move_time,
    };
    match budget {
        Some(budget) => MIN_POSITION_DEADLINE.max(budget.saturating_mul(5)),
        None => MIN_POSITION_DEADLINE,
    }
}

#[tauri::command]
#[specta::specta]
pub async fn analyze_game(
    id: String,
    engine: String,
    go_mode: GoMode,
    options: AnalysisOptions,
    uci_options: Vec<EngineOption>,
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<Vec<MoveAnalysis>, Error> {
    let cancel_flag = Arc::new(AtomicBool::new(false));
    state
        .analysis_cancel_flags
        .insert(id.clone(), cancel_flag.clone());

    let path = PathBuf::from(&engine);
    let mut analysis: Vec<MoveAnalysis> = Vec::new();

    let (mut proc, mut reader) = match EngineProcess::new(path).await {
        Ok(pair) => pair,
        Err(error) => {
            state.analysis_cancel_flags.remove(&id);
            return Err(error);
        }
    };

    let run_result: Result<Vec<MoveAnalysis>, Error> = async {
        let variant = variant_from_options(&uci_options);
        let initial_fen: Fen = options.fen.parse()?;
        let mut game = GamePosition::parse_fen_with_variant(&options.fen, variant)?;
        let mut standard: Option<Chess> = if variant == Variant::Chess {
            Some(parse_fen_to_position(&options.fen)?)
        } else {
            None
        };
        let mut fens: Vec<(Fen, Vec<String>, bool)> = vec![(initial_fen, vec![], false)];

        for (i, m) in options.moves.iter().enumerate() {
            let uci = UciMove::from_ascii(m.as_bytes())?;
            let previous_standard = standard.clone();
            game.play_uci(&uci)?;
            if let Some(chess) = standard.as_mut() {
                let mv = uci.to_move(chess)?;
                chess.play_unchecked(mv);
            }
            if !game.is_game_over() {
                let is_sacrifice = match (previous_standard.as_ref(), standard.as_ref()) {
                    (Some(prev), Some(cur)) => {
                        let prev_eval = naive_eval(prev);
                        let cur_eval = -naive_eval(cur);
                        prev_eval > cur_eval + 100
                    }
                    _ => false,
                };
                fens.push((
                    game.to_fen_string().parse()?,
                    options.moves.iter().take(i + 1).cloned().collect(),
                    is_sacrifice,
                ));
            }
        }

        if options.reversed {
            fens.reverse();
        }

        let mut novelty_found = false;
        // Running estimate of how long one move takes here, for depth/node searches.
        let mut observed_move_time: Option<Duration> = None;
        let mut observed_moves: u32 = 0;

        for (i, (_, moves, _)) in fens.iter().enumerate() {
            if cancel_flag.load(Ordering::SeqCst) {
                return Err(Error::AnalysisCancelled);
            }

            update_progress(
                &state.progress_state,
                &app,
                id.clone(),
                (i as f32 / fens.len() as f32) * 100.0,
                false,
            )?;

            let mut extra_options = uci_options.clone();
            if !extra_options.iter().any(|x| x.name == "MultiPV") {
                extra_options.push(EngineOption {
                    name: "MultiPV".to_string(),
                    value: "2".to_string(),
                });
            } else {
                extra_options.iter_mut().for_each(|x| {
                    if x.name == "MultiPV" {
                        x.value = "2".to_string();
                    }
                });
            }

            proc.set_options(EngineOptions {
                fen: options.fen.clone(),
                moves: moves.clone(),
                extra_options,
            })
            .await?;

            proc.go(&go_mode).await?;

            // An engine that stops responding must not stall the whole batch.
            // A time search knows its budget; fixed depth/nodes are estimated
            // from how long moves actually took on this machine.
            let position_timeout = position_deadline(&go_mode, observed_move_time);

            let mut current_analysis = MoveAnalysis::default();
            // One deadline for the whole position, not per line: an engine that
            // keeps streaming info lines without a bestmove must not run forever.
            let search_start = Instant::now();
            let deadline = search_start + position_timeout;
            loop {
                let remaining = deadline.saturating_duration_since(Instant::now());
                let line = match tokio::time::timeout(remaining, reader.next_line()).await {
                    Ok(Ok(Some(line))) => line,
                    Ok(Ok(None)) => return Err(Error::EngineDisconnected),
                    Ok(Err(error)) => return Err(error.into()),
                    Err(_) => {
                        let _ = proc.base.stop().await;
                        return Err(Error::EngineTimeout(format!(
                            "no response for {position_timeout:?} at position {}",
                            i + 1
                        )));
                    }
                };
                if cancel_flag.load(Ordering::SeqCst) {
                    return Err(Error::AnalysisCancelled);
                }
                match parse_uci_line(&line) {
                    UciMessage::Info(attrs) => {
                        if let Ok(best_moves) =
                            parse_uci_attrs(attrs, &proc.options.fen, moves, variant)
                        {
                            let multipv = best_moves.multipv;
                            let cur_depth = best_moves.depth;
                            if multipv as usize == proc.best_moves.len() + 1 {
                                proc.best_moves.push(best_moves);
                                if multipv == proc.real_multipv {
                                    if proc.best_moves.iter().all(|x| x.depth == cur_depth)
                                        && cur_depth >= proc.last_depth
                                    {
                                        current_analysis.best = proc.best_moves.clone();
                                        proc.last_depth = cur_depth;
                                    }
                                    proc.best_moves.clear();
                                }
                            } else if multipv == 1 {
                                proc.best_moves.clear();
                                proc.best_moves.push(best_moves);
                            }
                        }
                    }
                    UciMessage::BestMove { .. } => {
                        proc.running = false;
                        break;
                    }
                    _ => {}
                }
            }
            let elapsed = search_start.elapsed();
            observed_move_time = Some(match (observed_move_time, observed_moves) {
                (Some(previous), moves) if moves > 0 => (previous * moves + elapsed) / (moves + 1),
                _ => elapsed,
            });
            observed_moves += 1;
            analysis.push(current_analysis);
        }

        if options.reversed {
            analysis.reverse();
            fens.reverse();
        }

        for (i, analysis) in analysis.iter_mut().enumerate() {
            let fen = &fens[i].0;
            let query = PositionQueryJs {
                fen: fen.to_string(),
                type_: "exact".to_string(),
            };

            analysis.is_sacrifice = fens[i].2;
            if options.annotate_novelties && !novelty_found {
                if let Some(reference) = options.reference_db.clone() {
                    analysis.novelty = !is_position_in_db(
                        reference,
                        GameQuery::new().position(query.clone()).clone(),
                        state.clone(),
                    )
                    .await?;
                    if analysis.novelty {
                        novelty_found = true;
                    }
                } else {
                    return Err(Error::MissingReferenceDatabase);
                }
            }
        }

        Ok(analysis)
    }
    .await;

    // Always kill the spawned UCI process and release the cancel flag, on both success and error.
    let _ = proc.kill().await;
    state.analysis_cancel_flags.remove(&id);

    match run_result {
        Ok(result) => {
            update_progress(&state.progress_state, &app, id.clone(), 100.0, true)?;
            Ok(result)
        }
        Err(error) => {
            if matches!(&error, Error::AnalysisCancelled) {
                let _ = update_progress(&state.progress_state, &app, id.clone(), 0.0, true);
            }
            Err(error)
        }
    }
}

fn count_material(position: &Chess) -> i32 {
    if position.is_checkmate() {
        return -10000;
    }
    let material: ByColor<i32> = position.board().material().map(|p| {
        p.pawn as i32 * piece_value(Role::Pawn)
            + p.knight as i32 * piece_value(Role::Knight)
            + p.bishop as i32 * piece_value(Role::Bishop)
            + p.rook as i32 * piece_value(Role::Rook)
            + p.queen as i32 * piece_value(Role::Queen)
    });
    if position.turn() == Color::White {
        material.white - material.black
    } else {
        material.black - material.white
    }
}

fn piece_value(role: Role) -> i32 {
    match role {
        Role::Pawn => 90,
        Role::Knight => 300,
        Role::Bishop => 300,
        Role::Rook => 500,
        Role::Queen => 1000,
        _ => 0,
    }
}

fn qsearch(position: &Chess, mut alpha: i32, beta: i32) -> i32 {
    let stand_pat = count_material(position);

    if stand_pat >= beta {
        return beta;
    }
    if alpha < stand_pat {
        alpha = stand_pat;
    }
    let legal_moves = position.legal_moves();
    let mut captures: Vec<_> = legal_moves.iter().filter(|m| m.is_capture()).collect();

    captures.sort_by(|a, b| {
        let a_value = piece_value(a.capture().unwrap());
        let b_value = piece_value(b.capture().unwrap());
        b_value.cmp(&a_value)
    });

    for capture in captures {
        let mut new_position = position.clone();
        new_position.play_unchecked(*capture);
        let score = -qsearch(&new_position, -beta, -alpha);
        if score >= beta {
            return beta;
        }
        if score > alpha {
            alpha = score;
        }
    }

    alpha
}

fn naive_eval(pos: &Chess) -> i32 {
    pos.legal_moves()
        .iter()
        .map(|mv| {
            let mut new_position = pos.clone();
            new_position.play_unchecked(*mv);
            -qsearch(&new_position, i32::MIN, i32::MAX)
        })
        .max()
        .unwrap_or(i32::MIN)
}

#[cfg(test)]
mod tests {
    use shakmaty::{EnPassantMode, FromSetup};

    use super::*;

    fn pos(fen: &str) -> Chess {
        let fen: Fen = fen.parse().unwrap();
        Chess::from_setup(fen.into_setup(), CastlingMode::Chess960).unwrap()
    }

    #[test]
    fn eval_start_pos() {
        assert_eq!(naive_eval(&Chess::default()), 0);
    }

    #[test]
    fn eval_scandi() {
        let position = pos("rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2");
        assert_eq!(naive_eval(&position), 0);
    }

    #[test]
    fn eval_hanging_pawn() {
        let position = pos("r1bqkbnr/ppp1pppp/2n5/1B1p4/4P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 3 3");
        assert_eq!(naive_eval(&position), 90);
    }

    #[test]
    fn eval_complex_center() {
        let position = pos("r1bqkbnr/ppp2ppp/2n5/1B1pp3/4P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 0 4");
        assert_eq!(naive_eval(&position), 90);
    }

    #[test]
    fn eval_in_check() {
        let position = pos("r1bqkbnr/ppp2ppp/2B5/3pp3/4P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 0 4");
        assert_eq!(naive_eval(&position), -90);
    }

    #[test]
    fn eval_rook_stack() {
        let position = pos("rnrq4/8/8/1R6/1R6/1R5K/1Q6/7k w - - 0 1");
        assert_eq!(naive_eval(&position), 10000);
    }

    #[test]
    fn eval_rook_stack2() {
        let position = pos("rnrq4/8/8/1R6/1Q6/1R5K/1R6/7k w - - 0 1");
        assert_eq!(naive_eval(&position), 10000);
    }

    #[test]
    fn eval_opera_game1() {
        let position = pos("4kb1r/p2rqppp/5n2/1B2p1B1/4P3/1Q6/PPP2PPP/2K4R w k - 0 14");
        assert_eq!(naive_eval(&position), -120);
    }

    #[test]
    fn eval_opera_game2() {
        let position = pos("4kb1r/p2rqppp/5n2/1B2p1B1/4P3/1Q6/PPP2PPP/2KR4 b k - 1 14");
        assert_eq!(naive_eval(&position), 20);
    }

    #[test]
    fn parse_uci_attrs_keeps_node_counts_above_u32_max() {
        let UciMessage::Info(attrs) =
            parse_one("info depth 40 nodes 10400457464 nps 9000000 score cp 20 pv e2e4")
        else {
            panic!("not an info line");
        };
        let fen = Fen::from_position(&Chess::default(), EnPassantMode::Legal).to_string();
        let best_moves = parse_uci_attrs(attrs, &fen, &[], shakmaty::variant::Variant::Chess).unwrap();
        assert_eq!(best_moves.nodes, 10_400_457_464);
    }
}

#[derive(Type, Default, Serialize, Debug)]
pub struct EngineConfig {
    pub name: String,
    pub options: Vec<UciOptionConfig>,
}

#[tauri::command]
#[specta::specta]
pub async fn get_engine_config(path: PathBuf) -> Result<EngineConfig, Error> {
    let mut base = BaseEngine::spawn(path).await?;

    base.send("uci").await?;

    let mut config = EngineConfig::default();

    let reader = base.reader_mut().ok_or(Error::EngineDisconnected)?;
    while let Some(line) = reader.next_line().await? {
        if let UciMessage::Id {
            name: Some(name),
            author: _,
        } = parse_one(&line)
        {
            config.name = name;
        }
        if let UciMessage::Option(opt) = parse_one(&line) {
            config.options.push(opt);
        }
        if let UciMessage::UciOk = parse_one(&line) {
            break;
        }
    }
    println!("{:?}", config);
    base.quit().await?;
    Ok(config)
}
