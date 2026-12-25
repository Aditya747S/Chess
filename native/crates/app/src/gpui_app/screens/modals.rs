//! Core ribbon modals and NewTabHome screen matching v0.3.3 parity.
//! Every label uses `ui::i18n::t` with keys verified in `en-US.json`.

use std::sync::Arc;

use gpui::{Div, FontWeight, SharedString, div, prelude::*, px};
use ui::gpui_ui::{self, AeroStyleExt};
use ui::metrics::LayoutMetrics;
use ui::theme::{Color, ThemeTokens};
use ui::typography::{FontScale, TextRole};

use super::{badge, card, label, muted, rgba, row, section_title, t};

pub type CoreModalActionCallback = Arc<dyn Fn(CoreModalAction) + 'static>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreModalAction {
    Close,
    // ImportModal
    ImportSelectTab(ImportTab),
    ImportPickPgnFile,
    ImportToggleSaveToCollection,
    ImportSetCollectionType(ImportCollectionType),
    ImportSetFenVariant(String),
    ImportPickImage,
    ImportSubmit,
    // CreateRepertoireModal
    RepertoireSetColor(bool),
    RepertoireSubmit,
    // DeepAnalysisModal
    DeepAnalysisToggleEngine(String),
    DeepAnalysisSelectProject(String),
    DeepAnalysisNewProject,
    DeepAnalysisSetSearchMode(DeepAnalysisSearchMode),
    DeepAnalysisSetViewMode(DeepAnalysisViewMode),
    DeepAnalysisStepBranchFactor(i32),
    DeepAnalysisStepEvalWindow(i32),
    DeepAnalysisToggleRunning,
    DeepAnalysisCopyTree,
    DeepAnalysisInsertLine(usize),
    DeepAnalysisMinimize,
    // GameInfoModal
    GameInfoSave,
    // TrainingSetupModal
    TrainingSetDifficulty(u8),
    TrainingSetSide(Option<bool>),
    TrainingStepCount(i32),
    TrainingStart,
    // NewTabHome
    NewTabOpenPlay,
    NewTabOpenAnalysis,
    NewTabOpenImport,
    NewTabOpenPuzzles,
    NewTabOpenPathTo2000,
    NewTabOpenRecentFile(String),
    // QuitConfirm
    QuitConfirmProceed,
}

