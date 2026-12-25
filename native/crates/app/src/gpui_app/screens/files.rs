//! Files browser screen backed by the user's configured `document_dir` and
//! sibling `.info` metadata JSON files (`{type, tags}`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{Div, FontWeight, div, prelude::*, px};
use serde::Deserialize;
use ui::gpui_ui::{self, AeroStyleExt, ButtonVariant};
use ui::metrics::LayoutMetrics;
use ui::theme::ThemeTokens;
use ui::typography::{FontScale, TextRole};

use super::{badge, card, empty_state, label, mono_row, muted, rgba, row, section_title, t};

const FILE_TYPE_FILTERS: &[(&str, &str)] = &[
    ("game", "Files.FileType.Game"),
    ("repertoire", "Files.FileType.Repertoire"),
    ("tournament", "Files.FileType.Tournament"),
    ("puzzle", "Files.FileType.Puzzle"),
    ("other", "Files.FileType.Other"),
];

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
    EditMeta {
        path: PathBuf,
    },
    CreateDir,
    ConfirmDelete {
        path: PathBuf,
        name: String,
    },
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

fn count_pgn_games(path: &Path) -> usize {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return 0;
    };
    let count = raw
        .lines()
        .filter(|line| line.trim_start().starts_with("[Event "))
        .count();
    if count == 0 && !raw.trim().is_empty() {
        1
    } else {
        count
    }
}

fn read_pgn_preview(path: &Path, max_lines: usize) -> String {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return String::new();
    };
    raw.lines().take(max_lines).collect::<Vec<_>>().join("\n")
}

fn game_count_label(count: usize) -> String {
    let key = if count == 1 {
        "Files.GameCountSuffix_one"
    } else {
        "Files.GameCountSuffix_other"
    };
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
    gpui_ui::adaptive_button(id, text, variant, tokens, metrics).on_click(move |_, _, _| {
        cb(action.clone());
    })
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

/// Recursively builds a `FileTreeNode` forest for `dir`.
pub fn scan_files_tree(dir: &Path) -> Vec<FileTreeNode> {
    scan_files_tree_at_depth(dir, 0)
}

fn scan_files_tree_at_depth(dir: &Path, depth: usize) -> Vec<FileTreeNode> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut nodes = Vec::new();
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
        let is_pgn = !is_dir
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("pgn"));
        let meta = if is_pgn { read_sibling_meta(&path) } else { None };
        let game_count = if is_pgn { count_pgn_games(&path) } else { 0 };
        let children = if is_dir {
            scan_files_tree_at_depth(&path, depth + 1)
        } else {
            Vec::new()
        };
        nodes.push(FileTreeNode {
            name,
            path,
            is_dir,
            size_bytes,
            depth,
            meta,
            due_positions: 0,
            game_count,
            children,
        });
    }
    nodes.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    nodes
}

fn find_tree_node<'a>(nodes: &'a [FileTreeNode], target: &Path) -> Option<&'a FileTreeNode> {
    for node in nodes {
        if node.path == target {
            return Some(node);
        }
        if node.is_dir {
            if let Some(child) = find_tree_node(&node.children, target) {
                return Some(child);
            }
        }
    }
    None
}

fn node_matches_filters(node: &FileTreeNode, search: &str, type_filters: &[String]) -> bool {
    if node.is_dir {
        let dir_name_match = !search.is_empty() && node.name.to_ascii_lowercase().contains(search);
        return dir_name_match
            || node
                .children
                .iter()
                .any(|c| node_matches_filters(c, search, type_filters));
    }
    let name_ok = search.is_empty() || node.name.to_ascii_lowercase().contains(search);
    let type_ok = if type_filters.is_empty() {
        true
    } else {
        let kind = node
            .meta
            .as_ref()
            .map(|m| m.kind.as_str())
            .filter(|k| !k.is_empty())
            .unwrap_or("other");
        type_filters.iter().any(|f| f == kind)
    };
    name_ok && type_ok
}

