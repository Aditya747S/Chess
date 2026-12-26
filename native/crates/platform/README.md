# platform

Platform-independent foundations for the native Chess rewrite (no GPUI, no webview). Written by inspection; not compiled/run in this workspace.

## Modules

- `paths` — resolves Tauri v2 / v0.3.3 directory layout (`app.chess.desktop`) for Linux/macOS/Windows, custom directory overrides (`document-dir`, `databases-dir`, `engines-dir`, `puzzles-dir`), training-resources dir, and helpers for settings/engines/log/lock/instance paths.
- `atomic` — crash-safe file writes (temp in same dir, fsync, rename, `.previous` backup), forced Unix mode support (`0600` for token-bearing settings primary/backup), and bounded reads with backup fallback. Unchanged writes are not rewritten.
- `settings` — lossless flat localStorage map (`LegacySettings`) preserving unknown keys verbatim. Idempotent migration applies defaults and derives `font-size-v3` (70–150, integer %, default 100) from legacy `font-size-v2`/`font-size` (`old / 1.25`, clamped), without mutating old keys. Saves are atomic and private (`0600` on Unix).
- `storage` + `leveldb` — legacy storage adapters:
  - `JsonDumpStorageAdapter`: flat JSON localStorage dump or `{localStorage, sessionStorage}` dump. Lossless fallback.
  - `ProfileStorageAdapter`: bounded path discovery + streaming copies into a private temp dir, then real extraction:
    - WebKitGTK/WKWebView SQLite (`ItemTable`/`ItemTableV2`/any key/value table) with WAL/SHM/journal sidecars, UTF-16LE/UTF-8/Latin-1 BLOB/TEXT decoding.
    - WebView2/Chromium LevelDB `.log` WAL (CRC32C, WriteBatch sequence + tombstones) and `.ldb`/`.sst` tables (footer/index/data blocks, prefix compression, Snappy), merged by highest sequence; tolerant Chromium key/value encodings; bounded raw marker scan fallback for damaged logs. `sessionStorage` (`map-<namespace>-<key>` / WebKit session dirs) stored separately and merged after localStorage.
    - Structured errors `StorageNotFound`/`StorageCorrupt`; bounded entries/bytes with `truncated` flag; source profiles never mutated.
- `instance` + `lock` — data lock with bounded retry, single-instance detection and CLI/cwd handoff over a `0600`-protected loopback/nonce endpoint, stale-lock recovery (`SingleInstance::poll` returns payloads), `0600` lock/endpoint files.
- `launch` — `file_from_args` verbatim port, `chess://import?url=` deep-link parser/validation, `LaunchEvent::{OpenFile, DeepLink}`, handoff conversion, drag-drop `.pgn` filter, temp-dir detection.
- `window_state` — Tauri window-state v2.5 `.window-state.json` map format/fields, `v033_configured` flags, bounded load/backup and atomic save without trailing newline.
- `logging` — Tauri log plugin compatible rotating `chess.log` (40,000 bytes, `KeepOne` default, `KeepAll`/`KeepSome`, `RotateOnOpen`, UTC line format, `0600` creation).
- `dialogs` — file/message dialog traits (`open`, `save`, `message`, `ask`), opener trait and `SystemOpener` (`xdg-open`/`open`/`cmd start`), URL scheme/whitespace validation, existing-path checks.
- `clipboard` — text clipboard trait, `SystemClipboard` (wl-copy/xclip/xsel, pbcopy/pbpaste, PowerShell Set/Get-Clipboard; bounded input/output, no logging) and `MemoryClipboard` (v0.3.3 only uses `navigator.clipboard.writeText`; no image clipboard).
- `desktop` — Linux icon/desktop identity port (`linux_app.rs`), Linux deep-link handler desktop entry (`chess-handler.desktop` + `xdg-mime`), Windows HKCU URI registration commands.
- `updater` — update channel detection (store/package-manager/self-managed + env/marker overrides), `latest.json` artifact selection, minisign update verification (genuine Tauri updater test vectors, streaming prehashed file verification + signed version semver check), verified atomic install (`install_verified_update_file` / `_bytes` streaming + `.previous` backup/rollback), bounded safe `tar.gz`/`zip` archive extraction (`install_verified_update_archive`), installer launch and relaunch helpers using `minisign-verify`, `base64`, `semver`, `flate2`, `tar`, `zip`.
- `sound` — sound pack discovery/lookup.

## Notes

- Settings/storage treat `sessions` as sensitive (may contain live tokens); values are never logged and copied profiles/settings/backups use private permissions on Unix.
- Exact on-disk WebView formats vary by runtime version; parsers are version-tolerant and a JSON dump export is the documented lossless fallback when a profile is damaged/unknown.
- Dependencies added directly to this crate (no workspace-root change): `base64 = "0.22"`, `flate2 = "1"`, `minisign-verify = "=0.3.0"`, `semver = "1"`, `tar = "0.4"`, `zip = "9.5"` (matching v0.3.3 `src-tauri/Cargo.toml` versions where applicable). `native/Cargo.lock` will be refreshed by the build (not edited per scope).
- No build was run in this workspace for this change.
