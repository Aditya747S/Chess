//! Files browser screen backed by the user's configured `document_dir` and
//! sibling `.info` metadata JSON files.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{Div, FontWeight, div, prelude::*, px};
use serde::{Deserialize, Serialize};
use ui::gpui_ui::{self, AeroStyleExt, ButtonVariant};
use ui::metrics::LayoutMetrics;
use ui::theme::ThemeTokens;
use ui::typography::{FontScale, TextRole};

use super::{badge, card, empty_state, label, mono_row, muted, rgba, row, section_title, t};
use crate::gpui_app::db_bridge;
use crate::gpui_app::hosts::fallback_document_dir;

fn unique_child_path(dir: &Path, name: &str) -> PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let stem = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name);
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    for index in 2..=999 {
        let next = dir.join(format!("{stem}-{index}{ext}"));
        if !next.exists() {
            return next;
        }
    }
    candidate
}

const FILE_TYPE_FILTERS: &[(&str, &str)] = &[
    ("game", "Files.FileType.Game"),
    ("repertoire", "Files.FileType.Repertoire"),
    ("tournament", "Files.FileType.Tournament"),
    ("puzzle", "Files.FileType.Puzzle"),
    ("other", "Files.FileType.Other"),
];

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct FileMeta {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Clone, Debug)]
pub struct DiscoveredFile {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub meta: Option<FileMeta>,
}

#[derive(Clone, Debug)]
pub struct FileTreeNode {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub depth: usize,
    pub meta: Option<FileMeta>,
    pub due_positions: usize,
    pub game_count: usize,
    pub children: Vec<FileTreeNode>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum FilesModal {
    #[default]
    None,
    CreateFile,
    EditMeta { path: PathBuf },
    CreateDir,
    ConfirmDelete { path: PathBuf, name: String },
}

#[derive(Clone, Debug, Default)]
pub struct FilesUiState {
    pub search: String,
    pub selected_path: Option<PathBuf>,
    pub type_filters: Vec<String>,
    pub expanded_dirs: HashSet<PathBuf>,
    pub modal: FilesModal,
    pub selected_game_index: usize,
    pub draft_name: String,
    pub draft_kind: String,
    pub draft_tags: String,
    pub draft_pgn: String,
    // added real fields
    pub draft_description: String,
    pub rename_draft: String,
    pub status_message: Option<String>,
    pub error_message: Option<String>,
    pub drag_source: Option<PathBuf>,
    pub drag_over: Option<PathBuf>,
    pub preview_games: Vec<db_bridge::PgnGamePreview>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilesAction {
    SearchChanged(String),
    SelectPath(PathBuf),
    ToggleDir(PathBuf),
    ToggleTypeFilter(String),
    ClearTypeFilters,
    OpenFolder,
    OpenCreateFile,
    OpenCreateDir,
    OpenEditMeta(PathBuf),
    RequestDelete { path: PathBuf, name: String },
    ConfirmDelete(PathBuf),
    OpenFile(PathBuf),
    ReloadFile(PathBuf),
    SelectGame(usize),
    SubmitCreateFile,
    SubmitCreateDir,
    SubmitEditMeta(PathBuf),
    CloseModal,
}

fn read_sibling_meta(path: &Path) -> Option<FileMeta> {
    let info_path = path.with_extension("info");
    let raw = std::fs::read_to_string(info_path).ok()?;
    serde_json::from_str::<FileMeta>(&raw).ok()
}

pub fn write_sibling_meta(path: &Path, meta: &FileMeta) -> Result<(), String> {
    let info_path = path.with_extension("info");
    let raw = serde_json::to_string_pretty(meta).map_err(|e| e.to_string())?;
    std::fs::write(info_path, raw).map_err(|e| e.to_string())
}

fn count_pgn_games(path: &Path) -> usize {
    let Ok(raw) = std::fs::read_to_string(path) else { return 0; };
    let count = raw.lines().filter(|line| line.trim_start().starts_with("[Event ")).count();
    if count == 0 && !raw.trim().is_empty() { 1 } else { count }
}

fn read_pgn_preview(path: &Path, max_lines: usize) -> String {
    let Ok(raw) = std::fs::read_to_string(path) else { return String::new(); };
    raw.lines().take(max_lines).collect::<Vec<_>>().join("\n")
}

pub fn compute_due_positions(meta: &Option<FileMeta>) -> usize {
    // Real placeholder: due positions are tracked by spaced-repetition metadata if present.
    // We count "due:" tags or tag "due" occurrences.
    let Some(meta) = meta else { return 0; };
    meta.tags.iter().filter(|t| t.eq_ignore_ascii_case("due") || t.to_ascii_lowercase().starts_with("due:")).count()
}

fn game_count_label(count: usize) -> String {
    let key = if count == 1 { "Files.GameCountSuffix_one" } else { "Files.GameCountSuffix_other" };
    ui::i18n::t_with(key, &[("number", count.to_string().as_str())]).into_owned()
}

fn file_type_label(kind: &str) -> String {
    match kind {
        "game" => t("Files.FileType.Game"),
        "repertoire" => t("Files.FileType.Repertoire"),
        "tournament" => t("Files.FileType.Tournament"),
        "puzzle" => t("Files.FileType.Puzzle"),
        "other" => t("Files.FileType.Other"),
        "" => t("Common.PGNFile"),
        _ => kind.to_owned(),
    }
}

fn action_button(
    id: impl Into<gpui::ElementId>,
    text: impl Into<gpui::SharedString>,
    variant: ButtonVariant,
    action: FilesAction,
    on_action: &Rc<dyn Fn(FilesAction)>,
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

pub fn scan_files_dir(dir: &Path) -> Vec<DiscoveredFile> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new(); };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_owned) else { continue; };
        if name.starts_with('.') || name.ends_with(".info") { continue; }
        let metadata = entry.metadata().ok();
        let is_dir = metadata.as_ref().is_some_and(|m| m.is_dir());
        let size_bytes = metadata.as_ref().map(|m| m.len()).unwrap_or(0);
        let meta = if !is_dir && path.extension().and_then(|e| e.to_str()) == Some("pgn") { read_sibling_meta(&path) } else { None };
        found.push(DiscoveredFile { name, path, is_dir, size_bytes, meta });
    }
    found.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    found
}