fn flatten_visible_nodes<'a>(
    nodes: &'a [FileTreeNode],
    state: &FilesUiState,
    needle: &str,
    out: &mut Vec<&'a FileTreeNode>,
) {
    for node in nodes {
        if !node_matches_filters(node, needle, &state.type_filters) {
            continue;
        }
        out.push(node);
        if node.is_dir && (state.expanded_dirs.contains(&node.path) || !needle.is_empty()) {
            flatten_visible_nodes(&node.children, state, needle, out);
        }
    }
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
            "Files.NoSelection",
            "Files.Title",
            tokens,
            metrics,
            scale,
        ));
    }

    for entry in &entries {
        let tag = if entry.is_dir {
            t("Files.FileType.Folder")
        } else if let Some(meta) = &entry.meta {
            file_type_label(&meta.kind)
        } else {
            entry.size_bytes.to_string()
        };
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
            "files-open-folder",
            t("Common.OpenFolder"),
            ButtonVariant::Default,
            FilesAction::OpenFolder,
            &on_action,
            tokens,
            metrics,
        ))
        .child(action_button(
            "files-new-dir",
            t("Files.CreateDirectory.Title"),
            ButtonVariant::Default,
            FilesAction::OpenCreateDir,
            &on_action,
            tokens,
            metrics,
        ))
        .child(action_button(
            "files-new-file",
            format!("+ {}", t("Files.CreateFile.Title")),
            ButtonVariant::Filled,
            FilesAction::OpenCreateFile,
            &on_action,
            tokens,
            metrics,
        ));

    let mut chips = gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(metrics.spacing.xs));
    for (idx, (kind_key, label_key)) in FILE_TYPE_FILTERS.iter().enumerate() {
        let active = state.type_filters.iter().any(|f| f == kind_key);
        chips = chips.child(action_button(
            ("files-chip", idx),
            t(label_key),
            if active {
                ButtonVariant::Filled
            } else {
                ButtonVariant::Default
            },
            FilesAction::ToggleTypeFilter((*kind_key).to_owned()),
            &on_action,
            tokens,
            metrics,
        ));
    }
    if !state.type_filters.is_empty() {
        chips = chips.child(action_button(
            "files-chip-clear",
            t("Common.Reset"),
            ButtonVariant::Subtle,
            FilesAction::ClearTypeFilters,
            &on_action,
            tokens,
            metrics,
        ));
    }

    let mut panel = card(tokens, metrics)
        .flex_1()
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(section_title(t("Files.Title"), tokens, scale))
        .child(toolbar)
        .child(chips);

    if visible.is_empty() {
        let (title_key, detail_key) = if tree.is_empty() {
            ("Files.NoSelection", "Files.Create.Title")
        } else {
            ("Common.NoResults", "Files.Title")
        };
        return panel.child(empty_state(title_key, detail_key, tokens, metrics, scale));
    }

    let hover = rgba(tokens.hover);
    let active_bg = rgba(tokens.accent_soft);
    let active_border = rgba(tokens.accent);
    let subtle_border = rgba(tokens.border);

    for (idx, node) in visible.iter().enumerate() {
        let is_selected = state.selected_path.as_deref() == Some(node.path.as_path());
        let is_expanded = state.expanded_dirs.contains(&node.path);
        let indent = node.depth as f32 * metrics.spacing.md;
        let path_select = node.path.clone();
        let cb_select = Rc::clone(&on_action);

        let prefix = if node.is_dir {
            if is_expanded { "▾ " } else { "▸ " }
        } else {
            ""
        };

        let mut right_meta = gpui_ui::h_flex()
            .flex_none()
            .gap(px(metrics.spacing.xs));
        if node.due_positions > 0 {
            right_meta = right_meta.child(badge(
                node.due_positions.to_string(),
                tokens.warning,
                tokens,
                metrics,
                scale,
            ));
        }
        let tag = if node.is_dir {
            t("Files.FileType.Folder")
        } else if node.game_count > 0 {
            game_count_label(node.game_count)
        } else if let Some(meta) = &node.meta {
            file_type_label(&meta.kind)
        } else {
            node.size_bytes.to_string()
        };
        right_meta = right_meta.child(muted(tag, tokens, scale));

        let row_el = gpui_ui::h_flex()
            .id(("file-tree-row", idx))
            .w_full()
            .min_w_0()
            .justify_between()
            .gap(px(metrics.spacing.sm))
            .pl(px(metrics.spacing.sm + indent))
            .pr(px(metrics.spacing.md))
            .py(px(metrics.spacing.xs))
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
                cb_select(FilesAction::SelectPath(path_select.clone()));
            })
            .child(
                label(
                    format!("{prefix}{}", node.name),
                    TextRole::Body,
                    scale,
                    tokens.ink,
                )
                .font_weight(if is_selected || node.is_dir {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .min_w_0()
                .truncate(),
            )
            .child(right_meta);

        panel = panel.child(row_el);
    }

    panel
}

