//! Optional GPUI application shell (`gpui-app` feature).
//!
//! The default build of the `app` crate stays GPUI-free. Enable the feature
//! (`--features gpui-app`) to build the `chess` binary target. See `SHELL.md`
//! for the architecture and wiring notes.

mod assets;
pub mod bridge;
pub mod db_bridge;
mod hosts;
pub mod online_bridge;
pub mod ribbon_icons;
pub mod screens;
pub mod sound_player;
pub mod tools_bridge;
mod view;

use std::borrow::Cow;

use gpui::{
    App, AppContext as _, Bounds, Context, Menu, MenuItem, Render, SharedString, TitlebarOptions,
    Window, WindowBounds, WindowDecorations, WindowOptions, actions, point, px, size,
};
use gpui_component::Root;
use platform::paths::{AppPaths, PlatformEnv, PlatformKind};
use platform::settings::{COLOR_SCHEME_KEY, LegacySettings};
use serde_json::Value;
use ui::theme::{ColorScheme, ThemeTokens};
use ui::typography::FontScale;
use ui::gpui_ui;

use crate::persistence::SettingsStore;
use crate::resources::ResourcePaths;
use crate::shell_model::{
    APP_IDENTIFIER, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH, NATIVE_TITLE_BAR_KEY, PRODUCT_NAME,
    WINDOW_STATE_LABEL, WindowGeometry,
};

pub use view::ShellView;

actions!(
    chess_shell,
    [
        ShellNewAnalysis,
        ShellNewGame,
        ShellOpenFile,
        ShellSaveGame,
        ShellOpenSettings,
        ShellQuit,
        ShellToggleRibbon,
        ShellToggleStatusBar,
        ShellToggleFullscreen,
        ShellFlipBoard,
        ShellPreviousMove,
        ShellCheckUpdates,
        ShellAbout,
    ]
);

/// Parsed command line for the native shell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cli {
    /// Initial route path (e.g. `/settings`); unknown paths fall back to `/`.
    pub route: Option<String>,
    /// Initial window size override, `WIDTHxHEIGHT`.
    pub size: Option<(u32, u32)>,
}

impl Cli {
    pub fn parse(args: impl Iterator<Item = String>) -> Self {
        let mut cli = Self::default();
        let mut args = args.skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--route" => cli.route = args.next(),
                "--size" => {
                    cli.size = args.next().and_then(|value| {
                        let (width, height) = value.split_once('x')?;
                        Some((width.parse().ok()?, height.parse().ok()?))
                    });
                }
                _ => {}
            }
        }
        cli
    }
}

