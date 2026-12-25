# GPUI application shell

This crate keeps the pure state foundation GPUI-free and layers the native
window shell behind the optional `gpui-app` feature. See
[ARCHITECTURE.md](../../ARCHITECTURE.md) and
[design-baseline.md](../../docs/design-baseline.md) for the invariants.

## Feature flag and binary target

- `Cargo.toml` declares `gpui-app = ["dep:gpui", "dep:gpui_platform",
  "dep:gpui-component", "dep:ui"]`; `ui` enables its `gpui-ui` feature.
- `[[bin]] name = "chess" path = "src/main.rs" required-features = ["gpui-app"]`
  is the only entry point; `src/main.rs` calls `app::gpui_app::run()`.
- `src/lib.rs` exports `shell_model` always and `gpui_app` only with the
  feature. Default `cargo test -p app` and every pure module resolve no GPUI.
- CLI options for layout checks: `--route /accounts|/databases|/engines|/files|/settings`
  and `--size WIDTHxHEIGHT`.

```sh
cargo build -p app --features gpui-app
cargo run   -p app --features gpui-app -- --route /settings
```

## Files and architecture

| File | Role |
| --- | --- |
| `src/shell_model.rs` | Pure: ribbon tabs/groups, page tabs/titles, `ShellChromeState`, notification/modal queues, window-state geometry parsing, `EngineEventBridge`. |
| `src/gpui_app/mod.rs` | App bootstrap: identity (`app.chess.desktop`, `Chess`), component init, theme, window options/restore, native menu actions, auxiliary window scaffolding. |
| `src/gpui_app/view.rs` | `ShellView` entity: state ownership, action/shortcut dispatch, title bar, ribbon, workspace tab bar, page routes, status bar, menus, notifications, modals. |
| `src/gpui_app/hosts.rs` | Placeholder screen hosts, persisted split-pane host, mosaic layout renderer, shared placeholder panels. |

`ShellView` owns `SettingsStore`, `Navigation`, `WorkspaceState`,
`BoardLayouts`, `SplitState`, `MultiWindowState`, `ShellChromeState`, `KeyMap`,
`EngineEventBridge` and one `InputState` for the Settings placeholder search.
State changes go through `ShellCommand`/`RibbonCommand` methods; rendering only
reads those values.

## Window bootstrap

- `cx.set_app_identity("app.chess.desktop", "Chess")`; window title `Chess`,
  `app_id = app.chess.desktop`. `PRODUCT_NAME`/`APP_IDENTIFIER` come from
  `shell_model`/`platform::paths`.
- Restores geometry from `<app config>/.window-state.json`, label `main`
  (Tauri window-state v2.5 `{width,height,x,y,maximized}`), tolerant of
  missing/malformed entries, clamped to 1024x680..7680x4320. `--size`
  overrides it.
- Window decorations: custom (`WindowDecorations::Client`) when `native-bar`
  is false on Linux/Windows; server decorations on macOS or when `native-bar`
  is true. The custom title bar is drawn with drag region, double-click zoom,
  quick-access buttons and per-platform minimize/maximize/close controls
  (`WindowControlArea` on Windows).
- Icon: the shell uses app identity + title and the chess glyph placeholder in
  the orb; the v0.3.3 icons remain in `src-tauri/icons/` and must be wired
  through packaging / a future window-icon hook because the pinned GPUI
  `WindowOptions` has no icon field.
- Settings restore: locale (`i18nextLng`), font scale (`font-size-v3`),
  light/dark scheme (`chess-color-scheme`), keymap (`chess-keybinds-v1`),
  board mosaic layouts (`wb-windows-state-v5` and compact/fullscreen),
  splits (`ag-split:*`), multi-window state (`wb-game-report-window`,
  detached/explain/elo fields), ribbon/status/native-bar flags.
- Theme/typography: Aero tokens from `ui::theme`, applied via
  `ui::gpui_ui::set_theme` and adaptive layout metrics via
  `ui::gpui_ui::layout_metrics`. `ui::gpui_ui::register_fonts` is called
  through `gpui_app::register_app_fonts`; it is currently an empty hook and
  uses host fonts by family (pass bundled Noto bytes here when they ship).

