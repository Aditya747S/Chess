//! Engines Manager screen backed by `<engines_dir>/engines.json`.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use engine::{EngineConfig, EngineId};
use gpui::{Div, FontWeight, div, prelude::*, px};
use serde::{Deserialize, Serialize};
use ui::gpui_ui::{self, AeroStyleExt, ButtonVariant};
use ui::metrics::LayoutMetrics;
use ui::theme::ThemeTokens;
use ui::typography::{FontScale, TextRole};

use super::{badge, card, empty_state, label, mono_row, muted, rgba, row, section_title, t};

/// Dynamic UCI option entry stored in `engines.json`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct StoredEngineOption {
    #[serde(default)]
    pub name: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub value: serde_json::Value,
    #[serde(default)]
    pub min: Option<i64>,
    #[serde(default)]
    pub max: Option<i64>,
    #[serde(default)]
    pub options: Vec<String>,
}

/// GoMode search limit entry stored in `engines.json`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct StoredGoMode {
    #[serde(rename = "t", default)]
    pub kind: String,
    #[serde(rename = "c", default)]
    pub value: Option<i64>,
}

/// Lightweight deserialization matching `src/utils/engines.ts` entries in
/// `engines.json` while tolerating unknown fields verbatim.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct StoredEngineSummary {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub elo: Option<i64>,
    #[serde(default)]
    pub loaded: Option<bool>,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub multipv: Option<u8>,
    #[serde(default)]
    pub go: Option<StoredGoMode>,
    #[serde(default)]
    pub settings: Vec<StoredEngineOption>,
    #[serde(default)]
    pub variants: Vec<String>,
}

impl StoredEngineSummary {
    /// Builds a supervisor `EngineConfig` for local engines with v0.3.3
    /// immediate-kill defaults (`kill_grace = Duration::ZERO`).
    pub fn to_engine_config(&self, engine_id: EngineId) -> Option<EngineConfig> {
        if self.kind != "local" {
            return None;
        }
        let path = PathBuf::from(self.path.as_deref()?);
        Some(EngineConfig {
            id: engine_id,
            path,
            ..EngineConfig::default()
        })
    }

    pub fn is_missing(&self) -> bool {
        if self.kind != "local" {
            return false;
        }
        match self.path.as_deref() {
            Some(p) if !p.is_empty() => !Path::new(p).exists(),
            _ => true,
        }
    }

