//! Databases screen backed by pure `db::DatabaseFormat` inspection of the
//! configured databases directory. Opening/querying DuckDB runs off-thread
//! behind the `duckdb` feature.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use db::DatabaseFormat;
use gpui::{Div, FontWeight, div, prelude::*, px};
use ui::gpui_ui::{self, AeroStyleExt, ButtonVariant};
use ui::metrics::LayoutMetrics;
use ui::theme::ThemeTokens;
use ui::typography::{FontScale, TextRole};

use super::{badge, card, empty_state, label, mono_row, muted, rgba, row, section_title, t};

#[derive(Clone, Debug)]
pub struct DiscoveredDatabase {
    pub name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub format: DatabaseFormat,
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
        match self {
            Self::Asc => "▲",
            Self::Desc => "▼",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameFiltersState {
    pub player_one: String,
    pub player_two: String,
    pub player_one_elo: String,
    pub player_two_elo: String,
    pub event: String,
    pub result: String,
    pub date_from: String,
    pub date_to: String,
    pub position: String,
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
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum DatabaseModal {
    #[default]
    None,
    AddDatabase {
        tab: AddDatabaseTab,
    },
    Scoutfish,
    ConfirmDelete {
        name: String,
    },
    LucasSettings,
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
    pub new_db_name: String,
    pub new_db_pgn_path: String,
    pub new_db_url: String,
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
}

#[derive(Clone, Debug, Default)]
pub struct DatabasePlayerRow {
    pub id: i64,
    pub name: String,
    pub elo: Option<i64>,
    pub games: usize,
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

/// Scans `dir` non-recursively for `.duckdb` / `.db3` / `.sqlite` files and
/// classifies each by header magic without modifying or opening the database.
pub fn scan_databases_dir(dir: &Path) -> Vec<DiscoveredDatabase> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase());
        if !matches!(ext.as_deref(), Some("duckdb" | "db3" | "sqlite")) {
            continue;
        }
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let format = DatabaseFormat::detect_file(&path).unwrap_or(DatabaseFormat::Unknown);
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("database")
            .to_owned();
        found.push(DiscoveredDatabase {
            name,
            path,
            size_bytes,
            format,
        });
    }
    found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    found
}

fn format_label(format: DatabaseFormat) -> String {
    match format {
        DatabaseFormat::DuckDb => "DuckDB".to_owned(),
        DatabaseFormat::LegacySqlite => {
            format!("{} (SQLite)", t("Databases.Conversion.Required"))
        }
        DatabaseFormat::Unknown => t("Common.Unknown"),
    }
}

fn format_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.1}G", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if bytes >= 1024 * 1024 {
        format!("{:.1}M", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0}K", bytes as f64 / 1024.0)
    } else {
        bytes.to_string()
    }
}

fn build_scoutfish_json_preview(state: &DatabasesUiState) -> String {
    let mode = match state.scoutfish_mode {
        ScoutfishMode::Simple => "simple",
        ScoutfishMode::Sequence => "sequence",
        ScoutfishMode::Streak => "streak",
    };
    let rules: Vec<serde_json::Value> = state
        .scoutfish_conditions
        .iter()
        .map(|c| {
            serde_json::json!({
                "field": c.field,
                "op": c.operator,
                "value": c.value,
            })
        })
        .collect();
    serde_json::to_string_pretty(&serde_json::json!({
        "mode": mode,
        "rules": rules,
    }))
    .unwrap_or_else(|_| "{}".to_owned())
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
    gpui_ui::adaptive_button(id, text, variant, tokens, metrics).on_click(move |_, _, _| {
        cb(action.clone());
    })
}