/// Runs the native Chess application.
pub fn run() {
    let cli = Cli::parse(std::env::args());
    gpui_platform::application()
        .with_assets(assets::AppAssets)
        .run(move |cx| {
        cx.set_app_identity(APP_IDENTIFIER, PRODUCT_NAME);
        gpui_component::init(cx);

        // Own the engine supervisor for the process lifetime and expose its
        // handle/receiver plus platform services as app state.
        let engine_receiver = bridge::install_runtime(cx);
        let resources = bridge::resources(cx).unwrap_or_default();
        if let Err(error) = register_app_fonts(cx, &resources) {
            eprintln!("could not register fonts: {error}");
        }
        if let Err(error) = open_main_window(cx, cli.clone(), engine_receiver, &resources) {
            eprintln!("could not open main window: {error}");
            if let Some(runtime) = cx.try_global::<bridge::ShellRuntime>() {
                runtime.shutdown();
            }
            cx.quit();
            return;
        }
        refresh_menus(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                if let Some(runtime) = cx.try_global::<bridge::ShellRuntime>() {
                    runtime.shutdown();
                }
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}

/// Font-registration hook. Loads `.ttf`/`.otf` files from the resolved fonts
/// resource directory when present (packaged builds can ship fonts next to the
/// binary under `fonts/` or `resources/fonts/`). Falls back to system fonts.
pub fn register_app_fonts(cx: &App, resources: &ResourcePaths) -> Result<(), String> {
    let mut bundled: Vec<Cow<'static, [u8]>> = Vec::new();
    for path in resources.font_files() {
        match std::fs::read(&path) {
            Ok(bytes) => bundled.push(Cow::Owned(bytes)),
            Err(error) => eprintln!("could not read font {}: {error}", path.display()),
        }
    }
    gpui_ui::register_fonts(cx, bundled)
}

fn resolve_theme(settings: &LegacySettings) -> ThemeTokens {
    match settings.get_string(COLOR_SCHEME_KEY).as_deref() {
        Some("dark") => ThemeTokens::dark(),
        Some("light") => ThemeTokens::light(),
        _ => ThemeTokens::light(),
    }
}

fn open_main_window(
    cx: &mut App,
    cli: Cli,
    engine_receiver: engine::EventReceiver,
    resources: &ResourcePaths,
) -> Result<(), String> {
    let paths = AppPaths::resolve(APP_IDENTIFIER).map_err(|error| error.to_string())?;
    let store = SettingsStore::load(paths).map_err(|error| error.to_string())?;
    let platform = PlatformEnv::from_process().os;
    let _resource_roots = resources;

    if let Some(locale) = ui::i18n::Locale::from_code(&store.locale()) {
        ui::set_locale(locale);
    }
    let font_scale = FontScale::new(store.font_size_percent() as i32);
    let theme = resolve_theme(store.settings());
    gpui_ui::set_theme(cx, &theme, font_scale);

    let native_title_bar = store
        .settings()
        .get_bool(NATIVE_TITLE_BAR_KEY)
        .unwrap_or(false);
    let custom_title_bar = !native_title_bar && !matches!(platform, PlatformKind::MacOs);

    let window_state_path = store.resolved_paths().dirs.window_state_file();
    let mut geometry =
        WindowGeometry::load_from_path(&window_state_path, WINDOW_STATE_LABEL).unwrap_or_default();
    if let Some((width, height)) = cli.size {
        geometry.width = width as f32;
        geometry.height = height as f32;
        geometry.maximized = false;
    }
    let geometry = geometry.clamp();

    let bounds = match (geometry.x, geometry.y) {
        (Some(x), Some(y)) => Bounds::new(
            point(px(x), px(y)),
            size(px(geometry.width), px(geometry.height)),
        ),
        _ => Bounds::centered(
            None,
            size(px(geometry.width), px(geometry.height)),
            cx,
        ),
    };
    let _app_icon = resources.app_icon_file();
    // shortcut: window icon not wired here; GPUI WindowOptions in this pinned
    // version has no verified cross-platform `window_icon` field/pattern in
    // this repo, and we may only touch gpui_app/mod.rs|bridge.rs|resources.rs|lib.rs.
    let options = WindowOptions {
        app_id: Some(APP_IDENTIFIER.into()),
        window_bounds: Some(if geometry.maximized {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        }),
        window_min_size: Some(size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT))),
        window_decorations: Some(if custom_title_bar {
            WindowDecorations::Client
        } else {
            WindowDecorations::Server
        }),
        titlebar: Some(TitlebarOptions {
            title: Some(PRODUCT_NAME.into()),
            appears_transparent: custom_title_bar,
            ..Default::default()
        }),
        ..Default::default()
    };

    let initial_route = cli.route.clone();
    let opened = cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| {
            ShellView::new(
                store,
                platform,
                font_scale,
                theme,
                initial_route.as_deref(),
                window,
                cx,
            )
        });
        view.update(cx, |view, cx| {
            view.subscribe_engine_events(engine_receiver.clone());
            view.focus_root(window, cx);
        });
        cx.new(|cx| Root::new(view, window, cx))
    });
    opened.map(|_| ()).map_err(|error| error.to_string())
}

