# `app` — pure state foundation + optional GPUI shell

GPUI-independent state models, transitions, persistence keys and unit tests for
the native rewrite, plus an optional GPUI application shell behind the
`gpui-app` feature. The default build imports nothing from GPUI and does not
spawn processes.

## Modules

| Module | Responsibility |
| --- | --- |
| `route` | `Route` (`/`, accounts, databases list/detail, engines with `?selected=`, files, settings), path parsing/formatting and the `/databases` active-database redirect. |
| `tabs` | Workspace tabs (`TabType`, `GameOrigin`, `Tab`), active tab, dirty/unsaved guard, close with confirmation/force, close-others with dirty guards, replacement Analysis tab when the last closes, bounded reopen stack, session restore and tab helpers. |
| `layout` | Board mosaic layouts (`wb-windows-state-v5`, `wb-compact-windows-state-v4`, `wb-fullscreen-windows-state-v1`) with exact defaults, `LayoutMode`, `ag-split:*` page split ratios, `MosaicNode::set_split_percentage_at` for dragging, `training-rail-width`. |
| `windows` | Multi-window state: detached eval, report windows + running guard + geometry clamping + dock side, analysis board open flag, Explain Moves, rated/Elo, GM/calculation/assisted calculation/Path to 2000/dataset analysis. |
| `engine_state` | Per-tab loaded engines, pinned/visible ids, playing owners, kibitzer identity/selection, Explain Moves owner, detached eval alias, try-pause/searching activity, pure `EngineEvent` transitions with stale generation/search rejection and tab cleanup. |
| `keybinds` | All 33 actions/names/default keys from v0.3.3, `meta` -> `cmd`/`ctrl` platform normalization, focus suppression, route/tab/repertoire context gating, `chess-keybinds-v1` JSON restore/serialize. |
| `persistence` | `SettingsStore` over `platform::{settings, paths, atomic}` with unknown-key preservation, recent files (≤10), engine/kibitzer matrices, pinned/seed flags, session tab encode/decode, storage-key documentation. |
| `resources` | Resource root resolution for packaged/dev fonts, icons, sound, openings, engines, vision/tablebase assets; font/icon discovery hooks. |
| `session_store` | Native `sessionStorage` adapter: flat JSON key -> raw string at `<app config>/session-storage.json`, exact v0.3.3 keys, backup fallback, tab restore/dirty-tree/active-database/expanded-dir helpers and WebView storage-dump import. |
| `shell_model` | Pure shell wiring: ribbon definitions, page tabs/titles, window-state geometry restore/writeback, persisted chrome flags, notifications/modals, shortcut display/recording helpers, locale names, `EngineEventBridge`. |
| `gpui_app` *(feature `gpui-app`)* | Optional GPUI shell bootstrap, menus, chrome, route/tab/workspace hosts, real feature screens, Settings, keybind recording, drag layout, session/window save-back and auxiliary windows. See [SHELL.md](SHELL.md). |

## Enabling the GPUI shell

The binary target `chess` is gated by `required-features = ["gpui-app"]` and
lives in `src/main.rs`:

```sh
cargo build -p app --features gpui-app
cargo run -p app --features gpui-app -- --route /settings
```

The feature enables optional workspace dependencies `gpui`, `gpui_platform`,
`gpui-component`, `ui` (with `ui/gpui-ui`), `chess_core`, `coach`, `db`,
`insights`, `online`, `tools` and `trainer`. The default library resolves none
of them. An optional `duckdb` feature enables `db/duckdb`.

## Storage keys

- **localStorage** (`settings.json`): settings defaults in
  `platform::settings::default_settings`, plus `chess-keybinds-v1`,
  `recent-files`, engine/kibitzer matrices, pinned/seed flags, detached/explain
  state, `wb-ribbon-collapsed`, `wb-show-statusbar`, `native-bar`,
  `wb-windows-state-v5` and compact/fullscreen variants, `wb-game-report-window`,
  `wb-report-dock-side`, `wb-analysis-board-open`, `ag-split:*`,
  `training-rail-width`, Elo/progress/record keys. Unknown keys are preserved
  verbatim; `sessions` can contain tokens and is never logged.
- **sessionStorage** (`<app config>/session-storage.json`): `tabs`, `activeTab`,
  `expanded-directories`, `database-view`, `database-conversion-state`,
  per-tab tree snapshots keyed by tab id, `training-tab-config:<tabId>`,
  `lichess_player_alias`. Values are stored as raw strings matching WebView
  sessionStorage; unknown keys are preserved.
- **window state** (`<app config>/.window-state.json`): label `main` geometry is
  restored at startup and written back on bounds changes preserving other
  labels/unknown fields.

## Current blockers and follow-up

- No `.ttf`/`.otf`/`.woff` font binaries exist in the repository;
  `register_app_fonts` loads external font files when supplied and otherwise
  falls back to system fonts.
- Pinned GPUI `WindowOptions` usage exposes no window-icon field; existing repo
  icons/logo are embedded as assets for packaging/future wiring.
- Observed GPUI `MenuItem` API exposes no native accelerator field; in-shell
  menus show platform-formatted shortcut hints.
- In-process audio playback is not wired; `sound_player` resolves assets without
  spawning external player processes.

Tests are colocated in each module (session store, layout, shell model,
persistence, tabs, keybinds, screens) and are not run in this change; see
[SHELL.md](SHELL.md) for GPUI compile/API verification gaps.