fn filtered_databases<'a>(
    entries: &'a [DiscoveredDatabase],
    search: &str,
) -> Vec<&'a DiscoveredDatabase> {
    let needle = search.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return entries.iter().collect();
    }
    entries
        .iter()
        .filter(|entry| {
            entry.name.to_ascii_lowercase().contains(&needle)
                || entry
                    .path
                    .display()
                    .to_string()
                    .to_ascii_lowercase()
                    .contains(&needle)
                || format_label(entry.format)
                    .to_ascii_lowercase()
                    .contains(&needle)
        })
        .collect()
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
        .flex_1()
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(section_title(t("Workbench.Databases"), tokens, scale))
        .child(mono_row(
            tokens,
            metrics,
            t("SideBar.Databases"),
            entries.len().to_string(),
            scale,
        ));

    if entries.is_empty() {
        return panel.child(empty_state(
            "Databases.Empty.NoInstalled",
            "Databases.Empty.AddHint",
            tokens,
            metrics,
            scale,
        ));
    }

    for entry in &entries {
        let is_active = active_database == Some(entry.name.as_str());
        let name = if is_active {
            format!("▸ {}", entry.name)
        } else {
            entry.name.clone()
        };
        panel = panel.child(row(
            tokens,
            metrics,
            name,
            format!(
                "{} · {}",
                format_label(entry.format),
                format_size(entry.size_bytes)
            ),
            scale,
        ));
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

    let toolbar = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .gap(px(metrics.spacing.xs))
        .child(
            gpui_ui::adaptive_input_frame(tokens, metrics)
                .flex_1()
                .min_w_0()
                .child(if state.search.is_empty() {
                    muted(t("Common.Search"), tokens, scale)
                } else {
                    label(state.search.clone(), TextRole::Body, scale, tokens.ink).truncate()
                }),
        )
        .child(action_button(
            "db-open-folder",
            t("Common.OpenFolder"),
            ButtonVariant::Default,
            DatabasesAction::OpenFolder,
            &on_action,
            tokens,
            metrics,
        ))
        .child(action_button(
            "db-add-new",
            format!("+ {}", t("Common.AddNew")),
            ButtonVariant::Filled,
            DatabasesAction::OpenAddModal,
            &on_action,
            tokens,
            metrics,
        ));

    let mut panel = card(tokens, metrics)
        .flex_1()
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .child(section_title(t("Databases.Title"), tokens, scale))
                .child(muted(entries.len().to_string(), tokens, scale)),
        )
        .child(toolbar);

    if state.conversion_progress.in_progress {
        let label_text = match &state.conversion_progress.source_file_name {
            Some(name) => format!(
                "{}: {} ({}%)",
                t("Databases.Add.Convert"),
                name,
                state.conversion_progress.percent
            ),
            None => format!(
                "{} ({}%)",
                t("Databases.Add.Convert"),
                state.conversion_progress.percent
            ),
        };
        panel = panel.child(badge(
            label_text,
            tokens.warning,
            tokens,
            metrics,
            scale,
        ));
    }

    if filtered.is_empty() {
        let (title_key, detail_key) = if entries.is_empty() {
            ("Databases.Empty.NoInstalled", "Databases.Empty.AddHint")
        } else {
            ("Common.NoResults", "Databases.Empty.AddHint")
        };
        return panel.child(empty_state(title_key, detail_key, tokens, metrics, scale));
    }

    let hover = rgba(tokens.hover);
    let active_bg = rgba(tokens.accent_soft);
    let active_border = rgba(tokens.accent);
    let subtle_border = rgba(tokens.border);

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
        let row_card = gpui_ui::h_flex()
            .id(("db-row", idx))
            .w_full()
            .min_w_0()
            .justify_between()
            .gap(px(metrics.spacing.sm))
            .px(px(metrics.spacing.md))
            .py(px(metrics.spacing.sm))
            .rounded(px(tokens.radii.sm))
            .border_1()
            .border_color(if is_selected {
                active_border
            } else {
                subtle_border
            })
            .bg(if is_selected {
                active_bg
            } else {
                gpui::transparent_black()
            })
            .hover(move |s| s.bg(hover))
            .on_click(move |_, _, _| {
                cb_select(DatabasesAction::SelectDatabase(db_name.clone()));
            })
            .child(
                gpui_ui::v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(metrics.spacing.xxs))
                    .child(
                        label(entry.name.clone(), TextRole::Body, scale, tokens.ink)
                            .font_weight(if is_selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .truncate(),
                    )
                    .child(
                        gpui_ui::h_flex()
                            .gap(px(metrics.spacing.xs))
                            .child(badge(
                                format_label(entry.format),
                                format_color,
                                tokens,
                                metrics,
                                scale,
                            ))
                            .child(muted(format_size(entry.size_bytes), tokens, scale)),
                    ),
            )
            .child(
                gpui_ui::adaptive_button(
                    ("db-star", idx),
                    star_label,
                    if is_ref {
                        ButtonVariant::Light
                    } else {
                        ButtonVariant::Subtle
                    },
                    tokens,
                    metrics,
                )
                .on_click(move |_, _, _| {
                    cb_ref(DatabasesAction::ToggleReference(ref_name.clone()));
                }),
            );

        panel = panel.child(row_card);
    }

    panel
}

