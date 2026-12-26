//! The GPUI shell view: title bar, ribbon, workspace tabs, page routes,
//! docks/mosaic host, status bar, menus, notifications and modals.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{
    App, AppContext as _, ClickEvent, Context, CursorStyle, Div, ElementId, Entity, FocusHandle,
    FontWeight, IntoElement, KeyDownEvent, MouseButton, Render, ResizeEdge, SharedString, Stateful,
    Subscription, Task, Window, WindowControlArea, div, prelude::*, px,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::tooltip::Tooltip;
use platform::paths::PlatformKind;
use ui::gpui_ui::{self, AeroStyleExt};
use ui::metrics::LayoutMetrics;
use ui::theme::{Color, ColorScheme, ThemeTokens};
use ui::typography::{FontScale, TextRole};

use crate::engine_state::EngineStateModel;
use crate::gpui_app::assets;
use crate::gpui_app::hosts;
use crate::gpui_app::screens;
use crate::gpui_app::screens::board_panels::{BoardContextMenuState, BoardControlsState, BoardPanelAction, NotationDockTab};
use crate::gpui_app::screens::training::{TrainingHubAction, TrainingWorkspaceState};
use crate::gpui_app::screens::training_modes::{TrainingModeAction, TrainingModeState};
use crate::gpui_app::sound_player::{self, SoundPlayer};
use crate::gpui_app::tools_bridge::{SimulationUiState, TablebaseUiState, UpdaterUiState, VisionUiState};
use crate::gpui_app::{
    AuxWindowKind, ShellAbout, ShellCheckUpdates, ShellFlipBoard, ShellNewAnalysis, ShellNewGame,
    ShellOpenFile, ShellOpenSettings, ShellPreviousMove, ShellQuit, ShellSaveGame,
    ShellToggleFullscreen, ShellToggleRibbon, ShellToggleStatusBar, open_aux_window,
    persist_color_scheme,
};
use crate::keybinds::{
    FocusKind, KeyAction, KeyContext, KeyDispatch, KeyInput, KeyMap, dispatch_key,
};
use crate::layout::{BoardLayouts, LayoutMode, SplitState};
use crate::persistence::SettingsStore;
use crate::route::{Navigation, Route};
use crate::session_store::{session_store_path, SessionStore};
use crate::shell_model::{
    DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, EngineEventBridge, MAX_NOTIFICATIONS,
    NotificationKind, RibbonCommand, RibbonTab, SettingsCategory, ShellChromeState, ShellModal,
    ShellNotification, WindowGeometry, locale_display_name, page_tab_active, page_title_key,
    ribbon_groups, shortcut_display, shortcut_display_tokens, shortcut_from_key, PAGE_TABS,
    PRODUCT_NAME, WINDOW_STATE_LABEL,
};
use crate::tabs::{CloseMode, CloseResult, TabType, WorkspaceState};
use crate::windows::MultiWindowState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OpenMenu {
    Main,
    OpenTabs,
    Customize,
    Style,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum BoardDockAction {
    SelectTab(NotationDockTab),
    Panel(BoardPanelAction),
    TrainingHub(TrainingHubAction),
    TrainingMode(TrainingModeAction),
}

#[derive(Clone)]
enum ShellCommand {
    Ribbon(RibbonCommand),
    Navigate(&'static str),
    NewAnalysis,
    NewGame,
    PositionSetup,
    RequestQuit,
    ForceQuit,
    About,
    ToggleRibbon,
    ToggleStatusBar,
    ToggleFullscreen,
    ToggleFullscreenBoard,
    ToggleTheme,
    SetTheme(ColorScheme),
    RestoreFontSize,
    AdjustFont(i32),
    SetLocale(String),
    SetNativeTitleBar(bool),
    ResetDirectoryOverrides,
    SetSettingsCategory(SettingsCategory),
    StartKeybindRecording(KeyAction),
    ConfirmKeybind,
    CancelKeybind,
    ResetKeybinds,
    ToggleSettingBool(&'static str, bool),
    OpenNamedModal(&'static str),
    FileAction(&'static str),
    #[allow(dead_code)]
    EngineAction(&'static str),
    SelectTab(String),
    CloseTab(String),
    ForceCloseTab(String),
    SaveAndCloseTab(String),
    CloseOtherTabs,
    ReopenTab,
    DuplicateTab(String),
    RenameTab(String, String),
    DismissNotification(u64),
    ModalClose,
    PageMinimize,
    PageRestore,
    PageMaximize,
    PageClose,
    SelectRibbon(RibbonTab),
    ToggleMenu(OpenMenu),
    OpenRecentFile(String),
    SetBoardDock(NotationDockTab),
    BoardDock(BoardDockAction),
    CommandPaletteSubmit,
}

pub struct ShellView {
    settings: SettingsStore,
    platform: PlatformKind,
    font_scale: FontScale,
    theme: ThemeTokens,
    navigation: Navigation,
    workspace: WorkspaceState,
    layouts: BoardLayouts,
    splits: SplitState,
    windows: MultiWindowState,
    chrome: ShellChromeState,
    keymap: KeyMap,
    engine_bridge: EngineEventBridge,
    engine_receiver: Option<engine::EventReceiver>,
    settings_search: Entity<InputState>,
    command_palette_input: Entity<InputState>,
    focus: FocusHandle,
    open_menu: Option<OpenMenu>,
    session: SessionStore,
    session_dirty: bool,
    session_revision: u64,
    session_save_task: Option<Task<()>>,
    window_state_path: PathBuf,
    window_geometry: WindowGeometry,
    window_state_dirty: bool,
    window_save_task: Option<Task<()>>,
    fullscreen_board_mode: bool,
    settings_category: SettingsCategory,
    keybind_recording: Option<KeyAction>,
    keybind_recorded: Option<String>,
    board_flipped: bool,
    board_blur: bool,
    move_cursor: usize,
    game_index: usize,
    board_model: screens::board::BoardWorkspaceModel,
    board_view: Entity<ui::board::BoardView>,
    board_controls: BoardControlsState,
    board_context_menu: BoardContextMenuState,
    notation_dock_tab: NotationDockTab,
    training: TrainingWorkspaceState,
    sound: SoundPlayer,
    tablebase: TablebaseUiState,
    vision_ui: VisionUiState,
    simulation_ui: SimulationUiState,
    updater_ui: UpdaterUiState,
    recent_files: Vec<screens::modals::RecentFileEntry>,
    renaming_tab_id: Option<String>,
    tab_rename_draft: String,
    command_palette_open: bool,
    _subscriptions: Vec<Subscription>,
}

impl ShellView {
    pub fn new(
        settings: SettingsStore,
        platform: PlatformKind,
        font_scale: FontScale,
        theme: ThemeTokens,
        initial_route: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings_search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(ui::i18n::t("Common.Search"))
        });
        let search_subscription = cx.subscribe_in(
            &settings_search,
            window,
            |_this, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        );
        let command_palette_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(ui::i18n::t("CommandPalette.Search"))
        });
        let command_palette_subscription = cx.subscribe_in(
            &command_palette_input,
            window,
            |_this, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        );
        let keymap = settings.keymap(platform);
        let layouts = BoardLayouts::restore_from_settings(settings.settings());
        let splits = SplitState::restore_from_settings(settings.settings());
        let windows = MultiWindowState::restore(
            settings.settings(),
            DEFAULT_WINDOW_WIDTH,
            DEFAULT_WINDOW_HEIGHT,
        );
        let chrome = ShellChromeState::restore(settings.settings());
        let session_path = session_store_path(&settings.resolved_paths());
        let mut session = SessionStore::load(&session_path);
        let workspace = session.restore_workspace();
        let session_dirty = session.save_workspace(&workspace);
        let window_state_path = settings.resolved_paths().dirs.window_state_file();
        let window_geometry =
            WindowGeometry::load_from_path(&window_state_path, WINDOW_STATE_LABEL)
                .unwrap_or_default();
        let route = initial_route
            .map(Route::from_path)
            .unwrap_or_default();
        let route = if matches!(&route, Route::Databases) {
            let active = session.active_database_title();
            Route::databases_destination(active.as_deref())
        } else {
            route
        };
        let focus = cx.focus_handle();
        let board_model = screens::board::BoardWorkspaceModel::default();
        let initial_pos = board_model.current_position().clone();
        let is_3d = settings.settings().get_bool("is-3d").unwrap_or(false);
        let piece_set = settings
            .settings()
            .get_string("piece-set-v3")
            .unwrap_or_else(|| "merida".to_owned());
        let piece_set = ui::board::normalize_piece_set(Some(&piece_set), is_3d);
        let board_image = settings
            .settings()
            .get_string("board-image-v3")
            .unwrap_or_else(|| "aero-blue.svg".to_owned());
        let board_image = ui::board::normalize_board_image(Some(&board_image), is_3d);
        let piece_provider = assets::piece_provider_for_set(piece_set, is_3d);
        let board_asset = assets::board_asset_path(board_image, is_3d);
        let board_view = cx.new(|_| {
            ui::board::BoardView::new("main-board", initial_pos)
                .with_piece_provider(Box::new(piece_provider))
                .with_board_image(Some(board_asset))
        });
        let board_subscription = cx.subscribe(
            &board_view,
            |this, _, event: &ui::board::BoardEvent, cx| match event {
                ui::board::BoardEvent::Moved(mv) => {
                    this.handle_board_moved(mv.clone(), cx);
                }
                ui::board::BoardEvent::ScrollStep(forward) => {
                    let changed = if *forward {
                        this.board_model.goto_next()
                    } else {
                        this.board_model.goto_prev()
                    };
                    if changed {
                        this.sync_board_after_position_change(cx);
                    }
                }
                ui::board::BoardEvent::PremoveChanged(premove) => {
                    this.chrome.last_action = Some(if premove.is_some() {
                        ui::i18n::t("Board.PremoveSet").to_owned()
                    } else {
                        ui::i18n::t("Board.PremoveCleared").to_owned()
                    });
                    cx.notify();
                }
                ui::board::BoardEvent::AnnotationsChanged => {
                    this.mark_active_analysis_dirty(cx);
                    this.chrome.last_action = Some(ui::i18n::t("Board.AnnotationsUpdated").to_owned());
                    cx.notify();
                }
                ui::board::BoardEvent::PositionEdited(fen) => {
                    this.handle_position_edited(fen.clone(), cx);
                }
            },
        );
        let mut sound = SoundPlayer::new(sound_player::SoundPreferences {
            enabled: settings.settings().get_bool("sound-enabled").unwrap_or(true),
            collection: settings
                .settings()
                .get_string("sound-collection")
                .unwrap_or_else(|| "standard".to_owned()),
            volume: settings
                .settings()
                .get_f64("sound-volume")
                .unwrap_or(0.8) as f32,
        });
        let mut view = Self {
            settings,
            platform,
            font_scale,
            theme,
            navigation: Navigation::new(route),
            workspace,
            layouts,
            splits,
            windows,
            chrome,
            keymap,
            engine_bridge: EngineEventBridge::new(EngineStateModel::new()),
            engine_receiver: None,
            settings_search,
            command_palette_input,
            focus,
            open_menu: None,
            session,
            session_dirty,
            session_revision: 0,
            session_save_task: None,
            window_state_path,
            window_geometry,
            window_state_dirty: false,
            window_save_task: None,
            fullscreen_board_mode: false,
            settings_category: SettingsCategory::Appearance,
            keybind_recording: None,
            keybind_recorded: None,
            board_flipped: false,
            board_blur: false,
            move_cursor: 0,
            game_index: 0,
            board_model,
            board_view,
            board_controls: BoardControlsState::default(),
            board_context_menu: BoardContextMenuState::default(),
            notation_dock_tab: NotationDockTab::Notation,
            training: TrainingWorkspaceState::default(),
            sound,
            tablebase: TablebaseUiState::default(),
            vision_ui: VisionUiState::default(),
            simulation_ui: SimulationUiState::default(),
            updater_ui: UpdaterUiState::default(),
            recent_files: Vec::new(),
            renaming_tab_id: None,
            tab_rename_draft: String::new(),
            command_palette_open: false,
            _subscriptions: vec![
                search_subscription,
                command_palette_subscription,
                board_subscription,
            ],
        };
        let bounds_subscription = cx.observe_window_bounds(window, |view, window, cx| {
            view.remember_window_bounds(window, cx)
        });
        view._subscriptions.push(bounds_subscription);
        view.refresh_recent_files();
        view.apply_board_view_options(cx);
        view.refresh_tool_states();
        if let Some(sound_dir) = super::bridge::resources(cx).and_then(|r| r.sound_dir) {
            view.sound.preload(&sound_dir);
        }
        view
    }

    pub fn focus_root(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        if self.session_dirty {
            self.schedule_session_save(cx);
        }
    }

    /// Attaches the engine supervisor's event receiver. Processes are still
    /// owned by `engine::EngineSupervisor`; the shell only drains events.
    pub fn subscribe_engine_events(&mut self, receiver: engine::EventReceiver) {
        self.engine_receiver = Some(receiver);
    }

    /// Builds live auxiliary-window data from the current board and engine state.
    pub fn build_aux_window_data(&self) -> screens::aux_windows::AuxWindowData {
        let primary = self.board_model.pv_lines.first();
        let score = primary
            .and_then(|line| line.score)
            .or_else(|| self.board_model.eval_mate.map(engine::Score::Mate))
            .or_else(|| self.board_model.eval_cp.map(engine::Score::Cp));
        let wdl = primary
            .and_then(|line| line.wdl)
            .map(|w| [w.win as i32, w.draw as i32, w.loss as i32]);
        let detached_eval = screens::aux_windows::DetachedEvalSnapshot {
            engine_name: self.board_model.engine_name.clone(),
            running: self.board_model.engine_running,
            depth: primary.map(|line| line.depth).unwrap_or(0),
            nodes: primary.and_then(|line| line.nodes).unwrap_or(0),
            nps: primary.and_then(|line| line.nps).unwrap_or(0),
            score,
            wdl,
            pv_lines: self.board_model.pv_lines.clone(),
        };
        screens::aux_windows::AuxWindowData {
            detached_eval,
            ..Default::default()
        }
    }

    /// Opens one of the detached/auxiliary windows from the pure
    /// `MultiWindowState` models (detached eval, game report, Explain Moves,
    /// training windows). Report windows reuse the clamped `ReportGeometry`.
    pub fn open_auxiliary(&mut self, kind: AuxWindowKind, cx: &mut Context<Self>) {
        let aux_data = self.build_aux_window_data();
        if matches!(kind, AuxWindowKind::DetachedEval) && aux_data.detached_eval.running {
            let name = aux_data
                .detached_eval
                .engine_name
                .as_deref()
                .unwrap_or("engine");
            let score_text = aux_data
                .detached_eval
                .score
                .map(engine::Score::display)
                .unwrap_or_else(|| "—".to_owned());
            self.chrome.last_action = Some(format!(
                "{name} · d{} · {score_text}",
                aux_data.detached_eval.depth
            ));
        }
        let geometry = if matches!(kind, AuxWindowKind::Report { .. }) {
            Some(self.windows.report_geometry)
        } else {
            None
        };
        open_aux_window(kind, geometry, self.theme, self.font_scale, cx);
        cx.notify();
    }

    fn refresh_recent_files(&mut self) {
        let dir = self.settings.resolved_paths().document_dir;
        let files = screens::files::scan_files_tree(&dir);
        let mut flat: Vec<screens::modals::RecentFileEntry> = Vec::new();
        fn collect(nodes: &[screens::files::FileTreeNode], out: &mut Vec<screens::modals::RecentFileEntry>) {
            for node in nodes {
                if node.is_dir {
                    collect(&node.children, out);
                } else if node.path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("pgn")) {
                    let file_type = node
                        .meta
                        .as_ref()
                        .map(|m| match m.kind.as_str() {
                            "repertoire" => screens::modals::ImportCollectionType::Repertoire,
                            "tournament" => screens::modals::ImportCollectionType::Tournament,
                            "puzzle" => screens::modals::ImportCollectionType::Puzzle,
                            "other" => screens::modals::ImportCollectionType::Other,
                            _ => screens::modals::ImportCollectionType::Game,
                        })
                        .unwrap_or(screens::modals::ImportCollectionType::Game);
                    let last_opened = std::fs::metadata(&node.path)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs().to_string())
                        .unwrap_or_default();
                    out.push(screens::modals::RecentFileEntry {
                        path: node.path.display().to_string(),
                        name: node.name.clone(),
                        file_type,
                        last_opened,
                        due_positions: node.due_positions as u32,
                    });
                }
            }
        }
        collect(&files, &mut flat);
        flat.retain(|f| std::path::Path::new(&f.path).exists());
        flat.sort_by(|a, b| b.last_opened.cmp(&a.last_opened));
        flat.truncate(20);
        self.recent_files = flat;
    }

    fn refresh_tool_states(&mut self) {
        let gaviota_dir = self
            .settings
            .settings()
            .get_string("tablebase-gaviota-dir")
            .map(PathBuf::from)
            .unwrap_or_else(|| self.settings.resolved_paths().document_dir.join("gaviota"));
        self.tablebase.refresh(&gaviota_dir);
        let vision_dir = self.settings.resolved_paths().document_dir.join("vision");
        self.vision_ui.refresh(&vision_dir);
        self.updater_ui.refresh_channel();
    }

    fn board_options_from_settings(&self) -> ui::board::BoardOptions {
        let s = self.settings.settings();
        let coords = match s.get_string("coordinates").as_deref() {
            Some("none" | "off") => ui::board::CoordinateStyle::Off,
            Some("outside") => ui::board::CoordinateStyle::Outside,
            Some("all") => ui::board::CoordinateStyle::InsideAll,
            _ => ui::board::CoordinateStyle::Inside,
        };
        let promo = match s.get_string("promotion-piece").as_deref() {
            Some("r" | "rook") => chess_core::Role::Rook,
            Some("b" | "bishop") => chess_core::Role::Bishop,
            Some("n" | "knight") => chess_core::Role::Knight,
            Some("k" | "king") => chess_core::Role::King,
            _ => chess_core::Role::Queen,
        };
        let movable = if s.get_bool("allow-moves").unwrap_or(true) {
            ui::board::Movable::Turn
        } else {
            ui::board::Movable::None
        };
        ui::board::BoardOptions {
            movable,
            premoves: s.get_bool("premoves").unwrap_or(true),
            show_legal: s.get_bool("piece-dest").unwrap_or(true),
            coordinates: coords,
            erase_annotations_on_click: s.get_bool("erase-drawables").unwrap_or(false),
            auto_promote: s.get_bool("auto-promote").unwrap_or(false),
            promotion_preference: promo,
            allow_moves: s.get_bool("allow-moves").unwrap_or(true),
            scroll_through_moves: true,
            show_check: true,
            highlight_last: true,
            ..ui::board::BoardOptions::default()
        }
    }

    fn apply_board_view_options(&mut self, cx: &mut Context<Self>) {
        let options = self.board_options_from_settings();
        let flipped = self.board_flipped;
        let board_view = self.board_view.clone();
        let is_3d = self.settings.settings().get_bool("is-3d").unwrap_or(false);
        let piece_set = self
            .settings
            .settings()
            .get_string("piece-set-v3")
            .unwrap_or_else(|| "merida".to_owned());
        let piece_set = ui::board::normalize_piece_set(Some(&piece_set), is_3d);
        let board_image = self
            .settings
            .settings()
            .get_string("board-image-v3")
            .unwrap_or_else(|| "aero-blue.svg".to_owned());
        let board_image = ui::board::normalize_board_image(Some(&board_image), is_3d);
        let piece_provider = assets::piece_provider_for_set(piece_set, is_3d);
        let board_asset = assets::board_asset_path(board_image, is_3d);
        board_view.update(cx, |board, cx| {
            board.set_options(options, cx);
            if flipped != board.model().orientation().is_flipped() {
                board.set_orientation(ui::board::Orientation::Black, cx);
            } else {
                board.set_orientation(ui::board::Orientation::White, cx);
            }
            board.set_piece_provider(Box::new(piece_provider), cx);
            board.set_board_image(Some(board_asset), cx);
        });
        self.sync_board_view(cx);
    }

    fn mark_active_analysis_dirty(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = self.workspace.active_tab().cloned() {
            if tab.kind == TabType::Analysis {
                let _ = self.workspace.mark_dirty(&tab.value, true);
                self.sync_workspace_session(cx);
            }
        }
    }

    fn sync_board_after_position_change(&mut self, cx: &mut Context<Self>) {
        self.move_cursor = self.board_model.tree.node(self.board_model.current_node_id()).ply as usize;
        self.sync_board_view(cx);
        self.mark_active_analysis_dirty(cx);
        if self.board_model.engine_running {
            self.handle_engine_action("analyze", cx);
        }
        self.try_take_ready_premove(cx);
        cx.notify();
    }

    fn play_board_sound_for_san(&mut self, san: &str, cx: &mut Context<Self>) {
        let prefs = self.sound.preferences();
        if !prefs.enabled || prefs.clamped_volume() <= 0.0 {
            return;
        }
        let Some(sound_dir) = super::bridge::resources(cx).and_then(|r| r.sound_dir) else {
            return;
        };
        let is_capture = san.contains('x');
        let is_check = san.contains('+') || san.contains('#');
        let is_castle = san == "O-O" || san == "O-O-O" || san == "O-O+" || san == "O-O-O+" || san == "O-O#" || san == "O-O-O#";
        let is_promotion = san.contains('=');
        if is_castle {
            let _ = self.sound.play_named(&sound_dir, "Castle");
        } else if is_promotion {
            let _ = self.sound.play_named(&sound_dir, "Promote");
        } else {
            self.sound.play_move(&sound_dir, is_capture, is_check);
        }
    }

    fn maybe_trigger_engine_analysis(&mut self, cx: &mut Context<Self>) {
        if self.board_model.engine_running {
            self.handle_engine_action("analyze", cx);
        }
    }

    fn try_take_ready_premove(&mut self, cx: &mut Context<Self>) {
        let board_view = self.board_view.clone();
        let mv = board_view.update(cx, |board, cx| board.take_ready_premove(cx));
        if let Some(mv) = mv {
            self.handle_board_moved(mv, cx);
        }
    }

    fn handle_board_moved(&mut self, mv: chess_core::Move, cx: &mut Context<Self>) {
        if self.board_model.play_move(mv.clone()) {
            let node = self.board_model.tree.node(self.board_model.current_node_id());
            self.move_cursor = node.ply as usize;
            let san = node.san.to_string();
            self.sync_board_view(cx);
            self.chrome.last_action = Some(san.clone());
            self.play_board_sound_for_san(&san, cx);
            self.mark_active_analysis_dirty(cx);
            // If an engine is running, keep analysis in sync by restarting search on new position.
            if self.board_model.engine_running {
                self.handle_engine_action("analyze", cx);
            }
            self.try_take_ready_premove(cx);
            cx.notify();
        }
    }

    fn handle_position_edited(&mut self, fen: String, cx: &mut Context<Self>) {
        match self.board_model.commit_position_edit(&fen) {
            Ok(()) => {
                self.sync_board_view(cx);
                self.mark_active_analysis_dirty(cx);
                self.chrome.last_action = Some(ui::i18n::t("Board.PositionEdited").to_owned());
                self.notify_action(
                    "Board.Tabs.Info",
                    ui::i18n::t("Board.PositionEdited").to_owned(),
                    NotificationKind::Info,
                    cx,
                );
            }
            Err(err) => {
                self.notify_action("Common.Error", err, NotificationKind::Error, cx);
            }
        }
    }

    fn pick_open_pgn_path(&self) -> Option<PathBuf> {
        None
    }

    fn pick_save_pgn_path(&self, _suggested_name: &str) -> Option<PathBuf> {
        None
    }

    fn load_pgn_into_new_analysis_tab(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Ok(content) = std::fs::read_to_string(path) else {
            self.notify_action(
                "Common.Error",
                format!("{}: {}", ui::i18n::t("Tab.OpenFailed"), path.display()),
                NotificationKind::Error,
                cx,
            );
            return;
        };
        let tree = match chess_core::pgn::parse_pgn(&content) {
            Ok(games) => {
                let Some(tree) = games.into_iter().next() else {
                    return;
                };
                tree
            }
            Err(err) => {
                self.notify_action("Common.Error", err.to_string(), NotificationKind::Error, cx);
                return;
            }
        };
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("PGN")
            .to_owned();
        let id = self.workspace.create_tab(TabType::Analysis, name.clone());
        let _ = self.workspace.rename_tab(&id, name);
        self.workspace.select_tab(&id);
        self.board_model = screens::board::BoardWorkspaceModel {
            tree,
            cursor: chess_core::Cursor::default(),
            flipped: self.board_flipped,
            white_clock_ms: 5 * 60 * 1000,
            black_clock_ms: 5 * 60 * 1000,
            eval_cp: Some(0),
            eval_mate: None,
            eval_history: vec![0.0],
            pv_lines: Vec::new(),
            engine_running: false,
            engine_name: self.board_model.engine_name.clone(),
        };
        self.board_model.cursor = self.board_model.tree.cursor();
        self.move_cursor = 0;
        self.sync_board_view(cx);
        self.sync_workspace_session(cx);
        self.refresh_recent_files();
        self.navigate(Route::Workbench, cx);
        self.notify_action(
            "Board.Tabs.Info",
            format!("{}: {}", ui::i18n::t("Menu.File.OpenFile"), path.display()),
            NotificationKind::Info,
            cx,
        );
    }

    fn sync_board_view(&mut self, cx: &mut Context<Self>) {
        let pos = self.board_model.current_position().clone();
        let last_move = self.board_model.last_move();
        let board_view = self.board_view.clone();
        board_view.update(cx, |board, cx| {
            board.set_position(pos, last_move, cx);
        });
    }

    fn poll_engine_events(&mut self) -> usize {
        let Some(receiver) = self.engine_receiver.clone() else {
            return 0;
        };
        let mut applied = 0usize;
        while let Ok(event) = receiver.try_recv() {
            if let engine::EngineEventKind::AnalysisInfo(info) = &event.kind {
                self.board_model.engine_running = true;
                self.board_model.apply_analysis(info.clone());
            } else if matches!(
                event.kind,
                engine::EngineEventKind::Exited(_) | engine::EngineEventKind::Failed(_)
            ) {
                self.board_model.engine_running = false;
            }
            let _ = self.engine_bridge.apply(&event);
            applied += 1;
        }
        applied
    }

    fn metrics(&self) -> LayoutMetrics {
        gpui_ui::layout_metrics(self.font_scale)
    }

    fn persist_settings(&mut self, cx: &mut Context<Self>) {
        self.chrome.persist(self.settings.settings_mut());
        self.layouts.write_to_settings(self.settings.settings_mut());
        self.splits.write_to_settings(self.settings.settings_mut());
        self.windows.persist(self.settings.settings_mut());
        self.settings.set_keymap(&self.keymap, self.platform);
        let path = self.settings.paths().settings_file();
        let settings = self.settings.settings().clone();
        let worker = cx.background_spawn(async move {
            platform::settings::save_settings(&path, &settings)
        });
        cx.spawn(async move |this, cx| {
            let result = worker.await;
            if result.is_err() {
                let _ = this.update(cx, |this, cx| {
                    this.chrome.push_notification(
                        "Common.Error",
                        ui::i18n::t("Tab.SaveFailed").to_owned(),
                        NotificationKind::Error,
                    );
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn schedule_session_save(&mut self, cx: &mut Context<Self>) {
        self.session_dirty = true;
        self.session_revision = self.session_revision.wrapping_add(1);
        let revision = self.session_revision;
        let snapshot = self.session.clone();
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(150))
                .await;
            let worker = cx.background_spawn(async move { snapshot.save() });
            let result = worker.await;
            let _ = this.update(cx, |this, cx| {
                if this.session_revision == revision {
                    this.session_dirty = false;
                    this.session_save_task = None;
                }
                if result.is_err() {
                    this.chrome.push_notification(
                        "Common.Error",
                        ui::i18n::t("Tab.SaveFailed").to_owned(),
                        NotificationKind::Error,
                    );
                }
                cx.notify();
            });
        });
        self.session_save_task = Some(task);
    }

    fn sync_workspace_session(&mut self, cx: &mut Context<Self>) {
        if self.session.save_workspace(&self.workspace) {
            self.schedule_session_save(cx);
        }
    }

    fn remember_window_bounds(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bounds = window.window_bounds();
        if matches!(bounds, gpui::WindowBounds::Fullscreen(_)) {
            return;
        }
        let frame = bounds.get_bounds();
        let geometry = WindowGeometry {
            width: f32::from(frame.size.width).round().max(1.0),
            height: f32::from(frame.size.height).round().max(1.0),
            x: Some(f32::from(frame.origin.x).round()),
            y: Some(f32::from(frame.origin.y).round()),
            maximized: matches!(bounds, gpui::WindowBounds::Maximized(_)),
        }
        .clamp();
        if geometry == self.window_geometry {
            return;
        }
        self.window_geometry = geometry;
        self.window_state_dirty = true;
        let path = self.window_state_path.clone();
        let decorated = self.chrome.native_title_bar
            || matches!(self.platform, PlatformKind::MacOs);
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let worker = cx.background_spawn(async move {
                geometry.write_to_path(&path, WINDOW_STATE_LABEL, decorated)
            });
            let result = worker.await;
            let _ = this.update(cx, |this, cx| {
                if this.window_geometry == geometry {
                    this.window_state_dirty = false;
                }
                if result.is_err() {
                    this.chrome.push_notification(
                        "Common.Error",
                        ui::i18n::t("Tab.SaveFailed").to_owned(),
                        NotificationKind::Error,
                    );
                }
                cx.notify();
            });
        });
        self.window_save_task = Some(task);
    }

    fn flush_pending_files(&mut self) {
        if self.session_dirty {
            let _ = self.session.save();
            self.session_dirty = false;
        }
        if self.window_state_dirty {
            let decorated = self.chrome.native_title_bar
                || matches!(self.platform, PlatformKind::MacOs);
            let _ = self.window_geometry.write_to_path(
                &self.window_state_path,
                WINDOW_STATE_LABEL,
                decorated,
            );
            self.window_state_dirty = false;
        }
    }

    pub(crate) fn drag_split_host(&mut self, pane: crate::layout::SplitPane, percent: f32) {
        let _ = self.splits.set(pane, percent);
    }

    pub(crate) fn drag_mosaic_split(
        &mut self,
        mode: LayoutMode,
        path: &[bool],
        percent: f32,
    ) {
        let mut node = self.layouts.node_for(mode).clone();
        if node.set_split_percentage_at(path, percent) {
            self.layouts.set_node(mode, Some(node));
        }
    }

    pub(crate) fn commit_layout_change(&mut self, cx: &mut Context<Self>) {
        self.persist_settings(cx);
    }

    fn toggle_fullscreen_board(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fullscreen_board_mode {
            self.fullscreen_board_mode = false;
            if window.is_fullscreen() {
                let _ = window.toggle_fullscreen();
            }
        } else {
            self.fullscreen_board_mode = true;
            self.open_menu = None;
            self.chrome.on_route_changed();
            self.navigation.navigate(Route::Workbench);
            if !window.is_fullscreen() {
                let _ = window.toggle_fullscreen();
            }
        }
        cx.notify();
    }

    fn adjust_font_scale(&mut self, delta: i32, cx: &mut Context<Self>) {
        let next = (self.font_scale.percent() as i32 + delta).clamp(70, 150);
        self.font_scale = FontScale::new(next);
        let _ = self.settings.set_font_size_percent(f64::from(next));
        gpui_ui::set_theme(cx, &self.theme, self.font_scale);
        self.persist_settings(cx);
        cx.notify();
    }

    fn set_locale_code(&mut self, code: String, cx: &mut Context<Self>) {
        if let Some(locale) = ui::i18n::Locale::from_code(&code) {
            ui::set_locale(locale);
            self.settings.set_locale(code);
            self.persist_settings(cx);
            cx.notify();
        }
    }

    fn on_tab_removed(&mut self, id: &str) {
        self.windows.on_tab_closed(id);
        self.engine_bridge.model_mut().release_tab(id);
        self.session.remove_tab(id);
    }

    fn cancel_modal(&mut self, cx: &mut Context<Self>) {
        if let Some(ShellModal::CloseTabConfirm { tab_id, .. }) = self.chrome.modal.clone() {
            self.workspace.dismiss_pending_close(&tab_id);
        }
        self.chrome.close_modal();
        self.command_palette_open = false;
        self.renaming_tab_id = None;
        cx.notify();
    }

    fn record_keybind_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        if self.keybind_recording.is_none() {
            return false;
        }
        let key = event.keystroke.key.as_str();
        if key == "escape" {
            self.keybind_recording = None;
            self.keybind_recorded = None;
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        let modifiers = event.keystroke.modifiers;
        if let Some(combo) = shortcut_from_key(
            key,
            modifiers.control,
            modifiers.platform,
            modifiers.shift,
            modifiers.alt,
            self.platform,
        ) {
            self.keybind_recorded = Some(combo);
        }
        cx.stop_propagation();
        cx.notify();
        true
    }

    fn notify_action(&mut self, title_key: &'static str, message: String, kind: NotificationKind, cx: &mut Context<Self>) {
        self.chrome.last_action = Some(message.clone());
        self.chrome.push_notification(title_key, message, kind);
        cx.notify();
    }

    fn open_training_tab(&mut self, kind: &str, cx: &mut Context<Self>) {
        let (tab_type, mode) = match kind {
            "puzzles" => (TabType::Puzzles, Some(screens::training::TrainingModeId::Puzzles)),
            "gm" => (TabType::Gm, Some(screens::training::TrainingModeId::PlayLikeAGm)),
            "vision" => (TabType::Vision, Some(screens::training::TrainingModeId::Vision)),
            "path" => (TabType::Path, Some(screens::training::TrainingModeId::PathTo2000)),
            "campaign" => (TabType::Campaign, Some(screens::training::TrainingModeId::Campaign)),
            "sts" => (TabType::Sts, Some(screens::training::TrainingModeId::Sts)),
            "mate15" => (TabType::Mate15, Some(screens::training::TrainingModeId::Mate15)),
            "tactics" => (TabType::Tactics, Some(screens::training::TrainingModeId::Tactical)),
            "mateCourse" => (TabType::MateCourse, Some(screens::training::TrainingModeId::MateCourse)),
            "mateHalf" => (TabType::MateHalf, Some(screens::training::TrainingModeId::Mate15)),
            "analysis" => (TabType::Analysis, None),
            "play" => (TabType::Play, None),
            "opening" => (TabType::Analysis, Some(screens::training::TrainingModeId::OpeningTraining)),
            "endgame" => (TabType::Analysis, Some(screens::training::TrainingModeId::EndgameTraining)),
            "endgameLibrary" => (TabType::Analysis, Some(screens::training::TrainingModeId::EndgameLibrary)),
            "calculation" => (TabType::Analysis, Some(screens::training::TrainingModeId::Calculation)),
            "assisted" => (TabType::Analysis, Some(screens::training::TrainingModeId::AssistedCalculation)),
            "themeBlitz" => (TabType::Analysis, Some(screens::training::TrainingModeId::ThemeBlitz)),
            "daily" => (TabType::Analysis, Some(screens::training::TrainingModeId::DailyTest)),
            "challenge101" => (TabType::Analysis, Some(screens::training::TrainingModeId::Challenge101)),
            "strength" => (TabType::Analysis, Some(screens::training::TrainingModeId::StrengthTest)),
            "miniature" => (TabType::Analysis, Some(screens::training::TrainingModeId::MiniatureOfTheDay)),
            "resistance" => (TabType::Analysis, Some(screens::training::TrainingModeId::Resistance)),
            "playElo" => (TabType::Play, Some(screens::training::TrainingModeId::PlayElo)),
            "rated" => (TabType::Play, Some(screens::training::TrainingModeId::RatedGame)),
            "levels" => (TabType::Analysis, Some(screens::training::TrainingModeId::TrainingLevels)),
            "repertoire" => (TabType::Analysis, Some(screens::training::TrainingModeId::RepertoirePractice)),
            "gameDerived" => (TabType::Analysis, Some(screens::training::TrainingModeId::GameDerived)),
            "testSuite" => (TabType::Analysis, Some(screens::training::TrainingModeId::TestSuite)),
            _ => (TabType::Analysis, None),
        };
        if let Some(mode) = mode {
            self.training.open_mode(mode);
        }
        let name = mode.map(|m| ui::i18n::t(m.meta().title_key).to_owned()).unwrap_or_else(|| match tab_type {
            TabType::Puzzles => ui::i18n::t("Home.Card.Puzzle.Title").to_owned(),
            TabType::Gm => ui::i18n::t("Gm.Title").to_owned(),
            TabType::Vision => ui::i18n::t("Training.BoardVision").to_owned(),
            TabType::Path => ui::i18n::t("PathTo2000.Title").to_owned(),
            TabType::Campaign => ui::i18n::t("Campaign.Open").to_owned(),
            TabType::Sts => ui::i18n::t("Training.StsTraining").to_owned(),
            TabType::Mate15 => ui::i18n::t("Training.Mate15Title").to_owned(),
            TabType::Tactics => ui::i18n::t("Workbench.Tactics").to_owned(),
            TabType::MateCourse => ui::i18n::t("Training.EndgameLibrary").to_owned(),
            TabType::MateHalf => ui::i18n::t("Training.MateIn1Half").to_owned(),
            TabType::Play => ui::i18n::t("Workbench.NewGame").to_owned(),
            TabType::Analysis => ui::i18n::t("Menu.File.NewAnalysis").to_owned(),
            TabType::New => ui::i18n::t("Workbench.BoardWorkspace").to_owned(),
        });
        self.workspace.create_tab(tab_type, name);
        self.sync_workspace_session(cx);
        self.navigate(Route::Workbench, cx);
    }

    fn open_play_mode(&mut self, mode: &str, cx: &mut Context<Self>) {
        let label_key = match mode {
            "rated" => "Workbench.RatedGame",
            "sparring" => "Workbench.Sparring",
            "friend" => "Workbench.FriendMode",
            "handicap" => "Workbench.HandicapAndFun",
            "elo" => "Workbench.PlayElo",
            "blitz" => "Workbench.BlitzGame",
            "long" => "Workbench.LongGame",
            "custom" => "Workbench.CustomTime",
            _ => "Workbench.NewGame",
        };
        let name = ui::i18n::t(label_key).to_owned();
        let id = self.workspace.create_tab(TabType::Play, name.clone());
        let _ = self.workspace.rename_tab(&id, name.clone());
        self.sync_workspace_session(cx);
        self.navigate(Route::Workbench, cx);
        self.notify_action("Board.Tabs.Info", name, NotificationKind::Info, cx);
    }

    fn toggle_shell_setting(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(value) = self.chrome.toggle_setting(name) {
            let label = match name {
                "board-sounds" => ui::i18n::t("Workbench.BoardSounds").to_owned(),
                "always-promote-queen" => ui::i18n::t("Workbench.AlwaysPromoteToQ").to_owned(),
                "board-2d" => ui::i18n::t("Workbench.Board2D").to_owned(),
                "auto-flip-board" => ui::i18n::t("Workbench.AutoFlipBoard").to_owned(),
                "engine-arrows" => ui::i18n::t("Workbench.ToggleEngineArrows").to_owned(),
                "threat-overlay" => ui::i18n::t("Workbench.Threat").to_owned(),
                "coach-watching" => ui::i18n::t("Workbench.CoachIsWatching").to_owned(),
                "dynamic-hints" => ui::i18n::t("Workbench.DynamicHints").to_owned(),
                "spy-overlay" => ui::i18n::t("Workbench.Spy").to_owned(),
                "opening-hints" => ui::i18n::t("Workbench.OpeningHints").to_owned(),
                "threatened-squares" => ui::i18n::t("Workbench.ThreatenedSquares").to_owned(),
                "show-plans" => ui::i18n::t("Workbench.ShowPlans").to_owned(),
                _ => name.to_owned(),
            };
            let state = if value {
                ui::i18n::t("Common.On").to_owned()
            } else {
                ui::i18n::t("Common.Off").to_owned()
            };
            self.chrome.last_action = Some(format!("{label}: {state}"));
            self.persist_settings(cx);
            cx.notify();
        }
    }

    fn toggle_pane_visibility(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(visible) = self.chrome.toggle_pane(name) {
            let label = match name {
                "clocks" => ui::i18n::t("Workbench.Clocks").to_owned(),
                "game-setup-notation" => ui::i18n::t("Workbench.GameSetupNotation").to_owned(),
                "moves-controls" => ui::i18n::t("Workbench.MovesControls").to_owned(),
                "material" => ui::i18n::t("Workbench.MaterialBalance").to_owned(),
                "eval-chart" => ui::i18n::t("Workbench.EvaluationChart").to_owned(),
                "analysis-board" => ui::i18n::t("Workbench.AnalysisBoard").to_owned(),
                "eval-bar" => ui::i18n::t("Workbench.ShowEvalBar").to_owned(),
                _ => name.to_owned(),
            };
            let state = if visible {
                ui::i18n::t("Common.On").to_owned()
            } else {
                ui::i18n::t("Common.Off").to_owned()
            };
            self.chrome.last_action = Some(format!("{label}: {state}"));
            self.persist_settings(cx);
            cx.notify();
        }
    }

    fn apply_layout_preset(&mut self, name: &str, cx: &mut Context<Self>) {
        match name {
            "standard" => {
                self.layouts = crate::layout::BoardLayouts::default();
                self.splits = crate::layout::SplitState::default();
                self.chrome.pane_clocks = true;
                self.chrome.pane_game_setup_notation = true;
                self.chrome.pane_moves_controls = true;
                self.chrome.pane_material = true;
                self.chrome.pane_eval_chart = true;
                self.chrome.pane_analysis_board = true;
                self.fullscreen_board_mode = false;
                self.chrome.last_action = Some(ui::i18n::t("Workbench.StandardLayout").to_owned());
                self.persist_settings(cx);
                cx.notify();
            }
            _ => {}
        }
    }

    fn handle_file_action(&mut self, action: &str, cx: &mut Context<Self>) {
        match action {
            "open" => {
                if let Some(path) = self.pick_open_pgn_path() {
                    self.load_pgn_into_new_analysis_tab(&path, cx);
                } else {
                    self.notify_action(
                        "Board.Tabs.Info",
                        ui::i18n::t("Common.Cancel").to_owned(),
                        NotificationKind::Info,
                        cx,
                    );
                }
            }
            "open-folder" => {
                let dir = self.settings.resolved_paths().document_dir;
                let _ = std::fs::create_dir_all(&dir);
                if let Some(opener) = super::bridge::opener(cx) {
                    match opener.open_path(&dir) {
                        Ok(()) => {
                            let msg = dir.display().to_string();
                            self.notify_action("Board.Tabs.Info", msg, NotificationKind::Info, cx);
                        }
                        Err(err) => {
                            self.notify_action(
                                "Common.Error",
                                err.to_string(),
                                NotificationKind::Error,
                                cx,
                            );
                        }
                    }
                } else {
                    self.notify_action(
                        "Board.Tabs.Info",
                        dir.display().to_string(),
                        NotificationKind::Info,
                        cx,
                    );
                }
            }
            "save" | "export-pgn" | "save-as" => {
                if let Some(tab) = self.workspace.active_tab().cloned() {
                    let tab_id = tab.value.clone();
                    let tab_name = tab.name.clone();
                    let sanitized: String = tab_name
                        .chars()
                        .map(|c| {
                            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                                c
                            } else {
                                '_'
                            }
                        })
                        .collect();
                    let stem = sanitized.trim();
                    let file_stem = if stem.is_empty() { "game" } else { stem };
                    let suggested = format!("{file_stem}.pgn");
                    let Some(target_path) = self.pick_save_pgn_path(&suggested) else {
                        self.notify_action("Board.Tabs.Info", ui::i18n::t("Common.Cancel").to_owned(), NotificationKind::Info, cx);
                        return;
                    };
                    if target_path.exists() {
                        // OS save dialog already confirmed overwrite in most cases; we still make it explicit.
                        self.chrome.last_action = Some(format!("{}: {}", ui::i18n::t("Common.Overwrite"), target_path.display()));
                    }
                    let pgn = chess_core::pgn::write_pgn(&self.board_model.tree);
                    let write_result = std::fs::create_dir_all(target_path.parent().unwrap_or_else(|| std::path::Path::new(".")))
                        .and_then(|()| std::fs::write(&target_path, pgn));
                    match write_result {
                        Ok(()) => {
                            let _ = self.workspace.mark_dirty(&tab_id, false);
                            self.sync_workspace_session(cx);
                            self.refresh_recent_files();
                            let label_key = if action == "export-pgn" {
                                "Databases.Settings.ExportPGN"
                            } else {
                                "Common.Save"
                            };
                            let msg = format!("{}: {}", ui::i18n::t(label_key), target_path.display());
                            self.notify_action("Board.Tabs.Info", msg, NotificationKind::Info, cx);
                        }
                        Err(err) => {
                            let msg = format!("{}: {err}", target_path.display());
                            self.notify_action("Common.Error", msg, NotificationKind::Error, cx);
                        }
                    }
                }
            }
            "copy-game" => {
                let pgn = chess_core::pgn::write_pgn(&self.board_model.tree);
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(pgn));
                let msg = ui::i18n::t("Workbench.CopyGame").to_owned();
                self.chrome.last_action = Some(msg.clone());
                self.chrome.push_notification("Board.Tabs.Info", msg, NotificationKind::Info);
                cx.notify();
            }
            "insert-null-move" => {
                if let Some(tab) = self.workspace.active_tab().cloned() {
                    if tab.kind == TabType::Analysis {
                        let _ = self.workspace.mark_dirty(&tab.value, true);
                        self.sync_workspace_session(cx);
                    }
                    let msg = ui::i18n::t("Workbench.InsertNullMove").to_owned();
                    self.chrome.last_action = Some(msg.clone());
                    self.chrome.push_notification("Board.Tabs.Info", msg, NotificationKind::Info);
                    cx.notify();
                }
            }
            _ => {}
        }
    }

    fn handle_engine_action(&mut self, action: &str, cx: &mut Context<Self>) {
        use crate::engine_state::InstanceId;
        use engine::{EngineEvent, EngineEventKind, EngineId, EngineState, ExitReason, Generation};

        let tab_id = self
            .workspace
            .active_tab_id()
            .unwrap_or("tab-0")
            .to_owned();
        let instance = InstanceId::new("primary-engine");
        let has_host = self.engine_bridge.model().host(&tab_id, &instance).is_some();
        if !has_host {
            let engine_id = EngineId::new(1);
            let generation = Generation::new(1);
            self.engine_bridge
                .model_mut()
                .register_host(&tab_id, instance.clone(), engine_id, generation);
        }

        let (engine_id, generation, next_search_id, searching) = {
            let host = self.engine_bridge.model().host(&tab_id, &instance);
            if let Some(h) = host {
                (h.supervisor_id, h.generation, h.last_search_id.saturating_add(1), h.is_searching())
            } else {
                (EngineId::new(1), Generation::new(1), 1, false)
            }
        };

        let owner_tag = {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            tab_id.hash(&mut hasher);
            hasher.finish()
        };
        let supervisor = super::bridge::engine_handle(cx);
        match action {
            "deep-analysis" => {
                self.chrome.open_named_modal("deep-analysis");
                if let Some(handle) = &supervisor {
                    let request = engine::SearchRequest::new(
                        next_search_id,
                        owner_tag,
                        self.board_model.current_fen(),
                        engine::Limits {
                            infinite: true,
                            ..Default::default()
                        },
                    );
                    let _ = handle.analyze(engine_id, request);
                }
                let _ = self.engine_bridge.model_mut().begin_search(&tab_id, &instance, next_search_id);
                let _ = self.engine_bridge.apply(&EngineEvent {
                    engine_id,
                    generation,
                    search_id: Some(next_search_id),
                    kind: EngineEventKind::StateChanged(EngineState::Searching),
                });
                let label = ui::i18n::t("Workbench.DeepAnalysis").to_owned();
                self.chrome.last_action = Some(label.clone());
                self.chrome.push_notification("Workbench.DeepAnalysis", label, NotificationKind::Info);
                cx.notify();
            }
            "start" | "analyze" | "threat-check" => {
                if let Some(handle) = &supervisor {
                    let request = engine::SearchRequest::new(
                        next_search_id,
                        owner_tag,
                        self.board_model.current_fen(),
                        engine::Limits {
                            infinite: true,
                            ..Default::default()
                        },
                    );
                    let _ = handle.analyze(engine_id, request);
                }
                let _ = self.engine_bridge.model_mut().begin_search(&tab_id, &instance, next_search_id);
                let _ = self.engine_bridge.apply(&EngineEvent {
                    engine_id,
                    generation,
                    search_id: Some(next_search_id),
                    kind: EngineEventKind::StateChanged(EngineState::Searching),
                });
                let label = match action {
                    "threat-check" => ui::i18n::t("Workbench.ThreatCheck").to_owned(),
                    "analyze" => ui::i18n::t("Workbench.Analysis").to_owned(),
                    _ => ui::i18n::t("Workbench.StartStopEngine").to_owned(),
                };
                self.chrome.last_action = Some(label.clone());
                self.chrome.push_notification("Board.Tabs.Info", label, NotificationKind::Info);
                cx.notify();
            }
            "stop" => {
                if let Some(handle) = &supervisor {
                    let _ = handle.stop_search(engine_id);
                }
                self.board_model.engine_running = false;
                let _ = self.engine_bridge.model_mut().cancel_search(&tab_id, &instance);
                let _ = self.engine_bridge.apply(&EngineEvent {
                    engine_id,
                    generation,
                    search_id: None,
                    kind: EngineEventKind::StateChanged(EngineState::Ready),
                });
                let label = ui::i18n::t("Workbench.GoStop").to_owned();
                self.chrome.last_action = Some(label.clone());
                self.chrome.push_notification("Board.Tabs.Info", label, NotificationKind::Info);
                cx.notify();
            }
            "kill" => {
                if let Some(handle) = &supervisor {
                    let _ = handle.kill(engine_id);
                }
                self.board_model.engine_running = false;
                let _ = self.engine_bridge.model_mut().cancel_search(&tab_id, &instance);
                let _ = self.engine_bridge.apply(&EngineEvent {
                    engine_id,
                    generation,
                    search_id: None,
                    kind: EngineEventKind::Failed(ExitReason::UserKill),
                });
                let label = ui::i18n::t("Workbench.Engine").to_owned();
                self.chrome.last_action = Some(format!("{}: {}", label, ui::i18n::t("Common.Stop")));
                self.chrome.push_notification("Board.Tabs.Info", format!("{}: {}", label, ui::i18n::t("Common.Stop")), NotificationKind::Info);
                cx.notify();
            }
            "toggle" => {
                if searching {
                    self.handle_engine_action("stop", cx);
                } else {
                    self.handle_engine_action("start", cx);
                }
            }
            _ => {}
        }
    }

    fn handle_board_dock_action(&mut self, action: BoardDockAction, cx: &mut Context<Self>) {
        match action {
            BoardDockAction::SelectTab(tab) => {
                self.notation_dock_tab = tab;
                cx.notify();
            }
            BoardDockAction::Panel(panel_action) => {
                self.apply_board_panel_action(panel_action, cx);
            }
            BoardDockAction::TrainingHub(action) => {
                if self.training.apply_hub_action(action) {
                    cx.notify();
                }
            }
            BoardDockAction::TrainingMode(action) => {
                if self.training.apply_mode_action(action) {
                    cx.notify();
                }
            }
        }
    }

    fn apply_board_panel_action(&mut self, action: BoardPanelAction, cx: &mut Context<Self>) {
        match action {
            BoardPanelAction::ToggleEvalDisplay => {
                self.board_model.eval_cp = self.board_model.eval_cp.or(Some(0));
                self.chrome.last_action = Some(ui::i18n::t("Board.Analysis.Eval").to_owned());
            }
            BoardPanelAction::JumpToPly(ply) => {
                self.board_model.goto_first();
                for _ in 0..ply {
                    if !self.board_model.goto_next() { break; }
                }
                self.sync_board_after_position_change(cx);
                return;
            }
            BoardPanelAction::JumpToNode(node) => {
                let _ = self.board_model.cursor.goto(&self.board_model.tree, node);
                self.sync_board_after_position_change(cx);
                return;
            }
            BoardPanelAction::SetEvalChartMode(_mode) => { self.chrome.last_action = Some(ui::i18n::t("Board.Analysis.EvalChart").to_owned()); }
            BoardPanelAction::SelectDockTab(tab) => { self.notation_dock_tab = tab; }
            BoardPanelAction::ToggleAutoAnalysis => { self.board_model.engine_running = !self.board_model.engine_running; if self.board_model.engine_running { self.handle_engine_action("analyze", cx); } else { self.handle_engine_action("stop", cx); } }
            BoardPanelAction::ToggleBlurMoves => { self.board_blur = !self.board_blur; }
            BoardPanelAction::ToggleTableView => { self.chrome.last_action = Some(ui::i18n::t("Board.Tabs.Notation").to_owned()); }
            BoardPanelAction::ToggleShowComments | BoardPanelAction::ToggleShowVariations | BoardPanelAction::ToggleExpandVariations(_) => { self.chrome.last_action = Some(ui::i18n::t("Board.Tabs.Notation").to_owned()); }
            BoardPanelAction::MoveFirst => { let _ = self.board_model.goto_first(); self.sync_board_after_position_change(cx); return; }
            BoardPanelAction::MovePrev => { let _ = self.board_model.goto_prev(); self.sync_board_after_position_change(cx); return; }
            BoardPanelAction::MoveNext => { let _ = self.board_model.goto_next(); self.sync_board_after_position_change(cx); return; }
            BoardPanelAction::MoveLast => { let _ = self.board_model.goto_last(); self.sync_board_after_position_change(cx); return; }
            BoardPanelAction::EngineGo => { self.handle_engine_action("toggle", cx); return; }
            BoardPanelAction::SetBookSource(_) | BoardPanelAction::SetBookSubTab(_) => { self.notation_dock_tab = NotationDockTab::OpeningsBook; }
            BoardPanelAction::PlayBookMove(uci) => { let _ = self.board_model.play_uci(&uci); self.sync_board_after_position_change(cx); return; }
            BoardPanelAction::OpenBookGame(id) => { self.notify_action("Board.Tabs.Database", format!("Open game {id}"), NotificationKind::Info, cx); return; }
            BoardPanelAction::BookPrevPage | BoardPanelAction::BookNextPage => { self.notation_dock_tab = NotationDockTab::OpeningsBook; }
            BoardPanelAction::ToggleNagGlyph(glyph) => {
                let nag = match glyph.as_str() {
                    "!" => 1, "?" => 2, "!!" => 3, "??" => 4, "!?" => 5, "?!" => 6, _ => 0,
                };
                if nag > 0 {
                    let node = self.board_model.current_node_id();
                    if node != chess_core::GameTree::ROOT { self.board_model.tree.toggle_nag(node, nag); self.mark_active_analysis_dirty(cx); }
                }
            }
            BoardPanelAction::ToggleMoreGlyphs | BoardPanelAction::ToggleAnnotationEditorMode => { self.notation_dock_tab = NotationDockTab::Annotate; }
            BoardPanelAction::ClearComment => { let node = self.board_model.current_node_id(); self.board_model.tree.node_mut(node).comment = std::sync::Arc::from(""); self.mark_active_analysis_dirty(cx); }
            BoardPanelAction::SaveComment => { self.mark_active_analysis_dirty(cx); }
            BoardPanelAction::SetCommentText(text) => { let node = self.board_model.current_node_id(); self.board_model.tree.node_mut(node).comment = std::sync::Arc::from(text); self.mark_active_analysis_dirty(cx); }
            BoardPanelAction::SetHeaderField { key, value } => { self.board_model.tree.set_header(&key, &value); self.mark_active_analysis_dirty(cx); }
            BoardPanelAction::SetResult(result) => { self.board_model.tree.set_header("Result", &result); self.mark_active_analysis_dirty(cx); }
            BoardPanelAction::SetVariant(variant) => { self.board_model.set_variant(variant); self.sync_board_after_position_change(cx); return; }
            BoardPanelAction::CopyFen => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(self.board_model.current_fen()));
                self.notify_action("Board.Tabs.Info", ui::i18n::t("Board.CopyFen").to_owned(), NotificationKind::Info, cx);
                return;
            }
            BoardPanelAction::SetFen(fen) => { let _ = self.board_model.commit_position_edit(&fen); self.sync_board_after_position_change(cx); return; }
            BoardPanelAction::FenStart => { self.board_model.new_game(chess_core::Variant::Standard); self.sync_board_after_position_change(cx); return; }
            BoardPanelAction::FenEmpty => { let _ = self.board_model.commit_position_edit("8/8/8/8/8/8/8/8 w - - 0 1"); self.sync_board_after_position_change(cx); return; }
            BoardPanelAction::ToggleSideToMove => {
                let fen = self.board_model.current_fen();
                let mut parts: Vec<String> = fen.split_whitespace().map(|s| s.to_owned()).collect();
                if parts.len() > 1 { parts[1] = if parts[1] == "w" { "b".into() } else { "w".into() }; let _ = self.board_model.commit_position_edit(&parts.join(" ")); self.sync_board_after_position_change(cx); return; }
            }
            BoardPanelAction::ToggleCastling { .. } => { self.mark_active_analysis_dirty(cx); }
            BoardPanelAction::TogglePgnOption(_) => { self.mark_active_analysis_dirty(cx); }
            BoardPanelAction::CopyPgn => { self.handle_file_action("copy-game", cx); return; }
            BoardPanelAction::UpdatePgn => { self.mark_active_analysis_dirty(cx); }
            BoardPanelAction::PasteFen => {
                if let Some(item) = cx.read_from_clipboard() {
                    if let Some(text) = item.text() { let _ = self.board_model.commit_position_edit(text.trim()); self.sync_board_after_position_change(cx); return; }
                }
                self.notify_action("Board.Tabs.Info", ui::i18n::t("Common.NotAvailable").to_owned(), NotificationKind::Warning, cx); return;
            }
            BoardPanelAction::PastePgn => {
                if let Some(item) = cx.read_from_clipboard() {
                    if let Some(text) = item.text() {
                        match chess_core::pgn::parse_pgn(&text) {
                            Ok(games) => {
                                if let Some(tree) = games.into_iter().next() {
                                    self.board_model.tree = tree;
                                    self.board_model.cursor = self.board_model.tree.cursor();
                                    self.move_cursor = 0;
                                    self.sync_board_after_position_change(cx);
                                    return;
                                }
                            }
                            Err(err) => {
                                self.notify_action("Common.Error", err.to_string(), NotificationKind::Error, cx);
                                return;
                            }
                        }
                    }
                }
                self.notify_action("Board.Tabs.Info", ui::i18n::t("Common.NotAvailable").to_owned(), NotificationKind::Warning, cx); return;
            }
            BoardPanelAction::SelectEditPiece(_) | BoardPanelAction::CloseEditingCard | BoardPanelAction::ToggleEditingMode => { self.notation_dock_tab = NotationDockTab::Info; }
            BoardPanelAction::SnapshotPosition => { self.notify_action("Board.Tabs.Info", self.board_model.current_fen(), NotificationKind::Info, cx); return; }
            BoardPanelAction::TakeBack => { let _ = self.board_model.take_back(); self.sync_board_after_position_change(cx); return; }
            BoardPanelAction::Resign(color) => { let r = self.board_model.resign(color); self.notify_action("Board.Tabs.Info", r, NotificationKind::Info, cx); return; }
            BoardPanelAction::NewGame => { self.board_model.new_game(self.board_model.variant()); self.sync_board_after_position_change(cx); return; }
            BoardPanelAction::PlayFromHere | BoardPanelAction::AnalyzePosition => { self.navigate(Route::Workbench, cx); }
            BoardPanelAction::ClearDrawings => { self.board_view.update(cx, |b, cx| b.set_overlay_shapes(&[], cx)); }
            BoardPanelAction::SavePgn => { self.handle_file_action("save", cx); return; }
            BoardPanelAction::FlipBoard => {
                self.board_model.flip();
                self.board_flipped = self.board_model.flipped;
                self.board_view.update(cx, |board, cx| board.flip(cx));
                self.chrome.last_action = Some(ui::i18n::t("Workbench.FlipBoard").to_owned());
                cx.notify();
                return;
            }
            BoardPanelAction::OpenContextMenu(kind) => { self.board_context_menu = BoardContextMenuState { open: true, kind: Some(kind) }; }
            BoardPanelAction::CloseContextMenu => { self.board_context_menu = BoardContextMenuState::closed(); }
            BoardPanelAction::ContextMenuAction(a) => { self.apply_board_context_action(a, cx); return; }
            BoardPanelAction::PromoteVariation(node) => { self.board_model.tree.promote(node); self.mark_active_analysis_dirty(cx); }
            BoardPanelAction::DeleteVariation(node) => { let next = self.board_model.tree.delete_from(node); let _ = self.board_model.cursor.goto(&self.board_model.tree, next); self.sync_board_after_position_change(cx); return; }
            BoardPanelAction::ForceVariation(node) => { let _ = self.board_model.cursor.goto(&self.board_model.tree, node); self.sync_board_after_position_change(cx); return; }
            BoardPanelAction::AddCommentToNode(node) => { let _ = self.board_model.cursor.goto(&self.board_model.tree, node); self.notation_dock_tab = NotationDockTab::Annotate; self.sync_board_after_position_change(cx); return; }
            BoardPanelAction::SetNodeComment { node_id, text } => { self.board_model.tree.node_mut(node_id).comment = std::sync::Arc::from(text); self.mark_active_analysis_dirty(cx); }
        }
        cx.notify();
    }

    fn apply_board_context_action(&mut self, action: screens::board_panels::BoardContextAction, cx: &mut Context<Self>) {
        use screens::board_panels::BoardContextAction as A;
        match action {
            A::CopyFen => self.apply_board_panel_action(BoardPanelAction::CopyFen, cx),
            A::CopyPgn => self.handle_file_action("copy-game", cx),
            A::PasteFen | A::PastePgn => self.notify_action("Board.Tabs.Info", ui::i18n::t("Common.NotAvailable").to_owned(), NotificationKind::Info, cx),
            A::PlayFromHere | A::AnalyzePosition => { self.navigate(Route::Workbench, cx); cx.notify(); }
            A::ClearDrawings => self.apply_board_panel_action(BoardPanelAction::ClearDrawings, cx),
            A::ToggleEditingMode => self.apply_board_panel_action(BoardPanelAction::ToggleEditingMode, cx),
            A::SnapshotPosition => self.apply_board_panel_action(BoardPanelAction::SnapshotPosition, cx),
            A::PromoteVariation(node) => self.apply_board_panel_action(BoardPanelAction::PromoteVariation(node), cx),
            A::DeleteVariation(node) => self.apply_board_panel_action(BoardPanelAction::DeleteVariation(node), cx),
            A::ForceVariation(node) => self.apply_board_panel_action(BoardPanelAction::ForceVariation(node), cx),
            A::AddComment(node) => self.apply_board_panel_action(BoardPanelAction::AddCommentToNode(node), cx),
        }
        self.board_context_menu = BoardContextMenuState::closed();
    }

    fn execute_command_palette(&mut self, cx: &mut Context<Self>) {
        let raw = self.command_palette_input.read(cx).value().trim().to_owned();
        let q = raw.to_ascii_lowercase();
        self.command_palette_open = false;
        if let Some(tab_id) = self.renaming_tab_id.take() {
            if !raw.is_empty() {
                let _ = self.workspace.rename_tab(&tab_id, raw.clone());
                self.sync_workspace_session(cx);
                self.notify_action("Tabs.Rename", raw, NotificationKind::Info, cx);
            }
            cx.notify();
            return;
        }
        if q.is_empty() { cx.notify(); return; }
        let action = if q.contains("open") { "open" }
            else if q.contains("save") { "save" }
            else if q.contains("setting") { "settings" }
            else if q.contains("new analysis") || q == "analysis" { "new-analysis" }
            else if q.contains("new game") { "new-game" }
            else if q.contains("flip") { "flip" }
            else { "search" };
        match action {
            "open" => self.handle_file_action("open", cx),
            "save" => self.handle_file_action("save", cx),
            "settings" => self.navigate(Route::from_path("/settings"), cx),
            "new-analysis" => self.new_analysis_tab(cx),
            "new-game" => {
                let name = ui::i18n::t("Workbench.NewGame").to_owned();
                self.workspace.create_tab(TabType::Play, name);
                self.sync_workspace_session(cx);
                self.navigate(Route::Workbench, cx);
            }
            "flip" => {
                self.board_model.flip();
                self.board_flipped = self.board_model.flipped;
                self.board_view.update(cx, |board, cx| board.flip(cx));
                cx.notify();
            }
            _ => self.notify_action("CommandPalette.Search", q, NotificationKind::Info, cx),
        }
    }

    fn run_key_action(&mut self, action: KeyAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            KeyAction::OpenFile => self.handle_file_action("open", cx),
            KeyAction::SaveFile => self.handle_file_action("save", cx),
            KeyAction::CopyPgn => {
                let pgn = chess_core::pgn::write_pgn(&self.board_model.tree);
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(pgn));
                let msg = ui::i18n::t("Workbench.CopyPGN").to_owned();
                self.chrome.last_action = Some(msg.clone());
                self.chrome.push_notification("Board.Tabs.Info", msg, NotificationKind::Info);
                cx.notify();
            }
            KeyAction::SwapOrientation => {
                self.board_model.flip();
                self.board_flipped = self.board_model.flipped;
                self.board_view.update(cx, |board, cx| board.flip(cx));
                let msg = ui::i18n::t("Workbench.FlipBoard").to_owned();
                self.chrome.last_action = Some(msg);
                cx.notify();
            }
            KeyAction::ClearShapes => {
                self.board_view.update(cx, |board, cx| {
                    board.set_overlay_shapes(&[], cx);
                });
                self.chrome.last_action = Some(ui::i18n::t("Workbench.ClearShapes").to_owned());
                cx.notify();
            }
            KeyAction::NextMove => {
                if self.board_model.goto_next() {
                    self.move_cursor =
                        self.board_model.tree.node(self.board_model.current_node_id()).ply as usize;
                    self.sync_board_view(cx);
                }
                self.chrome.last_action = Some(format!("{}: {}", ui::i18n::t("Board.Analysis.Move"), self.move_cursor));
                cx.notify();
            }
            KeyAction::PreviousMove => {
                if self.board_model.goto_prev() {
                    self.move_cursor =
                        self.board_model.tree.node(self.board_model.current_node_id()).ply as usize;
                    self.sync_board_view(cx);
                }
                self.chrome.last_action = Some(format!("{}: {}", ui::i18n::t("Board.Analysis.Move"), self.move_cursor));
                cx.notify();
            }
            KeyAction::GoToBranchStart | KeyAction::GoToStart => {
                if self.board_model.goto_first() {
                    self.move_cursor = 0;
                    self.sync_board_view(cx);
                }
                self.chrome.last_action = Some(ui::i18n::t("Workbench.First").to_owned());
                cx.notify();
            }
            KeyAction::GoToBranchEnd | KeyAction::GoToEnd => {
                if self.board_model.goto_last() {
                    self.move_cursor =
                        self.board_model.tree.node(self.board_model.current_node_id()).ply as usize;
                    self.sync_board_view(cx);
                }
                self.chrome.last_action = Some(ui::i18n::t("Workbench.Last").to_owned());
                cx.notify();
            }
            KeyAction::NextBranch | KeyAction::NextBranching => {
                let current = self.board_model.current_node_id();
                if let Some(parent) = self.board_model.tree.node(current).parent {
                    let children = &self.board_model.tree.node(parent).children;
                    if children.len() > 1 {
                        if let Some(pos) = children.iter().position(|&c| c == current) {
                            let next = (pos + 1) % children.len();
                            if self.board_model.cursor.sibling(&self.board_model.tree, next) {
                                self.move_cursor =
                                    self.board_model.tree.node(self.board_model.current_node_id()).ply as usize;
                                self.sync_board_view(cx);
                            }
                        }
                    }
                }
                self.chrome.last_action = Some(ui::i18n::t("Settings.Keybinds.Actions.NEXT_BRANCH").to_owned());
                cx.notify();
            }
            KeyAction::PreviousBranch | KeyAction::PreviousBranching => {
                let current = self.board_model.current_node_id();
                if let Some(parent) = self.board_model.tree.node(current).parent {
                    let children = &self.board_model.tree.node(parent).children;
                    if children.len() > 1 {
                        if let Some(pos) = children.iter().position(|&c| c == current) {
                            let prev = (pos + children.len() - 1) % children.len();
                            if self.board_model.cursor.sibling(&self.board_model.tree, prev) {
                                self.move_cursor =
                                    self.board_model.tree.node(self.board_model.current_node_id()).ply as usize;
                                self.sync_board_view(cx);
                            }
                        }
                    }
                }
                self.chrome.last_action = Some(ui::i18n::t("Settings.Keybinds.Actions.PREVIOUS_BRANCH").to_owned());
                cx.notify();
            }
            KeyAction::DeleteMove => {
                let current = self.board_model.current_node_id();
                if current != chess_core::GameTree::ROOT {
                    let next = self.board_model.tree.delete_from(current);
                    self.board_model.cursor.goto(&self.board_model.tree, next);
                    self.move_cursor =
                        self.board_model.tree.node(self.board_model.current_node_id()).ply as usize;
                    self.sync_board_view(cx);
                    if let Some(tab) = self.workspace.active_tab().cloned() {
                        if tab.kind == TabType::Analysis {
                            let _ = self.workspace.mark_dirty(&tab.value, true);
                            self.sync_workspace_session(cx);
                        }
                    }
                }
                self.chrome.last_action = Some(ui::i18n::t("Menu.DeleteMove").to_owned());
                cx.notify();
            }
            KeyAction::ToggleEvalBar => {
                self.toggle_pane_visibility("eval-bar", cx);
            }
            KeyAction::PracticeTab => {
                self.notation_dock_tab = NotationDockTab::OpeningsBook;
                self.chrome.last_action = Some(ui::i18n::t("Board.Tabs.Practice").to_owned());
                self.navigate(Route::Workbench, cx);
            }
            KeyAction::AnalysisTab => {
                self.notation_dock_tab = NotationDockTab::Notation;
                self.chrome.last_action = Some(ui::i18n::t("Board.Tabs.Analysis").to_owned());
                self.navigate(Route::Workbench, cx);
            }
            KeyAction::DatabaseTab => {
                self.notation_dock_tab = NotationDockTab::OpeningsBook;
                self.chrome.last_action = Some(ui::i18n::t("Board.Tabs.Database").to_owned());
                self.navigate(Route::Workbench, cx);
            }
            KeyAction::AnnotateTab => {
                self.notation_dock_tab = NotationDockTab::Annotate;
                self.chrome.last_action = Some(ui::i18n::t("Board.Tabs.Annotate").to_owned());
                self.navigate(Route::Workbench, cx);
            }
            KeyAction::InfoTab => {
                self.notation_dock_tab = NotationDockTab::Info;
                self.chrome.last_action = Some(ui::i18n::t("Board.Tabs.Info").to_owned());
                self.navigate(Route::Workbench, cx);
            }
            KeyAction::CloseTab => {
                if let Some(id) = self.workspace.active_tab_id().map(str::to_owned) {
                    self.close_tab(&id, cx);
                }
            }
            KeyAction::CycleTabNext => {
                let tabs = self.workspace.tabs();
                if let Some(active) = self.workspace.active_tab_id() {
                    if let Some(pos) = tabs.iter().position(|t| t.value == active) {
                        let next = (pos + 1) % tabs.len().max(1);
                        let id = tabs[next].value.clone();
                        self.workspace.select_tab(&id);
                        self.sync_workspace_session(cx);
                        cx.notify();
                    }
                }
            }
            KeyAction::CycleTabPrev => {
                let tabs = self.workspace.tabs();
                if let Some(active) = self.workspace.active_tab_id() {
                    if let Some(pos) = tabs.iter().position(|t| t.value == active) {
                        let prev = (pos + tabs.len().saturating_sub(1)) % tabs.len().max(1);
                        let id = tabs[prev].value.clone();
                        self.workspace.select_tab(&id);
                        self.sync_workspace_session(cx);
                        cx.notify();
                    }
                }
            }
            KeyAction::SelectTab1 | KeyAction::SelectTab2 | KeyAction::SelectTab3
            | KeyAction::SelectTab4 | KeyAction::SelectTab5 | KeyAction::SelectTab6
            | KeyAction::SelectTab7 | KeyAction::SelectTab8 | KeyAction::SelectTab9 => {
                let idx = match action {
                    KeyAction::SelectTab1 => 0,
                    KeyAction::SelectTab2 => 1,
                    KeyAction::SelectTab3 => 2,
                    KeyAction::SelectTab4 => 3,
                    KeyAction::SelectTab5 => 4,
                    KeyAction::SelectTab6 => 5,
                    KeyAction::SelectTab7 => 6,
                    KeyAction::SelectTab8 => 7,
                    KeyAction::SelectTab9 => 8,
                    _ => 0,
                };
                if let Some(tab) = self.workspace.tabs().get(idx).cloned() {
                    self.workspace.select_tab(&tab.value);
                    self.sync_workspace_session(cx);
                    cx.notify();
                }
            }
            KeyAction::NewWindow => {
                self.notify_action(
                    "Menu.File.NewWindow",
                    ui::i18n::t("Menu.File.NewWindow").to_owned(),
                    NotificationKind::Info,
                    cx,
                );
            }
            KeyAction::OpenSettings => {
                self.navigate(Route::from_path("/settings"), cx);
            }
            KeyAction::ReloadWindow => {
                self.refresh_recent_files();
                self.apply_board_view_options(cx);
                self.refresh_tool_states();
                self.notify_action("Menu.View.Reload", ui::i18n::t("Menu.View.Reload").to_owned(), NotificationKind::Info, cx);
            }
            KeyAction::ToggleFullscreen => {
                let _ = window.toggle_fullscreen();
                cx.notify();
            }
            KeyAction::ToggleRibbon => {
                self.chrome.toggle_ribbon();
                self.persist_settings(cx);
                cx.notify();
            }
            KeyAction::ToggleStatusBar => {
                self.chrome.toggle_status_bar();
                self.persist_settings(cx);
                cx.notify();
            }
            KeyAction::ShowLogs => {
                self.chrome.open_named_modal("engine-logs");
                cx.notify();
            }
            KeyAction::CommandPalette => {
                self.command_palette_open = !self.command_palette_open;
                if self.command_palette_open {
                    self.open_menu = None;
                }
                cx.notify();
            }
            KeyAction::NewAnalysisTab => {
                self.new_analysis_tab(cx);
            }
            KeyAction::AnnotationBrilliant
            | KeyAction::AnnotationGood
            | KeyAction::AnnotationInteresting
            | KeyAction::AnnotationDubious
            | KeyAction::AnnotationMistake
            | KeyAction::AnnotationBlunder => {
                let current = self.board_model.current_node_id();
                if current != chess_core::GameTree::ROOT {
                    let nag = match action {
                        KeyAction::AnnotationGood => 1,
                        KeyAction::AnnotationMistake => 2,
                        KeyAction::AnnotationBrilliant => 3,
                        KeyAction::AnnotationBlunder => 4,
                        KeyAction::AnnotationInteresting => 5,
                        KeyAction::AnnotationDubious => 6,
                        _ => unreachable!(),
                    };
                    self.board_model.tree.toggle_nag(current, nag);
                    if let Some(tab) = self.workspace.active_tab().cloned() {
                        if tab.kind == TabType::Analysis {
                            let _ = self.workspace.mark_dirty(&tab.value, true);
                            self.sync_workspace_session(cx);
                        }
                    }
                }
                let label = format!("Settings.Keybinds.Actions.{}", action.id());
                self.chrome.last_action = Some(ui::i18n::t(&label).to_owned());
                cx.notify();
            }
            KeyAction::ToggleAllEngines => {
                self.handle_engine_action("toggle", cx);
            }
            KeyAction::ToggleBlur => {
                self.board_blur = !self.board_blur;
                self.chrome.last_action = Some(format!(
                    "{}: {}",
                    ui::i18n::t("Settings.Keybinds.Actions.TOGGLE_BLUR"),
                    ui::i18n::t(if self.board_blur { "Common.On" } else { "Common.Off" })
                ));
                cx.notify();
            }
            KeyAction::GenerateReport => {
                let tab_id = self
                    .workspace
                    .active_tab_id()
                    .unwrap_or("tab-0")
                    .to_owned();
                let msg = ui::i18n::t("Settings.Keybinds.Actions.GENERATE_REPORT").to_owned();
                self.chrome.last_action = Some(msg.clone());
                self.chrome
                    .push_notification("Board.Tabs.Info", msg, NotificationKind::Info);
                self.open_auxiliary(AuxWindowKind::Report { tab_id }, cx);
            }
            KeyAction::PreviousGame => {
                self.game_index = self.game_index.saturating_sub(1);
                self.chrome.last_action = Some(format!("{}: {}", ui::i18n::t("Workbench.Game"), self.game_index + 1));
                cx.notify();
            }
            KeyAction::NextGame => {
                self.game_index = self.game_index.saturating_add(1);
                self.chrome.last_action = Some(format!("{}: {}", ui::i18n::t("Workbench.Game"), self.game_index + 1));
                cx.notify();
            }
        }
    }

    fn navigate(&mut self, mut route: Route, cx: &mut Context<Self>) {
        if matches!(&route, Route::Databases) {
            let active = self.session.active_database_title();
            route = Route::databases_destination(active.as_deref());
        }
        self.navigation.navigate(route);
        self.chrome.on_route_changed();
        self.open_menu = None;
        cx.notify();
    }

    fn run_command(
        &mut self,
        command: ShellCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match command {
            ShellCommand::Ribbon(ribbon) => self.handle_ribbon_command(ribbon, window, cx),
            ShellCommand::Navigate(path) => self.navigate(Route::from_path(path), cx),
            ShellCommand::NewAnalysis => self.new_analysis_tab(cx),
            ShellCommand::NewGame => {
                let name = ui::i18n::t("Workbench.NewGame").to_owned();
                self.workspace.create_tab(TabType::Play, name);
                self.sync_workspace_session(cx);
                self.navigate(Route::Workbench, cx);
            }
            ShellCommand::PositionSetup => {
                let name = ui::i18n::t("Workbench.PositionSetup").to_owned();
                self.workspace.create_tab(TabType::Analysis, name);
                self.sync_workspace_session(cx);
                self.navigate(Route::Workbench, cx);
            }
            ShellCommand::RequestQuit => self.request_quit(window, cx),
            ShellCommand::ForceQuit => {
                self.chrome.close_modal();
                self.flush_pending_files();
                window.remove_window();
            }
            ShellCommand::About => {
                self.open_menu = None;
                self.chrome.modal = Some(ShellModal::About);
                cx.notify();
            }
            ShellCommand::ToggleRibbon => {
                self.chrome.toggle_ribbon();
                self.persist_settings(cx);
                cx.notify();
            }
            ShellCommand::ToggleStatusBar => {
                self.chrome.toggle_status_bar();
                self.persist_settings(cx);
                cx.notify();
            }
            ShellCommand::ToggleFullscreen => {
                let _ = window.toggle_fullscreen();
                cx.notify();
            }
            ShellCommand::ToggleFullscreenBoard => self.toggle_fullscreen_board(window, cx),
            ShellCommand::ToggleTheme => match self.theme.scheme {
                ColorScheme::Light => self.apply_color_scheme(ColorScheme::Dark, cx),
                ColorScheme::Dark => self.apply_color_scheme(ColorScheme::Light, cx),
            },
            ShellCommand::SetTheme(scheme) => self.apply_color_scheme(scheme, cx),
            ShellCommand::RestoreFontSize => self.restore_font_size(cx),
            ShellCommand::AdjustFont(delta) => self.adjust_font_scale(delta, cx),
            ShellCommand::SetLocale(code) => self.set_locale_code(code, cx),
            ShellCommand::SetNativeTitleBar(native) => {
                self.chrome.native_title_bar = native;
                self.persist_settings(cx);
                cx.notify();
            }
            ShellCommand::ResetDirectoryOverrides => {
                for key in [
                    platform::settings::DOCUMENT_DIR_KEY,
                    platform::settings::DATABASES_DIR_KEY,
                    platform::settings::ENGINES_DIR_KEY,
                    platform::settings::PUZZLES_DIR_KEY,
                ] {
                    self.settings.settings_mut().remove(key);
                }
                self.persist_settings(cx);
                cx.notify();
            }
            ShellCommand::SetSettingsCategory(category) => {
                self.settings_category = category;
                cx.notify();
            }
            ShellCommand::ToggleSettingBool(key, default) => {
                let current = self.settings.settings().get_bool(key).unwrap_or(default);
                self.settings
                    .settings_mut()
                    .set(key, serde_json::Value::Bool(!current));
                let mut prefs = self.sound.preferences();
                prefs.enabled = self.settings.settings().get_bool("sound-enabled").unwrap_or(true);
                prefs.collection = self.settings.settings().get_string("sound-collection").unwrap_or_else(|| "standard".to_owned());
                prefs.volume = self.settings.settings().get_f64("sound-volume").unwrap_or(0.8) as f32;
                self.sound.set_preferences(prefs);
                self.apply_board_view_options(cx);
                self.persist_settings(cx);
                cx.notify();
            }
            ShellCommand::StartKeybindRecording(action) => {
                self.keybind_recording = Some(action);
                self.keybind_recorded = None;
                cx.notify();
            }
            ShellCommand::ConfirmKeybind => {
                if let (Some(action), Some(combo)) =
                    (self.keybind_recording, self.keybind_recorded.take())
                {
                    let normalized = crate::keybinds::normalize_keys_for_platform(
                        &combo, self.platform,
                    );
                    self.keymap.set_keys(action, normalized);
                    self.persist_settings(cx);
                }
                self.keybind_recording = None;
                cx.notify();
            }
            ShellCommand::CancelKeybind => {
                self.keybind_recording = None;
                self.keybind_recorded = None;
                cx.notify();
            }
            ShellCommand::ResetKeybinds => {
                self.keymap.reset(self.platform);
                self.keybind_recording = None;
                self.keybind_recorded = None;
                self.persist_settings(cx);
                cx.notify();
            }
            ShellCommand::OpenNamedModal(id) => {
                self.open_menu = None;
                match id {
                    "check-update" => {
                        self.updater_ui.check();
                    }
                    "tablebase" => {
                        let gaviota_dir = self
                            .settings
                            .settings()
                            .get_string("tablebase-gaviota-dir")
                            .map(PathBuf::from)
                            .unwrap_or_else(|| self.settings.resolved_paths().document_dir.join("gaviota"));
                        self.tablebase.refresh(&gaviota_dir);
                    }
                    "vision-model" => {
                        let vision_dir = self.settings.resolved_paths().document_dir.join("vision");
                        self.vision_ui.refresh(&vision_dir);
                    }
                    _ => {}
                }
                self.chrome.open_named_modal(id);
                cx.notify();
            }
            ShellCommand::FileAction(action) => self.handle_file_action(action, cx),
            ShellCommand::EngineAction(action) => self.handle_engine_action(action, cx),
            ShellCommand::SelectTab(id) => {
                if self.workspace.select_tab(&id) {
                    self.sync_workspace_session(cx);
                    self.navigate(Route::Workbench, cx);
                }
            }
            ShellCommand::CloseTab(id) => self.close_tab(&id, cx),
            ShellCommand::ForceCloseTab(id) => self.force_close_tab(&id, cx),
            ShellCommand::SaveAndCloseTab(id) => {
                self.handle_file_action("save", cx);
                self.force_close_tab(&id, cx);
            }
            ShellCommand::CloseOtherTabs => self.close_other_tabs(cx),
            ShellCommand::ReopenTab => self.reopen_tab(cx),
            ShellCommand::DuplicateTab(id) => {
                if let Some(new_id) = self.workspace.duplicate_tab(&id) {
                    self.sync_workspace_session(cx);
                    let _ = self.workspace.select_tab(&new_id);
                    self.navigate(Route::Workbench, cx);
                }
            }
            ShellCommand::RenameTab(id, name) => {
                if self.workspace.rename_tab(&id, name) {
                    self.sync_workspace_session(cx);
                    cx.notify();
                }
            }
            ShellCommand::DismissNotification(id) => {
                self.chrome.dismiss_notification(id);
                cx.notify();
            }
            ShellCommand::ModalClose => self.cancel_modal(cx),
            ShellCommand::PageMinimize => {
                self.chrome.page_minimized = true;
                cx.notify();
            }
            ShellCommand::PageRestore => {
                self.chrome.page_minimized = false;
                cx.notify();
            }
            ShellCommand::PageMaximize => {
                self.chrome.page_maximized = !self.chrome.page_maximized;
                cx.notify();
            }
            ShellCommand::PageClose => self.navigate(Route::Workbench, cx),
            ShellCommand::SelectRibbon(tab) => {
                if self.chrome.active_ribbon == tab && self.chrome.ribbon_collapsed {
                    self.chrome.ribbon_collapsed = false;
                    self.persist_settings(cx);
                } else {
                    self.chrome.active_ribbon = tab;
                }
                cx.notify();
            }
            ShellCommand::ToggleMenu(menu) => {
                self.open_menu = if self.open_menu == Some(menu) {
                    None
                } else {
                    Some(menu)
                };
                cx.notify();
            }
            ShellCommand::OpenRecentFile(path) => {
                let p = PathBuf::from(path);
                if p.exists() {
                    self.load_pgn_into_new_analysis_tab(&p, cx);
                } else {
                    self.notify_action("Common.Error", format!("{}: {}", ui::i18n::t("Tab.OpenFailed"), p.display()), NotificationKind::Error, cx);
                    self.refresh_recent_files();
                }
            }
            ShellCommand::SetBoardDock(tab) => {
                self.notation_dock_tab = tab;
                self.navigate(Route::Workbench, cx);
            }
            ShellCommand::BoardDock(action) => {
                self.handle_board_dock_action(action, cx);
            }
            ShellCommand::CommandPaletteSubmit => {
                self.execute_command_palette(cx);
            }
        }
    }

    fn handle_ribbon_command(
        &mut self,
        command: RibbonCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match command {
            RibbonCommand::Navigate(path) => self.navigate(Route::from_path(path), cx),
            RibbonCommand::NewAnalysis => self.new_analysis_tab(cx),
            RibbonCommand::NewGame => self.run_command(ShellCommand::NewGame, window, cx),
            RibbonCommand::PositionSetup => {
                self.run_command(ShellCommand::PositionSetup, window, cx)
            }
            RibbonCommand::ToggleRibbon => {
                self.run_command(ShellCommand::ToggleRibbon, window, cx)
            }
            RibbonCommand::ToggleStatusBar => {
                self.run_command(ShellCommand::ToggleStatusBar, window, cx)
            }
            RibbonCommand::ToggleTheme => self.run_command(ShellCommand::ToggleTheme, window, cx),
            RibbonCommand::RestoreFontSize => {
                self.run_command(ShellCommand::RestoreFontSize, window, cx)
            }
            RibbonCommand::ToggleFullscreen => {
                self.run_command(ShellCommand::ToggleFullscreenBoard, window, cx)
            }
            RibbonCommand::About => self.run_command(ShellCommand::About, window, cx),
            RibbonCommand::Key(action) => self.run_key_action(action, window, cx),
            RibbonCommand::NewTraining(kind) => self.open_training_tab(kind, cx),
            RibbonCommand::NewPlayMode(mode) => self.open_play_mode(mode, cx),
            RibbonCommand::ToggleSetting(name) => self.toggle_shell_setting(name, cx),
            RibbonCommand::TogglePane(name) => self.toggle_pane_visibility(name, cx),
            RibbonCommand::LayoutPreset(name) => self.apply_layout_preset(name, cx),
            RibbonCommand::OpenModal(id) => self.run_command(ShellCommand::OpenNamedModal(id), window, cx),
            RibbonCommand::EngineAction(action) => self.handle_engine_action(action, cx),
            RibbonCommand::FileAction(action) => self.handle_file_action(action, cx),
        }
    }

    fn apply_color_scheme(&mut self, scheme: ColorScheme, cx: &mut Context<Self>) {
        self.theme = match scheme {
            ColorScheme::Light => ThemeTokens::light(),
            ColorScheme::Dark => ThemeTokens::dark(),
        };
        gpui_ui::set_theme(cx, &self.theme, self.font_scale);
        persist_color_scheme(self.settings.settings_mut(), scheme);
        self.persist_settings(cx);
        cx.notify();
    }

    fn restore_font_size(&mut self, cx: &mut Context<Self>) {
        self.font_scale = FontScale::default();
        let _ = self.settings.set_font_size_percent(100.0);
        gpui_ui::set_theme(cx, &self.theme, self.font_scale);
        self.persist_settings(cx);
        cx.notify();
    }

    fn new_analysis_tab(&mut self, cx: &mut Context<Self>) {
        let name = ui::i18n::t("Menu.File.NewAnalysis").to_owned();
        self.workspace.create_tab(TabType::Analysis, name);
        self.sync_workspace_session(cx);
        self.navigate(Route::Workbench, cx);
    }

    fn request_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dirty_tabs = self.workspace.dirty_tab_count();
        let running_reports = self
            .windows
            .reports
            .values()
            .filter(|report| report.running)
            .count();
        let has_live_game = self
            .workspace
            .tabs()
            .iter()
            .any(|tab| tab.kind == TabType::Play);
        if dirty_tabs > 0 || running_reports > 0 || has_live_game {
            self.open_menu = None;
            self.chrome.modal = Some(ShellModal::QuitConfirm {
                dirty_tabs,
                running_reports,
            });
            cx.notify();
        } else {
            self.flush_pending_files();
            window.remove_window();
        }
    }

    fn close_tab(&mut self, id: &str, cx: &mut Context<Self>) {
        let name = self
            .workspace
            .tab(id)
            .map(|tab| tab.name.clone())
            .unwrap_or_default();
        // Mark report-in-progress from running report windows for this tab.
        let report_running = self.windows.reports.get(id).is_some_and(|r| r.running);
        if report_running {
            self.workspace.set_report_in_progress(id, true);
        }
        match self.workspace.close_tab_with_mode(id, false, CloseMode::SaveAndClose) {
            CloseResult::Closed => self.after_tab_closed(id, cx),
            CloseResult::ConfirmationRequired => {
                self.chrome.modal = Some(ShellModal::CloseTabConfirm {
                    tab_id: id.to_owned(),
                    tab_name: name,
                });
                cx.notify();
            }
            CloseResult::NotFound => {}
        }
    }

    fn force_close_tab(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.workspace.close_tab_with_mode(id, true, CloseMode::Discard) == CloseResult::Closed {
            self.after_tab_closed(id, cx);
        }
    }

    fn after_tab_closed(&mut self, id: &str, cx: &mut Context<Self>) {
        self.chrome.close_modal();
        self.on_tab_removed(id);
        self.sync_workspace_session(cx);
        cx.notify();
    }

    fn close_other_tabs(&mut self, cx: &mut Context<Self>) {
        let Some(active) = self.workspace.active_tab_id().map(str::to_owned) else {
            return;
        };
        let result = self.workspace.close_other_tabs(&active, false);
        for id in &result.closed {
            self.on_tab_removed(id);
        }
        if let Some(id) = result.confirmation_required.first() {
            let name = self
                .workspace
                .tab(id)
                .map(|tab| tab.name.clone())
                .unwrap_or_default();
            self.chrome.modal = Some(ShellModal::CloseTabConfirm {
                tab_id: id.clone(),
                tab_name: name,
            });
        }
        self.sync_workspace_session(cx);
        self.open_menu = None;
        cx.notify();
    }

    fn reopen_tab(&mut self, cx: &mut Context<Self>) {
        if self.workspace.reopen_closed().is_some() {
            self.sync_workspace_session(cx);
            self.navigate(Route::Workbench, cx);
        }
    }

    fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.record_keybind_key(event, cx) {
            return;
        }
        let key = event.keystroke.key.as_str();
        if self.command_palette_open {
            if key == "escape" {
                self.command_palette_open = false;
                self.renaming_tab_id = None;
                cx.stop_propagation();
                cx.notify();
                return;
            }
            if key == "enter" {
                self.execute_command_palette(cx);
                cx.stop_propagation();
                return;
            }
            // let input handle other keys
            return;
        }
        if key == "f2" {
            if let Some(tab) = self.workspace.active_tab().cloned() {
                self.renaming_tab_id = Some(tab.value);
                self.tab_rename_draft = tab.name.clone();
                self.command_palette_open = true;
                self.command_palette_input.update(cx, |input, cx| input.set_value(tab.name, window, cx));
                cx.stop_propagation();
                cx.notify();
                return;
            }
        }
        if key == "escape" {
            if let Some(modal) = self.chrome.modal.clone() {
                if let ShellModal::CloseTabConfirm { tab_id, .. } = modal {
                    self.workspace.dismiss_pending_close(&tab_id);
                }
                self.chrome.close_modal();
                self.open_menu = None;
                cx.stop_propagation();
                cx.notify();
                return;
            }
            if self.open_menu.is_some() {
                self.open_menu = None;
                cx.stop_propagation();
                cx.notify();
                return;
            }
        }

        let stack = window.context_stack();
        let typing = stack.iter().any(|context| {
            ["Input", "Popover", "Menu", "List", "Dialog"]
                .iter()
                .any(|name| context.contains(name))
        });
        if typing {
            return;
        }

        if key == "f11" {
            self.toggle_fullscreen_board(window, cx);
            cx.stop_propagation();
            return;
        }
        if key == "f1" && event.keystroke.modifiers.control {
            let _ = self.run_command(ShellCommand::ToggleRibbon, window, cx);
            cx.stop_propagation();
            return;
        }
        if key == "escape" {
            if self.fullscreen_board_mode {
                self.toggle_fullscreen_board(window, cx);
                cx.stop_propagation();
            } else if !self.navigation.is_board_route() {
                self.navigate(Route::Workbench, cx);
                cx.stop_propagation();
            }
            return;
        }

        let normalized_key = match key {
            "left" => "arrowleft",
            "right" => "arrowright",
            "up" => "arrowup",
            "down" => "arrowdown",
            other => other,
        };
        let modifiers = event.keystroke.modifiers;
        let input = KeyInput::new(
            normalized_key,
            modifiers.control,
            modifiers.platform,
            modifiers.shift,
            modifiers.alt,
        );
        let context = KeyContext {
            route_is_workbench: self.navigation.is_board_route(),
            active_tab: self.workspace.active_tab().map(|tab| tab.kind),
            is_repertoire: false,
            focus: FocusKind::Normal,
            recording_keybind: self.keybind_recording.is_some(),
        };
        if let KeyDispatch::Action(action) =
            dispatch_key(&self.keymap, &input, context, self.platform)
        {
            self.run_key_action(action, window, cx);
            cx.stop_propagation();
        }
    }
}

