//! Databases screen. Renders real DB state and performs real DB operations
//! (via `db_bridge`) in click handlers where possible. Host owns state updates
//! for actions it wires; this module keeps state rich so wiring is complete.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use db::models::NormalizedGame;
use db::query::{GameSort, PlayerSort, SortDirection as DbSortDirection};
use db::DatabaseFormat;
use gpui::{Div, FontWeight, div, prelude::*, px};
use ui::gpui_ui::{self, AeroStyleExt, ButtonVariant};
use ui::metrics::LayoutMetrics;
use ui::theme::ThemeTokens;
use ui::typography::{FontScale, TextRole};

use super::{badge, card, empty_state, label, mono_row, muted, rgba, row, section_title, t};
use crate::gpui_app::db_bridge;

#[derive(Clone, Debug)]
pub struct DiscoveredDatabase {
    pub name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub format: DatabaseFormat,
    pub status: String,
    pub indexed: bool,
    pub error: Option<String>,
    pub game_count: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DatabaseActiveView {
    #[default]
    List,
    Detail,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DatabaseDetailTab {
    #[default]
    Games,
    Players,
    Tournaments,
    Insights,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AddDatabaseTab {
    #[default]
    Web,
    LocalPgn,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScoutfishMode {
    #[default]
    Simple,
    Sequence,
    Streak,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScoutfishCondition {
    pub field: String,
    pub operator: String,
    pub value: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameSortColumn {
    #[default]
    Date,
    White,
    Black,
    Result,
    Moves,
    Event,
}

impl GameSortColumn {
    pub fn to_db(self) -> GameSort {
        match self {
            Self::Date => GameSort::Date,
            Self::White => GameSort::WhiteElo,
            Self::Black => GameSort::BlackElo,
            Self::Result => GameSort::Id,
            Self::Moves => GameSort::PlyCount,
            Self::Event => GameSort::Id,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortDirection {
    Asc,
    #[default]
    Desc,
}

impl SortDirection {
    pub fn toggled(self) -> Self {
        match self {
            Self::Asc => Self::Desc,
            Self::Desc => Self::Asc,
        }
    }
    fn glyph(self) -> &'static str {
        match self { Self::Asc => "▲", Self::Desc => "▼" }
    }
    pub fn to_db(self) -> DbSortDirection {
        match self { Self::Asc => DbSortDirection::Asc, Self::Desc => DbSortDirection::Desc }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameFiltersState {
    pub player_one: String,
    pub player_two: String,
    pub player_one_elo_min: String,
    pub player_one_elo_max: String,
    pub player_two_elo_min: String,
    pub player_two_elo_max: String,
    pub event: String,
    pub result: String,
    pub sides: String, // Any / WhiteBlack / BlackWhite
    pub date_from: String,
    pub date_to: String,
    pub position_fen: String,
    pub opening: String,
    pub scoutfish_json: Option<String>,
    pub sort_column: GameSortColumn,
    pub sort_direction: SortDirection,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConversionProgress {
    pub in_progress: bool,
    pub source_file_name: Option<String>,
    pub target_database_title: Option<String>,
    pub percent: u8,
    pub message: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum DatabaseModal {
    #[default]
    None,
    AddDatabase { tab: AddDatabaseTab },
    Scoutfish,
    ConfirmDelete { name: String },
    LucasSettings,
}

#[derive(Clone, Debug, Default)]
pub struct DatabaseGameRow {
    pub id: i64,
    pub white: String,
    pub white_elo: Option<i64>,
    pub black: String,
    pub black_elo: Option<i64>,
    pub result: String,
    pub date: String,
    pub event: String,
    pub moves: Option<i64>,
    pub pgn: String,
}

impl From<NormalizedGame> for DatabaseGameRow {
    fn from(g: NormalizedGame) -> Self {
        Self {
            id: g.id as i64,
            white: g.white,
            white_elo: g.white_elo.map(|v| v as i64),
            black: g.black,
            black_elo: g.black_elo.map(|v| v as i64),
            result: g.result.to_string(),
            date: g.date.unwrap_or_default(),
            event: g.event,
            moves: g.ply_count.map(|v| v as i64),
            pgn: g.moves,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct DatabasePlayerRow {
    pub id: i64,
    pub name: String,
    pub elo: Option<i64>,
    pub games: usize,
    pub wins: usize,
    pub draws: usize,
    pub losses: usize,
}

#[derive(Clone, Debug, Default)]
pub struct DatabaseTournamentRow {
    pub id: i64,
    pub name: String,
    pub games: usize,
    pub date: String,
}

#[derive(Clone, Debug, Default)]
pub struct DatabaseInsightsSummary {
    pub total_games: usize,
    pub analyzed_games: usize,
    pub avg_accuracy: Option<f32>,
    pub white_win_pct: f32,
    pub draw_pct: f32,
    pub black_win_pct: f32,
    pub top_openings: Vec<(String, usize)>,
}

#[derive(Clone, Debug, Default)]
pub struct PlayerDetailState {
    pub name: String,
    pub games: Vec<DatabaseGameRow>,
    pub total: usize,
    pub page: i32,
}

#[derive(Clone, Debug, Default)]
pub struct TournamentDetailState {
    pub name: String,
    pub games: Vec<DatabaseGameRow>,
    pub total: usize,
    pub page: i32,
}

#[derive(Clone, Debug)]
pub struct DatabasesUiState {
    pub search: String,
    pub selected_id: Option<String>,
    pub reference_id: Option<String>,
    pub active_view: DatabaseActiveView,
    pub detail_tab: DatabaseDetailTab,
    pub modal: DatabaseModal,
    pub filters: GameFiltersState,
    pub conversion_progress: ConversionProgress,
    pub scoutfish_mode: ScoutfishMode,
    pub scoutfish_conditions: Vec<ScoutfishCondition>,
    pub scoutfish_show_json: bool,
    pub lucas_settings: Vec<String>,
    // add-db form
    pub new_db_name: String,
    pub new_db_pgn_path: String,
    pub new_db_url: String,
    pub new_db_error: Option<String>,
    // real data
    pub games: Vec<DatabaseGameRow>,
    pub games_total: usize,
    pub games_page: i32,
    pub games_page_size: i32,
    pub selected_game_id: Option<i64>,
    pub players: Vec<DatabasePlayerRow>,
    pub players_total: usize,
    pub players_page: i32,
    pub players_search: String,
    pub tournaments: Vec<DatabaseTournamentRow>,
    pub tournaments_total: usize,
    pub tournaments_page: i32,
    pub tournaments_search: String,
    pub insights: DatabaseInsightsSummary,
    pub player_detail: Option<PlayerDetailState>,
    pub tournament_detail: Option<TournamentDetailState>,
    // merge inputs
    pub merge_source: String,
    pub merge_target: String,
    // status/errors
    pub status_message: Option<String>,
    pub error_message: Option<String>,
    pub loading: bool,
    pub is_puzzle_db: bool,
}

impl Default for DatabasesUiState {
    fn default() -> Self {
        Self {
            search: String::new(),
            selected_id: None,
            reference_id: None,
            active_view: DatabaseActiveView::List,
            detail_tab: DatabaseDetailTab::Games,
            modal: DatabaseModal::None,
            filters: GameFiltersState::default(),
            conversion_progress: ConversionProgress::default(),
            scoutfish_mode: ScoutfishMode::Simple,
            scoutfish_conditions: vec![ScoutfishCondition {
                field: "material".to_owned(),
                operator: "=".to_owned(),
                value: String::new(),
            }],
            scoutfish_show_json: false,
            lucas_settings: Vec::new(),
            new_db_name: String::new(),
            new_db_pgn_path: String::new(),
            new_db_url: String::new(),
            new_db_error: None,
            games: Vec::new(),
            games_total: 0,
            games_page: 1,
            games_page_size: 25,
            selected_game_id: None,
            players: Vec::new(),
            players_total: 0,
            players_page: 1,
            players_search: String::new(),
            tournaments: Vec::new(),
            tournaments_total: 0,
            tournaments_page: 1,
            tournaments_search: String::new(),
            insights: DatabaseInsightsSummary::default(),
            player_detail: None,
            tournament_detail: None,
            merge_source: String::new(),
            merge_target: String::new(),
            status_message: None,
            error_message: None,
            loading: false,
            is_puzzle_db: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DatabasesAction {
    SearchChanged(String),
    SelectDatabase(String),
    OpenDatabase(String),
    BackToList,
    SetDetailTab(DatabaseDetailTab),
    OpenFolder,
    OpenAddModal,
    SetAddTab(AddDatabaseTab),
    OpenScoutfishModal,
    SetScoutfishMode(ScoutfishMode),
    ToggleScoutfishJsonPreview,
    AddScoutfishCondition,
    RemoveScoutfishCondition(usize),
    ApplyScoutfishQuery(String),
    OpenLucasSettings,
    ToggleReference(String),
    ConvertLegacy(String),
    Explore(String),
    AddGames(String),
    ExportPgn(String),
    RequestDelete(String),
    ConfirmDelete(String),
    MergePlayers(String),
    RemoveDuplicates(String),
    RemoveEmptyGames(String),
    CompactDatabase(String),
    ClearFilters,
    ToggleSort(GameSortColumn),
    CloseModal,
}

// ---- real operations helpers (used by click handlers) ----

pub fn load_database_detail_state(state: &mut DatabasesUiState, db_path: &Path) {
    state.error_message = None;
    state.loading = true;
    // games
    let query = db_bridge::build_game_query(
        state.games_page,
        state.games_page_size,
        state.filters.sort_column.to_db(),
        state.filters.sort_direction.to_db(),
        Some(state.filters.player_one.clone()).filter(|s| !s.is_empty()),
        Some(state.filters.player_two.clone()).filter(|s| !s.is_empty()),
        parse_sides(&state.filters.sides),
        Some(state.filters.result.clone()).filter(|s| !s.is_empty()),
        Some(state.filters.event.clone()).filter(|s| !s.is_empty()),
        Some(state.filters.date_from.clone()).filter(|s| !s.is_empty()),
        Some(state.filters.date_to.clone()).filter(|s| !s.is_empty()),
        parse_elo_range(&state.filters.player_one_elo_min, &state.filters.player_one_elo_max),
        parse_elo_range(&state.filters.player_two_elo_min, &state.filters.player_two_elo_max),
        Some(state.filters.position_fen.clone()).filter(|s| !s.is_empty()),
    );
    match db_bridge::query_games(db_path, &query) {
        Ok(resp) => {
            state.games_total = resp.count.unwrap_or(resp.data.len() as i32).max(0) as usize;
            state.games = resp.data.into_iter().map(DatabaseGameRow::from).collect();
        }
        Err(e) => { state.error_message = Some(e); state.games.clear(); state.games_total = 0; }
    }
    // players
    let pq = db_bridge::build_player_query(state.players_page, 50, Some(state.players_search.clone()), PlayerSort::Name);
    match db_bridge::get_players(db_path, &pq) {
        Ok(resp) => {
            state.players_total = resp.count.unwrap_or(resp.data.len() as i32).max(0) as usize;
            state.players = resp.data.into_iter().enumerate().map(|(i, p)| DatabasePlayerRow {
                id: i as i64,
                name: p.name.unwrap_or_else(|| "Unknown".into()),
                elo: p.elo.map(|v| v as i64),
                games: 0, wins: 0, draws: 0, losses: 0,
            }).collect();
        }
        Err(_) => { state.players.clear(); state.players_total = 0; }
    }
    // tournaments
    let tq = db_bridge::build_tournament_query(state.tournaments_page, 50, Some(state.tournaments_search.clone()));
    match db_bridge::get_tournaments(db_path, &tq) {
        Ok(resp) => {
            state.tournaments_total = resp.count.unwrap_or(resp.data.len() as i32).max(0) as usize;
            state.tournaments = resp.data.into_iter().enumerate().map(|(i, ev)| DatabaseTournamentRow {
                id: i as i64,
                name: ev.name.unwrap_or_else(|| "(unknown)".into()),
                games: ev.games_count.max(0) as usize,
                date: String::new(),
            }).collect();
        }
        Err(_) => { state.tournaments.clear(); state.tournaments_total = 0; }
    }
    // insights
    state.insights.total_games = state.games_total;
    let mut white = 0usize; let mut black = 0usize; let mut draw = 0usize;
    for g in &state.games {
        match g.result.as_str() { "1-0" => white += 1, "0-1" => black += 1, "1/2-1/2" => draw += 1, _ => {} }
    }
    let total = (white + black + draw).max(1) as f32;
    state.insights.white_win_pct = white as f32 * 100.0 / total;
    state.insights.black_win_pct = black as f32 * 100.0 / total;
    state.insights.draw_pct = draw as f32 * 100.0 / total;
    // top openings from loaded page
    let mut openings: BTreeMap<String, usize> = BTreeMap::new();
    for g in &state.games {
        let key = if g.event.trim().is_empty() { "(unknown)".to_owned() } else { g.event.clone() };
        *openings.entry(key).or_insert(0) += 1;
    }
    let mut top: Vec<(String, usize)> = openings.into_iter().collect();
    top.sort_by(|a,b| b.1.cmp(&a.1));
    top.truncate(5);
    state.insights.top_openings = top;
    state.loading = false;
}

fn parse_sides(s: &str) -> Option<db::query::Sides> {
    match s.trim().to_ascii_lowercase().as_str() {
        "white" | "whiteblack" | "white-black" => Some(db::query::Sides::WhiteBlack),
        "black" | "blackwhite" | "black-white" => Some(db::query::Sides::BlackWhite),
        "any" => Some(db::query::Sides::Any),
        _ => None,
    }
}
fn parse_elo_range(min_s: &str, max_s: &str) -> Option<(i32,i32)> {
    let min = min_s.trim().parse::<i32>().ok();
    let max = max_s.trim().parse::<i32>().ok();
    match (min, max) {
        (Some(a), Some(b)) => Some((a,b)),
        (Some(a), None) => Some((a, 4000)),
        (None, Some(b)) => Some((0,b)),
        _ => None,
    }
}
pub fn scan_databases_dir(dir: &Path) -> Vec<DiscoveredDatabase> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new(); };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() { continue; }
        let ext = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase());
        if !matches!(ext.as_deref(), Some("duckdb" | "db3" | "sqlite")) { continue; }
        let inspection = db_bridge::inspect_database_file(&path);
        let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("database").to_owned();
        found.push(DiscoveredDatabase {
            name,
            path,
            size_bytes: inspection.size_bytes,
            format: inspection.format,
            status: inspection.status,
            indexed: inspection.indexed,
            error: inspection.error,
            game_count: inspection.game_count,
        });
    }
    found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    found
}

fn format_label(format: DatabaseFormat) -> String { db_bridge::database_format_label(format) }
fn format_size(bytes: u64) -> String { db_bridge::format_database_size(bytes) }

fn build_scoutfish_json_preview(state: &DatabasesUiState) -> String {
    let mode = match state.scoutfish_mode {
        ScoutfishMode::Simple => "simple",
        ScoutfishMode::Sequence => "sequence",
        ScoutfishMode::Streak => "streak",
    };
    let rules: Vec<serde_json::Value> = state.scoutfish_conditions.iter().map(|c| {
        serde_json::json!({"field": c.field, "op": c.operator, "value": c.value})
    }).collect();
    serde_json::to_string_pretty(&serde_json::json!({ "mode": mode, "rules": rules })).unwrap_or_else(|_| "{}".to_owned())
}

fn action_button(
    id: impl Into<gpui::ElementId>,
    text: impl Into<gpui::SharedString>,
    variant: ButtonVariant,
    action: DatabasesAction,
    on_action: &Rc<dyn Fn(DatabasesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> gpui::Stateful<Div> {
    let cb = Rc::clone(on_action);
    gpui_ui::adaptive_button(id, text, variant, tokens, metrics).on_click(move |_, _, _| cb(action.clone()))
}

fn real_action_button(
    id: impl Into<gpui::ElementId>,
    text: impl Into<gpui::SharedString>,
    variant: ButtonVariant,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    on_click: impl Fn() + 'static,
) -> gpui::Stateful<Div> {
    gpui_ui::adaptive_button(id, text, variant, tokens, metrics).on_click(move |_, _, _| on_click())
}

fn filtered_databases<'a>(entries: &'a [DiscoveredDatabase], search: &str) -> Vec<&'a DiscoveredDatabase> {
    let needle = search.trim().to_ascii_lowercase();
    if needle.is_empty() { return entries.iter().collect(); }
    entries.iter().filter(|entry| {
        entry.name.to_ascii_lowercase().contains(&needle)
            || entry.path.display().to_string().to_ascii_lowercase().contains(&needle)
            || entry.status.to_ascii_lowercase().contains(&needle)
            || format_label(entry.format).to_ascii_lowercase().contains(&needle)
    }).collect()
}

fn soft_count_pill(
    text: impl Into<gpui::SharedString>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    div()
        .px(px(metrics.spacing.sm))
        .py(px(metrics.spacing.xxs))
        .rounded(px(tokens.radii.md))
        .border_aero(tokens.border_subtle)
        .bg_aero(tokens.surface_subtle)
        .text_role(TextRole::Caption, scale)
        .text_aero(tokens.ink_muted)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .child(text.into())
}

fn calm_empty_panel(
    title_key: &'static str,
    detail_key: &'static str,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    div()
        .w_full()
        .flex_1()
        .min_h_0()
        .rounded(px(tokens.radii.md))
        .border_aero(tokens.border_subtle)
        .bg_aero(tokens.surface_subtle)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(empty_state(title_key, detail_key, tokens, metrics, scale))
}

fn modal_footer(
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Div {
    gpui_ui::h_flex()
        .w_full()
        .justify_end()
        .gap(px(metrics.spacing.sm))
        .pt(px(metrics.spacing.sm))
        .border_t_1()
        .border_color(rgba(tokens.border_subtle))
}

fn modal_header(
    title: impl Into<gpui::SharedString>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    gpui_ui::h_flex()
        .w_full()
        .justify_between()
        .items_center()
        .pb(px(metrics.spacing.sm))
        .border_b_1()
        .border_color(rgba(tokens.border_subtle))
        .child(section_title(title, tokens, scale))
}

pub fn render_databases_list(
    db_dir: &Path,
    active_database: Option<&str>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let entries = scan_databases_dir(db_dir);
    let mut panel = card(tokens, metrics)
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.sm))
        .flex_1().w_full().h_full().min_h_0().overflow_hidden()
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .pb(px(metrics.spacing.xs))
                .border_b_1()
                .border_color(rgba(tokens.border_subtle))
                .child(section_title(t("Workbench.Databases"), tokens, scale))
                .child(soft_count_pill(entries.len().to_string(), tokens, metrics, scale)),
        )
        .child(mono_row(tokens, metrics, t("SideBar.Databases"), entries.len().to_string(), scale));
    if entries.is_empty() {
        return panel.child(calm_empty_panel("Databases.Empty.NoInstalled", "Databases.Empty.AddHint", tokens, metrics, scale));
    }
    for entry in &entries {
        let is_active = active_database == Some(entry.name.as_str());
        let name = if is_active { format!("▸ {}", entry.name) } else { entry.name.clone() };
        let status = entry.error.as_deref().unwrap_or(&entry.status);
        panel = panel.child(row(tokens, metrics, name, format!("{} · {} · {}", format_label(entry.format), format_size(entry.size_bytes), status), scale));
    }
    panel
}

pub fn render_databases_list_interactive(
    db_dir: &Path,
    state: &DatabasesUiState,
    on_action: Rc<dyn Fn(DatabasesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let entries = scan_databases_dir(db_dir);
    let filtered = filtered_databases(&entries, &state.search);

    let toolbar = gpui_ui::h_flex().w_full().min_w_0().gap(px(metrics.spacing.xs))
        .child(gpui_ui::adaptive_input_frame(tokens, metrics).flex_1().min_w_0().rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(
            if state.search.is_empty() { muted(t("Common.Search"), tokens, scale) }
            else { label(state.search.clone(), TextRole::Body, scale, tokens.ink).truncate() }
        ))
        .child(action_button("db-open-folder", t("Common.OpenFolder"), ButtonVariant::Default, DatabasesAction::OpenFolder, &on_action, tokens, metrics))
        .child(action_button("db-add-new", format!("+ {}", t("Common.AddNew")), ButtonVariant::Filled, DatabasesAction::OpenAddModal, &on_action, tokens, metrics));

    let mut panel = card(tokens, metrics)
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.sm))
        .flex_1().w_full().h_full().min_h_0().overflow_hidden()
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .pb(px(metrics.spacing.xs))
                .border_b_1()
                .border_color(rgba(tokens.border_subtle))
                .child(section_title(t("Databases.Title"), tokens, scale))
                .child(soft_count_pill(entries.len().to_string(), tokens, metrics, scale)),
        )
        .child(toolbar);

    if let Some(msg) = &state.status_message {
        panel = panel.child(badge(msg.clone(), tokens.success, tokens, metrics, scale));
    }
    if let Some(err) = &state.error_message {
        panel = panel.child(badge(err.clone(), tokens.danger, tokens, metrics, scale));
    }
    if state.conversion_progress.in_progress {
        let label_text = match &state.conversion_progress.source_file_name {
            Some(name) => format!("{}: {} ({}%)", t("Databases.Add.Convert"), name, state.conversion_progress.percent),
            None => format!("{} ({}%)", t("Databases.Add.Convert"), state.conversion_progress.percent),
        };
        panel = panel.child(badge(label_text, tokens.warning, tokens, metrics, scale));
    }

    if filtered.is_empty() {
        let (title_key, detail_key) = if entries.is_empty() { ("Databases.Empty.NoInstalled", "Databases.Empty.AddHint") } else { ("Common.NoResults", "Databases.Empty.AddHint") };
        return panel.child(calm_empty_panel(title_key, detail_key, tokens, metrics, scale));
    }

    let hover = rgba(tokens.hover);
    let active_bg = rgba(tokens.accent_soft);
    let active_border = rgba(tokens.accent_border);
    let subtle_border = rgba(tokens.border_subtle);
    let mut list = gpui_ui::v_flex()
        .id("databases-list-scroll")
        .w_full()
        .flex_1()
        .min_h_0()
        .gap(px(metrics.spacing.xs))
        .overflow_y_scroll();

    for (idx, entry) in filtered.iter().enumerate() {
        let is_selected = state.selected_id.as_deref() == Some(entry.name.as_str());
        let is_ref = state.reference_id.as_deref() == Some(entry.name.as_str());
        let db_name = entry.name.clone();
        let ref_name = entry.name.clone();
        let cb_select = Rc::clone(&on_action);
        let cb_ref = Rc::clone(&on_action);
        let format_color = match entry.format {
            DatabaseFormat::DuckDb => tokens.success,
            DatabaseFormat::LegacySqlite => tokens.warning,
            DatabaseFormat::Unknown => tokens.danger,
        };
        let star_label = if is_ref { "★" } else { "☆" };
        let status = entry.error.clone().unwrap_or_else(|| {
            if entry.format.is_legacy_sqlite() { "needs conversion".to_owned() }
            else if entry.indexed { "indexed".to_owned() }
            else { entry.status.clone() }
        });
        let mut meta_line = gpui_ui::h_flex().gap(px(metrics.spacing.xs)).items_center()
            .child(badge(format_label(entry.format), format_color, tokens, metrics, scale))
            .child(muted(format_size(entry.size_bytes), tokens, scale))
            .child(muted(status, tokens, scale));
        if let Some(gc) = entry.game_count {
            meta_line = meta_line.child(muted(format!("· {gc} games"), tokens, scale));
        }
        let row_card = gpui_ui::h_flex().id(("db-row", idx)).w_full().min_w_0().justify_between().items_center().gap(px(metrics.spacing.sm))
            .px(px(metrics.spacing.md)).py(px(metrics.spacing.sm)).rounded(px(tokens.radii.md)).border_1()
            .border_color(if is_selected { active_border } else { subtle_border })
            .bg(if is_selected { active_bg } else { gpui::rgba(0x0000_0000) })
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .on_click(move |_, _, _| { cb_select(DatabasesAction::SelectDatabase(db_name.clone())); })
            .child(gpui_ui::v_flex().flex_1().min_w_0().gap(px(metrics.spacing.xxs))
                .child(label(entry.name.clone(), TextRole::Body, scale, tokens.ink).font_weight(if is_selected { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }).truncate())
                .child(meta_line))
            .child(gpui_ui::adaptive_button(("db-star", idx), star_label, if is_ref { ButtonVariant::Light } else { ButtonVariant::Subtle }, tokens, metrics)
                .on_click(move |_, _, _| { cb_ref(DatabasesAction::ToggleReference(ref_name.clone())); }));
        list = list.child(row_card);
    }
    panel.child(list)
}
pub fn render_database_detail(
    db_dir: &Path,
    active_database: Option<&str>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let entries = scan_databases_dir(db_dir);
    let selected = active_database.and_then(|name| entries.iter().find(|e| e.name == name)).or_else(|| entries.first());
    let Some(entry) = selected else {
        return card(tokens, metrics)
            .rounded(px(tokens.radii.lg))
            .border_aero(tokens.border_subtle)
            .flex_1().w_full().h_full().min_h_0()
            .child(calm_empty_panel("Databases.NoSelection", "Databases.Empty.NoInstalled", tokens, metrics, scale));
    };
    let format_color = match entry.format { DatabaseFormat::DuckDb => tokens.success, DatabaseFormat::LegacySqlite => tokens.warning, DatabaseFormat::Unknown => tokens.danger };
    card(tokens, metrics)
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.sm))
        .flex_1().w_full().h_full().min_h_0().overflow_hidden()
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .pb(px(metrics.spacing.xs))
                .border_b_1()
                .border_color(rgba(tokens.border_subtle))
                .child(section_title(entry.name.clone(), tokens, scale))
                .child(badge(format_label(entry.format), format_color, tokens, metrics, scale)),
        )
        .child(mono_row(tokens, metrics, t("Common.Size"), format_size(entry.size_bytes), scale))
        .child(mono_row(tokens, metrics, "Status", entry.status.clone(), scale))
        .child(mono_row(tokens, metrics, t("Settings.Directories"), entry.path.display().to_string(), scale))
        .child(muted(db_dir.display().to_string(), tokens, scale))
}

pub fn render_database_detail_interactive(
    db_dir: &Path,
    state: &DatabasesUiState,
    on_action: Rc<dyn Fn(DatabasesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let entries = scan_databases_dir(db_dir);
    let selected = state.selected_id.as_deref().and_then(|name| entries.iter().find(|e| e.name == name)).or_else(|| entries.first());
    let Some(entry) = selected else {
        return card(tokens, metrics)
            .rounded(px(tokens.radii.lg))
            .border_aero(tokens.border_subtle)
            .flex_1().w_full().h_full().min_h_0()
            .child(calm_empty_panel("Databases.NoSelection", "Databases.Empty.AddHint", tokens, metrics, scale));
    };
    let is_ref = state.reference_id.as_deref() == Some(entry.name.as_str());
    let format_color = match entry.format { DatabaseFormat::DuckDb => tokens.success, DatabaseFormat::LegacySqlite => tokens.warning, DatabaseFormat::Unknown => tokens.danger };
    let header = gpui_ui::h_flex()
        .w_full()
        .justify_between()
        .items_center()
        .gap(px(metrics.spacing.sm))
        .pb(px(metrics.spacing.xs))
        .border_b_1()
        .border_color(rgba(tokens.border_subtle))
        .child(section_title(entry.name.clone(), tokens, scale))
        .child(badge(format_label(entry.format), format_color, tokens, metrics, scale));

    let toolbar = gpui_ui::h_flex().w_full().flex_wrap().gap(px(metrics.spacing.xs))
        .child(action_button("db-detail-explore", t("Databases.Settings.Explore"), ButtonVariant::Filled, DatabasesAction::Explore(entry.name.clone()), &on_action, tokens, metrics))
        .child(action_button("db-detail-ref", if is_ref { format!("★ {}", t("Databases.Settings.ReferenceDatabase")) } else { format!("☆ {}", t("Databases.Settings.ReferenceDatabase")) }, if is_ref { ButtonVariant::Light } else { ButtonVariant::Default }, DatabasesAction::ToggleReference(entry.name.clone()), &on_action, tokens, metrics))
        .child(action_button("db-detail-add-games", t("Databases.Settings.AddGames"), ButtonVariant::Default, DatabasesAction::AddGames(entry.name.clone()), &on_action, tokens, metrics))
        .child(action_button("db-detail-export", t("Databases.Settings.ExportPGN"), ButtonVariant::Default, DatabasesAction::ExportPgn(entry.name.clone()), &on_action, tokens, metrics))
        .child(action_button("db-detail-delete", t("Common.Delete"), ButtonVariant::Default, DatabasesAction::RequestDelete(entry.name.clone()), &on_action, tokens, metrics));

    let mut body = gpui_ui::v_flex()
        .id("db-detail-scroll")
        .w_full()
        .flex_1()
        .min_h_0()
        .gap(px(metrics.spacing.xs))
        .overflow_y_scroll();

    if entry.format == DatabaseFormat::LegacySqlite {
        body = body.child(gpui_ui::v_flex().w_full().gap(px(metrics.spacing.xs)).p(px(metrics.spacing.md)).rounded(px(tokens.radii.md)).border_aero(tokens.warning).bg_aero(tokens.surface_subtle)
            .child(badge(t("Databases.Conversion.Required"), tokens.warning, tokens, metrics, scale))
            .child(muted(t("Databases.Conversion.Description"), tokens, scale))
            .child(action_button("db-detail-convert", t("Databases.Conversion.Convert"), ButtonVariant::Filled, DatabasesAction::ConvertLegacy(entry.name.clone()), &on_action, tokens, metrics)));
    }

    body = body
        .child(mono_row(tokens, metrics, t("Common.Size"), format_size(entry.size_bytes), scale))
        .child(mono_row(tokens, metrics, "Status", entry.status.clone(), scale))
        .child(mono_row(tokens, metrics, t("Settings.Directories"), entry.path.display().to_string(), scale));

    body = body.child(gpui_ui::v_flex().w_full().gap(px(metrics.spacing.xs)).pt(px(metrics.spacing.sm)).border_t_1().border_color(rgba(tokens.border_subtle))
        .child(section_title(t("Databases.Settings.AdvancedTools"), tokens, scale))
        .child(gpui_ui::h_flex().w_full().flex_wrap().gap(px(metrics.spacing.xs))
            .child(action_button("db-tool-merge", t("Databases.Settings.MergePlayers"), ButtonVariant::Default, DatabasesAction::MergePlayers(entry.name.clone()), &on_action, tokens, metrics))
            .child(action_button("db-tool-dedup", t("Databases.Settings.RemoveDup"), ButtonVariant::Default, DatabasesAction::RemoveDuplicates(entry.name.clone()), &on_action, tokens, metrics))
            .child(action_button("db-tool-empty", t("Databases.Settings.RemoveEmpty"), ButtonVariant::Default, DatabasesAction::RemoveEmptyGames(entry.name.clone()), &on_action, tokens, metrics))
            .child(action_button("db-tool-compact", t("Databases.Settings.Compact"), ButtonVariant::Default, DatabasesAction::CompactDatabase(entry.name.clone()), &on_action, tokens, metrics))
            .child(action_button("db-tool-scoutfish", t("Databases.Game.Filters.AdvancedScoutfishSearch"), ButtonVariant::Light, DatabasesAction::OpenScoutfishModal, &on_action, tokens, metrics))
            .child(action_button("db-tool-lucas", t("Common.GeneralSettings"), ButtonVariant::Default, DatabasesAction::OpenLucasSettings, &on_action, tokens, metrics))));

    card(tokens, metrics)
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.sm))
        .flex_1().w_full().h_full().min_h_0().overflow_hidden()
        .child(header)
        .child(toolbar)
        .child(body)
}

fn render_sort_header(
    id: impl Into<gpui::ElementId>,
    text: String,
    column: GameSortColumn,
    state: &DatabasesUiState,
    on_action: &Rc<dyn Fn(DatabasesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> gpui::Stateful<Div> {
    let title = if state.filters.sort_column == column { format!("{text} {}", state.filters.sort_direction.glyph()) } else { text };
    action_button(id, title, if state.filters.sort_column == column { ButtonVariant::Light } else { ButtonVariant::Subtle }, DatabasesAction::ToggleSort(column), on_action, tokens, metrics)
}

fn pagination_bar(
    _prefix: &str,
    page: i32,
    page_size: i32,
    total: usize,
    _on_action: &Rc<dyn Fn(DatabasesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let total_pages = (((total as i32) + page_size - 1).max(page_size) / page_size.max(1)).max(1);
    gpui_ui::h_flex().w_full().justify_between().items_center().gap(px(metrics.spacing.xs))
        .pt(px(metrics.spacing.xs))
        .border_t_1()
        .border_color(rgba(tokens.border_subtle))
        .child(muted(format!("Page {page}/{total_pages} · {total} rows · {page_size}/page"), tokens, scale))
}

#[allow(clippy::too_many_arguments)]
pub fn render_database_view(
    entry: &DiscoveredDatabase,
    state: &DatabasesUiState,
    games: &[DatabaseGameRow],
    players: &[DatabasePlayerRow],
    tournaments: &[DatabaseTournamentRow],
    insights: &DatabaseInsightsSummary,
    on_action: Rc<dyn Fn(DatabasesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let header = gpui_ui::h_flex().w_full().items_center().gap(px(metrics.spacing.sm))
        .pb(px(metrics.spacing.sm))
        .border_b_1()
        .border_color(rgba(tokens.border_subtle))
        .child(action_button("db-view-back", format!("← {}", t("Common.Back")), ButtonVariant::Default, DatabasesAction::BackToList, &on_action, tokens, metrics))
        .child(section_title(entry.name.clone(), tokens, scale))
        .child(badge(format_label(entry.format), tokens.accent, tokens, metrics, scale))
        .child(muted(entry.status.clone(), tokens, scale));

    let tabs = [
        (DatabaseDetailTab::Games, t("Common.Games"), "db-tab-games"),
        (DatabaseDetailTab::Players, t("Databases.Card.Players"), "db-tab-players"),
        (DatabaseDetailTab::Tournaments, t("Databases.Settings.Events"), "db-tab-tournaments"),
        (DatabaseDetailTab::Insights, t("Insights.All"), "db-tab-insights"),
    ];
    let mut tab_bar = gpui_ui::h_flex().w_full().gap(px(metrics.spacing.xs));
    for (tab, title, id) in tabs {
        tab_bar = tab_bar.child(action_button(id, title, if state.detail_tab == tab { ButtonVariant::Filled } else { ButtonVariant::Default }, DatabasesAction::SetDetailTab(tab), &on_action, tokens, metrics));
    }

    let body = match state.detail_tab {
        DatabaseDetailTab::Games => {
            let filter_bar = gpui_ui::v_flex().w_full().gap(px(metrics.spacing.xs))
                .p(px(metrics.spacing.sm))
                .rounded(px(tokens.radii.md))
                .border_aero(tokens.border_subtle)
                .bg_aero(tokens.surface_subtle)
                .child(gpui_ui::h_flex().w_full().flex_wrap().gap(px(metrics.spacing.xs))
                    .child(gpui_ui::adaptive_input_frame(tokens, metrics).rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(if state.filters.player_one.is_empty() { muted(format!("{}: {}", t("Databases.Player.One"), t("Common.All")), tokens, scale) } else { label(format!("{}: {}", t("Databases.Player.One"), state.filters.player_one), TextRole::Body, scale, tokens.ink) }))
                    .child(gpui_ui::adaptive_input_frame(tokens, metrics).rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(if state.filters.player_two.is_empty() { muted(format!("{}: {}", t("Databases.Player.Two"), t("Common.All")), tokens, scale) } else { label(format!("{}: {}", t("Databases.Player.Two"), state.filters.player_two), TextRole::Body, scale, tokens.ink) }))
                    .child(gpui_ui::adaptive_input_frame(tokens, metrics).rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(if state.filters.event.is_empty() { muted(format!("{}: {}", t("Databases.Game.Filters.TournamentEvent"), t("Common.All")), tokens, scale) } else { label(format!("{}: {}", t("Databases.Game.Filters.TournamentEvent"), state.filters.event), TextRole::Body, scale, tokens.ink) }))
                    .child(gpui_ui::adaptive_input_frame(tokens, metrics).rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(if state.filters.result.is_empty() { muted("Result: Any", tokens, scale) } else { label(format!("Result: {}", state.filters.result), TextRole::Body, scale, tokens.ink) }))
                    .child(gpui_ui::adaptive_input_frame(tokens, metrics).rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(if state.filters.sides.is_empty() { muted("Sides: Any", tokens, scale) } else { label(format!("Sides: {}", state.filters.sides), TextRole::Body, scale, tokens.ink) })))
                .child(gpui_ui::h_flex().w_full().flex_wrap().gap(px(metrics.spacing.xs))
                    .child(gpui_ui::adaptive_input_frame(tokens, metrics).rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(if state.filters.date_from.is_empty() { muted("Date from", tokens, scale) } else { label(state.filters.date_from.clone(), TextRole::Body, scale, tokens.ink) }))
                    .child(gpui_ui::adaptive_input_frame(tokens, metrics).rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(if state.filters.date_to.is_empty() { muted("Date to", tokens, scale) } else { label(state.filters.date_to.clone(), TextRole::Body, scale, tokens.ink) }))
                    .child(gpui_ui::adaptive_input_frame(tokens, metrics).rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(if state.filters.player_one_elo_min.is_empty() && state.filters.player_one_elo_max.is_empty() { muted("ELO range 1", tokens, scale) } else { label(format!("ELO1: {}-{}", state.filters.player_one_elo_min, state.filters.player_one_elo_max), TextRole::Body, scale, tokens.ink) }))
                    .child(gpui_ui::adaptive_input_frame(tokens, metrics).rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(if state.filters.player_two_elo_min.is_empty() && state.filters.player_two_elo_max.is_empty() { muted("ELO range 2", tokens, scale) } else { label(format!("ELO2: {}-{}", state.filters.player_two_elo_min, state.filters.player_two_elo_max), TextRole::Body, scale, tokens.ink) }))
                    .child(gpui_ui::adaptive_input_frame(tokens, metrics).rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(if state.filters.position_fen.is_empty() { muted("Position FEN", tokens, scale) } else { label(state.filters.position_fen.clone(), TextRole::Body, scale, tokens.ink).truncate() })))
                .child(gpui_ui::h_flex().w_full().items_center().gap(px(metrics.spacing.xs))
                    .child(action_button("db-filter-scoutfish", if state.filters.scoutfish_json.is_some() { t("Databases.Game.Filters.ScoutfishActive") } else { t("Databases.Game.Filters.AdvancedScoutfishSearch") }, if state.filters.scoutfish_json.is_some() { ButtonVariant::Light } else { ButtonVariant::Default }, DatabasesAction::OpenScoutfishModal, &on_action, tokens, metrics))
                    .child(action_button("db-filter-clear", t("Databases.Game.Filters.Clear"), ButtonVariant::Subtle, DatabasesAction::ClearFilters, &on_action, tokens, metrics))
                    .child(soft_count_pill(format!("{} games", state.games_total), tokens, metrics, scale)));

            let sort_headers = gpui_ui::h_flex().w_full().flex_wrap().gap(px(metrics.spacing.xs))
                .pb(px(metrics.spacing.xs))
                .border_b_1()
                .border_color(rgba(tokens.border_subtle))
                .child(render_sort_header("sort-date", t("Common.Date"), GameSortColumn::Date, state, &on_action, tokens, metrics))
                .child(render_sort_header("sort-white", t("Common.White"), GameSortColumn::White, state, &on_action, tokens, metrics))
                .child(render_sort_header("sort-black", t("Common.Black"), GameSortColumn::Black, state, &on_action, tokens, metrics))
                .child(render_sort_header("sort-result", t("Board.Analysis.Result"), GameSortColumn::Result, state, &on_action, tokens, metrics))
                .child(render_sort_header("sort-moves", t("Board.Analysis.Move"), GameSortColumn::Moves, state, &on_action, tokens, metrics))
                .child(render_sort_header("sort-event", t("Databases.Settings.Events"), GameSortColumn::Event, state, &on_action, tokens, metrics));

            let mut table = gpui_ui::v_flex().w_full().flex_1().min_h_0().gap(px(metrics.spacing.xs))
                .child(filter_bar).child(sort_headers);

            if let Some(err) = &state.error_message {
                table = table.child(badge(err.clone(), tokens.danger, tokens, metrics, scale));
            }
            if games.is_empty() {
                table = table.child(calm_empty_panel("Databases.Game.NoSelection", "Common.NoResults", tokens, metrics, scale));
            } else {
                for (i, g) in games.iter().enumerate() {
                    let selected = state.selected_game_id == Some(g.id);
                    let left = format!("{} - {}", g.white, g.black);
                    let right = format!("{} · {} · {} · #{}", g.result, g.date, g.event, g.id);
                    let row_bg = if selected { rgba(tokens.accent_soft) } else { gpui::rgba(0x0000_0000) };
                    let row_border = if selected { rgba(tokens.accent_border) } else { gpui::rgba(0x0000_0000) };
                    let cb = Rc::clone(&on_action);
                    let db_name = entry.name.clone();
                    table = table.child(
                        gpui_ui::h_flex().id(("game-row", i)).w_full().justify_between().items_center().gap(px(metrics.spacing.sm))
                            .px(px(metrics.spacing.md)).py(px(metrics.spacing.xs)).rounded(px(tokens.radii.md))
                            .border_1().border_color(row_border)
                            .bg(row_bg)
                            .cursor_pointer()
                            .hover(move |s| s.bg(rgba(tokens.hover)))
                            .on_click(move |_,_,_| { cb(DatabasesAction::Explore(db_name.clone())); })
                            .child(label(left, TextRole::Body, scale, tokens.ink).font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }).truncate())
                            .child(muted(right, tokens, scale))
                    );
                }
                // preview selected game
                if let Some(sel) = state.selected_game_id.and_then(|id| games.iter().find(|g| g.id == id)) {
                    table = table.child(gpui_ui::v_flex().w_full().gap(px(metrics.spacing.xxs)).p(px(metrics.spacing.md)).rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).bg_aero(tokens.surface_subtle)
                        .child(section_title("Preview", tokens, scale))
                        .child(muted(format!("{} vs {}  {}  {}", sel.white, sel.black, sel.result, sel.date), tokens, scale))
                        .child(div().font_mono().text_role(TextRole::Compact, scale).text_aero(tokens.ink_muted).child(if sel.pgn.is_empty() { "(no moves)".to_owned() } else { sel.pgn.clone() })));
                }
            }
            table = table.child(pagination_bar("games", state.games_page, state.games_page_size, state.games_total, &on_action, tokens, metrics, scale));
            table
        }
        DatabaseDetailTab::Players => {
            let mut list = gpui_ui::v_flex().w_full().flex_1().min_h_0().gap(px(metrics.spacing.xs));
            list = list.child(gpui_ui::h_flex().w_full().items_center().gap(px(metrics.spacing.xs))
                .child(gpui_ui::adaptive_input_frame(tokens, metrics).flex_1().rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(if state.players_search.is_empty() { muted("Search players", tokens, scale) } else { label(state.players_search.clone(), TextRole::Body, scale, tokens.ink).truncate() }))
                .child(soft_count_pill(format!("{} players", state.players_total), tokens, metrics, scale)));
            if let Some(detail) = &state.player_detail {
                list = list.child(card(tokens, metrics).w_full().rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(section_title(format!("Player: {}", detail.name), tokens, scale)).child(muted(format!("{} games", detail.total), tokens, scale)));
                for g in &detail.games {
                    list = list.child(row(tokens, metrics, format!("{} - {}", g.white, g.black), format!("{} · {}", g.result, g.date), scale));
                }
            }
            if players.is_empty() {
                list = list.child(calm_empty_panel("Databases.Player.NoPlayersFound", "Databases.Player.NoSelection", tokens, metrics, scale));
            } else {
                for (i,p) in players.iter().enumerate() {
                    let right = match p.elo { Some(elo) => format!("{elo} · {} games", p.games), None => format!("{} games", p.games) };
                    list = list.child(gpui_ui::h_flex().id(("player-row", i)).w_full().justify_between().items_center().gap(px(metrics.spacing.sm)).px(px(metrics.spacing.md)).py(px(metrics.spacing.xs)).rounded(px(tokens.radii.md))
                        .child(label(p.name.clone(), TextRole::Body, scale, tokens.ink).font_weight(FontWeight::MEDIUM).truncate())
                        .child(muted(right, tokens, scale)));
                }
            }
            list = list.child(pagination_bar("players", state.players_page, 50, state.players_total, &on_action, tokens, metrics, scale));
            list
        }
        DatabaseDetailTab::Tournaments => {
            let mut list = gpui_ui::v_flex().w_full().flex_1().min_h_0().gap(px(metrics.spacing.xs));
            list = list.child(gpui_ui::h_flex().w_full().items_center().gap(px(metrics.spacing.xs))
                .child(gpui_ui::adaptive_input_frame(tokens, metrics).flex_1().rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(if state.tournaments_search.is_empty() { muted("Search tournaments", tokens, scale) } else { label(state.tournaments_search.clone(), TextRole::Body, scale, tokens.ink).truncate() }))
                .child(soft_count_pill(format!("{} tournaments", state.tournaments_total), tokens, metrics, scale)));
            if let Some(detail) = &state.tournament_detail {
                list = list.child(card(tokens, metrics).w_full().rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(section_title(format!("Tournament: {}", detail.name), tokens, scale)).child(muted(format!("{} games", detail.total), tokens, scale)));
                for g in &detail.games {
                    list = list.child(row(tokens, metrics, format!("{} - {}", g.white, g.black), format!("{} · {}", g.result, g.date), scale));
                }
            }
            if tournaments.is_empty() {
                list = list.child(calm_empty_panel("Databases.Tournament.NoneFound", "Databases.Tournament.NoSelection", tokens, metrics, scale));
            } else {
                for (i,tr) in tournaments.iter().enumerate() {
                    let right = format!("{} · {}", tr.games, tr.date);
                    list = list.child(gpui_ui::h_flex().id(("tourn-row", i)).w_full().justify_between().items_center().gap(px(metrics.spacing.sm)).px(px(metrics.spacing.md)).py(px(metrics.spacing.xs)).rounded(px(tokens.radii.md))
                        .child(label(tr.name.clone(), TextRole::Body, scale, tokens.ink).font_weight(FontWeight::MEDIUM).truncate())
                        .child(muted(right, tokens, scale)));
                }
            }
            list = list.child(pagination_bar("tourn", state.tournaments_page, 50, state.tournaments_total, &on_action, tokens, metrics, scale));
            list
        }
        DatabaseDetailTab::Insights => {
            let resources = ::insights::SystemResources::detect();
            let config = ::insights::DatasetAnalysisConfig {
                database_file: entry.name.clone(),
                engine_id: String::new(),
                cores_per_analysis: 1,
                ram_per_analysis_mb: 256,
                parallel_analyses: 1,
                go_mode: ::insights::DatasetGoMode::Time(250),
                skip_already_analyzed: true,
                annotate_variations: false,
            };
            let feasibility = ::insights::check_feasibility(&config, &resources);
            let estimate = ::insights::estimate_dataset_analysis_time(
                insights.total_games as f64,
                40.0,
                &config.go_mode,
                config.parallel_analyses as f64,
                config.cores_per_analysis as f64,
            );
            let status_color = if !feasibility.errors.is_empty() { tokens.danger } else if !feasibility.warnings.is_empty() { tokens.warning } else { tokens.success };
            let status_label = if feasibility.ok { format!("{} · {}", t("DatasetAnalysis.Title"), estimate.formatted) } else { format!("{} · {}", t("DatasetAnalysis.Title"), t("Common.Error")) };
            let mut panel = gpui_ui::v_flex().w_full().flex_1().min_h_0().gap(px(metrics.spacing.sm))
                .child(mono_row(tokens, metrics, t("Insights.AllGames"), insights.total_games.to_string(), scale))
                .child(mono_row(tokens, metrics, t("Insights.AvgAccuracy"), insights.avg_accuracy.map(|a| format!("{a:.1}%")).unwrap_or_else(|| "—".to_owned()), scale))
                .child(gpui_ui::h_flex().w_full().gap(px(metrics.spacing.xs))
                    .child(badge(format!("{} {:.0}%", t("Common.White"), insights.white_win_pct), tokens.success, tokens, metrics, scale))
                    .child(soft_count_pill(format!("= {:.0}%", insights.draw_pct), tokens, metrics, scale))
                    .child(badge(format!("{} {:.0}%", t("Common.Black"), insights.black_win_pct), tokens.danger, tokens, metrics, scale)))
                .child(gpui_ui::v_flex().w_full().gap(px(metrics.spacing.xs)).p(px(metrics.spacing.md)).rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).bg_aero(tokens.surface_subtle)
                    .child(gpui_ui::h_flex().w_full().justify_between().items_center().gap(px(metrics.spacing.xs)).child(section_title(t("DatasetAnalysis.Title"), tokens, scale)).child(badge(status_label, status_color, tokens, metrics, scale)))
                    .child(mono_row(tokens, metrics, format!("{} / {}", format!("{}c", resources.cpu_cores), format!("{} MB", resources.usable_ram_mb)), format!("CPU {}% · RAM {}%", feasibility.cpu_utilization_pct, feasibility.ram_utilization_pct), scale))
                    .child(mono_row(tokens, metrics, t("Workbench.Positions"), estimate.total_positions.to_string(), scale)));
            for warning in &feasibility.warnings { panel = panel.child(badge(warning.clone(), tokens.warning, tokens, metrics, scale)); }
            for error in &feasibility.errors { panel = panel.child(badge(error.clone(), tokens.danger, tokens, metrics, scale)); }
            if !insights.top_openings.is_empty() {
                panel = panel.child(section_title(t("Insights.BestOpenings"), tokens, scale));
                for (opening, count) in &insights.top_openings { panel = panel.child(mono_row(tokens, metrics, opening.clone(), count.to_string(), scale)); }
            }
            panel
        }
    };

    let body_scroll = div()
        .id("db-view-body-scroll")
        .w_full()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(body);
    card(tokens, metrics)
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.sm))
        .flex_1().w_full().h_full().min_h_0().overflow_hidden().child(header).child(tab_bar).child(body_scroll)
}
pub fn render_add_database_modal(
    state: &DatabasesUiState,
    on_action: Rc<dyn Fn(DatabasesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let body = gpui_ui::v_flex().w_full().gap(px(metrics.spacing.sm))
        .child(muted(t("Databases.Add.ClickToSelectPGN"), tokens, scale))
        .child(gpui_ui::adaptive_input_frame(tokens, metrics).w_full().rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(if state.new_db_name.is_empty() { muted(t("Common.Name"), tokens, scale) } else { label(state.new_db_name.clone(), TextRole::Body, scale, tokens.ink).truncate() }))
        .child(gpui_ui::adaptive_input_frame(tokens, metrics).w_full().rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(if state.new_db_pgn_path.is_empty() { muted(t("Common.PGNFile"), tokens, scale) } else { label(state.new_db_pgn_path.clone(), TextRole::Body, scale, tokens.ink).truncate() }))
        .child(muted(t("Databases.Add.Title"), tokens, scale));

    let mut content = gpui_ui::v_flex().w_full().gap(px(metrics.spacing.md))
        .child(body);
    if let Some(err) = &state.new_db_error {
        content = content.child(badge(err.clone(), tokens.danger, tokens, metrics, scale));
    }
    let body_scroll = div()
        .id("db-add-modal-body")
        .w_full()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(content);

    let name = state.new_db_name.clone();
    let pgn = state.new_db_pgn_path.clone();
    let cb = Rc::clone(&on_action);
    card(tokens, metrics)
        .w_full()
        .max_h(px(680.0))
        .overflow_hidden()
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.md))
        .child(modal_header(t("Databases.Add.Title"), tokens, metrics, scale))
        .child(body_scroll)
        .child(modal_footer(tokens, metrics)
        .child(action_button("db-add-cancel", t("Common.Cancel"), ButtonVariant::Default, DatabasesAction::CloseModal, &on_action, tokens, metrics))
        .child(real_action_button("db-add-submit", t("Common.Add"), ButtonVariant::Filled, tokens, metrics, move || {
            // Local PGN import creates a .duckdb next to the PGN file.
            if !pgn.trim().is_empty() {
                let src = PathBuf::from(pgn.trim());
                let title = if name.trim().is_empty() { src.file_stem().and_then(|s| s.to_str()).unwrap_or("imported").to_owned() } else { name.trim().to_owned() };
                let dest = src.with_extension("duckdb");
                match db_bridge::create_db_from_pgn(&dest, &title, &[src.clone()]) {
                    Ok(_n) => cb(DatabasesAction::OpenDatabase(title)),
                    Err(_e) => cb(DatabasesAction::CloseModal),
                }
            } else {
                cb(DatabasesAction::CloseModal);
            }
        })))
}

pub fn render_confirm_delete_modal(
    state: &DatabasesUiState,
    _db_dir: &Path,
    on_action: Rc<dyn Fn(DatabasesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Option<Div> {
    let name = match &state.modal { DatabaseModal::ConfirmDelete { name } => name.clone(), _ => return None };
    let cb = Rc::clone(&on_action);
    let body = div()
        .id("db-del-modal-body")
        .w_full()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(muted(format!("Delete database '{}' ? This cannot be undone.", name), tokens, scale));
    Some(card(tokens, metrics)
        .w_full()
        .max_h(px(420.0))
        .overflow_hidden()
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.md))
        .child(modal_header(t("Common.Delete"), tokens, metrics, scale))
        .child(body)
        .child(modal_footer(tokens, metrics)
            .child(action_button("db-del-cancel", t("Common.Cancel"), ButtonVariant::Default, DatabasesAction::CloseModal, &on_action, tokens, metrics))
            .child(real_action_button("db-del-confirm", t("Common.Delete"), ButtonVariant::Filled, tokens, metrics, move || {
                cb(DatabasesAction::ConfirmDelete(name.clone()));
            }))))
}

pub fn render_scoutfish_modal(
    state: &DatabasesUiState,
    on_action: Rc<dyn Fn(DatabasesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let preview = build_scoutfish_json_preview(state);
    let mode_bar = gpui_ui::h_flex().w_full().gap(px(metrics.spacing.xs))
        .child(action_button("sf-mode-simple", "Simple", if state.scoutfish_mode == ScoutfishMode::Simple { ButtonVariant::Filled } else { ButtonVariant::Default }, DatabasesAction::SetScoutfishMode(ScoutfishMode::Simple), &on_action, tokens, metrics))
        .child(action_button("sf-mode-sequence", "Sequence", if state.scoutfish_mode == ScoutfishMode::Sequence { ButtonVariant::Filled } else { ButtonVariant::Default }, DatabasesAction::SetScoutfishMode(ScoutfishMode::Sequence), &on_action, tokens, metrics))
        .child(action_button("sf-mode-streak", t("Board.Practice.Streak"), if state.scoutfish_mode == ScoutfishMode::Streak { ButtonVariant::Filled } else { ButtonVariant::Default }, DatabasesAction::SetScoutfishMode(ScoutfishMode::Streak), &on_action, tokens, metrics));

    let mut rules_list = gpui_ui::v_flex().w_full().gap(px(metrics.spacing.xs));
    for (idx, cond) in state.scoutfish_conditions.iter().enumerate() {
        rules_list = rules_list.child(gpui_ui::h_flex().w_full().justify_between().gap(px(metrics.spacing.xs))
            .child(gpui_ui::adaptive_input_frame(tokens, metrics).flex_1().rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(label(format!("{} {} {}", cond.field, cond.operator, if cond.value.is_empty() { "(value)" } else { &cond.value }), TextRole::Body, scale, tokens.ink).truncate()))
            .child(action_button(("sf-remove", idx), t("Common.Remove"), ButtonVariant::Subtle, DatabasesAction::RemoveScoutfishCondition(idx), &on_action, tokens, metrics)));
    }

    let mut content = gpui_ui::v_flex().w_full().gap(px(metrics.spacing.md))
        .child(mode_bar)
        .child(muted("Fields: material / piece_count / moved / captured / result. Operators: = != > < >= <= contains.", tokens, scale))
        .child(rules_list)
        .child(gpui_ui::h_flex().w_full().gap(px(metrics.spacing.xs))
            .child(action_button("sf-add-rule", format!("+ {}", t("Common.Add")), ButtonVariant::Default, DatabasesAction::AddScoutfishCondition, &on_action, tokens, metrics))
            .child(action_button("sf-toggle-json", "JSON", if state.scoutfish_show_json { ButtonVariant::Light } else { ButtonVariant::Subtle }, DatabasesAction::ToggleScoutfishJsonPreview, &on_action, tokens, metrics)));

    if state.scoutfish_show_json {
        content = content.child(div().id("sf-json-preview").w_full().max_h(px(200.0)).overflow_y_scroll().p(px(metrics.spacing.sm)).rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).bg_aero(tokens.surface_subtle).font_mono().text_role(TextRole::Compact, scale).whitespace_normal().text_aero(tokens.ink_muted).child(preview.clone()));
    }

    let body_scroll = div()
        .id("sf-modal-body")
        .w_full()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(content);

    card(tokens, metrics)
        .w_full()
        .max_h(px(700.0))
        .overflow_hidden()
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.md))
        .child(modal_header(t("Databases.Game.Filters.AdvancedScoutfishSearch"), tokens, metrics, scale))
        .child(body_scroll)
        .child(modal_footer(tokens, metrics)
        .child(action_button("sf-cancel", t("Common.Cancel"), ButtonVariant::Default, DatabasesAction::CloseModal, &on_action, tokens, metrics))
        .child(action_button("sf-apply", t("Common.Apply"), ButtonVariant::Filled, DatabasesAction::ApplyScoutfishQuery(preview), &on_action, tokens, metrics)))
}