## Shell chrome

- **Title bar** (custom): orb app menu, quick access (save/open/previous/flip,
  customize popover), centered `Chess` + localized tagline (hidden on narrow
  viewports), window controls.
- **Ribbon**: ten tabs (`Home`, `Insert`, `Board`, `Training`, `Coach`,
  `Analysis`, `Engine`, `Library`, `Users`, `View`), each localized via
  `Workbench.*`/`Common.View`. Click selects; clicking the active tab while
  collapsed expands; double-click toggles collapse. Right side: open-tabs
  count/popover, Style popover, Help/About, collapse chevron. Collapse state is
  persisted under `wb-ribbon-collapsed`. Content is a skeleton of the v0.3.3
  groups/items (`shell_model::ribbon_groups`); commands navigate routes, run
  pure key actions, toggle shell state, or report the feature through
  `Notifications.NotAvailableMessage` until screens are ported.
- **Workspace tab bar**: active Analysis tab initially; select, dirty indicator,
  close with confirmation modal for dirty persistent Analysis tabs, force close,
  close others, reopen bounded closed-tab stack, new Analysis tab; session tab
  persistence is still pending a sessionStorage adapter.
- **Workspace area**: active tab content; tabs with `has_dock_layout()` render
  the persisted `MosaicNode` tree for the viewport mode (`Wide`/`Compact`),
  other tabs show a placeholder host. Page routes keep the board host behind a
  floating page pane matching v0.3.3, with page nav tabs, minimize/maximize/
  close controls, and a restore chip when minimized.
- **Page hosts**: Accounts, Databases (+ detail with id), Engines (+ selected
  index), Files and Settings each have placeholder bodies; Accounts, Databases,
  Engines and Files use the persisted `ag-split:*` split host. Settings includes
  a search `InputState` to exercise text-field focus suppression.
- **Status bar**: last localized action, spacer, `FreeAnalysis`, loaded-engine
  count/`EnginesIdle` (using `t_with` plural keys), brand `Chess`. Toggled by
  `wb-show-statusbar`.
- **Hosts**: in-shell main menu, open-tabs menu, customize menu and style menu
  (mutually exclusive popovers); bounded notification stack (max 8) with
  dismiss; modal overlay for About, quit confirmation and dirty-tab close
  confirmation. Escape closes modal/menu/page route; clicking outside is
  handled by the title/overlay structure.

## Key bindings, menus and shortcut wiring

- All 33 `KeyAction`s still live in `keybinds` and restore from
  `chess-keybinds-v1`. `ShellView::on_key_down` converts a GPUI
  `KeyDownEvent` into `KeyInput` (mapping GPUI `left/right/up/down` to
  `arrowleft/arrowright/arrowup/arrowdown`, `platform` to `meta`) and calls
  `keybinds::dispatch_key` with a `KeyContext` built from the current route,
  active tab, `is_repertoire = false`, `FocusKind::Normal` and
  `recording_keybind = false`. Only `KeyDispatch::Action` executes; Workbench
  `OPEN_FILE` remains global, board/analysis actions stay context-gated.
- Text-field focus suppresses shortcuts: if the GPUI context stack contains
  `Input`, `Popover`, `Menu`, `List` or `Dialog`, `on_key_down` returns without
  dispatching. Shell Escape handling runs first for open menus/modals.
- Shell-only keys: `F11` toggles fullscreen, `Ctrl+F1` toggles ribbon collapse
  (baseline parity); both are also suppressed while typing. Build/test
  inspection only — no key events were run.
- Native OS menus are built with GPUI `Menu`/`MenuItem::action` and refreshed
  in `refresh_menus`; actions (`ShellNewAnalysis`, `ShellNewGame`,
  `ShellOpenFile`, `ShellSaveGame`, `ShellOpenSettings`, `ShellQuit`, ...)
  are handled by root `.on_action` handlers that route into the same
  `ShellCommand` path as in-shell buttons. The in-shell main/orb menu mirrors
  the v0.3.3 menu groups with localized keys.
