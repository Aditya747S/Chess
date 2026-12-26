# GPUI application shell

This crate keeps the pure state foundation GPUI-free and layers the native
window shell behind the optional `gpui-app` feature. See
[ARCHITECTURE.md](../../ARCHITECTURE.md) and
[design-baseline.md](../../docs/design-baseline.md) for the invariants.

## Feature flag and binary target

- `Cargo.toml` declares `gpui-app = ["dep:gpui", "dep:gpui_platform",
  "dep:gpui-component", "dep:ui", "dep:anyhow", "dep:chess_core", "dep:coach",
  "dep:db", "dep:insights", "dep:online", "dep:tools", "dep:trainer"]`;
  `ui` enables its `gpui-ui` feature. An optional `duckdb` feature enables
  `db/duckdb`.
- `[[bin]] name = "chess" path = "src/main.rs" required-features = ["gpui-app"]`
  is the only entry point; `src/main.rs` calls `app::gpui_app::run()`.
- `src/lib.rs` exports the pure modules (`engine_state`, `keybinds`, `layout`,
  `persistence`, `resources`, `route`, `session_store`, `shell_model`, `tabs`,
  `windows`) always and `gpui_app` only with the `gpui-app` feature. Default
  `cargo test -p app` resolves no GPUI crate.
- CLI options: `--route /accounts|/databases|/engines|/files|/settings` and
  `--size WIDTHxHEIGHT`.

```sh
cargo build -p app --features gpui-app
cargo run   -p app --features gpui-app -- --route /settings
```

## Files and architecture

| File | Role |
| --- | --- |
| `src/shell_model.rs` | Pure: ribbon tabs/groups, page tabs/titles, `ShellChromeState`, notification/modal queues, window-state geometry parse/writeback, shortcut display/recording helpers, locale names, `EngineEventBridge`. |
| `src/session_store.rs` | Pure/native `sessionStorage` adapter: flat JSON file, exact v0.3.3 keys, atomic save + backup fallback, tab restore/dirty-tree/active-database helpers. |
| `src/layout.rs` | Pure mosaic defaults/restore/persist, `SplitState` and `MosaicNode::set_split_percentage_at` for dragging. |
| `src/gpui_app/mod.rs` | Bootstrap: identity, component init, theme, window options/restore, native menu actions, auxiliary windows, font hook. |
| `src/gpui_app/assets.rs` | `AssetSource` embedding existing repository logo, icons, board and piece assets; runtime piece-set lookup. |
| `src/gpui_app/bridge.rs` | Process-lifetime `ShellRuntime` owning the engine supervisor (no leaked handle) and exposing its handle, event receiver, resources and opener. |
| `src/gpui_app/view.rs` | `ShellView` entity: state ownership, action/shortcut dispatch, title bar, ribbon, tabs, page routes, settings UI, keybind recording, fullscreen board mode, overlays, session/window save-back. |
| `src/gpui_app/hosts.rs` | Page/tab/dock hosts, persisted split-pane host, drag-resizable mosaic and floating panes, database/files/accounts/engines UI actions. |
| `src/gpui_app/screens/*` | Feature screens: accounts, databases, engines, files, board/board panels, analysis panel, training, modals, auxiliary windows. |
| `src/gpui_app/{db,online,tools}_bridge.rs`, `sound_player.rs`, `ribbon_icons.rs` | Thin adapters to workspace crates, OAuth loopback/URL helpers, audio asset lookup and ribbon icons. |

`ShellView` owns `SettingsStore`, `Navigation`, `WorkspaceState`,
`BoardLayouts`, `SplitState`, `MultiWindowState`, `ShellChromeState`, `KeyMap`,
`EngineEventBridge`, `SessionStore`, window geometry state, board/UI state and
one `InputState` for Settings search. State changes go through
`ShellCommand`/`RibbonCommand` methods; rendering reads those values.

## Window bootstrap and state writeback

- Identity: `app.chess.desktop`, product name `Chess`, window title `Chess`.
- Startup geometry comes from `<app config>/.window-state.json`, label `main`
  (Tauri window-state v2.5 `{width,height,x,y,maximized}`), tolerant of
  missing/malformed entries and clamped to 1024x680..7680x4320; `--size`
  overrides it. Fullscreen writes are skipped so the last windowed size is
  kept.
- `observe_window_bounds` updates the in-memory geometry and debounces a
  writeback to the same file. Only the `main` entry is updated; other window
  labels, unknown fields, `visible` and `decorated` are preserved, and a moved
  `x`/`y` is copied to `prev_x`/`prev_y` like the Tauri plugin. `Drop` and
  quit paths flush pending session/window writes.
- Decorations: custom `WindowDecorations::Client` title bar when `native-bar`
  is false on Linux/Windows; server decorations on macOS or when `native-bar`
  is true. The custom bar has drag/resize regions, double-click zoom, quick
  access (save/open/previous/flip/customize), menu and window controls
  (`WindowControlArea` on Windows). Changing `native-bar` in Settings persists
  immediately and selects the shell-drawn chrome; live OS decoration switching
  is not available through the observed GPUI window API.