fn app_menus() -> Vec<Menu> {
    use gpui::Menu as GpuiMenu;
    use ui::i18n::t;

    vec![
        GpuiMenu::new(t("Menu.File")).items([
            MenuItem::action(t("Menu.File.NewAnalysis"), ShellNewAnalysis),
            MenuItem::action(t("Menu.File.NewGame"), ShellNewGame),
            MenuItem::action(t("Menu.File.OpenFile"), ShellOpenFile),
            MenuItem::action(t("Menu.File.SaveGame"), ShellSaveGame),
            MenuItem::separator(),
            MenuItem::action(t("Menu.File.Settings"), ShellOpenSettings),
            MenuItem::separator(),
            MenuItem::action(t("Menu.File.Exit"), ShellQuit),
        ]),
        GpuiMenu::new(t("Menu.View")).items([
            MenuItem::action(t("Menu.View.ToggleRibbon"), ShellToggleRibbon),
            MenuItem::action(t("Menu.View.ToggleStatusBar"), ShellToggleStatusBar),
            MenuItem::separator(),
            MenuItem::action(t("Menu.View.FlipBoard"), ShellFlipBoard),
            MenuItem::action(t("Menu.View.PreviousMove"), ShellPreviousMove),
            MenuItem::action(t("Menu.View.Fullscreen"), ShellToggleFullscreen),
        ]),
        GpuiMenu::new(t("Menu.Help")).items([
            MenuItem::action(t("Menu.Help.CheckUpdate"), ShellCheckUpdates),
            MenuItem::action(t("Menu.Help.About"), ShellAbout),
        ]),
    ]
}

pub fn refresh_menus(cx: &mut App) {
    cx.set_menus(app_menus());
    gpui_component::GlobalState::global_mut(cx)
        .set_app_menus(app_menus().into_iter().map(Menu::owned).collect());
}

/// Detached/auxiliary windows that mirror the pure `windows::MultiWindowState`
/// models. Opening one is only scaffolding until each feature screen is ported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuxWindowKind {
    DetachedEval,
    Report { tab_id: String },
    ExplainMoves,
    GmTraining,
    CalculationTraining,
    AssistedCalculation,
    PathTo2000,
    DatasetAnalysis,
    RatedGame,
    EloPlay,
}

impl AuxWindowKind {
    pub fn title_key(&self) -> &'static str {
        match self {
            Self::DetachedEval => "Workbench.Analysis",
            Self::Report { .. } => "Board.Analysis.GameReport",
            Self::ExplainMoves => "ExplainMoves.Title",
            Self::GmTraining => "Gm.Title",
            Self::CalculationTraining => "Workbench.CalculationTraining",
            Self::AssistedCalculation => "Workbench.AssistedCalculation",
            Self::PathTo2000 => "PathTo2000.Title",
            Self::DatasetAnalysis => "DatasetAnalysis.Title",
            Self::RatedGame => "Workbench.RatedGame",
            Self::EloPlay => "Workbench.PlayElo",
        }
    }

    pub fn window_id(&self) -> String {
        match self {
            Self::DetachedEval => "detached-eval".to_owned(),
            Self::Report { tab_id } => crate::windows::report_id(tab_id),
            Self::ExplainMoves => "explain-moves".to_owned(),
            Self::GmTraining => "gm-training".to_owned(),
            Self::CalculationTraining => "calculation-training".to_owned(),
            Self::AssistedCalculation => "assisted-calculation".to_owned(),
            Self::PathTo2000 => "path-to-2000".to_owned(),
            Self::DatasetAnalysis => "dataset-analysis".to_owned(),
            Self::RatedGame => "rated-game".to_owned(),
            Self::EloPlay => "elo-play".to_owned(),
        }
    }
}

struct AuxWindowView {
    kind: AuxWindowKind,
    title: SharedString,
    tokens: ThemeTokens,
    scale: FontScale,
}

impl Render for AuxWindowView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        let metrics = gpui_ui::layout_metrics(self.scale);
        screens::aux_windows::render_aux_window(
            &self.kind,
            &self.title,
            &self.tokens,
            &metrics,
            self.scale,
        )
    }
}

