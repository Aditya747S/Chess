# Native GPUI parity checklist

Source of truth is the current Tauri/React app at commit `6ec75e5` (tag
`v0.3.3`), including its engine kill fix, variant behaviour, kibitzer
selection and v0.3.3 Explain Moves/Game Report/UI additions. Typography/layout
baseline: native 100% equals old app at 125% font size (see
`design-baseline.md`); other sizes/locales must adapt better than the old CSS.

Tick an item `[x]` only when code clearly exists for it (conservative) **and**
note if UI/screenshot/runtime parity is still unverified. Most items remain
unchecked because only code-foundation pieces exist; no build/test/screenshot
parity run has been performed. Add `code:` notes for partial foundations.

Items are grouped by user-visible area; source paths are starting points.

## Global shell and interaction
- [ ] Custom title bar, app icon/subtitle, quick-access controls, window controls (OS-specific behavior: Linux/Windows/macOS, native vs custom decorations) — code: GPUI shell scaffold in `crates/app/src/gpui_app/`; OS behavior/visual parity unverified.
- [ ] Ribbon tabs: Home, Insert, Board, Training, Coach, Analysis, Engine, Library, Users, View — code: ribbon skeleton/tab definitions in `crates/app/src/shell_model.rs` + `gpui_app`; content/actions mostly placeholders.
- [ ] Ribbon collapse/expand, status bar, competition ribbon, docks/panels, move-control dock, clock/game-setup docks, eval panel, score/time controls — code: collapse/status bar/dock host scaffolding exists; competition/rich dock controls not ported.
- [ ] Workspace tabs: create, close, confirm unsaved changes, reopen, switch, rename, drag/reorder, restore across restart — code: pure tab model in `crates/app/src/tabs.rs` + shell wiring; session restore/drag reorder UI unverified.
- [ ] Workbench panels and resizable/mosaic layouts per page, remembered per page — code: layout/mosaic/split models in `crates/app/src/layout.rs`; drag-resize/persisted UI behavior unverified.
- [ ] All modals/dialogs/windows: focus trap, Escape/Enter, validation, confirmations, closing behavior — code: modal/notification primitives exist; full coverage unverified.
- [ ] Notifications/toasts, tooltips, context menus, menus, scroll areas, drag-and-drop — code: notification/menu/tooltip primitives exist; full behavior unverified.
- [ ] Global shortcuts and keybinds; shortcuts suppressed in text fields; game/move navigation keys — code: keybind model/dispatch in `crates/app/src/keybinds.rs` and shell hook; runtime coverage unverified.
- [ ] Native menu groups (Application/Edit/File/View/Help) and platform app menu — code: GPUI menu actions scaffolded; accelerators/platform parity unverified.
- [ ] Multi-window features: detached evaluation, deep analysis, engine events, rated/Elo/GM/assisted calculation/calculation training/path-to-2000 windows, dataset analysis, etc. — code: window-state models in `crates/app/src/windows.rs`; real windows/screens not ported.
- [ ] Deep links, command-line file opening, single-instance behavior, file associations, update check — not implemented.
- [ ] Print/print preview, PDF/print output, diagram/eval-chart rendering, image export (dom-to-image equivalent) — not implemented.

## Design system and customization
- [ ] Aero/workbench semantic tokens from `src/styles/theme.ts`, `aero.css`, CSS modules; light/dark schemes — code: `crates/ui/src/theme.rs` tokens/schemes exist; visual parity unverified.
- [ ] Theme presets: create/add/remove/rename, accent colors, surface presets, sync behavior — code: theme preset models exist in `ui::theme`; settings/UI flow not ported.
- [ ] Board customization: board themes/presets, 3D boards, textures/background images, piece sets, custom piece sets, coordinates menu, move-method setting (drag/select/both), animations — code: board style/asset-path/model options exist; full UI/customization flow unported.
- [ ] Clock styles and galleries, board square/piece galleries, font-size slider (70–150%, new 100% = old 125%, snap-to-5-within-1, preview drag, reset) — code: typography scale helpers exist; UI controls/galleries unported.
- [x] Settings migration: old font-size-v2 maps to font-size-v3 (old 125 -> 100); old keys preserved — code: `platform::settings` migration/helpers + tests present; not runtime-verified on real profiles.
- [ ] Sound selection and volume; sound assets — not implemented.
- [ ] All icons/assets/fonts match current app (Tabler icons and custom ribbon icons) — not implemented/bundled.
- [ ] Adaptive layout: longer translations and 70–150% text scale grow controls/rows/gaps from layout metrics; labels wrap/ellipsize with tooltips; no clipped or overlapping text in any shipped language — code: metrics/label/table policies exist; screen-level verification missing.
- [ ] Every translation key in all 19 locales; Arabic/CJK/Devanagari/Cyrillic shaping; fallback and interpolation — code: 19 locale JSONs embedded + fallback/interpolation runtime in `ui::i18n`; shaping/render parity not verified.