fn value_row(
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    name: impl Into<gpui::SharedString>,
    value: impl Into<gpui::SharedString>,
    scale: FontScale,
) -> Div {
    gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .justify_between()
        .gap(gpui::px(metrics.spacing.md))
        .px(gpui::px(metrics.spacing.sm))
        .py(gpui::px(metrics.spacing.sm))
        .rounded(gpui::px(tokens.radii.sm))
        .child(
            text_el(name, TextRole::Body, scale, tokens.ink)
                .min_w_0()
                .truncate(),
        )
        .child(
            text_el(value, TextRole::Body, scale, tokens.ink_muted)
                .flex_none()
                .truncate(),
        )
}

fn entry_card(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    gpui_ui::adaptive_panel(tokens, metrics)
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .gap(gpui::px(metrics.spacing.sm))
        .p(gpui::px(metrics.spacing.lg))
}

fn empty_settings_state(
    key: &'static str,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    gpui_ui::v_flex()
        .w_full()
        .items_center()
        .justify_center()
        .p(gpui::px(metrics.spacing.xl))
        .child(text_el(
            ui::i18n::t(key),
            TextRole::Body,
            scale,
            tokens.ink_muted,
        ))
}

fn settings_row(
    title: impl Into<gpui::SharedString>,
    description: impl Into<gpui::SharedString>,
    control: Div,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .items_start()
        .justify_between()
        .gap(gpui::px(metrics.spacing.md))
        .px(gpui::px(metrics.spacing.sm))
        .py(gpui::px(metrics.spacing.sm))
        .rounded(gpui::px(tokens.radii.sm))
        .child(
            gpui_ui::v_flex()
                .flex_1()
                .min_w_0()
                .gap(gpui::px(metrics.spacing.xxs))
                .child(
                    text_el(title, TextRole::Body, scale, tokens.ink)
                        .min_w_0()
                        .truncate(),
                )
                .child(
                    text_el(description, TextRole::Caption, scale, tokens.ink_muted)
                        .min_w_0()
                        .truncate(),
                ),
        )
        .child(control.flex_none())
}