pub fn render_database_detail(
    db_dir: &Path,
    active_database: Option<&str>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let entries = scan_databases_dir(db_dir);
    let selected = active_database
        .and_then(|name| entries.iter().find(|e| e.name == name))
        .or_else(|| entries.first());

    let Some(entry) = selected else {
        return card(tokens, metrics)
            .flex_1()
            .w_full()
            .h_full()
            .min_h_0()
            .child(empty_state(
                "Databases.NoSelection",
                "Databases.Empty.NoInstalled",
                tokens,
                metrics,
                scale,
            ));
    };

    let format_color = match entry.format {
        DatabaseFormat::DuckDb => tokens.success,
        DatabaseFormat::LegacySqlite => tokens.warning,
        DatabaseFormat::Unknown => tokens.danger,
    };

    card(tokens, metrics)
        .flex_1()
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(section_title(entry.name.clone(), tokens, scale))
        .child(badge(
            format_label(entry.format),
            format_color,
            tokens,
            metrics,
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("Common.Size"),
            format_size(entry.size_bytes),
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("Settings.Directories"),
            entry.path.display().to_string(),
            scale,
        ))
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
    let selected = state
        .selected_id
        .as_deref()
        .and_then(|name| entries.iter().find(|e| e.name == name))
        .or_else(|| entries.first());

    let Some(entry) = selected else {
        return card(tokens, metrics)
            .flex_1()
            .w_full()
            .h_full()
            .min_h_0()
            .child(empty_state(
                "Databases.NoSelection",
                "Databases.Empty.AddHint",
                tokens,
                metrics,
                scale,
            ));
    };

    let is_ref = state.reference_id.as_deref() == Some(entry.name.as_str());
    let format_color = match entry.format {
        DatabaseFormat::DuckDb => tokens.success,
        DatabaseFormat::LegacySqlite => tokens.warning,
        DatabaseFormat::Unknown => tokens.danger,
    };

    let mut panel = card(tokens, metrics)
        .flex_1()
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .gap(px(metrics.spacing.sm))
                .child(section_title(entry.name.clone(), tokens, scale))
                .child(badge(
                    format_label(entry.format),
                    format_color,
                    tokens,
                    metrics,
                    scale,
                )),
        )
        .child(
            gpui_ui::h_flex()
                .w_full()
                .flex_wrap()
                .gap(px(metrics.spacing.xs))
                .child(action_button(
                    "db-detail-explore",
                    t("Databases.Settings.Explore"),
                    ButtonVariant::Filled,
                    DatabasesAction::Explore(entry.name.clone()),
                    &on_action,
                    tokens,
                    metrics,
                ))
                .child(action_button(
                    "db-detail-ref",
                    if is_ref {
                        format!("★ {}", t("Databases.Settings.ReferenceDatabase"))
                    } else {
                        format!("☆ {}", t("Databases.Settings.ReferenceDatabase"))
                    },
                    if is_ref {
                        ButtonVariant::Light
                    } else {
                        ButtonVariant::Default
                    },
                    DatabasesAction::ToggleReference(entry.name.clone()),
                    &on_action,
                    tokens,
                    metrics,
                ))
                .child(action_button(
                    "db-detail-add-games",
                    t("Databases.Settings.AddGames"),
                    ButtonVariant::Default,
                    DatabasesAction::AddGames(entry.name.clone()),
                    &on_action,
                    tokens,
                    metrics,
                ))
                .child(action_button(
                    "db-detail-export",
                    t("Databases.Settings.ExportPGN"),
                    ButtonVariant::Default,
                    DatabasesAction::ExportPgn(entry.name.clone()),
                    &on_action,
                    tokens,
                    metrics,
                ))
                .child(action_button(
                    "db-detail-delete",
                    t("Common.Delete"),
                    ButtonVariant::Subtle,
                    DatabasesAction::RequestDelete(entry.name.clone()),
                    &on_action,
                    tokens,
                    metrics,
                )),
        );

    if entry.format == DatabaseFormat::LegacySqlite {
        panel = panel.child(
            gpui_ui::v_flex()
                .w_full()
                .gap(px(metrics.spacing.xs))
                .p(px(metrics.spacing.sm))
                .rounded(px(tokens.radii.sm))
                .border_aero(tokens.warning)
                .bg_aero(tokens.surface_subtle)
                .child(badge(
                    t("Databases.Conversion.Required"),
                    tokens.warning,
                    tokens,
                    metrics,
                    scale,
                ))
                .child(muted(t("Databases.Conversion.Description"), tokens, scale))
                .child(action_button(
                    "db-detail-convert",
                    t("Databases.Conversion.Convert"),
                    ButtonVariant::Filled,
                    DatabasesAction::ConvertLegacy(entry.name.clone()),
                    &on_action,
                    tokens,
                    metrics,
                )),
        );
    }

    panel
        .child(mono_row(
            tokens,
            metrics,
            t("Common.Size"),
            format_size(entry.size_bytes),
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("Settings.Directories"),
            entry.path.display().to_string(),
            scale,
        ))
        .child(
            gpui_ui::v_flex()
                .w_full()
                .gap(px(metrics.spacing.xs))
                .pt(px(metrics.spacing.sm))
                .child(section_title(
                    t("Databases.Settings.AdvancedTools"),
                    tokens,
                    scale,
                ))
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .flex_wrap()
                        .gap(px(metrics.spacing.xs))
                        .child(action_button(
                            "db-tool-merge",
                            t("Databases.Settings.MergePlayers"),
                            ButtonVariant::Default,
                            DatabasesAction::MergePlayers(entry.name.clone()),
                            &on_action,
                            tokens,
                            metrics,
                        ))
                        .child(action_button(
                            "db-tool-dedup",
                            t("Databases.Settings.RemoveDup"),
                            ButtonVariant::Default,
                            DatabasesAction::RemoveDuplicates(entry.name.clone()),
                            &on_action,
                            tokens,
                            metrics,
                        ))
                        .child(action_button(
                            "db-tool-empty",
                            t("Databases.Settings.RemoveEmpty"),
                            ButtonVariant::Default,
                            DatabasesAction::RemoveEmptyGames(entry.name.clone()),
                            &on_action,
                            tokens,
                            metrics,
                        ))
                        .child(action_button(
                            "db-tool-compact",
                            t("Databases.Settings.Compact"),
                            ButtonVariant::Default,
                            DatabasesAction::CompactDatabase(entry.name.clone()),
                            &on_action,
                            tokens,
                            metrics,
                        ))
                        .child(action_button(
                            "db-tool-scoutfish",
                            t("Databases.Game.Filters.AdvancedScoutfishSearch"),
                            ButtonVariant::Light,
                            DatabasesAction::OpenScoutfishModal,
                            &on_action,
                            tokens,
                            metrics,
                        ))
                        .child(action_button(
                            "db-tool-lucas",
                            t("Common.GeneralSettings"),
                            ButtonVariant::Subtle,
                            DatabasesAction::OpenLucasSettings,
                            &on_action,
                            tokens,
                            metrics,
                        )),
                ),
        )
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
    let title = if state.filters.sort_column == column {
        format!("{text} {}", state.filters.sort_direction.glyph())
    } else {
        text
    };
    action_button(
        id,
        title,
        if state.filters.sort_column == column {
            ButtonVariant::Light
        } else {
            ButtonVariant::Subtle
        },
        DatabasesAction::ToggleSort(column),
        on_action,
        tokens,
        metrics,
    )
}

