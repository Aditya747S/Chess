//! Engines Manager screen backed by `<engines_dir>/engines.json`.

use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use engine::{EngineConfig, EngineId};
use gpui::{Div, FontWeight, div, prelude::*, px};
use serde::{Deserialize, Serialize};
use serde_json::json;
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
    #[serde(rename = "type", default, skip_serializing_if = "String::is_empty")]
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

impl StoredGoMode {
    pub fn infinite() -> Self { Self { kind: "Infinite".into(), value: None } }
    pub fn depth(v: i64) -> Self { Self { kind: "Depth".into(), value: Some(v.max(1)) } }
    pub fn nodes(v: i64) -> Self { Self { kind: "Nodes".into(), value: Some(v.max(1)) } }
    pub fn time_ms(v: i64) -> Self { Self { kind: "Time".into(), value: Some(v.max(1)) } }
}

/// Engine entry matching v0.3.3 `engines.json` shape, lossless for known fields.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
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
    pub image: Option<String>,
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
    /// Preserve unknown fields for round-trip safety.
    #[serde(flatten, default)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl StoredEngineSummary {
    pub fn to_engine_config(&self, engine_id: EngineId) -> Option<EngineConfig> {
        if self.kind != "local" {
            return None;
        }
        let path = PathBuf::from(self.path.as_deref()?);
        Some(EngineConfig { id: engine_id, path, ..EngineConfig::default() })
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

    pub fn is_enabled(&self) -> bool { self.enabled.unwrap_or(true) }

    pub fn engine_supports_variant(&self, variant_label_or_key: &str) -> bool {
        let Some(target) = chess_core::Variant::from_name(variant_label_or_key) else {
            return self.variants.iter().any(|v| v.eq_ignore_ascii_case(variant_label_or_key));
        };
        if !target.requires_variant_engine() {
            return true;
        }
        if self.variants.iter().any(|v| chess_core::Variant::from_name(v) == Some(target)) {
            return true;
        }
        if self.kind == "local" {
            if let Some(opt) = self.settings.iter().find(|s| s.name.eq_ignore_ascii_case("uci_variant")) {
                if opt.kind.eq_ignore_ascii_case("combo") && !opt.options.is_empty() {
                    return opt.options.iter().any(|name| chess_core::Variant::from_name(name) == Some(target));
                }
                return true;
            }
        }
        self.name.to_ascii_lowercase().contains("fairy")
    }

    pub fn display_elo(&self) -> String {
        self.elo.map(|e| e.to_string()).unwrap_or_else(|| "??".to_owned())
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
    AddEngine { tab: AddEngineTab },
    EditJson,
    Kibitzers,
    VariantEngine { variant_label: String, rejected_engine_name: String },
    ConfirmDelete { index: usize },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EngineCatalogEntry {
    pub name: String,
    pub version: String,
    pub elo: i64,
    pub download_size: u64,
    pub download_url: String,
    pub image: String,
    pub os: String,
    pub arch: String,
    pub bmi2: bool,
    pub path_hint: String,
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
    pub add_version: String,
    pub add_image: String,
    pub kibitzer_ids: Vec<String>,
    pub status: Option<String>,
    pub catalog: Vec<EngineCatalogEntry>,
    pub catalog_loading: bool,
    pub catalog_error: Option<String>,
    pub download_progress: Option<(String, f32)>,
    pub test_result: Option<String>,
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
    OpenVariantEngine { variant_label: String, rejected_engine_name: String },
    SetAddTab(AddEngineTab),
    SetCloudMultiPv { id: String, value: u8 },
    SetGoMode { id: String, mode: StoredGoMode },
    SetUciOption { id: String, name: String, value: serde_json::Value },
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

pub fn load_engine_summaries(engines_json: &Path) -> Vec<StoredEngineSummary> {
    let Ok(raw) = fs::read_to_string(engines_json) else { return Vec::new(); };
    serde_json::from_str::<Vec<StoredEngineSummary>>(&raw).unwrap_or_default()
}

pub fn save_engine_summaries(engines_json: &Path, engines: &[StoredEngineSummary]) -> Result<(), String> {
    if let Some(parent) = engines_json.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create engines dir: {e}"))?;
    }
    // Atomic write + `.previous` backup matching v0.3.3 enginesFileStorage.
    platform::atomic::atomic_write_json(engines_json, &engines)
        .map(|_| ())
        .map_err(|e| format!("write engines.json: {e}"))
}

fn next_engine_id() -> String {
    format!("engine-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0))
}

pub fn default_cloud_engine(provider: &str) -> StoredEngineSummary {
    let (name, url, kind) = if provider.eq_ignore_ascii_case("lichess") {
        ("Lichess Cloud", "https://lichess.org/api/cloud-eval", "cloud")
    } else {
        ("ChessDB", "https://www.chessdb.cn/cdb.php", "cloud")
    };
    StoredEngineSummary {
        id: next_engine_id(),
        name: name.to_owned(),
        kind: kind.to_owned(),
        url: Some(url.to_owned()),
        loaded: Some(true),
        enabled: Some(true),
        multipv: Some(1),
        settings: vec![StoredEngineOption { name: "MultiPV".into(), kind: "spin".into(), value: json!(1), min: Some(1), max: Some(5), options: vec![] }],
        ..Default::default()
    }
}

pub fn default_fairy_stockfish_entry() -> StoredEngineSummary {
    StoredEngineSummary {
        id: "fairy-stockfish".to_owned(),
        name: "Fairy-Stockfish".to_owned(),
        version: Some("14.0.1".to_owned()),
        kind: "local".to_owned(),
        path: Some(String::new()),
        elo: Some(3300),
        enabled: Some(true),
        loaded: Some(false),
        settings: vec![
            StoredEngineOption { name: "Threads".into(), kind: "spin".into(), value: json!(1), min: Some(1), max: Some(256), options: vec![] },
            StoredEngineOption { name: "Hash".into(), kind: "spin".into(), value: json!(64), min: Some(1), max: Some(32768), options: vec![] },
            StoredEngineOption { name: "MultiPV".into(), kind: "spin".into(), value: json!(1), min: Some(1), max: Some(500), options: vec![] },
            StoredEngineOption { name: "UCI_Variant".into(), kind: "combo".into(), value: json!("chess"), options: vec!["chess".into(),"antichess".into(),"atomic".into(),"crazyhouse".into(),"horde".into(),"kingofthehill".into(),"racingkings".into(),"3check".into()], min: None, max: None },
        ],
        ..Default::default()
    }
}

fn ensure_required_settings(engine: &mut StoredEngineSummary) {
    let required = [("Threads", "spin", json!(1)), ("Hash", "spin", json!(64)), ("MultiPV", "spin", json!(1))];
    for (name, kind, default) in required {
        if !engine.settings.iter().any(|s| s.name.eq_ignore_ascii_case(name)) {
            engine.settings.push(StoredEngineOption { name: name.into(), kind: kind.into(), value: default, min: Some(1), max: None, options: vec![] });
        }
    }
}

pub fn autodetect_engine_name(path: &str) -> String {
    let file = Path::new(path).file_name().and_then(|s| s.to_str()).unwrap_or(path);
    let stem = file.rsplit_once('.').map(|(a, _)| a).unwrap_or(file);
    stem.replace(['-', '_'], " ").trim().to_owned()
}

pub fn apply_engines_action_full(state: &mut EnginesUiState, engines_json: &Path, action: EnginesAction) {
    match action {
        EnginesAction::SearchChanged(q) => state.search = q,
        EnginesAction::SelectEngine(id) => state.selected_id = Some(id),
        EnginesAction::OpenAddModal(tab) => { state.add_tab = tab; state.modal = EngineModal::AddEngine { tab }; state.status = None; }
        EnginesAction::SetAddTab(tab) => { state.add_tab = tab; state.modal = EngineModal::AddEngine { tab }; }
        EnginesAction::OpenEditJson => {
            let entries = load_engine_summaries(engines_json);
            state.json_draft = serde_json::to_string_pretty(&entries).unwrap_or_else(|_| "[]".to_owned());
            state.modal = EngineModal::EditJson;
        }
        EnginesAction::OpenKibitzers => state.modal = EngineModal::Kibitzers,
        EnginesAction::OpenVariantEngine { variant_label, rejected_engine_name } => {
            state.modal = EngineModal::VariantEngine { variant_label, rejected_engine_name };
        }
        EnginesAction::RequestDelete(index) => state.modal = EngineModal::ConfirmDelete { index },
        EnginesAction::ToggleKibitzer(id) => {
            if let Some(pos) = state.kibitzer_ids.iter().position(|k| k == &id) { state.kibitzer_ids.remove(pos); }
            else { state.kibitzer_ids.push(id); }
        }
        EnginesAction::RemoveAllKibitzers => state.kibitzer_ids.clear(),
        EnginesAction::SelectVariantEngine(id) => { state.selected_id = Some(id); state.modal = EngineModal::None; }
        EnginesAction::CloseModal => state.modal = EngineModal::None,
        // form fields are held in state; host can set them before calling add helpers
        EnginesAction::ConfirmDelete(index) => {
            let mut entries = load_engine_summaries(engines_json);
            if index < entries.len() {
                let removed = entries.remove(index);
                if let Err(e) = save_engine_summaries(engines_json, &entries) { state.status = Some(e); }
                else {
                    if state.selected_id.as_deref() == Some(&removed.id) { state.selected_id = entries.first().map(|e| e.id.clone()); }
                    state.status = Some("Engine removed".to_owned());
                }
            }
            state.modal = EngineModal::None;
        }
        EnginesAction::DuplicateEngine(id) => {
            let mut entries = load_engine_summaries(engines_json);
            if let Some(pos) = entries.iter().position(|e| e.id == id) {
                let mut copy = entries[pos].clone();
                copy.id = next_engine_id();
                copy.name = format!("{} (copy)", copy.name);
                entries.insert(pos + 1, copy.clone());
                if let Err(e) = save_engine_summaries(engines_json, &entries) { state.status = Some(e); }
                else { state.selected_id = Some(copy.id); state.status = Some("Engine duplicated".to_owned()); }
            }
        }
        EnginesAction::ResetEngine(id) => {
            let mut entries = load_engine_summaries(engines_json);
            if let Some(e) = entries.iter_mut().find(|e| e.id == id) {
                e.settings.clear();
                e.go = Some(StoredGoMode::infinite());
                ensure_required_settings(e);
                if let Err(err) = save_engine_summaries(engines_json, &entries) { state.status = Some(err); }
                else { state.status = Some("Engine settings reset".to_owned()); }
            }
        }
        
        EnginesAction::SetCloudMultiPv { id, value } => {
            let clamped = value.clamp(1, 5);
            update_engine(engines_json, &id, |e| {
                e.multipv = Some(clamped);
                if let Some(s) = e.settings.iter_mut().find(|s| s.name.eq_ignore_ascii_case("MultiPV")) { s.value = json!(clamped); }
                else { e.settings.push(StoredEngineOption { name: "MultiPV".into(), kind: "spin".into(), value: json!(clamped), min: Some(1), max: Some(5), options: vec![] }); }
            });
        }
        EnginesAction::SetGoMode { id, mode } => {
            update_engine(engines_json, &id, |e| { e.go = Some(mode); });
        }
        EnginesAction::SetUciOption { id, name, value } => {
            update_engine(engines_json, &id, |e| {
                if let Some(s) = e.settings.iter_mut().find(|s| s.name == name) { s.value = value; }
                else { e.settings.push(StoredEngineOption { name, kind: "string".into(), value, min: None, max: None, options: vec![] }); }
            });
        }
        
        EnginesAction::SaveJson => {
            match serde_json::from_str::<Vec<StoredEngineSummary>>(&state.json_draft) {
                Ok(entries) => {
                    if let Err(e) = save_engine_summaries(engines_json, &entries) { state.status = Some(e); }
                    else { state.status = Some("Engine JSON saved".to_owned()); state.modal = EngineModal::None; }
                }
                Err(e) => { state.status = Some(format!("Invalid JSON: {e}")); }
            }
        }
        
        EnginesAction::OpenFunEngine => {
            if state.add_path.trim().is_empty() {
                state.add_tab = AddEngineTab::Local;
                state.modal = EngineModal::AddEngine { tab: AddEngineTab::Local };
                state.status = Some(t("Engines.Add.BinaryFile.Desc"));
                return;
            }
            let mut entries = load_engine_summaries(engines_json);
            let name = if state.add_name.trim().is_empty() { autodetect_engine_name(state.add_path.trim()) } else { state.add_name.trim().to_owned() };
            let mut engine = StoredEngineSummary {
                id: next_engine_id(),
                name: name.clone(),
                kind: "local".to_owned(),
                version: (!state.add_version.trim().is_empty()).then(|| state.add_version.trim().to_owned()),
                path: Some(state.add_path.trim().to_owned()),
                image: (!state.add_image.trim().is_empty()).then(|| state.add_image.trim().to_owned()),
                elo: state.add_elo.trim().parse::<i64>().ok(),
                loaded: Some(true),
                enabled: Some(true),
                settings: vec![],
                ..Default::default()
            };
            ensure_required_settings(&mut engine);
            entries.push(engine.clone());
            if let Err(e) = save_engine_summaries(engines_json, &entries) { state.status = Some(e); }
            else {
                state.selected_id = Some(engine.id);
                state.status = Some(format!("Engine '{}' added. Edit JSON/path as needed.", name));
                state.add_name.clear(); state.add_path.clear(); state.add_elo.clear(); state.add_version.clear(); state.add_image.clear();
                state.modal = EngineModal::None;
            }
        }
        EnginesAction::DownloadFairyStockfish => {
            let mut entries = load_engine_summaries(engines_json);
            if let Some(existing) = entries.iter().find(|e| e.name.to_ascii_lowercase().contains("fairy-stockfish")) {
                state.selected_id = Some(existing.id.clone());
                state.status = Some("Fairy-Stockfish already present. Set/download binary path.".to_owned());
            } else {
                let engine = default_fairy_stockfish_entry();
                state.selected_id = Some(engine.id.clone());
                entries.push(engine);
                let _ = save_engine_summaries(engines_json, &entries);
                state.status = Some("Fairy-Stockfish entry added. Configure binary path or download via host.".to_owned());
            }
            state.modal = EngineModal::AddEngine { tab: AddEngineTab::Download };
        }
        
        EnginesAction::OpenFolder => {
            // handled by host where opener is available
        }
    }
}

fn update_engine(engines_json: &Path, id: &str, f: impl FnOnce(&mut StoredEngineSummary)) {
    let mut entries = load_engine_summaries(engines_json);
    if let Some(e) = entries.iter_mut().find(|e| e.id == id) {
        f(e);
        let _ = save_engine_summaries(engines_json, &entries);
    }
}

pub fn default_engine_catalog() -> Vec<EngineCatalogEntry> {
    vec![
        EngineCatalogEntry { name: "Stockfish".into(), version: "17.1".into(), elo: 3640, download_size: 0, download_url: "https://stockfishchess.org/download/".into(), image: "".into(), os: "any".into(), arch: "any".into(), bmi2: false, path_hint: "stockfish".into() },
        EngineCatalogEntry { name: "Fairy-Stockfish".into(), version: "14.0.1".into(), elo: 3300, download_size: 0, download_url: "https://github.com/fairy-stockfish/Fairy-Stockfish/releases".into(), image: "".into(), os: "any".into(), arch: "any".into(), bmi2: false, path_hint: "fairy-stockfish".into() },
        EngineCatalogEntry { name: "Leela Chess Zero".into(), version: "latest".into(), elo: 3400, download_size: 0, download_url: "https://lczero.org/play/download/".into(), image: "".into(), os: "any".into(), arch: "any".into(), bmi2: false, path_hint: "lc0".into() },
    ]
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

fn filtered_engines<'a>(entries: &'a [StoredEngineSummary], search: &str) -> Vec<(usize, &'a StoredEngineSummary)> {
    let needle = search.trim().to_ascii_lowercase();
    entries.iter().enumerate().filter(|(_, item)| {
        if needle.is_empty() { return true; }
        item.name.to_ascii_lowercase().contains(&needle)
            || item.id.to_ascii_lowercase().contains(&needle)
            || item.kind.to_ascii_lowercase().contains(&needle)
            || item.path.as_deref().is_some_and(|p| p.to_ascii_lowercase().contains(&needle))
            || item.version.as_deref().is_some_and(|v| v.to_ascii_lowercase().contains(&needle))
            || item.elo.is_some_and(|e| e.to_string().contains(&needle))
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

fn modal_footer(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    gpui_ui::h_flex()
        .w_full()
        .justify_end()
        .gap(px(metrics.spacing.sm))
        .pt(px(metrics.spacing.sm))
        .border_t_1()
        .border_color(rgba(tokens.border_subtle))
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
                .child(section_title(t("Workbench.Engines"), tokens, scale))
                .child(soft_count_pill(format!("{engines_loaded}/{}", entries.len()), tokens, metrics, scale)),
        )
        .child(mono_row(tokens, metrics, t("Workbench.Engines"), format!("{engines_loaded}/{}", entries.len()), scale));
    if entries.is_empty() {
        return panel.child(calm_empty_panel("Engines.Title", "Board.Analysis.NoEngineHint", tokens, metrics, scale));
    }
    for (index, entry) in entries.iter().enumerate() {
        let is_selected = selected == Some(index);
        let subtitle = entry.version.clone().or_else(|| entry.elo.map(|e| e.to_string())).unwrap_or_else(|| entry.kind.clone());
        let name = if is_selected { format!("▸ {}", entry.name) } else { entry.name.clone() };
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
    let toolbar = gpui_ui::h_flex().w_full().min_w_0().gap(px(metrics.spacing.xs))
        .child(gpui_ui::adaptive_input_frame(tokens, metrics).flex_1().min_w_0().rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(if state.search.is_empty() { muted(t("Common.Search"), tokens, scale) } else { label(state.search.clone(), TextRole::Body, scale, tokens.ink).truncate() }))
        .child(action_button("eng-open-folder", t("Common.OpenFolder"), ButtonVariant::Default, EnginesAction::OpenFolder, &on_action, tokens, metrics))
        .child(action_button("eng-add-new", format!("+ {}", t("Engines.Add.Title")), ButtonVariant::Filled, EnginesAction::OpenAddModal(state.add_tab), &on_action, tokens, metrics));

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
                .child(section_title(t("Engines.Title"), tokens, scale))
                .child(soft_count_pill(format!("{engines_loaded}/{}", entries.len()), tokens, metrics, scale)),
        )
        .child(toolbar);
    if let Some(status) = &state.status { panel = panel.child(muted(status.clone(), tokens, scale)); }
    if filtered.is_empty() {
        let (title_key, detail_key) = if entries.is_empty() { ("Engines.Empty.NoInstalled", "Engines.Empty.AddHint") } else { ("Common.NoResults", "Board.Analysis.NoEngineHint") };
        return panel.child(calm_empty_panel(title_key, detail_key, tokens, metrics, scale));
    }
    let hover = rgba(tokens.hover);
    let active_bg = rgba(tokens.accent_soft);
    let active_border = rgba(tokens.accent_border);
    let subtle_border = rgba(tokens.border_subtle);
    let mut list = gpui_ui::v_flex()
        .id("engines-list-scroll")
        .w_full()
        .flex_1()
        .min_h_0()
        .gap(px(metrics.spacing.xs))
        .overflow_y_scroll();
    for (idx, entry) in filtered {
        let is_selected = state.selected_id.as_deref() == Some(entry.id.as_str());
        let is_missing = entry.is_missing();
        let eng_id = entry.id.clone();
        let cb_select = Rc::clone(&on_action);
        let kind_label = if entry.kind == "cloud" { t("Engines.Add.Cloud") } else { t("Common.Local") };
        let meta = match (entry.elo, &entry.version) {
            (Some(elo), Some(ver)) => format!("{kind_label} · {elo} · {ver}"),
            (Some(elo), None) => format!("{kind_label} · {elo}"),
            (None, Some(ver)) => format!("{kind_label} · {ver}"),
            (None, None) => kind_label,
        };
        let mut badges = gpui_ui::h_flex().gap(px(metrics.spacing.xs)).items_center().child(muted(meta, tokens, scale));
        if !entry.is_enabled() { badges = badges.child(soft_count_pill(t("Common.Off"), tokens, metrics, scale)); }
        if is_missing { badges = badges.child(badge(t("Common.Error"), tokens.warning, tokens, metrics, scale)); }
        if entry.loaded.unwrap_or(false) { badges = badges.child(badge(t("Common.Installed"), tokens.success, tokens, metrics, scale)); }
        let item = gpui_ui::v_flex().id(("eng-card", idx)).w_full().min_w_0().gap(px(metrics.spacing.xxs))
            .px(px(metrics.spacing.md)).py(px(metrics.spacing.sm)).rounded(px(tokens.radii.md)).border_1()
            .border_color(if is_selected { active_border } else { subtle_border })
            .bg(if is_selected { active_bg } else { gpui::rgba(0x0000_0000) })
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .on_click(move |_, _, _| { cb_select(EnginesAction::SelectEngine(eng_id.clone())); })
            .child(label(entry.name.clone(), TextRole::Body, scale, tokens.ink).font_weight(if is_selected { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }).truncate())
            .child(badges);
        list = list.child(item);
    }
    panel.child(list)
}

fn render_uci_option_control(
    engine_id: &str, opt: &StoredEngineOption, idx: usize,
    on_action: &Rc<dyn Fn(EnginesAction)>, tokens: &ThemeTokens, metrics: &LayoutMetrics, scale: FontScale,
) -> Div {
    let hover = rgba(tokens.hover);
    let mut row_el = gpui_ui::h_flex().w_full().justify_between().items_center().gap(px(metrics.spacing.sm))
        .px(px(metrics.spacing.sm)).py(px(metrics.spacing.xxs)).rounded(px(tokens.radii.md))
        .hover(move |s| s.bg(hover))
        .child(muted(opt.name.clone(), tokens, scale));
    match opt.kind.as_str() {
        "check" => {
            let checked = opt.value.as_bool().unwrap_or(false);
            row_el = row_el.child(action_button(("uci-check", idx), if checked { t("Common.On") } else { t("Common.Off") }, if checked { ButtonVariant::Light } else { ButtonVariant::Default }, EnginesAction::SetUciOption { id: engine_id.to_owned(), name: opt.name.clone(), value: serde_json::Value::Bool(!checked) }, on_action, tokens, metrics));
        }
        "spin" => {
            let current = opt.value.as_i64().unwrap_or(opt.min.unwrap_or(0));
            let dec = opt.min.map_or(current - 1, |m| (current - 1).max(m));
            let inc = opt.max.map_or(current + 1, |m| (current + 1).min(m));
            row_el = row_el.child(gpui_ui::h_flex().gap(px(metrics.spacing.xs))
                .child(action_button(("uci-spin-dec", idx), "-", ButtonVariant::Default, EnginesAction::SetUciOption { id: engine_id.to_owned(), name: opt.name.clone(), value: json!(dec) }, on_action, tokens, metrics))
                .child(soft_count_pill(current.to_string(), tokens, metrics, scale))
                .child(action_button(("uci-spin-inc", idx), "+", ButtonVariant::Default, EnginesAction::SetUciOption { id: engine_id.to_owned(), name: opt.name.clone(), value: json!(inc) }, on_action, tokens, metrics)));
        }
        "combo" => {
            let current = opt.value.as_str().unwrap_or("").to_owned();
            let mut choices = gpui_ui::h_flex().flex_1().min_w_0().justify_end().gap(px(metrics.spacing.xs)).flex_wrap();
            for (c_idx, choice) in opt.options.iter().enumerate() {
                choices = choices.child(action_button(("uci-combo", idx * 100 + c_idx), choice.clone(), if *choice == current { ButtonVariant::Filled } else { ButtonVariant::Default }, EnginesAction::SetUciOption { id: engine_id.to_owned(), name: opt.name.clone(), value: serde_json::Value::String(choice.clone()) }, on_action, tokens, metrics));
            }
            row_el = row_el.child(choices);
        }
        _ => {
            let text = opt.value.as_str().map(str::to_owned).unwrap_or_else(|| opt.value.to_string());
            row_el = row_el.child(muted(text, tokens, scale));
        }
    }
    row_el
}

pub fn render_engine_detail(
    engines_json: &Path, selected: Option<usize>, tokens: &ThemeTokens, metrics: &LayoutMetrics, scale: FontScale,
) -> Div {
    let entries = load_engine_summaries(engines_json);
    let Some(entry) = selected.and_then(|idx| entries.get(idx)).or_else(|| entries.first()) else {
        return card(tokens, metrics)
            .rounded(px(tokens.radii.lg))
            .border_aero(tokens.border_subtle)
            .flex_1().w_full().h_full().min_h_0()
            .child(calm_empty_panel("Engines.Settings.NoEngine", "Board.Analysis.NoEngineHint", tokens, metrics, scale));
    };
    let mut detail = card(tokens, metrics)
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
                .child(section_title(entry.name.clone(), tokens, scale)),
        )
        .child(mono_row(tokens, metrics, t("Common.Name"), entry.name.clone(), scale))
        .child(mono_row(tokens, metrics, t("Files.FileType"), entry.kind.clone(), scale));
    if let Some(version) = &entry.version { detail = detail.child(mono_row(tokens, metrics, t("Common.Version"), version.clone(), scale)); }
    if let Some(path) = &entry.path { detail = detail.child(mono_row(tokens, metrics, t("Settings.Directories"), path.clone(), scale)); }
    if let Some(url) = &entry.url { detail = detail.child(mono_row(tokens, metrics, t("Import.GameURL"), url.clone(), scale)); }
    detail.child(muted(engines_json.display().to_string(), tokens, scale))
}

pub fn render_engine_detail_interactive(
    engines_json: &Path, state: &EnginesUiState, on_action: Rc<dyn Fn(EnginesAction)>,
    tokens: &ThemeTokens, metrics: &LayoutMetrics, scale: FontScale,
) -> Div {
    let entries = load_engine_summaries(engines_json);
    let selected = state.selected_id.as_deref().and_then(|id| entries.iter().enumerate().find(|(_, e)| e.id == id)).or_else(|| entries.iter().enumerate().next());
    let Some((index, entry)) = selected else {
        return card(tokens, metrics)
            .rounded(px(tokens.radii.lg))
            .border_aero(tokens.border_subtle)
            .flex_1().w_full().h_full().min_h_0()
            .child(calm_empty_panel("Engines.Settings.NoEngine", "Board.Analysis.NoEngineHint", tokens, metrics, scale));
    };
    let header = gpui_ui::h_flex()
        .w_full()
        .justify_between()
        .items_center()
        .gap(px(metrics.spacing.sm))
        .pb(px(metrics.spacing.xs))
        .border_b_1()
        .border_color(rgba(tokens.border_subtle))
        .child(section_title(entry.name.clone(), tokens, scale))
        .child(gpui_ui::h_flex().gap(px(metrics.spacing.xs))
            .child(badge(if entry.kind == "cloud" { t("Engines.Add.Cloud") } else { t("Common.Local") }, tokens.accent, tokens, metrics, scale))
            .child(if entry.is_enabled() {
                badge(t("Common.On"), tokens.success, tokens, metrics, scale)
            } else {
                soft_count_pill(t("Common.Off"), tokens, metrics, scale)
            }));

    let mut body = gpui_ui::v_flex()
        .id("engine-detail-scroll")
        .w_full()
        .flex_1()
        .min_h_0()
        .gap(px(metrics.spacing.xs))
        .overflow_y_scroll();
    if let Some(status) = &state.status { body = body.child(muted(status.clone(), tokens, scale)); }
    if let Some(test) = &state.test_result { body = body.child(muted(test.clone(), tokens, scale)); }

    if entry.kind == "cloud" {
        let current_mpv = entry.multipv.unwrap_or(1).clamp(1, 5);
        let mut mpv_row = gpui_ui::h_flex().w_full().gap(px(metrics.spacing.xs)).child(muted(t("Engines.Settings.NumOfLines"), tokens, scale));
        for v in 1..=5u8 {
            mpv_row = mpv_row.child(action_button(("cloud-mpv", v as usize), v.to_string(), if current_mpv == v { ButtonVariant::Filled } else { ButtonVariant::Default }, EnginesAction::SetCloudMultiPv { id: entry.id.clone(), value: v }, &on_action, tokens, metrics));
        }
        body = body.child(mono_row(tokens, metrics, t("Common.Name"), entry.name.clone(), scale)).child(mpv_row);
        if let Some(url) = &entry.url { body = body.child(mono_row(tokens, metrics, t("Import.GameURL"), url.clone(), scale)); }
        return card(tokens, metrics)
            .rounded(px(tokens.radii.lg))
            .border_aero(tokens.border_subtle)
            .gap(px(metrics.spacing.sm))
            .flex_1().w_full().h_full().min_h_0().overflow_hidden()
            .child(header)
            .child(body)
            .child(modal_footer(tokens, metrics).child(action_button("cloud-remove", t("Common.Remove"), ButtonVariant::Default, EnginesAction::RequestDelete(index), &on_action, tokens, metrics)));
    }

    if entry.is_missing() { body = body.child(badge(t("Common.RequirePath"), tokens.warning, tokens, metrics, scale)); }
    body = body
        .child(mono_row(tokens, metrics, t("Common.Name"), entry.name.clone(), scale))
        .child(mono_row(tokens, metrics, t("Common.Version"), entry.version.clone().unwrap_or_else(|| "?".to_owned()), scale))
        .child(mono_row(tokens, metrics, "ELO", entry.display_elo(), scale))
        .child(mono_row(tokens, metrics, t("Settings.Directories"), entry.path.clone().unwrap_or_default(), scale));

    let current_go = entry.go.as_ref().map(|g| g.kind.as_str()).unwrap_or("Infinite");
    let go_modes = [("Infinite", t("GoMode.Infinite")), ("Depth", t("GoMode.Depth")), ("Nodes", t("GoMode.Nodes")), ("Time", t("GoMode.Time"))];
    let mut go_bar = gpui_ui::h_flex().w_full().flex_wrap().items_center().gap(px(metrics.spacing.xs)).child(muted(t("Engines.Settings.SearchSettings"), tokens, scale));
    for (idx2, (mode_key, mode_label)) in go_modes.iter().enumerate() {
        let existing = entry.go.as_ref().filter(|g| g.kind.eq_ignore_ascii_case(mode_key)).and_then(|g| g.value);
        let mode = match *mode_key {
            "Infinite" => StoredGoMode::infinite(),
            "Depth" => StoredGoMode::depth(existing.unwrap_or(20)),
            "Nodes" => StoredGoMode::nodes(existing.unwrap_or(1_000_000)),
            "Time" => StoredGoMode::time_ms(existing.unwrap_or(1_000)),
            _ => StoredGoMode::infinite(),
        };
        go_bar = go_bar.child(action_button(("eng-gomode", idx2), mode_label.clone(), if current_go.eq_ignore_ascii_case(mode_key) { ButtonVariant::Filled } else { ButtonVariant::Default }, EnginesAction::SetGoMode { id: entry.id.clone(), mode }, &on_action, tokens, metrics));
    }
    body = body.child(go_bar);

    if !entry.settings.is_empty() {
        let mut opts = gpui_ui::v_flex().w_full().gap(px(metrics.spacing.xs))
            .pt(px(metrics.spacing.sm)).border_t_1().border_color(rgba(tokens.border_subtle))
            .child(section_title(t("Engines.Settings.AdvancedSettings"), tokens, scale));
        for (i, opt) in entry.settings.iter().enumerate() { opts = opts.child(render_uci_option_control(&entry.id, opt, i, &on_action, tokens, metrics, scale)); }
        body = body.child(opts);
    } else {
        body = body.child(muted("No UCI options stored. Use Edit JSON / Reset to configure.", tokens, scale));
    }

    card(tokens, metrics)
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.sm))
        .flex_1().w_full().h_full().min_h_0().overflow_hidden()
        .child(header)
        .child(body)
        .child(gpui_ui::h_flex().w_full().flex_wrap().gap(px(metrics.spacing.xs))
            .pt(px(metrics.spacing.sm)).border_t_1().border_color(rgba(tokens.border_subtle))
            .child(action_button("eng-edit-json", t("Engines.Settings.EditJSON"), ButtonVariant::Default, EnginesAction::OpenEditJson, &on_action, tokens, metrics))
            .child(action_button("eng-reset", t("Engines.Settings.Reset"), ButtonVariant::Default, EnginesAction::ResetEngine(entry.id.clone()), &on_action, tokens, metrics))
            .child(action_button("eng-duplicate", t("Common.Duplicate"), ButtonVariant::Default, EnginesAction::DuplicateEngine(entry.id.clone()), &on_action, tokens, metrics))
            .child(action_button("eng-kibitzers", t("Kibitzers.Title"), ButtonVariant::Light, EnginesAction::OpenKibitzers, &on_action, tokens, metrics))
            .child(action_button("eng-remove", t("Common.Remove"), ButtonVariant::Subtle, EnginesAction::RequestDelete(index), &on_action, tokens, metrics)))
}

fn input_row(label_text: &str, value: &str, _placeholder: &str, tokens: &ThemeTokens, metrics: &LayoutMetrics, scale: FontScale) -> Div {
    gpui_ui::v_flex().w_full().gap(px(metrics.spacing.xxs))
        .child(muted(label_text.to_owned(), tokens, scale))
        .child(gpui_ui::adaptive_input_frame(tokens, metrics).w_full().rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(if value.is_empty() { muted(_placeholder.to_owned(), tokens, scale) } else { label(value.to_owned(), TextRole::Body, scale, tokens.ink).truncate() }))
}

pub fn render_add_engine_modal(
    state: &EnginesUiState, on_action: Rc<dyn Fn(EnginesAction)>,
    tokens: &ThemeTokens, metrics: &LayoutMetrics, scale: FontScale,
) -> Div {
    let active_tab = match state.modal { EngineModal::AddEngine { tab } => tab, _ => state.add_tab };
    let tabs = gpui_ui::h_flex().w_full().gap(px(metrics.spacing.xs))
        .child(action_button("eng-add-tab-dl", t("Common.Download"), if active_tab == AddEngineTab::Download { ButtonVariant::Filled } else { ButtonVariant::Default }, EnginesAction::SetAddTab(AddEngineTab::Download), &on_action, tokens, metrics))
        .child(action_button("eng-add-tab-cloud", t("Engines.Add.Cloud"), if active_tab == AddEngineTab::Cloud { ButtonVariant::Filled } else { ButtonVariant::Default }, EnginesAction::SetAddTab(AddEngineTab::Cloud), &on_action, tokens, metrics))
        .child(action_button("eng-add-tab-local", t("Common.Local"), if active_tab == AddEngineTab::Local { ButtonVariant::Filled } else { ButtonVariant::Default }, EnginesAction::SetAddTab(AddEngineTab::Local), &on_action, tokens, metrics));

    let body = match active_tab {
        AddEngineTab::Download => {
            let mut col = gpui_ui::v_flex().w_full().gap(px(metrics.spacing.sm))
                .child(muted(t("Common.Download"), tokens, scale))
                .child(action_button("eng-dl-fairy", t("VariantEngine.DownloadFairyStockfish"), ButtonVariant::Light, EnginesAction::DownloadFairyStockfish, &on_action, tokens, metrics));
            let catalog = if state.catalog.is_empty() { default_engine_catalog() } else { state.catalog.clone() };
            for (i, entry) in catalog.iter().enumerate() {
                col = col.child(gpui_ui::h_flex().w_full().justify_between().items_center().gap(px(metrics.spacing.sm))
                    .px(px(metrics.spacing.md)).py(px(metrics.spacing.sm)).rounded(px(tokens.radii.md))
                    .border_aero(tokens.border_subtle).bg_aero(tokens.surface_subtle)
                    .child(gpui_ui::v_flex().min_w_0().flex_1().gap(px(metrics.spacing.xxs))
                        .child(label(format!("{} {}", entry.name, entry.version), TextRole::Body, scale, tokens.ink).font_weight(FontWeight::SEMIBOLD))
                        .child(muted(format!("ELO {} · {} {}", entry.elo, entry.os, entry.arch), tokens, scale)))
                    .child(muted(entry.download_url.clone(), tokens, scale).flex_none()));
                let _ = i;
            }
            col.child(muted("Use Edit JSON to add downloaded engine path after install.", tokens, scale))
        }
        AddEngineTab::Cloud => gpui_ui::v_flex().w_full().gap(px(metrics.spacing.sm))
            .child(muted("Cloud engines (presets): ChessDB / Lichess Cloud. Add via Edit JSON or preconfigured entry.", tokens, scale))
            .child(muted("ChessDB: https://www.chessdb.cn/cdb.php", tokens, scale))
            .child(muted("Lichess Cloud: https://lichess.org/api/cloud-eval", tokens, scale))
            .child(action_button("eng-open-json-cloud", t("Engines.Settings.EditJSON"), ButtonVariant::Light, EnginesAction::OpenEditJson, &on_action, tokens, metrics)),
        AddEngineTab::Local => gpui_ui::v_flex().w_full().gap(px(metrics.spacing.sm))
            .child(muted("Local engine: set name/path/elo in engines.json (Edit JSON) or add a template.", tokens, scale))
            .child(input_row(&t("Common.Name"), &state.add_name, &t("Engines.Add.Name.Autodetect"), tokens, metrics, scale))
            .child(input_row(&t("Common.Version"), &state.add_version, "?", tokens, metrics, scale))
            .child(input_row("ELO", &state.add_elo, &t("Common.Unknown"), tokens, metrics, scale))
            .child(input_row(&t("Engines.Add.BinaryFile"), &state.add_path, &t("Engines.Add.BinaryFile.Desc"), tokens, metrics, scale))
            .child(input_row(&t("Engines.Add.ImageFile"), &state.add_image, &t("Engines.Add.ImageFile.Desc"), tokens, metrics, scale))
            .child(gpui_ui::h_flex().gap(px(metrics.spacing.xs))
                .child(action_button("eng-add-template", t("Common.Add"), ButtonVariant::Filled, EnginesAction::OpenFunEngine, &on_action, tokens, metrics))
                .child(action_button("eng-add-json", t("Engines.Settings.EditJSON"), ButtonVariant::Default, EnginesAction::OpenEditJson, &on_action, tokens, metrics))),
    };

    let mut body_col = gpui_ui::v_flex()
        .w_full()
        .gap(px(metrics.spacing.md))
        .child(tabs)
        .child(body);
    if let Some(status) = &state.status { body_col = body_col.child(muted(status.clone(), tokens, scale)); }
    let body_scroll = div()
        .id("eng-add-modal-body")
        .w_full()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(body_col);
    card(tokens, metrics)
        .w(px(620.0))
        .max_w_full()
        .max_h(px(720.0))
        .overflow_hidden()
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.md))
        .child(modal_header(t("Engines.Add.Title"), tokens, metrics, scale))
        .child(body_scroll)
        .child(modal_footer(tokens, metrics).child(action_button("eng-add-close", t("Common.Close"), ButtonVariant::Default, EnginesAction::CloseModal, &on_action, tokens, metrics)))
}

