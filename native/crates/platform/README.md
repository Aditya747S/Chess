# platform

Platform-independent foundations for the native Chess rewrite (no GPUI, no webview).

## Modules

- `paths` — resolves Tauri v2 / v0.3.3 directory layout (`app.chess.desktop`) for Linux/macOS/Windows, with custom directory overrides (`document-dir`, `databases-dir`, `engines-dir`, `puzzles-dir`) and helpers for settings/engines/log/lock paths.
- `atomic` — crash-safe file writes (temp in same dir, fsync, rename, previous-copy backup) and bounded reads with `.previous` fallback. Unchanged writes are not rewritten.
- `settings` — lossless flat localStorage map (`LegacySettings`) preserving unknown keys verbatim. Idempotent migration applies defaults and derives `font-size-v3` (70–150, integer %, default 100) from legacy `font-size-v2`/`font-size` (`old / 1.25`, clamped), without mutating old keys. Dump import helpers included.
- `storage` — legacy storage adapters:
  - `JsonDumpStorageAdapter`: imports a flat JSON localStorage dump (`key -> raw string` or typed JSON). Recommended/lossless path.
  - `ProfileStorageAdapter`: real path discovery + backup-safe extraction for WebKitGTK (Linux, SQLite `ItemTable`), WKWebView (macOS, SQLite `ItemTable`), and WebView2 (Windows, LevelDB log/sst scan). Sources are copied to a temp dir before parsing; the live profile is never mutated.
- `dialogs` — platform-neutral file dialog/open/reveal traits and `SystemOpener` (uses `xdg-open` / `open` / `cmd start`).
- `lock` — exclusive single-instance/data lock (`.instance.lock`) with bounded retry and stale-temp cleanup.

## Notes

- Settings and storage imports treat `sessions` as sensitive (may contain tokens); this crate does not log values.
- WebView2 LevelDB parsing is best-effort (log/sst record scan). When a real profile cannot be fully parsed, use a JSON dump export for a lossless import.
- No build was run in this workspace for this change.