/// Full `DatabaseView` with Back button and 4 tabs: Games, Players,
/// Tournaments, and Insights.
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
    let header = gpui_ui::h_flex()
        .w_full()
        .gap(px(metrics.spacing.sm))
        .child(action_button(
            "db-view-back",
            format!("← {}", t("Common.Back")),
            ButtonVariant::Default,
            DatabasesAction::BackToList,
            &on_action,
            tokens,
            metrics,
        ))
        .child(section_title(entry.name.clone(), tokens, scale))
        .child(badge(
            format_label(entry.format),
            tokens.accent,
            tokens,
            metrics,
            scale,
        ));

    let tabs = [
        (DatabaseDetailTab::Games, t("Common.Games"), "db-tab-games"),
        (
            DatabaseDetailTab::Players,
            t("Databases.Card.Players"),
            "db-tab-players",
        ),
        (
            DatabaseDetailTab::Tournaments,
            t("Databases.Settings.Events"),
            "db-tab-tournaments",
        ),
        (
            DatabaseDetailTab::Insights,
            t("Insights.All"),
            "db-tab-insights",
        ),
    ];

    let mut tab_bar = gpui_ui::h_flex().w_full().gap(px(metrics.spacing.xs));
    for (tab, title, id) in tabs {
        tab_bar = tab_bar.child(action_button(
            id,
            title,
            if state.detail_tab == tab {
                ButtonVariant::Filled
            } else {
                ButtonVariant::Default
            },
            DatabasesAction::SetDetailTab(tab),
            &on_action,
            tokens,
            metrics,
        ));
    }

    let body = match state.detail_tab {
        DatabaseDetailTab::Games => {
            let filter_bar = gpui_ui::h_flex()
                .w_full()
                .flex_wrap()
                .gap(px(metrics.spacing.xs))
                .child(badge(
                    format!(
                        "{}: {}",
                        t("Databases.Player.One"),
                        if state.filters.player_one.is_empty() {
                            t("Common.All")
                        } else {
                            state.filters.player_one.clone()
                        }
                    ),
                    tokens.ink_muted,
                    tokens,
                    metrics,
                    scale,
                ))
                .child(badge(
                    format!(
                        "{}: {}",
                        t("Databases.Player.Two"),
                        if state.filters.player_two.is_empty() {
                            t("Common.All")
                        } else {
                            state.filters.player_two.clone()
                        }
                    ),
                    tokens.ink_muted,
                    tokens,
                    metrics,
                    scale,
                ))
                .child(badge(
                    format!(
                        "{}: {}",
                        t("Databases.Game.Filters.TournamentEvent"),
                        if state.filters.event.is_empty() {
                            t("Common.All")
                        } else {
                            state.filters.event.clone()
                        }
                    ),
                    tokens.ink_muted,
                    tokens,
                    metrics,
                    scale,
                ))
                .child(action_button(
                    "db-filter-scoutfish",
                    if state.filters.scoutfish_json.is_some() {
                        t("Databases.Game.Filters.ScoutfishActive")
                    } else {
                        t("Databases.Game.Filters.AdvancedScoutfishSearch")
                    },
                    if state.filters.scoutfish_json.is_some() {
                        ButtonVariant::Light
                    } else {
                        ButtonVariant::Default
                    },
                    DatabasesAction::OpenScoutfishModal,
                    &on_action,
                    tokens,
                    metrics,
                ))
                .child(action_button(
                    "db-filter-clear",
                    t("Databases.Game.Filters.Clear"),
                    ButtonVariant::Subtle,
                    DatabasesAction::ClearFilters,
                    &on_action,
                    tokens,
                    metrics,
                ));

            let sort_headers = gpui_ui::h_flex()
                .w_full()
                .gap(px(metrics.spacing.xs))
                .child(render_sort_header(
                    "sort-date",
                    t("Common.Date"),
                    GameSortColumn::Date,
                    state,
                    &on_action,
                    tokens,
                    metrics,
                ))
                .child(render_sort_header(
                    "sort-white",
                    t("Common.White"),
                    GameSortColumn::White,
                    state,
                    &on_action,
                    tokens,
                    metrics,
                ))
                .child(render_sort_header(
                    "sort-black",
                    t("Common.Black"),
                    GameSortColumn::Black,
                    state,
                    &on_action,
                    tokens,
                    metrics,
                ))
                .child(render_sort_header(
                    "sort-result",
                    t("Board.Analysis.Result"),
                    GameSortColumn::Result,
                    state,
                    &on_action,
                    tokens,
                    metrics,
                ))
                .child(render_sort_header(
                    "sort-moves",
                    t("Board.Analysis.Move"),
                    GameSortColumn::Moves,
                    state,
                    &on_action,
                    tokens,
                    metrics,
                ))
                .child(render_sort_header(
                    "sort-event",
                    t("Databases.Settings.Events"),
                    GameSortColumn::Event,
                    state,
                    &on_action,
                    tokens,
                    metrics,
                ));

            let mut table = gpui_ui::v_flex()
                .w_full()
                .flex_1()
                .min_h_0()
                .gap(px(metrics.spacing.xs))
                .child(filter_bar)
                .child(sort_headers);

            if games.is_empty() {
                table = table.child(empty_state(
                    "Databases.Game.NoSelection",
                    "Common.NoResults",
                    tokens,
                    metrics,
                    scale,
                ));
            } else {
                for g in games {
                    let left = format!("{} - {}", g.white, g.black);
                    let right = format!("{} · {} · {}", g.result, g.date, g.event);
                    table = table.child(row(tokens, metrics, left, right, scale));
                }
            }
            table
        }
        DatabaseDetailTab::Players => {
            let mut list = gpui_ui::v_flex()
                .w_full()
                .flex_1()
                .min_h_0()
                .gap(px(metrics.spacing.xs));
            if players.is_empty() {
                list = list.child(empty_state(
                    "Databases.Player.NoPlayersFound",
                    "Databases.Player.NoSelection",
                    tokens,
                    metrics,
                    scale,
                ));
            } else {
                for p in players {
                    let right = match p.elo {
                        Some(elo) => format!("{elo} · {}", p.games),
                        None => p.games.to_string(),
                    };
                    list = list.child(mono_row(tokens, metrics, p.name.clone(), right, scale));
                }
            }
            list
        }
        DatabaseDetailTab::Tournaments => {
            let mut list = gpui_ui::v_flex()
                .w_full()
                .flex_1()
                .min_h_0()
                .gap(px(metrics.spacing.xs));
            if tournaments.is_empty() {
                list = list.child(empty_state(
                    "Databases.Tournament.NoneFound",
                    "Databases.Tournament.NoSelection",
                    tokens,
                    metrics,
                    scale,
                ));
            } else {
                for tr in tournaments {
                    let right = format!("{} · {}", tr.games, tr.date);
                    list = list.child(mono_row(tokens, metrics, tr.name.clone(), right, scale));
                }
            }
            list
        }
        DatabaseDetailTab::Insights => {
            let mut panel = gpui_ui::v_flex()
                .w_full()
                .flex_1()
                .min_h_0()
                .gap(px(metrics.spacing.sm))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Insights.AllGames"),
                    insights.total_games.to_string(),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Insights.AvgAccuracy"),
                    insights
                        .avg_accuracy
                        .map(|a| format!("{a:.1}%"))
                        .unwrap_or_else(|| "—".to_owned()),
                    scale,
                ))
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .gap(px(metrics.spacing.xs))
                        .child(badge(
                            format!("{} {:.0}%", t("Common.White"), insights.white_win_pct),
                            tokens.success,
                            tokens,
                            metrics,
                            scale,
                        ))
                        .child(badge(
                            format!("= {:.0}%", insights.draw_pct),
                            tokens.ink_muted,
                            tokens,
                            metrics,
                            scale,
                        ))
                        .child(badge(
                            format!("{} {:.0}%", t("Common.Black"), insights.black_win_pct),
                            tokens.danger,
                            tokens,
                            metrics,
                            scale,
                        )),
                );

            if !insights.top_openings.is_empty() {
                panel = panel.child(section_title(t("Insights.BestOpenings"), tokens, scale));
                for (opening, count) in &insights.top_openings {
                    panel = panel.child(mono_row(
                        tokens,
                        metrics,
                        opening.clone(),
                        count.to_string(),
                        scale,
                    ));
                }
            }
            panel
        }
    };

    card(tokens, metrics)
        .flex_1()
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(header)
        .child(tab_bar)
        .child(body)
}