fn shortcut_caps(
    tokens_in: &[String],
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let mut row = gpui_ui::h_flex().gap(gpui::px(metrics.spacing.xxs));
    for (index, token) in tokens_in.iter().enumerate() {
        if index > 0 {
            row = row.child(text_el(
                "+",
                TextRole::Caption,
                scale,
                tokens.ink_subtle,
            ));
        }
        row = row.child(
            gpui_ui::h_flex()
                .h(gpui::px(metrics.controls.chip_height()))
                .px(gpui::px(metrics.controls.chip_padding().left))
                .rounded(gpui::px(tokens.radii.xs))
                .border_aero(tokens.border)
                .bg_aero(tokens.surface_subtle)
                .font_sans()
                .text_size(gpui::px(metrics.typography.px(TextRole::Caption)))
                .text_aero(tokens.ink)
                .child(token.clone()),
        );
    }
    row
}

impl Drop for ShellView {
    fn drop(&mut self) {
        self.flush_pending_files();
    }
}

fn rgba(color: Color) -> gpui::Rgba {
    gpui::rgba(color.to_rgba_u32())
}

fn text_el(
    content: impl Into<SharedString>,
    role: TextRole,
    scale: FontScale,
    color: Color,
) -> Div {
    gpui_ui::text(content, role, scale, color)
}

