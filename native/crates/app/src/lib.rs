//! GPUI-independent application state and navigation foundation, plus an
//! optional GPUI shell behind the `gpui-app` feature.
//!
//! Everything in this crate is plain Rust data and pure transitions so it can
//! be tested without a window or a running engine process. GPUI rendering and
//! process supervision adapters are layered on top in `gpui_app`.

pub mod engine_state;
#[cfg(feature = "gpui-app")]
pub mod gpui_app;
pub mod keybinds;
pub mod layout;
pub mod persistence;
pub mod resources;
pub mod route;
pub mod session_store;
pub mod shell_model;
pub mod tabs;
pub mod windows;

pub use engine_state::{
    EngineEntry, EngineHost, EngineStateModel, EventApply, ExplainOwner, GamePhase, HostKey,
    IgnoreReason, InstanceId, KibitzerSelection, OwnershipContext, ProcessOwner, kibitzer_instance_id,
    kibitzer_needed,
};
pub use keybinds::{
    ActionScope, FocusKind, KeyAction, KeyBinding, KeyContext, KeyDispatch, KeyInput, KeyMap,
    SuppressReason, dispatch_key,
};
pub use layout::{
    BoardLayouts, LayoutMode, MosaicNode, PaneId, SplitPane, SplitState, WindowsState,
};
pub use persistence::{
    DefaultEngineMatrix, RecentFile, RecentFileKind, RecentFiles, SettingsStore,
};
pub use resources::ResourcePaths;
pub use route::{Navigation, Route};
pub use session_store::{session_store_path, SessionStore};
pub use shell_model::{
    APP_IDENTIFIER, EngineEventBridge, NotificationKind, PRODUCT_NAME, RibbonCommand, RibbonGroupDef,
    RibbonItemDef, RibbonTab, SettingsCategory, ShellChromeState, ShellModal, ShellNotification,
    WindowGeometry, locale_display_name, shortcut_display, shortcut_display_tokens,
    shortcut_from_key,
};
pub use tabs::{
    CloseOthersResult, CloseResult, GameOrigin, Tab, TabCategory, TabType, WorkspaceState,
    get_tab_file, get_tab_game_number, is_persistent_game_origin,
};
pub use windows::{
    CalculationContext, DatasetAnalysisState, DetachedEvalWindowState, EloFlavour,
    ExplainMovesWindowState, MultiWindowState, PathBoardState, ReportDockSide, ReportGeometry,
    ReportTabState,
};
