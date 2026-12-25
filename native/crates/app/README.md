# `app` — pure state foundation + optional GPUI shell

GPUI-independent state models, transitions, persistence keys and unit tests for
the native rewrite, plus an optional GPUI application shell behind the
`gpui-app` feature. The default build imports nothing from GPUI and never spawns
a process.

## Modules

| Module | Responsibility |
| --- | --- |
| `route` | `Route` (`/`, accounts, databases list/detail, engines with `?selected=`, files, settings), path parsing/formatting and the `/databases` active-database redirect. |
| `tabs` | Workspace tabs (`TabType`, `GameOrigin`, `Tab`), active tab, dirty/unsaved guard, close with confirmation/force, close-others with dirty guards, replacement Analysis tab when the last closes, bounded reopen stack (`MAX_CLOSED_TABS`), session restore and tab helpers. |
| `layout` | Board mosaic layouts (`wb-windows-state-v5`, `wb-compact-windows-state-v4`, `wb-fullscreen-windows-state-v1`) with the exact default wide/compact/fullscreen nodes, `LayoutMode`, `ag-split:*` page split ratios, `training-rail-width`. |
| `windows` | Multi-window state: detached eval (`detached-engine`), report windows + running guard + `wb-game-report-window` geometry clamping + `wb-report-dock-side`, `wb-analysis-board-open`, Explain Moves (`wb-explain-moves-engine`, `explain-moves-limit`), rated/Elo (`elo-flavour-selected`), GM/calculation/assisted calculation/path-to-2000 (`path2000-board-v1-*`)/dataset analysis. |
| `engine_state` | Per-tab loaded engines, pinned/visible ids (v0.3.3 fallback rules), playing owners, `::kibitzer` instance identity, `engine::select_kibitzer` selection, Explain Moves owner, detached eval alias, try-pause/searching activity, pure `EngineEvent` transitions with stale generation/search rejection, and stale-reference cleanup when engines/tabs change. |
| `keybinds` | All 33 actions/names/default keys from `src/state/keybinds.ts`, `meta` → `cmd`/`ctrl` platform normalization, focus suppression, route/tab/repertoire context gating, `chess-keybinds-v1` JSON restore/serialize. |
| `persistence` | `SettingsStore` over `platform::{settings, paths, atomic}` with unknown-key preservation, recent files (≤10) add/dedupe/persist, engine/kibitzer matrices + pinned ids + seed flags, session tab encode/decode, `SessionSnapshot`/`SessionStore` (`config/session.json`) for workspace session restore/persist wiring, storage-key documentation. |
| `shell_model` | Pure shell wiring: ribbon tab/skeleton definitions, page tabs and titles, window-state geometry restore, persisted chrome flags (`wb-ribbon-collapsed`, `wb-show-statusbar`, `native-bar`), bounded notifications, modal state and the `EngineEventBridge` subscription boundary. |
| `gpui_app` *(feature `gpui-app`)* | Optional GPUI window bootstrap, action menus, in-shell shell chrome, route/tab/workspace hosts, notifications/modals, auxiliary window scaffolding. See [SHELL.md](SHELL.md). |

## Enabling the GPUI shell

The binary target `chess` is gated by `required-features = ["gpui-app"]` and
lives in `src/main.rs`:

```sh
cargo build -p app --features gpui-app
cargo run -p app --features gpui-app -- --route /settings
```

The feature enables optional workspace dependencies `gpui`, `gpui_platform`,
`gpui-component` and `ui` (with `ui/gpui-ui`). The default library build resolves
none of them. GPUI pins match the workspace `Cargo.toml` (Fast's GPUI snapshot).

## Storage keys

- **localStorage** (`settings.json`): settings defaults in
  `platform::settings::default_settings`, plus `chess-keybinds-v1`,
  `recent-files`, `default-engine-matrix-v1`, `default-kibitzer-matrix-v1`,
  `kibitzer-same-as-engines-v1`, `pinned-engine-ids`,
  `engine-defaults-seeded`, `fun-engines-seeded`,
  `standard-fun-engines-seeded`, `detached-engine`, `wb-explain-moves-engine`,
  `explain-moves-limit`, `wb-ribbon-collapsed`, `wb-show-statusbar`,
  `native-bar`, `wb-windows-state-v5`, `wb-compact-windows-state-v4`,
  `wb-fullscreen-windows-state-v1`, `wb-game-report-window`,
  `wb-report-dock-side`, `wb-analysis-board-open`, `ag-split:*`,
  `training-rail-width`, `elo-flavour-selected`, progress/record keys. Unknown
  keys are preserved verbatim; `sessions` can contain tokens and is never
  logged.
- **sessionStorage**: `tabs`, `activeTab`, `expanded-directories`,
  `database-view`, `database-conversion-state`, per-tab tree snapshots keyed by
  tab id, `training-tab-config:<tabId>`, `lichess_player_alias`. Native session
  wiring persists the shell-visible snapshot (`tabs`/`activeTab`/
  `expanded-directories`) via `SessionStore` (`config/session.json`).

## Remaining for GPUI rendering

- Feature screens (Accounts, Databases, Engines, Files, Settings, board/docks,
  training windows) and real engine command dispatch from the event bridge.
- Per-tab sessionStorage tree snapshots and training-tab config persistence
  adapters (shell-visible session snapshot wiring exists in `persistence`).
- Real font bundling (hook in `gpui_app::register_app_fonts`), embedded icon
  delivery through packaging/platform, drag-resizable splits, keybind recording
  UI and session/window save-back.

Tests are by inspection (not run in this change) and are colocated in each
module. See [SHELL.md](SHELL.md) for the GPUI shell architecture and known
compile/API verification gaps.