- `Menu.Dialog` overlays use `key_context("Dialog")`; the Settings placeholder
  uses `gpui_component::input::InputState` which provides the `Input` context.

## Engine event boundary

`ShellView` never spawns or signals engine processes. It holds
`EngineEventBridge` (pure) and an optional `engine::EventReceiver` accepted by
`ShellView::subscribe_engine_events`. Each render drains at most one bounded
subscriber queue (`EVENT_QUEUE_CAPACITY`, non-blocking `try_recv`) into
`EngineStateModel::apply_event`, counting applied/ignored events and stale
generations. Supervisor commands (start/stop/analyze) remain the caller's job
outside this crate.

## Multiple-window scaffolding

`gpui_app::AuxWindowKind` covers detached eval, report (tab id → `report_<tab>`
id), Explain Moves, GM training, calculation training, assisted calculation,
Path to 2000, dataset analysis, rated game and Elo play, matching
`windows::MultiWindowState` models. `open_aux_window` opens a separate GPUI
window with the app identity, Aero theme and localized title;
`ShellView::open_auxiliary` supplies the persisted `ReportGeometry` for report
windows. Content is a placeholder until each feature screen is ported. Open
flags are deliberately not toggled automatically at launch (session-only in
v0.3.3).

## Adaptive layout rules

- Every font size comes from `TextRole` + `FontScale` via metrics; no raw font
  sizes in `gpui_app`.
- Every control height, row height, padding, gap and radius comes from
  `LayoutMetrics` (`controls`, `spacing`, `radii`) derived from `font-size-v3`.
  Large container caps are expressed as `rem`-derived `Typography::rem_px`
  values so the 100% baseline equals the old CSS at 125% and scales uniformly.
- Fixed-width labels (tabs, ornaments, title bar quick access) truncate with
  tooltips rather than shrinking the font; ribbon tabs/panels scroll
  horizontally when translations grow; page nav and workspace tab strips scroll
  horizontally; page pane sizes clamp to viewport minus scaled margins.
- DPI remains separate from app font scale (`DpiScale` is not multiplied into
  layout values; GPUI handles OS scale).

## Remaining work

- Feature screens and real interactions for Accounts, Databases, Engines, Files,
  Settings, board/board controls, docks and all detached/training windows.
- Real engine supervisor command dispatch from ownership/selection results;
  sessionStorage adapter for `tabs`/`activeTab` and per-tab state.
- Dragging split panes and mosaic handles and persisting new ratios;
  saving window bounds back to `.window-state.json`; embedding/bundling fonts
  and app icons; keybind recording UI; platform shortcut display formatting;
  fullscreen-specific board mode; locale layout tests with real widgets.
- Menu accelerators are currently represented by the OS menu actions and the
  in-shell shortcut labels; native accelerator fields are not set yet.

## Verification gaps / API risks

No cargo/rustc/test run was performed for this change. The GPUI code was
written by inspection against the workspace's pinned GPUI snapshot and Fast
usage patterns. Highest-risk compile points to verify first:

1. `WindowDecorations::Client` variant name and `Window::toggle_fullscreen()`
   signature (Fast only uses `Server`, `zoom_window`, `minimize_window`,
   `remove_window`, `start_window_move`, `show_window_menu`).
2. `Menu::owned`, `MenuItem::action`, `cx.set_menus` and
   `gpui_component::GlobalState::global_mut().set_app_menus` (copied from Fast's
   `shell/actions.rs` pattern).
3. `Stateful<Div>::tooltip` + `gpui_component::tooltip::Tooltip::build` and
   `.id` tuple/borrow inference in helper chains.
4. `gpui_component::input::{Input, InputState}` constructors/`Input::new`
   styling calls in the Settings placeholder.
5. `cx.spawn`/`background_spawn` and `SettingsStore` save cleanup closures;
   borrow lifetimes around `Window`/`App` in listeners.
6. `WindowOptions` field set (`app_id`, `window_decorations`, `titlebar`,
   `window_min_size`) and `TitlebarOptions::appears_transparent`.