fn with_tooltip(element: Stateful<Div>, text: SharedString) -> Stateful<Div> {
    element.tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx))
}

fn command_click(
    entity: Entity<ShellView>,
    command: ShellCommand,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, window, cx| {
        let command = command.clone();
        entity.update(cx, |this, cx| this.run_command(command, window, cx));
    }
}

fn styled_button(
    id: impl Into<ElementId>,
    label: SharedString,
    active: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Stateful<Div> {
    let padding = metrics.controls.compact_button_padding();
    let (bg, fg, border, hover) = if active {
        (
            tokens.accent_soft,
            tokens.accent_ink,
            tokens.accent_border,
            tokens.active,
        )
    } else {
        (
            tokens.surface,
            tokens.ink,
            tokens.border,
            tokens.hover,
        )
    };
    let hover_bg = rgba(hover);
    gpui_ui::h_flex()
        .id(id)
        .h(px(metrics.controls.compact_button_height()))
        .px(px(padding.left))
        .gap(px(metrics.controls.button_icon_gap()))
        .rounded(px(tokens.radii.sm))
        .border_1()
        .border_color(rgba(border))
        .bg_aero(bg)
        .text_aero(fg)
        .font_sans()
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(metrics.typography.px(TextRole::Button)))
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .child(div().min_w_0().truncate().child(label))
}

fn icon_button(
    id: impl Into<ElementId>,
    glyph: &'static str,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Stateful<Div> {
    let side = metrics.controls.title_bar_height() * 1.15;
    let hover_bg = rgba(tokens.hover);
    let scale = metrics.scale();
    gpui_ui::h_flex()
        .id(id)
        .size(px(side))
        .justify_center()
        .rounded(px(tokens.radii.sm))
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .child(
            gpui_ui::text(glyph, TextRole::Body, scale, tokens.ink_muted)
                .font_weight(FontWeight::SEMIBOLD),
        )
}

