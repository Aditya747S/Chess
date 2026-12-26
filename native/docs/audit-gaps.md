# Parity audit gap tracker (from read-only audit of v0.3.3 vs native)

Status: open items must be fixed — no gaps allowed. Active agents are working
through them; update checkboxes as each is closed and verified by inspection
(no compilation has been run yet).

## P0 — feature-breaking

- [ ] CI/app features: include DuckDB, vision, Gaviota in build/test matrix; add cargo test commands; app `gpui-app` feature wiring (`native/crates/app/Cargo.toml`, `.github/workflows/build.yml`).
- [ ] Startup migration of existing WebView settings/profile: call `platform::storage` / `settings` importers before load; sessionStore legacy import (`app/src/persistence.rs`, `platform/src/storage.rs`).
- [ ] Bundled data seeding/resource use: copy bundled engines + seed `engines.json`, opening book, bundled repertoires, vision/gaviota resources; open DBs with aix extension; resource path lookup (`app/src/resources.rs`, startup).
- [ ] Training real wiring/persistence: load puzzle DB/bundled training data, use trainer domain sessions, persist progress snapshots; no hardcoded FEN fallback (`app/screens/training*`).
- [ ] Engine/game runtime: BestMove handling, clock tick, game play flows, UCI_Variant/variant engine probing, kibitzer runtime, logs capture/display (`engine` + `app`).
- [ ] Online explorer/import/catalog bridge functions wired to screens/actions, incl. deep-link/PGN URL import (`app/online_bridge.rs`).
- [ ] i18n: add/fix missing ~187 keys or point them to real v0.3.3 keys; remove hardcoded UI strings; validate every used key exists and all 19 locales stay complete (`ui/locales`, app/online/coach string sites).
- [ ] Settings keys parity: use v0.3.3 localStorage keys in `app/view.rs` (`show-dests`, `show-arrows`, etc.) and restore missing controls (theme/board/piece/sound/engine-matrix/training resources).
- [ ] Print + real modals/aux windows: print/preview/PDF/menus, tournament/engine-match/EPD/openings/kibitzers/engine-logs real renderers, CoreModal actions, multi-window live data for all aux windows, competition ribbon/live sync/game setup/opponents/engine events/galleries/custom pieces/theme picker/color pickers/clock gallery.
- [ ] Platform modules wired: game CLI/deep link/single-instance forwarding, Linux desktop identity, logging, clipboard, window-state; packaging associations (desktop `%U`/MimeType, macOS URL/document types, MSIX protocol/file associations).
- [ ] Updater: signature verification, install/unpack/relaunch/background check; release workflow emits `latest.json`/signatures/artifacts.
- [ ] Assets/fonts/icons: ensure untracked icons/assets are part of repo; bundle script fonts or explicit OS fallback policy; wire window icon/packaging.

## P1/P2 — behaviour/data risks

- [ ] No audible sound output: connect real audio backend (no in-memory-only queue, no external processes).
- [ ] DB workers/cancellation/progress + analysis-project persistence in DeepAnalysis; cloud engine types/requests (`chessdb`/`lichess`) and paths.
- [ ] Atomic writes for engine summaries and background settings updates; avoid off-thread lost updates; serialize UI/background persistence.

## Audit notes

- Some audit findings may overlap concurrent edits; re-check current files before changing.
- Audit snapshot: `public/ribbon-icons/` and several platform modules were untracked working-tree files.