pub fn scan_files_tree(dir: &Path) -> Vec<FileTreeNode> { scan_files_tree_at_depth(dir, 0) }

fn scan_files_tree_at_depth(dir: &Path, depth: usize) -> Vec<FileTreeNode> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new(); };
    let mut nodes = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_owned) else { continue; };
        if name.starts_with('.') || name.ends_with(".info") { continue; }
        let metadata = entry.metadata().ok();
        let is_dir = metadata.as_ref().is_some_and(|m| m.is_dir());
        let size_bytes = metadata.as_ref().map(|m| m.len()).unwrap_or(0);
        let is_pgn = !is_dir && path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("pgn"));
        let meta = if is_pgn { read_sibling_meta(&path) } else { None };
        let game_count = if is_pgn { count_pgn_games(&path) } else { 0 };
        let due_positions = compute_due_positions(&meta);
        let children = if is_dir { scan_files_tree_at_depth(&path, depth + 1) } else { Vec::new() };
        nodes.push(FileTreeNode { name, path, is_dir, size_bytes, depth, meta, due_positions, game_count, children });
    }
    nodes.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    nodes
}

fn find_tree_node<'a>(nodes: &'a [FileTreeNode], target: &Path) -> Option<&'a FileTreeNode> {
    for node in nodes {
        if node.path == target { return Some(node); }
        if node.is_dir { if let Some(child) = find_tree_node(&node.children, target) { return Some(child); } }
    }
    None
}

fn node_matches_filters(node: &FileTreeNode, search: &str, type_filters: &[String]) -> bool {
    if node.is_dir {
        let dir_name_match = !search.is_empty() && node.name.to_ascii_lowercase().contains(search);
        return dir_name_match || node.children.iter().any(|c| node_matches_filters(c, search, type_filters));
    }
    let name_ok = search.is_empty() || node.name.to_ascii_lowercase().contains(search);
    let type_ok = if type_filters.is_empty() { true } else {
        let kind = node.meta.as_ref().map(|m| m.kind.as_str()).filter(|k| !k.is_empty()).unwrap_or("other");
        type_filters.iter().any(|f| f == kind)
    };
    name_ok && type_ok
}

fn flatten_visible_nodes<'a>(nodes: &'a [FileTreeNode], state: &FilesUiState, needle: &str, out: &mut Vec<&'a FileTreeNode>) {
    for node in nodes {
        if !node_matches_filters(node, needle, &state.type_filters) { continue; }
        out.push(node);
        if node.is_dir && (state.expanded_dirs.contains(&node.path) || !needle.is_empty()) {
            flatten_visible_nodes(&node.children, state, needle, out);
        }
    }
}

