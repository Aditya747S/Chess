//! Engines Manager screen backed by `<engines_dir>/engines.json`.

use std::path::{Path, PathBuf};

use engine::{EngineConfig, EngineId};
use gpui::Div;
use serde::Deserialize;
use ui::metrics::LayoutMetrics;
use ui::theme::ThemeTokens;
use ui::typography::FontScale;

use super::{badge, card, empty_state, mono_row, muted, row, section_title, t};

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
}

/// Reads `<engines_dir>/engines.json` without modifying it. Returns an empty
/// list when the file does not yet exist or cannot be parsed.
pub fn load_engine_summaries(engines_json: &Path) -> Vec<StoredEngineSummary> {
    let Ok(raw) = std::fs::read_to_string(engines_json) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<StoredEngineSummary>>(&raw).unwrap_or_default()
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

    for (index, entry) in entries.iter().take(40).enumerate() {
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

pub fn render_engine_detail(
    engines_json: &Path,
    selected: Option<usize>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let entries = load_engine_summaries(engines_json);
    let Some(entry) = selected.and_then(|idx| entries.get(idx)).or_else(|| entries.first()) else {
        return card(tokens, metrics)
            .flex_1()
            .w_full()
            .h_full()
            .min_h_0()
            .child(empty_state(
                "Workbench.Engine",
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
        .child(mono_row(tokens, metrics, t("Training.Id"), entry.id.clone(), scale))
        .child(mono_row(tokens, metrics, t("Files.FileType"), entry.kind.clone(), scale));

    if let Some(version) = &entry.version {
        detail = detail.child(mono_row(tokens, metrics, t("Common.Version"), version.clone(), scale));
    }
    if let Some(path) = &entry.path {
        detail = detail.child(mono_row(tokens, metrics, t("Settings.Directories"), path.clone(), scale));
    }
    if let Some(url) = &entry.url {
        detail = detail.child(mono_row(tokens, metrics, t("Import.GameURL"), url.clone(), scale));
    }
    detail.child(muted(engines_json.display().to_string(), tokens, scale))
}