pub fn render_add_database_modal(
    state: &DatabasesUiState,
    on_action: Rc<dyn Fn(DatabasesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let active_tab = match state.modal {
        DatabaseModal::AddDatabase { tab } => tab,
        _ => AddDatabaseTab::Web,
    };

    let tab_bar = gpui_ui::h_flex()
        .w_full()
        .gap(px(metrics.spacing.xs))
        .child(action_button(
            "db-add-tab-web",
            t("Databases.Add.Web"),
            if active_tab == AddDatabaseTab::Web {
                ButtonVariant::Filled
            } else {
                ButtonVariant::Default
            },
            DatabasesAction::SetAddTab(AddDatabaseTab::Web),
            &on_action,
            tokens,
            metrics,
        ))
        .child(action_button(
            "db-add-tab-local",
            t("Common.Local"),
            if active_tab == AddDatabaseTab::LocalPgn {
                ButtonVariant::Filled
            } else {
                ButtonVariant::Default
            },
            DatabasesAction::SetAddTab(AddDatabaseTab::LocalPgn),
            &on_action,
            tokens,
            metrics,
        ));

    let body = match active_tab {
        AddDatabaseTab::Web => gpui_ui::v_flex()
            .w_full()
            .gap(px(metrics.spacing.xs))
            .child(muted(t("Databases.Add.Web"), tokens, scale))
            .child(gpui_ui::adaptive_input_frame(tokens, metrics).w_full().child(
                if state.new_db_url.is_empty() {
                    muted(t("Import.GameURL"), tokens, scale)
                } else {
                    label(state.new_db_url.clone(), TextRole::Body, scale, tokens.ink).truncate()
                },
            )),
        AddDatabaseTab::LocalPgn => gpui_ui::v_flex()
            .w_full()
            .gap(px(metrics.spacing.xs))
            .child(muted(t("Databases.Add.ClickToSelectPGN"), tokens, scale))
            .child(gpui_ui::adaptive_input_frame(tokens, metrics).w_full().child(
                if state.new_db_name.is_empty() {
                    muted(t("Common.Name"), tokens, scale)
                } else {
                    label(state.new_db_name.clone(), TextRole::Body, scale, tokens.ink).truncate()
                },
            ))
            .child(gpui_ui::adaptive_input_frame(tokens, metrics).w_full().child(
                if state.new_db_pgn_path.is_empty() {
                    muted(t("Common.PGNFile"), tokens, scale)
                } else {
                    label(
                        state.new_db_pgn_path.clone(),
                        TextRole::Body,
                        scale,
                        tokens.ink,
                    )
                    .truncate()
                },
            )),
    };

    card(tokens, metrics)
        .w_full()
        .gap(px(metrics.spacing.sm))
        .child(section_title(t("Databases.Add.Title"), tokens, scale))
        .child(tab_bar)
        .child(body)
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_end()
                .gap(px(metrics.spacing.xs))
                .child(action_button(
                    "db-add-cancel",
                    t("Common.Cancel"),
                    ButtonVariant::Default,
                    DatabasesAction::CloseModal,
                    &on_action,
                    tokens,
                    metrics,
                ))
                .child(action_button(
                    "db-add-submit",
                    t("Common.Add"),
                    ButtonVariant::Filled,
                    DatabasesAction::CloseModal,
                    &on_action,
                    tokens,
                    metrics,
                )),
        )
}