pub fn render_engine_json_modal(state: &EnginesUiState, on_action: Rc<dyn Fn(EnginesAction)>, tokens: &ThemeTokens, metrics: &LayoutMetrics, scale: FontScale) -> Div {
    let body = div()
        .id("eng-json-modal-body")
        .w_full()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(
            gpui_ui::v_flex()
                .w_full()
                .gap(px(metrics.spacing.sm))
                .child(muted("Edit engines.json and Save.", tokens, scale))
                .child(
                    div()
                        .id("eng-json-scroll")
                        .w_full()
                        .min_h(px(260.0))
                        .max_h(px(440.0))
                        .overflow_y_scroll()
                        .p(px(metrics.spacing.sm))
                        .rounded(px(tokens.radii.md))
                        .border_aero(tokens.border_subtle)
                        .bg_aero(tokens.surface_subtle)
                        .child(
                            label(if state.json_draft.is_empty() { "[]".to_owned() } else { state.json_draft.clone() }, TextRole::Caption, scale, tokens.ink)
                                .w_full()
                                .min_w_0()
                                .whitespace_normal(),
                        ),
                ),
        );
    card(tokens, metrics)
        .w(px(680.0))
        .max_w_full()
        .max_h(px(720.0))
        .overflow_hidden()
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.md))
        .child(modal_header(t("Engines.Settings.EditJSON"), tokens, metrics, scale))
        .child(body)
        .child(modal_footer(tokens, metrics)
            .child(action_button("eng-json-cancel", t("Common.Cancel"), ButtonVariant::Default, EnginesAction::CloseModal, &on_action, tokens, metrics))
            .child(action_button("eng-json-save", t("Common.Save"), ButtonVariant::Filled, EnginesAction::SaveJson, &on_action, tokens, metrics)))
}