    /// Returns whether this engine can analyze the given variant (accepts
    /// Lichess keys, PGN headers, display labels, or common aliases via
    /// [`chess_core::Variant::from_name`]).
    ///
    /// Mirrors v0.3.3 `engineSupportsVariant` / `configSupportsVariant`:
    /// Standard and Chess960 accept any engine (`!requires_variant_engine()`),
    /// while the other seven variants require variant support via
    /// `self.variants`, a local engine's `UCI_Variant` setting (filtering
    /// combo `options` when present), or a Fairy-Stockfish name fallback.
    pub fn engine_supports_variant(&self, variant_label_or_key: &str) -> bool {
        let Some(target) = chess_core::Variant::from_name(variant_label_or_key) else {
            return self
                .variants
                .iter()
                .any(|v| v.eq_ignore_ascii_case(variant_label_or_key));
        };
        if !target.requires_variant_engine() {
            return true;
        }
        if self
            .variants
            .iter()
            .any(|v| chess_core::Variant::from_name(v) == Some(target))
        {
            return true;
        }
        if self.kind == "local"
            && let Some(opt) = self
                .settings
                .iter()
                .find(|s| s.name.eq_ignore_ascii_case("uci_variant"))
        {
            if opt.kind.eq_ignore_ascii_case("combo") && !opt.options.is_empty() {
                return opt
                    .options
                    .iter()
                    .any(|name| chess_core::Variant::from_name(name) == Some(target));
            }
            return true;
        }
        self.name.to_ascii_lowercase().contains("fairy")
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AddEngineTab {
    #[default]
    Download,
    Cloud,
    Local,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum EngineModal {
    #[default]
    None,
    AddEngine {
        tab: AddEngineTab,
    },
    EditJson,
    Kibitzers,
    VariantEngine {
        variant_label: String,
        rejected_engine_name: String,
    },
    ConfirmDelete {
        index: usize,
    },
}

#[derive(Clone, Debug, Default)]
pub struct EnginesUiState {
    pub search: String,
    pub selected_id: Option<String>,
    pub modal: EngineModal,
    pub add_tab: AddEngineTab,
    pub json_draft: String,
    pub add_name: String,
    pub add_path: String,
    pub add_url: String,
    pub add_elo: String,
    pub kibitzer_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum EnginesAction {
    SearchChanged(String),
    SelectEngine(String),
    OpenFolder,
    OpenAddModal(AddEngineTab),
    OpenFunEngine,
    OpenEditJson,
    OpenKibitzers,
    OpenVariantEngine {
        variant_label: String,
        rejected_engine_name: String,
    },
    SetAddTab(AddEngineTab),
    SetCloudMultiPv {
        id: String,
        value: u8,
    },
    SetGoMode {
        id: String,
        mode: StoredGoMode,
    },
    SetUciOption {
        id: String,
        name: String,
        value: serde_json::Value,
    },
    ResetEngine(String),
    DuplicateEngine(String),
    RequestDelete(usize),
    ConfirmDelete(usize),
    ToggleKibitzer(String),
    RemoveAllKibitzers,
    SelectVariantEngine(String),
    DownloadFairyStockfish,
    SaveJson,
    CloseModal,
}

/// Reads `<engines_dir>/engines.json` without modifying it. Returns an empty
/// list when the file does not yet exist or cannot be parsed.
pub fn load_engine_summaries(engines_json: &Path) -> Vec<StoredEngineSummary> {
    let Ok(raw) = std::fs::read_to_string(engines_json) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<StoredEngineSummary>>(&raw).unwrap_or_default()
}

fn action_button(
    id: impl Into<gpui::ElementId>,
    text: impl Into<gpui::SharedString>,
    variant: ButtonVariant,
    action: EnginesAction,
    on_action: &Rc<dyn Fn(EnginesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> gpui::Stateful<Div> {
    let cb = Rc::clone(on_action);
    gpui_ui::adaptive_button(id, text, variant, tokens, metrics).on_click(move |_, _, _| {
        cb(action.clone());
    })
}

fn filtered_engines<'a>(
    entries: &'a [StoredEngineSummary],
    search: &str,
) -> Vec<(usize, &'a StoredEngineSummary)> {
    let needle = search.trim().to_ascii_lowercase();
    entries
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            if needle.is_empty() {
                return true;
            }
            item.name.to_ascii_lowercase().contains(&needle)
                || item.id.to_ascii_lowercase().contains(&needle)
                || item.kind.to_ascii_lowercase().contains(&needle)
                || item
                    .path
                    .as_deref()
                    .is_some_and(|p| p.to_ascii_lowercase().contains(&needle))
                || item
                    .version
                    .as_deref()
                    .is_some_and(|v| v.to_ascii_lowercase().contains(&needle))
                || item
                    .elo
                    .is_some_and(|e| e.to_string().contains(&needle))
        })
        .collect()
}

pub fn render_engines_list(
    engines_json: &Path,
    engines_loaded: usize,
    selected: Option<usize>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let entries = load_engine_summaries(engines_json);
    let mut panel = card(tokens, metrics)
        .flex_1()
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(section_title(t("Workbench.Engines"), tokens, scale))
        .child(mono_row(
            tokens,
            metrics,
            t("Workbench.Engines"),
            format!("{engines_loaded}/{}", entries.len()),
            scale,
        ));

    if entries.is_empty() {
        return panel.child(empty_state(
            "Engines.Title",
            "Board.Analysis.NoEngineHint",
            tokens,
            metrics,
            scale,
        ));
    }

    for (index, entry) in entries.iter().enumerate() {
        let is_selected = selected == Some(index);
        let subtitle = entry
            .version
            .clone()
            .or_else(|| entry.elo.map(|e| e.to_string()))
            .unwrap_or_else(|| entry.kind.clone());
        let name = if is_selected {
            format!("▸ {}", entry.name)
        } else {
            entry.name.clone()
        };
        panel = panel.child(row(tokens, metrics, name, subtitle, scale));
    }
    panel
}

pub fn render_engines_list_interactive(
    engines_json: &Path,
    engines_loaded: usize,
    state: &EnginesUiState,
    on_action: Rc<dyn Fn(EnginesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let entries = load_engine_summaries(engines_json);
    let filtered = filtered_engines(&entries, &state.search);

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
            "eng-open-folder",
            t("Common.OpenFolder"),
            ButtonVariant::Default,
            EnginesAction::OpenFolder,
            &on_action,
            tokens,
            metrics,
        ))
        .child(action_button(
            "eng-add-new",
            format!("+ {}", t("Engines.Add.Title")),
            ButtonVariant::Filled,
            EnginesAction::OpenAddModal(state.add_tab),
            &on_action,
            tokens,
            metrics,
        ))
        .child(action_button(
            "eng-add-fun",
            t("Engines.Fun.Title"),
            ButtonVariant::Default,
            EnginesAction::OpenFunEngine,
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
                .child(section_title(t("Engines.Title"), tokens, scale))
                .child(muted(
                    format!("{engines_loaded}/{}", entries.len()),
                    tokens,
                    scale,
                )),
        )
        .child(toolbar);

    if filtered.is_empty() {
        let (title_key, detail_key) = if entries.is_empty() {
            ("Engines.Empty.NoInstalled", "Engines.Empty.AddHint")
        } else {
            ("Common.NoResults", "Board.Analysis.NoEngineHint")
        };
        return panel.child(empty_state(title_key, detail_key, tokens, metrics, scale));
    }

    let hover = rgba(tokens.hover);
    let active_bg = rgba(tokens.accent_soft);
    let active_border = rgba(tokens.accent);
    let subtle_border = rgba(tokens.border);

    for (idx, entry) in filtered {
        let is_selected = state.selected_id.as_deref() == Some(entry.id.as_str());
        let is_missing = entry.is_missing();
        let eng_id = entry.id.clone();
        let cb_select = Rc::clone(&on_action);

        let kind_label = if entry.kind == "cloud" {
            t("Engines.Add.Cloud")
        } else {
            t("Common.Local")
        };
        let meta = match (entry.elo, &entry.version) {
            (Some(elo), Some(ver)) => format!("{kind_label} · {elo} · {ver}"),
            (Some(elo), None) => format!("{kind_label} · {elo}"),
            (None, Some(ver)) => format!("{kind_label} · {ver}"),
            (None, None) => kind_label,
        };

        let mut badges = gpui_ui::h_flex()
            .gap(px(metrics.spacing.xs))
            .child(muted(meta, tokens, scale));
        if is_missing {
            badges = badges.child(badge(
                t("Common.Error"),
                tokens.warning,
                tokens,
                metrics,
                scale,
            ));
        }
        if entry.loaded.unwrap_or(false) {
            badges = badges.child(badge(
                t("Workbench.Engines"),
                tokens.success,
                tokens,
                metrics,
                scale,
            ));
        }

        let item = gpui_ui::v_flex()
            .id(("eng-card", idx))
            .w_full()
            .min_w_0()
            .gap(px(metrics.spacing.xxs))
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
                cb_select(EnginesAction::SelectEngine(eng_id.clone()));
            })
            .child(
                label(entry.name.clone(), TextRole::Body, scale, tokens.ink)
                    .font_weight(if is_selected {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .truncate(),
            )
            .child(badges);

        panel = panel.child(item);
    }

    panel
}

pub fn render_engine_detail(
    engines_json: &Path,
    selected: Option<usize>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let entries = load_engine_summaries(engines_json);
    let Some(entry) = selected
        .and_then(|idx| entries.get(idx))
        .or_else(|| entries.first())
    else {
        return card(tokens, metrics)
            .flex_1()
            .w_full()
            .h_full()
            .min_h_0()
            .child(empty_state(
                "Engines.Settings.NoEngine",
                "Board.Analysis.NoEngineHint",
                tokens,
                metrics,
                scale,
            ));
    };

    let status_color = if entry.loaded.unwrap_or(false) {
        tokens.success
    } else if entry.enabled.unwrap_or(true) {
        tokens.accent
    } else {
        tokens.ink_muted
    };
    let status_text = if entry.loaded.unwrap_or(false) {
        t("Workbench.Engines")
    } else {
        t("Workbench.EnginesIdle")
    };

    let mut detail = card(tokens, metrics)
        .flex_1()
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(section_title(entry.name.clone(), tokens, scale))
        .child(badge(status_text, status_color, tokens, metrics, scale))
        .child(mono_row(
            tokens,
            metrics,
            t("Training.Id"),
            entry.id.clone(),
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("Files.FileType"),
            entry.kind.clone(),
            scale,
        ));

    if let Some(version) = &entry.version {
        detail = detail.child(mono_row(
            tokens,
            metrics,
            t("Common.Version"),
            version.clone(),
            scale,
        ));
    }
    if let Some(path) = &entry.path {
        detail = detail.child(mono_row(
            tokens,
            metrics,
            t("Settings.Directories"),
            path.clone(),
            scale,
        ));
    }
    if let Some(url) = &entry.url {
        detail = detail.child(mono_row(
            tokens,
            metrics,
            t("Import.GameURL"),
            url.clone(),
            scale,
        ));
    }
    detail.child(muted(engines_json.display().to_string(), tokens, scale))
}

fn render_uci_option_control(
    engine_id: &str,
    opt: &StoredEngineOption,
    idx: usize,
    on_action: &Rc<dyn Fn(EnginesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let mut row_el = gpui_ui::h_flex()
        .w_full()
        .justify_between()
        .gap(px(metrics.spacing.sm))
        .child(muted(opt.name.clone(), tokens, scale));

    match opt.kind.as_str() {
        "check" => {
            let checked = opt.value.as_bool().unwrap_or(false);
            let next = serde_json::Value::Bool(!checked);
            row_el = row_el.child(action_button(
                ("uci-check", idx),
                if checked {
                    t("Common.On")
                } else {
                    t("Common.Off")
                },
                if checked {
                    ButtonVariant::Light
                } else {
                    ButtonVariant::Default
                },
                EnginesAction::SetUciOption {
                    id: engine_id.to_owned(),
                    name: opt.name.clone(),
                    value: next,
                },
                on_action,
                tokens,
                metrics,
            ));
        }
        "spin" => {
            let current = opt.value.as_i64().unwrap_or(opt.min.unwrap_or(0));
            let dec = opt.min.map_or(current - 1, |m| (current - 1).max(m));
            let inc = opt.max.map_or(current + 1, |m| (current + 1).min(m));
            row_el = row_el.child(
                gpui_ui::h_flex()
                    .gap(px(metrics.spacing.xs))
                    .child(action_button(
                        ("uci-spin-dec", idx),
                        "-",
                        ButtonVariant::Default,
                        EnginesAction::SetUciOption {
                            id: engine_id.to_owned(),
                            name: opt.name.clone(),
                            value: serde_json::Value::from(dec),
                        },
                        on_action,
                        tokens,
                        metrics,
                    ))
                    .child(muted(current.to_string(), tokens, scale))
                    .child(action_button(
                        ("uci-spin-inc", idx),
                        "+",
                        ButtonVariant::Default,
                        EnginesAction::SetUciOption {
                            id: engine_id.to_owned(),
                            name: opt.name.clone(),
                            value: serde_json::Value::from(inc),
                        },
                        on_action,
                        tokens,
                        metrics,
                    )),
            );
        }
        "combo" => {
            let current = opt.value.as_str().unwrap_or("").to_owned();
            let mut choices = gpui_ui::h_flex().gap(px(metrics.spacing.xs));
            for (c_idx, choice) in opt.options.iter().enumerate() {
                choices = choices.child(action_button(
                    ("uci-combo", idx * 100 + c_idx),
                    choice.clone(),
                    if *choice == current {
                        ButtonVariant::Filled
                    } else {
                        ButtonVariant::Default
                    },
                    EnginesAction::SetUciOption {
                        id: engine_id.to_owned(),
                        name: opt.name.clone(),
                        value: serde_json::Value::String(choice.clone()),
                    },
                    on_action,
                    tokens,
                    metrics,
                ));
            }
            row_el = row_el.child(choices);
        }
        _ => {
            let text = opt
                .value
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| opt.value.to_string());
            row_el = row_el.child(muted(text, tokens, scale));
        }
    }

    row_el
}

pub fn render_engine_detail_interactive(
    engines_json: &Path,
    state: &EnginesUiState,
    on_action: Rc<dyn Fn(EnginesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let entries = load_engine_summaries(engines_json);
    let selected = state
        .selected_id
        .as_deref()
        .and_then(|id| entries.iter().enumerate().find(|(_, e)| e.id == id))
        .or_else(|| entries.iter().enumerate().next());

    let Some((index, entry)) = selected else {
        return card(tokens, metrics)
            .flex_1()
            .w_full()
            .h_full()
            .min_h_0()
            .child(empty_state(
                "Engines.Settings.NoEngine",
                "Board.Analysis.NoEngineHint",
                tokens,
                metrics,
                scale,
            ));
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
                    if entry.kind == "cloud" {
                        t("Engines.Add.Cloud")
                    } else {
                        t("Common.Local")
                    },
                    tokens.accent,
                    tokens,
                    metrics,
                    scale,
                )),
        );

    if entry.kind == "cloud" {
        let current_mpv = entry.multipv.unwrap_or(1).clamp(1, 5);
        let mut mpv_row = gpui_ui::h_flex()
            .w_full()
            .gap(px(metrics.spacing.xs))
            .child(muted(t("Engines.Settings.NumOfLines"), tokens, scale));
        for v in 1..=5u8 {
            mpv_row = mpv_row.child(action_button(
                ("cloud-mpv", v as usize),
                v.to_string(),
                if current_mpv == v {
                    ButtonVariant::Filled
                } else {
                    ButtonVariant::Default
                },
                EnginesAction::SetCloudMultiPv {
                    id: entry.id.clone(),
                    value: v,
                },
                &on_action,
                tokens,
                metrics,
            ));
        }
        panel = panel
            .child(mono_row(
                tokens,
                metrics,
                t("Common.Name"),
                entry.name.clone(),
                scale,
            ))
            .child(mpv_row);
        if let Some(url) = &entry.url {
            panel = panel.child(mono_row(
                tokens,
                metrics,
                t("Import.GameURL"),
                url.clone(),
                scale,
            ));
        }
        return panel.child(
            gpui_ui::h_flex().w_full().justify_end().child(action_button(
                "cloud-remove",
                t("Common.Remove"),
                ButtonVariant::Default,
                EnginesAction::RequestDelete(index),
                &on_action,
                tokens,
                metrics,
            )),
        );
    }

    // Local engine details + controls
    if entry.is_missing() {
        panel = panel.child(badge(
            t("Common.RequirePath"),
            tokens.warning,
            tokens,
            metrics,
            scale,
        ));
    }

    panel = panel.child(mono_row(
        tokens,
        metrics,
        t("Common.Name"),
        entry.name.clone(),
        scale,
    ));
    if let Some(version) = &entry.version {
        panel = panel.child(mono_row(
            tokens,
            metrics,
            t("Common.Version"),
            version.clone(),
            scale,
        ));
    }
    if let Some(elo) = entry.elo {
        panel = panel.child(mono_row(
            tokens,
            metrics,
            t("Engines.Add.Elo.Desc"),
            elo.to_string(),
            scale,
        ));
    }
    if let Some(path) = &entry.path {
        panel = panel.child(mono_row(
            tokens,
            metrics,
            t("Settings.Directories"),
            path.clone(),
            scale,
        ));
    }

    let current_go = entry
        .go
        .as_ref()
        .map(|g| g.kind.as_str())
        .unwrap_or("Infinite");
    let go_modes = [
        ("Infinite", t("GoMode.Infinite")),
        ("Depth", t("GoMode.Depth")),
        ("Nodes", t("GoMode.Nodes")),
        ("Time", t("GoMode.Time")),
    ];
    let mut go_bar = gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(metrics.spacing.xs))
        .child(muted(
            t("Engines.Settings.SearchSettings"),
            tokens,
            scale,
        ));
    for (idx, (mode_key, mode_label)) in go_modes.iter().enumerate() {
        go_bar = go_bar.child(action_button(
            ("eng-gomode", idx),
            mode_label.clone(),
            if current_go.eq_ignore_ascii_case(mode_key) {
                ButtonVariant::Filled
            } else {
                ButtonVariant::Default
            },
            EnginesAction::SetGoMode {
                id: entry.id.clone(),
                mode: StoredGoMode {
                    kind: (*mode_key).to_owned(),
                    value: entry.go.as_ref().and_then(|g| g.value),
                },
            },
            &on_action,
            tokens,
            metrics,
        ));
    }
    panel = panel.child(go_bar);

    if !entry.settings.is_empty() {
        let mut opts_section = gpui_ui::v_flex()
            .w_full()
            .gap(px(metrics.spacing.xs))
            .child(section_title(
                t("Engines.Settings.AdvancedSettings"),
                tokens,
                scale,
            ));
        for (idx, opt) in entry.settings.iter().enumerate() {
            opts_section = opts_section.child(render_uci_option_control(
                &entry.id, opt, idx, &on_action, tokens, metrics, scale,
            ));
        }
        panel = panel.child(opts_section);
    }

    panel.child(
        gpui_ui::h_flex()
            .w_full()
            .flex_wrap()
            .gap(px(metrics.spacing.xs))
            .pt(px(metrics.spacing.sm))
            .child(action_button(
                "eng-edit-json",
                t("Engines.Settings.EditJSON"),
                ButtonVariant::Default,
                EnginesAction::OpenEditJson,
                &on_action,
                tokens,
                metrics,
            ))
            .child(action_button(
                "eng-reset",
                t("Engines.Settings.Reset"),
                ButtonVariant::Default,
                EnginesAction::ResetEngine(entry.id.clone()),
                &on_action,
                tokens,
                metrics,
            ))
            .child(action_button(
                "eng-duplicate",
                t("Common.Duplicate"),
                ButtonVariant::Default,
                EnginesAction::DuplicateEngine(entry.id.clone()),
                &on_action,
                tokens,
                metrics,
            ))
            .child(action_button(
                "eng-kibitzers",
                t("Kibitzers.Title"),
                ButtonVariant::Light,
                EnginesAction::OpenKibitzers,
                &on_action,
                tokens,
                metrics,
            ))
            .child(action_button(
                "eng-remove",
                t("Common.Remove"),
                ButtonVariant::Subtle,
                EnginesAction::RequestDelete(index),
                &on_action,
                tokens,
                metrics,
            )),
    )
}

pub fn render_add_engine_modal(
    state: &EnginesUiState,
    on_action: Rc<dyn Fn(EnginesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let active_tab = match state.modal {
        EngineModal::AddEngine { tab } => tab,
        _ => state.add_tab,
    };

    let tabs = gpui_ui::h_flex()
        .w_full()
        .gap(px(metrics.spacing.xs))
        .child(action_button(
            "eng-add-tab-dl",
            t("Common.Download"),
            if active_tab == AddEngineTab::Download {
                ButtonVariant::Filled
            } else {
                ButtonVariant::Default
            },
            EnginesAction::SetAddTab(AddEngineTab::Download),
            &on_action,
            tokens,
            metrics,
        ))
        .child(action_button(
            "eng-add-tab-cloud",
            t("Engines.Add.Cloud"),
            if active_tab == AddEngineTab::Cloud {
                ButtonVariant::Filled
            } else {
                ButtonVariant::Default
            },
            EnginesAction::SetAddTab(AddEngineTab::Cloud),
            &on_action,
            tokens,
            metrics,
        ))
        .child(action_button(
            "eng-add-tab-local",
            t("Common.Local"),
            if active_tab == AddEngineTab::Local {
                ButtonVariant::Filled
            } else {
                ButtonVariant::Default
            },
            EnginesAction::SetAddTab(AddEngineTab::Local),
            &on_action,
            tokens,
            metrics,
        ));

    let body = match active_tab {
        AddEngineTab::Download => gpui_ui::v_flex()
            .w_full()
            .gap(px(metrics.spacing.xs))
            .child(muted(t("Common.Download"), tokens, scale))
            .child(action_button(
                "eng-dl-fairy",
                t("VariantEngine.DownloadFairyStockfish"),
                ButtonVariant::Light,
                EnginesAction::DownloadFairyStockfish,
                &on_action,
                tokens,
                metrics,
            )),
        AddEngineTab::Cloud => gpui_ui::v_flex()
            .w_full()
            .gap(px(metrics.spacing.xs))
            .child(gpui_ui::adaptive_input_frame(tokens, metrics).w_full().child(
                if state.add_name.is_empty() {
                    muted(t("Engines.Add.Name"), tokens, scale)
                } else {
                    label(state.add_name.clone(), TextRole::Body, scale, tokens.ink).truncate()
                },
            ))
            .child(gpui_ui::adaptive_input_frame(tokens, metrics).w_full().child(
                if state.add_url.is_empty() {
                    muted(t("Import.GameURL"), tokens, scale)
                } else {
                    label(state.add_url.clone(), TextRole::Body, scale, tokens.ink).truncate()
                },
            )),
        AddEngineTab::Local => gpui_ui::v_flex()
            .w_full()
            .gap(px(metrics.spacing.xs))
            .child(gpui_ui::adaptive_input_frame(tokens, metrics).w_full().child(
                if state.add_name.is_empty() {
                    muted(t("Engines.Add.Name.Autodetect"), tokens, scale)
                } else {
                    label(state.add_name.clone(), TextRole::Body, scale, tokens.ink).truncate()
                },
            ))
            .child(gpui_ui::adaptive_input_frame(tokens, metrics).w_full().child(
                if state.add_path.is_empty() {
                    muted(t("Engines.Add.BinaryFile.Desc"), tokens, scale)
                } else {
                    label(state.add_path.clone(), TextRole::Body, scale, tokens.ink).truncate()
                },
            ))
            .child(gpui_ui::adaptive_input_frame(tokens, metrics).w_full().child(
                if state.add_elo.is_empty() {
                    muted(t("Engines.Add.Elo.Desc"), tokens, scale)
                } else {
                    label(state.add_elo.clone(), TextRole::Body, scale, tokens.ink).truncate()
                },
            )),
    };

    card(tokens, metrics)
        .w_full()
        .gap(px(metrics.spacing.sm))
        .child(section_title(t("Engines.Add.Title"), tokens, scale))
        .child(tabs)
        .child(body)
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_end()
                .gap(px(metrics.spacing.xs))
                .child(action_button(
                    "eng-add-cancel",
                    t("Common.Cancel"),
                    ButtonVariant::Default,
                    EnginesAction::CloseModal,
                    &on_action,
                    tokens,
                    metrics,
                ))
                .child(action_button(
                    "eng-add-submit",
                    t("Common.Add"),
                    ButtonVariant::Filled,
                    EnginesAction::CloseModal,
                    &on_action,
                    tokens,
                    metrics,
                )),
        )
}

pub fn render_kibitzers_modal(
    entries: &[StoredEngineSummary],
    state: &EnginesUiState,
    on_action: Rc<dyn Fn(EnginesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let mut list = gpui_ui::v_flex()
        .w_full()
        .gap(px(metrics.spacing.xs));
    if entries.is_empty() {
        list = list.child(muted(t("Kibitzers.NoKibitzerAvailable"), tokens, scale));
    } else {
        for (idx, entry) in entries.iter().enumerate() {
            let active = state.kibitzer_ids.contains(&entry.id);
            list = list.child(
                gpui_ui::h_flex()
                    .w_full()
                    .justify_between()
                    .gap(px(metrics.spacing.xs))
                    .child(label(entry.name.clone(), TextRole::Body, scale, tokens.ink))
                    .child(action_button(
                        ("kib-toggle", idx),
                        if active {
                            t("Common.On")
                        } else {
                            t("Common.Off")
                        },
                        if active {
                            ButtonVariant::Filled
                        } else {
                            ButtonVariant::Default
                        },
                        EnginesAction::ToggleKibitzer(entry.id.clone()),
                        &on_action,
                        tokens,
                        metrics,
                    )),
            );
        }
    }

    card(tokens, metrics)
        .w_full()
        .gap(px(metrics.spacing.sm))
        .child(section_title(t("Kibitzers.Title"), tokens, scale))
        .child(muted(t("Kibitzers.Description"), tokens, scale))
        .child(list)
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .child(action_button(
                    "kib-clear",
                    t("Kibitzers.RemoveAll"),
                    ButtonVariant::Subtle,
                    EnginesAction::RemoveAllKibitzers,
                    &on_action,
                    tokens,
                    metrics,
                ))
                .child(action_button(
                    "kib-done",
                    t("Kibitzers.Done"),
                    ButtonVariant::Filled,
                    EnginesAction::CloseModal,
                    &on_action,
                    tokens,
                    metrics,
                )),
        )
}

pub fn render_variant_engine_modal(
    entries: &[StoredEngineSummary],
    variant_label: &str,
    rejected_engine_name: &str,
    on_action: Rc<dyn Fn(EnginesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let compatible: Vec<&StoredEngineSummary> = entries
        .iter()
        .filter(|e| e.engine_supports_variant(variant_label))
        .collect();

    let title = ui::i18n::t_with(
        "VariantEngine.UnsupportedTitle",
        &[("variant", variant_label)],
    )
    .into_owned();

    let mut body = card(tokens, metrics)
        .w_full()
        .gap(px(metrics.spacing.sm))
        .child(section_title(title, tokens, scale))
        .child(muted(
            format!("{rejected_engine_name} · {variant_label}"),
            tokens,
            scale,
        ));

    if compatible.is_empty() {
        body = body.child(action_button(
            "var-dl-fairy",
            t("VariantEngine.DownloadFairyStockfish"),
            ButtonVariant::Filled,
            EnginesAction::DownloadFairyStockfish,
            &on_action,
            tokens,
            metrics,
        ));
    } else {
        body = body.child(section_title(
            t("VariantEngine.CompatibleEngines"),
            tokens,
            scale,
        ));
        for (idx, eng) in compatible.iter().enumerate() {
            body = body.child(
                gpui_ui::h_flex()
                    .w_full()
                    .justify_between()
                    .child(label(eng.name.clone(), TextRole::Body, scale, tokens.ink))
                    .child(action_button(
                        ("var-use", idx),
                        t("VariantEngine.Use"),
                        ButtonVariant::Light,
                        EnginesAction::SelectVariantEngine(eng.id.clone()),
                        &on_action,
                        tokens,
                        metrics,
                    )),
            );
        }
    }

    body.child(
        gpui_ui::h_flex().w_full().justify_end().child(action_button(
            "var-close",
            t("Common.Close"),
            ButtonVariant::Default,
            EnginesAction::CloseModal,
            &on_action,
            tokens,
            metrics,
        )),
    )
}

pub fn render_engines_modal(
    entries: &[StoredEngineSummary],
    state: &EnginesUiState,
    on_action: Rc<dyn Fn(EnginesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Option<Div> {
    match &state.modal {
        EngineModal::None => None,
        EngineModal::AddEngine { .. } => {
            Some(render_add_engine_modal(state, on_action, tokens, metrics, scale))
        }
        EngineModal::Kibitzers => Some(render_kibitzers_modal(
            entries, state, on_action, tokens, metrics, scale,
        )),
        EngineModal::VariantEngine {
            variant_label,
            rejected_engine_name,
        } => Some(render_variant_engine_modal(
            entries,
            variant_label,
            rejected_engine_name,
            on_action,
            tokens,
            metrics,
            scale,
        )),
        EngineModal::EditJson => Some(
            card(tokens, metrics)
                .w_full()
                .gap(px(metrics.spacing.sm))
                .child(section_title(t("Engines.Settings.EditJSON"), tokens, scale))
                .child(
                    div()
                        .w_full()
                        .p(px(metrics.spacing.sm))
                        .rounded(px(tokens.radii.sm))
                        .border_aero(tokens.border)
                        .bg_aero(tokens.surface_subtle)
                        .font_mono()
                        .text_role(TextRole::Compact, scale)
                        .text_aero(tokens.ink_muted)
                        .child(if state.json_draft.is_empty() {
                            "{}".to_owned()
                        } else {
                            state.json_draft.clone()
                        }),
                )
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .justify_end()
                        .gap(px(metrics.spacing.xs))
                        .child(action_button(
                            "eng-json-cancel",
                            t("Common.Cancel"),
                            ButtonVariant::Default,
                            EnginesAction::CloseModal,
                            &on_action,
                            tokens,
                            metrics,
                        ))
                        .child(action_button(
                            "eng-json-save",
                            t("Common.Save"),
                            ButtonVariant::Filled,
                            EnginesAction::SaveJson,
                            &on_action,
                            tokens,
                            metrics,
                        )),
                ),
        ),
        EngineModal::ConfirmDelete { index } => Some(
            card(tokens, metrics)
                .w_full()
                .gap(px(metrics.spacing.sm))
                .child(section_title(t("Engines.Remove.Title"), tokens, scale))
                .child(muted(t("Engines.Remove.Message"), tokens, scale))
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .justify_end()
                        .gap(px(metrics.spacing.xs))
                        .child(action_button(
                            "eng-del-cancel",
                            t("Common.Cancel"),
                            ButtonVariant::Default,
                            EnginesAction::CloseModal,
                            &on_action,
                            tokens,
                            metrics,
                        ))
                        .child(action_button(
                            "eng-del-confirm",
                            t("Common.Remove"),
                            ButtonVariant::Filled,
                            EnginesAction::ConfirmDelete(*index),
                            &on_action,
                            tokens,
                            metrics,
                        )),
                ),
        ),
    }
}