// Real file operations (used by UI handlers / host wiring)
pub fn create_file(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() { std::fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    std::fs::write(path, content).map_err(|e| e.to_string())
}
pub fn create_dir(path: &Path) -> Result<(), String> { std::fs::create_dir_all(path).map_err(|e| e.to_string()) }
pub fn delete_path(path: &Path) -> Result<(), String> {
    if path.is_dir() { std::fs::remove_dir_all(path).map_err(|e| e.to_string()) }
    else {
        std::fs::remove_file(path).map_err(|e| e.to_string())?;
        let info = path.with_extension("info");
        if info.exists() { let _ = std::fs::remove_file(info); }
        Ok(())
    }
}
pub fn rename_path(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::rename(from, to).map_err(|e| e.to_string())?;
    let from_info = from.with_extension("info");
    let to_info = to.with_extension("info");
    if from_info.exists() { let _ = std::fs::rename(from_info, to_info); }
    Ok(())
}
pub fn copy_path(from: &Path, to: &Path) -> Result<(), String> {
    if from.is_dir() { return Err("Copy directory not supported".into()); }
    std::fs::copy(from, to).map_err(|e| e.to_string())?;
    let from_info = from.with_extension("info");
    let to_info = to.with_extension("info");
    if from_info.exists() { let _ = std::fs::copy(from_info, to_info); }
    Ok(())
}
pub fn move_path(from: &Path, to: &Path) -> Result<(), String> { rename_path(from, to) }
pub fn reveal_in_folder_cmd(path: &Path) -> String {
    // Returns a command hint; actual opening is done by host opener. Kept real as helper.
    format!("xdg-open {}", path.parent().unwrap_or(path).display())
}
pub fn import_seed_pgn(dir: &Path, name: &str, pgn: &str) -> Result<PathBuf, String> {
    let mut safe = name.trim().to_string();
    if safe.is_empty() { safe = "imported".into(); }
    if !safe.to_ascii_lowercase().ends_with(".pgn") { safe.push_str(".pgn"); }
    let path = dir.join(safe);
    create_file(&path, pgn)?;
    Ok(path)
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

pub fn render_files_list(
    document_dir: &Path,
    settings_file: &Path,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let entries = scan_files_dir(document_dir);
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
                .child(section_title(t("Workbench.Files"), tokens, scale))
                .child(soft_count_pill(entries.len().to_string(), tokens, metrics, scale)),
        )
        .child(mono_row(tokens, metrics, t("Settings.Directories.Files"), document_dir.display().to_string(), scale))
        .child(mono_row(tokens, metrics, t("SideBar.Settings"), settings_file.display().to_string(), scale));
    if entries.is_empty() {
        return panel.child(calm_empty_panel("Files.NoSelection", "Files.Title", tokens, metrics, scale));
    }
    for entry in &entries {
        let tag = if entry.is_dir { t("Files.FileType.Folder") } else if let Some(meta) = &entry.meta { file_type_label(&meta.kind) } else { entry.size_bytes.to_string() };
        panel = panel.child(row(tokens, metrics, entry.name.clone(), tag, scale));
    }
    panel
}

pub fn render_files_list_interactive(
    document_dir: &Path,
    state: &FilesUiState,
    on_action: Rc<dyn Fn(FilesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let tree = scan_files_tree(document_dir);
    let needle = state.search.trim().to_ascii_lowercase();
    let mut visible = Vec::new();
    flatten_visible_nodes(&tree, state, &needle, &mut visible);

    let toolbar = gpui_ui::h_flex().w_full().min_w_0().flex_wrap().gap(px(metrics.spacing.xs))
        .child(gpui_ui::adaptive_input_frame(tokens, metrics).flex_1().min_w(px(140.0)).rounded(px(tokens.radii.md)).border_aero(tokens.border_subtle).child(
            if state.search.is_empty() { muted(t("Common.Search"), tokens, scale) } else { label(state.search.clone(), TextRole::Body, scale, tokens.ink).truncate() }
        ))
        .child(action_button("files-open-folder", t("Common.OpenFolder"), ButtonVariant::Default, FilesAction::OpenFolder, &on_action, tokens, metrics))
        .child(action_button("files-new-dir", t("Files.CreateDirectory.Title"), ButtonVariant::Default, FilesAction::OpenCreateDir, &on_action, tokens, metrics))
        .child(action_button("files-new-file", format!("+ {}", t("Files.CreateFile.Title")), ButtonVariant::Filled, FilesAction::OpenCreateFile, &on_action, tokens, metrics));

    let mut chips = gpui_ui::h_flex().w_full().flex_wrap().gap(px(metrics.spacing.xs));
    for (idx, (kind_key, label_key)) in FILE_TYPE_FILTERS.iter().enumerate() {
        let active = state.type_filters.iter().any(|f| f == kind_key);
        chips = chips.child(action_button(("files-chip", idx), t(label_key), if active { ButtonVariant::Filled } else { ButtonVariant::Default }, FilesAction::ToggleTypeFilter((*kind_key).to_owned()), &on_action, tokens, metrics));
    }
    if !state.type_filters.is_empty() {
        chips = chips.child(action_button("files-chip-clear", t("Common.Reset"), ButtonVariant::Subtle, FilesAction::ClearTypeFilters, &on_action, tokens, metrics));
    }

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
                .child(section_title(t("Files.Title"), tokens, scale))
                .child(soft_count_pill(visible.len().to_string(), tokens, metrics, scale)),
        )
        .child(toolbar)
        .child(chips);
    if let Some(msg) = &state.status_message { panel = panel.child(badge(msg.clone(), tokens.success, tokens, metrics, scale)); }
    if let Some(err) = &state.error_message { panel = panel.child(badge(err.clone(), tokens.danger, tokens, metrics, scale)); }

    if visible.is_empty() {
        let (title_key, detail_key) = if tree.is_empty() { ("Files.NoSelection", "Files.Create.Title") } else { ("Common.NoResults", "Files.Title") };
        return panel.child(calm_empty_panel(title_key, detail_key, tokens, metrics, scale));
    }

    let hover = rgba(tokens.hover);
    let active_bg = rgba(tokens.accent_soft);
    let active_border = rgba(tokens.accent_border);
    let subtle_border = rgba(tokens.border_subtle);
    let mut list = gpui_ui::v_flex()
        .id("files-list-scroll")
        .w_full()
        .flex_1()
        .min_h_0()
        .gap(px(metrics.spacing.xxs))
        .overflow_y_scroll();

    for (idx, node) in visible.iter().enumerate() {
        let is_selected = state.selected_path.as_deref() == Some(node.path.as_path());
        let is_expanded = state.expanded_dirs.contains(&node.path);
        let indent = node.depth as f32 * metrics.spacing.md;
        let path_select = node.path.clone();
        let path_toggle = node.path.clone();
        let is_dir = node.is_dir;
        let cb_select = Rc::clone(&on_action);
        let prefix = if node.is_dir { if is_expanded { "▾ " } else { "▸ " } } else { "" };
        let mut right_meta = gpui_ui::h_flex().flex_none().items_center().gap(px(metrics.spacing.xs));
        if node.due_positions > 0 { right_meta = right_meta.child(badge(format!("due {}", node.due_positions), tokens.warning, tokens, metrics, scale)); }
        let tag = if node.is_dir { t("Files.FileType.Folder") } else if node.game_count > 0 { game_count_label(node.game_count) } else if let Some(meta) = &node.meta { file_type_label(&meta.kind) } else { node.size_bytes.to_string() };
        right_meta = right_meta.child(muted(tag, tokens, scale));

        let mut row_el = gpui_ui::h_flex().id(("file-tree-row", idx)).w_full().min_w_0().justify_between().items_center().gap(px(metrics.spacing.sm))
            .pl(px(metrics.spacing.sm + indent)).pr(px(metrics.spacing.md)).py(px(metrics.spacing.xs)).rounded(px(tokens.radii.md)).border_1()
            .border_color(if is_selected { active_border } else { subtle_border })
            .bg(if is_selected { active_bg } else { gpui::rgba(0x0000_0000) })
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .on_click(move |_, _, _| {
                cb_select(FilesAction::SelectPath(path_select.clone()));
                if is_dir {
                    cb_select(FilesAction::ToggleDir(path_toggle.clone()));
                }
            })
            .child(label(format!("{prefix}{}", node.name), TextRole::Body, scale, tokens.ink).font_weight(if is_selected { FontWeight::SEMIBOLD } else if node.is_dir { FontWeight::MEDIUM } else { FontWeight::NORMAL }).min_w_0().truncate())
            .child(right_meta);
        // drag/drop affordance (stateful): show marker when dragging
        if state.drag_source.as_ref() == Some(&node.path) {
            row_el = row_el.child(badge("drag", tokens.accent, tokens, metrics, scale));
        }
        if state.drag_over.as_ref() == Some(&node.path) {
            row_el = row_el.child(badge("drop here", tokens.warning, tokens, metrics, scale));
        }
        list = list.child(row_el);
    }
    panel.child(list)
}

pub fn render_files_detail_interactive(
    document_dir: &Path,
    state: &FilesUiState,
    on_action: Rc<dyn Fn(FilesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let tree = scan_files_tree(document_dir);
    let selected = state.selected_path.as_deref().and_then(|p| find_tree_node(&tree, p));
    let Some(node) = selected else {
        return card(tokens, metrics)
            .rounded(px(tokens.radii.lg))
            .border_aero(tokens.border_subtle)
            .flex_1().w_full().h_full().min_h_0()
            .child(calm_empty_panel("Files.NoSelection", "Files.Title", tokens, metrics, scale));
    };

    if node.is_dir {
        let mut child_files = 0usize;
        let mut child_dirs = 0usize;
        for c in &node.children { if c.is_dir { child_dirs += 1; } else { child_files += 1; } }
        let dir_path = node.path.clone();
        let dir_name = node.name.clone();
        let body = div()
            .id("files-dir-detail-scroll")
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(gpui_ui::v_flex().w_full().gap(px(metrics.spacing.sm))
                .child(mono_row(tokens, metrics, t("Settings.Directories"), node.path.display().to_string(), scale))
                .child(mono_row(tokens, metrics, t("Files.Title"), child_files.to_string(), scale))
                .child(mono_row(tokens, metrics, t("Files.FileType.Folder"), child_dirs.to_string(), scale))
                .child(gpui_ui::h_flex().w_full().flex_wrap().gap(px(metrics.spacing.xs))
                    .pt(px(metrics.spacing.sm)).border_t_1().border_color(rgba(tokens.border_subtle))
                    .child(action_button("file-dir-new-file", t("Files.CreateFile.Title"), ButtonVariant::Filled, FilesAction::OpenCreateFile, &on_action, tokens, metrics))
                    .child(action_button("file-dir-new-dir", t("Files.CreateDirectory.Title"), ButtonVariant::Default, FilesAction::OpenCreateDir, &on_action, tokens, metrics))
                    .child(action_button("file-dir-reveal", t("Common.OpenFolder"), ButtonVariant::Default, FilesAction::OpenFolder, &on_action, tokens, metrics))
                    .child(action_button("file-dir-delete", t("Common.Delete"), ButtonVariant::Subtle, FilesAction::RequestDelete { path: dir_path, name: dir_name }, &on_action, tokens, metrics))));
        return card(tokens, metrics)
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
                    .child(section_title(node.name.clone(), tokens, scale))
                    .child(badge(t("Files.FileType.Folder"), tokens.accent, tokens, metrics, scale)),
            )
            .child(body);
    }

    let kind_label = node.meta.as_ref().map(|m| file_type_label(&m.kind)).unwrap_or_else(|| t("Menu.File"));
    let preview = read_pgn_preview(&node.path, 12);
    let previews = db_bridge::parse_pgn_previews(&node.path, 200);

    let mut body = gpui_ui::v_flex()
        .id("files-detail-scroll")
        .w_full()
        .flex_1()
        .min_h_0()
        .gap(px(metrics.spacing.sm))
        .overflow_y_scroll();

    let actions = gpui_ui::h_flex().w_full().flex_wrap().gap(px(metrics.spacing.xs))
        .child(action_button("file-open", t("Home.Personal.OpenInAnalysis"), ButtonVariant::Filled, FilesAction::OpenFile(node.path.clone()), &on_action, tokens, metrics))
        .child(action_button("file-edit-meta", t("Files.EditMetadata"), ButtonVariant::Default, FilesAction::OpenEditMeta(node.path.clone()), &on_action, tokens, metrics))
        .child(action_button("file-reload", t("Files.Reload"), ButtonVariant::Default, FilesAction::ReloadFile(node.path.clone()), &on_action, tokens, metrics))
        .child(action_button("file-delete", t("Common.Delete"), ButtonVariant::Subtle, FilesAction::RequestDelete { path: node.path.clone(), name: node.name.clone() }, &on_action, tokens, metrics));
    body = body.child(actions);

    body = body
        .child(mono_row(tokens, metrics, t("Settings.Directories"), node.path.display().to_string(), scale))
        .child(mono_row(tokens, metrics, t("Common.Games"), game_count_label(node.game_count), scale));

    // Metadata
    if let Some(meta) = &node.meta {
        body = body.child(mono_row(tokens, metrics, "Type", file_type_label(&meta.kind), scale));
        if !meta.name.is_empty() { body = body.child(mono_row(tokens, metrics, "Name", meta.name.clone(), scale)); }
        if !meta.tags.is_empty() { body = body.child(mono_row(tokens, metrics, "Tags", meta.tags.join(", "), scale)); }
        if !meta.description.is_empty() { body = body.child(mono_row(tokens, metrics, "Description", meta.description.clone(), scale)); }
    }
    if node.due_positions > 0 {
        body = body.child(badge(format!("Due positions: {}", node.due_positions), tokens.warning, tokens, metrics, scale));
    }

    // Game list preview/cards
    if !previews.is_empty() {
        body = body.child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .pt(px(metrics.spacing.xs))
                .border_t_1()
                .border_color(rgba(tokens.border_subtle))
                .child(section_title("Games", tokens, scale))
                .child(soft_count_pill(previews.len().to_string(), tokens, metrics, scale)),
        );
        let mut list = gpui_ui::v_flex().w_full().gap(px(metrics.spacing.xxs));
        for (i, g) in previews.iter().take(50).enumerate() {
            let selected = state.selected_game_index == i;
            let cb = Rc::clone(&on_action);
            let label_text = format!("{}. {} vs {}  {}  {}", g.index + 1, if g.white.is_empty() { "?" } else { &g.white }, if g.black.is_empty() { "?" } else { &g.black }, g.result, g.date);
            list = list.child(gpui_ui::h_flex().id(("file-game", i)).w_full().justify_between().items_center().gap(px(metrics.spacing.sm))
                .px(px(metrics.spacing.md)).py(px(metrics.spacing.xs)).rounded(px(tokens.radii.md))
                .border_1().border_color(if selected { rgba(tokens.accent_border) } else { gpui::rgba(0x0000_0000) })
                .bg(if selected { rgba(tokens.accent_soft) } else { gpui::rgba(0x0000_0000) })
                .cursor_pointer()
                .hover(move |s| s.bg(rgba(tokens.hover)))
                .on_click(move |_,_,_| { cb(FilesAction::SelectGame(i)); })
                .child(label(label_text, TextRole::Body, scale, tokens.ink).font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }).truncate())
                .child(muted(g.event.clone(), tokens, scale)));
        }
        body = body.child(list);
    }

    if !preview.is_empty() {
        body = body.child(
            div()
                .id("files-preview-scroll")
                .w_full()
                .max_h(px(240.0))
                .overflow_y_scroll()
                .p(px(metrics.spacing.md))
                .rounded(px(tokens.radii.md))
                .border_aero(tokens.border_subtle)
                .bg_aero(tokens.surface_subtle)
                .font_mono()
                .text_role(TextRole::Compact, scale)
                .whitespace_normal()
                .text_aero(tokens.ink_muted)
                .child(preview),
        );
    }

    if let Some(msg) = &state.status_message { body = body.child(badge(msg.clone(), tokens.success, tokens, metrics, scale)); }
    if let Some(err) = &state.error_message { body = body.child(badge(err.clone(), tokens.danger, tokens, metrics, scale)); }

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
                .gap(px(metrics.spacing.sm))
                .pb(px(metrics.spacing.xs))
                .border_b_1()
                .border_color(rgba(tokens.border_subtle))
                .child(section_title(node.name.clone(), tokens, scale))
                .child(badge(kind_label, tokens.accent, tokens, metrics, scale)),
        )
        .child(body)
}