fn menu_item(
    id: impl Into<ElementId>,
    label: SharedString,
    shortcut: Option<SharedString>,
    command: ShellCommand,
    entity: Entity<ShellView>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Stateful<Div> {
    let padding = metrics.controls.menu_item_padding();
    let hover_bg = rgba(tokens.hover);
    let scale = metrics.scale();
    gpui_ui::h_flex()
        .id(id)
        .h(px(metrics.controls.menu_item_height()))
        .px(px(padding.left))
        .gap(px(metrics.controls.menu_item_icon_gap()))
        .rounded(px(tokens.radii.sm))
        .font_sans()
        .text_size(px(metrics.typography.px(TextRole::BodyLarge)))
        .text_aero(tokens.ink)
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .on_click(move |_, window, cx| {
            let command = command.clone();
            entity.update(cx, |this, cx| {
                this.open_menu = None;
                this.run_command(command, window, cx);
            });
        })
        .child(div().flex_1().min_w_0().truncate().child(label))
        .children(shortcut.map(|shortcut| {
            gpui_ui::text(shortcut, TextRole::Caption, scale, tokens.ink_subtle)
        }))
}

fn menu_label(
    key: &'static str,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Div {
    let padding = metrics.controls.menu_label_padding();
    let _scale = metrics.scale();
    gpui_ui::h_flex()
        .h(px(metrics.controls.menu_label_height()))
        .px(px(padding.left))
        .font_sans()
        .text_size(px(metrics.typography.px(TextRole::Label)))
        .font_weight(FontWeight::SEMIBOLD)
        .text_aero(tokens.ink_subtle)
        .truncate()
        .child(ui::i18n::t(key))
}

fn menu_separator(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    div()
        .my(px(metrics.spacing.xs))
        .h(px(metrics.spacing.xxs * 0.5))
        .w_full()
        .bg_aero(tokens.border_subtle)
}

fn system_control(
    id: &'static str,
    area: WindowControlArea,
    control: Stateful<Div>,
) -> impl IntoElement {
    #[cfg(target_os = "windows")]
    {
        div().id(id).flex_none().h_full().window_control_area(area).child(control)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (id, area);
        div().flex_none().h_full().child(control)
    }
}

fn drag_region() -> impl IntoElement {
    let region = div().id("window-drag").absolute().inset_0();
    #[cfg(target_os = "windows")]
    {
        return region.window_control_area(WindowControlArea::Drag);
    }
    #[cfg(not(target_os = "windows"))]
    {
        region
            .on_mouse_down(MouseButton::Left, |event, window, _| {
                if event.click_count == 2 {
                    window.zoom_window();
                } else {
                    window.start_window_move();
                }
            })
            .on_mouse_down(MouseButton::Right, |event, window, _| {
                window.show_window_menu(event.position);
            })
    }
}

fn resize_handles(_tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Vec<Stateful<Div>> {
    let edge_px = px(metrics.spacing.xs);
    let corner_px = px(metrics.spacing.lg);
    let handle = move |index: u32, resize_edge: ResizeEdge, cursor: CursorStyle| {
        div()
            .id(("window-resize", index as usize))
            .absolute()
            .occlude()
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.start_window_resize(resize_edge);
                cx.stop_propagation();
            })
    };
    vec![
        handle(0, ResizeEdge::Top, CursorStyle::ResizeUpDown)
            .top_0()
            .left(corner_px)
            .right(corner_px)
            .h(edge_px),
        handle(1, ResizeEdge::Bottom, CursorStyle::ResizeUpDown)
            .bottom_0()
            .left(corner_px)
            .right(corner_px)
            .h(edge_px),
        handle(2, ResizeEdge::Left, CursorStyle::ResizeLeftRight)
            .left_0()
            .top(corner_px)
            .bottom(corner_px)
            .w(edge_px),
        handle(3, ResizeEdge::Right, CursorStyle::ResizeLeftRight)
            .right_0()
            .top(corner_px)
            .bottom(corner_px)
            .w(edge_px),
        handle(4, ResizeEdge::TopLeft, CursorStyle::ResizeUpLeftDownRight)
            .top_0()
            .left_0()
            .size(corner_px),
        handle(5, ResizeEdge::TopRight, CursorStyle::ResizeUpRightDownLeft)
            .top_0()
            .right_0()
            .size(corner_px),
        handle(
            6,
            ResizeEdge::BottomLeft,
            CursorStyle::ResizeUpRightDownLeft,
        )
        .bottom_0()
        .left_0()
        .size(corner_px),
        handle(
            7,
            ResizeEdge::BottomRight,
            CursorStyle::ResizeUpLeftDownRight,
        )
        .bottom_0()
        .right_0()
        .size(corner_px),
    ]
}