pub fn render_scoutfish_modal(
    state: &DatabasesUiState,
    on_action: Rc<dyn Fn(DatabasesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let preview = build_scoutfish_json_preview(state);

    let mode_bar = gpui_ui::h_flex()
        .w_full()
        .gap(px(metrics.spacing.xs))
        .child(action_button(
            "sf-mode-simple",
            "Simple",
            if state.scoutfish_mode == ScoutfishMode::Simple {
                ButtonVariant::Filled
            } else {
                ButtonVariant::Default
            },
            DatabasesAction::SetScoutfishMode(ScoutfishMode::Simple),
            &on_action,
            tokens,
            metrics,
        ))
        .child(action_button(
            "sf-mode-sequence",
            "Sequence",
            if state.scoutfish_mode == ScoutfishMode::Sequence {
                ButtonVariant::Filled
            } else {
                ButtonVariant::Default
            },
            DatabasesAction::SetScoutfishMode(ScoutfishMode::Sequence),
            &on_action,
            tokens,
            metrics,
        ))
        .child(action_button(
            "sf-mode-streak",
            t("Board.Practice.Streak"),
            if state.scoutfish_mode == ScoutfishMode::Streak {
                ButtonVariant::Filled
            } else {
                ButtonVariant::Default
            },
            DatabasesAction::SetScoutfishMode(ScoutfishMode::Streak),
            &on_action,
            tokens,
            metrics,
        ));

    let mut rules_list = gpui_ui::v_flex()
        .w_full()
        .gap(px(metrics.spacing.xs));
    for (idx, cond) in state.scoutfish_conditions.iter().enumerate() {
        rules_list = rules_list.child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .gap(px(metrics.spacing.xs))
                .child(muted(
                    format!("{} {} {}", cond.field, cond.operator, cond.value),
                    tokens,
                    scale,
                ))
                .child(action_button(
                    ("sf-remove", idx),
                    t("Common.Remove"),
                    ButtonVariant::Subtle,
                    DatabasesAction::RemoveScoutfishCondition(idx),
                    &on_action,
                    tokens,
                    metrics,
                )),
        );
    }

    let mut modal = card(tokens, metrics)
        .w_full()
        .gap(px(metrics.spacing.sm))
        .child(section_title(
            t("Databases.Game.Filters.AdvancedScoutfishSearch"),
            tokens,
            scale,
        ))
        .child(mode_bar)
        .child(rules_list)
        .child(
            gpui_ui::h_flex()
                .w_full()
                .gap(px(metrics.spacing.xs))
                .child(action_button(
                    "sf-add-rule",
                    format!("+ {}", t("Common.Add")),
                    ButtonVariant::Default,
                    DatabasesAction::AddScoutfishCondition,
                    &on_action,
                    tokens,
                    metrics,
                ))
                .child(action_button(
                    "sf-toggle-json",
                    "JSON",
                    if state.scoutfish_show_json {
                        ButtonVariant::Light
                    } else {
                        ButtonVariant::Subtle
                    },
                    DatabasesAction::ToggleScoutfishJsonPreview,
                    &on_action,
                    tokens,
                    metrics,
                )),
        );

    if state.scoutfish_show_json {
        modal = modal.child(
            div()
                .w_full()
                .p(px(metrics.spacing.sm))
                .rounded(px(tokens.radii.sm))
                .border_aero(tokens.border)
                .bg_aero(tokens.surface_subtle)
                .font_mono()
                .text_role(TextRole::Compact, scale)
                .text_aero(tokens.ink_muted)
                .child(preview.clone()),
        );
    }

    modal.child(
        gpui_ui::h_flex()
            .w_full()
            .justify_end()
            .gap(px(metrics.spacing.xs))
            .child(action_button(
                "sf-cancel",
                t("Common.Cancel"),
                ButtonVariant::Default,
                DatabasesAction::CloseModal,
                &on_action,
                tokens,
                metrics,
            ))
            .child(action_button(
                "sf-apply",
                t("Common.Search"),
                ButtonVariant::Filled,
                DatabasesAction::ApplyScoutfishQuery(preview),
                &on_action,
                tokens,
                metrics,
            )),
    )
}