pub fn render_engine_delete_modal(index: usize, on_action: Rc<dyn Fn(EnginesAction)>, tokens: &ThemeTokens, metrics: &LayoutMetrics, scale: FontScale) -> Div {
    let body = div()
        .id("eng-del-modal-body")
        .w_full()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(muted("Remove this engine from engines.json?", tokens, scale));
    card(tokens, metrics)
        .w(px(420.0))
        .max_h(px(420.0))
        .overflow_hidden()
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.md))
        .child(modal_header(t("Common.Remove"), tokens, metrics, scale))
        .child(body)
        .child(modal_footer(tokens, metrics)
            .child(action_button("eng-del-cancel", t("Common.Cancel"), ButtonVariant::Default, EnginesAction::CloseModal, &on_action, tokens, metrics))
            .child(action_button("eng-del-confirm", t("Common.Remove"), ButtonVariant::Filled, EnginesAction::ConfirmDelete(index), &on_action, tokens, metrics)))
}

pub fn render_kibitzers_modal(state: &EnginesUiState, engines_json: &Path, on_action: Rc<dyn Fn(EnginesAction)>, tokens: &ThemeTokens, metrics: &LayoutMetrics, scale: FontScale) -> Div {
    let entries = load_engine_summaries(engines_json);
    let mut list = gpui_ui::v_flex().w_full().gap(px(metrics.spacing.xs));
    for (i, e) in entries.iter().enumerate() {
        let selected = state.kibitzer_ids.iter().any(|id| id == &e.id);
        list = list.child(action_button(("kib", i), format!("{} {}", if selected { "✓" } else { " " }, e.name), if selected { ButtonVariant::Light } else { ButtonVariant::Default }, EnginesAction::ToggleKibitzer(e.id.clone()), &on_action, tokens, metrics));
    }
    if entries.is_empty() {
        list = list.child(muted(t("DeepAnalysis.NoLocalEngines"), tokens, scale));
    }
    let body = div()
        .id("kibitzers-modal-body")
        .w_full()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(gpui_ui::v_flex().w_full().gap(px(metrics.spacing.sm))
            .child(muted(t("Kibitzers.SelectEngines"), tokens, scale))
            .child(list));
    card(tokens, metrics)
        .w(px(520.0))
        .max_h(px(640.0))
        .overflow_hidden()
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.md))
        .child(modal_header(t("Kibitzers.Title"), tokens, metrics, scale))
        .child(body)
        .child(gpui_ui::h_flex().w_full().justify_between().gap(px(metrics.spacing.sm))
            .pt(px(metrics.spacing.sm)).border_t_1().border_color(rgba(tokens.border_subtle))
            .child(action_button("kib-clear", t("Kibitzers.None"), ButtonVariant::Default, EnginesAction::RemoveAllKibitzers, &on_action, tokens, metrics))
            .child(action_button("kib-close", t("Common.Close"), ButtonVariant::Filled, EnginesAction::CloseModal, &on_action, tokens, metrics)))
}