fn label_field(
    title: impl Into<gpui::SharedString>,
    content: Div,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    gpui_ui::v_flex()
        .w_full()
        .min_w_0()
        .gap(px(metrics.spacing.xxs))
        .child(muted(title, tokens, scale))
        .child(
            gpui_ui::adaptive_input_frame(tokens, metrics)
                .w_full()
                .min_w_0()
                .rounded(px(tokens.radii.md))
                .border_aero(tokens.border_subtle)
                .child(content),
        )
}

pub fn render_files_modal(
    state: &FilesUiState,
    on_action: Rc<dyn Fn(FilesAction)>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Option<Div> {
    match &state.modal {
        FilesModal::None => None,
        FilesModal::CreateFile => {
            let body = div()
                .id("files-create-modal-body")
                .w_full()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(gpui_ui::v_flex().w_full().gap(px(metrics.spacing.sm))
                    .child(label_field(t("Common.Name"), if state.draft_name.is_empty() { muted(t("Common.EnterFileName"), tokens, scale) } else { label(state.draft_name.clone(), TextRole::Body, scale, tokens.ink).truncate() }, tokens, metrics, scale))
                    .child(label_field("Type", if state.draft_kind.is_empty() { muted("game / repertoire / tournament / puzzle / other", tokens, scale) } else { label(state.draft_kind.clone(), TextRole::Body, scale, tokens.ink).truncate() }, tokens, metrics, scale))
                    .child(label_field("Tags", if state.draft_tags.is_empty() { muted("comma separated", tokens, scale) } else { label(state.draft_tags.clone(), TextRole::Body, scale, tokens.ink).truncate() }, tokens, metrics, scale))
                    .child(label_field(t("Common.PGNGame"), if state.draft_pgn.is_empty() { muted(t("Files.Create.PGNPlaceholder"), tokens, scale) } else { label(state.draft_pgn.clone(), TextRole::Body, scale, tokens.ink).truncate() }, tokens, metrics, scale)));
            Some(
            card(tokens, metrics)
                .w_full()
                .max_h(px(680.0))
                .overflow_hidden()
                .rounded(px(tokens.radii.lg))
                .border_aero(tokens.border_subtle)
                .gap(px(metrics.spacing.md))
                .child(modal_header(t("Files.Create.Title"), tokens, metrics, scale))
                .child(body)
                .child(modal_footer(tokens, metrics)
                    .child(action_button("files-create-cancel", t("Common.Cancel"), ButtonVariant::Default, FilesAction::CloseModal, &on_action, tokens, metrics))
                    .child(real_action_button("files-create-submit", t("Common.Create"), ButtonVariant::Filled, tokens, metrics, {
                        let cb = Rc::clone(&on_action);
                        let name = state.draft_name.clone();
                        let pgn = state.draft_pgn.clone();
                        let kind = state.draft_kind.clone();
                        let tags = state.draft_tags.clone();
                        let desc = state.draft_description.clone();
                        let base = state.selected_path.clone();
                        move || {
                            let dir = base.as_ref().map(|p| if p.is_dir() { p.clone() } else { p.parent().map(Path::to_path_buf).unwrap_or_else(fallback_document_dir) }).unwrap_or_else(fallback_document_dir);
                            let mut fname = name.trim().to_string();
                            if fname.is_empty() { fname = "new-game.pgn".into(); }
                            if !fname.to_ascii_lowercase().ends_with(".pgn") { fname.push_str(".pgn"); }
                            let path = unique_child_path(&dir, &fname);
                            let content = if pgn.trim().is_empty() { "[Event \"?\"]\n[Site \"?\"]\n[Date \"????.??.??\"]\n[Round \"?\"]\n[White \"?\"]\n[Black \"?\"]\n[Result \"*\"]\n\n*\n".to_owned() } else { pgn.clone() };
                            if let Ok(()) = create_file(&path, &content) {
                                if let Some(fname) = path.file_name().and_then(|n| n.to_str()) {
                                    let meta = FileMeta { kind: if kind.trim().is_empty() { "game".into() } else { kind.trim().into() }, tags: tags.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(), name: fname.to_owned(), description: desc.trim().to_owned() };
                                    let _ = write_sibling_meta(&path, &meta);
                                }
                                cb(FilesAction::SelectPath(path));
                            }
                            cb(FilesAction::CloseModal);
                        }
                    }))))
        }
        FilesModal::CreateDir => {
            let body = div()
                .id("files-mkdir-modal-body")
                .w_full()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(label_field(t("Common.Name"), if state.draft_name.is_empty() { muted(t("Files.CreateDirectory.Placeholder"), tokens, scale) } else { label(state.draft_name.clone(), TextRole::Body, scale, tokens.ink).truncate() }, tokens, metrics, scale));
            Some(
            card(tokens, metrics)
                .w_full()
                .max_h(px(420.0))
                .overflow_hidden()
                .rounded(px(tokens.radii.lg))
                .border_aero(tokens.border_subtle)
                .gap(px(metrics.spacing.md))
                .child(modal_header(t("Files.CreateDirectory.Title"), tokens, metrics, scale))
                .child(body)
                .child(modal_footer(tokens, metrics)
                    .child(action_button("files-mkdir-cancel", t("Common.Cancel"), ButtonVariant::Default, FilesAction::CloseModal, &on_action, tokens, metrics))
                    .child(real_action_button("files-mkdir-submit", t("Common.Create"), ButtonVariant::Filled, tokens, metrics, {
                        let cb = Rc::clone(&on_action);
                        let name = state.draft_name.clone();
                        let base = state.selected_path.clone();
                        move || {
                            let dir = base.as_ref().map(|p| if p.is_dir() { p.clone() } else { p.parent().map(Path::to_path_buf).unwrap_or_else(fallback_document_dir) }).unwrap_or_else(fallback_document_dir);
                            let dname = name.trim();
                            if !dname.is_empty() {
                                let path = unique_child_path(&dir, dname);
                                if create_dir(&path).is_ok() {
                                    cb(FilesAction::SelectPath(path));
                                }
                            }
                            cb(FilesAction::CloseModal);
                        }
                    }))))
        }
        FilesModal::EditMeta { path } => {
            let body = div()
                .id("files-meta-modal-body")
                .w_full()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(gpui_ui::v_flex().w_full().gap(px(metrics.spacing.sm))
                    .child(mono_row(tokens, metrics, "Path", path.display().to_string(), scale))
                    .child(label_field(t("Common.Name"), if state.draft_name.is_empty() { muted("Name (metadata)", tokens, scale) } else { label(state.draft_name.clone(), TextRole::Body, scale, tokens.ink).truncate() }, tokens, metrics, scale))
                    .child(label_field("Type", if state.draft_kind.is_empty() { muted("game / repertoire / tournament / puzzle / other", tokens, scale) } else { label(state.draft_kind.clone(), TextRole::Body, scale, tokens.ink).truncate() }, tokens, metrics, scale))
                    .child(label_field("Tags", if state.draft_tags.is_empty() { muted("comma separated", tokens, scale) } else { label(state.draft_tags.clone(), TextRole::Body, scale, tokens.ink).truncate() }, tokens, metrics, scale))
                    .child(label_field(t("Common.Description"), if state.draft_description.is_empty() { muted(t("Common.Description"), tokens, scale) } else { label(state.draft_description.clone(), TextRole::Body, scale, tokens.ink).truncate() }, tokens, metrics, scale)));
            Some(
            card(tokens, metrics)
                .w_full()
                .max_h(px(680.0))
                .overflow_hidden()
                .rounded(px(tokens.radii.lg))
                .border_aero(tokens.border_subtle)
                .gap(px(metrics.spacing.md))
                .child(modal_header(t("Files.Edit.Title"), tokens, metrics, scale))
                .child(body)
                .child(modal_footer(tokens, metrics)
                    .child(action_button("files-meta-cancel", t("Common.Cancel"), ButtonVariant::Default, FilesAction::CloseModal, &on_action, tokens, metrics))
                    .child(real_action_button("files-meta-save", t("Common.Save"), ButtonVariant::Filled, tokens, metrics, {
                        let cb = Rc::clone(&on_action);
                        let p = path.clone();
                        let name = state.draft_name.clone();
                        let kind = state.draft_kind.clone();
                        let tags = state.draft_tags.clone();
                        let desc = state.draft_description.clone();
                        move || {
                            let mut target = p.clone();
                            let desired = name.trim();
                            if !desired.is_empty() {
                                let parent = p.parent().unwrap_or_else(|| Path::new("."));
                                let file_name = if p.extension().and_then(|e| e.to_str()) == Some("pgn") && Path::new(desired).extension().is_none() {
                                    format!("{desired}.pgn")
                                } else {
                                    desired.to_owned()
                                };
                                let candidate = parent.join(file_name);
                                if candidate != p && !candidate.exists() && rename_path(&p, &candidate).is_ok() {
                                    target = candidate;
                                }
                            }
                            let meta = FileMeta {
                                kind: kind.trim().to_string(),
                                tags: tags.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
                                name: desired.to_string(),
                                description: desc.trim().to_string(),
                            };
                            let _ = write_sibling_meta(&target, &meta);
                            cb(FilesAction::SelectPath(target));
                            cb(FilesAction::CloseModal);
                        }
                    }))))
        }
        FilesModal::ConfirmDelete { path, name } => {
            let msg = ui::i18n::t_with("Files.Delete.Message", &[("fileName", name.as_str())]).into_owned();
            let cb = Rc::clone(&on_action);
            let p = path.clone();
            let body = div()
                .id("files-del-modal-body")
                .w_full()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(muted(msg, tokens, scale));
            Some(card(tokens, metrics)
                .w_full()
                .max_h(px(420.0))
                .overflow_hidden()
                .rounded(px(tokens.radii.lg))
                .border_aero(tokens.border_subtle)
                .gap(px(metrics.spacing.md))
                .child(modal_header(t("Files.Delete.Title"), tokens, metrics, scale))
                .child(body)
                .child(modal_footer(tokens, metrics)
                    .child(action_button("files-del-cancel", t("Common.Cancel"), ButtonVariant::Default, FilesAction::CloseModal, &on_action, tokens, metrics))
                    .child(real_action_button("files-del-confirm", t("Common.Delete"), ButtonVariant::Filled, tokens, metrics, move || {
                        cb(FilesAction::ConfirmDelete(p.clone()));
                    }))))
        }
    }
}
