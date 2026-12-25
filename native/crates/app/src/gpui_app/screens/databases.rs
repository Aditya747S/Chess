//! Databases screen backed by pure `db::DatabaseFormat` inspection of the
//! configured databases directory. Opening/querying DuckDB runs off-thread
//! behind the `duckdb` feature.

use std::path::{Path, PathBuf};

use db::DatabaseFormat;
use gpui::Div;
use ui::metrics::LayoutMetrics;
use ui::theme::ThemeTokens;
use ui::typography::FontScale;

use super::{badge, card, empty_state, mono_row, muted, row, section_title, t};

#[derive(Clone, Debug)]
pub struct DiscoveredDatabase {
    pub name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub format: DatabaseFormat,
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
        DatabaseFormat::DuckDb => format!("{:?}", DatabaseFormat::DuckDb),
        DatabaseFormat::LegacySqlite => format!("{:?}", DatabaseFormat::LegacySqlite),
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
            "Workbench.Databases",
            "Databases.Empty.NoInstalled",
            tokens,
            metrics,
            scale,
        ));
    }

    for entry in entries.iter().take(40) {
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
            format!("{} · {}", format_label(entry.format), format_size(entry.size_bytes)),
            scale,
        ));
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
                "Workbench.GameInfo",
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
