//! Files browser screen backed by the user's configured `document_dir` and
//! sibling `.info` metadata JSON files (`{type, tags}`).

use std::path::{Path, PathBuf};

use gpui::Div;
use serde::Deserialize;
use ui::metrics::LayoutMetrics;
use ui::theme::ThemeTokens;
use ui::typography::FontScale;

use super::{badge, card, empty_state, mono_row, muted, row, section_title, t};

#[derive(Clone, Debug, Default, Deserialize)]
pub struct FileMeta {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct DiscoveredFile {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub meta: Option<FileMeta>,
}

fn read_sibling_meta(path: &Path) -> Option<FileMeta> {
    let info_path = path.with_extension("info");
    let raw = std::fs::read_to_string(info_path).ok()?;
    serde_json::from_str::<FileMeta>(&raw).ok()
}

/// Lists entries in `dir` without modifying anything. Directories sort first,
/// followed by `.pgn` and other user files.
pub fn scan_files_dir(dir: &Path) -> Vec<DiscoveredFile> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_owned) else {
            continue;
        };
        if name.starts_with('.') || name.ends_with(".info") {
            continue;
        }
        let metadata = entry.metadata().ok();
        let is_dir = metadata.as_ref().is_some_and(|m| m.is_dir());
        let size_bytes = metadata.as_ref().map(|m| m.len()).unwrap_or(0);
        let meta = if !is_dir && path.extension().and_then(|e| e.to_str()) == Some("pgn") {
            read_sibling_meta(&path)
        } else {
            None
        };
        found.push(DiscoveredFile {
            name,
            path,
            is_dir,
            size_bytes,
            meta,
        });
    }
    found.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    found
}

pub fn render_files_list(
    document_dir: &Path,
    settings_file: &Path,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let entries = scan_files_dir(document_dir);
    let mut panel = card(tokens, metrics)
        .flex_1()
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(section_title(t("Workbench.Files"), tokens, scale))
        .child(mono_row(
            tokens,
            metrics,
            t("Settings.Directories.Files"),
            document_dir.display().to_string(),
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("SideBar.Settings"),
            settings_file.display().to_string(),
            scale,
        ));

    if entries.is_empty() {
        return panel.child(empty_state(
            "Workbench.FilesBrowser",
            "Workbench.Files",
            tokens,
            metrics,
            scale,
        ));
    }

    for entry in entries.iter().take(40) {
        let tag = if entry.is_dir {
            t("Files.FileType.Folder")
        } else if let Some(meta) = &entry.meta {
            if meta.kind.is_empty() {
                t("Common.PGNFile")
            } else {
                meta.kind.clone()
            }
        } else {
            entry.size_bytes.to_string()
        };
        panel = panel.child(row(tokens, metrics, entry.name.clone(), tag, scale));
    }
    panel
}

pub fn render_files_detail(
    document_dir: &Path,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let entries = scan_files_dir(document_dir);
    let Some(first) = entries.first() else {
        return card(tokens, metrics)
            .flex_1()
            .w_full()
            .h_full()
            .min_h_0()
            .child(empty_state(
                "Workbench.FilesBrowser",
                "Workbench.Files",
                tokens,
                metrics,
                scale,
            ));
    };

    let kind_label = if first.is_dir {
        t("Files.FileType.Folder")
    } else {
        first
            .meta
            .as_ref()
            .map(|m| m.kind.clone())
            .filter(|k| !k.is_empty())
            .unwrap_or_else(|| t("Menu.File"))
    };
    card(tokens, metrics)
        .flex_1()
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(section_title(first.name.clone(), tokens, scale))
        .child(badge(kind_label, tokens.accent, tokens, metrics, scale))
        .child(mono_row(
            tokens,
            metrics,
            t("Settings.Directories"),
            first.path.display().to_string(),
            scale,
        ))
        .child(muted(
            ui::i18n::t_with(
                "PolyglotFactory.EntryCount",
                &[("count", entries.len().to_string().as_str())],
            )
            .into_owned(),
            tokens,
            scale,
        ))
}