## Board, game and analysis
- [ ] Chessground-equivalent board: click/select/drag moves, premoves, legal-move dests, promotion, arrows, square markings, right-click annotations, check/king highlight, last move, coordinates, flipped board — code: pure board model/geometry/shapes + GPUI board renderer exist; interaction/render parity unverified.
- [ ] All variants UI: Standard, Chess960, Antichess/Giveaway, Atomic, Crazyhouse (pockets/drops), Horde, King of the Hill goals, Racing Kings, Three-check counters — code: variant-aware model/core support exists; UI affordances/parity unverified.
- [ ] Position setup/editing, FEN input/copy/search, PGN input/import/export, game selector, file info, move input/Go-mode input — code: core PGN/FEN/EPD support exists; UI flows unported.
- [ ] Eval bar, eval chart/history, material display, clocks/clock face, board bar/controls — not ported.
- [ ] Game notation/moves table/scoresheet, move cells, variations, annotations (Tiptap editor/markdown), comments, NAGs, opening name, move controls — code: tree/annotation/notation data models exist; UI/editor unported.
- [ ] Analysis panel: engine selection/settings (cores/hash/lines), MultiPV lines, score bubbles, engine logs, tablebase info, report/GameReport, Monte Carlo panel, Explain Moves, detached eval — code: engine/coach domain pieces exist; panel UI unported.
- [ ] Board analysis: arrows/threat view/annotation hints, auto-analysis controller, deep analysis modal — not ported.
- [ ] Analysis/game tabs, inserting moves/variations/null moves, promotion modal, opponent form, engine select, tabs opening/closing flows — code: tab/state models exist; board/game UI flows unported.

## Engines and coaching
- [ ] Engine manager page: add/edit/delete engine, engine form, local/fun engines, bundled engine seeding, engine options, variants engine modal, kibitzers modal, variant support preflight/discovery — code: engine config/types and app settings models exist; manager UI unported.
- [ ] Engine lifecycle: play engines, kibitzer processes, Explain Moves engine owner, detached eval, engine reuse, logs, stop/kill/crash handling, UI state — code: `engine` supervisor + app engine-state/kibitzer selection models exist; UI wiring unported.
- [ ] Engine playing: start/abort game, make move, resign, draw, game state/logs, clocks, opponent settings — not ported.
- [ ] Coach: Coach Is Watching, coach controller/messages/actions, hints, spy, plans, assisted calculation, calculation training, calculation windows — code: coach domain modules exported in `crates/coach`; app wiring/UI unported.
- [ ] Training setup/modals: training intro, levels, live state sync, opening training, game-derived training, theme blitz, tactical drills, STS, Mate15, endgame training/library, test suite, campaign/path-to-2000, daily test, vision training, resistance, Elo play/rated/GM training — code: trainer foundations exist for repertoire/FSRS/puzzles/leaks/progress subsets; many drill formats/UI flows missing.

## Accounts, online, databases, files
- [ ] Accounts page: Lichess/Chess.com account cards, personal cards/panels, auth, challenges/history, game download modal, account lists — not ported.
- [ ] Online/explorer: Lichess explorer, opening explorer/books (SQLite/Polyglot/polyglot factory), opening training — not ported.
- [ ] Databases page/view: add database, database list/selector, database panel/openings table, game table, game card/preview, filters/conditions/event/player search, piece/side inputs, FEN/SubFen editor, PlayerTable, PlayerCard, TournamentTable, TournamentCard, FIDE info, speed badge, Scoutfish query modal, database insights/deep panels, game collection hook behavior — code: db query/models exist; UI unported.
- [ ] Database operations: create/convert/import/export, pagination, search, position indexing, annotations, delete/edit, backups; current data stays compatible — code: db feature-gated operations/migrations/conversion/import/export helpers exist (unverified, not build-run); app worker wiring/UI unported.
- [ ] Files page: directory tree, file cards/icons, open/rename/delete/copy actions/modals/shortcuts, directories settings — not ported.
- [ ] Puzzles: add puzzle, puzzle board/list, solve/rating/advice/analysis/library/filters/make-dialog behavior — code: puzzle domain/DB read models exist; UI unported.
- [ ] Accounts/data utilities: profile/player cards, downloads, image import/vision, chess.com/lichess utilities, endgame library, Polyglot tools — not ported.

## Tournaments and settings
- [ ] Tournament setup (round-robin/knockout/custom pairings), engine/human mixing, prevalidation, live competition view/ribbon/standings, run/results/summary/games/fastchess setup, engine events
- [ ] Settings: board/pieces/base, sounds/volume, themes/presets, engine defaults/matrix, default kibitzers, keybinds, directories, storage, training resources, number inputs/switches/color controls, about/updater, data/permissions
- [ ] Settings persistence: same defaults/keys/behavior; font-size and locale persist; window state/layout restore

## Data, platform, performance, quality
- [ ] Existing settings/localStorage values migrated with backup and rollback — code: `platform::settings`/storage adapters + atomic backup primitives exist; real profile extraction/end-to-end verification missing.
- [ ] Existing databases (DuckDB/aix), engines.json, puzzles, accounts, training history load and write safely — code: db/platform/trainer foundations exist; real-data load/write verification missing.
- [ ] Atomic writes and crash safety; cancellation and partial import reporting; no source mutation — code: atomic write/backup and import/cancellation/report models exist; runtime/crash verification missing.
- [ ] Linux, Windows and macOS packaging/signing/updater/deep links/menus/dialogs/audio tested; store-build feasibility checked — not verified.
- [ ] Engine chaos tests (fake engine): start, handshake hang, crash/kill, stale-generation events, option-while-searching, flood/backpressure, shutdown/orphan cleanup — code: fake UCI + supervisor tests exist; not executed.
- [ ] Performance/RAM budgets verified (startup, frame time during streaming, large database/import, long sessions, bounded logs/channels) — not verified (bounded designs exist in code).
- [ ] Design/i18n lint: no raw font sizes or hardcoded UI strings; screenshot checks across locales and 70/100/150% — not verified.