/// Opens one detached/auxiliary window with the app identity and Aero theme.
/// Report geometry should be passed from the pure `MultiWindowState` /
/// `ReportGeometry` clamp.
pub fn open_aux_window(
    kind: AuxWindowKind,
    report_geometry: Option<crate::windows::ReportGeometry>,
    tokens: ThemeTokens,
    scale: FontScale,
    cx: &mut App,
) {
    let title: SharedString = ui::i18n::t(kind.title_key()).to_owned().into();
    let geometry = report_geometry.unwrap_or_else(|| {
        crate::windows::ReportGeometry::default_for_viewport(
            crate::shell_model::DEFAULT_WINDOW_WIDTH,
            crate::shell_model::DEFAULT_WINDOW_HEIGHT,
        )
    });
    let bounds = Bounds::new(
        point(px(geometry.x), px(geometry.y)),
        size(px(geometry.width), px(geometry.height)),
    );
    let options = WindowOptions {
        app_id: Some(APP_IDENTIFIER.into()),
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_decorations: Some(WindowDecorations::Server),
        titlebar: Some(TitlebarOptions {
            title: Some(title.clone()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        let view = cx.new(|_| AuxWindowView {
            kind,
            title,
            tokens,
            scale,
        });
        cx.new(|cx| Root::new(view, window, cx))
    });
    let _ = opened;
}

/// Applies a color scheme to the live theme and component library.
pub fn apply_theme(cx: &mut App, scheme: ColorScheme, scale: FontScale) -> ThemeTokens {
    let tokens = match scheme {
        ColorScheme::Light => ThemeTokens::light(),
        ColorScheme::Dark => ThemeTokens::dark(),
    };
    gpui_ui::set_theme(cx, &tokens, scale);
    tokens
}

/// Stores the current color scheme using the existing v0.3.3 key.
pub fn persist_color_scheme(settings: &mut LegacySettings, scheme: ColorScheme) {
    settings.set(
        COLOR_SCHEME_KEY,
        Value::String(match scheme {
            ColorScheme::Light => "light".to_owned(),
            ColorScheme::Dark => "dark".to_owned(),
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_initial_route_and_size() {
        let parse = |args: &[&str]| Cli::parse(args.iter().map(|arg| (*arg).to_owned()));
        assert_eq!(parse(&["chess"]), Cli::default());
        assert_eq!(
            parse(&["chess", "--route", "/settings", "--size", "1280x800"]),
            Cli {
                route: Some("/settings".to_owned()),
                size: Some((1280, 800)),
            }
        );
        assert_eq!(parse(&["chess", "--size", "bad"]).size, None);
    }

    #[test]
    fn aux_window_titles_and_ids_are_distinct() {
        let kinds = [
            AuxWindowKind::DetachedEval,
            AuxWindowKind::Report {
                tab_id: "tab-1".to_owned(),
            },
            AuxWindowKind::ExplainMoves,
            AuxWindowKind::GmTraining,
            AuxWindowKind::CalculationTraining,
            AuxWindowKind::AssistedCalculation,
            AuxWindowKind::PathTo2000,
            AuxWindowKind::DatasetAnalysis,
            AuxWindowKind::RatedGame,
            AuxWindowKind::EloPlay,
        ];
        let mut ids = std::collections::BTreeSet::new();
        for kind in kinds {
            assert!(ids.insert(kind.window_id()), "{kind:?}");
            assert!(!kind.title_key().is_empty());
        }
        assert_eq!(
            AuxWindowKind::Report {
                tab_id: "tab-1".to_owned()
            }
            .window_id(),
            "report_tab-1"
        );
    }

    #[test]
    fn theme_preference_resolves_light_and_dark() {
        let mut settings = LegacySettings::new();
        assert_eq!(resolve_theme(&settings).scheme, ColorScheme::Light);
        settings.set(COLOR_SCHEME_KEY, Value::String("dark".to_owned()));
        assert_eq!(resolve_theme(&settings).scheme, ColorScheme::Dark);
        persist_color_scheme(&mut settings, ColorScheme::Light);
        assert_eq!(resolve_theme(&settings).scheme, ColorScheme::Light);
    }
}