impl ShellView {
    fn render_title_bar(
        &mut self,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        scale: FontScale,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let orb_size = metrics.controls.title_bar_height() * 0.75;
        let shared = self.entity(cx);
        let orb = with_tooltip(
            gpui_ui::h_flex()
                .id("chess-menu")
                .size(px(orb_size))
                .justify_center()
                .rounded(px(orb_size / 2.0))
                .border_1()
                .border_color(rgba(tokens.border))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_menu = if this.open_menu == Some(OpenMenu::Main) {
                        None
                    } else {
                        Some(OpenMenu::Main)
                    };
                    cx.notify();
                }))
                .child(
                    gpui::img(assets::LOGO_ASSET)
                        .size(px(orb_size * 0.82))
                        .rounded(px(orb_size / 2.0)),
                ),
            ui::i18n::t("Workbench.ChessMenu").into(),
        );

        let quick = |id: &'static str,
                     glyph: &'static str,
                     label_key: &'static str,
                     action: KeyAction| {
            let button = icon_button(id, glyph, tokens, metrics)
                .on_click(command_click(
                    shared.clone(),
                    ShellCommand::Ribbon(RibbonCommand::Key(action)),
                ));
            let key = shortcut_display(self.keymap.keys(action), self.platform);
            let tip = if key.is_empty() {
                ui::i18n::t(label_key).to_owned()
            } else {
                format!("{} ({})", ui::i18n::t(label_key), key)
            };
            with_tooltip(button, tip.into())
        };
        let customize = with_tooltip(
            icon_button("quick-customize", "▾", tokens, metrics).on_click(command_click(
                shared.clone(),
                ShellCommand::ToggleMenu(OpenMenu::Customize),
            )),
            ui::i18n::t("Workbench.CustomizeQuickAccess").into(),
        );

        let left = gpui_ui::h_flex()
            .id("title-left")
            .occlude()
            .gap(px(metrics.spacing.xs))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(orb)
            .child(
                gpui_ui::h_flex()
                    .gap(px(metrics.spacing.xxs))
                    .pl(px(metrics.spacing.xs))
                    .border_l_1()
                    .border_color(rgba(tokens.border_subtle))
                    .child(quick(
                        "quick-save",
                        "▣",
                        "Menu.File.SaveGame",
                        KeyAction::SaveFile,
                    ))
                    .child(quick(
                        "quick-open",
                        "▤",
                        "Workbench.OpenPGN",
                        KeyAction::OpenFile,
                    ))
                    .child(quick(
                        "quick-prev",
                        "◀",
                        "Workbench.CancelMove",
                        KeyAction::PreviousMove,
                    ))
                    .child(quick(
                        "quick-flip",
                        "⇅",
                        "Workbench.FlipBoard",
                        KeyAction::SwapOrientation,
                    ))
                    .child(customize),
            );

        let center = gpui_ui::h_flex()
            .absolute()
            .left_0()
            .right_0()
            .top_0()
            .bottom_0()
            .justify_center()
            .child(
                text_el(PRODUCT_NAME, TextRole::Label, scale, tokens.ink)
                    .font_weight(FontWeight::SEMIBOLD),
            );

        let hover_bg = rgba(tokens.hover);
        let close_hover_bg = gpui::rgba(0xe811_23ff);
        let close_hover_fg = rgba(Color::rgb(255, 255, 255));
        let maximized = window.is_maximized();
        let minimize = system_control(
            "window-minimize-wrap",
            WindowControlArea::Min,
            gpui_ui::h_flex()
                .id("window-minimize")
                .flex_none()
                .w(px(40.0))
                .h_full()
                .items_center()
                .justify_center()
                .text_aero(tokens.ink)
                .font_sans()
                .text_size(px(metrics.typography.px(TextRole::Body)))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg))
                .on_click(|_, window, _| window.minimize_window())
                .child("—"),
        );
        let maximize = system_control(
            "window-maximize-wrap",
            WindowControlArea::Max,
            gpui_ui::h_flex()
                .id("window-maximize")
                .flex_none()
                .w(px(40.0))
                .h_full()
                .items_center()
                .justify_center()
                .text_aero(tokens.ink)
                .font_sans()
                .text_size(px(metrics.typography.px(TextRole::Body)))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg))
                .on_click(|_, window, _| window.zoom_window())
                .child(if maximized { "❐" } else { "□" }),
        );
        let close = system_control(
            "window-close-wrap",
            WindowControlArea::Close,
            gpui_ui::h_flex()
                .id("window-close")
                .flex_none()
                .w(px(40.0))
                .h_full()
                .items_center()
                .justify_center()
                .text_aero(tokens.ink)
                .font_sans()
                .text_size(px(metrics.typography.px(TextRole::BodyLarge)))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .hover(move |style| style.bg(close_hover_bg).text_color(close_hover_fg))
                .on_click(command_click(shared.clone(), ShellCommand::RequestQuit))
                .child("×"),
        );
        let controls = gpui_ui::h_flex()
            .id("title-window-controls")
            .flex_none()
            .h_full()
            .items_center()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(minimize)
            .child(maximize)
            .child(close);

        gpui_ui::adaptive_title_bar(tokens, metrics)
            .relative()
            .w_full()
            .child(drag_region())
            .child(
                gpui_ui::h_flex()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top_0()
                    .bottom_0()
                    .px(px(metrics.spacing.md))
                    .justify_between()
                    .child(left)
                    .child(center)
                    .child(controls),
            )
    }

    fn render_ribbon(
        &mut self,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        scale: FontScale,
        _viewport_w: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let shared = self.entity(cx);
        let mut tabs_row = gpui_ui::h_flex()
            .relative()
            .w_full()
            .h(px(metrics.controls.ribbon_tabs_height()))
            .items_end()
            .gap(px(metrics.spacing.xxs))
            .px(px(metrics.spacing.lg))
            .bg_aero(tokens.chrome)
            .border_b_1()
            .border_color(rgba(tokens.border));

        for tab in RibbonTab::ALL {
            let label = ui::i18n::t(tab.label_key()).to_owned();
            let active = self.chrome.active_ribbon == tab;
            let padding = metrics.controls.ribbon_tab_padding();
            let hover_bg = rgba(tokens.hover);
            let mut element = gpui_ui::h_flex()
                .id(tab.id())
                .flex_none()
                .h(px(metrics.controls.ribbon_tab_height()))
                .px(px(padding.left))
                .rounded(px(tokens.radii.sm))
                .border_1()
                .border_color(rgba(if active {
                    tokens.border
                } else {
                    tokens.chrome
                }))
                .bg_aero(if active { tokens.surface } else { tokens.chrome })
                .text_aero(if active {
                    tokens.accent_ink
                } else {
                    tokens.ink_muted
                })
                .font_sans()
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_size(px(metrics.typography.px(TextRole::Body)))
                .whitespace_nowrap()
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg))
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    if event.click_count() == 2 {
                        this.chrome.toggle_ribbon();
                        this.persist_settings(cx);
                        cx.notify();
                    } else {
                        this.run_command(ShellCommand::SelectRibbon(tab), window, cx);
                    }
                }))
                .child(div().min_w_0().truncate().child(label.clone()));
            element = with_tooltip(element, label.into());
            tabs_row = tabs_row.child(element);
        }

        let count = self.workspace.tabs().len().to_string();
        let tabs_count = ui::i18n::t_with("Workbench.TabsCount", &[("count", count.as_str())])
            .into_owned();
        let open_tabs = with_tooltip(
            styled_button(
                "ribbon-open-tabs",
                tabs_count.into(),
                self.open_menu == Some(OpenMenu::OpenTabs),
                tokens,
                metrics,
            )
            .on_click(command_click(
                shared.clone(),
                ShellCommand::ToggleMenu(OpenMenu::OpenTabs),
            )),
            ui::i18n::t("Common.OpenTabs").into(),
        );
        let style = with_tooltip(
            styled_button(
                "ribbon-style",
                ui::i18n::t("Workbench.Style").into(),
                self.open_menu == Some(OpenMenu::Style),
                tokens,
                metrics,
            )
            .on_click(command_click(
                shared.clone(),
                ShellCommand::ToggleMenu(OpenMenu::Style),
            )),
            ui::i18n::t("Workbench.WorkbenchStyle").into(),
        );
        let help = with_tooltip(
            icon_button("ribbon-help", "?", tokens, metrics).on_click(command_click(
                shared.clone(),
                ShellCommand::About,
            )),
            ui::i18n::t("Menu.Application.About").into(),
        );
        let collapsed = self.chrome.ribbon_collapsed;
        let collapse = with_tooltip(
            icon_button(
                "ribbon-collapse",
                if collapsed { "▾" } else { "▴" },
                tokens,
                metrics,
            )
            .on_click(command_click(shared.clone(), ShellCommand::ToggleRibbon)),
            ui::i18n::t(if collapsed {
                "Workbench.ExpandRibbonShortcut"
            } else {
                "Workbench.CollapseRibbonShortcut"
            })
            .into(),
        );

        tabs_row = tabs_row
            .child(div().flex_1().min_w_0())
            .child(open_tabs)
            .child(style)
            .child(help)
            .child(collapse);

        let group_body_height = metrics.controls.ribbon_small_height() * 3.0
            + metrics.spacing.xxs * 2.0;
        let group_height = group_body_height
            + metrics.spacing.xs
            + metrics.line_height(TextRole::Label)
            + metrics.spacing.xs;
        let panel_height = group_height + metrics.spacing.sm * 2.0;

        let mut ribbon = gpui_ui::v_flex()
            .relative()
            .flex_none()
            .w_full()
            .bg_aero(tokens.surface)
            .border_b_1()
            .border_color(rgba(tokens.border))
            .child(tabs_row);

        if !collapsed {
            let mut panel = gpui_ui::h_flex()
                .w_full()
                .min_h(px(panel_height))
                .py(px(metrics.spacing.sm))
                .px(px(metrics.spacing.xl))
                .gap(px(metrics.spacing.xs))
                .items_start()
                .overflow_hidden()
                .bg_aero(tokens.surface);
            let mut item_index = 0usize;
            for group in ribbon_groups(self.chrome.active_ribbon) {
                let mut body = gpui_ui::h_flex()
                    .h(px(group_body_height))
                    .items_center()
                    .gap(px(metrics.spacing.sm));
                for item in group.items.iter() {
                    let label = ui::i18n::t(item.label_key).to_owned();
                    let factor = metrics.typography.scale.factor();
                    let min_width = 74.0 * factor;
                    let max_width = 108.0 * factor;
                    let icon_size = 30.0 * factor;
                    let hover_bg = rgba(tokens.hover);
                    let hover_border = rgba(tokens.border);
                    let button = gpui_ui::v_flex()
                        .id(("ribbon-item", item_index))
                        .flex_none()
                        .min_w(px(min_width))
                        .max_w(px(max_width))
                        .h(px(group_body_height))
                        .items_center()
                        .justify_start()
                        .gap(px(4.0 * factor))
                        .pt(px(4.0 * factor))
                        .pb(px(3.0 * factor))
                        .px(px(5.0 * factor))
                        .rounded(px(tokens.radii.sm))
                        .border_1()
                        .border_color(gpui::rgba(0x0000_0000))
                        .cursor_pointer()
                        .hover(move |style| style.bg(hover_bg).border_color(hover_border))
                        .on_click(command_click(
                            shared.clone(),
                            ShellCommand::Ribbon(item.command),
                        ))
                        .child(super::ribbon_icons::render_ribbon_icon(
                            item.label_key,
                            icon_size,
                            tokens,
                        ))
                        .child(
                            div()
                                .w_full()
                                .max_w(px(100.0 * factor))
                                .text_center()
                                .font_sans()
                                .text_size(px(metrics.typography.px(TextRole::Compact)))
                                .text_aero(tokens.ink)
                                .child(label.clone()),
                        );
                    item_index += 1;
                    body = body.child(with_tooltip(button, label.into()));
                }
                let group_label = text_el(
                    ui::i18n::t(group.label_key),
                    TextRole::Label,
                    scale,
                    tokens.ink_subtle,
                )
                .truncate();
                panel = panel.child(
                    gpui_ui::v_flex()
                        .flex_none()
                        .h(px(group_height))
                        .gap(px(metrics.spacing.xs))
                        .px(px(metrics.spacing.xxl))
                        .border_r_1()
                        .border_color(rgba(tokens.border_subtle))
                        .child(body)
                        .child(gpui_ui::h_flex().justify_center().child(group_label)),
                );
            }
            ribbon = ribbon.child(panel);
        }

        ribbon
    }

    fn render_tab_bar(
        &mut self,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        scale: FontScale,
        cx: &mut Context<Self>,
    ) -> Div {
        let shared = self.entity(cx);
        let tabs: Vec<(String, String, bool, bool)> = self
            .workspace
            .tabs()
            .iter()
            .map(|tab| {
                (
                    tab.value.clone(),
                    tab.name.clone(),
                    Some(tab.value.as_str()) == self.workspace.active_tab_id(),
                    self.workspace.is_dirty(&tab.value),
                )
            })
            .collect();
        let bar_height = metrics.controls.tab_height() + metrics.spacing.xs;
        let mut strip = gpui_ui::h_flex()
            .h_full()
            .min_w_0()
            .flex_1()
            .overflow_hidden()
            .gap(px(metrics.spacing.xxs));
        for (index, (id, name, active, dirty)) in tabs.into_iter().enumerate() {
            let padding = metrics.controls.tab_padding();
            let hover_bg = rgba(tokens.hover);
            let close_id = id.clone();
            let select_id = id.clone();
            let select_entity = shared.clone();
            let close_entity = shared.clone();
            let mut tooltip_text = name.clone();
            if dirty {
                tooltip_text = format!("{} - {}", name, ui::i18n::t("Tab.UnsavedChanges"));
            }
            let close_tip = ui::i18n::t_with("Common.CloseTab", &[("name", name.as_str())]).into_owned();
            let middle_id = id.clone();
            let middle_entity = shared.clone();
            let rename_id = id.clone();
            let rename_name = name.clone();
            let dbl_entity = shared.clone();
            let tab_el = gpui_ui::h_flex()
                .id(("workspace-tab", index))
                .flex_none()
                .h(px(metrics.controls.tab_height()))
                .px(px(padding.left))
                .gap(px(metrics.controls.tab_icon_gap()))
                .max_w(px(metrics.typography.rem_px(14.0)))
                .min_w_0()
                .rounded(px(tokens.radii.sm))
                .border_1()
                .border_color(rgba(if active {
                    tokens.accent_border
                } else {
                    tokens.chrome
                }))
                .bg_aero(if active {
                    tokens.surface
                } else {
                    tokens.chrome
                })
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg))
                .on_click(move |event, window, cx| {
                    let select_id = select_id.clone();
                    let rename_id = rename_id.clone();
                    let rename_name = rename_name.clone();
                    if event.click_count() >= 2 {
                        dbl_entity.update(cx, |this, cx| {
                            this.renaming_tab_id = Some(rename_id);
                            this.tab_rename_draft = rename_name;
                            this.command_palette_open = true;
                            this.command_palette_input.update(cx, |input, cx| input.set_value(this.tab_rename_draft.clone(), window, cx));
                            cx.notify();
                        });
                    } else {
                        select_entity.update(cx, |this, cx| {
                            this.run_command(ShellCommand::SelectTab(select_id), window, cx)
                        });
                    }
                })
                .on_mouse_down(MouseButton::Middle, move |_, window, cx| {
                    let middle_id = middle_id.clone();
                    middle_entity.update(cx, |this, cx| {
                        this.run_command(ShellCommand::CloseTab(middle_id), window, cx);
                    });
                })
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_sans()
                        .text_size(px(metrics.typography.px(TextRole::Tab)))
                        .text_aero(if active {
                            tokens.ink
                        } else {
                            tokens.ink_muted
                        })
                        .child(name.clone()),
                )
                .when(dirty, |row| {
                    row.child(
                        div()
                            .size(px(metrics.spacing.xs))
                            .flex_none()
                            .rounded_full()
                            .bg_aero(tokens.accent),
                    )
                })
                .child(
                    with_tooltip(
                        gpui_ui::h_flex()
                            .id(("workspace-tab-close", index))
                            .flex_none()
                            .size(px(metrics.controls.tab_height() * 0.72))
                            .items_center()
                            .justify_center()
                            .rounded(px(tokens.radii.xs))
                            .cursor_pointer()
                            .hover(move |style| style.bg(rgba(tokens.danger_soft)))
                            .on_click(move |_, window, cx| {
                                cx.stop_propagation();
                                close_entity.update(cx, |this, cx| {
                                    this.run_command(
                                        ShellCommand::CloseTab(close_id.clone()),
                                        window,
                                        cx,
                                    )
                                });
                            })
                            .child(
                                text_el("×", TextRole::Body, scale, tokens.ink)
                                    .font_weight(FontWeight::MEDIUM),
                            ),
                        close_tip.into(),
                    ),
                );
            strip = strip.child(with_tooltip(tab_el, tooltip_text.into()));
        }

        let new_analysis = with_tooltip(
            styled_button(
                "workspace-new-analysis",
                ui::i18n::t("Workbench.NewAnalysisTab").into(),
                false,
                tokens,
                metrics,
            )
            .on_click(command_click(shared.clone(), ShellCommand::NewAnalysis)),
            ui::i18n::t("Workbench.NewAnalysis").into(),
        );
        let reopen = with_tooltip(
            styled_button(
                "workspace-reopen",
                ui::i18n::t("Common.Restore").into(),
                false,
                tokens,
                metrics,
            )
            .on_click(command_click(shared.clone(), ShellCommand::ReopenTab)),
            ui::i18n::t("Common.Restore").into(),
        );

        gpui_ui::h_flex()
            .relative()
            .flex_none()
            .w_full()
            .h(px(bar_height))
            .items_center()
            .gap(px(metrics.spacing.xs))
            .px(px(metrics.spacing.lg))
            .bg_aero(tokens.chrome)
            .border_b_1()
            .border_color(rgba(tokens.border))
            .child(strip)
            .child(new_analysis)
            .child(reopen)
    }

    fn render_workspace(
        &mut self,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        scale: FontScale,
        viewport_w: f32,
        viewport_h: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut area = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden();

        let board = if let Some(tab) = self.workspace.active_tab().cloned() {
            if tab.kind.has_dock_layout() {
                let mode = LayoutMode::for_viewport(viewport_w, self.fullscreen_board_mode);
                let mut visible = std::collections::BTreeSet::new();
                visible.insert(crate::layout::PaneId::Left);
                visible.insert(crate::layout::PaneId::TopRight);
                visible.insert(crate::layout::PaneId::BottomRight);
                if self.chrome.pane_clocks {
                    visible.insert(crate::layout::PaneId::Clocks);
                }
                if self.chrome.pane_material {
                    visible.insert(crate::layout::PaneId::Material);
                }
                if self.chrome.pane_eval_chart {
                    visible.insert(crate::layout::PaneId::EvalChart);
                }
                if self.chrome.pane_analysis_board {
                    visible.insert(crate::layout::PaneId::AnalysisBoard);
                }
                if self.chrome.pane_game_setup_notation {
                    visible.insert(crate::layout::PaneId::ExplainMoves);
                    visible.insert(crate::layout::PaneId::PositionSetup);
                }
                // Moves/controls and eval bars follow their own toggles.
                visible.insert(crate::layout::PaneId::EvalBarWhite);
                visible.insert(crate::layout::PaneId::EvalBarBlack);
                let node = self
                    .layouts
                    .node_for(mode)
                    .clone()
                    .filter_views(&visible)
                    .unwrap_or_else(|| self.layouts.node_for(mode).clone());
                let mut index = 0usize;
                gpui_ui::h_flex()
                    .size_full()
                    .min_h_0()
                    .w_full()
                    .child(hosts::render_mosaic(
                        &node,
                        mode,
                        &[],
                        &mut index,
                        &self.board_model,
                        &self.board_view,
                        tokens,
                        metrics,
                        scale,
                        cx,
                    ))
            } else {
                hosts::render_tab_screen(Some(&tab), tokens, metrics, scale)
            }
        } else {
            hosts::render_tab_screen(None, tokens, metrics, scale)
        };
        area = area.child(gpui_ui::v_flex().size_full().min_h_0().w_full().child(board));

        if !self.navigation.is_board_route() && !self.fullscreen_board_mode {
            area = area.child(self.render_page_pane(
                tokens, metrics, scale, viewport_w, viewport_h, cx,
            ));
        }
        area
    }

    fn render_page_pane(
        &mut self,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        scale: FontScale,
        viewport_w: f32,
        viewport_h: f32,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let route = self.navigation.route.clone();
        let title = ui::i18n::t(page_title_key(&route)).to_owned();
        let shared = self.entity(cx);

        if self.chrome.page_minimized {
            let restore_label = ui::i18n::t_with(
                "Workbench.RestorePage",
                &[("name", title.as_str())],
            )
            .into_owned();
            return div()
                .id("page-minimized")
                .absolute()
                .right(px(metrics.spacing.page))
                .bottom(px(metrics.spacing.page))
                .occlude()
                .flex()
                .rounded(px(tokens.radii.md))
                .border_aero(tokens.border)
                .bg_aero(tokens.surface)
                .overflow_hidden()
                .child(
                    styled_button(
                        "page-restore",
                        restore_label.into(),
                        false,
                        tokens,
                        metrics,
                    )
                    .on_click(command_click(shared.clone(), ShellCommand::PageRestore)),
                )
                .child(
                    icon_button("page-minimized-close", "×", tokens, metrics)
                        .on_click(command_click(shared.clone(), ShellCommand::PageClose)),
                );
        }

        let mut nav = gpui_ui::h_flex()
            .min_w_0()
            .flex_1()
            .overflow_hidden()
            .gap(px(metrics.spacing.xxs));
        for page in PAGE_TABS {
            let active = page_tab_active(&route, page.path);
            let label = ui::i18n::t(page.label_key).to_owned();
            let padding = metrics.controls.compact_button_padding();
            let hover_bg = rgba(tokens.hover);
            let button = gpui_ui::h_flex()
                .id(page.path)
                .flex_none()
                .h(px(metrics.controls.page_nav_button_height()))
                .px(px(padding.left))
                .rounded(px(tokens.radii.sm))
                .border_1()
                .border_color(rgba(if active {
                    tokens.accent_border
                } else {
                    tokens.chrome
                }))
                .bg_aero(if active {
                    tokens.accent_soft
                } else {
                    tokens.chrome
                })
                .text_aero(if active {
                    tokens.accent_ink
                } else {
                    tokens.ink_muted
                })
                .font_sans()
                .text_size(px(metrics.typography.px(TextRole::Label)))
                .whitespace_nowrap()
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg))
                .on_click(command_click(
                    shared.clone(),
                    ShellCommand::Navigate(page.path),
                ))
                .child(label.clone());
            nav = nav.child(with_tooltip(button, label.into()));
        }

        let maximize_tip = if self.chrome.page_maximized {
            ui::i18n::t("Workbench.RestoreSize")
        } else {
            ui::i18n::t("Workbench.MaximizeWindow")
        };
        let close_hover = gpui::rgba(0xe811_23ff);
        let ctrl_hover = rgba(tokens.hover);
        let ctrl_border = rgba(tokens.border_subtle);
        let ctrl_w = px(30.0 * metrics.typography.scale.factor());
        let ctrl_h = px(26.0 * metrics.typography.scale.factor());
        let controls = gpui_ui::h_flex()
            .flex_none()
            .items_center()
            .gap(px(metrics.spacing.xxs))
            .child(with_tooltip(
                gpui_ui::h_flex()
                    .id("page-minimize")
                    .flex_none()
                    .w(ctrl_w)
                    .h(ctrl_h)
                    .items_center()
                    .justify_center()
                    .rounded(px(tokens.radii.sm))
                    .border_1()
                    .border_color(ctrl_border)
                    .text_aero(tokens.ink)
                    .cursor_pointer()
                    .hover(move |s| s.bg(ctrl_hover))
                    .on_click(command_click(shared.clone(), ShellCommand::PageMinimize))
                    .child(
                        div()
                            .font_sans()
                            .text_size(px(metrics.typography.px(TextRole::Body)))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("—"),
                    ),
                ui::i18n::t("Workbench.MinimizeWindow").into(),
            ))
            .child(with_tooltip(
                gpui_ui::h_flex()
                    .id("page-maximize")
                    .flex_none()
                    .w(ctrl_w)
                    .h(ctrl_h)
                    .items_center()
                    .justify_center()
                    .rounded(px(tokens.radii.sm))
                    .border_1()
                    .border_color(ctrl_border)
                    .text_aero(tokens.ink)
                    .cursor_pointer()
                    .hover(move |s| s.bg(ctrl_hover))
                    .on_click(command_click(shared.clone(), ShellCommand::PageMaximize))
                    .child(
                        div()
                            .font_sans()
                            .text_size(px(metrics.typography.px(TextRole::Body)))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(if self.chrome.page_maximized {
                                "❐"
                            } else {
                                "□"
                            }),
                    ),
                maximize_tip.into(),
            ))
            .child(with_tooltip(
                gpui_ui::h_flex()
                    .id("page-close")
                    .flex_none()
                    .w(ctrl_w)
                    .h(ctrl_h)
                    .items_center()
                    .justify_center()
                    .rounded(px(tokens.radii.sm))
                    .border_1()
                    .border_color(ctrl_border)
                    .text_aero(tokens.ink)
                    .cursor_pointer()
                    .hover(move |s| s.bg(close_hover).border_color(close_hover).text_color(gpui::rgba(0xffff_ffff)))
                    .on_click(command_click(shared.clone(), ShellCommand::PageClose))
                    .child(
                        div()
                            .font_sans()
                            .text_size(px(metrics.typography.px(TextRole::Subhead)))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("×"),
                    ),
                ui::i18n::t("Workbench.CloseWindow").into(),
            ));

        let header = gpui_ui::h_flex()
            .flex_none()
            .w_full()
            .h(px(metrics.controls.page_header_height()))
            .px(px(metrics.spacing.md))
            .gap(px(metrics.spacing.sm))
            .bg_aero(tokens.chrome)
            .border_b_1()
            .border_color(rgba(tokens.border))
            .child(nav)
            .child(controls);

        let body = if matches!(&route, Route::Settings) {
            self.render_settings_body(tokens, metrics, scale, cx)
        } else {
            let resolved = self.settings.resolved_paths();
            let settings_file = resolved.settings_file();
            let engines_file = resolved.engines_file();
            let active_database = self.session.active_database_title();
            let engines_loaded = self
                .engine_bridge
                .model()
                .engines()
                .iter()
                .filter(|entry| entry.loaded)
                .count();
            hosts::render_page_body(
                &route,
                tokens,
                metrics,
                scale,
                &hosts::PageContext {
                    splits: &self.splits,
                    active_database: active_database.as_deref(),
                    engines_loaded,
                    databases_dir: &resolved.databases_dir,
                    engines_file: &engines_file,
                    document_dir: &resolved.document_dir,
                    settings_file: &settings_file,
                    settings: self.settings.settings(),
                    settings_search: None,
                },
                cx,
            )
        };
        let pane = gpui_ui::v_flex()
            .id("page-pane")
            .relative()
            .occlude()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg_aero(tokens.surface_subtle)
            .border_aero(tokens.border)
            .rounded(px(if self.chrome.page_maximized {
                tokens.radii.md
            } else {
                tokens.radii.lg
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .w_full()
                    .h_full()
                    .overflow_hidden()
                    .child(body),
            );

        let (margin_x, margin_y) = if self.chrome.page_maximized {
            (8.0 * metrics.typography.scale.factor(), 8.0 * metrics.typography.scale.factor())
        } else if viewport_w <= 900.0 {
            (6.0 * metrics.typography.scale.factor(), 6.0 * metrics.typography.scale.factor())
        } else {
            (24.0 * metrics.typography.scale.factor(), 20.0 * metrics.typography.scale.factor())
        };
        let max_width = 1080.0 * metrics.typography.scale.factor();
        let max_height = 740.0 * metrics.typography.scale.factor();
        let width = (viewport_w - margin_x * 2.0).max(0.0).min(max_width);
        let height = (viewport_h - margin_y * 2.0).max(0.0).min(max_height);

        let pane_container = if self.chrome.page_maximized || viewport_w <= 900.0 {
            gpui_ui::v_flex()
                .absolute()
                .inset_0()
                .px(px(margin_x))
                .py(px(margin_y))
                .child(pane.flex_1().w_full())
        } else {
            gpui_ui::v_flex()
                .absolute()
                .inset_0()
                .items_center()
                .justify_center()
                .px(px(margin_x))
                .py(px(margin_y))
                .child(pane.w(px(width)).h(px(height)).max_w_full().max_h_full())
        };

        div()
            .id("page-layer")
            .absolute()
            .inset_0()
            .child(
                div()
                    .id("page-backdrop")
                    .absolute()
                    .inset_0()
                    .bg_aero(tokens.ink.with_alpha(0.36))
                    .on_click(command_click(shared.clone(), ShellCommand::PageClose)),
            )
            .child(pane_container)
    }

    fn render_home_body(
        &mut self,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        scale: FontScale,
        cx: &mut Context<Self>,
    ) -> Div {
        let shared = self.entity(cx);
        let mut panel = gpui_ui::adaptive_panel(tokens, metrics)
            .flex()
            .flex_col()
            .w_full()
            .h_full()
            .min_h_0()
            .p(px(metrics.spacing.xl))
            .gap(px(metrics.spacing.md))
            .child(text_el(ui::i18n::t("Home.Title"), TextRole::Heading, scale, tokens.ink).font_weight(FontWeight::BOLD))
            .child(text_el(ui::i18n::t("Home.Subtitle"), TextRole::Body, scale, tokens.ink_muted));

        let actions = gpui_ui::h_flex()
            .gap(px(metrics.spacing.sm))
            .child(styled_button("home-new-analysis", ui::i18n::t("Menu.File.NewAnalysis").into(), true, tokens, metrics).on_click(command_click(shared.clone(), ShellCommand::NewAnalysis)))
            .child(styled_button("home-open-file", ui::i18n::t("Menu.File.OpenFile").into(), false, tokens, metrics).on_click(command_click(shared.clone(), ShellCommand::FileAction("open"))))
            .child(styled_button("home-new-game", ui::i18n::t("Workbench.NewGame").into(), false, tokens, metrics).on_click(command_click(shared.clone(), ShellCommand::NewGame)));
        panel = panel.child(actions);

        let due_total: u32 = self.recent_files.iter().map(|f| f.due_positions).sum();
        panel = panel.child(value_row(tokens, metrics, ui::i18n::t("Home.DuePositions"), due_total.to_string(), scale));
        panel = panel.child(text_el(ui::i18n::t("Home.RecentFiles"), TextRole::Subhead, scale, tokens.ink).font_weight(FontWeight::SEMIBOLD));
        if self.recent_files.is_empty() {
            panel = panel.child(text_el(ui::i18n::t("Common.NoResults"), TextRole::Body, scale, tokens.ink_muted));
        } else {
            for (idx, file) in self.recent_files.clone().iter().take(12).enumerate() {
                let path = file.path.clone();
                let name = file.name.clone();
                let due = file.due_positions;
                let due_label = if due > 0 { format!("{}: {due}", ui::i18n::t("Home.DuePositions")) } else { ui::i18n::t("Common.None").to_owned() };
                let row = gpui_ui::h_flex()
                    .id(("recent-file", idx))
                    .w_full()
                    .justify_between()
                    .gap(px(metrics.spacing.sm))
                    .px(px(metrics.spacing.sm))
                    .py(px(metrics.spacing.xs))
                    .rounded(px(tokens.radii.sm))
                    .hover(move |s| s.bg(rgba(tokens.hover)))
                    .cursor_pointer()
                    .on_click(command_click(shared.clone(), ShellCommand::OpenRecentFile(path.clone())))
                    .child(gpui_ui::v_flex().min_w_0().flex_1().child(text_el(name, TextRole::Body, scale, tokens.ink).truncate()).child(text_el(path.clone(), TextRole::Caption, scale, tokens.ink_subtle).truncate()))
                    .child(text_el(due_label, TextRole::Caption, scale, if due > 0 { tokens.warning } else { tokens.ink_muted }));
                panel = panel.child(row);
            }
        }
        panel
    }

    fn render_settings_body(
        &mut self,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        scale: FontScale,
        cx: &mut Context<Self>,
    ) -> Div {
        let query = self
            .settings_search
            .read(cx)
            .value()
            .trim()
            .to_ascii_lowercase();
        let shared = self.entity(cx);
        let nav_width = metrics.typography.rem_px(14.0);
        let mut nav = gpui_ui::v_flex()
            .w(px(nav_width))
            .flex_none()
            .min_h_0()
            .gap(px(metrics.spacing.xxs))
            .p(px(metrics.spacing.md))
            .rounded(px(tokens.radii.md))
            .bg_aero(tokens.surface)
            .border_aero(tokens.border)
            .child(
                text_el(
                    ui::i18n::t("SideBar.Settings"),
                    TextRole::Label,
                    scale,
                    tokens.ink,
                )
                .font_weight(FontWeight::SEMIBOLD)
                .truncate(),
            );
        for (index, category) in SettingsCategory::ALL.into_iter().enumerate() {
            let active = self.settings_category == category;
            let padding = metrics.controls.tab_padding();
            let hover_bg = rgba(tokens.hover);
            let label = ui::i18n::t(category.label_key()).to_owned();
            nav = nav.child(with_tooltip(
                gpui_ui::h_flex()
                    .id(("settings-category", index))
                    .h(px(metrics.controls.tab_height()))
                    .px(px(padding.left))
                    .rounded(px(tokens.radii.sm))
                    .border_1()
                    .border_color(rgba(if active {
                        tokens.accent_border
                    } else {
                        tokens.surface
                    }))
                    .bg_aero(if active {
                        tokens.accent_soft
                    } else {
                        tokens.surface
                    })
                    .text_aero(if active {
                        tokens.accent_ink
                    } else {
                        tokens.ink_muted
                    })
                    .font_sans()
                    .text_size(px(metrics.typography.px(TextRole::Label)))
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover_bg))
                    .on_click(command_click(
                        shared.clone(),
                        ShellCommand::SetSettingsCategory(category),
                    ))
                    .child(div().min_w_0().truncate().child(label.clone())),
                label.into(),
            ));
        }
        nav = nav.child(
            div().flex_1(),
        ).child(
            text_el(
                format!(
                    "{} {}",
                    ui::i18n::t("Common.Version"),
                    env!("CARGO_PKG_VERSION")
                ),
                TextRole::Caption,
                scale,
                tokens.ink_subtle,
            )
            .truncate(),
        );

        let mut content = gpui_ui::adaptive_panel(tokens, metrics)
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .p(px(metrics.spacing.xl))
            .gap(px(metrics.spacing.md));
        content = content.child(
            gpui_ui::adaptive_input_frame(tokens, metrics)
                .h(px(metrics.controls.input_height()))
                .child(
                    Input::new(&self.settings_search)
                        .appearance(false)
                        .text_size(px(metrics.typography.px(TextRole::Body))),
                ),
        );

        if query.is_empty() {
            let section = match self.settings_category {
                SettingsCategory::Board => {
                    self.render_generic_settings_section(SettingsCategory::Board, None, tokens, metrics, scale, &shared)
                }
                SettingsCategory::Inputs => {
                    self.render_generic_settings_section(SettingsCategory::Inputs, None, tokens, metrics, scale, &shared)
                }
                SettingsCategory::Appearance => {
                    self.render_appearance_section(None, tokens, metrics, scale, &shared)
                }
                SettingsCategory::Sound => {
                    self.render_generic_settings_section(SettingsCategory::Sound, None, tokens, metrics, scale, &shared)
                }
                SettingsCategory::Engines => {
                    self.render_generic_settings_section(SettingsCategory::Engines, None, tokens, metrics, scale, &shared)
                }
                SettingsCategory::Kibitzers => {
                    self.render_generic_settings_section(SettingsCategory::Kibitzers, None, tokens, metrics, scale, &shared)
                }
                SettingsCategory::Keybinds => {
                    self.render_keybinds_section(None, tokens, metrics, scale, &shared)
                }
                SettingsCategory::Directories => {
                    self.render_directories_section(None, tokens, metrics, scale, &shared)
                }
                SettingsCategory::Repertoire => {
                    self.render_generic_settings_section(SettingsCategory::Repertoire, None, tokens, metrics, scale, &shared)
                }
                SettingsCategory::Training => {
                    self.render_generic_settings_section(SettingsCategory::Training, None, tokens, metrics, scale, &shared)
                }
            };
            content = content.child(section.unwrap_or_else(|| {
                empty_settings_state("Common.NoResults", tokens, metrics, scale)
            }));
        } else {
            let mut found = false;
            for section in [
                self.render_generic_settings_section(SettingsCategory::Board, Some(&query), tokens, metrics, scale, &shared),
                self.render_generic_settings_section(SettingsCategory::Inputs, Some(&query), tokens, metrics, scale, &shared),
                self.render_appearance_section(Some(&query), tokens, metrics, scale, &shared),
                self.render_generic_settings_section(SettingsCategory::Sound, Some(&query), tokens, metrics, scale, &shared),
                self.render_generic_settings_section(SettingsCategory::Engines, Some(&query), tokens, metrics, scale, &shared),
                self.render_generic_settings_section(SettingsCategory::Kibitzers, Some(&query), tokens, metrics, scale, &shared),
                self.render_keybinds_section(Some(&query), tokens, metrics, scale, &shared),
                self.render_directories_section(Some(&query), tokens, metrics, scale, &shared),
                self.render_generic_settings_section(SettingsCategory::Repertoire, Some(&query), tokens, metrics, scale, &shared),
                self.render_generic_settings_section(SettingsCategory::Training, Some(&query), tokens, metrics, scale, &shared),
            ]
            .into_iter()
            .flatten()
            {
                found = true;
                content = content.child(section);
            }
            if !found {
                content = content.child(empty_settings_state(
                    "Common.NoResults",
                    tokens,
                    metrics,
                    scale,
                ));
            }
        }

        gpui_ui::h_flex()
            .w_full()
            .h_full()
            .min_h_0()
            .gap(px(metrics.spacing.sm))
            .child(nav)
            .child(content)
    }

    fn render_generic_settings_section(
        &self,
        category: SettingsCategory,
        filter: Option<&str>,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        scale: FontScale,
        entity: &Entity<ShellView>,
    ) -> Option<Div> {
        let query = filter.unwrap_or("").trim().to_ascii_lowercase();
        let toggles: &[(&'static str, &'static str, &'static str, bool)] = match category {
            SettingsCategory::Board => &[
                ("piece-dest", "Settings.PieceDest", "Settings.PieceDest.Desc", true),
                ("move-highlight", "Settings.MoveHighlight", "Settings.MoveHighlight.Desc", true),
                ("arrows", "Settings.Arrows", "Settings.Arrows.Desc", true),
                ("variation-arrows", "Settings.VariationArrows", "Settings.VariationArrows.Desc", true),
                ("snap-arrows", "Settings.SnapArrows", "Settings.SnapArrows.Desc", true),
                ("consecutive-arrows", "Settings.ConsecutiveArrows", "Settings.ConsecutiveArrows.Desc", false),
                ("erase-drawables", "Settings.EraseDrawablesOnClick", "Settings.EraseDrawablesOnClick.Desc", true),
                ("auto-save", "Settings.AutoSave", "Settings.AutoSave.Desc", false),
                ("preview-board", "Settings.PreviewBoard", "Settings.PreviewBoard.Desc", true),
                ("flip-board-after-move", "Settings.FlipBoardAfterMove", "Settings.FlipBoardAfterMove.Desc", false),
                ("is-3d", "Workbench.Board3D", "Settings.Board.Desc", false),
            ],
            SettingsCategory::Inputs => &[
                ("text-input", "Settings.Inputs", "Settings.Inputs.Desc", false),
                ("spell-check", "Settings.Inputs", "Settings.Inputs.Desc", false),
            ],
            SettingsCategory::Sound => &[
                ("sound-enabled", "Settings.Sound", "Settings.Sound.Collection.Desc", true),
            ],
            SettingsCategory::Repertoire => &[
                ("practice-auto-difficulty", "Settings.Repertoire.AutoDifficulty", "Settings.Repertoire.AutoDifficulty.Desc", true),
            ],
            _ => &[],
        };

        let mut rows: Vec<Div> = Vec::new();
        for (idx, &(setting_key, label_key, desc_key, default)) in toggles.iter().enumerate() {
            let label = ui::i18n::t(label_key).to_owned();
            let desc = ui::i18n::t(desc_key).to_owned();
            if !query.is_empty()
                && !label.to_ascii_lowercase().contains(&query)
                && !desc.to_ascii_lowercase().contains(&query)
                && !setting_key.contains(&query)
            {
                continue;
            }
            let enabled = self.settings.settings().get_bool(setting_key).unwrap_or(default);
            let btn_label = ui::i18n::t(if enabled { "Common.On" } else { "Common.Off" });
            let control = styled_button(
                ("setting-toggle", idx + (category as usize) * 64),
                btn_label.into(),
                enabled,
                tokens,
                metrics,
            )
            .on_click(command_click(
                entity.clone(),
                ShellCommand::ToggleSettingBool(setting_key, default),
            ));
            rows.push(
                gpui_ui::h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .gap(px(metrics.spacing.md))
                    .py(px(metrics.spacing.xs))
                    .child(
                        gpui_ui::v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.0))
                            .child(text_el(label, TextRole::Body, scale, tokens.ink).truncate())
                            .child(text_el(desc, TextRole::Caption, scale, tokens.ink_muted).truncate()),
                    )
                    .child(control),
            );
        }

        // Extra action/info rows for categories backed by dedicated pages or stored values.
        let extra_rows: Vec<(&'static str, String, Option<(&'static str, ShellCommand)>)> = match category {
            SettingsCategory::Board => vec![
                (
                    "Settings.MoveNotation",
                    self.settings.settings().get_string("move-notation").unwrap_or_else(|| "san".to_owned()),
                    None,
                ),
                (
                    "Settings.MoveMethod",
                    self.settings.settings().get_string("move-method").unwrap_or_else(|| "both".to_owned()),
                    None,
                ),
                (
                    "Settings.PieceAnimation",
                    self.settings.settings().get_string("piece-animation").unwrap_or_else(|| "medium".to_owned()),
                    None,
                ),
                (
                    "Settings.Coordinates",
                    self.settings.settings().get_string("coordinates").unwrap_or_else(|| "inside".to_owned()),
                    None,
                ),
                (
                    "Settings.MaterialDisplay",
                    self.settings.settings().get_string("material-display").unwrap_or_else(|| "diff".to_owned()),
                    None,
                ),
                (
                    "Settings.DefaultPanelTab",
                    self.settings.settings().get_string("default-panel-tab").unwrap_or_else(|| "analysis".to_owned()),
                    None,
                ),
            ],
            SettingsCategory::Sound => vec![
                (
                    "Settings.Sound.Collection",
                    self.settings.settings().get_string("sound-collection").unwrap_or_else(|| "standard".to_owned()),
                    None,
                ),
            ],
            SettingsCategory::Engines => vec![(
                "SideBar.Engines",
                ui::i18n::t("SideBar.Engines").to_owned(),
                Some(("SideBar.Engines", ShellCommand::Navigate("/engines"))),
            )],
            SettingsCategory::Kibitzers => vec![(
                "Kibitzers.Title",
                ui::i18n::t("Settings.Kibitzers.Desc").to_owned(),
                Some(("Kibitzers.Title", ShellCommand::OpenNamedModal("kibitzers"))),
            )],
            SettingsCategory::Training => vec![(
                "Settings.TrainingResources",
                ui::i18n::t("Settings.Training.Desc").to_owned(),
                Some(("Workbench.OpeningTraining", ShellCommand::OpenNamedModal("opening-training"))),
            )],
            _ => vec![],
        };

        for (idx, (label_key, value, action)) in extra_rows.into_iter().enumerate() {
            let label = ui::i18n::t(label_key).to_owned();
            if !query.is_empty()
                && !label.to_ascii_lowercase().contains(&query)
                && !value.to_ascii_lowercase().contains(&query)
            {
                continue;
            }
            if let Some((btn_key, cmd)) = action {
                let control = styled_button(
                    ("setting-nav", idx + (category as usize) * 64),
                    ui::i18n::t(btn_key).into(),
                    false,
                    tokens,
                    metrics,
                )
                .on_click(command_click(entity.clone(), cmd));
                rows.push(
                    gpui_ui::h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .gap(px(metrics.spacing.md))
                        .py(px(metrics.spacing.xs))
                        .child(
                            gpui_ui::v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(2.0))
                                .child(text_el(label, TextRole::Body, scale, tokens.ink).truncate())
                                .child(text_el(value, TextRole::Caption, scale, tokens.ink_muted).truncate()),
                        )
                        .child(control),
                );
            } else {
                rows.push(value_row(tokens, metrics, label, value, scale));
            }
        }

        if rows.is_empty() && !query.is_empty() {
            return None;
        }
        let mut section = entry_card(tokens, metrics)
            .child(
                text_el(
                    ui::i18n::t(category.label_key()),
                    TextRole::Subhead,
                    scale,
                    tokens.ink,
                )
                .font_weight(FontWeight::SEMIBOLD),
            )
            .child(text_el(
                ui::i18n::t(category.description_key()),
                TextRole::Caption,
                scale,
                tokens.ink_muted,
            ));
        for row in rows {
            section = section.child(row);
        }
        Some(section)
    }

    fn render_appearance_section(
        &self,
        filter: Option<&str>,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        scale: FontScale,
        entity: &Entity<ShellView>,
    ) -> Option<Div> {
        let matches = |query: &str, texts: &[&str]| -> bool {
            query.is_empty()
                || texts
                    .iter()
                    .any(|text| text.to_ascii_lowercase().contains(query))
        };
        let query = filter.unwrap_or("");
        let theme_title = ui::i18n::t("Settings.Appearance.Theme");
        let theme_desc = ui::i18n::t("Settings.Appearance.Theme.Desc");
        let font_title = ui::i18n::t("Settings.Appearance.FontSize");
        let font_desc = ui::i18n::t("Settings.Appearance.FontSize.Desc");
        let language_title = ui::i18n::t("Settings.Appearance.Language");
        let language_desc = ui::i18n::t("Settings.Appearance.Language.Desc");
        let titlebar_title = ui::i18n::t("Settings.Appearance.TitleBar");
        let titlebar_desc = ui::i18n::t("Settings.Appearance.TitleBar.Desc");

        let mut rows = Vec::new();
        if matches(query, &[theme_title, theme_desc]) {
            let control = gpui_ui::h_flex()
                .gap(px(metrics.spacing.xs))
                .child(
                    styled_button(
                        "theme-light",
                        ui::i18n::t("Settings.Appearance.Theme.Light").into(),
                        self.theme.scheme == ColorScheme::Light,
                        tokens,
                        metrics,
                    )
                    .on_click(command_click(
                        entity.clone(),
                        ShellCommand::SetTheme(ColorScheme::Light),
                    )),
                )
                .child(
                    styled_button(
                        "theme-dark",
                        ui::i18n::t("Settings.Appearance.Theme.Dark").into(),
                        self.theme.scheme == ColorScheme::Dark,
                        tokens,
                        metrics,
                    )
                    .on_click(command_click(
                        entity.clone(),
                        ShellCommand::SetTheme(ColorScheme::Dark),
                    )),
                );
            rows.push(settings_row(
                theme_title, theme_desc, control, tokens, metrics, scale,
            ));
        }
        if matches(query, &[font_title, font_desc]) {
            let control = gpui_ui::h_flex()
                .gap(px(metrics.spacing.xs))
                .child(with_tooltip(
                    icon_button("font-decrease", "−", tokens, metrics)
                        .on_click(command_click(entity.clone(), ShellCommand::AdjustFont(-5))),
                    ui::i18n::t("Settings.Appearance.FontSize").into(),
                ))
                .child(
                    text_el(
                        format!("{}%", self.font_scale.percent()),
                        TextRole::Label,
                        scale,
                        tokens.ink,
                    )
                    .font_weight(FontWeight::SEMIBOLD),
                )
                .child(with_tooltip(
                    icon_button("font-increase", "+", tokens, metrics)
                        .on_click(command_click(entity.clone(), ShellCommand::AdjustFont(5))),
                    ui::i18n::t("Settings.Appearance.FontSize").into(),
                ))
                .child(
                    styled_button(
                        "font-reset",
                        ui::i18n::t("Common.Reset").into(),
                        false,
                        tokens,
                        metrics,
                    )
                    .on_click(command_click(entity.clone(), ShellCommand::RestoreFontSize)),
                );
            rows.push(settings_row(
                font_title, font_desc, control, tokens, metrics, scale,
            ));
        }
        if matches(query, &[language_title, language_desc]) {
            let current = ui::i18n::current_locale();
            let mut grid = gpui_ui::h_flex()
                .flex_wrap()
                .gap(px(metrics.spacing.xs))
                .w_full();
            for locale in ui::i18n::Locale::ALL {
                let code = locale.code();
                let name = locale_display_name(code);
                let active = locale == current;
                grid = grid.child(
                    styled_button(
                        code,
                        name.into(),
                        active,
                        tokens,
                        metrics,
                    )
                    .on_click(command_click(
                        entity.clone(),
                        ShellCommand::SetLocale(code.to_owned()),
                    )),
                );
            }
            rows.push(settings_row(
                language_title,
                language_desc,
                grid,
                tokens,
                metrics,
                scale,
            ));
        }
        if matches(query, &[titlebar_title, titlebar_desc]) {
            let control = gpui_ui::h_flex()
                .gap(px(metrics.spacing.xs))
                .child(
                    styled_button(
                        "titlebar-native",
                        ui::i18n::t("Settings.Appearance.TitleBar.Native").into(),
                        self.chrome.native_title_bar,
                        tokens,
                        metrics,
                    )
                    .on_click(command_click(
                        entity.clone(),
                        ShellCommand::SetNativeTitleBar(true),
                    )),
                )
                .child(
                    styled_button(
                        "titlebar-custom",
                        ui::i18n::t("Settings.Appearance.TitleBar.Custom").into(),
                        !self.chrome.native_title_bar,
                        tokens,
                        metrics,
                    )
                    .on_click(command_click(
                        entity.clone(),
                        ShellCommand::SetNativeTitleBar(false),
                    )),
                );
            rows.push(settings_row(
                titlebar_title,
                titlebar_desc,
                control,
                tokens,
                metrics,
                scale,
            ));
        }
        if rows.is_empty() {
            return None;
        }
        let mut section = entry_card(tokens, metrics)
            .child(
                text_el(
                    ui::i18n::t("Settings.Appearance"),
                    TextRole::Subhead,
                    scale,
                    tokens.ink,
                )
                .font_weight(FontWeight::SEMIBOLD),
            )
            .child(
                text_el(
                    ui::i18n::t("Settings.Appearance.Desc"),
                    TextRole::Caption,
                    scale,
                    tokens.ink_muted,
                )
                .truncate(),
            );
        for row in rows {
            section = section.child(row);
        }
        Some(section)
    }

    fn render_keybinds_section(
        &self,
        filter: Option<&str>,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        scale: FontScale,
        entity: &Entity<ShellView>,
    ) -> Option<Div> {
        let query = filter.unwrap_or("");
        let mut rows = Vec::new();
        for (index, action) in KeyAction::ALL.into_iter().enumerate() {
            let label_key = format!("Settings.Keybinds.Actions.{}", action.id());
            let label = ui::i18n::t(&label_key).to_owned();
            let keys = self.keymap.keys(action).to_owned();
            let formatted = shortcut_display(&keys, self.platform);
            if !query.is_empty()
                && !label.to_ascii_lowercase().contains(query)
                && !action.id().to_ascii_lowercase().contains(query)
                && !keys.to_ascii_lowercase().contains(query)
                && !formatted.to_ascii_lowercase().contains(query)
            {
                continue;
            }
            let recording = self.keybind_recording == Some(action);
            let control: gpui::AnyElement = if recording {
                let displayed = match &self.keybind_recorded {
                    Some(combo) => shortcut_display_tokens(combo, self.platform),
                    None => vec![ui::i18n::t("Settings.Keybinds.PressAnyKey").to_owned()],
                };
                gpui_ui::h_flex()
                    .gap(px(metrics.spacing.xs))
                    .child(shortcut_caps(&displayed, tokens, metrics, scale))
                    .child(with_tooltip(
                        icon_button(("keybind-confirm", index), "✓", tokens, metrics)
                            .on_click(command_click(
                                entity.clone(),
                                ShellCommand::ConfirmKeybind,
                            )),
                        ui::i18n::t("Common.Save").into(),
                    ))
                    .child(with_tooltip(
                        icon_button(("keybind-cancel", index), "×", tokens, metrics)
                            .on_click(command_click(
                                entity.clone(),
                                ShellCommand::CancelKeybind,
                            )),
                        ui::i18n::t("Common.Cancel").into(),
                    ))
                    .into_any_element()
            } else {
                let padding = metrics.controls.compact_button_padding();
                let hover_bg = rgba(tokens.hover);
                gpui_ui::h_flex()
                    .id(("keybind-trigger", index))
                    .h(px(metrics.controls.compact_button_height()))
                    .px(px(padding.left))
                    .gap(px(metrics.spacing.xs))
                    .rounded(px(tokens.radii.sm))
                    .border_aero(tokens.border)
                    .bg_aero(tokens.surface)
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover_bg))
                    .on_click(command_click(
                        entity.clone(),
                        ShellCommand::StartKeybindRecording(action),
                    ))
                    .child(shortcut_caps(
                        &shortcut_display_tokens(&keys, self.platform),
                        tokens,
                        metrics,
                        scale,
                    ))
                    .into_any_element()
            };
            rows.push(
                gpui_ui::h_flex()
                    .w_full()
                    .min_w_0()
                    .justify_between()
                    .items_center()
                    .gap(px(metrics.spacing.md))
                    .px(px(metrics.spacing.sm))
                    .py(px(metrics.spacing.xs))
                    .rounded(px(tokens.radii.sm))
                    .child(
                        text_el(label, TextRole::Body, scale, tokens.ink)
                            .min_w_0()
                            .truncate(),
                    )
                    .child(control),
            );
        }
        if rows.is_empty() && !query.is_empty() {
            return None;
        }
        let mut section = entry_card(tokens, metrics)
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .justify_between()
                    .gap(px(metrics.spacing.md))
                    .child(
                        text_el(
                            ui::i18n::t("Settings.Keybinds"),
                            TextRole::Subhead,
                            scale,
                            tokens.ink,
                        )
                        .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        styled_button(
                            "keybinds-reset",
                            ui::i18n::t("Common.Reset").into(),
                            false,
                            tokens,
                            metrics,
                        )
                        .on_click(command_click(entity.clone(), ShellCommand::ResetKeybinds)),
                    ),
            )
            .child(
                text_el(
                    ui::i18n::t("Settings.Keybinds.Desc"),
                    TextRole::Caption,
                    scale,
                    tokens.ink_muted,
                )
                .truncate(),
            );
        if rows.is_empty() {
            section = section.child(empty_settings_state(
                "Common.NoResults",
                tokens,
                metrics,
                scale,
            ));
        }
        for row in rows {
            section = section.child(row);
        }
        Some(section)
    }

    fn render_directories_section(
        &self,
        filter: Option<&str>,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        scale: FontScale,
        entity: &Entity<ShellView>,
    ) -> Option<Div> {
        let query = filter.unwrap_or("");
        let resolved = self.settings.resolved_paths();
        let entries: [(&'static str, String); 6] = [
            (
                "Settings.Directories.Files",
                resolved.document_dir.display().to_string(),
            ),
            (
                "Settings.Directories.Databases",
                resolved.databases_dir.display().to_string(),
            ),
            (
                "Settings.Directories.Engines",
                resolved.engines_dir.display().to_string(),
            ),
            (
                "Settings.Directories.Puzzles",
                resolved.puzzles_dir.display().to_string(),
            ),
            (
                "Workbench.OpeningsBook",
                resolved.openings_dir.display().to_string(),
            ),
            (
                "SideBar.Settings",
                resolved.settings_file().display().to_string(),
            ),
        ];
        let mut rows = Vec::new();
        for (key, value) in entries {
            let name = ui::i18n::t(key).to_owned();
            if !query.is_empty()
                && !name.to_ascii_lowercase().contains(query)
                && !value.to_ascii_lowercase().contains(query)
            {
                continue;
            }
            rows.push(value_row(tokens, metrics, name, value, scale));
        }
        if rows.is_empty() && !query.is_empty() {
            return None;
        }
        let mut section = entry_card(tokens, metrics)
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .justify_between()
                    .gap(px(metrics.spacing.md))
                    .child(
                        text_el(
                            ui::i18n::t("Settings.Directories"),
                            TextRole::Subhead,
                            scale,
                            tokens.ink,
                        )
                        .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        styled_button(
                            "directories-reset",
                            ui::i18n::t("Common.Reset").into(),
                            false,
                            tokens,
                            metrics,
                        )
                        .on_click(command_click(
                            entity.clone(),
                            ShellCommand::ResetDirectoryOverrides,
                        )),
                    ),
            )
            .child(
                text_el(
                    ui::i18n::t("Settings.Directories.Desc"),
                    TextRole::Caption,
                    scale,
                    tokens.ink_muted,
                )
                .truncate(),
            );
        for row in rows {
            section = section.child(row);
        }
        Some(section)
    }

    fn render_status_bar(
        &mut self,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        _scale: FontScale,
        _cx: &mut Context<Self>,
    ) -> Div {
        let status_item = |content: SharedString, brand: bool| {
            gpui_ui::h_flex()
                .h_full()
                .px(px(metrics.spacing.lg))
                .gap(px(metrics.controls.status_icon_gap()))
                .border_r_1()
                .border_color(rgba(tokens.border_subtle))
                .whitespace_nowrap()
                .text_aero(if brand { tokens.ink } else { tokens.ink_muted })
                .font_sans()
                .font_weight(if brand {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_size(px(metrics.typography.px(TextRole::Fine)))
                .child(div().min_w_0().truncate().child(content))
        };

        let mut bar = gpui_ui::h_flex()
            .flex_none()
            .w_full()
            .h(px(metrics.controls.status_bar_height()))
            .items_center()
            .bg_aero(tokens.chrome)
            .border_t_1()
            .border_color(rgba(tokens.border));
        if let Some(action) = self.chrome.last_action.clone() {
            bar = bar.child(status_item(action.into(), false));
        }
        bar = bar.child(div().flex_1().min_w_0());
        bar = bar.child(status_item(
            ui::i18n::t("Workbench.FreeAnalysis").into(),
            false,
        ));
        let loaded = self
            .engine_bridge
            .model()
            .engines()
            .iter()
            .filter(|entry| entry.loaded)
            .count();
        let engines_label: SharedString = if loaded > 0 {
            let count = loaded.to_string();
            ui::i18n::t_with("Workbench.EnginesLoaded", &[("count", count.as_str())])
                .into_owned()
                .into()
        } else {
            ui::i18n::t("Workbench.EnginesIdle").into()
        };
        bar = bar.child(status_item(engines_label, false));
        bar = bar.child(status_item(PRODUCT_NAME.into(), true));
        bar
    }

    fn render_overlays(
        &mut self,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        scale: FontScale,
        custom_title_bar: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let shared = self.entity(cx);
        let mut overlays = div().absolute().top_0().left_0().size_full();

        if let Some(menu) = self.open_menu {
            let title_bar_h = if custom_title_bar {
                metrics.controls.title_bar_height()
            } else {
                0.0
            };
            let ribbon_tabs_h = metrics.controls.ribbon_tabs_height();
            let top = match menu {
                OpenMenu::Main | OpenMenu::Customize => title_bar_h + metrics.spacing.xs,
                OpenMenu::OpenTabs | OpenMenu::Style => {
                    title_bar_h + ribbon_tabs_h + metrics.spacing.xs
                }
            };
            let panel = match menu {
                OpenMenu::Main => self.render_main_menu(tokens, metrics, &shared),
                OpenMenu::OpenTabs => self.render_open_tabs_menu(tokens, metrics, scale, &shared),
                OpenMenu::Customize => {
                    self.render_customize_menu(tokens, metrics, &shared)
                }
                OpenMenu::Style => self.render_style_menu(tokens, metrics, &shared),
            };
            let mut positioned = panel
                .absolute()
                .top(px(top))
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation());
            positioned = match menu {
                OpenMenu::Main => positioned.left(px(metrics.spacing.lg)),
                OpenMenu::Customize => positioned.left(px(metrics.controls.title_bar_height() * 5.2)),
                OpenMenu::OpenTabs => {
                    positioned.right(px(metrics.spacing.lg + 130.0 * metrics.typography.scale.factor()))
                }
                OpenMenu::Style => {
                    positioned.right(px(metrics.spacing.lg + 54.0 * metrics.typography.scale.factor()))
                }
            };
            let dismiss_left = shared.clone();
            let dismiss_right = shared.clone();
            let backdrop = div()
                .id("menu-dismiss-backdrop")
                .absolute()
                .inset_0()
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    dismiss_left.update(cx, |this, cx| {
                        this.open_menu = None;
                        cx.notify();
                    });
                })
                .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                    dismiss_right.update(cx, |this, cx| {
                        this.open_menu = None;
                        cx.notify();
                    });
                });
            overlays = overlays.child(backdrop).child(positioned);
        }

        // Auto-dismiss every toast notification after 5 seconds (matches v0.3.3).
        thread_local! {
            static SCHEDULED_TOASTS: std::cell::RefCell<std::collections::BTreeSet<u64>> =
                const { std::cell::RefCell::new(std::collections::BTreeSet::new()) };
        }
        let active_ids: Vec<u64> = self.chrome.notifications.iter().map(|n| n.id).collect();
        for id in active_ids {
            let needs_timer = SCHEDULED_TOASTS.with(|set| set.borrow_mut().insert(id));
            if needs_timer {
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_secs(5))
                        .await;
                    SCHEDULED_TOASTS.with(|set| {
                        set.borrow_mut().remove(&id);
                    });
                    let _ = this.update(cx, |this, cx| {
                        this.chrome.dismiss_notification(id);
                        cx.notify();
                    });
                })
                .detach();
            }
        }

        if self.command_palette_open {
            overlays = overlays.child(self.render_command_palette(tokens, metrics, scale, &shared));
        }
        overlays = overlays.child(self.render_notifications(tokens, metrics, scale, &shared));

        if let Some(modal) = self.chrome.modal.clone() {
            overlays = overlays.child(self.render_modal(modal, tokens, metrics, scale, &shared));
        }

        overlays
    }

    fn render_main_menu(
        &self,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        entity: &Entity<ShellView>,
    ) -> gpui::Stateful<Div> {
        let width = metrics.typography.rem_px(11.0);
        let padding = metrics.controls.popover_padding();
        let mut panel = gpui_ui::v_flex()
            .id("main-menu")
            .occlude()
            .w(px(width))
            .p(px(padding.top))
            .gap(px(metrics.spacing.xxs))
            .rounded(px(tokens.radii.md))
            .bg_aero(tokens.surface)
            .border_aero(tokens.border)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        panel = panel.child(menu_label("Workbench.ChessMenu", tokens, metrics));
        let hint = |action: KeyAction| -> Option<SharedString> {
            let display = shortcut_display(self.keymap.keys(action), self.platform);
            (!display.is_empty()).then(|| display.into())
        };
        let items: [(&'static str, ShellCommand, Option<SharedString>); 18] = [
            ("Menu.File.NewAnalysis", ShellCommand::NewAnalysis, None),
            ("Menu.File.NewGame", ShellCommand::NewGame, None),
            ("Menu.File.NewWindow", ShellCommand::Ribbon(RibbonCommand::Key(KeyAction::NewWindow)), None),
            (
                "Workbench.OpenPGN",
                ShellCommand::FileAction("open"),
                hint(KeyAction::OpenFile),
            ),
            (
                "Menu.File.SaveGame",
                ShellCommand::FileAction("save"),
                hint(KeyAction::SaveFile),
            ),
            ("Menu.View.Reload", ShellCommand::Ribbon(RibbonCommand::Key(KeyAction::ReloadWindow)), None),
            ("Workbench.ToggleRibbon", ShellCommand::ToggleRibbon, None),
            ("Workbench.StatusBar", ShellCommand::ToggleStatusBar, None),
            ("Workbench.FullScreen", ShellCommand::ToggleFullscreen, None),
            ("Workbench.FlipBoard", ShellCommand::Ribbon(RibbonCommand::Key(KeyAction::SwapOrientation)), hint(KeyAction::SwapOrientation)),
            ("Workbench.CancelMove", ShellCommand::Ribbon(RibbonCommand::Key(KeyAction::PreviousMove)), hint(KeyAction::PreviousMove)),
            ("Workbench.EngineLogs", ShellCommand::OpenNamedModal("engine-logs"), None),
            ("Menu.File.PrintGame", ShellCommand::OpenNamedModal("print-game"), None),
            ("Menu.File.PrintDiagram", ShellCommand::OpenNamedModal("print-diagram"), None),
            ("Workbench.OptionsSettings", ShellCommand::Navigate("/settings"), None),
            ("Menu.Help.CheckUpdate", ShellCommand::OpenNamedModal("check-update"), None),
            ("Menu.Application.About", ShellCommand::About, None),
            ("Menu.File.Exit", ShellCommand::RequestQuit, None),
        ];
        for (index, (key, command, shortcut)) in items.into_iter().enumerate() {
            if index == 5 || index == 12 || index == 14 || index == 16 {
                panel = panel.child(menu_separator(tokens, metrics));
            }
            panel = panel.child(menu_item(
                ("main-menu-item", index),
                ui::i18n::t(key).into(),
                shortcut,
                command,
                entity.clone(),
                tokens,
                metrics,
            ));
        }
        panel
    }

    fn render_open_tabs_menu(
        &self,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        scale: FontScale,
        entity: &Entity<ShellView>,
    ) -> gpui::Stateful<Div> {
        let width = metrics.typography.rem_px(13.0);
        let padding = metrics.controls.popover_padding();
        let count = self.workspace.tabs().len().to_string();
        let label = ui::i18n::t_with("Workbench.OpenTabsCount", &[("count", count.as_str())])
            .into_owned();
        let mut panel = gpui_ui::v_flex()
            .id("open-tabs-menu")
            .occlude()
            .w(px(width))
            .p(px(padding.top))
            .gap(px(metrics.spacing.xxs))
            .rounded(px(tokens.radii.md))
            .bg_aero(tokens.surface)
            .border_aero(tokens.border)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(menu_label("Common.OpenTabs", tokens, metrics))
            .child(
                gpui_ui::h_flex()
                    .h(px(metrics.controls.menu_label_height()))
                    .px(px(metrics.controls.menu_label_padding().left))
                    .text_aero(tokens.ink_muted)
                    .font_sans()
                    .text_size(px(metrics.typography.px(TextRole::Caption)))
                    .truncate()
                    .child(label),
            );
        for (index, tab) in self.workspace.tabs().iter().enumerate() {
            let active = Some(tab.value.as_str()) == self.workspace.active_tab_id();
            let marker = if active { "● " } else { "" };
            panel = panel.child(menu_item(
                ("open-tab-row", index),
                format!("{marker}{}", tab.name).into(),
                None,
                ShellCommand::SelectTab(tab.value.clone()),
                entity.clone(),
                tokens,
                metrics,
            ));
        }
        panel = panel
            .child(menu_separator(tokens, metrics))
            .child(menu_item(
                "open-tabs-close-active",
                ui::i18n::t("Workbench.CloseActiveTab").into(),
                None,
                ShellCommand::CloseTab(
                    self.workspace.active_tab_id().unwrap_or_default().to_owned(),
                ),
                entity.clone(),
                tokens,
                metrics,
            ))
            .child(menu_item(
                "open-tabs-close-others",
                ui::i18n::t("Workbench.CloseOtherTabs").into(),
                None,
                ShellCommand::CloseOtherTabs,
                entity.clone(),
                tokens,
                metrics,
            ))
            .child(menu_item(
                "open-tabs-new-analysis",
                ui::i18n::t("Workbench.NewAnalysisTab").into(),
                None,
                ShellCommand::NewAnalysis,
                entity.clone(),
                tokens,
                metrics,
            ))
            .child(menu_item(
                "open-tabs-new-game",
                ui::i18n::t("Workbench.NewGameTab").into(),
                None,
                ShellCommand::NewGame,
                entity.clone(),
                tokens,
                metrics,
            ));
        let _ = scale;
        panel
    }

    fn render_customize_menu(
        &self,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        entity: &Entity<ShellView>,
    ) -> gpui::Stateful<Div> {
        let width = metrics.typography.rem_px(11.0);
        let padding = metrics.controls.popover_padding();
        let mut panel = gpui_ui::v_flex()
            .id("customize-menu")
            .occlude()
            .w(px(width))
            .p(px(padding.top))
            .gap(px(metrics.spacing.xxs))
            .rounded(px(tokens.radii.md))
            .bg_aero(tokens.surface)
            .border_aero(tokens.border)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(menu_label("Workbench.CustomizeToolbar", tokens, metrics));
        let items: [(&'static str, ShellCommand); 2] = [
            ("Workbench.MinimizeRibbon", ShellCommand::ToggleRibbon),
            ("Workbench.ShowStatusBar", ShellCommand::ToggleStatusBar),
        ];
        for (index, (key, command)) in items.into_iter().enumerate() {
            let checked = match &command {
                ShellCommand::ToggleRibbon => !self.chrome.ribbon_collapsed,
                ShellCommand::ToggleStatusBar => self.chrome.show_status_bar,
                _ => false,
            };
            let label = format!("{} {}", if checked { "✓" } else { "  " }, ui::i18n::t(key));
            panel = panel.child(menu_item(
                ("customize-item", index),
                label.into(),
                None,
                command,
                entity.clone(),
                tokens,
                metrics,
            ));
        }
        panel
    }

    fn render_style_menu(
        &self,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        entity: &Entity<ShellView>,
    ) -> gpui::Stateful<Div> {
        let width = metrics.typography.rem_px(9.5);
        let padding = metrics.controls.popover_padding();
        let mut panel = gpui_ui::v_flex()
            .id("style-menu")
            .occlude()
            .w(px(width))
            .p(px(padding.top))
            .gap(px(metrics.spacing.xxs))
            .rounded(px(tokens.radii.md))
            .bg_aero(tokens.surface)
            .border_aero(tokens.border)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(menu_label("Workbench.WorkbenchStyle", tokens, metrics));
        let light_checked = self.theme.scheme == ColorScheme::Light;
        let items: [(&'static str, ShellCommand, bool); 4] = [
            (
                "Workbench.LightTheme",
                ShellCommand::SetTheme(ColorScheme::Light),
                light_checked,
            ),
            (
                "Workbench.DarkTheme",
                ShellCommand::SetTheme(ColorScheme::Dark),
                !light_checked,
            ),
            (
                "Workbench.ShowRibbon",
                ShellCommand::ToggleRibbon,
                !self.chrome.ribbon_collapsed,
            ),
            (
                "Workbench.StatusBar",
                ShellCommand::ToggleStatusBar,
                self.chrome.show_status_bar,
            ),
        ];
        for (index, (key, command, checked)) in items.into_iter().enumerate() {
            if index == 2 {
                panel = panel.child(menu_separator(tokens, metrics));
            }
            let label = format!("{} {}", if checked { "✓" } else { "  " }, ui::i18n::t(key));
            panel = panel.child(menu_item(
                ("style-item", index),
                label.into(),
                None,
                command,
                entity.clone(),
                tokens,
                metrics,
            ));
        }
        panel
    }

    fn render_command_palette(
        &self,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        scale: FontScale,
        entity: &Entity<ShellView>,
    ) -> Div {
        let title = if self.renaming_tab_id.is_some() {
            ui::i18n::t("Tabs.Rename")
        } else {
            ui::i18n::t("CommandPalette.Search")
        };
        let panel = gpui_ui::v_flex()
            .id("command-palette")
            .occlude()
            .w(px(metrics.typography.rem_px(28.0)))
            .max_w_full()
            .p(px(metrics.spacing.md))
            .gap(px(metrics.spacing.sm))
            .rounded(px(tokens.radii.lg))
            .bg_aero(tokens.surface)
            .border_aero(tokens.border)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(text_el(title, TextRole::Subhead, scale, tokens.ink).font_weight(FontWeight::SEMIBOLD))
            .child(
                gpui_ui::adaptive_input_frame(tokens, metrics)
                    .h(px(metrics.controls.input_height()))
                    .child(Input::new(&self.command_palette_input).appearance(false).text_size(px(metrics.typography.px(TextRole::Body)))),
            )
            .child(text_el(ui::i18n::t("CommandPalette.EnterToRun"), TextRole::Caption, scale, tokens.ink_muted));
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_start()
            .justify_center()
            .pt(px(metrics.spacing.page))
            .bg_aero(tokens.ink.with_alpha(0.20))
            .on_mouse_down(MouseButton::Left, command_click_mouse(entity.clone(), ShellCommand::ModalClose))
            .child(panel)
    }

    fn render_notifications(
        &self,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        scale: FontScale,
        entity: &Entity<ShellView>,
    ) -> Div {
        let bottom = if self.chrome.show_status_bar {
            metrics.controls.status_bar_height() + metrics.spacing.lg
        } else {
            metrics.spacing.lg
        };
        let mut column = gpui_ui::v_flex()
            .absolute()
            .right(px(metrics.spacing.page))
            .bottom(px(bottom))
            .gap(px(metrics.spacing.sm))
            .w(px(320.0 * metrics.typography.scale.factor()));
        let notifications: Vec<ShellNotification> =
            self.chrome.notifications.iter().cloned().collect();
        let hover_bg = rgba(tokens.hover);
        for notification in notifications.into_iter().take(MAX_NOTIFICATIONS) {
            let accent = match notification.kind {
                NotificationKind::Info => tokens.accent,
                NotificationKind::Warning => tokens.warning,
                NotificationKind::Error => tokens.danger,
                NotificationKind::Success => tokens.success,
            };
            let dismiss = gpui_ui::h_flex()
                .id(("notification-dismiss", notification.id as usize))
                .flex_none()
                .w(px(22.0 * metrics.typography.scale.factor()))
                .h(px(22.0 * metrics.typography.scale.factor()))
                .items_center()
                .justify_center()
                .rounded(px(tokens.radii.sm))
                .text_aero(tokens.ink_muted)
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .on_click(command_click(
                    entity.clone(),
                    ShellCommand::DismissNotification(notification.id),
                ))
                .child(
                    div()
                        .font_sans()
                        .text_size(px(metrics.typography.px(TextRole::Body)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("×"),
                );
            column = column.child(
                gpui_ui::h_flex()
                    .id(("notification", notification.id as usize))
                    .occlude()
                    .w_full()
                    .items_stretch()
                    .gap(px(12.0 * metrics.typography.scale.factor()))
                    .py(px(10.0 * metrics.typography.scale.factor()))
                    .pl(px(8.0 * metrics.typography.scale.factor()))
                    .pr(px(10.0 * metrics.typography.scale.factor()))
                    .rounded(px(tokens.radii.md))
                    .bg_aero(tokens.surface)
                    .border_1()
                    .border_color(rgba(tokens.border))
                    .child(
                        div()
                            .flex_none()
                            .w(px(5.0 * metrics.typography.scale.factor()))
                            .rounded(px(tokens.radii.sm))
                            .bg_aero(accent),
                    )
                    .child(
                        gpui_ui::v_flex()
                            .flex_1()
                            .min_w_0()
                            .justify_center()
                            .gap(px(2.0 * metrics.typography.scale.factor()))
                            .child(
                                text_el(
                                    ui::i18n::t(notification.title_key),
                                    TextRole::Label,
                                    scale,
                                    tokens.ink,
                                )
                                .font_weight(FontWeight::SEMIBOLD)
                                .truncate(),
                            )
                            .child(
                                text_el(
                                    notification.message,
                                    TextRole::Caption,
                                    scale,
                                    tokens.ink_muted,
                                )
                                .truncate(),
                            ),
                    )
                    .child(
                        gpui_ui::v_flex()
                            .flex_none()
                            .justify_center()
                            .child(dismiss),
                    ),
            );
        }
        column
    }

    fn render_modal(
        &self,
        modal: ShellModal,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        scale: FontScale,
        entity: &Entity<ShellView>,
    ) -> gpui::Stateful<Div> {
        let padding = metrics.controls.dialog_padding();
        let header_padding = metrics.controls.dialog_header_padding();
        let width = match &modal {
            ShellModal::Named { id, .. }
                if matches!(
                    *id,
                    "explain-moves"
                        | "deep-analysis"
                        | "analyze-dataset"
                        | "opening-training"
                        | "endgame-library"
                        | "assisted-calculation"
                        | "game-info"
                ) =>
            {
                metrics.typography.rem_px(46.0)
            }
            _ => metrics.typography.rem_px(27.0),
        };
        let (title_key, body, buttons): (
            &'static str,
            Div,
            Vec<(&'static str, ShellCommand)>,
        ) = match modal {
            ShellModal::About => {
                let body = gpui_ui::v_flex()
                    .gap(px(metrics.spacing.sm))
                    .child(text_el(
                        ui::i18n::t("About.Tagline"),
                        TextRole::Body,
                        scale,
                        tokens.ink_muted,
                    ))
                    .child(text_el(
                        ui::i18n::t("About.License"),
                        TextRole::Body,
                        scale,
                        tokens.ink_muted,
                    ))
                    .child(text_el(
                        format!("{} {}", ui::i18n::t("Common.Version"), env!("CARGO_PKG_VERSION")),
                        TextRole::Caption,
                        scale,
                        tokens.ink_subtle,
                    ));
                (
                    "Menu.Application.About",
                    body,
                    vec![("Common.Close", ShellCommand::ModalClose)],
                )
            }
            ShellModal::QuitConfirm {
                dirty_tabs,
                running_reports,
            } => {
                let noop_modal_cb: super::screens::modals::CoreModalActionCallback =
                    std::sync::Arc::new(|_| {});
                let body = super::screens::modals::render_quit_confirm_body(
                    dirty_tabs,
                    running_reports,
                    tokens,
                    metrics,
                    scale,
                    noop_modal_cb,
                );
                (
                    "Menu.Application.Quit",
                    body,
                    vec![
                        ("Common.Cancel", ShellCommand::ModalClose),
                        ("Quit.QuitWithoutSaving", ShellCommand::ForceQuit),
                    ],
                )
            }
            ShellModal::CloseTabConfirm { tab_id, tab_name } => {
                let report_in_progress = self.workspace.report_in_progress(&tab_id);
                let msg_key = if report_in_progress {
                    "Reports.InProgress"
                } else {
                    "Tab.UnsavedChangesMessage"
                };
                let body = gpui_ui::v_flex()
                    .gap(px(metrics.spacing.sm))
                    .child(text_el(tab_name, TextRole::Body, scale, tokens.ink))
                    .child(text_el(ui::i18n::t(msg_key), TextRole::Body, scale, tokens.ink_muted));
                let mut buttons = vec![
                    ("Common.Cancel", ShellCommand::ModalClose),
                    ("Tab.CloseWithoutSaving", ShellCommand::ForceCloseTab(tab_id.clone())),
                ];
                if !report_in_progress {
                    buttons.insert(1, ("Tabs.SaveAndClose", ShellCommand::SaveAndCloseTab(tab_id.clone())));
                }
                (
                    "Tab.UnsavedChanges",
                    body,
                    buttons,
                )
            }
            ShellModal::Named { id, title_key } => {
                let modal_id = id;
                let simple_modal_frame = |title: &'static str, body: &'static str| {
                    gpui_ui::v_flex()
                        .gap(px(metrics.spacing.sm))
                        .child(text_el(ui::i18n::t(title), TextRole::Subhead, scale, tokens.ink))
                        .child(text_el(ui::i18n::t(body), TextRole::Body, scale, tokens.ink_muted))
                };
                let modal_cb: std::sync::Arc<dyn Fn(super::screens::modals::CoreModalAction) + 'static> =
                    std::sync::Arc::new(move |action| {
                        match action {
                            super::screens::modals::CoreModalAction::Close => push_training_action(BoardDockAction::Panel(BoardPanelAction::CloseContextMenu)),
                            super::screens::modals::CoreModalAction::NewTabOpenPuzzles => push_training_action(BoardDockAction::TrainingHub(TrainingHubAction::OpenMode(super::screens::training::TrainingModeId::Puzzles))),
                            super::screens::modals::CoreModalAction::NewTabOpenPathTo2000 => push_training_action(BoardDockAction::TrainingHub(TrainingHubAction::OpenMode(super::screens::training::TrainingModeId::PathTo2000))),
                            super::screens::modals::CoreModalAction::NewTabOpenAnalysis => push_training_action(BoardDockAction::Panel(BoardPanelAction::AnalyzePosition)),
                            super::screens::modals::CoreModalAction::NewTabOpenPlay => push_training_action(BoardDockAction::TrainingHub(TrainingHubAction::OpenMode(super::screens::training::TrainingModeId::PlayElo))),
                            super::screens::modals::CoreModalAction::NewTabOpenImport => push_training_action(BoardDockAction::Panel(BoardPanelAction::PastePgn)),
                            super::screens::modals::CoreModalAction::ImportSubmit => push_training_action(BoardDockAction::Panel(BoardPanelAction::PastePgn)),
                            _ => {}
                        }
                    });
                let body = match modal_id {
                    "explain-moves" => {
                        let engines = vec![super::screens::analysis_panel::EngineInstanceState::new(
                            "default-engine",
                            ui::i18n::t("Workbench.Analysis").to_owned(),
                        )];
                        let explain = super::screens::analysis_panel::ExplainMovesState::default();
                        super::screens::analysis_panel::render_explain_moves_panel(
                            &explain,
                            &engines,
                            tokens,
                            metrics,
                            scale,
                            |_, _, _| {},
                        )
                    }
                    "deep-analysis" => {
                        let state = super::screens::modals::DeepAnalysisModalState::default();
                        super::screens::modals::render_deep_analysis_modal(&state, tokens, metrics, scale, modal_cb.clone())
                    }
                    "analyze-dataset" => {
                        let data = self.build_aux_window_data();
                        super::screens::aux_windows::render_aux_window_with_data(
                            &super::AuxWindowKind::DatasetAnalysis,
                            ui::i18n::t("DatasetAnalysis.Title"),
                            &data,
                            tokens,
                            metrics,
                            scale,
                        )
                    }
                    "game-info" => {
                        let mut draft = super::screens::modals::GameInfoDraft::default();
                        draft.result = self.board_model.result_from_outcome().unwrap_or_else(|| "*".to_owned());
                        super::screens::modals::render_game_info_modal(&draft, tokens, metrics, scale, modal_cb.clone())
                    }
                    "opening-training" | "endgame-library" | "assisted-calculation" | "training-hub" => {
                        let mode = match modal_id {
                            "endgame-library" => super::screens::training::TrainingModeId::EndgameLibrary,
                            "assisted-calculation" => super::screens::training::TrainingModeId::AssistedCalculation,
                            _ => super::screens::training::TrainingModeId::OpeningTraining,
                        };
                        if self.training.active_mode != Some(mode) {
                            // render using a temporary mode view; actual open happens via hub actions
                        }
                        let state = self.training.mode_state.clone().unwrap_or_else(|| TrainingModeState::default_for(mode));
                        super::screens::training_modes::render_training_mode(
                            &state,
                            std::rc::Rc::new(|action| push_training_action(BoardDockAction::TrainingMode(action))),
                            tokens,
                            metrics,
                            scale,
                        )
                    }
                    "check-update" => {
                        let status_text = match &self.updater_ui.status {
                            super::tools_bridge::UpdaterUiStatus::Idle => ui::i18n::t("Update.UpToDate").to_owned(),
                            super::tools_bridge::UpdaterUiStatus::Checking => ui::i18n::t("Common.Loading").to_owned(),
                            super::tools_bridge::UpdaterUiStatus::Available { version, notes } => {
                                if notes.is_empty() {
                                    format!("{}: {version}", ui::i18n::t("Update.Available"))
                                } else {
                                    format!("{}: {version} — {notes}", ui::i18n::t("Update.Available"))
                                }
                            }
                            super::tools_bridge::UpdaterUiStatus::UpToDate => ui::i18n::t("Update.UpToDate").to_owned(),
                            super::tools_bridge::UpdaterUiStatus::Managed { channel } => {
                                format!("{}: {channel}", ui::i18n::t("Update.Channel"))
                            }
                            super::tools_bridge::UpdaterUiStatus::Downloading { percent } => {
                                format!("{} ({percent}%)", ui::i18n::t("Common.Loading"))
                            }
                            super::tools_bridge::UpdaterUiStatus::Installing => ui::i18n::t("Common.Loading").to_owned(),
                            super::tools_bridge::UpdaterUiStatus::Error(err) => {
                                format!("{}: {err}", ui::i18n::t("Update.Failed"))
                            }
                        };
                        let channel = if self.updater_ui.channel.is_empty() {
                            "-".to_owned()
                        } else {
                            self.updater_ui.channel.clone()
                        };
                        gpui_ui::v_flex()
                            .gap(px(metrics.spacing.sm))
                            .child(text_el(status_text, TextRole::Body, scale, tokens.ink))
                            .child(text_el(format!("{}: {channel}", ui::i18n::t("Update.Channel")), TextRole::Caption, scale, tokens.ink_muted))
                    }
                    "tablebase" => {
                        gpui_ui::v_flex()
                            .gap(px(metrics.spacing.sm))
                            .child(text_el(ui::i18n::t("Workbench.Tablebase"), TextRole::Body, scale, tokens.ink))
                            .child(text_el(if self.tablebase.available { ui::i18n::t("Common.Ready") } else { ui::i18n::t("Common.NotAvailable") }, TextRole::Caption, scale, tokens.ink_muted))
                            .child(text_el(format!("{}: {}", ui::i18n::t("Common.Status"), self.tablebase.status), TextRole::Caption, scale, tokens.ink_muted))
                    }
                    "vision-model" => {
                        gpui_ui::v_flex()
                            .gap(px(metrics.spacing.sm))
                            .child(text_el(ui::i18n::t("Workbench.Vision"), TextRole::Body, scale, tokens.ink))
                            .child(text_el(if self.vision_ui.model_available { ui::i18n::t("Common.Ready") } else { ui::i18n::t("Common.NotAvailable") }, TextRole::Caption, scale, tokens.ink_muted))
                            .child(text_el(format!("{}: {}", ui::i18n::t("Common.Status"), self.vision_ui.status), TextRole::Caption, scale, tokens.ink_muted))
                    }
                    "simulation" => {
                        gpui_ui::v_flex()
                            .gap(px(metrics.spacing.sm))
                            .child(text_el(ui::i18n::t("Workbench.Simulation"), TextRole::Body, scale, tokens.ink))
                            .child(text_el(self.simulation_ui.status.clone(), TextRole::Caption, scale, tokens.ink_muted))
                    }
                    "engine-match" => simple_modal_frame("Workbench.EngineMatch", "Workbench.EngineMatch"),
                    "tournament" => simple_modal_frame("Workbench.Tournament", "Workbench.Tournament"),
                    "epd-suite" => simple_modal_frame("Workbench.EPDTestSuite", "Workbench.EPDTestSuite"),
                    "openings-book" => simple_modal_frame("Workbench.OpeningsBook", "Workbench.OpeningsBook"),
                    "coach-hint" | "coach-suggestion" => simple_modal_frame(if modal_id == "coach-hint" { "Workbench.Hint" } else { "Workbench.Suggestion" }, "Workbench.Coach"),
                    "piece-sets" | "board-presets" | "surface-presets" => {
                        let key = if modal_id == "piece-sets" { "Workbench.PieceSets2D" } else if modal_id == "board-presets" { "Workbench.BoardColorPresets" } else { "Workbench.SurfacePresets3D" };
                        simple_modal_frame(key, key)
                    }
                    "kibitzers" => {
                        // Real screen state via accounts/engines not fully owned here; show real panel shell.
                        gpui_ui::v_flex().gap(px(metrics.spacing.sm))
                            .child(text_el(ui::i18n::t("Kibitzers.Title"), TextRole::Body, scale, tokens.ink))
                            .child(text_el(ui::i18n::t("Settings.Kibitzers.Desc"), TextRole::Caption, scale, tokens.ink_muted))
                    }
                    "print-game" | "print-diagram" | "print-evaluation" | "print-scoresheet" => {
                        let key = match modal_id {
                            "print-diagram" => "Menu.File.PrintDiagram",
                            "print-evaluation" => "Menu.File.PrintEvaluation",
                            "print-scoresheet" => "Menu.File.PrintScoresheet",
                            _ => "Menu.File.PrintGame",
                        };
                        gpui_ui::v_flex().gap(px(metrics.spacing.sm))
                            .child(text_el(ui::i18n::t(key), TextRole::Body, scale, tokens.ink))
                            .child(text_el(self.board_model.current_fen(), TextRole::Caption, scale, tokens.ink_muted))
                    }
                    "engine-logs" => {
                        gpui_ui::v_flex().gap(px(metrics.spacing.sm))
                            .child(text_el(ui::i18n::t("Workbench.EngineLogs"), TextRole::Body, scale, tokens.ink))
                            .child(text_el(self.chrome.last_action.clone().unwrap_or_else(|| ui::i18n::t("Common.None").to_owned()), TextRole::Caption, scale, tokens.ink_muted))
                    }
                    _ => {
                        let detail = ui::i18n::t(title_key).to_owned();
                        gpui_ui::v_flex()
                            .gap(px(metrics.spacing.sm))
                            .child(text_el(detail, TextRole::Body, scale, tokens.ink))
                            .child(text_el(ui::i18n::t("Common.Details"), TextRole::Caption, scale, tokens.ink_muted))
                    }
                };
                (
                    title_key,
                    body,
                    vec![("Common.Close", ShellCommand::ModalClose)],
                )
            }
        };
        let mut footer = gpui_ui::h_flex().justify_end().gap(px(metrics.spacing.sm));
        for (index, (key, command)) in buttons.into_iter().enumerate() {
            footer = footer.child(
                styled_button(
                    ("modal-button", index),
                    ui::i18n::t(key).into(),
                    false,
                    tokens,
                    metrics,
                )
                .on_click(command_click(entity.clone(), command)),
            );
        }
        let panel = gpui_ui::v_flex()
            .id("shell-modal-panel")
            .occlude()
            .w(px(width))
            .max_w_full()
            .max_h_full()
            .overflow_y_scroll()
            .rounded(px(tokens.radii.lg))
            .bg_aero(tokens.surface)
            .border_aero(tokens.border)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                gpui_ui::h_flex()
                    .flex_none()
                    .h(px(metrics.controls.dialog_header_height()))
                    .px(px(header_padding.left))
                    .justify_between()
                    .border_b_1()
                    .border_color(rgba(tokens.border_subtle))
                    .child(
                        text_el(
                            ui::i18n::t(title_key),
                            TextRole::ModalTitle,
                            scale,
                            tokens.ink,
                        )
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate(),
                    )
                    .child(
                        icon_button("modal-close", "×", tokens, metrics).on_click(
                            command_click(entity.clone(), ShellCommand::ModalClose),
                        ),
                    ),
            )
            .child(
                gpui_ui::v_flex()
                    .flex_1()
                    .min_h_0()
                    .p(px(padding.top))
                    .gap(px(metrics.spacing.md))
                    .child(body)
                    .child(footer),
            );

        div()
            .id("shell-modal")
            .key_context("Dialog")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .p(px(metrics.spacing.page))
            .bg_aero(tokens.ink.with_alpha(0.45))
            .on_mouse_down(
                MouseButton::Left,
                command_click_mouse(entity.clone(), ShellCommand::ModalClose),
            )
            .child(panel)
    }

    fn entity(&self, cx: &mut Context<Self>) -> Entity<Self> {
        cx.entity()
    }
}

fn command_click_mouse(
    entity: Entity<ShellView>,
    command: ShellCommand,
) -> impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static {
    move |_, window, cx| {
        let command = command.clone();
        entity.update(cx, |this, cx| {
            this.run_command(command, window, cx);
        });
    }
}

thread_local! {
    static TRAINING_UI_ACTIONS: std::cell::RefCell<Vec<BoardDockAction>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn push_training_action(action: BoardDockAction) {
    TRAINING_UI_ACTIONS.with(|q| q.borrow_mut().push(action));
}

fn drain_training_actions() -> Vec<BoardDockAction> {
    TRAINING_UI_ACTIONS.with(|q| std::mem::take(&mut *q.borrow_mut()))
}

impl Render for ShellView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.poll_engine_events() > 0 {
            cx.notify();
        }
        for action in drain_training_actions() {
            self.handle_board_dock_action(action, cx);
        }
        let tokens = self.theme;
        let scale = self.font_scale;
        let metrics = self.metrics();
        let viewport_w = f32::from(window.viewport_size().width);
        let viewport_h = f32::from(window.viewport_size().height);
        let custom_title_bar = !self.chrome.native_title_bar
            && !matches!(self.platform, PlatformKind::MacOs)
            && !self.fullscreen_board_mode;

        let mut root = gpui_ui::v_flex()
            .id("chess-shell-root")
            .relative()
            .size_full()
            .bg_aero(tokens.canvas)
            .text_aero(tokens.ink)
            .font_sans()
            .track_focus(&self.focus)
            .key_context("ChessShell")
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.on_key_down(event, window, cx)
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if !window.default_prevented() {
                        this.focus.focus(window, cx);
                    }
                }),
            )
            .on_action(cx.listener(|this, _: &ShellNewAnalysis, window, cx| {
                this.run_command(ShellCommand::NewAnalysis, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ShellNewGame, window, cx| {
                this.run_command(ShellCommand::NewGame, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ShellOpenFile, window, cx| {
                this.run_command(ShellCommand::FileAction("open"), window, cx)
            }))
            .on_action(cx.listener(|this, _: &ShellSaveGame, window, cx| {
                this.run_command(ShellCommand::FileAction("save"), window, cx)
            }))
            .on_action(cx.listener(|this, _: &ShellOpenSettings, window, cx| {
                this.run_command(ShellCommand::Navigate("/settings"), window, cx)
            }))
            .on_action(cx.listener(|this, _: &ShellQuit, window, cx| {
                this.run_command(ShellCommand::RequestQuit, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ShellToggleRibbon, window, cx| {
                this.run_command(ShellCommand::ToggleRibbon, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ShellToggleStatusBar, window, cx| {
                this.run_command(ShellCommand::ToggleStatusBar, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ShellToggleFullscreen, window, cx| {
                this.run_command(ShellCommand::ToggleFullscreen, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ShellFlipBoard, window, cx| {
                this.run_command(
                    ShellCommand::Ribbon(RibbonCommand::Key(KeyAction::SwapOrientation)),
                    window,
                    cx,
                )
            }))
            .on_action(cx.listener(|this, _: &ShellPreviousMove, window, cx| {
                this.run_command(
                    ShellCommand::Ribbon(RibbonCommand::Key(KeyAction::PreviousMove)),
                    window,
                    cx,
                )
            }))
            .on_action(cx.listener(|this, _: &ShellCheckUpdates, window, cx| {
                this.run_command(ShellCommand::OpenNamedModal("check-update"), window, cx)
            }))
            .on_action(cx.listener(|this, _: &ShellAbout, window, cx| {
                this.run_command(ShellCommand::About, window, cx)
            }))
            .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, _window, cx| {
                for path in paths.paths() {
                    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
                    if ext == "pgn" {
                        this.load_pgn_into_new_analysis_tab(path, cx);
                    }
                }
            }));

        if custom_title_bar {
            root = root.child(self.render_title_bar(&tokens, &metrics, scale, window, cx));
        }
        if !self.fullscreen_board_mode {
            root = root.child(self.render_ribbon(&tokens, &metrics, scale, viewport_w, cx));
            root = root.child(self.render_tab_bar(&tokens, &metrics, scale, cx));
        }
        root = root.child(self.render_workspace(
            &tokens,
            &metrics,
            scale,
            viewport_w,
            viewport_h,
            cx,
        ));
        if self.chrome.show_status_bar && !self.fullscreen_board_mode {
            root = root.child(self.render_status_bar(&tokens, &metrics, scale, cx));
        }
        root = root.child(self.render_overlays(
            &tokens,
            &metrics,
            scale,
            custom_title_bar,
            cx,
        ));
        if custom_title_bar && !window.is_maximized() {
            root = root.children(resize_handles(&tokens, &metrics));
        }
        root
    }
}