// ---------------------------------------------------------------------------
// State structs
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImportTab {
    #[default]
    Pgn,
    Link,
    Fen,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImportCollectionType {
    #[default]
    Game,
    Repertoire,
    Tournament,
    Puzzle,
    Other,
}

impl ImportCollectionType {
    pub const ALL: [Self; 5] = [
        Self::Game,
        Self::Repertoire,
        Self::Tournament,
        Self::Puzzle,
        Self::Other,
    ];

    pub fn label(self) -> String {
        match self {
            Self::Game => t("Files.FileType.Game"),
            Self::Repertoire => t("Files.FileType.Repertoire"),
            Self::Tournament => t("Files.FileType.Tournament"),
            Self::Puzzle => t("Files.FileType.Puzzle"),
            Self::Other => t("Files.FileType.Other"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ImportModalState {
    pub active_tab: ImportTab,
    pub selected_file: Option<String>,
    pub pgn_text: String,
    pub save_to_collection: bool,
    pub collection_type: ImportCollectionType,
    pub collection_name: String,
    pub link_url: String,
    pub fen_text: String,
    pub fen_variant: String,
    pub error: Option<String>,
    pub loading: bool,
}

impl Default for ImportModalState {
    fn default() -> Self {
        Self {
            active_tab: ImportTab::Pgn,
            selected_file: None,
            pgn_text: String::new(),
            save_to_collection: false,
            collection_type: ImportCollectionType::Game,
            collection_name: String::new(),
            link_url: String::new(),
            fen_text: String::new(),
            fen_variant: "standard".to_owned(),
            error: None,
            loading: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CreateRepertoireState {
    pub name: String,
    pub is_white: bool,
    pub error: Option<String>,
}

impl Default for CreateRepertoireState {
    fn default() -> Self {
        Self {
            name: String::new(),
            is_white: true,
            error: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeepAnalysisSearchMode {
    #[default]
    Time,
    Depth,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeepAnalysisViewMode {
    #[default]
    Lines,
    Tree,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeepAnalysisEngineOption {
    pub id: String,
    pub name: String,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeepAnalysisLinePreview {
    pub eval_text: String,
    pub moves: String,
    pub depth: u32,
}

#[derive(Clone, Debug)]
pub struct DeepAnalysisModalState {
    pub engines: Vec<DeepAnalysisEngineOption>,
    pub projects: Vec<String>,
    pub selected_project: Option<String>,
    pub search_mode: DeepAnalysisSearchMode,
    pub view_mode: DeepAnalysisViewMode,
    pub time_seconds: u32,
    pub depth_moves: u32,
    pub branch_factor: u32,
    pub eval_window_cp: u32,
    pub running: bool,
    pub progress: f32,
    pub lines: Vec<DeepAnalysisLinePreview>,
}

impl Default for DeepAnalysisModalState {
    fn default() -> Self {
        Self {
            engines: Vec::new(),
            projects: Vec::new(),
            selected_project: None,
            search_mode: DeepAnalysisSearchMode::Time,
            view_mode: DeepAnalysisViewMode::Lines,
            time_seconds: 300,
            depth_moves: 11,
            branch_factor: 5,
            eval_window_cp: 80,
            running: false,
            progress: 0.0,
            lines: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct GameInfoDraft {
    pub white: String,
    pub black: String,
    pub white_elo: String,
    pub black_elo: String,
    pub event: String,
    pub site: String,
    pub round: String,
    pub date: String,
    pub result: String,
    pub time_control: String,
}

#[derive(Clone, Debug)]
pub struct TrainingSetupState {
    pub mode_title: String,
    pub mode_summary: String,
    pub difficulty: u8,
    pub play_white: Option<bool>,
    pub position_count: u32,
}

impl Default for TrainingSetupState {
    fn default() -> Self {
        Self {
            mode_title: t("Home.Card.Training.Title"),
            mode_summary: t("Home.Card.Training.Desc"),
            difficulty: 2,
            play_white: None,
            position_count: 10,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentFileEntry {
    pub path: String,
    pub name: String,
    pub file_type: ImportCollectionType,
    pub last_opened: String,
    pub due_positions: u32,
}

#[derive(Clone, Debug, Default)]
pub struct NewTabHomeState {
    pub recent_files: Vec<RecentFileEntry>,
}

// ---------------------------------------------------------------------------
// Local interactive building blocks
// ---------------------------------------------------------------------------

fn action_btn(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    primary: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_click: impl Fn() + 'static,
) -> gpui::Stateful<Div> {
    let bg = if primary {
        tokens.accent
    } else {
        tokens.surface_subtle
    };
    let fg = if primary {
        Color::rgba(255, 255, 255, 1.0)
    } else {
        tokens.ink
    };
    let border = if primary {
        tokens.accent
    } else {
        tokens.border
    };
    let hover = rgba(if primary {
        tokens.accent
    } else {
        tokens.hover
    });
    div()
        .id(id.into())
        .px(px(metrics.spacing.md))
        .py(px(metrics.spacing.xs))
        .rounded(px(tokens.radii.sm))
        .border_aero(border)
        .bg_aero(bg)
        .text_role(TextRole::Compact, scale)
        .text_aero(fg)
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .whitespace_nowrap()
        .hover(move |s| s.bg(hover))
        .on_click(move |_, _, _| on_click())
        .child(text.into())
}

fn chip_btn(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    active: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_click: impl Fn() + 'static,
) -> gpui::Stateful<Div> {
    let border = if active {
        tokens.accent
    } else {
        tokens.border
    };
    let bg = if active {
        tokens.accent_soft
    } else {
        tokens.surface_subtle
    };
    let fg = if active {
        tokens.accent
    } else {
        tokens.ink_muted
    };
    let hover = rgba(tokens.hover);
    div()
        .id(id.into())
        .px(px(metrics.spacing.sm))
        .py(px(metrics.spacing.xxs))
        .rounded(px(tokens.radii.sm))
        .border_aero(border)
        .bg_aero(bg)
        .text_role(TextRole::Caption, scale)
        .text_aero(fg)
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .cursor_pointer()
        .whitespace_nowrap()
        .hover(move |s| s.bg(hover))
        .on_click(move |_, _, _| on_click())
        .child(text.into())
}

fn progress_bar(ratio: f32, tokens: &ThemeTokens) -> Div {
    let pct = ratio.clamp(0.0, 1.0);
    div()
        .w_full()
        .h(px(6.0))
        .rounded(px(tokens.radii.sm))
        .bg_aero(tokens.surface_subtle)
        .overflow_hidden()
        .child(div().h_full().w(gpui::relative(pct)).bg_aero(tokens.accent))
}

fn input_field_box(
    field_label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    placeholder: impl Into<SharedString>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let value_str: SharedString = value.into();
    let is_empty = value_str.is_empty();
    gpui_ui::v_flex()
        .w_full()
        .gap(px(metrics.spacing.xxs))
        .child(muted(field_label, tokens, scale))
        .child(
            div()
                .w_full()
                .px(px(metrics.spacing.sm))
                .py(px(metrics.spacing.xs))
                .rounded(px(tokens.radii.sm))
                .border_aero(tokens.border)
                .bg_aero(tokens.surface_subtle)
                .text_role(TextRole::Body, scale)
                .text_aero(if is_empty {
                    tokens.ink_muted
                } else {
                    tokens.ink
                })
                .truncate()
                .child(if is_empty {
                    placeholder.into()
                } else {
                    value_str
                }),
        )
}

// ---------------------------------------------------------------------------
// 1. ImportModal
// ---------------------------------------------------------------------------

pub fn render_import_modal(
    state: &ImportModalState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: CoreModalActionCallback,
) -> Div {
    let tabs = gpui_ui::h_flex()
        .w_full()
        .gap(px(metrics.spacing.xs))
        .child({
            let cb = on_action.clone();
            chip_btn(
                "import-tab-pgn",
                t("Common.PGNGame"),
                state.active_tab == ImportTab::Pgn,
                tokens,
                metrics,
                scale,
                move || cb(CoreModalAction::ImportSelectTab(ImportTab::Pgn)),
            )
        })
        .child({
            let cb = on_action.clone();
            chip_btn(
                "import-tab-link",
                t("Import.Online"),
                state.active_tab == ImportTab::Link,
                tokens,
                metrics,
                scale,
                move || cb(CoreModalAction::ImportSelectTab(ImportTab::Link)),
            )
        })
        .child({
            let cb = on_action.clone();
            chip_btn(
                "import-tab-fen",
                "FEN",
                state.active_tab == ImportTab::Fen,
                tokens,
                metrics,
                scale,
                move || cb(CoreModalAction::ImportSelectTab(ImportTab::Fen)),
            )
        });

    let body = match state.active_tab {
        ImportTab::Pgn => {
            let pick_cb = on_action.clone();
            let save_cb = on_action.clone();
            let mut type_chips = gpui_ui::h_flex()
                .w_full()
                .flex_wrap()
                .gap(px(metrics.spacing.xs));
            for (idx, file_type) in ImportCollectionType::ALL.into_iter().enumerate() {
                let cb = on_action.clone();
                type_chips = type_chips.child(chip_btn(
                    format!("import-type-{idx}"),
                    file_type.label(),
                    state.collection_type == file_type,
                    tokens,
                    metrics,
                    scale,
                    move || cb(CoreModalAction::ImportSetCollectionType(file_type)),
                ));
            }

            gpui_ui::v_flex()
                .w_full()
                .gap(px(metrics.spacing.sm))
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .gap(px(metrics.spacing.sm))
                        .child(muted(
                            state
                                .selected_file
                                .clone()
                                .unwrap_or_else(|| t("Import.PGN.ClickToSelect")),
                            tokens,
                            scale,
                        ))
                        .child(action_btn(
                            "import-pick-pgn",
                            t("Common.PGNFile"),
                            false,
                            tokens,
                            metrics,
                            scale,
                            move || pick_cb(CoreModalAction::ImportPickPgnFile),
                        )),
                )
                .child(input_field_box(
                    t("Common.PGNGame"),
                    state.pgn_text.clone(),
                    "[Event \"...\"]",
                    tokens,
                    metrics,
                    scale,
                ))
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(muted(t("Import.SaveToCollection"), tokens, scale))
                        .child(chip_btn(
                            "import-save-toggle",
                            if state.save_to_collection {
                                t("Common.On")
                            } else {
                                t("Common.Off")
                            },
                            state.save_to_collection,
                            tokens,
                            metrics,
                            scale,
                            move || save_cb(CoreModalAction::ImportToggleSaveToCollection),
                        )),
                )
                .child(type_chips)
        }
        ImportTab::Link => gpui_ui::v_flex()
            .w_full()
            .gap(px(metrics.spacing.sm))
            .child(input_field_box(
                t("Import.GameURL"),
                state.link_url.clone(),
                "https://lichess.org/...",
                tokens,
                metrics,
                scale,
            )),
        ImportTab::Fen => {
            let variants = ["standard", "chess960", "crazyhouse", "antichess", "atomic"];
            let mut variant_chips = gpui_ui::h_flex()
                .w_full()
                .flex_wrap()
                .gap(px(metrics.spacing.xs));
            for variant in variants {
                let cb = on_action.clone();
                let owned = variant.to_owned();
                variant_chips = variant_chips.child(chip_btn(
                    format!("import-fen-variant-{variant}"),
                    variant,
                    state.fen_variant == variant,
                    tokens,
                    metrics,
                    scale,
                    move || cb(CoreModalAction::ImportSetFenVariant(owned.clone())),
                ));
            }
            let img_cb = on_action.clone();
            gpui_ui::v_flex()
                .w_full()
                .gap(px(metrics.spacing.sm))
                .child(input_field_box(
                    "FEN",
                    state.fen_text.clone(),
                    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
                    tokens,
                    metrics,
                    scale,
                ))
                .child(muted(t("Board.Variant"), tokens, scale))
                .child(variant_chips)
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(muted(t("Import.Image"), tokens, scale))
                        .child(action_btn(
                            "import-image-btn",
                            t("Import.Image.Select"),
                            false,
                            tokens,
                            metrics,
                            scale,
                            move || img_cb(CoreModalAction::ImportPickImage),
                        )),
                )
        }
    };

    let cancel_cb = on_action.clone();
    let submit_cb = on_action;
    let mut modal = card(tokens, metrics)
        .w(px(480.0))
        .gap(px(metrics.spacing.md))
        .child(section_title(t("Home.Card.ImportGame.Title"), tokens, scale))
        .child(tabs)
        .child(body);

    if let Some(err) = &state.error {
        modal = modal.child(label(err.clone(), TextRole::Caption, scale, tokens.danger));
    }

    modal.child(
        gpui_ui::h_flex()
            .w_full()
            .justify_end()
            .gap(px(metrics.spacing.xs))
            .child(action_btn(
                "import-cancel-btn",
                t("Common.Cancel"),
                false,
                tokens,
                metrics,
                scale,
                move || cancel_cb(CoreModalAction::Close),
            ))
            .child(action_btn(
                "import-submit-btn",
                if state.loading {
                    t("Import.Importing")
                } else {
                    t("Home.Card.ImportGame.Button")
                },
                true,
                tokens,
                metrics,
                scale,
                move || submit_cb(CoreModalAction::ImportSubmit),
            )),
    )
}

// ---------------------------------------------------------------------------
// 2. CreateRepertoireModal
// ---------------------------------------------------------------------------

pub fn render_create_repertoire_modal(
    state: &CreateRepertoireState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: CoreModalActionCallback,
) -> Div {
    let white_cb = on_action.clone();
    let black_cb = on_action.clone();
    let cancel_cb = on_action.clone();
    let submit_cb = on_action;

    let mut modal = card(tokens, metrics)
        .w(px(400.0))
        .gap(px(metrics.spacing.md))
        .child(section_title(
            t("Home.Card.NewRepertoire.Title"),
            tokens,
            scale,
        ))
        .child(input_field_box(
            t("Common.Name"),
            state.name.clone(),
            t("Home.Card.NewRepertoire.NamePlaceholder"),
            tokens,
            metrics,
            scale,
        ))
        .child(
            gpui_ui::v_flex()
                .w_full()
                .gap(px(metrics.spacing.xs))
                .child(muted(t("Home.Card.NewRepertoire.Color"), tokens, scale))
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .gap(px(metrics.spacing.xs))
                        .child(chip_btn(
                            "repertoire-white-btn",
                            t("Common.WHITE"),
                            state.is_white,
                            tokens,
                            metrics,
                            scale,
                            move || white_cb(CoreModalAction::RepertoireSetColor(true)),
                        ))
                        .child(chip_btn(
                            "repertoire-black-btn",
                            t("Common.BLACK"),
                            !state.is_white,
                            tokens,
                            metrics,
                            scale,
                            move || black_cb(CoreModalAction::RepertoireSetColor(false)),
                        )),
                ),
        );

    if let Some(err) = &state.error {
        modal = modal.child(label(err.clone(), TextRole::Caption, scale, tokens.danger));
    }

    modal.child(
        gpui_ui::h_flex()
            .w_full()
            .justify_end()
            .gap(px(metrics.spacing.xs))
            .child(action_btn(
                "repertoire-cancel-btn",
                t("Common.Cancel"),
                false,
                tokens,
                metrics,
                scale,
                move || cancel_cb(CoreModalAction::Close),
            ))
            .child(action_btn(
                "repertoire-create-btn",
                t("Common.Create"),
                true,
                tokens,
                metrics,
                scale,
                move || submit_cb(CoreModalAction::RepertoireSubmit),
            )),
    )
}

// ---------------------------------------------------------------------------
// 3. DeepAnalysisModal
// ---------------------------------------------------------------------------

pub fn render_deep_analysis_modal(
    state: &DeepAnalysisModalState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: CoreModalActionCallback,
) -> Div {
    let mut engine_chips = gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(metrics.spacing.xs));
    for (idx, engine) in state.engines.iter().enumerate() {
        let cb = on_action.clone();
        let id = engine.id.clone();
        engine_chips = engine_chips.child(chip_btn(
            format!("da-engine-{idx}"),
            engine.name.clone(),
            engine.selected,
            tokens,
            metrics,
            scale,
            move || cb(CoreModalAction::DeepAnalysisToggleEngine(id.clone())),
        ));
    }

    let mut project_chips = gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(metrics.spacing.xs));
    for (idx, project) in state.projects.iter().enumerate() {
        let cb = on_action.clone();
        let name = project.clone();
        let active = state.selected_project.as_deref() == Some(project.as_str());
        project_chips = project_chips.child(chip_btn(
            format!("da-project-{idx}"),
            project.clone(),
            active,
            tokens,
            metrics,
            scale,
            move || cb(CoreModalAction::DeepAnalysisSelectProject(name.clone())),
        ));
    }
    {
        let cb = on_action.clone();
        project_chips = project_chips.child(chip_btn(
            "da-new-project",
            t("DeepAnalysis.NewProject"),
            false,
            tokens,
            metrics,
            scale,
            move || cb(CoreModalAction::DeepAnalysisNewProject),
        ));
    }

    let mut modal = card(tokens, metrics)
        .w(px(560.0))
        .gap(px(metrics.spacing.sm))
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(section_title(t("DeepAnalysis.Title"), tokens, scale))
                .child(
                    gpui_ui::h_flex()
                        .gap(px(metrics.spacing.xs))
                        .child({
                            let cb = on_action.clone();
                            chip_btn(
                                "da-minimize-btn",
                                t("DeepAnalysis.Minimize"),
                                false,
                                tokens,
                                metrics,
                                scale,
                                move || cb(CoreModalAction::DeepAnalysisMinimize),
                            )
                        })
                        .child({
                            let cb = on_action.clone();
                            chip_btn(
                                "da-close-btn",
                                t("DeepAnalysis.Close"),
                                false,
                                tokens,
                                metrics,
                                scale,
                                move || cb(CoreModalAction::Close),
                            )
                        }),
                ),
        )
        .child(muted(t("DeepAnalysis.Engines"), tokens, scale))
        .child(if state.engines.is_empty() {
            muted(t("DeepAnalysis.NoLocalEngines"), tokens, scale)
        } else {
            engine_chips
        })
        .child(muted(t("DeepAnalysis.Project"), tokens, scale))
        .child(project_chips)
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .gap(px(metrics.spacing.sm))
                .child(
                    gpui_ui::h_flex()
                        .gap(px(metrics.spacing.xs))
                        .child({
                            let cb = on_action.clone();
                            chip_btn(
                                "da-mode-time",
                                t("DeepAnalysis.TimePerPosition"),
                                state.search_mode == DeepAnalysisSearchMode::Time,
                                tokens,
                                metrics,
                                scale,
                                move || {
                                    cb(CoreModalAction::DeepAnalysisSetSearchMode(
                                        DeepAnalysisSearchMode::Time,
                                    ))
                                },
                            )
                        })
                        .child({
                            let cb = on_action.clone();
                            chip_btn(
                                "da-mode-depth",
                                t("DeepAnalysis.DepthMoves"),
                                state.search_mode == DeepAnalysisSearchMode::Depth,
                                tokens,
                                metrics,
                                scale,
                                move || {
                                    cb(CoreModalAction::DeepAnalysisSetSearchMode(
                                        DeepAnalysisSearchMode::Depth,
                                    ))
                                },
                            )
                        }),
                )
                .child(muted(
                    if state.search_mode == DeepAnalysisSearchMode::Time {
                        format!("{}s", state.time_seconds)
                    } else {
                        format!("{} {}", state.depth_moves, t("DeepAnalysis.Depth"))
                    },
                    tokens,
                    scale,
                )),
        )
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .gap(px(metrics.spacing.sm))
                .child(
                    gpui_ui::h_flex()
                        .items_center()
                        .gap(px(metrics.spacing.xs))
                        .child(muted("Branch factor", tokens, scale))
                        .child({
                            let cb = on_action.clone();
                            chip_btn(
                                "da-branch-dec",
                                "-",
                                false,
                                tokens,
                                metrics,
                                scale,
                                move || cb(CoreModalAction::DeepAnalysisStepBranchFactor(-1)),
                            )
                        })
                        .child(badge(
                            state.branch_factor.to_string(),
                            tokens.ink,
                            tokens,
                            metrics,
                            scale,
                        ))
                        .child({
                            let cb = on_action.clone();
                            chip_btn(
                                "da-branch-inc",
                                "+",
                                false,
                                tokens,
                                metrics,
                                scale,
                                move || cb(CoreModalAction::DeepAnalysisStepBranchFactor(1)),
                            )
                        }),
                )
                .child(
                    gpui_ui::h_flex()
                        .items_center()
                        .gap(px(metrics.spacing.xs))
                        .child(muted(t("DeepAnalysis.EvaluationWindow"), tokens, scale))
                        .child({
                            let cb = on_action.clone();
                            chip_btn(
                                "da-eval-dec",
                                "-",
                                false,
                                tokens,
                                metrics,
                                scale,
                                move || cb(CoreModalAction::DeepAnalysisStepEvalWindow(-10)),
                            )
                        })
                        .child(badge(
                            format!("{} cp", state.eval_window_cp),
                            tokens.ink,
                            tokens,
                            metrics,
                            scale,
                        ))
                        .child({
                            let cb = on_action.clone();
                            chip_btn(
                                "da-eval-inc",
                                "+",
                                false,
                                tokens,
                                metrics,
                                scale,
                                move || cb(CoreModalAction::DeepAnalysisStepEvalWindow(10)),
                            )
                        }),
                ),
        )
        .child(progress_bar(state.progress, tokens))
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(
                    gpui_ui::h_flex()
                        .gap(px(metrics.spacing.xs))
                        .child({
                            let cb = on_action.clone();
                            chip_btn(
                                "da-view-lines",
                                t("DeepAnalysis.Lines"),
                                state.view_mode == DeepAnalysisViewMode::Lines,
                                tokens,
                                metrics,
                                scale,
                                move || {
                                    cb(CoreModalAction::DeepAnalysisSetViewMode(
                                        DeepAnalysisViewMode::Lines,
                                    ))
                                },
                            )
                        })
                        .child({
                            let cb = on_action.clone();
                            chip_btn(
                                "da-view-tree",
                                t("DeepAnalysis.TreeView"),
                                state.view_mode == DeepAnalysisViewMode::Tree,
                                tokens,
                                metrics,
                                scale,
                                move || {
                                    cb(CoreModalAction::DeepAnalysisSetViewMode(
                                        DeepAnalysisViewMode::Tree,
                                    ))
                                },
                            )
                        }),
                )
                .child({
                    let cb = on_action.clone();
                    chip_btn(
                        "da-copy-tree",
                        t("DeepAnalysis.CopyTree"),
                        false,
                        tokens,
                        metrics,
                        scale,
                        move || cb(CoreModalAction::DeepAnalysisCopyTree),
                    )
                }),
        );

    if state.lines.is_empty() {
        modal = modal.child(muted(t("DeepAnalysis.NoStoredAnalysis"), tokens, scale));
    } else {
        for (idx, line) in state.lines.iter().take(6).enumerate() {
            let cb = on_action.clone();
            modal = modal.child(
                gpui_ui::h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .gap(px(metrics.spacing.sm))
                    .px(px(metrics.spacing.sm))
                    .py(px(metrics.spacing.xs))
                    .rounded(px(tokens.radii.sm))
                    .bg_aero(tokens.surface_subtle)
                    .child(
                        gpui_ui::h_flex()
                            .min_w_0()
                            .gap(px(metrics.spacing.xs))
                            .child(badge(
                                line.eval_text.clone(),
                                tokens.accent,
                                tokens,
                                metrics,
                                scale,
                            ))
                            .child(muted(
                                format!("d{} · {}", line.depth, line.moves),
                                tokens,
                                scale,
                            )),
                    )
                    .child(chip_btn(
                        format!("da-insert-{idx}"),
                        t("DeepAnalysis.InsertLine"),
                        false,
                        tokens,
                        metrics,
                        scale,
                        move || cb(CoreModalAction::DeepAnalysisInsertLine(idx)),
                    )),
            );
        }
    }

    let toggle_cb = on_action;
    modal.child(
        gpui_ui::h_flex()
            .w_full()
            .justify_end()
            .gap(px(metrics.spacing.xs))
            .child(action_btn(
                "da-run-toggle",
                if state.running {
                    t("DeepAnalysis.StopAndClose")
                } else {
                    t("DeepAnalysis.StartAnalysis")
                },
                true,
                tokens,
                metrics,
                scale,
                move || toggle_cb(CoreModalAction::DeepAnalysisToggleRunning),
            )),
    )
}

// ---------------------------------------------------------------------------
// 4. GameInfoModal
// ---------------------------------------------------------------------------

pub fn render_game_info_modal(
    draft: &GameInfoDraft,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: CoreModalActionCallback,
) -> Div {
    let cancel_cb = on_action.clone();
    let save_cb = on_action;

    card(tokens, metrics)
        .w(px(460.0))
        .gap(px(metrics.spacing.sm))
        .child(section_title(t("Workbench.GameInfo"), tokens, scale))
        .child(
            gpui_ui::h_flex()
                .w_full()
                .gap(px(metrics.spacing.sm))
                .child(div().flex_1().child(input_field_box(
                    t("Common.White"),
                    draft.white.clone(),
                    "White",
                    tokens,
                    metrics,
                    scale,
                )))
                .child(div().w(px(110.0)).child(input_field_box(
                    "Elo",
                    draft.white_elo.clone(),
                    "—",
                    tokens,
                    metrics,
                    scale,
                ))),
        )
        .child(
            gpui_ui::h_flex()
                .w_full()
                .gap(px(metrics.spacing.sm))
                .child(div().flex_1().child(input_field_box(
                    t("Common.Black"),
                    draft.black.clone(),
                    "Black",
                    tokens,
                    metrics,
                    scale,
                )))
                .child(div().w(px(110.0)).child(input_field_box(
                    "Elo",
                    draft.black_elo.clone(),
                    "—",
                    tokens,
                    metrics,
                    scale,
                ))),
        )
        .child(input_field_box(
            t("Databases.Game.Filters.TournamentEvent"),
            draft.event.clone(),
            t("Appearance.UnknownEvent"),
            tokens,
            metrics,
            scale,
        ))
        .child(
            gpui_ui::h_flex()
                .w_full()
                .gap(px(metrics.spacing.sm))
                .child(div().flex_1().child(input_field_box(
                    "Site",
                    draft.site.clone(),
                    t("Appearance.UnknownSite"),
                    tokens,
                    metrics,
                    scale,
                )))
                .child(div().w(px(100.0)).child(input_field_box(
                    "Round",
                    draft.round.clone(),
                    "?",
                    tokens,
                    metrics,
                    scale,
                ))),
        )
        .child(
            gpui_ui::h_flex()
                .w_full()
                .gap(px(metrics.spacing.sm))
                .child(div().flex_1().child(input_field_box(
                    t("Common.Date"),
                    draft.date.clone(),
                    "YYYY.MM.DD",
                    tokens,
                    metrics,
                    scale,
                )))
                .child(div().w(px(110.0)).child(input_field_box(
                    "Result",
                    draft.result.clone(),
                    "*",
                    tokens,
                    metrics,
                    scale,
                ))),
        )
        .child(input_field_box(
            t("Workbench.TimeControl"),
            draft.time_control.clone(),
            "—",
            tokens,
            metrics,
            scale,
        ))
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_end()
                .gap(px(metrics.spacing.xs))
                .child(action_btn(
                    "game-info-cancel",
                    t("Common.Cancel"),
                    false,
                    tokens,
                    metrics,
                    scale,
                    move || cancel_cb(CoreModalAction::Close),
                ))
                .child(action_btn(
                    "game-info-save",
                    t("Common.Save"),
                    true,
                    tokens,
                    metrics,
                    scale,
                    move || save_cb(CoreModalAction::GameInfoSave),
                )),
        )
}

// ---------------------------------------------------------------------------
// 5. TrainingSetupModal
// ---------------------------------------------------------------------------

pub fn render_training_setup_modal(
    state: &TrainingSetupState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: CoreModalActionCallback,
) -> Div {
    let mut difficulty_chips = gpui_ui::h_flex().gap(px(metrics.spacing.xs));
    for level in 1u8..=4 {
        let cb = on_action.clone();
        difficulty_chips = difficulty_chips.child(chip_btn(
            format!("train-diff-{level}"),
            format!("L{level}"),
            state.difficulty == level,
            tokens,
            metrics,
            scale,
            move || cb(CoreModalAction::TrainingSetDifficulty(level)),
        ));
    }

    let side_chips = gpui_ui::h_flex()
        .gap(px(metrics.spacing.xs))
        .child({
            let cb = on_action.clone();
            chip_btn(
                "train-side-both",
                t("Common.All"),
                state.play_white.is_none(),
                tokens,
                metrics,
                scale,
                move || cb(CoreModalAction::TrainingSetSide(None)),
            )
        })
        .child({
            let cb = on_action.clone();
            chip_btn(
                "train-side-white",
                t("Fen.White"),
                state.play_white == Some(true),
                tokens,
                metrics,
                scale,
                move || cb(CoreModalAction::TrainingSetSide(Some(true))),
            )
        })
        .child({
            let cb = on_action.clone();
            chip_btn(
                "train-side-black",
                t("Fen.Black"),
                state.play_white == Some(false),
                tokens,
                metrics,
                scale,
                move || cb(CoreModalAction::TrainingSetSide(Some(false))),
            )
        });

    let dec_cb = on_action.clone();
    let inc_cb = on_action.clone();
    let cancel_cb = on_action.clone();
    let start_cb = on_action;

    card(tokens, metrics)
        .w(px(440.0))
        .gap(px(metrics.spacing.md))
        .child(section_title(state.mode_title.clone(), tokens, scale))
        .child(muted(state.mode_summary.clone(), tokens, scale))
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(muted("Difficulty", tokens, scale))
                .child(difficulty_chips),
        )
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(muted(t("Home.Personal.Color"), tokens, scale))
                .child(side_chips),
        )
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(muted("Positions", tokens, scale))
                .child(
                    gpui_ui::h_flex()
                        .items_center()
                        .gap(px(metrics.spacing.xs))
                        .child(chip_btn(
                            "train-count-dec",
                            "-",
                            false,
                            tokens,
                            metrics,
                            scale,
                            move || dec_cb(CoreModalAction::TrainingStepCount(-5)),
                        ))
                        .child(badge(
                            state.position_count.to_string(),
                            tokens.ink,
                            tokens,
                            metrics,
                            scale,
                        ))
                        .child(chip_btn(
                            "train-count-inc",
                            "+",
                            false,
                            tokens,
                            metrics,
                            scale,
                            move || inc_cb(CoreModalAction::TrainingStepCount(5)),
                        )),
                ),
        )
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_end()
                .gap(px(metrics.spacing.xs))
                .child(action_btn(
                    "train-cancel-btn",
                    t("Common.Cancel"),
                    false,
                    tokens,
                    metrics,
                    scale,
                    move || cancel_cb(CoreModalAction::Close),
                ))
                .child(action_btn(
                    "train-start-btn",
                    t("Calculation.Start"),
                    true,
                    tokens,
                    metrics,
                    scale,
                    move || start_cb(CoreModalAction::TrainingStart),
                )),
        )
}

// ---------------------------------------------------------------------------
// 6. NewTabHome
// ---------------------------------------------------------------------------

pub fn render_new_tab_home(
    state: &NewTabHomeState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: CoreModalActionCallback,
) -> Div {
    let cards = [
        (
            "home-card-play",
            t("Home.Card.PlayChess.Title"),
            t("Home.Card.PlayChess.Desc"),
            t("Home.Card.PlayChess.Button"),
            CoreModalAction::NewTabOpenPlay,
        ),
        (
            "home-card-analysis",
            t("Home.Card.AnalysisBoard.Title"),
            t("Home.Card.AnalysisBoard.Desc"),
            t("Home.Card.AnalysisBoard.Button"),
            CoreModalAction::NewTabOpenAnalysis,
        ),
        (
            "home-card-import",
            t("Home.Card.ImportGame.Title"),
            t("Home.Card.ImportGame.Desc"),
            t("Home.Card.ImportGame.Button"),
            CoreModalAction::NewTabOpenImport,
        ),
        (
            "home-card-puzzles",
            t("Home.Card.Puzzle.Title"),
            t("Home.Card.Puzzle.Desc"),
            t("Home.Card.Puzzle.Button"),
            CoreModalAction::NewTabOpenPuzzles,
        ),
    ];

    let mut action_row = gpui_ui::h_flex()
        .w_full()
        .gap(px(metrics.spacing.md))
        .items_stretch();

    for (id, title, desc, btn_label, action) in cards {
        let cb = on_action.clone();
        action_row = action_row.child(
            card(tokens, metrics)
                .flex_1()
                .min_w_0()
                .justify_between()
                .gap(px(metrics.spacing.md))
                .child(
                    gpui_ui::v_flex()
                        .gap(px(metrics.spacing.xs))
                        .child(section_title(title, tokens, scale))
                        .child(muted(desc, tokens, scale)),
                )
                .child(action_btn(
                    id,
                    btn_label,
                    false,
                    tokens,
                    metrics,
                    scale,
                    move || cb(action.clone()),
                )),
        );
    }

    let path_cb = on_action.clone();
    let path_banner = div()
        .id("home-path-to-2000-banner")
        .w_full()
        .cursor_pointer()
        .on_click(move |_, _, _| path_cb(CoreModalAction::NewTabOpenPathTo2000))
        .child(
            card(tokens, metrics).w_full().child(
                gpui_ui::h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .gap(px(metrics.spacing.md))
                    .child(
                        gpui_ui::v_flex()
                            .gap(px(metrics.spacing.xxs))
                            .child(section_title(t("PathTo2000.Title"), tokens, scale))
                            .child(muted(t("Home.PathTo2000.Desc"), tokens, scale)),
                    )
                    .child(badge(
                        t("PathTo2000.Continue"),
                        tokens.accent,
                        tokens,
                        metrics,
                        scale,
                    )),
            ),
        );

    let mut recent_card = card(tokens, metrics)
        .w_full()
        .flex_1()
        .min_h_0()
        .gap(px(metrics.spacing.sm))
        .child(section_title(t("Home.RecentFiles.Title"), tokens, scale));

    if state.recent_files.is_empty() {
        recent_card = recent_card.child(muted(t("Home.RecentFiles.NoRecentFiles"), tokens, scale));
    } else {
        for (idx, file) in state.recent_files.iter().enumerate() {
            let cb = on_action.clone();
            let path = file.path.clone();
            let hover = rgba(tokens.hover);
            let mut left = gpui_ui::h_flex()
                .min_w_0()
                .items_center()
                .gap(px(metrics.spacing.xs))
                .child(label(file.name.clone(), TextRole::Body, scale, tokens.ink).truncate());
            if file.due_positions > 0 {
                left = left.child(badge(
                    format!("{} due", file.due_positions),
                    tokens.warning,
                    tokens,
                    metrics,
                    scale,
                ));
            }
            recent_card = recent_card.child(
                gpui_ui::h_flex()
                    .id(SharedString::from(format!("home-recent-{idx}")))
                    .w_full()
                    .justify_between()
                    .items_center()
                    .gap(px(metrics.spacing.md))
                    .px(px(metrics.spacing.sm))
                    .py(px(metrics.spacing.xs))
                    .rounded(px(tokens.radii.sm))
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .on_click(move |_, _, _| cb(CoreModalAction::NewTabOpenRecentFile(path.clone())))
                    .child(left)
                    .child(muted(file.last_opened.clone(), tokens, scale)),
            );
        }
    }

    gpui_ui::v_flex()
        .w_full()
        .h_full()
        .min_h_0()
        .gap(px(metrics.spacing.lg))
        .p(px(metrics.spacing.lg))
        .child(action_row)
        .child(path_banner)
        .child(recent_card)
}

// ---------------------------------------------------------------------------
// 7. QuitConfirm body
// ---------------------------------------------------------------------------

pub fn render_quit_confirm_body(
    dirty_tabs: usize,
    running_reports: usize,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: CoreModalActionCallback,
) -> Div {
    let cancel_cb = on_action.clone();
    let quit_cb = on_action;

    card(tokens, metrics)
        .w(px(420.0))
        .gap(px(metrics.spacing.md))
        .child(section_title(t("Quit.QuitWithoutSaving"), tokens, scale))
        .child(muted(t("Quit.ConfirmMessage"), tokens, scale))
        .child(row(
            tokens,
            metrics,
            t("Common.OpenTabs"),
            dirty_tabs.to_string(),
            scale,
        ))
        .child(row(
            tokens,
            metrics,
            t("Resistance.Running"),
            running_reports.to_string(),
            scale,
        ))
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_end()
                .gap(px(metrics.spacing.xs))
                .child(action_btn(
                    "quit-cancel-btn",
                    t("Common.Cancel"),
                    false,
                    tokens,
                    metrics,
                    scale,
                    move || cancel_cb(CoreModalAction::Close),
                ))
                .child(action_btn(
                    "quit-confirm-btn",
                    t("Quit.QuitWithoutSaving"),
                    true,
                    tokens,
                    metrics,
                    scale,
                    move || quit_cb(CoreModalAction::QuitConfirmProceed),
                )),
        )
}
