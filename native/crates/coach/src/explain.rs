//! Explain Moves domain matching v0.3.3 `ExplainMovesModal.tsx`,
//! `state/workbench.ts` (`explainEngineOwner`), `src-tauri/src/coach.rs`
//! (`analyze_all_moves`) and `probe_engine_variant` helper semantics.
//!
//! v0.3.3 Explain Moves is engine-line driven; there is no LLM/network prompt
//! or model result parser in the baseline. The typed request/response models
//! below cover the engine search plans, UCI info parsing/validation, candidate
//! extraction and deterministic formatting. Engine I/O stays behind
//! [`ExplainEngineHost`].

use std::collections::BTreeMap;

use chess_core::{Color, CoreError, GamePosition, Variant};
use serde::{Deserialize, Serialize};

use crate::coach::{
    classify_move_quality, list_move_descriptors, MoveQuality, MoveReason,
};
use crate::engines::{
    dry_run_options, is_chess960_variant, parse_position, rules_from_variant, uci_variant_option_value,
    variant_from_options,
};
use crate::i18n::Message;
use crate::model::{BoardShape, EngineLine, EngineOption, GoMode};
use crate::score::{format_score, ScoreValue};

pub const DEFAULT_EXPLAIN_LIMIT: f64 = 20.0;
pub const MAX_EXPLAIN_LIMIT: f64 = 64.0;
pub const EXPLAIN_GO_MODE: GoMode = GoMode::Time(2000);
pub const EXPLAIN_SEARCH_TIMEOUT_MS: u64 = 8000;
pub const DEFAULT_ANALYZE_MOVETIME_MS: u32 = 1200;
pub const MIN_ANALYZE_MOVETIME_MS: u32 = 200;
pub const MAX_ANALYZE_MOVETIME_MS: u32 = 10_000;
pub const DEFAULT_ANALYZE_LIMIT: u16 = 10;
pub const MAX_ANALYZE_LIMIT: u16 = 20;
pub const MAX_PV_SAN: usize = 6;
pub const DEFAULT_PROBE_MOVETIME_MS: u32 = 150;
pub const MIN_PROBE_MOVETIME_MS: u32 = 50;
pub const MAX_PROBE_MOVETIME_MS: u32 = 2_000;

/// `explainEngineOwnerAtom`: engine processes driven by Explain Moves for one
/// tab. Analysis leaves these processes alone.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplainOwner {
    pub tab: String,
    pub engines: Vec<String>,
}

impl ExplainOwner {
    pub fn new(tab: impl Into<String>, engine_id: impl Into<String>) -> Self {
        Self {
            tab: tab.into(),
            engines: vec![engine_id.into()],
        }
    }

    pub fn owns(&self, tab: &str, engine_id: &str) -> bool {
        self.tab == tab && self.engines.iter().any(|id| id == engine_id)
    }

    pub fn is_owner(owner: Option<&Self>, tab: &str, engine_id: &str) -> bool {
        owner.is_some_and(|owner| owner.owns(tab, engine_id))
    }
}

/// Local engine row used by Explain Moves selection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExplainEngine {
    pub id: String,
    pub name: String,
    pub local: bool,
    pub loaded: bool,
    pub settings: Vec<EngineOption>,
    pub go: Option<GoMode>,
}

/// Active engines: loaded or playing local engines in configured order.
pub fn active_explain_engines<'a>(
    engines: &'a [ExplainEngine],
    playing_ids: &[String],
) -> Vec<&'a ExplainEngine> {
    engines
        .iter()
        .filter(|engine| {
            engine.local
                && (engine.loaded || playing_ids.iter().any(|id| id == &engine.id))
        })
        .collect()
}

/// Stored engine id if still active, otherwise the first active engine.
pub fn select_explain_engine<'a>(
    engines: &'a [ExplainEngine],
    playing_ids: &[String],
    stored_engine_id: Option<&str>,
) -> Option<&'a ExplainEngine> {
    let active = active_explain_engines(engines, playing_ids);
    if let Some(stored) = stored_engine_id {
        if let Some(found) = active.iter().find(|engine| engine.id == stored) {
            return Some(*found);
        }
    }
    active.first().copied()
}

/// Stored `explain-moves-limit` parsing: finite values >= 1 clamp to 64,
/// otherwise default 20 (the UI NumberInput value as a number).
pub fn parse_explain_limit(stored: Option<&str>) -> f64 {
    let parsed = stored
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .and_then(|text| text.parse::<f64>().ok())
        .unwrap_or(0.0);
    if parsed.is_finite() && parsed >= 1.0 {
        parsed.min(MAX_EXPLAIN_LIMIT)
    } else {
        DEFAULT_EXPLAIN_LIMIT
    }
}

/// `updateExplainLimit`: rounds, `0/NaN` becomes 20, clamps 1..64.
pub fn update_explain_limit(value: f64) -> u16 {
    let rounded = if value.is_finite() { value.round() } else { 0.0 };
    let fallback = if rounded == 0.0 { 20.0 } else { rounded };
    fallback.clamp(1.0, MAX_EXPLAIN_LIMIT) as u16
}

/// `maxPv = max(1, min(engineMax, legalMoveCount, explainLimit))`.
pub fn explain_max_pv(
    engine_max: Option<u32>,
    legal_move_count: usize,
    explain_limit: f64,
) -> u16 {
    let legal = legal_move_count.max(1) as f64;
    let engine_max = engine_max.map(f64::from).unwrap_or(legal);
    let max_pv = 1.0f64.max(engine_max.min(legal).min(explain_limit));
    max_pv.floor().max(1.0) as u16
}

fn variant_options(variant: Option<&str>) -> Vec<EngineOption> {
    match uci_variant_option_value(variant) {
        Some(value) => vec![EngineOption::new("UCI_Variant", value)],
        None => Vec::new(),
    }
}

/// `explainOptionsFor`: engine settings minus `MultiPV`/`Threads`/`Hash` and
/// `UCI_Variant`, then variant option, `Threads 1`, `Hash 64`, `MultiPV`.
pub fn explain_options_for(
    settings: Option<&[EngineOption]>,
    variant: Option<&str>,
    max_pv: u16,
) -> Vec<EngineOption> {
    let base_options: Vec<EngineOption> = settings
        .unwrap_or(&[])
        .iter()
        .filter(|option| !option.name_matches("uci_variant"))
        .cloned()
        .collect();
    let mut options: Vec<EngineOption> = base_options
        .into_iter()
        .filter(|option| {
            !option.name_matches("multipv")
                && !option.name_matches("threads")
                && !option.name_matches("hash")
        })
        .collect();
    options.extend(variant_options(variant));
    options.push(EngineOption::new("Threads", "1"));
    options.push(EngineOption::new("Hash", "64"));
    options.push(EngineOption::new("MultiPV", max_pv.to_string()));
    options
}