pub fn render_databases_modal(
    state: &DatabasesUiState,
    on_action: Rc<dyn Fn(DatabasesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Option<Div> {
    match &state.modal {
        DatabaseModal::None => None,
        DatabaseModal::AddDatabase { .. } => {
            Some(render_add_database_modal(state, on_action, tokens, metrics, scale))
        }
        DatabaseModal::Scoutfish => {
            Some(render_scoutfish_modal(state, on_action, tokens, metrics, scale))
        }
        DatabaseModal::ConfirmDelete { name } => Some(
            card(tokens, metrics)
                .w_full()
                .gap(px(metrics.spacing.sm))
                .child(section_title(t("Databases.Delete.Title"), tokens, scale))
                .child(muted(t("Databases.Delete.Message"), tokens, scale))
                .child(muted(name.clone(), tokens, scale))
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .justify_end()
                        .gap(px(metrics.spacing.xs))
                        .child(action_button(
                            "db-del-cancel",
                            t("Common.Cancel"),
                            ButtonVariant::Default,
                            DatabasesAction::CloseModal,
                            &on_action,
                            tokens,
                            metrics,
                        ))
                        .child(action_button(
                            "db-del-confirm",
                            t("Common.Delete"),
                            ButtonVariant::Filled,
                            DatabasesAction::ConfirmDelete(name.clone()),
                            &on_action,
                            tokens,
                            metrics,
                        )),
                ),
        ),
        DatabaseModal::LucasSettings => {
            let mut body = card(tokens, metrics)
                .w_full()
                .gap(px(metrics.spacing.sm))
                .child(section_title(t("Common.GeneralSettings"), tokens, scale));
            if state.lucas_settings.is_empty() {
                body = body.child(muted(t("Common.NoResults"), tokens, scale));
            } else {
                for item in &state.lucas_settings {
                    body = body.child(muted(item.clone(), tokens, scale));
                }
            }
            Some(body.child(
                gpui_ui::h_flex().w_full().justify_end().child(action_button(
                    "db-lucas-close",
                    t("Common.Close"),
                    ButtonVariant::Default,
                    DatabasesAction::CloseModal,
                    &on_action,
                    tokens,
                    metrics,
                )),
            ))
        }
    }
}
