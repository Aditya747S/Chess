//! The GPUI shell view: title bar, ribbon, workspace tabs, page routes,
//! docks/mosaic host, status bar, menus, notifications and modals.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use gpui::{
    App, AppContext as _, ClickEvent, Context, CursorStyle, Div, ElementId, Entity, FocusHandle,
    FontWeight, IntoElement, KeyDownEvent, MouseButton, PathPromptOptions, Render, ResizeEdge,
    SharedString, Stateful, Subscription, Task, Window, WindowControlArea, div, prelude::*, px,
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
    NotificationKind, RibbonCommand, RibbonItemKind, RibbonTab, SettingsCategory, ShellChromeState,
    ShellModal, ShellNotification, WindowGeometry, locale_display_name, page_tab_active,
    page_title_key, ribbon_dropdown, ribbon_groups, RibbonItemDef, shortcut_display,
    shortcut_display_tokens, shortcut_from_key, PAGE_TABS, PRODUCT_NAME, WINDOW_STATE_LABEL,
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

#[derive(Clone, Debug, PartialEq)]
struct RibbonMenuState {
    item_key: &'static str,
    x: f32,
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
    CycleStringSetting(&'static str, &'static [&'static str], &'static str),
    AdjustSoundVolume(i32),
    SetSoundCollection(String),
    SetPieceSet(String),
    OpenNamedModal(&'static str),
    FileAction(&'static str),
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
    StartUpdateDownload,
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
    ribbon_menu: Option<RibbonMenuState>,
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
    updater_rx: Option<mpsc::Receiver<Result<online::updater::UpdateCheck, String>>>,
    update_download_rx: Option<mpsc::Receiver<Result<PathBuf, String>>>,
    pending_update: Option<online::updater::AvailableUpdate>,
    downloaded_update: Option<(online::updater::AvailableUpdate, PathBuf)>,
    import_modal: screens::modals::ImportModalState,
    import_link_rx: Option<mpsc::Receiver<Result<String, String>>>,
    pending_import_title: Option<String>,
    engine_logs: Vec<String>,
    clock_last_tick: Option<std::time::Instant>,
    recent_files: Vec<screens::modals::RecentFileEntry>,
    renaming_tab_id: Option<String>,
    tab_rename_draft: String,
    command_palette_open: bool,
    coach_threshold_cp: i32,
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
        if let Some(export) = crate::persistence::import_legacy_profile(
            &settings.resolved_paths().dirs,
            platform,
        ) {
            if crate::persistence::merge_legacy_session_entries(&mut session, &export) > 0 {
                let _ = session.save();
            }
        }
        let workspace = session.restore_workspace();
        let active_tab_id_restore = workspace.active_tab_id().map(str::to_owned);
        let restored_tree = active_tab_id_restore
            .as_deref()
            .and_then(|id| session.tab_tree_snapshot(id))
            .and_then(parse_tree_snapshot);
        let restored_training_mode = active_tab_id_restore
            .as_deref()
            .and_then(|id| session.training_tab_config(id))
            .and_then(parse_training_snapshot);
        let session_dirty = session.save_workspace(&workspace);
        let window_state_path = settings.resolved_paths().dirs.window_state_file();
        let window_geometry =
            platform::window_state::get_window_state(&window_state_path, WINDOW_STATE_LABEL)
                .map(|state| WindowGeometry {
                    width: state.width.max(1) as f32,
                    height: state.height.max(1) as f32,
                    x: (state.x != 0).then_some(state.x as f32),
                    y: (state.y != 0).then_some(state.y as f32),
                    maximized: state.maximized,
                })
                .or_else(|| WindowGeometry::load_from_path(&window_state_path, WINDOW_STATE_LABEL))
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
        let mut board_model = screens::board::BoardWorkspaceModel::default();
        let restored_cursor = if let Some((tree, move_cursor)) = restored_tree {
            board_model.tree = tree;
            board_model.cursor = board_model.tree.cursor();
            if let Some(node) = board_model.tree.mainline().get(move_cursor).copied() {
                board_model.cursor.goto(&board_model.tree, node);
            }
            Some(move_cursor)
        } else {
            None
        };
        let initial_pos = board_model.current_position().clone();
        let mut training_state = TrainingWorkspaceState::default();
        if let Some(mode) = restored_training_mode {
            training_state.open_mode(mode);
        }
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
        let sound_volume = settings
            .settings()
            .get_f64("sound-volume")
            .unwrap_or(0.8) as f32;
        let sound = SoundPlayer::new(sound_player::SoundPreferences {
            enabled: sound_volume > 0.0,
            collection: settings
                .settings()
                .get_string("sound-collection")
                .unwrap_or_else(|| "standard".to_owned()),
            volume: sound_volume,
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
            ribbon_menu: None,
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
            move_cursor: restored_cursor.unwrap_or(0),
            game_index: 0,
            board_model,
            board_view,
            board_controls: BoardControlsState::default(),
            board_context_menu: BoardContextMenuState::default(),
            notation_dock_tab: NotationDockTab::Notation,
            training: training_state,
            sound,
            tablebase: TablebaseUiState::default(),
            vision_ui: VisionUiState::default(),
            simulation_ui: SimulationUiState::default(),
            updater_ui: {
                let mut ui = UpdaterUiState::default();
                ui.refresh_channel();
                ui.status = super::tools_bridge::UpdaterUiStatus::Checking;
                ui
            },
            updater_rx: Some(
                crate::gpui_app::online_bridge::spawn_check_update(),
            ),
            update_download_rx: None,
            pending_update: None,
            downloaded_update: None,
            import_modal: screens::modals::ImportModalState::default(),
            import_link_rx: None,
            pending_import_title: None,
            engine_logs: Vec::new(),
            clock_last_tick: Some(std::time::Instant::now()),
            recent_files: Vec::new(),
            renaming_tab_id: None,
            tab_rename_draft: String::new(),
            command_palette_open: false,
            coach_threshold_cp: 50,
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
        view.sync_board_view(cx);
        if view.workspace.tabs().is_empty() {
            let name = ui::i18n::t("Menu.File.NewAnalysis").to_owned();
            let id = view.workspace.create_tab(TabType::Analysis, name.clone());
            let _ = view.workspace.rename_tab(&id, name);
            view.workspace.select_tab(&id);
            // Match v0.3.3: analysis tab open, no engine running (infinite mode is the default UI mode).
            view.board_model.engine_running = false;
            let _ = view.sync_workspace_session(cx);
        }
        view.refresh_tool_states();
        let _ = view.sync_engines_from_disk();
        if let Some(sound_dir) = super::bridge::resources(cx).and_then(|r| r.sound_dir) {
            view.sound.preload(&sound_dir);
        }
        view.start_clock_timer(cx);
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

    fn coach_translate(message: &coach::Message) -> String {
        let params: Vec<(&str, &str)> = message
            .params
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect();
        ui::i18n::t_with(&message.key, &params).into_owned()
    }

    fn load_pgn_text_into_new_analysis_tab(&mut self, content: &str, title: &str, cx: &mut Context<Self>) {
        let tree = match chess_core::pgn::parse_pgn(content) {
            Ok(games) => match games.into_iter().next() {
                Some(tree) => tree,
                None => {
                    self.notify_action(
                        "Common.Error",
                        ui::i18n::t("Common.NoResults").to_owned(),
                        NotificationKind::Error,
                        cx,
                    );
                    return;
                }
            },
            Err(err) => {
                self.notify_action("Common.Error", err.to_string(), NotificationKind::Error, cx);
                return;
            }
        };
        let name = title.trim();
        let name = if name.is_empty() { ui::i18n::t("Menu.File.NewAnalysis").to_owned() } else { name.to_owned() };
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
        self.persist_active_tab_session(cx);
        self.navigate(Route::Workbench, cx);
        cx.notify();
    }

    fn start_import_url(&mut self, url: String, cx: &mut Context<Self>) {
        let url = url.trim().to_owned();
        if url.is_empty() {
            self.import_modal.error = Some(ui::i18n::t("Import.GameURL").to_owned());
            return;
        }
        self.import_modal.active_tab = screens::modals::ImportTab::Link;
        self.import_modal.link_url = url.clone();
        self.import_modal.error = None;
        self.import_modal.loading = true;
        self.pending_import_title = Some(
            url.rsplit('/')
                .next()
                .filter(|name| !name.is_empty())
                .unwrap_or("game")
                .to_owned(),
        );
        self.import_link_rx = Some(crate::gpui_app::online_bridge::spawn_import_game_url(url));
        self.chrome.open_named_modal("import");
        cx.notify();
    }

    fn submit_import_modal(&mut self, cx: &mut Context<Self>) {
        let tab = self.import_modal.active_tab;
        match tab {
            screens::modals::ImportTab::Pgn => {
                if let Some(path) = self.import_modal.selected_file.clone() {
                    if self.import_modal.save_to_collection {
                        let name = std::path::Path::new(&path)
                            .file_name()
                            .map(|name| name.to_os_string())
                            .unwrap_or_else(|| "game.pgn".into());
                        let dir = self.settings.resolved_paths().document_dir;
                        let _ = std::fs::create_dir_all(&dir);
                        let _ = std::fs::copy(&path, dir.join(name));
                    }
                    self.import_modal = screens::modals::ImportModalState::default();
                    self.chrome.close_modal();
                    self.load_pgn_into_new_analysis_tab(std::path::Path::new(&path), cx);
                    return;
                }
                let mut text = self.import_modal.pgn_text.trim().to_owned();
                if text.is_empty() {
                    text = cx
                        .read_from_clipboard()
                        .and_then(|item| item.text())
                        .unwrap_or_default();
                    text = text.trim().to_owned();
                }
                if text.is_empty() {
                    self.import_modal.error = Some(ui::i18n::t("Common.PGNFile").to_owned());
                    cx.notify();
                    return;
                }
                self.import_modal = screens::modals::ImportModalState::default();
                self.chrome.close_modal();
                let title = ui::i18n::t("Home.Card.ImportGame.Title").to_owned();
                self.load_pgn_text_into_new_analysis_tab(&text, &title, cx);
            }
            screens::modals::ImportTab::Link => {
                let mut url = self.import_modal.link_url.trim().to_owned();
                if url.is_empty() {
                    url = cx
                        .read_from_clipboard()
                        .and_then(|item| item.text())
                        .unwrap_or_default();
                    url = url.trim().to_owned();
                }
                self.start_import_url(url, cx);
            }
            screens::modals::ImportTab::Fen => {
                let mut fen = self.import_modal.fen_text.trim().to_owned();
                if fen.is_empty() {
                    fen = cx
                        .read_from_clipboard()
                        .and_then(|item| item.text())
                        .unwrap_or_default();
                    fen = fen.trim().to_owned();
                }
                if fen.is_empty() {
                    self.import_modal.error = Some(ui::i18n::t("Board.EnterFen").to_owned());
                    cx.notify();
                    return;
                }
                let variant = chess_core::Variant::from_name(&self.import_modal.fen_variant)
                    .unwrap_or(chess_core::Variant::Standard);
                self.board_model.set_variant(variant);
                match self.board_model.commit_position_edit(&fen) {
                    Ok(()) => {
                        self.board_model.flipped = self.board_flipped;
                        self.sync_board_view(cx);
                        self.mark_active_analysis_dirty(cx);
                        self.import_modal = screens::modals::ImportModalState::default();
                        self.chrome.close_modal();
                        self.navigate(Route::Workbench, cx);
                    }
                    Err(err) => {
                        self.import_modal.error = Some(err);
                        cx.notify();
                    }
                }
            }
        }
    }

    pub(crate) fn handle_launch_event(
        &mut self,
        event: platform::launch::LaunchEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            platform::launch::LaunchEvent::OpenFile(path) => {
                self.load_pgn_into_new_analysis_tab(&path, cx);
            }
            platform::launch::LaunchEvent::DeepLink(link) => {
                self.start_import_url(link.import_url().to_owned(), cx);
            }
        }
    }

    pub(crate) fn handle_core_modal_action(
        &mut self,
        action: screens::modals::CoreModalAction,
        cx: &mut Context<Self>,
    ) {
        use screens::modals::CoreModalAction as M;
        match action {
            M::Close => self.cancel_modal(cx),
            M::ImportSelectTab(tab) => {
                self.import_modal.active_tab = tab;
                self.import_modal.error = None;
                cx.notify();
            }
            M::ImportToggleSaveToCollection => {
                self.import_modal.save_to_collection = !self.import_modal.save_to_collection;
                cx.notify();
            }
            M::ImportSetCollectionType(kind) => {
                self.import_modal.collection_type = kind;
                cx.notify();
            }
            M::ImportSetFenVariant(variant) => {
                self.import_modal.fen_variant = variant;
                cx.notify();
            }
            M::ImportPickPgnFile => {
                let answer = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some(ui::i18n::t("Common.PGNFile").into()),
                });
                let prompt = cx.background_spawn(answer);
                cx.spawn(async move |this, cx| {
                    if let Ok(Ok(Some(paths))) = prompt.await {
                        if let Some(path) = paths.into_iter().next() {
                            let path_string = path.to_string_lossy().into_owned();
                            let content = std::fs::read_to_string(&path).unwrap_or_default();
                            let _ = this.update(cx, |this, cx| {
                                this.import_modal.selected_file = Some(path_string.clone());
                                this.import_modal.pgn_text = content;
                                this.import_modal.error = None;
                                cx.notify();
                            });
                        }
                    }
                })
                .detach();
            }
            M::ImportPickImage => {
                let answer = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some(ui::i18n::t("Import.Image.Select").into()),
                });
                let prompt = cx.background_spawn(answer);
                cx.spawn(async move |this, cx| {
                    if let Ok(Ok(Some(paths))) = prompt.await {
                        if let Some(path) = paths.into_iter().next() {
                            let _ = this.update(cx, |this, cx| {
                                #[cfg(feature = "tools-vision")]
                                {
                                    let vision_dir = this
                                        .settings
                                        .settings()
                                        .get_string("vision-model-dir")
                                        .map(PathBuf::from)
                                        .or_else(|| super::bridge::resources(cx).and_then(|r| r.vision_model_dir()))
                                        .unwrap_or_else(|| this.settings.resolved_paths().dirs.app_data.join("vision"));
                                    this.vision_ui.refresh(&vision_dir);
                                    if let Some(fen) = this.vision_ui.recognize(&path.to_string_lossy(), &vision_dir) {
                                        this.import_modal.fen_text = fen;
                                        this.import_modal.active_tab = ImportTab::Fen;
                                        this.import_modal.error = None;
                                    } else {
                                        this.import_modal.error = Some(this.vision_ui.status.clone());
                                    }
                                }
                                #[cfg(not(feature = "tools-vision"))]
                                {
                                    let _ = path;
                                    this.vision_ui.refresh(&this.settings.resolved_paths().dirs.app_data.join("vision"));
                                    this.import_modal.error = Some(this.vision_ui.status.clone());
                                }
                                cx.notify();
                            });
                        }
                    }
                })
                .detach();
            }
            M::ImportSubmit => self.submit_import_modal(cx),
            M::NewTabOpenImport => {
                self.import_modal = screens::modals::ImportModalState::default();
                self.chrome.open_named_modal("import");
                cx.notify();
            }
            M::NewTabOpenPuzzles => {
                push_training_action(BoardDockAction::TrainingHub(TrainingHubAction::OpenMode(
                    screens::training::TrainingModeId::Puzzles,
                )));
            }
            M::NewTabOpenPathTo2000 => {
                push_training_action(BoardDockAction::TrainingHub(TrainingHubAction::OpenMode(
                    screens::training::TrainingModeId::PathTo2000,
                )));
            }
            M::NewTabOpenAnalysis => {
                push_training_action(BoardDockAction::Panel(BoardPanelAction::AnalyzePosition));
            }
            M::NewTabOpenPlay => {
                push_training_action(BoardDockAction::TrainingHub(TrainingHubAction::OpenMode(
                    screens::training::TrainingModeId::PlayElo,
                )));
            }
            M::NewTabOpenRecentFile(path) => {
                let p = PathBuf::from(path);
                if p.exists() {
                    self.load_pgn_into_new_analysis_tab(&p, cx);
                }
            }
            M::QuitConfirmProceed | M::DeepAnalysisMinimize => {
                self.chrome.close_modal();
                cx.notify();
            }
            M::DeepAnalysisToggleRunning => {
                self.handle_engine_action(
                    if self.board_model.engine_running { "stop" } else { "deep-analysis" },
                    cx,
                );
            }
            M::DeepAnalysisCopyTree => {
                let pgn = chess_core::pgn::write_pgn(&self.board_model.tree);
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(pgn));
                self.notify_action(
                    "DeepAnalysis.Title",
                    ui::i18n::t("Workbench.CopyPGN").to_owned(),
                    NotificationKind::Info,
                    cx,
                );
            }
            M::DeepAnalysisInsertLine(index) => {
                if let Some(line) = self.board_model.pv_lines.get(index).cloned() {
                    let mut pos = self.board_model.current_position().clone();
                    let mut parent = self.board_model.current_node_id();
                    let mut inserted = false;
                    for token in &line.pv {
                        if let Ok(mv) = pos.parse_uci(token) {
                            let _ = pos.play(mv.clone());
                            parent = self.board_model.tree.add_move(parent, mv);
                            inserted = true;
                        } else {
                            break;
                        }
                    }
                    if inserted {
                        self.mark_active_analysis_dirty(cx);
                        self.sync_board_view(cx);
                    }
                }
            }
            M::DeepAnalysisToggleEngine(_)
            | M::DeepAnalysisSelectProject(_)
            | M::DeepAnalysisNewProject
            | M::DeepAnalysisSetSearchMode(_)
            | M::DeepAnalysisSetViewMode(_)
            | M::DeepAnalysisStepBranchFactor(_)
            | M::DeepAnalysisStepEvalWindow(_) => {
                cx.notify();
            }
            _ => {}
        }
    }

    fn tick_game_clock(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(last) = self.clock_last_tick else {
            self.clock_last_tick = Some(std::time::Instant::now());
            return false;
        };
        let now = std::time::Instant::now();
        let elapsed = now.saturating_duration_since(last).as_millis().min(1000) as u64;
        self.clock_last_tick = Some(now);
        let Some(tab) = self.workspace.active_tab() else {
            return false;
        };
        if tab.kind != TabType::Play || elapsed == 0 || self.board_model.is_game_over() {
            return false;
        }
        let turn = self.board_model.current_position().turn();
        let fell = self.board_model.tick_clock(elapsed);
        if fell {
            let result = match turn {
                chess_core::Color::White => "0-1",
                chess_core::Color::Black => "1-0",
            };
            self.board_model.tree.set_header("Result", result);
            let sound_dir = super::bridge::resources(cx).and_then(|r| r.sound_dir);
            if let Some(dir) = sound_dir {
                let _ = self.sound.play_named(&dir, "LowTime");
            }
            self.sync_board_view(cx);
        }
        true
    }

    fn handle_engine_best_move(&mut self, best: &str, cx: &mut Context<Self>) -> bool {
        let Some(tab) = self.workspace.active_tab() else {
            return false;
        };
        if tab.kind != TabType::Play || self.board_model.is_game_over() {
            return false;
        }
        let pos = self.board_model.current_position().clone();
        let Ok(mv) = pos.parse_uci(best) else {
            return false;
        };
        if !pos.is_legal(mv) {
            return false;
        }
        self.handle_board_moved(mv, cx);
        true
    }

    fn start_clock_timer(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let alive = this
                .update(cx, |view, cx| {
                    if view.tick_game_clock(cx) {
                        cx.notify();
                    }
                })
                .is_ok();
            if !alive {
                break;
            }
        })
        .detach();
    }

    fn build_explain_moves_state(&self) -> screens::analysis_panel::ExplainMovesState {
        let fen = self.board_model.current_fen();
        let variant_name = format!("{:?}", self.board_model.tree.variant);
        let rows = coach::positional_fallback_rows(&fen, Some(&variant_name));
        let moves = rows
            .into_iter()
            .map(|row| screens::analysis_panel::ExplainMoveItem {
                san: row.san,
                uci: row.uci,
                quality: row.quality,
                score_text: row.score_text,
                depth: row.depth,
                pv: row.pv.split_whitespace().map(str::to_owned).collect(),
                reason: row.reason.render(&|message| Self::coach_translate(message)),
            })
            .collect();
        screens::analysis_panel::ExplainMovesState {
            selected_engine_id: super::hosts::selected_engine_id(),
            selected_move_uci: None,
            quality_filter: None,
            limit: coach::DEFAULT_EXPLAIN_LIMIT as usize,
            engine_running: self.board_model.engine_running,
            moves,
        }
    }

    fn build_deep_analysis_state(&self) -> screens::modals::DeepAnalysisModalState {
        let options = coach::DeepAnalysisOptions::default();
        let mut state = screens::modals::DeepAnalysisModalState::default();
        state.branch_factor = options
            .branch_factors
            .first()
            .copied()
            .unwrap_or(5) as u32;
        state.eval_window_cp = options.eval_window_cp;
        state.time_seconds = options.time_seconds;
        state.depth_moves = options.depth_moves;
        let engines_file = self.settings.resolved_paths().engines_file();
        let summaries = screens::engines::load_engine_summaries(&engines_file);
        let selected_id = super::hosts::selected_engine_id()
            .or_else(|| summaries.first().map(|summary| summary.id.clone()))
            .unwrap_or_else(|| "default-engine".to_owned());
        let selected_name = summaries
            .iter()
            .find(|summary| summary.id == selected_id)
            .map(|summary| summary.name.clone())
            .unwrap_or_else(|| ui::i18n::t("Workbench.Analysis").to_owned());
        state.selected_project = Some(ui::i18n::t("DeepAnalysis.Project").to_owned());
        state.projects = vec![ui::i18n::t("DeepAnalysis.Project").to_owned()];
        state.engines = vec![screens::modals::DeepAnalysisEngineOption {
            id: selected_id,
            name: selected_name,
            selected: true,
        }];
        state.lines = self
            .board_model
            .pv_lines
            .iter()
            .take(5)
            .map(|line| screens::modals::DeepAnalysisLinePreview {
                eval_text: line
                    .score
                    .map(engine::Score::display)
                    .unwrap_or_else(|| "—".to_owned()),
                moves: line.pv.join(" "),
                depth: line.depth,
            })
            .collect();
        state
    }

    /// Builds live auxiliary-window data from the current board, engine, and host state.
    pub fn build_aux_window_data_for(
        &self,
        kind: &AuxWindowKind,
    ) -> screens::aux_windows::AuxWindowData {
        let mut data = super::hosts::aux_window_snapshot(kind);
        let primary = self.board_model.pv_lines.first();
        let score = primary
            .and_then(|line| line.score)
            .or_else(|| self.board_model.eval_mate.map(engine::Score::Mate))
            .or_else(|| self.board_model.eval_cp.map(engine::Score::Cp));
        let wdl = primary
            .and_then(|line| line.wdl)
            .map(|w| [w.win as i32, w.draw as i32, w.loss as i32]);
        data.detached_eval.engine_name = self
            .board_model
            .engine_name
            .clone()
            .or(data.detached_eval.engine_name);
        data.detached_eval.running = self.board_model.engine_running || data.detached_eval.running;
        if let Some(depth) = primary.map(|line| line.depth) {
            data.detached_eval.depth = depth;
        }
        if let Some(nodes) = primary.and_then(|line| line.nodes) {
            data.detached_eval.nodes = nodes;
        }
        if let Some(nps) = primary.and_then(|line| line.nps) {
            data.detached_eval.nps = nps;
        }
        if score.is_some() {
            data.detached_eval.score = score;
        }
        if wdl.is_some() {
            data.detached_eval.wdl = wdl;
        }
        if !self.board_model.pv_lines.is_empty() {
            data.detached_eval.pv_lines = self.board_model.pv_lines.clone();
        }
        data
    }

    pub fn build_aux_window_data(&self) -> screens::aux_windows::AuxWindowData {
        self.build_aux_window_data_for(&AuxWindowKind::DetachedEval)
    }

    /// Opens one of the detached/auxiliary windows from the pure
    /// `MultiWindowState` models (detached eval, game report, Explain Moves,
    /// training windows). Report windows reuse the clamped `ReportGeometry`.
    pub fn open_auxiliary(&mut self, kind: AuxWindowKind, cx: &mut Context<Self>) {
        let aux_data = self.build_aux_window_data_for(&kind);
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
        open_aux_window(kind, geometry, aux_data, self.theme, self.font_scale, cx);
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
        let coords = match s
            .get_string("show-coordinates-v2")
            .or_else(|| s.get_string("coordinates"))
            .as_deref()
        {
            Some("no" | "none" | "off") => ui::board::CoordinateStyle::Off,
            Some("outside" | "edge") => ui::board::CoordinateStyle::Outside,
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
            show_legal: s.get_bool("show-dests").unwrap_or(true),
            coordinates: coords,
            erase_annotations_on_click: s.get_bool("erase-drawables-on-click").unwrap_or(false),
            auto_promote: s.get_bool("auto-promote").unwrap_or(true),
            promotion_preference: promo,
            allow_moves: s.get_bool("allow-moves").unwrap_or(true),
            scroll_through_moves: s.get_bool("board-scroll").unwrap_or(true),
            show_check: s.get_bool("move-highlight").unwrap_or(true),
            highlight_last: s.get_bool("move-highlight").unwrap_or(true),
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
                self.persist_active_tab_session(cx);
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
            self.maybe_trigger_engine_analysis(cx);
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

    fn save_pgn_as(
        &mut self,
        tab_id: &str,
        target_path: PathBuf,
        label_key: &'static str,
        cx: &mut Context<Self>,
    ) {
        let pgn = chess_core::pgn::write_pgn(&self.board_model.tree);
        let write_result = std::fs::create_dir_all(
            target_path
                .parent()
                .unwrap_or_else(|| std::path::Path::new(".")),
        )
        .and_then(|()| std::fs::write(&target_path, pgn));
        match write_result {
            Ok(()) => {
                let _ = self.workspace.mark_dirty(tab_id, false);
                self.sync_workspace_session(cx);
                self.persist_active_tab_session(cx);
                self.refresh_recent_files();
                let msg = format!(
                    "{}: {}",
                    ui::i18n::t(label_key),
                    target_path.display()
                );
                self.notify_action("Board.Tabs.Info", msg, NotificationKind::Info, cx);
            }
            Err(err) => {
                let msg = format!("{}: {err}", target_path.display());
                self.notify_action("Common.Error", msg, NotificationKind::Error, cx);
            }
        }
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

    fn sync_board_controls(&mut self) {
        self.board_controls.editing_mode = matches!(
            self.chrome.modal,
            Some(ShellModal::Named { id: "position-setup", .. })
        );
        self.board_controls.can_take_back = self.move_cursor > 0;
        self.board_controls.can_resign = !self.board_model.is_game_over();
        self.board_controls.can_play_from_here = true;
        self.board_controls.analyzing = self.board_model.engine_running;
        self.board_controls.has_drawings = false;
    }

    fn sync_board_view(&mut self, cx: &mut Context<Self>) {
        self.sync_board_controls();
        let pos = self.board_model.current_position().clone();
        let last_move = self.board_model.last_move();
        let board_view = self.board_view.clone();
        board_view.update(cx, |board, cx| {
            board.set_position(pos, last_move, cx);
        });
    }

    fn poll_engine_events(&mut self, cx: &mut Context<Self>) -> usize {
        let Some(receiver) = self.engine_receiver.clone() else {
            return 0;
        };
        let active_tab = self
            .workspace
            .active_tab_id()
            .unwrap_or("tab-0")
            .to_owned();
        let mut applied = 0usize;
        let mut pending_best: Option<String> = None;
        while applied < engine::EVENT_QUEUE_CAPACITY {
            let Ok(event) = receiver.try_recv() else {
                break;
            };
            let outcome = self.engine_bridge.apply(&event);
            if !matches!(outcome, crate::engine_state::EventApply::Applied(_)) {
                continue;
            }
            applied += 1;
            let active_supervisor = self
                .engine_bridge
                .model()
                .host_for_supervisor(event.engine_id)
                .is_some_and(|host| host.tab == active_tab);
            if !active_supervisor {
                if let engine::EngineEventKind::Log { kind, text, seq } = &event.kind {
                    self.record_engine_log(format!("[{seq}][{kind:?}] {text}"));
                }
                continue;
            }
            match &event.kind {
                engine::EngineEventKind::Ready(info) => {
                    self.board_model.engine_name = Some(info.name.clone());
                }
                engine::EngineEventKind::AnalysisInfo(info) => {
                    self.board_model.apply_analysis(info.clone());
                }
                engine::EngineEventKind::BestMove { best, .. } => {
                    if best.is_some() {
                        pending_best = best.clone();
                    }
                }
                engine::EngineEventKind::Exited(_) | engine::EngineEventKind::Failed(_) => {
                    self.board_model.engine_running = false;
                }
                engine::EngineEventKind::StateChanged(_) => {}
                engine::EngineEventKind::Log { kind, text, seq } => {
                    self.record_engine_log(format!("[{seq}][{kind:?}] {text}"));
                }
            }
            let searching = !self.engine_bridge.model().tab_searching(&active_tab).is_empty();
            self.board_model.engine_running = searching;
            self.sync_board_controls();
        }
        if let Some(best) = pending_best {
            self.handle_engine_best_move(&best, cx);
        }
        applied
    }

    fn record_engine_log(&mut self, line: String) {
        if self.engine_logs.len() >= 200 {
            self.engine_logs.remove(0);
        }
        self.engine_logs.push(line);
    }

    fn poll_async_tasks(&mut self, cx: &mut Context<Self>) -> bool {
        let mut changed = false;
        if let Some(rx) = self.updater_rx.take() {
            match rx.try_recv() {
                Ok(result) => {
                    changed = true;
                    match result {
                        Ok(online::updater::UpdateCheck::Available { update }) => {
                            self.updater_ui.status =
                                super::tools_bridge::UpdaterUiStatus::Available {
                                    version: update.version.clone(),
                                    notes: update.notes.clone().unwrap_or_default(),
                                };
                            self.pending_update = Some(update);
                        }
                        Ok(online::updater::UpdateCheck::None) => {
                            self.updater_ui.status = super::tools_bridge::UpdaterUiStatus::UpToDate;
                        }
                        Ok(online::updater::UpdateCheck::Managed { channel }) => {
                            let name = match channel {
                                online::updater::UpdateChannel::Store => "store",
                                online::updater::UpdateChannel::PackageManager => "package-manager",
                                online::updater::UpdateChannel::SelfManaged => "self-managed",
                            };
                            self.updater_ui.status =
                                super::tools_bridge::UpdaterUiStatus::Managed {
                                    channel: name.to_owned(),
                                };
                        }
                        Err(err) => {
                            self.updater_ui.status =
                                super::tools_bridge::UpdaterUiStatus::Error(err);
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {
                    self.updater_rx = Some(rx);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.updater_ui.status = super::tools_bridge::UpdaterUiStatus::Error(
                        "shutdown".to_owned(),
                    );
                    changed = true;
                }
            }
        }
        if let Some(rx) = self.update_download_rx.take() {
            match rx.try_recv() {
                Ok(result) => {
                    changed = true;
                    match result {
                        Ok(path) => {
                            self.updater_ui.status = super::tools_bridge::UpdaterUiStatus::Downloading { percent: 100 };
                            if let Some(update) = self.pending_update.clone() {
                                self.downloaded_update = Some((update, path));
                            }
                        }
                        Err(err) => {
                            self.updater_ui.status =
                                super::tools_bridge::UpdaterUiStatus::Error(err);
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {
                    self.update_download_rx = Some(rx);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    changed = true;
                }
            }
        }
        if let Some(rx) = self.import_link_rx.take() {
            match rx.try_recv() {
                Ok(result) => {
                    changed = true;
                    self.import_modal.loading = false;
                    match result {
                        Ok(pgn) => {
                            let title = self
                                .pending_import_title
                                .take()
                                .unwrap_or_else(|| ui::i18n::t("Import.Online").to_owned());
                            self.import_modal.error = None;
                            self.load_pgn_text_into_new_analysis_tab(&pgn, &title, cx);
                            self.import_modal = screens::modals::ImportModalState::default();
                            self.chrome.close_modal();
                        }
                        Err(err) => {
                            self.import_modal.error = Some(err.clone());
                            self.notify_action("Common.Error", err, NotificationKind::Error, cx);
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => self.import_link_rx = Some(rx),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.import_modal.loading = false;
                }
            }
        }
        changed
    }

    fn metrics(&self) -> LayoutMetrics {
        gpui_ui::layout_metrics(self.font_scale)
    }

    fn sync_sound_preferences(&mut self) {
        let volume = self
            .settings
            .settings()
            .get_f64("sound-volume")
            .unwrap_or(0.8) as f32;
        let prefs = sound_player::SoundPreferences {
            enabled: volume > 0.0,
            collection: self
                .settings
                .settings()
                .get_string("sound-collection")
                .unwrap_or_else(|| "standard".to_owned()),
            volume,
        };
        self.sound.set_preferences(prefs);
    }

    fn persist_settings(&mut self, _cx: &mut Context<Self>) {
        self.chrome.persist(self.settings.settings_mut());
        self.layouts.write_to_settings(self.settings.settings_mut());
        self.splits.write_to_settings(self.settings.settings_mut());
        self.windows.persist(self.settings.settings_mut());
        self.settings.set_keymap(&self.keymap, self.platform);
        let _guard = crate::persistence::SETTINGS_IO_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if self.settings.save().is_err() {
            self.chrome.push_notification(
                "Common.Error",
                ui::i18n::t("Tab.SaveFailed").to_owned(),
                NotificationKind::Error,
            );
        }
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

    fn persist_active_tab_session(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.workspace.active_tab().cloned() else {
            return;
        };
        let mut changed = false;
        match tab.kind {
            TabType::Analysis => {
                let pgn = chess_core::pgn::write_pgn(&self.board_model.tree);
                let raw = serde_json::json!({
                    "version": 0,
                    "state": {
                        "pgn": pgn,
                        "moveCursor": self.move_cursor,
                        "dirty": self.workspace.is_dirty(&tab.value),
                    }
                })
                .to_string();
                changed |= self.session.set_tab_tree_snapshot(&tab.value, raw);
            }
            _ if tab.kind.is_training() => {
                if let Some(mode) = self.training.active_mode {
                    let raw = serde_json::json!({
                        "version": 0,
                        "state": { "mode": mode.storage_key() }
                    })
                    .to_string();
                    changed |= self.session.set_training_tab_config(&tab.value, raw);
                }
            }
            _ => {}
        }
        if changed {
            self.schedule_session_save(cx);
        }
    }

    fn restore_active_tab_session(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.workspace.active_tab().cloned() else {
            return;
        };
        if tab.kind == TabType::Analysis {
            if let Some(raw) = self.session.tab_tree_snapshot(&tab.value).map(str::to_owned) {
                if let Some((tree, move_cursor)) = parse_tree_snapshot(&raw) {
                    self.board_model.tree = tree;
                    self.board_model.cursor = self.board_model.tree.cursor();
                    if let Some(node) = self.board_model.tree.mainline().get(move_cursor).copied() {
                        self.board_model.cursor.goto(&self.board_model.tree, node);
                    }
                    self.move_cursor = move_cursor;
                    self.board_model.clear_analysis();
                    self.sync_board_view(cx);
                }
            }
        } else if tab.kind.is_training() {
            if let Some(mode) = self
                .session
                .training_tab_config(&tab.value)
                .and_then(parse_training_snapshot)
            {
                self.training.open_mode(mode);
            }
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
                save_window_geometry_platform(&path, &geometry, decorated)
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
            let _ = save_window_geometry_platform(
                &self.window_state_path,
                &self.window_geometry,
                self.chrome.native_title_bar || matches!(self.platform, PlatformKind::MacOs),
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

    fn on_tab_removed(&mut self, id: &str, cx: &mut Context<Self>) {
        let supervisors: Vec<engine::EngineId> = self
            .engine_bridge
            .model()
            .hosts_for_tab(id)
            .into_iter()
            .map(|host| host.supervisor_id)
            .collect();
        if let Some(handle) = super::bridge::engine_handle(cx) {
            for supervisor_id in supervisors {
                let _ = handle.kill(supervisor_id);
            }
        }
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
        let tab_id = self.workspace.create_tab(tab_type, name);
        if let Some(mode) = mode {
            let raw = serde_json::json!({
                "version": 0,
                "state": { "mode": mode.storage_key() }
            })
            .to_string();
            let _ = self.session.set_training_tab_config(&tab_id, raw);
        }
        self.sync_workspace_session(cx);
        self.schedule_session_save(cx);
        self.navigate(Route::Workbench, cx);
    }

    fn new_game_with_variant(
        &mut self,
        variant: chess_core::Variant,
        cx: &mut Context<Self>,
    ) {
        let name = variant.label().to_owned();
        self.workspace.create_tab(TabType::Play, name);
        self.board_model.new_game(variant);
        self.sync_workspace_session(cx);
        self.schedule_session_save(cx);
        self.sync_board_view(cx);
        self.chrome.last_action = Some(format!(
            "{}: {}",
            ui::i18n::t("Workbench.NewGame"),
            variant.label()
        ));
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
            "setup" => "Workbench.GameSetup",
            "tutor" => "Workbench.PlayTutor",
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
            match name {
                "board-sounds" => {
                    self.settings
                        .settings_mut()
                        .set("sound-enabled", serde_json::Value::Bool(value));
                    self.settings
                        .settings_mut()
                        .set("sound-volume", serde_json::json!(if value { 0.8 } else { 0.0 }));
                    self.sync_sound_preferences();
                }
                "always-promote-queen" => {
                    self.settings
                        .settings_mut()
                        .set("auto-promote", serde_json::Value::Bool(value));
                    self.apply_board_view_options(cx);
                }
                "board-2d" | "board-3d" => {
                    self.settings
                        .settings_mut()
                        .set("is-3d", serde_json::Value::Bool(!self.chrome.board_2d));
                    self.apply_board_view_options(cx);
                }
                _ => {}
            }
            let label = match name {
                "board-sounds" => ui::i18n::t("Workbench.BoardSounds").to_owned(),
                "always-promote-queen" => ui::i18n::t("Workbench.AlwaysPromoteToQ").to_owned(),
                "board-2d" | "board-3d" => ui::i18n::t(if value {
                    "Workbench.Board2D"
                } else {
                    "Workbench.Board3D"
                })
                .to_owned(),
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
                hosts::reset_closed_panes();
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
                let answer = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some(ui::i18n::t("Menu.File.OpenFile").into()),
                });
                let prompt = cx.background_spawn(answer);
                cx.spawn(async move |this, cx| match prompt.await {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            let _ = this.update(cx, |this, cx| {
                                this.load_pgn_into_new_analysis_tab(&path, cx);
                            });
                        }
                    }
                    Ok(Ok(None)) => {}
                    Ok(Err(err)) => {
                        let _ = this.update(cx, |this, cx| {
                            this.notify_action(
                                "Common.Error",
                                err.to_string(),
                                NotificationKind::Error,
                                cx,
                            );
                        });
                    }
                    Err(err) => {
                        let _ = this.update(cx, |this, cx| {
                            this.notify_action(
                                "Common.Error",
                                err.to_string(),
                                NotificationKind::Error,
                                cx,
                            );
                        });
                    }
                })
                .detach();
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
                    let dir = self.settings.resolved_paths().document_dir;
                    let label_key = if action == "export-pgn" {
                        "Databases.Settings.ExportPGN"
                    } else {
                        "Common.Save"
                    };
                    let answer = cx.prompt_for_new_path(&dir, Some(suggested.as_str()));
                    let prompt = cx.background_spawn(async move {
                        answer.await.map(|result| {
                            result.map(|path| path.map(|path| vec![path]))
                        })
                    });
                    cx.spawn(async move |this, cx| match prompt.await {
                        Ok(Ok(Some(paths))) => {
                            if let Some(path) = paths.into_iter().next() {
                                let _ = this.update(cx, |this, cx| {
                                    this.save_pgn_as(&tab_id, path, label_key, cx);
                                });
                            }
                        }
                        Ok(Ok(None)) => {}
                        Ok(Err(err)) => {
                            let _ = this.update(cx, |this, cx| {
                                this.notify_action(
                                    "Common.Error",
                                    err.to_string(),
                                    NotificationKind::Error,
                                    cx,
                                );
                            });
                        }
                        Err(err) => {
                            let _ = this.update(cx, |this, cx| {
                                this.notify_action(
                                    "Common.Error",
                                    err.to_string(),
                                    NotificationKind::Error,
                                    cx,
                                );
                            });
                        }
                    })
                    .detach();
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
                let msg = ui::i18n::t("Common.NotAvailable").to_owned();
                self.chrome.last_action = Some(msg.clone());
                self.chrome.push_notification("Board.Tabs.Info", msg, NotificationKind::Info);
                cx.notify();
            }
            _ => {}
        }
    }

    fn sync_engines_from_disk(&mut self) -> Vec<screens::engines::StoredEngineSummary> {
        let engines_file = self.settings.resolved_paths().engines_file();
        let summaries = screens::engines::load_engine_summaries(&engines_file);
        let entries = summaries
            .iter()
            .map(|summary| {
                let mut hash = 1469598103934665603u64;
                for byte in summary.id.bytes() {
                    hash ^= u64::from(byte);
                    hash = hash.wrapping_mul(1099511628211);
                }
                let supervisor_id = engine::EngineId::new(hash.max(1));
                crate::engine_state::EngineEntry::new(summary.id.clone(), supervisor_id)
                    .local(summary.kind == "local")
                    .loaded(summary.is_enabled() && summary.loaded.unwrap_or(true))
                    .supports_variant(summary.engine_supports_variant(&format!("{:?}", self.board_model.tree.variant)))
            })
            .collect();
        self.engine_bridge.model_mut().set_engines(entries);
        summaries
    }

    fn engine_limits(summary: &screens::engines::StoredEngineSummary) -> engine::Limits {
        let mut limits = engine::Limits::default();
        match summary.go.as_ref().map(|go| (go.kind.as_str(), go.value)) {
            Some((kind, Some(value))) if kind.eq_ignore_ascii_case("depth") => {
                limits.depth = Some(value.max(1) as u32);
            }
            Some((kind, Some(value))) if kind.eq_ignore_ascii_case("nodes") => {
                limits.nodes = Some(value.max(1) as u64);
            }
            Some((kind, Some(value))) if kind.eq_ignore_ascii_case("time") => {
                limits.movetime_ms = Some(value.max(1) as u64);
            }
            _ => limits.infinite = true,
        }
        limits
    }

    fn ensure_engine_host(
        &mut self,
        tab_id: &str,
        cx: &mut Context<Self>,
    ) -> Option<(
        crate::engine_state::InstanceId,
        engine::EngineId,
        engine::Generation,
        screens::engines::StoredEngineSummary,
    )> {
        let summaries = self.sync_engines_from_disk();
        let tab_kind = self
            .workspace
            .tab(tab_id)
            .map(|tab| tab.kind)
            .unwrap_or(TabType::New);
        let position_setup = matches!(
            self.chrome.modal,
            Some(ShellModal::Named { id: "position-setup", .. })
        ) || self.board_controls.editing_mode;
        let game_phase = if tab_kind == TabType::Play {
            if self.board_model.is_game_over() {
                crate::engine_state::GamePhase::GameOver
            } else {
                crate::engine_state::GamePhase::Playing
            }
        } else {
            crate::engine_state::GamePhase::SettingUp
        };
        let coach_wanted = self
            .settings
            .settings()
            .get_bool("wb-coach-watching")
            .unwrap_or(true);
        let kibitzer_wanted = crate::engine_state::kibitzer_needed(
            tab_kind,
            game_phase,
            position_setup,
            coach_wanted,
        );

        let selected_id = super::hosts::selected_engine_id()
            .filter(|id| summaries.iter().any(|s| s.id == *id && s.is_enabled()))
            .or_else(|| {
                self.engine_bridge
                    .model()
                    .pinned_ids()
                    .iter()
                    .find(|id| summaries.iter().any(|s| s.id == **id && s.is_enabled()))
                    .cloned()
            })
            .or_else(|| {
                summaries
                    .iter()
                    .find(|s| s.kind == "local" && s.is_enabled() && !s.is_missing())
                    .map(|s| s.id.clone())
            })
            .or_else(|| {
                summaries
                    .iter()
                    .find(|s| s.kind == "local" && s.is_enabled())
                    .map(|s| s.id.clone())
            })?;
        let summary = summaries
            .iter()
            .find(|s| s.id == selected_id)
            .cloned()?;
        let entry = self
            .engine_bridge
            .model()
            .engines()
            .iter()
            .find(|entry| entry.id == selected_id)
            .cloned()?;
        let engine_id = entry.supervisor_id;

        // Feed the pure ownership model before choosing the process instance.
        {
            let model = self.engine_bridge.model_mut();
            if tab_kind == TabType::Play {
                model.set_playing(tab_id, true, [selected_id.clone()]);
            } else {
                model.set_playing(tab_id, false, Vec::<String>::new());
            }
            if let Some(selection) = model.kibitzer_selection(Some(tab_id), None) {
                if kibitzer_wanted {
                    model.set_analysis_enabled(
                        tab_id,
                        selection.process_id.as_str(),
                        true,
                    );
                }
            }
            model.set_analysis_enabled(tab_id, selected_id.as_str(), tab_kind != TabType::Play);
        }

        let instance = if tab_kind == TabType::Play {
            crate::engine_state::InstanceId::engine(selected_id.clone())
        } else if kibitzer_wanted {
            self.engine_bridge
                .model()
                .kibitzer_selection(Some(tab_id), None)
                .map(|selection| selection.process_id)
                .unwrap_or_else(|| crate::engine_state::InstanceId::engine(selected_id.clone()))
        } else {
            crate::engine_state::InstanceId::engine(selected_id.clone())
        };
        let ownership = crate::engine_state::OwnershipContext {
            position_setup_active: position_setup,
            kibitzer_needed: kibitzer_wanted,
            configured_kibitzer_default: None,
        };
        let owner = self
            .engine_bridge
            .model()
            .owner_of(tab_id, &instance, ownership);
        if owner.is_none() && position_setup {
            return None;
        }

        if let Some(host) = self.engine_bridge.model().host(tab_id, &instance) {
            if host.supervisor_id == engine_id
                && !matches!(
                    host.state,
                    engine::EngineState::Exited | engine::EngineState::Failed
                )
            {
                return Some((instance, engine_id, host.generation, summary));
            }
        }

        let path = summary.path.clone().filter(|p| !p.trim().is_empty())?;
        if !std::path::Path::new(&path).is_file() {
            self.notify_action(
                "Common.Error",
                format!("{}: {}", ui::i18n::t("Notifications.EngineFileMissing"), path),
                NotificationKind::Error,
                cx,
            );
            return None;
        }
        let mut config = summary.to_engine_config(engine_id)?;
        config.path = PathBuf::from(path);
        config.options = summary
            .settings
            .iter()
            .filter_map(|opt| Some((opt.name.clone(), match &opt.value {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Bool(b) => b.to_string(),
                serde_json::Value::Number(n) => n.to_string(),
                other => other.to_string(),
            })))
            .collect();
        let supervisor = super::bridge::engine_handle(cx)?;
        match supervisor.start(config) {
            Ok(generation) => {
                self.engine_bridge.model_mut().register_host(
                    tab_id,
                    instance.clone(),
                    engine_id,
                    generation,
                );
                self.board_model.engine_name = Some(summary.name.clone());
                Some((instance, engine_id, generation, summary))
            }
            Err(err) => {
                self.notify_action(
                    "Common.Error",
                    format!("Engine start failed: {err}"),
                    NotificationKind::Error,
                    cx,
                );
                None
            }
        }
    }

    pub(crate) fn handle_engine_action(&mut self, action: &str, cx: &mut Context<Self>) {
        use engine::{EngineEvent, EngineEventKind, EngineState};

        let tab_id = self
            .workspace
            .active_tab_id()
            .unwrap_or("tab-0")
            .to_owned();
        let Some((instance, engine_id, generation, summary)) =
            self.ensure_engine_host(&tab_id, cx)
        else {
            if action == "deep-analysis" {
                self.chrome.open_named_modal("deep-analysis");
                cx.notify();
            }
            if action == "analyze" || action == "start" || action == "deep-analysis" {
                self.board_model.engine_running = false;
                self.notify_action(
                    "Common.Error",
                    ui::i18n::t("Board.Analysis.NoEngineHint").to_owned(),
                    NotificationKind::Error,
                    cx,
                );
            }
            return;
        };
        let next_search_id = self
            .engine_bridge
            .model()
            .host(&tab_id, &instance)
            .map(|host| host.last_search_id.saturating_add(1))
            .unwrap_or(1);
        let searching = self
            .engine_bridge
            .model()
            .host(&tab_id, &instance)
            .is_some_and(|host| host.is_searching());
        let owner_tag = {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            (tab_id.as_str(), instance.as_str()).hash(&mut hasher);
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
                        Self::engine_limits(&summary),
                    );
                    let _ = handle.analyze(engine_id, request);
                }
                let _ = self
                    .engine_bridge
                    .model_mut()
                    .begin_search(&tab_id, &instance, next_search_id);
                let _ = self.engine_bridge.apply(&EngineEvent {
                    engine_id,
                    generation,
                    search_id: Some(next_search_id),
                    kind: EngineEventKind::StateChanged(EngineState::Searching),
                });
                self.board_model.engine_running = true;
                let label = ui::i18n::t("Workbench.DeepAnalysis").to_owned();
                self.chrome.last_action = Some(label.clone());
                cx.notify();
            }
            "start" | "analyze" | "threat-check" => {
                if let Some(handle) = &supervisor {
                    let request = engine::SearchRequest::new(
                        next_search_id,
                        owner_tag,
                        self.board_model.current_fen(),
                        Self::engine_limits(&summary),
                    );
                    let _ = handle.analyze(engine_id, request);
                }
                let _ = self
                    .engine_bridge
                    .model_mut()
                    .begin_search(&tab_id, &instance, next_search_id);
                let _ = self.engine_bridge.apply(&EngineEvent {
                    engine_id,
                    generation,
                    search_id: Some(next_search_id),
                    kind: EngineEventKind::StateChanged(EngineState::Searching),
                });
                self.board_model.engine_running = true;
                self.board_model.engine_name = Some(summary.name.clone());
                let label = match action {
                    "threat-check" => ui::i18n::t("Workbench.ThreatCheck").to_owned(),
                    "analyze" => ui::i18n::t("Workbench.Analysis").to_owned(),
                    _ => ui::i18n::t("Workbench.StartStopEngine").to_owned(),
                };
                self.chrome.last_action = Some(label.clone());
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
                    kind: EngineEventKind::Failed(engine::ExitReason::UserKill),
                });
                let label = ui::i18n::t("Workbench.Engine").to_owned();
                self.chrome.last_action = Some(format!(
                    "{}: {}",
                    label,
                    ui::i18n::t("Common.Stop")
                ));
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
        self.sync_board_controls();
    }

    fn handle_board_dock_action(&mut self, action: BoardDockAction, cx: &mut Context<Self>) {
        match action {
            BoardDockAction::SelectTab(tab) => {
                self.notation_dock_tab = tab;
                hosts::set_notation_dock_tab(tab);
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
            BoardPanelAction::SelectDockTab(tab) => { self.notation_dock_tab = tab; hosts::set_notation_dock_tab(tab); }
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
                self.chrome.last_action = Some(ui::i18n::t("Board.Tabs.Practice").to_owned());
                self.run_command(ShellCommand::SetBoardDock(NotationDockTab::Practice), window, cx);
            }
            KeyAction::AnalysisTab => {
                self.chrome.last_action = Some(ui::i18n::t("Board.Tabs.Analysis").to_owned());
                self.run_command(ShellCommand::SetBoardDock(NotationDockTab::Notation), window, cx);
            }
            KeyAction::DatabaseTab => {
                self.chrome.last_action = Some(ui::i18n::t("Board.Tabs.Database").to_owned());
                self.run_command(ShellCommand::SetBoardDock(NotationDockTab::Database), window, cx);
            }
            KeyAction::AnnotateTab => {
                self.chrome.last_action = Some(ui::i18n::t("Board.Tabs.Annotate").to_owned());
                self.run_command(ShellCommand::BoardDock(BoardDockAction::SelectTab(NotationDockTab::Annotate)), window, cx);
            }
            KeyAction::InfoTab => {
                self.chrome.last_action = Some(ui::i18n::t("Board.Tabs.Info").to_owned());
                self.run_command(ShellCommand::BoardDock(BoardDockAction::SelectTab(NotationDockTab::Info)), window, cx);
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
                if self.workspace.select_tab_number(idx + 1) {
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
        if let Route::DatabaseDetail { database_id } = &route {
            let raw = serde_json::json!({
                "state": { "database": { "title": database_id } },
                "version": 0
            })
            .to_string();
            if self.session.set_database_view_json(raw) {
                self.schedule_session_save(cx);
            }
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
        self.ribbon_menu = None;
        match command {
            ShellCommand::Ribbon(ribbon) => self.handle_ribbon_command(ribbon, window, cx),
            ShellCommand::Navigate(path) => self.navigate(Route::from_path(path), cx),
            ShellCommand::NewAnalysis => self.new_analysis_tab(cx),
            ShellCommand::NewGame => {
                self.new_game_with_variant(chess_core::Variant::Standard, cx);
            }
            ShellCommand::PositionSetup => {
                let name = ui::i18n::t("Workbench.PositionSetup").to_owned();
                self.workspace.create_tab(TabType::Analysis, name);
                self.sync_workspace_session(cx);
                self.notation_dock_tab = NotationDockTab::Info;
                hosts::set_notation_dock_tab(NotationDockTab::Info);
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
                self.sync_sound_preferences();
                self.apply_board_view_options(cx);
                self.persist_settings(cx);
                cx.notify();
            }
            ShellCommand::CycleStringSetting(key, values, default) => {
                let current = self
                    .settings
                    .settings()
                    .get_string(key)
                    .unwrap_or_else(|| default.to_owned());
                let next = values
                    .iter()
                    .position(|value| *value == current)
                    .map(|index| values[(index + 1) % values.len()])
                    .unwrap_or(default);
                self.settings
                    .settings_mut()
                    .set(key, serde_json::Value::String(next.to_owned()));
                self.apply_board_view_options(cx);
                self.sync_sound_preferences();
                self.persist_settings(cx);
                cx.notify();
            }
            ShellCommand::AdjustSoundVolume(delta) => {
                let current = self.settings.settings().get_f64("sound-volume").unwrap_or(0.8);
                let next = (current + f64::from(delta) / 20.0).clamp(0.0, 1.0);
                self.settings
                    .settings_mut()
                    .set("sound-volume", serde_json::json!(next));
                self.sync_sound_preferences();
                self.persist_settings(cx);
                cx.notify();
            }
            ShellCommand::SetSoundCollection(collection) => {
                self.settings
                    .settings_mut()
                    .set("sound-collection", serde_json::Value::String(collection));
                self.sync_sound_preferences();
                self.persist_settings(cx);
                cx.notify();
            }
            ShellCommand::SetPieceSet(set) => {
                self.settings
                    .settings_mut()
                    .set("piece-set-v3", serde_json::Value::String(set));
                self.settings
                    .settings_mut()
                    .set("is-3d", serde_json::Value::Bool(false));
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
                        self.updater_ui.refresh_channel();
                        self.updater_ui.status =
                            super::tools_bridge::UpdaterUiStatus::Checking;
                        self.updater_rx = Some(
                            crate::gpui_app::online_bridge::spawn_check_update(),
                        );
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
                self.persist_active_tab_session(cx);
                if self.workspace.select_tab(&id) {
                    self.restore_active_tab_session(cx);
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
                if name.is_empty() {
                    let current = self
                        .workspace
                        .tabs()
                        .iter()
                        .find(|t| t.value == id)
                        .map(|t| t.name.clone())
                        .unwrap_or_default();
                    self.renaming_tab_id = Some(id);
                    self.tab_rename_draft = current.clone();
                    self.command_palette_open = true;
                    self.command_palette_input.update(cx, |input, cx| {
                        input.set_value(current, window, cx);
                    });
                    cx.notify();
                } else if self.workspace.rename_tab(&id, name) {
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
                self.ribbon_menu = None;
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
                hosts::set_notation_dock_tab(tab);
                self.navigate(Route::Workbench, cx);
            }
            ShellCommand::BoardDock(action) => {
                self.handle_board_dock_action(action, cx);
            }
            ShellCommand::CommandPaletteSubmit => {
                self.execute_command_palette(cx);
            }
            ShellCommand::StartUpdateDownload => {
                if let Some((update, path)) = self.downloaded_update.clone() {
                    self.updater_ui.status = super::tools_bridge::UpdaterUiStatus::Installing;
                    match crate::gpui_app::online_bridge::install_and_relaunch_update(
                        &update,
                        &path,
                        self.platform,
                    ) {
                        Ok(true) => {
                            self.updater_ui.status = super::tools_bridge::UpdaterUiStatus::Installing;
                        }
                        Ok(false) => {}
                        Err(err) => {
                            self.downloaded_update = Some((update, path));
                            self.updater_ui.status = super::tools_bridge::UpdaterUiStatus::Error(err);
                        }
                    }
                } else if let Some(update) = self.pending_update.clone() {
                    let file_name = update
                        .url
                        .rsplit('/')
                        .next()
                        .filter(|name| !name.is_empty())
                        .unwrap_or("update.bin")
                        .to_owned();
                    let path = self
                        .settings
                        .resolved_paths()
                        .dirs
                        .app_data
                        .join("updates")
                        .join(file_name);
                    self.update_download_rx = Some(
                        crate::gpui_app::online_bridge::spawn_download_update(update, path),
                    );
                    self.updater_ui.status =
                        super::tools_bridge::UpdaterUiStatus::Downloading { percent: 0 };
                }
                cx.notify();
            }
        }
    }

    fn handle_ribbon_command(
        &mut self,
        command: RibbonCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ribbon_menu = None;
        match command {
            RibbonCommand::Navigate(path) => self.navigate(Route::from_path(path), cx),
            RibbonCommand::NewAnalysis => self.new_analysis_tab(cx),
            RibbonCommand::NewGame => {
                self.new_game_with_variant(chess_core::Variant::Standard, cx)
            }
            RibbonCommand::NewGameVariant(key) => {
                let variant = chess_core::Variant::from_name(key).unwrap_or_default();
                self.new_game_with_variant(variant, cx);
            }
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
            RibbonCommand::EngineAction(action) => {
                self.run_command(ShellCommand::EngineAction(action), window, cx)
            }
            RibbonCommand::FileAction(action) => self.handle_file_action(action, cx),
            RibbonCommand::SetCoordinateStyle(style) => {
                self.settings.settings_mut().set(
                    "coordinates",
                    serde_json::Value::String(style.to_owned()),
                );
                self.apply_board_view_options(cx);
                self.persist_settings(cx);
                self.chrome.last_action = Some(format!(
                    "{}: {}",
                    ui::i18n::t("Workbench.Coordinates"),
                    ui::i18n::t(match style {
                        "off" => "Workbench.Coordinates.Off",
                        "all" => "Workbench.Coordinates.AllSquares",
                        _ => "Workbench.Coordinates.Edge",
                    })
                ));
                cx.notify();
            }
            RibbonCommand::SetSetting(name, value) => {
                self.settings
                    .settings_mut()
                    .set(name, serde_json::Value::String(value.to_owned()));
                self.persist_settings(cx);
                self.chrome.last_action = Some(format!("{name}: {value}"));
                cx.notify();
            }
            RibbonCommand::SetBoardImage(file) => {
                self.settings.settings_mut().set(
                    "board-image-v3",
                    serde_json::Value::String(file.to_owned()),
                );
                self.settings
                    .settings_mut()
                    .set("is-3d", serde_json::Value::Bool(false));
                self.apply_board_view_options(cx);
                self.persist_settings(cx);
                self.chrome.last_action = Some(format!(
                    "{}: {file}",
                    ui::i18n::t("Workbench.BoardColorPresets")
                ));
                cx.notify();
            }
            RibbonCommand::SetPieceSet(set) => {
                self.settings.settings_mut().set(
                    "piece-set-v3",
                    serde_json::Value::String(set.to_owned()),
                );
                self.settings
                    .settings_mut()
                    .set("is-3d", serde_json::Value::Bool(false));
                self.apply_board_view_options(cx);
                self.persist_settings(cx);
                self.chrome.last_action = Some(format!(
                    "{}: {set}",
                    ui::i18n::t("Workbench.PieceSets2D")
                ));
                cx.notify();
            }
            RibbonCommand::CycleCoachThreshold => {
                const STEPS: [i32; 7] = [30, 50, 80, 100, 150, 200, 300];
                let next = STEPS
                    .iter()
                    .copied()
                    .find(|step| *step > self.coach_threshold_cp)
                    .unwrap_or(STEPS[0]);
                self.coach_threshold_cp = next;
                self.chrome.last_action =
                    Some(format!("{}: {next} cp", ui::i18n::t("Annotate.Mistake")));
                cx.notify();
            }
            RibbonCommand::ApplyThemePreset(name) => {
                match name {
                    "midnight" => {
                        self.settings.settings_mut().set(
                            "accent-color",
                            serde_json::Value::String("#4c93e6".to_owned()),
                        );
                        self.apply_color_scheme(ColorScheme::Dark, cx);
                    }
                    "sepia" => {
                        self.settings.settings_mut().set(
                            "accent-color",
                            serde_json::Value::String("#b7791f".to_owned()),
                        );
                        self.apply_color_scheme(ColorScheme::Light, cx);
                    }
                    _ => {
                        self.settings.settings_mut().remove("accent-color");
                        let scheme = self.theme.scheme;
                        self.apply_color_scheme(scheme, cx);
                    }
                }
                self.settings.settings_mut().set(
                    "theme-preset",
                    serde_json::Value::String(name.to_owned()),
                );
                self.persist_settings(cx);
                self.chrome.last_action = Some(format!(
                    "{}: {name}",
                    ui::i18n::t("Workbench.Presets")
                ));
                cx.notify();
            }
            RibbonCommand::SetAccentTheme(hex) => {
                if Color::parse_hex(hex).is_ok() {
                    self.settings.settings_mut().set(
                        "accent-color",
                        serde_json::Value::String(hex.to_owned()),
                    );
                    let scheme = self.theme.scheme;
                    self.apply_color_scheme(scheme, cx);
                    self.chrome.last_action = Some(format!(
                        "{}: {hex}",
                        ui::i18n::t("Settings.Appearance.AccentColor")
                    ));
                    cx.notify();
                }
            }
        }
    }

    fn apply_color_scheme(&mut self, scheme: ColorScheme, cx: &mut Context<Self>) {
        let accent = self
            .settings
            .settings()
            .get_string("accent-color")
            .and_then(|hex| Color::parse_hex(&hex).ok());
        self.theme = match scheme {
            ColorScheme::Light => ThemeTokens::light(),
            ColorScheme::Dark => ThemeTokens::dark(),
        }
        .with_accent(accent);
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
        self.on_tab_removed(id, cx);
        self.sync_workspace_session(cx);
        cx.notify();
    }

    fn close_other_tabs(&mut self, cx: &mut Context<Self>) {
        let Some(active) = self.workspace.active_tab_id().map(str::to_owned) else {
            return;
        };
        let result = self.workspace.close_other_tabs(&active, false);
        for id in &result.closed {
            self.on_tab_removed(id, cx);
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
            if self.ribbon_menu.is_some() {
                self.ribbon_menu = None;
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
        let is_repertoire = self.workspace.active_tab().is_some_and(|tab| {
            tab.game_origin
                .file()
                .is_some_and(|file| file.metadata.kind == crate::tabs::FileType::Repertoire)
        });
        let context = KeyContext {
            route_is_workbench: self.navigation.is_board_route(),
            active_tab: self.workspace.active_tab().map(|tab| tab.kind),
            is_repertoire,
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

fn parse_tree_snapshot(raw: &str) -> Option<(chess_core::GameTree, usize)> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    let pgn = value
        .pointer("/state/pgn")
        .or_else(|| value.get("pgn"))
        .and_then(|v| v.as_str())?;
    let games = chess_core::pgn::parse_pgn(pgn).ok()?;
    let tree = games.into_iter().next()?;
    let move_cursor = value
        .pointer("/state/moveCursor")
        .or_else(|| value.get("moveCursor"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as usize;
    Some((tree, move_cursor))
}

fn parse_training_snapshot(raw: &str) -> Option<screens::training::TrainingModeId> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    let mode = value
        .pointer("/state/mode")
        .or_else(|| value.get("mode"))
        .and_then(|v| v.as_str())?;
    screens::training::TrainingModeId::from_storage_key(mode)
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
    let side = (metrics.controls.title_bar_height() - 4.0).max(20.0);
    let hover_bg = rgba(tokens.hover);
    let scale = metrics.scale();
    gpui_ui::h_flex()
        .id(id)
        .flex_none()
        .size(px(side))
        .items_center()
        .justify_center()
        .rounded(px(tokens.radii.sm))
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .child(
            gpui_ui::text(glyph, TextRole::Body, scale, tokens.ink)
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
    let hover_bg = rgba(tokens.accent_soft);
    let hover_fg = rgba(tokens.accent_ink);
    let scale = metrics.scale();
    gpui_ui::h_flex()
        .id(id)
        .h(px(metrics.controls.menu_item_height()))
        .px(px(metrics.spacing.md.max(padding.left)))
        .gap(px(metrics.controls.menu_item_icon_gap()))
        .rounded(px(tokens.radii.sm))
        .font_sans()
        .text_size(px(metrics.typography.px(TextRole::BodyLarge)))
        .text_aero(tokens.ink)
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg).text_color(hover_fg))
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

fn ribbon_geometry(metrics: &LayoutMetrics) -> (f32, f32, f32, f32) {
    let factor = metrics.typography.scale.factor();
    let row_h = metrics.controls.ribbon_small_height();
    let body_h = (row_h * 3.0 + 4.0 * factor).max(84.0 * factor);
    let label_size = 12.0 * factor;
    let group_pad = metrics.controls.ribbon_group_padding();
    let group_height = group_pad.top
        + body_h
        + 4.0 * factor
        + label_size * 1.25
        + group_pad.bottom;
    let panel_pad = metrics.controls.ribbon_panel_padding();
    let panel_height = (group_height + panel_pad.top + panel_pad.bottom)
        .max(metrics.controls.ribbon_panel_min_height());
    (body_h, label_size, group_height, panel_height)
}

fn ribbon_menu_row(
    id: (&'static str, usize),
    label: SharedString,
    icon_key: Option<&'static str>,
    checked: bool,
    command: ShellCommand,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    entity: &Entity<ShellView>,
) -> Stateful<Div> {
    let factor = metrics.typography.scale.factor();
    let hover_bg = rgba(tokens.hover);
    let hover_fg = rgba(tokens.accent_ink);
    let click_entity = entity.clone();
    gpui_ui::h_flex()
        .id(id)
        .w_full()
        .h(px(metrics.controls.menu_item_height()))
        .px(px(metrics.spacing.md.max(metrics.controls.menu_item_padding().left)))
        .gap(px(metrics.controls.menu_item_icon_gap()))
        .rounded(px(tokens.radii.sm))
        .font_sans()
        .text_size(px(metrics.typography.px(TextRole::Body)))
        .text_aero(tokens.ink)
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg).text_color(hover_fg))
        .on_click(move |_, window, cx| {
            let command = command.clone();
            click_entity.update(cx, |this, cx| {
                this.ribbon_menu = None;
                this.run_command(command, window, cx);
            });
        })
        .children(
            icon_key.map(|key| super::ribbon_icons::render_ribbon_icon(key, 15.0 * factor, tokens)),
        )
        .child(div().flex_1().min_w_0().truncate().child(label))
        .when(checked, |el| {
            el.child(
                div()
                    .flex_none()
                    .font_sans()
                    .text_size(px(metrics.typography.px(TextRole::Caption)))
                    .text_aero(tokens.accent_ink)
                    .child("✓"),
            )
        })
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
                .border_color(rgba(tokens.border_subtle))
                .cursor_pointer()
                .hover(move |style| style.bg(rgba(tokens.hover)))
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

        let quick_size = (metrics.controls.title_bar_height() - 4.0).max(20.0);
        let quick_icon_size = (quick_size * 0.68).max(14.0);
        let quick = |id: &'static str,
                     _glyph: &'static str,
                     label_key: &'static str,
                     action: KeyAction| {
            let hover_bg = rgba(tokens.hover);
            let button = gpui_ui::h_flex()
                .id(id)
                .flex_none()
                .size(px(quick_size))
                .items_center()
                .justify_center()
                .rounded(px(tokens.radii.sm))
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg))
                .child(super::ribbon_icons::render_ribbon_icon(
                    label_key,
                    quick_icon_size,
                    tokens,
                ))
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
            .flex_1()
            .min_w_0()
            .h_full()
            .items_center()
            .justify_center()
            .child(
                text_el(PRODUCT_NAME, TextRole::Label, scale, tokens.ink_muted)
                    .font_weight(FontWeight::MEDIUM)
                    .truncate(),
            );

        let hover_bg = rgba(tokens.hover);
        let hover_fg = rgba(tokens.ink);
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
                .text_aero(tokens.ink_muted)
                .font_sans()
                .text_size(px(metrics.typography.px(TextRole::Body)))
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg).text_color(hover_fg))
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
                .text_aero(tokens.ink_muted)
                .font_sans()
                .text_size(px(metrics.typography.px(TextRole::Body)))
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg).text_color(hover_fg))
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
                .text_aero(tokens.ink_muted)
                .font_sans()
                .text_size(px(metrics.typography.px(TextRole::BodyLarge)))
                .font_weight(FontWeight::MEDIUM)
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
            .border_b_1()
            .border_color(rgba(tokens.border_subtle))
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

    fn ribbon_toggle_is_checked(&self, command: RibbonCommand) -> bool {
        match command {
            RibbonCommand::ToggleStatusBar => self.chrome.show_status_bar,
            RibbonCommand::TogglePane(name) => match name {
                "clocks" => self.chrome.pane_clocks,
                "game-setup-notation" => self.chrome.pane_game_setup_notation,
                "moves-controls" => self.chrome.pane_moves_controls,
                "material" => self.chrome.pane_material,
                "eval-chart" => self.chrome.pane_eval_chart,
                "eval-bar" => self.chrome.pane_eval_bar,
                "analysis-board" => self.chrome.pane_analysis_board,
                _ => false,
            },
            RibbonCommand::ToggleSetting(name) => match name {
                "board-sounds" => self.chrome.board_sounds,
                "always-promote-queen" => self.chrome.always_promote_queen,
                "board-2d" => self.chrome.board_2d,
                "board-3d" => !self.chrome.board_2d,
                "auto-flip-board" => self.chrome.auto_flip_board,
                "engine-arrows" => self.chrome.engine_arrows,
                "threat-overlay" => self.chrome.threat_overlay,
                "coach-watching" => self.chrome.coach_watching,
                "dynamic-hints" => self.chrome.dynamic_hints,
                "spy-overlay" => self.chrome.spy_overlay,
                "opening-hints" => self.chrome.opening_hints,
                "threatened-squares" => self.chrome.threatened_squares,
                "show-plans" => self.chrome.show_plans,
                _ => false,
            },
            _ => false,
        }
    }

    fn ribbon_display_label(&self, label_key: &'static str) -> String {
        match label_key {
            "Workbench.Board3D" => ui::i18n::t(if self.chrome.board_2d {
                "Workbench.Board3D"
            } else {
                "Workbench.Board2D"
            })
            .to_owned(),
            "Workbench.Threat" => ui::i18n::t(if self.chrome.threat_overlay {
                "Workbench.HideThreat"
            } else {
                "Workbench.Threat"
            })
            .to_owned(),
            "Workbench.HideEvalBar" => ui::i18n::t(if self.chrome.pane_eval_bar {
                "Workbench.HideEvalBar"
            } else {
                "Workbench.ShowEvalBar"
            })
            .to_owned(),
            "Workbench.LightTheme" => ui::i18n::t(if self.theme.scheme == ColorScheme::Dark {
                "Workbench.LightTheme"
            } else {
                "Workbench.DarkTheme"
            })
            .to_owned(),
            "Coach.Threshold" => format!(
                "{}: {} cp",
                ui::i18n::t("Annotate.Mistake"),
                self.coach_threshold_cp
            ),
            _ => ui::i18n::t(label_key).to_owned(),
        }
    }

    fn ribbon_display_icon_key(&self, item: &RibbonItemDef) -> &'static str {
        if item.label_key == "Workbench.Board3D" && !self.chrome.board_2d {
            "Workbench.Board2D"
        } else {
            item.icon_key
        }
    }

    fn ribbon_item_is_active(&self, item: &RibbonItemDef) -> bool {
        match item.command {
            RibbonCommand::ToggleSetting(name) => {
                if matches!(name, "board-2d" | "board-3d") {
                    return !self.chrome.board_2d;
                }
                return self.ribbon_toggle_is_checked(item.command);
            }
            RibbonCommand::TogglePane(_) | RibbonCommand::ToggleStatusBar => {
                return self.ribbon_toggle_is_checked(item.command);
            }
            _ => {}
        }
        match item.label_key {
            "Workbench.InfiniteAnalysis" => self
                .workspace
                .active_tab()
                .is_some_and(|tab| tab.kind == TabType::Analysis),
            "Workbench.BlitzGame" => self.active_tab_matches_label("Workbench.BlitzGame"),
            "Workbench.LongGame" => self.active_tab_matches_label("Workbench.LongGame"),
            "Workbench.CustomTime" => self.active_tab_matches_label("Workbench.CustomTime"),
            "Workbench.Board3D" => !self.chrome.board_2d,
            "Workbench.GoStop" | "Workbench.StartStopEngine" => self.board_model.engine_running,
            "Workbench.ExplainMoves" => matches!(
                &self.chrome.modal,
                Some(ShellModal::Named { id, .. }) if *id == "explain-moves"
            ),
            "Workbench.AssistedCalculation" => matches!(
                &self.chrome.modal,
                Some(ShellModal::Named { id, .. }) if *id == "assisted-calculation"
            ),
            "Workbench.ThreatCheck" => self.chrome.threat_overlay,
            "Workbench.ToggleEngineArrows" => self.chrome.engine_arrows,
            _ => false,
        }
    }

    fn active_tab_matches_label(&self, label_key: &str) -> bool {
        let label = ui::i18n::t(label_key);
        self.workspace
            .active_tab()
            .is_some_and(|tab| tab.kind == TabType::Play && tab.name == label)
    }

    fn ribbon_menu_item_checked(&self, command: RibbonCommand) -> bool {
        let s = self.settings.settings();
        match command {
            RibbonCommand::SetCoordinateStyle(style) => {
                let current = s
                    .get_string("coordinates")
                    .unwrap_or_else(|| "inside".to_owned());
                current == style || (style == "outside" && current == "inside")
            }
            RibbonCommand::SetBoardImage(file) => {
                s.get_string("board-image-v3").unwrap_or_else(|| "aero-blue.svg".to_owned())
                    == file
            }
            RibbonCommand::SetPieceSet(set) => {
                s.get_string("piece-set-v3").unwrap_or_else(|| "merida".to_owned()) == set
            }
            RibbonCommand::SetSetting(name, value) => {
                s.get_string(name).as_deref() == Some(value)
            }
            RibbonCommand::ApplyThemePreset(name) => {
                s.get_string("theme-preset").unwrap_or_else(|| "default".to_owned()) == name
            }
            RibbonCommand::SetAccentTheme(hex) => s.get_string("accent-color").as_deref() == Some(hex),
            RibbonCommand::NewGameVariant(key) => self.board_model.variant().key() == key,
            RibbonCommand::ToggleSetting(_) | RibbonCommand::TogglePane(_) => {
                self.ribbon_toggle_is_checked(command)
            }
            _ => false,
        }
    }

    fn open_ribbon_dropdown(
        &mut self,
        item_key: &'static str,
        x: f32,
        cx: &mut Context<Self>,
    ) {
        self.open_menu = None;
        if self
            .ribbon_menu
            .as_ref()
            .is_some_and(|menu| menu.item_key == item_key)
        {
            self.ribbon_menu = None;
        } else {
            self.ribbon_menu = Some(RibbonMenuState { item_key, x });
        }
        cx.notify();
    }

    fn render_ribbon_dropdown(
        &self,
        menu: &RibbonMenuState,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        scale: FontScale,
        entity: &Entity<ShellView>,
    ) -> Div {
        let factor = metrics.typography.scale.factor();
        let is_pieces = matches!(
            menu.item_key,
            "Workbench.Pieces" | "Workbench.PieceSets2D" | "Workbench.PieceSets3D"
        );
        let width = if is_pieces {
            400.0 * factor
        } else if menu.item_key == "Workbench.NewGame" {
            280.0 * factor
        } else {
            215.0 * factor
        };
        let mut panel = gpui_ui::v_flex()
            .id("ribbon-dropdown")
            .occlude()
            .w(px(width))
            .p(px(4.0 * factor))
            .gap(px(2.0 * factor))
            .rounded(px(tokens.radii.md))
            .bg_aero(tokens.surface)
            .border_aero(tokens.border)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation());

        if is_pieces {
            let current = self
                .settings
                .settings()
                .get_string("piece-set-v3")
                .unwrap_or_else(|| "merida".to_owned());
            panel = panel.child(
                div()
                    .px(px(8.0 * factor))
                    .py(px(5.0 * factor))
                    .font_sans()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(metrics.typography.px(TextRole::Label)))
                    .text_aero(tokens.ink_muted)
                    .child(ui::i18n::t("Workbench.PieceSets2D")),
            );
            let sets = assets::list_piece_sets(false);
            for (row_index, chunk) in sets.chunks(2).enumerate() {
                let mut row = gpui_ui::h_flex()
                    .w_full()
                    .gap(px(4.0 * factor))
                    .items_stretch();
                for (col_index, set) in chunk.iter().enumerate() {
                    let selected = *set == current;
                    let command = ShellCommand::SetPieceSet(set.clone());
                    let label = set.clone();
                    let click_entity = entity.clone();
                    let hover_bg = rgba(tokens.hover);
                    let hover_fg = rgba(tokens.accent_ink);
                    let row_btn = gpui_ui::h_flex()
                        .id((if col_index == 0 {
                            "ribbon-piece-left"
                        } else {
                            "ribbon-piece-right"
                        }, row_index))
                        .flex_1()
                        .min_w(px(0.0))
                        .h(px(metrics.controls.menu_item_height()))
                        .px(px(10.0 * factor))
                        .gap(px(6.0 * factor))
                        .items_center()
                        .rounded(px(tokens.radii.sm))
                        .border_1()
                        .border_color(rgba(if selected {
                            tokens.accent_border
                        } else {
                            tokens.border_subtle
                        }))
                        .bg_aero(if selected {
                            tokens.accent_soft
                        } else {
                            tokens.surface
                        })
                        .font_sans()
                        .text_size(px(metrics.typography.px(TextRole::Compact)))
                        .text_aero(if selected {
                            tokens.accent_ink
                        } else {
                            tokens.ink
                        })
                        .cursor_pointer()
                        .hover(move |style| style.bg(hover_bg).text_color(hover_fg))
                        .on_click(move |_, window, cx| {
                            let command = command.clone();
                            click_entity.update(cx, |this, cx| {
                                this.ribbon_menu = None;
                                this.run_command(command, window, cx);
                            });
                        })
                        .child(div().flex_1().min_w_0().truncate().child(label));
                    row = row.child(row_btn);
                }
                panel = panel.child(row);
            }
            let add_entity = entity.clone();
            panel = panel.child(
                gpui_ui::h_flex()
                    .id("ribbon-piece-add")
                    .w_full()
                    .h(px(metrics.controls.menu_item_height()))
                    .px(px(10.0 * factor))
                    .items_center()
                    .justify_center()
                    .gap(px(5.0 * factor))
                    .mt(px(4.0 * factor))
                    .rounded(px(tokens.radii.sm))
                    .bg_aero(tokens.accent_soft)
                    .text_aero(tokens.accent_ink)
                    .font_sans()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(metrics.typography.px(TextRole::Compact)))
                    .cursor_pointer()
                    .on_click(move |_, window, cx| {
                        add_entity.update(cx, |this, cx| {
                            this.ribbon_menu = None;
                            this.run_command(
                                ShellCommand::OpenNamedModal("piece-sets"),
                                window,
                                cx,
                            );
                        });
                    })
                    .child(format!("+ {}", ui::i18n::t("Workbench.AddPieceDesign"))),
            );
            return div().child(panel);
        }

        let items = ribbon_dropdown(menu.item_key);
        for (index, item) in items.iter().enumerate() {
            let checked = self.ribbon_menu_item_checked(item.command);
            panel = panel.child(ribbon_menu_row(
                ("ribbon-menu-row", index),
                ui::i18n::t(item.label_key).to_owned().into(),
                Some(item.icon_key),
                checked,
                ShellCommand::Ribbon(item.command),
                tokens,
                metrics,
                entity,
            ));
        }
        let _ = scale;
        div().child(panel)
    }

    fn render_ribbon(
        &mut self,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        _scale: FontScale,
        viewport_w: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let shared = self.entity(cx);
        let factor = metrics.typography.scale.factor();
        let (group_body_height, group_label_size, group_height, panel_height) =
            ribbon_geometry(metrics);
        let tab_pad = metrics.controls.ribbon_tab_padding();
        let mut tabs_row = gpui_ui::h_flex()
            .relative()
            .w_full()
            .h(px(metrics.controls.ribbon_tabs_height()))
            .items_end()
            .gap(px(3.0 * factor))
            .px(px(10.0 * factor))
            .bg_aero(tokens.chrome)
            .border_b_1()
            .border_color(rgba(tokens.border));

        for tab in RibbonTab::ALL {
            let label = ui::i18n::t(tab.label_key()).to_owned();
            let active = self.chrome.active_ribbon == tab;
            let hover_bg = rgba(if active { tokens.surface } else { tokens.hover });
            let mut element = gpui_ui::h_flex()
                .id(tab.id())
                .flex_none()
                .h(px(metrics.controls.ribbon_tab_height()))
                .px(px(tab_pad.left))
                .rounded_t(px(tokens.radii.sm))
                .border_1()
                .border_b_0()
                .border_color(rgba(if active {
                    tokens.accent
                } else {
                    Color::rgba(0, 0, 0, 0.0)
                }))
                .bg_aero(if active {
                    tokens.surface
                } else {
                    Color::rgba(0, 0, 0, 0.0)
                })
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
        let tabs_count = format!(
            "{} ▾",
            ui::i18n::t_with("Workbench.TabsCount", &[("count", count.as_str())])
        );
        let style_btn = |id: &'static str,
                         text: String,
                         open: bool,
                         command: ShellCommand| -> Stateful<Div> {
            let hover_bg = rgba(tokens.hover);
            let border = if open {
                rgba(tokens.accent_border)
            } else {
                gpui::rgba(0x0000_0000)
            };
            gpui_ui::h_flex()
                .id(id)
                .flex_none()
                .h(px(metrics.controls.ribbon_style_button_height()))
                .px(px(11.0 * factor))
                .mr(px(2.0 * factor))
                .gap(px(5.0 * factor))
                .items_center()
                .rounded(px(tokens.radii.sm))
                .border_1()
                .border_color(border)
                .bg_aero(if open { tokens.accent_soft } else { Color::rgba(0, 0, 0, 0.0) })
                .text_aero(if open { tokens.accent_ink } else { tokens.ink_muted })
                .font_sans()
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(metrics.typography.px(TextRole::Compact)))
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg).text_color(rgba(tokens.ink)))
                .on_click(command_click(shared.clone(), command))
                .child(text)
        };
        let open_tabs = with_tooltip(
            style_btn(
                "ribbon-open-tabs",
                tabs_count,
                self.open_menu == Some(OpenMenu::OpenTabs),
                ShellCommand::ToggleMenu(OpenMenu::OpenTabs),
            ),
            ui::i18n::t("Common.OpenTabs").into(),
        );
        let style = with_tooltip(
            style_btn(
                "ribbon-style",
                format!("{} ▾", ui::i18n::t("Workbench.Style")),
                self.open_menu == Some(OpenMenu::Style),
                ShellCommand::ToggleMenu(OpenMenu::Style),
            ),
            ui::i18n::t("Workbench.WorkbenchStyle").into(),
        );
        let help_hover = rgba(tokens.hover);
        let help = with_tooltip(
            gpui_ui::h_flex()
                .id("ribbon-help")
                .flex_none()
                .size(px(22.0 * factor))
                .items_center()
                .justify_center()
                .ml(px(2.0 * factor))
                .rounded(px(11.0 * factor))
                .border_1()
                .border_color(rgba(tokens.border))
                .bg_aero(tokens.surface)
                .text_aero(tokens.ink_muted)
                .font_sans()
                .font_weight(FontWeight::BOLD)
                .text_size(px(11.0 * factor))
                .cursor_pointer()
                .hover(move |s| s.bg(help_hover).text_color(rgba(tokens.ink)))
                .on_click(command_click(shared.clone(), ShellCommand::About))
                .child("?"),
            ui::i18n::t("Menu.Application.About").into(),
        );
        let collapsed = self.chrome.ribbon_collapsed;
        let collapse_hover = rgba(tokens.hover);
        let collapse = with_tooltip(
            gpui_ui::h_flex()
                .id("ribbon-collapse")
                .flex_none()
                .size(px(22.0 * factor))
                .items_center()
                .justify_center()
                .ml(px(3.0 * factor))
                .rounded(px(tokens.radii.sm))
                .text_aero(tokens.ink_muted)
                .font_sans()
                .text_size(px(11.0 * factor))
                .cursor_pointer()
                .hover(move |s| s.bg(collapse_hover).text_color(rgba(tokens.ink)))
                .on_click(command_click(shared.clone(), ShellCommand::ToggleRibbon))
                .child(if collapsed { "⌄" } else { "⌃" }),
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

        let mut ribbon = gpui_ui::v_flex()
            .relative()
            .flex_none()
            .w_full()
            .bg_aero(tokens.surface)
            .border_b_1()
            .border_color(rgba(tokens.border))
            .child(tabs_row);

        if !collapsed {
            let panel_pad = metrics.controls.ribbon_panel_padding();
            let group_pad = metrics.controls.ribbon_group_padding();
            let mut panel = gpui_ui::h_flex()
                .w_full()
                .min_h(px(panel_height))
                .pt(px(panel_pad.top))
                .pb(px(panel_pad.bottom))
                .px(px(panel_pad.left))
                .gap(px(0.0))
                .items_start()
                .overflow_hidden()
                .bg_aero(tokens.surface);
            let row_h = metrics.controls.ribbon_small_height();
            let small_icon_size = 16.0 * factor;
            let large_icon_size = 30.0 * factor;
            let active_border = rgba(tokens.accent_border);
            let hover_bg = rgba(tokens.hover);
            let hover_border = rgba(tokens.border);
            let clear_border = gpui::rgba(0x0000_0000);
            let groups = ribbon_groups(self.chrome.active_ribbon);
            let group_count = groups.len();
            let mut item_index = 0usize;
            for (group_index, group) in groups.iter().enumerate() {
                let mut body = gpui_ui::h_flex()
                    .h(px(group_body_height))
                    .items_center()
                    .gap(px(6.0 * factor));
                let mut compact_col: Option<gpui::Div> = None;
                let mut compact_kind: Option<RibbonItemKind> = None;
                let mut compact_count = 0usize;
                for item in group.items.iter() {
                    let label = self.ribbon_display_label(item.label_key);
                    let icon_key = self.ribbon_display_icon_key(item);
                    match item.kind {
                        RibbonItemKind::Large | RibbonItemKind::LargeDropdown => {
                            if let Some(col) = compact_col.take() {
                                body = body.child(col);
                            }
                            compact_kind = None;
                            compact_count = 0;
                            let active = self.ribbon_item_is_active(item);
                            if item.kind == RibbonItemKind::LargeDropdown {
                                let menu_width = if matches!(
                                    item.label_key,
                                    "Workbench.Pieces" | "Workbench.PieceSets2D"
                                ) {
                                    420.0 * factor
                                } else {
                                    240.0 * factor
                                };
                                let menu_key = item.label_key;
                                let mut top_btn = gpui_ui::h_flex()
                                    .id(("ribbon-item-top", item_index))
                                    .flex_1()
                                    .w_full()
                                    .justify_center()
                                    .items_center()
                                    .pt(px(4.0 * factor))
                                    .pb(px(2.0 * factor))
                                    .px(px(8.0 * factor))
                                    .cursor_pointer()
                                    .on_click(command_click(
                                        shared.clone(),
                                        ShellCommand::Ribbon(item.command),
                                    ))
                                    .child(super::ribbon_icons::render_ribbon_icon(
                                        icon_key,
                                        large_icon_size,
                                        tokens,
                                    ));
                                top_btn = with_tooltip(top_btn, label.clone().into());
                                let mut bottom_btn = gpui_ui::h_flex()
                                    .id(("ribbon-item-menu", item_index))
                                    .w_full()
                                    .flex_none()
                                    .justify_center()
                                    .items_center()
                                    .gap(px(2.0 * factor))
                                    .pt(px(2.0 * factor))
                                    .pb(px(4.0 * factor))
                                    .px(px(6.0 * factor))
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                                            let raw_x = f32::from(event.position.x) - 20.0 * factor;
                                            let max_x = (viewport_w - menu_width).max(8.0);
                                            let x = raw_x.clamp(8.0, max_x);
                                            this.open_ribbon_dropdown(menu_key, x, cx);
                                        }),
                                    )
                                    .child(
                                        div()
                                            .font_sans()
                                            .font_weight(if active {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::MEDIUM
                                            })
                                            .text_size(px(metrics.typography.px(TextRole::Compact)))
                                            .text_aero(if active {
                                                tokens.accent_ink
                                            } else {
                                                tokens.ink
                                            })
                                            .text_center()
                                            .child(label.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex_none()
                                            .font_sans()
                                            .text_size(px(10.0 * factor))
                                            .text_aero(tokens.ink_muted)
                                            .child("▾"),
                                    );
                                bottom_btn = with_tooltip(
                                    bottom_btn,
                                    ui::i18n::t_with(
                                        "Workbench.MoreOptions",
                                        &[("label", label.as_str())],
                                    )
                                    .into_owned()
                                    .into(),
                                );
                                let split = gpui_ui::v_flex()
                                    .id(("ribbon-item", item_index))
                                    .flex_none()
                                    .min_w(px(62.0 * factor))
                                    .max_w(px(108.0 * factor))
                                    .min_h(px(82.0 * factor))
                                    .rounded(px(tokens.radii.md))
                                    .border_1()
                                    .border_color(if active { active_border } else { clear_border })
                                    .bg_aero(if active { tokens.accent_soft } else { Color::rgba(0, 0, 0, 0.0) })
                                    .overflow_hidden()
                                    .hover(move |s| {
                                        if active {
                                            s
                                        } else {
                                            s.bg(hover_bg).border_color(hover_border)
                                        }
                                    })
                                    .child(top_btn)
                                    .child(
                                        div()
                                            .h(px(1.0))
                                            .mx(px(6.0 * factor))
                                            .bg_aero(tokens.border),
                                    )
                                    .child(bottom_btn);
                                body = body.child(split);
                            } else {
                                let button = gpui_ui::v_flex()
                                    .id(("ribbon-item", item_index))
                                    .flex_none()
                                    .min_w(px(74.0 * factor))
                                    .max_w(px(116.0 * factor))
                                    .min_h(px(82.0 * factor))
                                    .items_center()
                                    .justify_center()
                                    .gap(px(3.0 * factor))
                                    .pt(px(5.0 * factor))
                                    .pb(px(5.0 * factor))
                                    .px(px(6.0 * factor))
                                    .rounded(px(tokens.radii.sm))
                                    .border_1()
                                    .border_color(if active { active_border } else { clear_border })
                                    .bg_aero(if active { tokens.accent_soft } else { Color::rgba(0, 0, 0, 0.0) })
                                    .text_aero(if active { tokens.accent_ink } else { tokens.ink })
                                    .cursor_pointer()
                                    .hover(move |s| {
                                        if active {
                                            s
                                        } else {
                                            s.bg(hover_bg).border_color(hover_border)
                                        }
                                    })
                                    .on_click(command_click(
                                        shared.clone(),
                                        ShellCommand::Ribbon(item.command),
                                    ))
                                    .child(super::ribbon_icons::render_ribbon_icon(
                                        icon_key,
                                        large_icon_size,
                                        tokens,
                                    ))
                                    .child(
                                        div()
                                            .w_full()
                                            .max_w(px(100.0 * factor))
                                            .text_center()
                                            .font_sans()
                                            .font_weight(if active {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::MEDIUM
                                            })
                                            .text_size(px(metrics.typography.px(TextRole::Compact)))
                                            .text_aero(if active {
                                                tokens.accent_ink
                                            } else {
                                                tokens.ink
                                            })
                                            .child(label.clone()),
                                    );
                                body = body.child(with_tooltip(button, label.into()));
                            }
                        }
                        RibbonItemKind::Small | RibbonItemKind::Checkbox => {
                            if compact_col.is_none() || compact_kind != Some(item.kind) {
                                if let Some(col) = compact_col.take() {
                                    body = body.child(col);
                                }
                                compact_col = Some(
                                    gpui_ui::v_flex()
                                        .h(px(group_body_height))
                                        .justify_start()
                                        .gap(px(2.0 * factor)),
                                );
                                compact_kind = Some(item.kind);
                                compact_count = 0;
                            }
                            let is_check = item.kind == RibbonItemKind::Checkbox;
                            let active = !is_check && self.ribbon_item_is_active(item);
                            let row_btn = if is_check {
                                let checked = self.ribbon_toggle_is_checked(item.command);
                                let box_sz = 14.0 * factor;
                                gpui_ui::h_flex()
                                    .id(("ribbon-item", item_index))
                                    .h(px(row_h))
                                    .pl(px(4.0 * factor))
                                    .pr(px(5.0 * factor))
                                    .gap(px(6.0 * factor))
                                    .items_center()
                                    .rounded(px(tokens.radii.sm))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(hover_bg))
                                    .on_click(command_click(
                                        shared.clone(),
                                        ShellCommand::Ribbon(item.command),
                                    ))
                                    .child(
                                        div()
                                            .flex_none()
                                            .size(px(box_sz))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded(px(3.0 * factor))
                                            .border_1()
                                            .border_color(rgba(if checked {
                                                tokens.accent
                                            } else {
                                                tokens.border
                                            }))
                                            .bg_aero(if checked {
                                                tokens.accent
                                            } else {
                                                tokens.input
                                            })
                                            .font_sans()
                                            .text_size(px(10.0 * factor))
                                            .font_weight(FontWeight::BOLD)
                                            .text_aero(tokens.on_accent)
                                            .child(if checked { "✓" } else { "" }),
                                    )
                                    .child(
                                        div()
                                            .font_sans()
                                            .text_size(px(metrics.typography.px(TextRole::Compact)))
                                            .text_aero(tokens.ink)
                                            .whitespace_nowrap()
                                            .child(label.clone()),
                                    )
                            } else {
                                gpui_ui::h_flex()
                                    .id(("ribbon-item", item_index))
                                    .h(px(row_h))
                                    .pl(px(4.0 * factor))
                                    .pr(px(5.0 * factor))
                                    .gap(px(5.0 * factor))
                                    .items_center()
                                    .rounded(px(tokens.radii.sm))
                                    .border_1()
                                    .border_color(if active { active_border } else { clear_border })
                                    .bg_aero(if active { tokens.accent_soft } else { Color::rgba(0, 0, 0, 0.0) })
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(hover_bg))
                                    .on_click(command_click(
                                        shared.clone(),
                                        ShellCommand::Ribbon(item.command),
                                    ))
                                    .child(super::ribbon_icons::render_ribbon_icon(
                                        icon_key,
                                        small_icon_size,
                                        tokens,
                                    ))
                                    .child(
                                        div()
                                            .font_sans()
                                            .text_size(px(metrics.typography.px(TextRole::Compact)))
                                            .text_aero(if active {
                                                tokens.accent_ink
                                            } else {
                                                tokens.ink
                                            })
                                            .whitespace_nowrap()
                                            .child(label.clone()),
                                    )
                            };
                            let row_btn = with_tooltip(row_btn, label.into());
                            if let Some(col) = compact_col.take() {
                                compact_col = Some(col.child(row_btn));
                            }
                            compact_count += 1;
                            if compact_count >= 3 {
                                if let Some(col) = compact_col.take() {
                                    body = body.child(col);
                                }
                                compact_kind = None;
                                compact_count = 0;
                            }
                        }
                    }
                    item_index += 1;
                }
                if let Some(col) = compact_col.take() {
                    body = body.child(col);
                }
                let group_label = div()
                    .font_sans()
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(group_label_size))
                    .text_aero(tokens.ink_subtle)
                    .whitespace_nowrap()
                    .child(ui::i18n::t(group.label_key).to_owned());
                let mut group_el = gpui_ui::v_flex()
                    .flex_none()
                    .h(px(group_height))
                    .justify_between()
                    .pt(px(group_pad.top))
                    .pb(px(group_pad.bottom))
                    .px(px(group_pad.left))
                    .child(body)
                    .child(gpui_ui::h_flex().justify_center().child(group_label));
                if group_index + 1 < group_count {
                    group_el = group_el
                        .border_r_1()
                        .border_color(rgba(tokens.border_subtle));
                }
                panel = panel.child(group_el);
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
            let hover_bg = rgba(if active {
                tokens.surface
            } else {
                tokens.hover
            });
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
                    tokens.border
                } else {
                    tokens.chrome.with_alpha(0.0)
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
                        .font_weight(if active {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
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
                            .hover(move |style| {
                                style
                                    .bg(rgba(tokens.danger_soft))
                                    .text_color(rgba(tokens.danger))
                            })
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
                                text_el("×", TextRole::Body, scale, tokens.ink_muted)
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
            .border_color(rgba(tokens.border_subtle))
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
        let area = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden();

        if !self.navigation.is_board_route() && !self.fullscreen_board_mode {
            let page = self.render_page_pane(tokens, metrics, scale, viewport_w, viewport_h, cx);
            return area.child(page);
        }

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
        area.child(gpui_ui::v_flex().size_full().min_h_0().w_full().child(board))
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
            .size_full()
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
        &self,
        tokens: &ThemeTokens,
        metrics: &LayoutMetrics,
        scale: FontScale,
        shared: &Entity<ShellView>,
    ) -> Div {
        let mut panel = gpui_ui::adaptive_panel(tokens, metrics)
            .flex()
            .flex_col()
            .w_full()
            .h_full()
            .min_h_0()
            .p(px(metrics.spacing.xl))
            .gap(px(metrics.spacing.md))
            .child(text_el(ui::i18n::t("Home.Card.AnalysisBoard.Title"), TextRole::Heading, scale, tokens.ink).font_weight(FontWeight::BOLD))
            .child(text_el(ui::i18n::t("Home.Card.AnalysisBoard.Desc"), TextRole::Body, scale, tokens.ink_muted));

        let actions = gpui_ui::h_flex()
            .gap(px(metrics.spacing.sm))
            .child(styled_button("home-new-analysis", ui::i18n::t("Menu.File.NewAnalysis").into(), true, tokens, metrics).on_click(command_click(shared.clone(), ShellCommand::NewAnalysis)))
            .child(styled_button("home-open-file", ui::i18n::t("Menu.File.OpenFile").into(), false, tokens, metrics).on_click(command_click(shared.clone(), ShellCommand::FileAction("open"))))
            .child(styled_button("home-new-game", ui::i18n::t("Workbench.NewGame").into(), false, tokens, metrics).on_click(command_click(shared.clone(), ShellCommand::NewGame)));
        panel = panel.child(actions);

        let status_summary = if self.board_controls.analyzing {
            ui::i18n::t("Common.Loading").to_owned()
        } else if self.board_controls.can_take_back {
            ui::i18n::t("Board.Tabs.Analysis").to_owned()
        } else {
            ui::i18n::t("Common.Ready").to_owned()
        };
        panel = panel.child(value_row(tokens, metrics, ui::i18n::t("Common.Status"), status_summary, scale));
        panel = panel.child(text_el(ui::i18n::t("Home.RecentFiles.Title"), TextRole::Subhead, scale, tokens.ink).font_weight(FontWeight::SEMIBOLD));
        if self.recent_files.is_empty() {
            panel = panel.child(text_el(ui::i18n::t("Home.RecentFiles.NoRecentFiles"), TextRole::Body, scale, tokens.ink_muted));
        } else {
            for (idx, file) in self.recent_files.clone().iter().take(12).enumerate() {
                let path = file.path.clone();
                let name = file.name.clone();
                let due = file.due_positions;
                let due_label = if due > 0 { format!("{due}") } else { "—".to_owned() };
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
            .id("settings-nav-scroll")
            .w(px(nav_width))
            .flex_none()
            .h_full()
            .min_h_0()
            .overflow_y_scroll()
            .gap(px(metrics.spacing.xxs))
            .p(px(metrics.spacing.md))
            .rounded(px(tokens.radii.lg))
            .bg_aero(tokens.surface)
            .border_aero(tokens.border_subtle)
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
            let hover_bg = rgba(if active {
                tokens.accent_soft
            } else {
                tokens.hover
            });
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
                        tokens.surface.with_alpha(0.0)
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
                    .font_weight(if active {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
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
            .id("settings-content-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .rounded(px(tokens.radii.lg))
            .border_color(rgba(tokens.border_subtle))
            .p(px(metrics.spacing.xl))
            .gap(px(metrics.spacing.lg));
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
            .gap(px(metrics.spacing.md))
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
                ("show-dests", "Settings.PieceDest", "Settings.PieceDest.Desc", true),
                ("move-highlight", "Settings.MoveHighlight", "Settings.MoveHighlight.Desc", true),
                ("show-arrows", "Settings.Arrows", "Settings.Arrows.Desc", true),
                ("show-variation-arrows", "Settings.VariationArrows", "Settings.VariationArrows.Desc", false),
                ("snap-dests", "Settings.SnapArrows", "Settings.SnapArrows.Desc", true),
                ("show-consecutive-arrows", "Settings.ConsecutiveArrows", "Settings.ConsecutiveArrows.Desc", false),
                ("erase-drawables-on-click", "Settings.EraseDrawablesOnClick", "Settings.EraseDrawablesOnClick.Desc", false),
                ("auto-save", "Settings.AutoSave", "Settings.AutoSave.Desc", true),
                ("preview-board-on-hover", "Settings.PreviewBoard", "Settings.PreviewBoard.Desc", true),
                ("flip-board-after-move", "Settings.FlipBoardAfterMove", "Settings.FlipBoardAfterMove.Desc", false),
                ("auto-promote", "Settings.AutoPromotion", "Settings.AutoPromotion.Desc", true),
                ("board-scroll", "Settings.ScrollThroughMoves", "Settings.ScrollThroughMoves.Desc", true),
                ("is-3d", "Settings.Appearance.3DMode", "Settings.Appearance.3DMode.Desc", false),
            ],
            SettingsCategory::Inputs => &[
                ("move-input", "Settings.Inputs.TextInput", "Settings.Inputs.TextInput.Desc", false),
                ("spell-check", "Settings.Inputs.SpellCheck", "Settings.Inputs.SpellCheck.Desc", false),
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

        // Interactive string/setting rows using the v0.3.3 localStorage keys.
        let cycle_rows: Vec<(&'static str, &'static str, &'static str, &'static str, &'static [&'static str], &'static [&'static str])> = match category {
            SettingsCategory::Board => vec![
                ("Settings.MoveNotation", "Settings.MoveNotation.Desc", "letters", "symbols", &["symbols", "letters", "lan"], &["Settings.MoveNotation.Symbols", "Settings.MoveNotation.Letters", "Settings.MoveNotation.LAN"]),
                ("Settings.MoveMethod", "Settings.MoveMethod.Desc", "move-method", "both", &["both", "click", "drag"], &["Settings.MoveMethod.Both", "Settings.MoveMethod.Click", "Settings.MoveMethod.Drag"]),
                ("Settings.PieceAnimation", "Settings.PieceAnimation.Desc", "piece-animation", "normal", &["normal", "fast", "slow", "none"], &["Settings.PieceAnimation.Normal", "Settings.PieceAnimation.Fast", "Settings.PieceAnimation.Slow", "Settings.PieceAnimation.None"]),
                ("Settings.Coordinates", "Settings.Coordinates.Desc", "show-coordinates-v2", "no", &["no", "inside", "all"], &["Settings.Coordinates.None", "Settings.Coordinates.Edge", "Settings.Coordinates.All"]),
                ("Settings.MaterialDisplay", "Settings.MaterialDisplay.Desc", "material-display", "diff", &["none", "diff", "all"], &["Settings.MaterialDisplay.None", "Settings.MaterialDisplay.Diff", "Settings.MaterialDisplay.All"]),
                ("Settings.DefaultPanelTab", "Settings.DefaultPanelTab.Desc", "default-panel-tab-v2", "notation", &["notation", "analysis", "annotation", "info"], &["Board.Tabs.Notation", "Workbench.Analysis", "Board.Tabs.Annotate", "Board.Tabs.Info"]),
            ],
            SettingsCategory::Repertoire => vec![
                ("Settings.Repertoire.AutoDifficulty", "Settings.Repertoire.AutoDifficulty.Desc", "practice-auto-difficulty", "none", &["none", "standard", "essential", "deep", "custom"], &["Settings.Repertoire.AutoDifficulty.None", "Settings.Repertoire.Standard", "Settings.Repertoire.Essential", "Settings.Repertoire.Deep", "Settings.Repertoire.Custom"]),
            ],
            _ => vec![],
        };
        for (idx, (label_key, desc_key, setting_key, default, values, value_keys)) in cycle_rows.into_iter().enumerate() {
            let label = ui::i18n::t(label_key).to_owned();
            let current = self
                .settings
                .settings()
                .get_string(setting_key)
                .unwrap_or_else(|| default.to_owned());
            let value_label = values
                .iter()
                .position(|value| *value == current)
                .and_then(|index| value_keys.get(index))
                .map(|key| ui::i18n::t(key).to_owned())
                .unwrap_or_else(|| current.clone());
            if !query.is_empty()
                && !label.to_ascii_lowercase().contains(&query)
                && !current.to_ascii_lowercase().contains(&query)
                && !setting_key.contains(&query)
            {
                continue;
            }
            let control = styled_button(
                ("setting-cycle", idx + (category as usize) * 64),
                value_label.into(),
                false,
                tokens,
                metrics,
            )
            .on_click(command_click(
                entity.clone(),
                ShellCommand::CycleStringSetting(setting_key, values, default),
            ));
            rows.push(settings_row(
                label,
                ui::i18n::t(desc_key).to_owned(),
                div().child(control),
                tokens,
                metrics,
                scale,
            ));
        }

        // Sound controls (collection + volume) backed by v0.3.3 keys.
        if category == SettingsCategory::Sound {
            let current_collection = self
                .settings
                .settings()
                .get_string("sound-collection")
                .unwrap_or_else(|| "standard".to_owned());
            let collections = crate::resources::ResourcePaths::discover()
                .sound_dir
                .map(|dir| sound_player::available_collections(&dir))
                .unwrap_or_default();
            if matches!(category, SettingsCategory::Sound) {
                let mut grid = gpui_ui::h_flex().flex_wrap().gap(px(metrics.spacing.xs));
                for collection in collections.iter().take(20) {
                    let active = current_collection == *collection;
                    grid = grid.child(
                        styled_button(
                            format!("sound-col-{collection}"),
                            collection.clone().into(),
                            active,
                            tokens,
                            metrics,
                        )
                        .on_click(command_click(
                            entity.clone(),
                            ShellCommand::SetSoundCollection(collection.clone()),
                        )),
                    );
                }
                if !collections.is_empty() {
                    let label = ui::i18n::t("Settings.Sound.Collection").to_owned();
                    if query.is_empty() || label.to_ascii_lowercase().contains(&query) {
                        rows.push(settings_row(
                            label,
                            ui::i18n::t("Settings.Sound.Collection.Desc").to_owned(),
                            grid,
                            tokens,
                            metrics,
                            scale,
                        ));
                    }
                }
            }
            let volume = self.settings.settings().get_f64("sound-volume").unwrap_or(0.8);
            let volume_label = format!("{:.0}%", (volume * 100.0).round());
            let volume_control = gpui_ui::h_flex()
                .gap(px(metrics.spacing.xs))
                .child(
                    styled_button("sound-volume-down", "−".into(), false, tokens, metrics)
                        .on_click(command_click(entity.clone(), ShellCommand::AdjustSoundVolume(-1))),
                )
                .child(text_el(volume_label, TextRole::Label, scale, tokens.ink))
                .child(
                    styled_button("sound-volume-up", "+".into(), false, tokens, metrics)
                        .on_click(command_click(entity.clone(), ShellCommand::AdjustSoundVolume(1))),
                );
            let label = ui::i18n::t("Settings.Sound.Volume").to_owned();
            if query.is_empty() || label.to_ascii_lowercase().contains(&query) {
                rows.push(settings_row(
                    label,
                    ui::i18n::t("Settings.Sound.Volume.Desc").to_owned(),
                    volume_control,
                    tokens,
                    metrics,
                    scale,
                ));
            }
        }

        // Extra action/info rows for categories backed by dedicated pages.
        let extra_rows: Vec<(&'static str, String, Option<(&'static str, ShellCommand)>)> = match category {
            SettingsCategory::Engines => vec![
                (
                    "Settings.DefaultEngine.Title",
                    ui::i18n::t("Settings.DefaultEngine.Summary").to_owned(),
                    Some(("SideBar.Engines", ShellCommand::Navigate("/engines"))),
                ),
                (
                    "Settings.DefaultKibitzer.Title",
                    ui::i18n::t("Settings.DefaultKibitzer.Summary").to_owned(),
                    Some(("SideBar.Engines", ShellCommand::Navigate("/engines"))),
                ),
            ],
            SettingsCategory::Kibitzers => vec![
                (
                    "Kibitzers.Title",
                    ui::i18n::t("Settings.Kibitzers.Desc").to_owned(),
                    Some(("Kibitzers.Title", ShellCommand::OpenNamedModal("kibitzers"))),
                ),
                (
                    "Settings.DefaultKibitzer.SameAsEngines",
                    ui::i18n::t("Settings.DefaultKibitzer.ToggleHint").to_owned(),
                    Some((
                        "Common.On",
                        ShellCommand::ToggleSettingBool("kibitzer-same-as-engines-v1", true),
                    )),
                ),
            ],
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
        if matches(query, &[ui::i18n::t("Settings.Appearance.PieceSet"), ui::i18n::t("Settings.Appearance.PieceSet.Desc"), "piece", "pieces"]) || query.is_empty() {
            let current_piece = self.settings.settings().get_string("piece-set-v3").unwrap_or_else(|| "merida".to_owned());
            let control = gpui_ui::h_flex()
                .gap(px(metrics.spacing.xs))
                .child(text_el(current_piece, TextRole::Label, scale, tokens.ink))
                .child(
                    styled_button("appearance-piece-sets", ui::i18n::t("Common.Open").into(), false, tokens, metrics)
                        .on_click(command_click(entity.clone(), ShellCommand::OpenNamedModal("piece-sets"))),
                );
            rows.push(settings_row(
                ui::i18n::t("Settings.Appearance.PieceSet").to_owned(),
                ui::i18n::t("Settings.Appearance.PieceSet.Desc").to_owned(),
                control,
                tokens,
                metrics,
                scale,
            ));
        }
        if matches(query, &[ui::i18n::t("Settings.Appearance.BoardImage"), ui::i18n::t("Settings.Appearance.BoardImage.Desc"), "board"]) || query.is_empty() {
            let is_3d = self.settings.settings().get_bool("is-3d").unwrap_or(false);
            let current_board = self.settings.settings().get_string("board-image-v3").unwrap_or_else(|| "aero-blue.svg".to_owned());
            let modal_id = if is_3d { "surface-presets" } else { "board-presets" };
            let control = gpui_ui::h_flex()
                .gap(px(metrics.spacing.xs))
                .child(text_el(current_board, TextRole::Label, scale, tokens.ink))
                .child(
                    styled_button("appearance-board-presets", ui::i18n::t("Common.Open").into(), false, tokens, metrics)
                        .on_click(command_click(entity.clone(), ShellCommand::OpenNamedModal(modal_id))),
                );
            rows.push(settings_row(
                ui::i18n::t("Settings.Appearance.BoardImage").to_owned(),
                ui::i18n::t("Settings.Appearance.BoardImage.Desc").to_owned(),
                control,
                tokens,
                metrics,
                scale,
            ));
        }
        if matches(query, &[ui::i18n::t("Settings.Appearance.3DMode"), ui::i18n::t("Settings.Appearance.3DMode.Desc"), "3d"]) || query.is_empty() {
            let enabled = self.settings.settings().get_bool("is-3d").unwrap_or(false);
            let control = styled_button(
                "appearance-3d-toggle",
                ui::i18n::t(if enabled { "Common.On" } else { "Common.Off" }).into(),
                enabled,
                tokens,
                metrics,
            )
            .on_click(command_click(entity.clone(), ShellCommand::ToggleSettingBool("is-3d", false)));
            rows.push(settings_row(
                ui::i18n::t("Settings.Appearance.3DMode").to_owned(),
                ui::i18n::t("Settings.Appearance.3DMode.Desc").to_owned(),
                div().child(control),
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
                .text_aero(if brand {
                    tokens.ink_muted
                } else {
                    tokens.ink_subtle
                })
                .font_sans()
                .font_weight(if brand {
                    FontWeight::MEDIUM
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
            .border_color(rgba(tokens.border_subtle));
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

        if let Some(menu) = self.ribbon_menu.clone() {
            let factor = metrics.typography.scale.factor();
            let (_body_h, _label_size, _group_height, panel_height) = ribbon_geometry(metrics);
            let title_bar_h = if custom_title_bar {
                metrics.controls.title_bar_height()
            } else {
                0.0
            };
            let ribbon_top = title_bar_h + metrics.controls.ribbon_tabs_height();
            let top = if self.chrome.ribbon_collapsed {
                ribbon_top
            } else {
                ribbon_top + panel_height
            };
            let panel = self.render_ribbon_dropdown(&menu, tokens, metrics, scale, &shared);
            let positioned = panel
                .absolute()
                .left(px(menu.x))
                .top(px(top + 2.0 * factor))
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation());
            let dismiss_left = shared.clone();
            let dismiss_right = shared.clone();
            let backdrop = div()
                .id("ribbon-dropdown-backdrop")
                .absolute()
                .inset_0()
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    dismiss_left.update(cx, |this, cx| {
                        this.ribbon_menu = None;
                        cx.notify();
                    });
                })
                .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                    dismiss_right.update(cx, |this, cx| {
                        this.ribbon_menu = None;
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
            .p(px(metrics.spacing.sm.max(padding.top)))
            .gap(px(metrics.spacing.xxs))
            .rounded(px(tokens.radii.lg))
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
            .p(px(metrics.spacing.sm.max(padding.top)))
            .gap(px(metrics.spacing.xxs))
            .rounded(px(tokens.radii.lg))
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
        let mut tabs_scroll = gpui_ui::v_flex()
            .id("open-tabs-list-scroll")
            .w_full()
            .max_h(px(metrics.typography.rem_px(16.0)))
            .overflow_y_scroll()
            .gap(px(metrics.spacing.xxs));
        for (index, tab) in self.workspace.tabs().iter().enumerate() {
            let active = Some(tab.value.as_str()) == self.workspace.active_tab_id();
            let marker = if active { "● " } else { "" };
            tabs_scroll = tabs_scroll.child(menu_item(
                ("open-tab-row", index),
                format!("{marker}{}", tab.name).into(),
                None,
                ShellCommand::SelectTab(tab.value.clone()),
                entity.clone(),
                tokens,
                metrics,
            ));
        }
        panel = panel.child(tabs_scroll);
        let active_tab_id = self.workspace.active_tab_id().unwrap_or_default().to_owned();
        let home_entity = entity.clone();
        panel = panel
            .child(menu_separator(tokens, metrics))
            .child(menu_item(
                "open-tabs-duplicate-active",
                ui::i18n::t("Tabs.Duplicate").into(),
                None,
                ShellCommand::DuplicateTab(active_tab_id.clone()),
                entity.clone(),
                tokens,
                metrics,
            ))
            .child(menu_item(
                "open-tabs-rename-active",
                ui::i18n::t("Tabs.Rename").into(),
                Some("F2".into()),
                ShellCommand::RenameTab(active_tab_id.clone(), String::new()),
                entity.clone(),
                tokens,
                metrics,
            ))
            .child(menu_item(
                "open-tabs-close-active",
                ui::i18n::t("Workbench.CloseActiveTab").into(),
                None,
                ShellCommand::CloseTab(active_tab_id),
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
            ))
            .child(menu_separator(tokens, metrics))
            .child(
                gpui_ui::h_flex()
                    .id("open-tabs-recent-files")
                    .w_full()
                    .h(px(metrics.controls.menu_item_height()))
                    .px(px(metrics.spacing.md.max(metrics.controls.menu_label_padding().left)))
                    .rounded(px(tokens.radii.sm))
                    .items_center()
                    .cursor_pointer()
                    .hover(move |s| {
                        s.bg(rgba(tokens.accent_soft))
                            .text_color(rgba(tokens.accent_ink))
                    })
                    .on_click(move |_, _, cx| {
                        home_entity.update(cx, |this, cx| {
                            this.open_menu = None;
                            this.chrome.modal = Some(ShellModal::Named {
                                id: "home",
                                title_key: "Home.RecentFiles.Title",
                            });
                            cx.notify();
                        });
                    })
                    .child(text_el(ui::i18n::t("Home.RecentFiles.Title"), TextRole::Compact, scale, tokens.ink)),
            );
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
            .p(px(metrics.spacing.sm.max(padding.top)))
            .gap(px(metrics.spacing.xxs))
            .rounded(px(tokens.radii.lg))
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
            .p(px(metrics.spacing.sm.max(padding.top)))
            .gap(px(metrics.spacing.xxs))
            .rounded(px(tokens.radii.lg))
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
            .p(px(metrics.spacing.lg))
            .gap(px(metrics.spacing.md))
            .rounded(px(tokens.radii.lg))
            .bg_aero(tokens.surface)
            .border_aero(tokens.border)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(text_el(title, TextRole::Subhead, scale, tokens.ink).font_weight(FontWeight::SEMIBOLD))
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .gap(px(metrics.spacing.sm))
                    .items_center()
                    .child(
                        gpui_ui::adaptive_input_frame(tokens, metrics)
                            .flex_1()
                            .h(px(metrics.controls.input_height()))
                            .child(Input::new(&self.command_palette_input).appearance(false).text_size(px(metrics.typography.px(TextRole::Body)))),
                    )
                    .child(
                        styled_button(
                            "command-palette-submit",
                            ui::i18n::t(if self.renaming_tab_id.is_some() { "Common.Save" } else { "Common.Open" }).into(),
                            true,
                            tokens,
                            metrics,
                        )
                        .on_click(command_click(entity.clone(), ShellCommand::CommandPaletteSubmit)),
                    ),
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
                    .py(px(11.0 * metrics.typography.scale.factor()))
                    .pl(px(10.0 * metrics.typography.scale.factor()))
                    .pr(px(12.0 * metrics.typography.scale.factor()))
                    .rounded(px(tokens.radii.lg))
                    .bg_aero(tokens.surface)
                    .border_1()
                    .border_color(rgba(tokens.border))
                    .child(
                        div()
                            .flex_none()
                            .w(px(4.0 * metrics.typography.scale.factor()))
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
                        | "import"
                        | "home"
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
                    std::sync::Arc::new(|action| push_core_modal_action(action));
                let body = match modal_id {
                    "import" => {
                        super::screens::modals::render_import_modal(
                            &self.import_modal,
                            tokens,
                            metrics,
                            scale,
                            modal_cb.clone(),
                        )
                    }
                    "explain-moves" => {
                        let engines = vec![super::screens::analysis_panel::EngineInstanceState::new(
                            "default-engine",
                            ui::i18n::t("Workbench.Analysis").to_owned(),
                        )];
                        let explain = self.build_explain_moves_state();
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
                        let state = self.build_deep_analysis_state();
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
                    "new-game-menu" => {
                        let mut list = gpui_ui::v_flex()
                            .gap(px(metrics.spacing.xxs))
                            .child(
                                styled_button(
                                    "new-game-standard",
                                    ui::i18n::t("Workbench.NewGame").into(),
                                    true,
                                    tokens,
                                    metrics,
                                )
                                .on_click(command_click(entity.clone(), ShellCommand::NewGame)),
                            )
                            .child(
                                styled_button(
                                    "new-game-setup",
                                    ui::i18n::t("Workbench.PositionSetup").into(),
                                    false,
                                    tokens,
                                    metrics,
                                )
                                .on_click(command_click(entity.clone(), ShellCommand::PositionSetup)),
                            );
                        for (idx, variant) in chess_core::Variant::ALL.iter().copied().enumerate() {
                            if variant == chess_core::Variant::Standard {
                                continue;
                            }
                            let click_entity = entity.clone();
                            let vname = variant.label().to_owned();
                            list = list.child(
                                styled_button(
                                    ("new-game-variant", idx),
                                    vname.clone().into(),
                                    false,
                                    tokens,
                                    metrics,
                                )
                                .on_click(move |_, _, cx| {
                                    let label = vname.clone();
                                    click_entity.update(cx, |this, cx| {
                                        this.workspace.create_tab(TabType::Play, label);
                                        this.board_model.new_game(variant);
                                        this.sync_workspace_session(cx);
                                        this.sync_board_view(cx);
                                        this.chrome.close_modal();
                                        this.navigate(Route::Workbench, cx);
                                    });
                                }),
                            );
                        }
                        list
                    }
                    "home" => self.render_home_body(tokens, metrics, scale, entity),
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
                        let mut panel = gpui_ui::v_flex()
                            .gap(px(metrics.spacing.sm))
                            .child(text_el(status_text, TextRole::Body, scale, tokens.ink))
                            .child(text_el(format!("{}: {channel}", ui::i18n::t("Update.Channel")), TextRole::Caption, scale, tokens.ink_muted));
                        if self.pending_update.is_some() {
                            let button_key = if self.downloaded_update.is_some() {
                                "Common.Install"
                            } else {
                                "Common.Download"
                            };
                            panel = panel.child(
                                styled_button(
                                    "update-download",
                                    ui::i18n::t(button_key).into(),
                                    true,
                                    tokens,
                                    metrics,
                                )
                                .on_click(command_click(
                                    entity.clone(),
                                    ShellCommand::StartUpdateDownload,
                                )),
                            );
                        }
                        panel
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
                        let is_3d = modal_id == "surface-presets";
                        let is_piece = modal_id == "piece-sets";
                        let key = if is_piece {
                            "Workbench.PieceSets2D"
                        } else if is_3d {
                            "Workbench.SurfacePresets3D"
                        } else {
                            "Workbench.BoardColorPresets"
                        };
                        let items = if is_piece {
                            assets::list_piece_sets(false)
                        } else {
                            assets::list_board_images(is_3d)
                        };
                        let current = if is_piece {
                            self.settings.settings().get_string("piece-set-v3").unwrap_or_else(|| "merida".to_owned())
                        } else {
                            self.settings.settings().get_string("board-image-v3").unwrap_or_else(|| "aero-blue.svg".to_owned())
                        };
                        let mut list = gpui_ui::v_flex()
                            .gap(px(metrics.spacing.xs))
                            .child(text_el(ui::i18n::t(key), TextRole::Subhead, scale, tokens.ink));
                        for (idx, item) in items.into_iter().enumerate() {
                            let active = item == current;
                            let click_entity = entity.clone();
                            let value = item.clone();
                            let label_text = item.strip_suffix(".svg").or_else(|| item.strip_suffix(".png")).unwrap_or(&item).to_owned();
                            list = list.child(
                                styled_button(
                                    ("preset-item", idx),
                                    label_text.into(),
                                    active,
                                    tokens,
                                    metrics,
                                )
                                .on_click(move |_, _, cx| {
                                    let val = value.clone();
                                    click_entity.update(cx, |this, cx| {
                                        if is_piece {
                                            this.settings.settings_mut().set("piece-set-v3", serde_json::Value::String(val));
                                            this.settings.settings_mut().set("is-3d", serde_json::Value::Bool(false));
                                        } else {
                                            this.settings.settings_mut().set("board-image-v3", serde_json::Value::String(val));
                                            this.settings.settings_mut().set("is-3d", serde_json::Value::Bool(is_3d));
                                        }
                                        this.apply_board_view_options(cx);
                                        this.persist_settings(cx);
                                        cx.notify();
                                    });
                                }),
                            );
                        }
                        list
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
                        let mut list = gpui_ui::v_flex()
                            .id("engine-logs-scroll")
                            .gap(px(metrics.spacing.xxs))
                            .max_h(px(360.0))
                            .overflow_y_scroll()
                            .child(text_el(ui::i18n::t("Workbench.EngineLogs"), TextRole::Body, scale, tokens.ink));
                        if self.engine_logs.is_empty() {
                            list = list.child(text_el(
                                ui::i18n::t("Common.None"),
                                TextRole::Caption,
                                scale,
                                tokens.ink_muted,
                            ));
                        } else {
                            for line in self.engine_logs.iter().rev().take(80) {
                                list = list.child(text_el(line.clone(), TextRole::Caption, scale, tokens.ink_muted));
                            }
                        }
                        gpui_ui::v_flex().child(list)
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
    static CORE_MODAL_ACTIONS: std::cell::RefCell<Vec<screens::modals::CoreModalAction>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub(crate) fn push_core_modal_action(action: screens::modals::CoreModalAction) {
    CORE_MODAL_ACTIONS.with(|q| q.borrow_mut().push(action));
}

fn drain_core_modal_actions() -> Vec<screens::modals::CoreModalAction> {
    CORE_MODAL_ACTIONS.with(|q| std::mem::take(&mut *q.borrow_mut()))
}

fn save_window_geometry_platform(
    path: &Path,
    geometry: &WindowGeometry,
    decorated: bool,
) -> Result<platform::atomic::WriteOutcome, platform::PlatformError> {
    let mut state = platform::window_state::get_window_state(path, WINDOW_STATE_LABEL)
        .unwrap_or_default();
    state.width = geometry.width.round().max(1.0) as u32;
    state.height = geometry.height.round().max(1.0) as u32;
    state.x = geometry.x.unwrap_or(0.0).round() as i32;
    state.y = geometry.y.unwrap_or(0.0).round() as i32;
    state.maximized = geometry.maximized;
    state.visible = true;
    state.decorated = decorated;
    platform::window_state::set_window_state(path, WINDOW_STATE_LABEL, state)
}

fn push_training_action(action: BoardDockAction) {
    TRAINING_UI_ACTIONS.with(|q| q.borrow_mut().push(action));
}

fn drain_training_actions() -> Vec<BoardDockAction> {
    TRAINING_UI_ACTIONS.with(|q| std::mem::take(&mut *q.borrow_mut()))
}

impl Render for ShellView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.poll_engine_events(cx) > 0 {
            cx.notify();
        }
        if self.poll_async_tasks(cx) {
            cx.notify();
        }
        for action in drain_training_actions() {
            self.handle_board_dock_action(action, cx);
        }
        for action in drain_core_modal_actions() {
            self.handle_core_modal_action(action, cx);
        }
        for event in super::bridge::take_launch_events(cx) {
            self.handle_launch_event(event, cx);
        }
        if let Some(action) = hosts::take_pending_engine_action() {
            self.handle_engine_action(&action, cx);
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