- Embedded assets: `AssetSource` serves existing `public/logo.png`,
  `src-tauri/icons/128x128@2x.png`, `src-tauri/icons/32x32.png`, board images
  and piece CSS/SVG assets from the repository (no invented art).
- Settings restore: locale (`i18nextLng`), font scale (`font-size-v3`),
  light/dark scheme (`chess-color-scheme`), keymap (`chess-keybinds-v1`),
  mosaic layouts (`wb-windows-state-v5` and compact/fullscreen), splits
  (`ag-split:*`), multi-window state, ribbon/status/native-bar flags.
- Theme/typography: Aero tokens from `ui::theme`, applied through
  `ui::gpui_ui::set_theme`; adaptive metrics through
  `ui::gpui_ui::layout_metrics`. `register_app_fonts` calls
  `ui::gpui_ui::register_fonts` with any `.ttf`/`.otf` files found in the
  resolved `fonts/` resource directory; otherwise the system font stack is
  used.

## Session storage

Native builds cannot rely on a WebView `sessionStorage`. `session_store.rs`
mirrors the exact v0.3.3 keys (`tabs`, `activeTab`,
`expanded-directories`, `database-view`, `database-conversion-state`,
per-tab tree snapshots keyed by tab id, `training-tab-config:<tabId>`,
`lichess_player_alias`) as a flat JSON object of key -> raw string in
`<app config>/session-storage.json`. Unknown keys are preserved; writes are
bounded by `MAX_SESSION_BYTES`, atomic with `.previous` backup fallback.
`SessionStore::from_storage_json` accepts an extracted WebView storage dump.
Restoring tabs re-applies dirty-tree snapshots only where v0.3.3 considers the
tab persistent; closing a tab removes its tree snapshot and training config.
The view debounces workspace (`tabs`/`activeTab`) saves and flushes them on
focus/quitting.

## Shell chrome

- **Title bar** (custom): orb app menu, quick access buttons with localized
  tooltips and platform-formatted shortcut hints, customize menu, centered
  product/tagline, window controls or macOS native title bar.
- **Ribbon**: ten localized tabs and v0.3.3 group/item definitions
  (`shell_model::ribbon_groups`); collapse state persisted under
  `wb-ribbon-collapsed`; commands navigate routes, run key actions, toggle
  shell state or open modals/screens.
- **Workspace tab bar**: restore/select/dirty indicator/close confirmation/
  force close/close others/reopen/new Analysis tab, backed by the session
  store.
- **Workspace area**: dock tabs render the persisted `MosaicNode` (including
  the fullscreen layout); non-dock tabs render their screen; page routes keep
  the board host behind the floating page pane with page nav and
  minimize/maximize/close.
- **Page hosts**: Accounts, Databases (+ detail), Engines (+ selection),
  Files and Settings are wired to real screen modules and persisted
  `ag-split:*` split ratios. `Route::Settings` renders Appearance, Keybinds
  and Directories sections with search filtering.
- **Fullscreen board mode**: `RibbonCommand::ToggleFullscreen`/`F11` enters the
  board-focused `LayoutMode::Fullscreen`, hides ribbon/tab/status/custom title
  chrome and toggles the OS fullscreen state; `Escape` exits.
- **Overlays**: in-shell main/open-tabs/customize/style menus, bounded
  notifications (max 8), and modal overlays for About, quit/close confirms,
  import/game info/training/deep-analysis/report flows.
- **Engine boundary**: `ShellRuntime` owns `EngineSupervisor` and drops it on
  shutdown; `ShellView` drains the optional `EventReceiver` during render and
  routes start/analyze/stop/kill through `SupervisorHandle`. The app shell never
  spawns processes itself.
- **Sound/online adapters**: `sound_player.rs` resolves bundled files through
  `platform::sound` and deliberately does not spawn external player processes;
  no in-process audio backend is wired yet. `online_bridge.rs` provides OAuth
  loopback, URL builders and format helpers without shelling out to `curl`;
  actual HTTP execution uses the `online` crate transport when wired by callers.

## Key bindings, menus and shortcuts

- All 33 `KeyAction`s live in `keybinds` and restore from `chess-keybinds-v1`.
  `on_key_down` converts GPUI key presses to `KeyInput`, maps arrows, supplies
  route/tab/focus context and tracks recording state; text-input contexts
  suppress shortcuts.
- Settings -> Keybinds lists every action with platform-formatted shortcut
  caps (`shortcut_display_tokens`/`shortcut_display`: `meta` -> `ctrl` on
  non-macOS, ⌘/⌃/⇧/⌥ glyphs on macOS) and inline recording (`shortcut_from_key`
  normalizes recorded chords through `normalize_keys_for_platform`). Reset
  restores defaults; changes persist on confirm/reset.
- In-shell menus show platform-formatted hints for actions with keybindings.
  Native OS menus are built with GPUI `Menu`/`MenuItem::action` and refreshed
  in `refresh_menus`; root `.on_action` handlers route into the same
  `ShellCommand` path.