/// `restoreOptions`: tab settings without `UCI_Variant`, preserving the
/// tab's `MultiPV` (default 1) and adding the variant option back.
pub fn restore_options_for(
    settings: Option<&[EngineOption]>,
    variant: Option<&str>,
) -> Vec<EngineOption> {
    let base_options: Vec<EngineOption> = settings
        .unwrap_or(&[])
        .iter()
        .filter(|option| !option.name_matches("uci_variant"))
        .cloned()
        .collect();
    let tab_multi_pv = base_options
        .iter()
        .find(|option| option.name_matches("multipv"))
        .map(|option| option.value.clone())
        .unwrap_or_else(|| "1".to_owned());
    let mut options: Vec<EngineOption> = base_options
        .into_iter()
        .filter(|option| !option.name_matches("multipv"))
        .collect();
    options.extend(variant_options(variant));
    options.push(EngineOption::new("MultiPV", tab_multi_pv));
    options
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExplainSearchPlan {
    pub fen: String,
    pub moves: Vec<String>,
    pub go: GoMode,
    pub options: Vec<EngineOption>,
}

impl ExplainSearchPlan {
    pub fn to_engine_request(&self, search_id: u64, owner: engine::OwnerTag) -> engine::SearchRequest {
        engine::SearchRequest {
            search_id,
            owner,
            fen: self.fen.clone(),
            moves: self.moves.clone(),
            limits: self.go.to_limits(),
            ponder: false,
        }
    }
}

/// Plan the live MultiPV Explain Moves search.
pub fn plan_live_explain_search(
    search_fen: &str,
    search_moves: &[String],
    settings: Option<&[EngineOption]>,
    variant: Option<&str>,
    legal_move_count: usize,
    engine_max: Option<u32>,
    explain_limit: f64,
) -> ExplainSearchPlan {
    let max_pv = explain_max_pv(engine_max, legal_move_count, explain_limit);
    ExplainSearchPlan {
        fen: search_fen.to_owned(),
        moves: search_moves.to_vec(),
        go: EXPLAIN_GO_MODE,
        options: explain_options_for(settings, variant, max_pv),
    }
}

/// Plan the reply search for a pinned/selected move (MultiPV 1) starting at
/// the search position plus the played UCI move.
pub fn plan_pinned_explain_search(
    search_fen: &str,
    search_moves: &[String],
    pinned_uci: &str,
    settings: Option<&[EngineOption]>,
    variant: Option<&str>,
) -> ExplainSearchPlan {
    let mut moves = search_moves.to_vec();
    moves.push(pinned_uci.to_owned());
    ExplainSearchPlan {
        fen: search_fen.to_owned(),
        moves,
        go: EXPLAIN_GO_MODE,
        options: explain_options_for(settings, variant, 1),
    }
}

/// Matches `searchForLines` payload filtering: same engine, tab, fen and exact
/// moves list. `progress >= 100` completes a search; non-empty lines update
/// the latest fallback.
pub fn payload_matches(
    engine_id: &str,
    tab: &str,
    plan: &ExplainSearchPlan,
    payload_engine: &str,
    payload_tab: &str,
    payload_fen: &str,
    payload_moves: &[String],
) -> bool {
    payload_engine == engine_id
        && payload_tab == tab
        && payload_fen == plan.fen
        && payload_moves == plan.moves.as_slice()
}

/// `RestoreEntry` captured when Explain Moves takes an engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExplainRestoreEntry {
    pub engine_id: String,
    pub tab: String,
    pub fen: String,
    pub moves: Vec<String>,
    pub go: GoMode,
    pub restore_options: Vec<EngineOption>,
    /// Whether the engine was searching/playing before Explain Moves took over.
    pub playing: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestoreAction {
    RestartSearch {
        tab: String,
        engine_id: String,
        fen: String,
        moves: Vec<String>,
        go: GoMode,
        options: Vec<EngineOption>,
    },
    Kill {
        tab: String,
        engine_id: String,
    },
}

/// `restoreEntry`: a game search still owned by the game is restarted with its
/// old go mode/options; an idle or released engine is killed instead.
pub fn restore_action(
    entry: &ExplainRestoreEntry,
    engine_still_playing: bool,
) -> RestoreAction {
    if entry.playing && engine_still_playing {
        RestoreAction::RestartSearch {
            tab: entry.tab.clone(),
            engine_id: entry.engine_id.clone(),
            fen: entry.fen.clone(),
            moves: entry.moves.clone(),
            go: entry.go,
            options: entry.restore_options.clone(),
        }
    } else {
        RestoreAction::Kill {
            tab: entry.tab.clone(),
            engine_id: entry.engine_id.clone(),
        }
    }
}

/// Pure ownership/override state for Explain Moves: mirrors
/// `explainEngineOwnerAtom`, `overrideRef` and teardown invalidation.
#[derive(Clone, Debug, Default)]
pub struct ExplainOwnership {
    owner: Option<ExplainOwner>,
    overrides: BTreeMap<String, ExplainRestoreEntry>,
    generation: u64,
}

impl ExplainOwnership {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn owner(&self) -> Option<&ExplainOwner> {
        self.owner.as_ref()
    }

    pub fn overrides(&self) -> &BTreeMap<String, ExplainRestoreEntry> {
        &self.overrides
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn is_owned(&self, tab: &str, engine_id: &str) -> bool {
        ExplainOwner::is_owner(self.owner.as_ref(), tab, engine_id)
    }

    /// Claim the engine for this tab. Any other engine's previous entry is
    /// returned so the caller can restore it.
    pub fn begin_engine(
        &mut self,
        tab: &str,
        engine_id: &str,
        entry: ExplainRestoreEntry,
    ) -> Vec<ExplainRestoreEntry> {
        let mut to_restore = Vec::new();
        for (id, previous) in &self.overrides {
            if id != engine_id {
                to_restore.push(previous.clone());
            }
        }
        self.overrides = BTreeMap::new();
        self.overrides.insert(engine_id.to_owned(), entry);
        self.owner = Some(ExplainOwner::new(tab, engine_id));
        self.generation = self.generation.wrapping_add(1);
        to_restore
    }

    /// Release the override (close/switch/tab teardown): returns old entries
    /// and clears the owner. Bumps generation to invalidate queued jobs.
    pub fn release(&mut self) -> Vec<ExplainRestoreEntry> {
        self.generation = self.generation.wrapping_add(1);
        self.owner = None;
        let previous = std::mem::take(&mut self.overrides);
        previous.into_values().collect()
    }

    /// Validate a queued job against teardown generation, matching `isCurrent`.
    pub fn is_current(&self, job_generation: u64) -> bool {
        self.generation == job_generation
    }
}

/// Pending effects the UI/engine host should apply for ownership transitions.
pub fn restore_actions_for(
    entries: &[ExplainRestoreEntry],
    playing_ids: &[String],
) -> Vec<RestoreAction> {
    entries
        .iter()
        .map(|entry| {
            let still_playing = playing_ids.iter().any(|id| id == &entry.engine_id);
            restore_action(entry, still_playing)
        })
        .collect()
}

/// Engine communication boundary; implementations live in the app/supervisor
/// layer and no process is spawned in this crate.
pub trait ExplainEngineHost {
    type Error;

    fn search(
        &mut self,
        tab: &str,
        engine_id: &str,
        plan: &ExplainSearchPlan,
    ) -> Result<(), Self::Error>;

    fn stop(&mut self, tab: &str, engine_id: &str) -> Result<(), Self::Error>;

    fn kill(&mut self, tab: &str, engine_id: &str) -> Result<(), Self::Error>;

    fn apply_restore(&mut self, action: &RestoreAction) -> Result<(), Self::Error> {
        match action {
            RestoreAction::RestartSearch {
                tab,
                engine_id,
                fen,
                moves,
                go,
                options,
            } => {
                let _ = self.stop(tab, engine_id);
                self.search(
                    tab,
                    engine_id,
                    &ExplainSearchPlan {
                        fen: fen.clone(),
                        moves: moves.clone(),
                        go: *go,
                        options: options.clone(),
                    },
                )
            }
            RestoreAction::Kill { tab, engine_id } => self.kill(tab, engine_id),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExplainReason {
    Move(MoveReason),
    EngineCandidate,
}

impl ExplainReason {
    pub fn translation_key(&self) -> &'static str {
        match self {
            Self::Move(_) => "",
            Self::EngineCandidate => "ExplainMoves.EngineCandidate",
        }
    }

    pub fn render(&self, translate: &dyn Fn(&Message) -> String) -> String {
        match self {
            Self::Move(reason) => reason.render(translate),
            Self::EngineCandidate => Message::new("ExplainMoves.EngineCandidate").render(translate),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExplainRow {
    pub uci: String,
    pub san: String,
    pub from: String,
    pub to: String,
    pub quality: MoveQuality,
    pub score_text: String,
    pub depth: u32,
    pub pv: String,
    pub reason: ExplainReason,
    pub tags: Vec<&'static str>,
}

/// Live rows from engine lines (`rows` memo in `ExplainMovesModal`).
pub fn build_explain_rows(
    fen: &str,
    lines: &[EngineLine],
    variant: Option<&str>,
) -> Vec<ExplainRow> {
    if lines.is_empty() {
        return Vec::new();
    }
    let Ok(pos) = parse_position(fen, variant) else {
        return Vec::new();
    };
    let descriptors: BTreeMap<String, crate::coach::MoveDescriptor> =
        list_move_descriptors(&pos, variant)
            .into_iter()
            .map(|desc| (desc.uci.clone(), desc))
            .collect();
    let best_score = lines[0].score;
    let turn = pos.turn();
    lines
        .iter()
        .map(|line| {
            let uci = line.first_uci().unwrap_or("").to_owned();
            let desc = descriptors.get(&uci);
            let quality = classify_move_quality(
                line.score,
                best_score,
                turn,
                desc,
            );
            let score = line.score.from_perspective(turn);
            let reason = desc
                .map(|desc| ExplainReason::Move(desc.reason.clone()))
                .unwrap_or(ExplainReason::EngineCandidate);
            ExplainRow {
                from: desc
                    .map(|desc| desc.from.clone())
                    .unwrap_or_else(|| uci.get(0..2).unwrap_or("").to_owned()),
                to: desc
                    .map(|desc| desc.to.clone())
                    .unwrap_or_else(|| uci.get(2..4).unwrap_or("").to_owned()),
                san: line
                    .first_san()
                    .map(str::to_owned)
                    .or_else(|| desc.map(|desc| desc.san.clone()))
                    .unwrap_or_else(|| uci.clone()),
                quality,
                score_text: format_score(score),
                depth: line.depth,
                pv: line
                    .san_moves
                    .iter()
                    .take(5)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" "),
                reason,
                tags: desc.map(|desc| desc.tags.clone()).unwrap_or_default(),
                uci,
            }
        })
        .collect()
}

/// Positional fallback rows shown before engine lines arrive (up to 24 legal
/// moves, matching `positionalFallbackRows`).
pub fn positional_fallback_rows(fen: &str, variant: Option<&str>) -> Vec<ExplainRow> {
    let Ok(pos) = parse_position(fen, variant) else {
        return Vec::new();
    };
    let mut descriptors = list_move_descriptors(&pos, variant);
    descriptors.sort_by_key(|desc| !desc.tags.contains(&"checkmate"));
    descriptors
        .into_iter()
        .take(24)
        .map(|desc| {
            let from = desc.uci.get(0..2).unwrap_or("").to_owned();
            let to = desc.uci.get(2..4).unwrap_or("").to_owned();
            let quality = if desc.tags.contains(&"checkmate") {
                MoveQuality::Best
            } else if desc.tags.contains(&"hanging") {
                MoveQuality::Blunder
            } else if desc.tags.contains(&"fork")
                || desc.tags.contains(&"check")
                || desc.tags.contains(&"capture")
                || desc.tags.contains(&"castle")
            {
                MoveQuality::Good
            } else {
                MoveQuality::Good
            };
            ExplainRow {
                uci: desc.uci,
                san: desc.san,
                from,
                to,
                quality,
                score_text: "—".to_owned(),
                depth: 0,
                pv: String::new(),
                reason: ExplainReason::Move(desc.reason),
                tags: desc.tags,
            }
        })
        .collect()
}

pub const EXPLAIN_GROUP_ORDER: [MoveQuality; 6] = [
    MoveQuality::Best,
    MoveQuality::Sacrifice,
    MoveQuality::Good,
    MoveQuality::Inaccuracy,
    MoveQuality::Mistake,
    MoveQuality::Blunder,
];

#[derive(Clone, Debug, PartialEq)]
pub struct ExplainGroup<'a> {
    pub quality: MoveQuality,
    pub items: Vec<&'a ExplainRow>,
}

/// `groupRows`: groups in fixed quality order, optionally filtered to one
/// quality, omitting empty groups.
pub fn group_explain_rows<'a>(
    rows: &'a [ExplainRow],
    filter_quality: Option<MoveQuality>,
) -> Vec<ExplainGroup<'a>> {
    EXPLAIN_GROUP_ORDER
        .into_iter()
        .filter(|quality| filter_quality.is_none_or(|filter| filter == *quality))
        .filter_map(|quality| {
            let items: Vec<&ExplainRow> = rows
                .iter()
                .filter(|row| row.quality == quality)
                .collect();
            (!items.is_empty()).then_some(ExplainGroup { quality, items })
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExplainStatus {
    NoEngine,
    EngineStopped,
    LiveLines,
    WaitingFor { engine: String },
}

impl ExplainStatus {
    pub fn translation_key(&self) -> &'static str {
        match self {
            Self::NoEngine => "ExplainMoves.NoEngine",
            Self::EngineStopped => "ExplainMoves.EngineStopped",
            Self::LiveLines => "ExplainMoves.LiveLines",
            Self::WaitingFor { .. } => "ExplainMoves.WaitingFor",
        }
    }

    pub fn render(&self, translate: &dyn Fn(&Message) -> String) -> String {
        match self {
            Self::NoEngine => Message::new("ExplainMoves.NoEngine").render(translate),
            Self::EngineStopped => Message::new("ExplainMoves.EngineStopped").render(translate),
            Self::LiveLines => Message::new("ExplainMoves.LiveLines").render(translate),
            Self::WaitingFor { engine } => Message::new("ExplainMoves.WaitingFor")
                .param("engine", engine.clone())
                .render(translate),
        }
    }
}

pub fn explain_status(
    selected_engine: Option<&str>,
    engine_running: bool,
    has_engine_data: bool,
) -> ExplainStatus {
    match selected_engine {
        None => ExplainStatus::NoEngine,
        Some(_) if !engine_running => ExplainStatus::EngineStopped,
        Some(_) if has_engine_data => ExplainStatus::LiveLines,
        Some(engine) => ExplainStatus::WaitingFor {
            engine: engine.to_owned(),
        },
    }
}

/// `analyze_all_moves` request from `src-tauri/src/coach.rs`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExplainAllMovesRequest {
    pub fen: String,
    pub options: Vec<EngineOption>,
    pub limit: Option<u16>,
    pub movetime_ms: Option<u32>,
    pub depth: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExplainAllMovesPlan {
    pub fen: String,
    pub variant: Variant,
    pub total_legal_moves: u32,
    pub max_pv: u16,
    pub options: Vec<EngineOption>,
    pub depth: Option<u32>,
    pub movetime_ms: Option<u32>,
}

/// Pure plan matching `analyze_all_moves` option/limit normalization.
pub fn plan_analyze_all_moves(
    request: &ExplainAllMovesRequest,
) -> Result<Option<ExplainAllMovesPlan>, CoreError> {
    let variant = variant_from_options(&request.options);
    let position = GamePosition::from_fen_variant(&request.fen, variant)?;
    let total_legal_moves = position.legal_moves_len() as u32;
    if total_legal_moves == 0 {
        return Ok(None);
    }
    let max_pv = request
        .limit
        .unwrap_or(DEFAULT_ANALYZE_LIMIT)
        .clamp(1, MAX_ANALYZE_LIMIT)
        .min(total_legal_moves.min(u32::from(u16::MAX)) as u16);
    let mut options: Vec<EngineOption> = request
        .options
        .iter()
        .filter(|option| {
            !option.name_matches("multipv")
                && !option.name_matches("uci_chess960")
                && !option.name_matches("uci_variant")
        })
        .cloned()
        .collect();
    if !variant.requires_variant_engine() {
        let chess960 = position.needs_uci_chess960();
        options.push(EngineOption::new(
            "UCI_Chess960",
            if chess960 { "true" } else { "false" },
        ));
    } else {
        options.push(EngineOption::new("UCI_Variant", variant.uci_variant()));
        options.push(EngineOption::new("UCI_Chess960", "false"));
    }
    options.push(EngineOption::new("MultiPV", max_pv.to_string()));
    let (depth, movetime_ms) = match request.depth {
        Some(depth) => (Some(depth.clamp(1, 20)), None),
        None => (
            None,
            Some(
                request
                    .movetime_ms
                    .unwrap_or(DEFAULT_ANALYZE_MOVETIME_MS)
                    .clamp(MIN_ANALYZE_MOVETIME_MS, MAX_ANALYZE_MOVETIME_MS),
            ),
        ),
    };
    Ok(Some(ExplainAllMovesPlan {
        fen: request.fen.clone(),
        variant,
        total_legal_moves,
        max_pv,
        options,
        depth,
        movetime_ms,
    }))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DescribeMoveFacts {
    pub san: String,
    pub is_capture: bool,
    pub is_check: bool,
    pub is_checkmate: bool,
    pub is_promotion: bool,
    pub is_castling: bool,
    pub tags: Vec<String>,
}

/// `describe_move_facts` from `src-tauri/src/coach.rs` (backend tags only:
/// checkmate/check, capture, promotion, castle).
pub fn describe_move_facts(
    pos: &GamePosition,
    uci: &str,
    royal_king: bool,
) -> DescribeMoveFacts {
    let fallback = || DescribeMoveFacts {
        san: uci.to_owned(),
        is_capture: false,
        is_check: false,
        is_checkmate: false,
        is_promotion: false,
        is_castling: false,
        tags: Vec::new(),
    };
    let Ok(mv) = pos.parse_uci(uci) else {
        return fallback();
    };
    let san = pos.san(mv);
    let is_capture = mv.is_capture();
    let is_promotion = mv.promotion().is_some();
    let is_castling = mv.is_castle();
    let mut next = pos.clone();
    next.play_unchecked(mv);
    let is_check = next.is_check();
    let is_checkmate = royal_king && next.is_checkmate();
    let mut tags = Vec::new();
    if is_checkmate {
        tags.push("checkmate".to_owned());
    } else if is_check {
        tags.push("check".to_owned());
    }
    if is_capture {
        tags.push("capture".to_owned());
    }
    if is_promotion {
        tags.push("promotion".to_owned());
    }
    if is_castling {
        tags.push("castle".to_owned());
    }
    DescribeMoveFacts {
        san,
        is_capture,
        is_check,
        is_checkmate,
        is_promotion,
        is_castling,
        tags,
    }
}

/// Backend `extract_score_pair`: engine scores are side-to-move relative and
/// inverted for Black so the result is White-relative.
pub fn extract_score_pair(score: engine::Score, turn: Color) -> (&'static str, i32) {
    let value = if turn.is_black() { score.negate() } else { score };
    match value {
        engine::Score::Cp(cp) => ("cp", cp),
        engine::Score::Mate(mate) => ("mate", mate),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoachMoveAnalysis {
    pub uci: String,
    pub san: String,
    pub multipv: u16,
    pub depth: u32,
    pub nodes: u64,
    pub score_type: String,
    pub score_value: i32,
    pub san_moves: Vec<String>,
    pub uci_moves: Vec<String>,
    pub is_capture: bool,
    pub is_check: bool,
    pub is_checkmate: bool,
    pub is_promotion: bool,
    pub is_castling: bool,
    pub tags: Vec<String>,
}

/// Typed response from `analyze_all_moves`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplainAllMovesResult {
    pub fen: String,
    pub total_legal_moves: u32,
    pub analyzed_count: u32,
    pub depth: u32,
    pub moves: Vec<CoachMoveAnalysis>,
}

/// Parse one UCI `info` line into the backend candidate model, including the
/// valid SAN prefix (up to 6 plies) and move facts.
pub fn parse_explain_info(
    info: &engine::AnalysisInfo,
    position: &GamePosition,
    variant: Variant,
) -> Option<CoachMoveAnalysis> {
    let score = info.score?;
    if info.pv.is_empty() {
        return None;
    }
    let royal_king = variant != Variant::Antichess;
    let (score_type, score_value) = extract_score_pair(score, position.turn());
    let uci_moves = info.pv.clone();
    let first_uci = uci_moves[0].clone();
    let facts = describe_move_facts(position, &first_uci, royal_king);
    let mut san_moves = Vec::new();
    let mut pv_position = position.clone();
    for uci in uci_moves.iter().take(MAX_PV_SAN) {
        match pv_position.play_uci_and_san(uci) {
            Ok(san) => san_moves.push(san),
            Err(_) => break,
        }
    }
    Some(CoachMoveAnalysis {
        uci: first_uci,
        san: facts.san,
        multipv: u16::try_from(info.multipv.max(1)).unwrap_or(u16::MAX),
        depth: info.depth,
        nodes: info.nodes.unwrap_or(0),
        score_type: score_type.to_owned(),
        score_value,
        san_moves,
        uci_moves,
        is_capture: facts.is_capture,
        is_check: facts.is_check,
        is_checkmate: facts.is_checkmate,
        is_promotion: facts.is_promotion,
        is_castling: facts.is_castling,
        tags: facts.tags,
    })
}

/// Streaming collector matching `analyze_all_moves`'s `by_pv` BTreeMap.
#[derive(Clone, Debug, Default)]
pub struct ExplainAllMovesFold {
    by_pv: BTreeMap<u16, CoachMoveAnalysis>,
    max_depth: u32,
}

impl ExplainAllMovesFold {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds one parsed UCI info line; returns true when it produced a line.
    pub fn feed(
        &mut self,
        info: &engine::AnalysisInfo,
        position: &GamePosition,
        variant: Variant,
    ) -> bool {
        let Some(analysis) = parse_explain_info(info, position, variant) else {
            return false;
        };
        self.max_depth = self.max_depth.max(analysis.depth);
        self.by_pv.insert(analysis.multipv, analysis);
        true
    }

    pub fn len(&self) -> usize {
        self.by_pv.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_pv.is_empty()
    }

    pub fn finish(self, fen: &str, total_legal_moves: u32) -> ExplainAllMovesResult {
        let moves: Vec<CoachMoveAnalysis> = self.by_pv.into_values().collect();
        ExplainAllMovesResult {
            fen: fen.to_owned(),
            total_legal_moves,
            analyzed_count: moves.len() as u32,
            depth: self.max_depth,
            moves,
        }
    }
}

/// Probe request/result plan matching `probe_engine_variant` semantics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProbeVariantPlan {
    pub fen: String,
    pub variant: Variant,
    pub options: Vec<EngineOption>,
    pub movetime_ms: u32,
}

/// Pure validation/option plan for `probe_engine_variant`. Returns `Ok(None)`
/// when the validated position has no legal moves (the backend returns Ok
/// without spawning). FEN errors return `Err` before any process.
pub fn plan_probe_engine_variant(
    fen: &str,
    uci_options: &[EngineOption],
    movetime_ms: Option<u32>,
) -> Result<Option<ProbeVariantPlan>, CoreError> {
    let variant = variant_from_options(uci_options);
    let position = GamePosition::from_fen_variant(fen, variant)?;
    if position.legal_moves_len() == 0 {
        return Ok(None);
    }
    let mut options: Vec<EngineOption> = uci_options
        .iter()
        .filter(|option| !option.name_matches("multipv"))
        .cloned()
        .collect();
    if !variant.requires_variant_engine() {
        let shredder_castling = fen
            .split_whitespace()
            .nth(2)
            .is_some_and(|c| c != "-" && c.bytes().any(|b| !matches!(b, b'K' | b'Q' | b'k' | b'q')));
        let variant_text = variant.to_string();
        let chess960 = position.needs_uci_chess960()
            || shredder_castling
            || is_chess960_variant(Some(variant_text.as_str()));
        options.retain(|option| !option.name_matches("uci_chess960"));
        options.push(EngineOption::new(
            "UCI_Chess960",
            if chess960 { "true" } else { "false" },
        ));
    }
    let movetime = movetime_ms
        .unwrap_or(DEFAULT_PROBE_MOVETIME_MS)
        .clamp(MIN_PROBE_MOVETIME_MS, MAX_PROBE_MOVETIME_MS);
    Ok(Some(ProbeVariantPlan {
        fen: fen.to_owned(),
        variant,
        options,
        movetime_ms: movetime,
    }))
}

/// Options prepared by `engineDryRunVariant` before invoking the probe.
pub fn probe_options_for(
    settings: Option<&[EngineOption]>,
    variant: Option<&str>,
) -> Vec<EngineOption> {
    dry_run_options(settings, variant)
}

/// Local setup checks that do not match a pure probe plan (kept for callers
/// that want to pre-validate without spawning).
pub fn validate_probe_request(
    fen: &str,
    uci_options: &[EngineOption],
) -> Result<bool, CoreError> {
    let variant = variant_from_options(uci_options);
    let position = GamePosition::from_fen_variant(fen, variant)?;
    Ok(position.legal_moves_len() > 0)
}

/// Convenience `rulesFromVariant` bridge used by UI code that only needs a
/// `Display`/UCI ruleset name.
pub fn rules_name(variant: Option<&str>) -> &'static str {
    rules_from_variant(variant).uci_variant()
}

/// Convert one parsed UCI `info` line into a White-relative `BestMoves` line,
/// keeping the valid PV prefix (matching backend `parse_uci_attrs` in
/// `chess.rs`: one unparsable tail move stops the SAN/UCI prefix).
pub fn engine_line_from_info(
    info: &engine::AnalysisInfo,
    position: &GamePosition,
) -> Option<EngineLine> {
    let mut pv_position = position.clone();
    let mut uci_moves = Vec::with_capacity(info.pv.len());
    let mut san_moves = Vec::with_capacity(info.pv.len());
    for uci in &info.pv {
        match pv_position.play_uci_and_san(uci) {
            Ok(san) => {
                uci_moves.push(uci.clone());
                san_moves.push(san);
            }
            Err(_) => break,
        }
    }
    if san_moves.is_empty() {
        return None;
    }
    let mut score = info
        .score
        .map(ScoreValue::from)
        .unwrap_or(ScoreValue::Cp(0));
    let mut wdl = info
        .wdl
        .map(|wdl| [wdl.win as i32, wdl.draw as i32, wdl.loss as i32]);
    if position.turn().is_black() {
        score = score.negate();
        wdl = wdl.map(|[win, draw, loss]| [loss, draw, win]);
    }
    Some(EngineLine {
        score,
        uci_moves,
        san_moves,
        depth: info.depth,
        multipv: u16::try_from(info.multipv.max(1)).unwrap_or(u16::MAX),
        nodes: info.nodes.unwrap_or(0),
        nps: info
            .nps
            .and_then(|nps| u32::try_from(nps).ok())
            .unwrap_or(0),
        wdl,
    })
}

/// Live best-score helper: first line score (White-relative), used when a
/// pinned move's reply search has no best score.
pub fn live_best_score(lines: &[EngineLine]) -> Option<ScoreValue> {
    lines.first().map(|line| line.score)
}

/// Pinned-move explanation state from `ExplainMovesModal`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinnedExplainResult {
    pub move_san: String,
    pub score: Option<ScoreValue>,
    pub best: Option<ScoreValue>,
    pub pv: String,
    pub reason: Option<MoveReason>,
    pub tags: Vec<&'static str>,
    pub quality: Option<MoveQuality>,
    pub pending: bool,
}

/// Initial pinned result while the reply search is pending.
pub fn pinned_pending_result(
    descriptor: Option<&crate::coach::MoveDescriptor>,
    pinned_uci: &str,
) -> PinnedExplainResult {
    PinnedExplainResult {
        move_san: descriptor
            .map(|desc| desc.san.clone())
            .unwrap_or_else(|| pinned_uci.to_owned()),
        score: None,
        best: None,
        pv: String::new(),
        reason: descriptor.map(|desc| desc.reason.clone()),
        tags: descriptor.map(|desc| desc.tags.clone()).unwrap_or_default(),
        quality: None,
        pending: true,
    }
}

/// Final pinned result after searching the position after the selected move.
/// Raw engine scores are White-relative; display score/best are converted to
/// `move_turn`'s perspective exactly like the modal.
pub fn pinned_result_from_reply(
    descriptor: Option<&crate::coach::MoveDescriptor>,
    pinned_uci: &str,
    move_turn: Color,
    raw_best: Option<ScoreValue>,
    reply: Option<&EngineLine>,
) -> PinnedExplainResult {
    let raw_score = reply.map(|line| line.score);
    let to_mover_pov = |score: ScoreValue| score.from_perspective(move_turn);
    let quality = match (raw_score, raw_best) {
        (Some(score), Some(best)) => Some(classify_move_quality(
            score,
            best,
            move_turn,
            descriptor,
        )),
        _ => None,
    };
    PinnedExplainResult {
        move_san: descriptor
            .map(|desc| desc.san.clone())
            .unwrap_or_else(|| pinned_uci.to_owned()),
        score: raw_score.map(to_mover_pov),
        best: raw_best.map(to_mover_pov),
        pv: reply
            .map(|line| line.san_moves.join(" "))
            .unwrap_or_default(),
        reason: descriptor.map(|desc| desc.reason.clone()),
        tags: descriptor.map(|desc| desc.tags.clone()).unwrap_or_default(),
        quality,
        pending: false,
    }
}

/// `searchForLines` payload accumulator: matches engine/tab/fen/moves, keeps
/// the latest non-empty lines as timeout fallback and finishes at progress 100.
#[derive(Clone, Debug)]
pub struct ExplainSearchBuffer {
    pub engine_id: String,
    pub tab: String,
    pub plan: ExplainSearchPlan,
    latest: Option<Vec<EngineLine>>,
    settled: bool,
}

impl ExplainSearchBuffer {
    pub fn new(engine_id: &str, tab: &str, plan: ExplainSearchPlan) -> Self {
        Self {
            engine_id: engine_id.to_owned(),
            tab: tab.to_owned(),
            plan,
            latest: None,
            settled: false,
        }
    }

    pub fn is_settled(&self) -> bool {
        self.settled
    }

    /// Feed a `bestMovesPayload`. Returns `Some(lines)` when the search is
    /// complete (progress >= 100), or `None` while still running/ignored.
    pub fn on_payload(
        &mut self,
        engine: &str,
        tab: &str,
        fen: &str,
        moves: &[String],
        lines: &[EngineLine],
        progress: f64,
    ) -> Option<Option<Vec<EngineLine>>> {
        if self.settled {
            return None;
        }
        if !payload_matches(
            &self.engine_id,
            &self.tab,
            &self.plan,
            engine,
            tab,
            fen,
            moves,
        ) {
            return None;
        }
        if !lines.is_empty() {
            self.latest = Some(lines.to_vec());
        }
        if progress >= 100.0 {
            self.settled = true;
            let result = if lines.is_empty() {
                self.latest.clone()
            } else {
                Some(lines.to_vec())
            };
            return Some(result);
        }
        None
    }

    /// Immediate `getBestMoves` result: non-empty lines finish immediately.
    pub fn on_immediate(&mut self, lines: &[EngineLine]) -> Option<Vec<EngineLine>> {
        if self.settled || lines.is_empty() {
            return None;
        }
        self.settled = true;
        Some(lines.to_vec())
    }

    /// Timeout: returns the latest non-empty lines (or None) and settles.
    pub fn on_timeout(&mut self) -> Option<Vec<EngineLine>> {
        if self.settled {
            return None;
        }
        self.settled = true;
        self.latest.clone()
    }
}

/// Re-export for callers building explain search rows with shapes.
pub fn explain_row_shape(row: &ExplainRow) -> Option<BoardShape> {
    if row.from.len() != 2 && row.to.len() != 2 {
        return None;
    }
    if row.from == row.to {
        return Some(BoardShape {
            orig: row.to.clone(),
            dest: None,
            brush: "green".to_owned(),
            piece: None,
        });
    }
    Some(BoardShape {
        orig: row.from.clone(),
        dest: Some(row.to.clone()),
        brush: match row.quality {
            MoveQuality::Blunder => "red",
            MoveQuality::Mistake | MoveQuality::Inaccuracy => "yellow",
            _ => "green",
        }
        .to_owned(),
        piece: None,
    })
}

/// Deterministic row line text for pinned-result PVs.
pub fn pinned_pv_text(line: &EngineLine) -> String {
    line.san_moves.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::score::ScoreValue;

    fn option(name: &str, value: &str) -> EngineOption {
        EngineOption::new(name, value)
    }

    fn line(score: i32, uci: &str, san: &str, depth: u32) -> EngineLine {
        EngineLine {
            score: ScoreValue::Cp(score),
            uci_moves: vec![uci.into()],
            san_moves: vec![san.into()],
            depth,
            ..EngineLine::default()
        }
    }

    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

    fn translate(message: &Message) -> String {
        format!("{}:{:?}", message.key, message.params)
    }

    #[test]
    fn limit_parsing_and_max_pv_clamping() {
        assert_eq!(parse_explain_limit(None), 20.0);
        assert_eq!(parse_explain_limit(Some("0")), 20.0);
        assert_eq!(parse_explain_limit(Some("3")), 3.0);
        assert_eq!(parse_explain_limit(Some("999")), 64.0);
        assert_eq!(update_explain_limit(0.0), 20);
        assert_eq!(update_explain_limit(f64::NAN), 20);
        assert_eq!(update_explain_limit(3.4), 3);
        assert_eq!(update_explain_limit(999.0), 64);
        assert_eq!(explain_max_pv(None, 20, 20.0), 20);
        assert_eq!(explain_max_pv(Some(12), 20, 64.0), 12);
        assert_eq!(explain_max_pv(Some(64), 5, 64.0), 5);
        assert_eq!(explain_max_pv(None, 20, 3.0), 3);
    }

    #[test]
    fn explain_options_and_restore_options_match_order() {
        let settings = vec![
            option("Threads", "8"),
            option("Hash", "256"),
            option("MultiPV", "4"),
            option("UCI_Variant", "chess"),
            option("Contempt", "5"),
        ];
        let options = explain_options_for(Some(&settings), Some("Crazyhouse"), 20);
        assert_eq!(
            options,
            vec![
                option("Contempt", "5"),
                option("UCI_Variant", "crazyhouse"),
                option("Threads", "1"),
                option("Hash", "64"),
                option("MultiPV", "20"),
            ]
        );
        let restored = restore_options_for(Some(&settings), Some("Crazyhouse"));
        assert_eq!(
            restored,
            vec![
                option("Threads", "8"),
                option("Hash", "256"),
                option("Contempt", "5"),
                option("UCI_Variant", "crazyhouse"),
                option("MultiPV", "4"),
            ]
        );
    }

    #[test]
    fn active_and_selected_engines_follow_v033() {
        let engines = vec![
            ExplainEngine {
                id: "remote".into(),
                name: "Cloud".into(),
                local: false,
                loaded: true,
                ..ExplainEngine::default()
            },
            ExplainEngine {
                id: "one".into(),
                name: "One".into(),
                local: true,
                loaded: true,
                ..ExplainEngine::default()
            },
            ExplainEngine {
                id: "two".into(),
                name: "Two".into(),
                local: true,
                loaded: false,
                ..ExplainEngine::default()
            },
        ];
        let playing = vec!["two".to_owned()];
        assert_eq!(
            active_explain_engines(&engines, &playing)
                .iter()
                .map(|e| e.id.as_str())
                .collect::<Vec<_>>(),
            vec!["one", "two"]
        );
        assert_eq!(
            select_explain_engine(&engines, &playing, Some("two"))
                .unwrap()
                .id,
            "two"
        );
        assert_eq!(
            select_explain_engine(&engines, &playing, Some("remote"))
                .unwrap()
                .id,
            "one"
        );
    }

    #[test]
    fn ownership_transitions_and_restore_actions() {
        let mut ownership = ExplainOwnership::new();
        let entry = ExplainRestoreEntry {
            engine_id: "sf".into(),
            tab: "tab-1".into(),
            fen: START.into(),
            moves: vec![],
            go: GoMode::Infinite,
            restore_options: vec![option("MultiPV", "1")],
            playing: true,
        };
        let generation = ownership.generation();
        assert!(ownership.is_current(generation));
        let restored = ownership.begin_engine("tab-1", "sf", entry.clone());
        assert!(restored.is_empty());
        assert!(ownership.is_owned("tab-1", "sf"));
        assert_eq!(ownership.owner().unwrap().engines, vec!["sf"]);
        assert!(!ownership.is_current(generation));
        let current = ownership.generation();

        let entry2 = ExplainRestoreEntry {
            engine_id: "sf2".into(),
            ..entry.clone()
        };
        let previous = ownership.begin_engine("tab-1", "sf2", entry2);
        assert_eq!(previous.len(), 1);
        assert_eq!(previous[0].engine_id, "sf");
        assert_eq!(
            restore_action(&previous[0], true),
            RestoreAction::RestartSearch {
                tab: "tab-1".into(),
                engine_id: "sf".into(),
                fen: START.into(),
                moves: vec![],
                go: GoMode::Infinite,
                options: vec![option("MultiPV", "1")],
            }
        );
        assert_eq!(
            restore_action(&previous[0], false),
            RestoreAction::Kill {
                tab: "tab-1".into(),
                engine_id: "sf".into(),
            }
        );
        assert!(!ownership.is_current(current));
        assert!(ownership.is_current(ownership.generation()));
        let released = ownership.release();
        assert_eq!(released.len(), 1);
        assert!(ownership.owner().is_none());
        assert!(!ownership.is_current(current));
    }

    #[test]
    fn live_row_quality_scores_pov_and_positional_fallback() {
        let lines = vec![
            line(30, "e2e4", "e4", 12),
            line(-150, "a2a3", "a3", 10),
        ];
        let rows = build_explain_rows(START, &lines, None);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].san, "e4");
        assert_eq!(rows[0].score_text, "+0.30");
        assert_eq!(rows[0].depth, 12);
        assert_eq!(rows[0].quality, MoveQuality::Best);
        assert_eq!(rows[1].quality, MoveQuality::Mistake);
        assert!(rows[1].score_text.starts_with("-"));
        let groups = group_explain_rows(&rows, None);
        assert_eq!(groups[0].quality, MoveQuality::Best);
        assert_eq!(groups[1].quality, MoveQuality::Mistake);
        let filtered = group_explain_rows(&rows, Some(MoveQuality::Mistake));
        assert_eq!(filtered.len(), 1);

        // Black to move flips the score to black POV.
        let after_e4 = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1";
        let rows = build_explain_rows(after_e4, &[line(30, "e7e5", "e5", 12)], None);
        assert_eq!(rows[0].score_text, "-0.30");

        let fallback = positional_fallback_rows(START, None);
        assert_eq!(fallback.len(), 20);
        assert_eq!(fallback[0].score_text, "—");
        // Checkmate fallback is classified Best, hanging is Blunder.
        let mate = positional_fallback_rows(
            "r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4",
            None,
        );
        assert!(mate.iter().any(|row| row.san.contains("Qxf7") && row.quality == MoveQuality::Best));
    }

    #[test]
    fn status_mapping_and_payload_filter() {
        assert_eq!(explain_status(None, true, false), ExplainStatus::NoEngine);
        assert_eq!(
            explain_status(Some("sf"), false, true),
            ExplainStatus::EngineStopped
        );
        assert_eq!(
            explain_status(Some("sf"), true, true),
            ExplainStatus::LiveLines
        );
        assert_eq!(
            explain_status(Some("sf"), true, false),
            ExplainStatus::WaitingFor { engine: "sf".into() }
        );
        let plan = plan_live_explain_search(
            START,
            &[],
            Some(&[option("Threads", "8")]),
            None,
            20,
            Some(64),
            20.0,
        );
        assert_eq!(plan.go, GoMode::Time(2000));
        assert_eq!(plan.options.last().unwrap(), &option("MultiPV", "20"));
        assert!(payload_matches("e", "t", &plan, "e", "t", START, &[]));
        assert!(!payload_matches("e2", "t", &plan, "e", "t", START, &[]));
        let pinned = plan_pinned_explain_search(START, &[], "a2a3", None, None);
        assert_eq!(pinned.moves, vec!["a2a3"]);
        assert_eq!(pinned.options.last().unwrap(), &option("MultiPV", "1"));
    }

    #[test]
    fn analyze_all_moves_plan_clamps_and_sets_variant_options() {
        let request = ExplainAllMovesRequest {
            fen: START.into(),
            options: vec![
                option("Threads", "2"),
                option("MultiPV", "5"),
                option("UCI_Variant", "chess"),
            ],
            limit: Some(999),
            movetime_ms: Some(50),
            depth: None,
        };
        let plan = plan_analyze_all_moves(&request).unwrap().unwrap();
        assert_eq!(plan.total_legal_moves, 20);
        assert_eq!(plan.max_pv, 20);
        assert_eq!(plan.movetime_ms, Some(200));
        assert_eq!(
            plan.options,
            vec![
                option("Threads", "2"),
                option("UCI_Chess960", "false"),
                option("MultiPV", "20"),
            ]
        );

        let depth = ExplainAllMovesRequest {
            depth: Some(99),
            ..request.clone()
        };
        let plan = plan_analyze_all_moves(&depth).unwrap().unwrap();
        assert_eq!(plan.depth, Some(20));
        assert_eq!(plan.movetime_ms, None);

        let crazy = ExplainAllMovesRequest {
            fen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR[Q] w - - 0 1".into(),
            options: vec![option("UCI_Variant", "crazyhouse")],
            limit: Some(1),
            ..ExplainAllMovesRequest::default()
        };
        let plan = plan_analyze_all_moves(&crazy).unwrap().unwrap();
        assert!(plan
            .options
            .iter()
            .any(|o| o.name == "UCI_Variant" && o.value == "crazyhouse"));
        assert!(plan
            .options
            .iter()
            .any(|o| o.name == "UCI_Chess960" && o.value == "false"));

        let empty = ExplainAllMovesRequest {
            fen: "7k/6Q1/5K2/8/8/8/8/8 b - - 0 1".into(),
            ..ExplainAllMovesRequest::default()
        };
        assert!(plan_analyze_all_moves(&empty).unwrap().is_none());
    }

    #[test]
    fn probe_plans_validate_and_normalize() {
        let standard_options = vec![option("Threads", "1"), option("MultiPV", "3")];
        let plan = plan_probe_engine_variant(START, &standard_options, Some(1))
            .unwrap()
            .unwrap();
        assert_eq!(plan.movetime_ms, 50);
        assert_eq!(
            plan.options,
            vec![
                option("Threads", "1"),
                option("UCI_Chess960", "false"),
            ]
        );
        assert!(plan_probe_engine_variant("not a fen", &standard_options, None).is_err());
        let no_moves = "7k/6Q1/5K2/8/8/8/8/8 b - - 0 1";
        assert!(plan_probe_engine_variant(no_moves, &standard_options, None)
            .unwrap()
            .is_none());

        let chess960 = plan_probe_engine_variant(
            "r3k2r/8/8/8/8/8/8/R3K2R w HAha - 0 1",
            &standard_options,
            Some(99_999),
        )
        .unwrap()
        .unwrap();
        assert!(chess960
            .options
            .iter()
            .any(|o| o.name == "UCI_Chess960" && o.value == "true"));
        assert_eq!(chess960.movetime_ms, 2000);

        let crazy_options = vec![option("UCI_Variant", "crazyhouse")];
        let crazy = plan_probe_engine_variant(
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR[Q] w - - 0 1",
            &crazy_options,
            None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(crazy.variant, Variant::Crazyhouse);
        assert_eq!(crazy.movetime_ms, 150);
        assert!(crazy.options.iter().any(|o| o.name == "UCI_Variant"));
        assert!(probe_options_for(
            Some(&[
                option("MultiPV", "2"),
                option("UCI_Variant", "chess"),
                option("Threads", "4"),
            ]),
            Some("Antichess")
        )
        .contains(&option("UCI_Variant", "antichess")));
    }

    #[test]
    fn explain_info_parsing_folds_and_describes_facts() {
        let pos = parse_position(
            "r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4",
            None,
        )
        .unwrap();
        let facts = describe_move_facts(&pos, "h5f7", true);
        assert_eq!(facts.san, "Qxf7#");
        assert!(facts.is_capture && facts.is_check && facts.is_checkmate);
        assert!(facts.tags.contains(&"checkmate".to_owned()));
        assert_eq!(extract_score_pair(engine::Score::Cp(120), Color::White), ("cp", 120));
        assert_eq!(extract_score_pair(engine::Score::Cp(120), Color::Black), ("cp", -120));

        let info = engine::AnalysisInfo {
            depth: 12,
            multipv: 2,
            nodes: Some(1000),
            score: Some(engine::Score::Cp(120)),
            pv: vec!["h5f7".into(), "e8f7".into(), "not-a-move".into()],
            ..engine::AnalysisInfo::default()
        };
        let parsed = parse_explain_info(&info, &pos, Variant::Standard).unwrap();
        assert_eq!(parsed.uci, "h5f7");
        assert_eq!(parsed.san, "Qxf7#");
        assert_eq!(parsed.multipv, 2);
        assert_eq!(parsed.depth, 12);
        assert_eq!(parsed.nodes, 1000);
        assert_eq!(parsed.score_type, "cp");
        assert_eq!(parsed.score_value, 120);
        assert_eq!(parsed.san_moves, vec!["Qxf7#"]);
        assert_eq!(parsed.uci_moves.len(), 3);
        assert!(parsed.is_checkmate);
        assert!(parsed.tags.contains(&"capture".to_owned()));

        // Black to move score is inverted to White POV; folding sorts by multipv.
        let start = parse_position(START, None).unwrap();
        let mut fold = ExplainAllMovesFold::new();
        let info2 = engine::AnalysisInfo {
            depth: 8,
            multipv: 1,
            score: Some(engine::Score::Cp(30)),
            pv: vec!["e2e4".into()],
            ..engine::AnalysisInfo::default()
        };
        assert!(fold.feed(&info2, &start, Variant::Standard));
        let black_fen = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1";
        let black = parse_position(black_fen, None).unwrap();
        let black_info = engine::AnalysisInfo {
            depth: 10,
            multipv: 1,
            score: Some(engine::Score::Cp(30)),
            pv: vec!["e7e5".into()],
            ..engine::AnalysisInfo::default()
        };
        assert!(fold.feed(&black_info, &black, Variant::Standard));
        let result = fold.finish(black_fen, 20);
        assert_eq!(result.analyzed_count, 1);
        assert_eq!(result.depth, 10);
        assert_eq!(result.moves[0].score_value, -30);
        assert!(parse_explain_info(
            &engine::AnalysisInfo::default(),
            &start,
            Variant::Standard
        )
        .is_none());
    }

    #[test]
    fn owner_and_row_shape_helpers() {
        let owner = ExplainOwner::new("tab-1", "sf");
        assert!(owner.owns("tab-1", "sf"));
        assert!(ExplainOwner::is_owner(Some(&owner), "tab-1", "sf"));
        assert!(!ExplainOwner::is_owner(None, "tab-1", "sf"));
        let row = ExplainRow {
            uci: "e2e4".into(),
            san: "e4".into(),
            from: "e2".into(),
            to: "e4".into(),
            quality: MoveQuality::Best,
            score_text: "+0.30".into(),
            depth: 12,
            pv: "e4 e5".into(),
            reason: ExplainReason::EngineCandidate,
            tags: vec!["center"],
        };
        let shape = explain_row_shape(&row).unwrap();
        assert_eq!(shape.orig, "e2");
        assert_eq!(shape.dest.as_deref(), Some("e4"));
        assert_eq!(shape.brush, "green");
        assert_eq!(
            ExplainReason::EngineCandidate.render(&translate),
            "ExplainMoves.EngineCandidate:{}"
        );
    }
}