/// Backwards-compatible detail renderer used by `hosts.rs`. Delegates to
/// [`render_files_detail_for`] with no explicit selection.
pub fn render_files_detail(
    document_dir: &Path,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    render_files_detail_for(document_dir, None, tokens, metrics, scale)
}

/// Renders the FileCard or folder summary for `selected_path`.
pub fn render_files_detail_for(
    document_dir: &Path,
    selected_path: Option<&Path>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let state = FilesUiState {
        selected_path: selected_path.map(Path::to_path_buf),
        ..FilesUiState::default()
    };
    let noop: Rc<dyn Fn(FilesAction)> = Rc::new(|_| {});
    render_files_detail_interactive(document_dir, &state, noop, tokens, metrics, scale)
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
    let selected = state
        .selected_path
        .as_deref()
        .and_then(|p| find_tree_node(&tree, p));

    let Some(node) = selected else {
        return card(tokens, metrics)
            .flex_1()
            .w_full()
            .h_full()
            .min_h_0()
            .child(empty_state(
                "Files.NoSelection",
                "Files.Title",
                tokens,
                metrics,
                scale,
            ));
    };

    if node.is_dir {
        let mut child_files = 0usize;
        let mut child_dirs = 0usize;
        for c in &node.children {
            if c.is_dir {
                child_dirs += 1;
            } else {
                child_files += 1;
            }
        }
        return card(tokens, metrics)
            .flex_1()
            .w_full()
            .h_full()
            .min_h_0()
            .overflow_hidden()
            .child(section_title(node.name.clone(), tokens, scale))
            .child(badge(
                t("Files.FileType.Folder"),
                tokens.accent,
                tokens,
                metrics,
                scale,
            ))
            .child(mono_row(
                tokens,
                metrics,
                t("Settings.Directories"),
                node.path.display().to_string(),
                scale,
            ))
            .child(mono_row(
                tokens,
                metrics,
                t("Files.Title"),
                child_files.to_string(),
                scale,
            ))
            .child(mono_row(
                tokens,
                metrics,
                t("Files.FileType.Folder"),
                child_dirs.to_string(),
                scale,
            ))
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .gap(px(metrics.spacing.xs))
                    .child(action_button(
                        "file-dir-new-file",
                        t("Files.CreateFile.Title"),
                        ButtonVariant::Filled,
                        FilesAction::OpenCreateFile,
                        &on_action,
                        tokens,
                        metrics,
                    ))
                    .child(action_button(
                        "file-dir-new-dir",
                        t("Files.CreateDirectory.Title"),
                        ButtonVariant::Default,
                        FilesAction::OpenCreateDir,
                        &on_action,
                        tokens,
                        metrics,
                    ))
                    .child(action_button(
                        "file-dir-delete",
                        t("Common.Delete"),
                        ButtonVariant::Subtle,
                        FilesAction::RequestDelete {
                            path: node.path.clone(),
                            name: node.name.clone(),
                        },
                        &on_action,
                        tokens,
                        metrics,
                    )),
            );
    }

    let kind_label = node
        .meta
        .as_ref()
        .map(|m| file_type_label(&m.kind))
        .unwrap_or_else(|| t("Menu.File"));
    let preview = read_pgn_preview(&node.path, 12);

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
                .child(section_title(node.name.clone(), tokens, scale))
                .child(badge(kind_label, tokens.accent, tokens, metrics, scale)),
        )
        .child(
            gpui_ui::h_flex()
                .w_full()
                .flex_wrap()
                .gap(px(metrics.spacing.xs))
                .child(action_button(
                    "file-open",
                    t("Common.Open"),
                    ButtonVariant::Filled,
                    FilesAction::OpenFile(node.path.clone()),
                    &on_action,
                    tokens,
                    metrics,
                ))
                .child(action_button(
                    "file-edit-meta",
                    t("Files.EditMetadata"),
                    ButtonVariant::Default,
                    FilesAction::OpenEditMeta(node.path.clone()),
                    &on_action,
                    tokens,
                    metrics,
                ))
                .child(action_button(
                    "file-reload",
                    t("Files.Reload"),
                    ButtonVariant::Default,
                    FilesAction::ReloadFile(node.path.clone()),
                    &on_action,
                    tokens,
                    metrics,
                ))
                .child(action_button(
                    "file-delete",
                    t("Common.Delete"),
                    ButtonVariant::Subtle,
                    FilesAction::RequestDelete {
                        path: node.path.clone(),
                        name: node.name.clone(),
                    },
                    &on_action,
                    tokens,
                    metrics,
                )),
        )
        .child(mono_row(
            tokens,
            metrics,
            t("Settings.Directories"),
            node.path.display().to_string(),
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("Common.Games"),
            game_count_label(node.game_count),
            scale,
        ));

    if node.game_count > 1 {
        let mut selector = gpui_ui::h_flex()
            .w_full()
            .flex_wrap()
            .gap(px(metrics.spacing.xs));
        for g_idx in 0..node.game_count.min(12) {
            selector = selector.child(action_button(
                ("file-game-sel", g_idx),
                (g_idx + 1).to_string(),
                if state.selected_game_index == g_idx {
                    ButtonVariant::Filled
                } else {
                    ButtonVariant::Default
                },
                FilesAction::SelectGame(g_idx),
                &on_action,
                tokens,
                metrics,
            ));
        }
        panel = panel.child(selector);
    }

    if !preview.is_empty() {
        panel = panel.child(
            div()
                .w_full()
                .p(px(metrics.spacing.sm))
                .rounded(px(tokens.radii.sm))
                .border_aero(tokens.border)
                .bg_aero(tokens.surface_subtle)
                .font_mono()
                .text_role(TextRole::Compact, scale)
                .text_aero(tokens.ink_muted)
                .child(preview),
        );
    }

    panel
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
        FilesModal::CreateFile => Some(
            card(tokens, metrics)
                .w_full()
                .gap(px(metrics.spacing.sm))
                .child(section_title(t("Files.Create.Title"), tokens, scale))
                .child(gpui_ui::adaptive_input_frame(tokens, metrics).w_full().child(
                    if state.draft_name.is_empty() {
                        muted(t("Common.EnterFileName"), tokens, scale)
                    } else {
                        label(state.draft_name.clone(), TextRole::Body, scale, tokens.ink)
                            .truncate()
                    },
                ))
                .child(gpui_ui::adaptive_input_frame(tokens, metrics).w_full().child(
                    if state.draft_pgn.is_empty() {
                        muted(t("Files.Create.PGNPlaceholder"), tokens, scale)
                    } else {
                        label(state.draft_pgn.clone(), TextRole::Body, scale, tokens.ink).truncate()
                    },
                ))
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .justify_end()
                        .gap(px(metrics.spacing.xs))
                        .child(action_button(
                            "files-create-cancel",
                            t("Common.Cancel"),
                            ButtonVariant::Default,
                            FilesAction::CloseModal,
                            &on_action,
                            tokens,
                            metrics,
                        ))
                        .child(action_button(
                            "files-create-submit",
                            t("Common.Create"),
                            ButtonVariant::Filled,
                            FilesAction::SubmitCreateFile,
                            &on_action,
                            tokens,
                            metrics,
                        )),
                ),
        ),
        FilesModal::CreateDir => Some(
            card(tokens, metrics)
                .w_full()
                .gap(px(metrics.spacing.sm))
                .child(section_title(
                    t("Files.CreateDirectory.Title"),
                    tokens,
                    scale,
                ))
                .child(gpui_ui::adaptive_input_frame(tokens, metrics).w_full().child(
                    if state.draft_name.is_empty() {
                        muted(t("Files.CreateDirectory.Placeholder"), tokens, scale)
                    } else {
                        label(state.draft_name.clone(), TextRole::Body, scale, tokens.ink)
                            .truncate()
                    },
                ))
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .justify_end()
                        .gap(px(metrics.spacing.xs))
                        .child(action_button(
                            "files-mkdir-cancel",
                            t("Common.Cancel"),
                            ButtonVariant::Default,
                            FilesAction::CloseModal,
                            &on_action,
                            tokens,
                            metrics,
                        ))
                        .child(action_button(
                            "files-mkdir-submit",
                            t("Common.Create"),
                            ButtonVariant::Filled,
                            FilesAction::SubmitCreateDir,
                            &on_action,
                            tokens,
                            metrics,
                        )),
                ),
        ),
        FilesModal::EditMeta { path } => Some(
            card(tokens, metrics)
                .w_full()
                .gap(px(metrics.spacing.sm))
                .child(section_title(t("Files.Edit.Title"), tokens, scale))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Files.FileType"),
                    file_type_label(&state.draft_kind),
                    scale,
                ))
                .child(gpui_ui::adaptive_input_frame(tokens, metrics).w_full().child(
                    if state.draft_tags.is_empty() {
                        muted(t("Common.Description"), tokens, scale)
                    } else {
                        label(state.draft_tags.clone(), TextRole::Body, scale, tokens.ink)
                            .truncate()
                    },
                ))
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .justify_end()
                        .gap(px(metrics.spacing.xs))
                        .child(action_button(
                            "files-meta-cancel",
                            t("Common.Cancel"),
                            ButtonVariant::Default,
                            FilesAction::CloseModal,
                            &on_action,
                            tokens,
                            metrics,
                        ))
                        .child(action_button(
                            "files-meta-save",
                            t("Common.Save"),
                            ButtonVariant::Filled,
                            FilesAction::SubmitEditMeta(path.clone()),
                            &on_action,
                            tokens,
                            metrics,
                        )),
                ),
        ),
        FilesModal::ConfirmDelete { path, name } => {
            let msg =
                ui::i18n::t_with("Files.Delete.Message", &[("fileName", name.as_str())])
                    .into_owned();
            Some(
                card(tokens, metrics)
                    .w_full()
                    .gap(px(metrics.spacing.sm))
                    .child(section_title(t("Files.Delete.Title"), tokens, scale))
                    .child(muted(msg, tokens, scale))
                    .child(
                        gpui_ui::h_flex()
                            .w_full()
                            .justify_end()
                            .gap(px(metrics.spacing.xs))
                            .child(action_button(
                                "files-del-cancel",
                                t("Common.Cancel"),
                                ButtonVariant::Default,
                                FilesAction::CloseModal,
                                &on_action,
                                tokens,
                                metrics,
                            ))
                            .child(action_button(
                                "files-del-confirm",
                                t("Common.Delete"),
                                ButtonVariant::Filled,
                                FilesAction::ConfirmDelete(path.clone()),
                                &on_action,
                                tokens,
                                metrics,
                            )),
                    ),
            )
        }
    }
}