- Escape closes modal/menu/page route or exits fullscreen board mode; F11
  toggles board fullscreen; Ctrl+F1 toggles ribbon collapse.

## Drag-resizable layout

- `SplitState` stores each `ag-split:*` ratio (15..85, rounded). `hosts.rs`
  renders draggable T-oriented handles; `on_drag_move` previews live and
  `on_drop` calls `commit_layout_change` to persist through `SettingsStore`.
- `MosaicNode` handles drag anywhere in 0..=100 by path (`false` first child,
  `true` second) via `set_split_percentage_at`; the persisted `BoardLayouts`
  node updates on drag and persists on drop. Floating panes can move/dock/close
  through `hosts.rs` state.

## Multiple-window scaffolding

`AuxWindowKind` covers detached eval, report (tab id -> `report_<tab>`),
Explain Moves, GM training, calculation training, assisted calculation, Path
to 2000, dataset analysis, rated game and Elo play. `open_aux_window` opens a
GPUI window with identity/theme/localized title and `AuxWindowData` from the
active board/engine state; `open_auxiliary` supplies clamped report geometry.

## Adaptive layout rules

- Font sizes come from `TextRole` + `FontScale` via metrics in the shell and
  screens; control/row/icon dimensions and spacing come from `LayoutMetrics`
  (`controls`, `spacing`, `radii`) derived from `font-size-v3`.
- Large container caps use `Typography::rem_px` so the 100% baseline equals the
  old CSS at 125% and scales uniformly. DPI remains separate in `DpiScale`.
- Fixed-width labels truncate with tooltips; tab/ribbon/page strips scroll
  horizontally when translations grow.

## Genuine blockers (verified against repository sources)

1. **Bundled font files do not exist.** The repository has no `.ttf`, `.otf`
   or `.woff` files; `resources.rs::font_files` probes `fonts/` /
   `assets/fonts/` and `register_app_fonts` registers them if supplied. Until
   font binaries are added, the shell uses system font families.
2. **GPUI window icon API is not available in observed usage.**
   `WindowOptions` usage in this repo/Fast exposes `app_id`, bounds, min size,
   decorations and titlebar but no icon field/setter. Existing icons are
   embedded and exposed via `assets.rs` / `resources.rs::app_icon_file` for a
   future packaging/window hook.
3. **Native OS menu accelerators have no observed field.** GPUI
   `MenuItem::action` / `separator` in `gpui_app/mod.rs` does not expose an
   accelerator property; shortcuts are shown in in-shell menus only.
4. **Live OS decoration switching is not exposed.** `WindowDecorations` is set
   once in `WindowOptions` in `open_main_window`; the `native-bar` setting
   switches the shell-drawn chrome and persists for the next launch.
5. **In-process audio playback is not wired.** `platform::sound` resolves sound
   files but provides no playback; the app shell intentionally does not spawn
   external audio-player processes.
6. **Per-tab tree snapshots/training configs have pure adapters but no move
   tree persistence UI binding yet**; `SessionStore` supports the keys and tab
   cleanup, while workspace restore/save is wired.

## Remaining work

- Wire engine configuration/start from the Engines screen into
  `SupervisorHandle::start` (analysis actions already route through the handle,
  but no engine process is started by the shell yet).
- Pass `build_aux_window_data()` through `open_aux_window` so detached/auxiliary
  windows render live board/engine/report data instead of defaults.
- Add an in-process audio backend (or platform playback API) for sound assets;
  remove the no-op playback shortcut once available.
- Persist per-tab move-tree snapshots and training-tab configs from the UI
  (the `SessionStore` key/cleanup adapters exist).
- Wire the `online` HTTP transport to download/import UI actions; loopback
  OAuth and URL/format helpers exist in `online_bridge.rs`.

## Verification gaps / API risks

No cargo/rustc/test/binary run was performed for this change. GPUI code was
written by inspection against the workspace's pinned GPUI snapshot and Fast
usage patterns. Highest-risk compile points to verify first:

1. `WindowDecorations::Client` / `Window::toggle_fullscreen()` signatures
   (Fast uses `Server`, `zoom_window`, `minimize_window`, `remove_window`,
   `start_window_move`, `show_window_menu`, `is_fullscreen`).
2. `Menu::owned`, `MenuItem::action`, `cx.set_menus` and
   `gpui_component::GlobalState::global_mut().set_app_menus`.
3. `Stateful<Div>::tooltip` + `gpui_component::tooltip::Tooltip::build` and
   `.id` tuple inference in helper chains.
4. `gpui_component::input::{Input, InputState}` constructors/styling and
   `InputState::read(cx).value()`.
5. `cx.spawn`/`background_spawn` cleanup closures and borrow lifetimes around
   `Window`/`App` in listeners; `observe_window_bounds` and `window_bounds()`.
6. New screen modules' cross-crate API calls (`chess_core`, `engine`, `db`,
   `insights`, `tools`, `online`, `coach`, `trainer`) were checked by reading
   signatures but not compiled.
