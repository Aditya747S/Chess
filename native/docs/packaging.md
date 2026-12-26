# Native packaging, CI and release guide

Baseline: Tauri v0.3.3 (`src-tauri/tauri*.conf.json`, `src-tauri/Info.plist`,
`src-tauri/Entitlements*.plist`, `scripts/build-msix.ps1`,
`scripts/prepare-windows-runtime.ps1`, `.github/workflows/build.yml` at tag
`v0.3.3`). Native app identity is `app.chess.desktop` / product `Chess` /
binary `chess` (`src-tauri/tauri.conf.json`, `native/crates/platform/src/paths.rs`).

## 1. CI jobs (`.github/workflows/build.yml`)

| Job | Trigger | Purpose |
| --- | --- | --- |
| `checks` | push (`main`, `v*` tags), PR, manual | Node guardrails: config/version/updater/associations, i18n, raw font sizes, bundled assets. |
| `test` | after `checks` | Pure crate tests (`chess_core`, `engine`, `trainer`, `coach`, `online`, `tools`, `insights`, `db`, `platform`, `ui`, `app`) plus feature tests: `db --features duckdb`, `tools --features vision,gaviota`, `ui --features gpui-ui`, `app --features gpui-app,duckdb,tools-vision,tools-gaviota --lib`. |
| `release` | tags `v*`, manual (not PR) | Creates the single GitHub Release (`v<package.json version>` on manual runs). |
| `source-archives`, `build-linux`, `build-windows`, `bundle-msix`, `build-macos`, `release-metadata` | after `release` | Package, sign, and publish artifacts. |
| `build-macos-mas` | `vars.MAS_ENABLED == 'true'` after `build-macos` | Signed Mac App Store `.pkg` (not attached to GitHub release). |

Build commands always pass all required features:
`--features gpui-app,duckdb,tools-vision,tools-gaviota` (app), and feature tests
cover `db --features duckdb`, `tools --features vision,gaviota`,
`ui --features gpui-ui`. The workflow runs `cargo fetch --manifest-path
native/Cargo.toml` with `CARGO_NET_GIT_FETCH_WITH_CLI=true` before every Rust
job. Linux installs GPUI/X11/Wayland/fontconfig/Vulkan, Candle/Clang, DuckDB/aix,
Gaviota, audio, Flatpak, fpm and AppImage dependencies.

The committed `native/Cargo.lock` predates the optional GPUI/DuckDB/Candle/
Gaviota dependencies (see `native/crates/platform/README.md`); CI refreshes it
with `cargo fetch` before building. Commit a refreshed lockfile when convenient
for `--locked` reproducibility.

### Guardrail scripts (`native/packaging/check-*.mjs`)

Run directly with Node 26:

- `node native/packaging/check-config.mjs` — package/native version match, tag
  match, updater pubkey/endpoint equality between `src-tauri/tauri.conf.json`,
  `platform::updater` and `online::updater`, minisign pubkey decode, required
  feature strings in the workflow, and association entries in Linux/macOS/
  Windows packaging templates.
- `node native/packaging/check-i18n.mjs` — all 19 locales, en-US key coverage,
  placeholder parity (plural forms may omit variables, never invent unknown
  ones), and every key referenced by `t(...)`, `t_locale(...)`, `_key:` fields,
  `keys::CONST` and shell/ribbon tables exists in en-US (plural base keys match
  `_one/_other/...`).
- `node native/packaging/check-raw-font-sizes.mjs [paths...]` — mirrors
  `ui::typography::audit_raw_font_sizes`; fails numeric `text_size`/`font_size`
  in `native/crates/app/src/gpui_app/screens` unless marked `typography-ok`.
- `node native/packaging/check-assets.mjs` — bundled runtime assets that cannot
  be generated at build time are present and non-empty (`public` boards/pieces/
  ribbon icons/training/repertoires, `sound`, openings, vision weights, Gaviota
  tables, engine catalog, icons). Fonts are optional: no font binaries exist in
  this repository; `native/crates/ui/src/theme.rs` and `gpui_ui.rs` use the
  system Noto/Liberation/DejaVu fallback and `register_fonts` will register
  `fonts/*.ttf|otf` when packaged.

## 2. Runtime payload layout

`native/packaging/prepare-dist.mjs` stages one identical payload for all
platforms (matching `native/crates/app/src/resources.rs` and
`gpui_app/assets.rs` probing roots):

```
chess(.exe)                  sound/<collection>/*.mp3
aixchess.duckdb_extension    openings/opening-training-book.pgn
engines/catalog.json         openings/opening_book.sqlite
engines/<id>/<binary>        gaviota/*.gtb.cp4
public/                       vision/chessq-lite-v4.safetensors (+licenses)
public/ribbon-icons/          icons/icon.png|128x128@2x.png|...
public/training/              fonts/ (only if font files are added)
public/repertoires/           icons/icon.icns, icon.ico, StoreLogo, Square*
```

Bundled engines staged by `scripts/stage-engines.mjs` + workflow steps:
`lc0-cpu`, `lc0-gpu`, `stockfish`, `fairy-stockfish`, `reckless` (plus Lucas
catalog engines where the upstream archive exists). Windows also stages the
MSVC runtime DLLs via `scripts/prepare-windows-runtime.ps1` into the payload.
The mac engine names/paths in the catalog are unchanged from v0.3.3.

## 3. Platform packaging and associations

| Platform | Formats | Desktop/registry associations | Payload paths |
| --- | --- | --- | --- |
| Linux | portable `.tar.gz`, `.deb`, `.rpm`, `.AppImage`, `.flatpak` | `native/packaging/linux/app.chess.desktop.desktop`: `Exec=chess %U`, `Icon=app.chess.desktop`, `StartupWMClass=app.chess.desktop`, `MimeType=x-scheme-handler/chess;application/vnd.chess-pgn;application/x-chess-pgn;text/x-chess-pgn;`; hicolor 32/64/128/256 icons. Flatpak app-id `app.chess.desktop`; AppImage `.DirIcon`/`AppRun`. | `.deb`/`.rpm` and AppImage: `/usr/lib/chess/*`; AppImage `/usr/bin/chess`; Flatpak `/app/bin/chess`, `/app/lib/chess/*`. |
| Windows | portable `.zip`, NSIS `-setup.exe`, `.msi`, `.msix`, `.msixbundle`, `.msixupload` | `native/packaging/windows/AppxManifest.xml.template`: `windows.protocol Name="chess"` and `windows.fileTypeAssociation` `.pgn`. `installer.nsi` and `installer.wxs` write HKCU `Software\Classes\chess` URL scheme and `Software\Classes\Chess.pgn` / `.pgn` associations (uninstall removes chess scheme/ProgId and only removes `.pgn` if owned). | All formats contain the staged payload next to `chess.exe`; MSIX also uses `Assets\StoreLogo.png`, `Square44x44Logo.png`, `Square150x150Logo.png`. MSIX default identity `app.chess.desktop`, publisher `CN=Aditya Sharma` (`vars.MSIX_*` override) matching v0.3.3 `scripts/build-msix.ps1`. |
| macOS | `.app` zip, `.app.tar.gz`, `.dmg`, MAS `.pkg` | `native/packaging/macos/Info.plist.template`: `CFBundleIdentifier=app.chess.desktop`, `CFBundleURLTypes` scheme `chess`, `CFBundleDocumentTypes` + exported UTI `org.chess.pgn` for `.pgn` (`application/vnd.chess-pgn`, `application/x-chess-pgn`), `ITSAppUsesNonExemptEncryption=false`, board-games category. Normal builds sign with `src-tauri/Entitlements.plist`; MAS uses `Entitlements-MAS.plist` + embedded profile. | `Chess.app/Contents/MacOS/chess`, resources in `Contents/Resources/*` (including `public`, `icons`, `fonts` if present, `engines/catalog.json`, `aixchess.duckdb_extension`). |

Note: v0.3.3's `src-tauri/tauri.linux.conf.json` placed the AppImage extension
under `/usr/libexec/chess/`; the native resolver in
`native/crates/app/src/resources.rs` probes `../lib/chess` (and
`../share/chess`), so native packages place it at `/usr/lib/chess/` (Flatpak
`/app/lib/chess/`).

## 4. Updater and release metadata

`release-metadata` downloads all `Chess-*` artifacts, writes
`release-assets/latest.json` and `SHA256SUMS.txt`, uploads them as workflow
artifacts, and attaches both to the GitHub Release. Schema matches
`native/crates/platform/src/updater.rs` (`LatestJson`) and
`native/crates/online/src/updater.rs` (`LatestJson`, `platform_target_key`),
with Tauri updater target keys:

| Target key | Updater artifact | Format |
| --- | --- | --- |
| `linux-x86_64` | `Chess_<ver>_amd64.AppImage` | AppImage (self-managed via `APPIMAGE`) |
| `linux-aarch64` | `Chess_<ver>_aarch64.AppImage` | AppImage |
| `windows-x86_64` | `Chess_<ver>_x64-setup.exe` | NSIS (`updaterJsonPreferNsis`) |
| `windows-aarch64` | `Chess_<ver>_arm64-setup.exe` | NSIS |
| `darwin-aarch64` | `Chess_aarch64.app.tar.gz` | app tar.gz |
| `darwin-x86_64` | `Chess_x64.app.tar.gz` | app tar.gz |

Each platform job signs its updater artifact with
`@tauri-apps/cli@2.12.4 signer sign --app-version <version>` using
`TAURI_SIGNING_PRIVATE_KEY`/`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, verifies the
`.sig` is a base64 minisign signature, matches the configured pubkey (from
`platform::updater::UPDATE_PUBKEY`), and embeds
`version:<version>`/`file:<name>` in the trusted comment
(`native/packaging/update-manifest.mjs`). `.sig` files are uploaded/attached
next to the artifacts.

Channels match `platform::updater` / `online::updater` and are preserved by
packaging: Linux AppImage = self-managed (`APPIMAGE`), `.deb`/`.rpm` =
package-manager, Flatpak = store (`FLATPAK_ID`); Windows NSIS/MSI =
self-managed, MSIX under `WindowsApps` = store; macOS app = self-managed,
Homebrew paths = package-manager, MAS receipt = store. `latest.json` uses
immutable release-tag URLs and the updater endpoint remains
`https://github.com/Aditya747S/Chess/releases/latest/download/latest.json`.

## 5. Release steps

1. Bump the version in both `package.json` and `native/Cargo.toml`
   (`[workspace.package].version`) — `check-config.mjs` enforces equality and
   enforces `GITHUB_REF_NAME == v<version>` on tag pushes.
2. Ensure all assets are committed: `public/ribbon-icons/` (was untracked in the
   audit snapshot), `native/packaging/**`, `native/docs/packaging.md`, source
   changes. Commit a refreshed `native/Cargo.lock` if you want `--locked`
   builds.
3. Configure repository secrets:
   - `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` — required
     for Linux/Windows/macOS updater signatures and `latest.json`; public key
     must match `src-tauri/tauri.conf.json` `plugins.updater.pubkey` and
     `UPDATE_PUBKEY` constants.
   - Optional Apple: `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`,
     `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID`
     (without them macOS builds are ad-hoc signed with
     `src-tauri/Entitlements.plist`).
   - Optional MAS: `MAS_ENABLED` repository variable, `MAS_CERTIFICATE`,
     `MAS_CERTIFICATE_PASSWORD`, `MAS_INSTALLER_CERTIFICATE`,
     `MAS_INSTALLER_CERTIFICATE_PASSWORD`, `MAS_SIGNING_IDENTITY`,
     `MAS_INSTALLER_IDENTITY`, `MAS_PROVISIONING_PROFILE`,
     `APPLE_TEAM_ID`, and optional `APPLE_API_KEY_ID`/`APPLE_API_ISSUER`/
     `APPLE_API_KEY` for App Store Connect upload.
4. Optionally set repository variables `MSIX_IDENTITY_NAME`,
   `MSIX_PUBLISHER`, `MSIX_PUBLISHER_DISPLAY_NAME` to partner-center values.
5. Push a tag `v<version>` (or run the workflow manually on `main`). `checks`
   and `test` must pass; `release` is created once; platform jobs build, sign,
   and attach artifacts; `release-metadata` attaches `latest.json` and
   `SHA256SUMS.txt`.
6. Verify the release:
   - Linux: `.deb`, `.rpm`, `Chess_<arch>_linux_portable.tar.gz`,
     `Chess_<ver>_<arch>.AppImage` + `.sig`, `Chess_<arch>.flatpak`;
   - Windows: `Chess_<arch>_portable.zip`, `Chess_<ver>_<arch>-setup.exe` +
     `.sig`, `Chess_<ver>_<arch>_en-US.msi`, `Chess_<ver>_<arch>.msix`,
     `Chess.msixbundle` + `Chess.msixupload`;
   - macOS: `Chess_<ver>_<arch>_macos.zip`, `Chess_<arch>.app.tar.gz` + `.sig`,
     `Chess_<ver>_<arch>.dmg`; optional MAS `.pkg` artifact;
   - source `.zip`/`.tar.gz`, `latest.json` with six platform keys, and
     `SHA256SUMS.txt`.

## 6. True external blockers / unverified risks (source citations)

- **Signing keys/certificates are external secrets** — minisign private key
  (`src-tauri/tauri.conf.json` `plugins.updater.pubkey`; native constants in
  `native/crates/platform/src/updater.rs` / `online/src/updater.rs`), Apple
  Developer ID/notarization credentials (`src-tauri/Entitlements.plist`), MAS
  certs/provisioning profile/App Store Connect key (`Entitlements-MAS.plist`),
  and Microsoft Store Partner Center identity. No signing, notarization, or
  Store submission was executed here; required secrets/vars are listed above.
- **MSIX is intentionally unsigned** (Store re-signs submissions) as documented
  in `scripts/build-msix.ps1`; NSIS/MSI are unsigned like v0.3.3
  (`src-tauri/tauri.conf.json` `bundle.windows.certificateThumbprint: null`).
- **App-side updater verification/install wiring**: `native/crates/app/src/gpui_app/online_bridge.rs`
  downloads `update.url` but does not yet call `platform::updater::verify_update_file`
  / `install_verified_update_*` or relaunch. Packaging provides signatures and
  `latest.json` verified by those platform helpers; wiring the final install
  step is outside this packaging-only change (cf. `native/crates/online/README.md`
  blocker 1/2).
- **Fonts**: no `.ttf`/`.otf` binaries exist in the repository. The app uses
  OS font fallback (`native/crates/ui/src/theme.rs` `SANS_STACK`,
  `native/crates/ui/src/gpui_ui.rs` `register_fonts`), and v0.3.3 did not bundle
  fonts in `src-tauri/tauri.conf.json`. `prepare-dist.mjs` copies `fonts/` if
  font files are added later; bundling Noto/CJK/Arabic/Devanagari files is a
  separate asset/licensing decision.
- **Untracked assets/commit state**: `public/ribbon-icons/` was untracked in the
  audit snapshot; `check-assets.mjs`/`prepare-dist.mjs` require it at build time.
  No commit was created in this task; all new `native/packaging/**` and
  `native/docs/packaging.md` files and source fixes from concurrent work must be
  committed before tag CI sees them.
- **Windows runtime redistribution**: `scripts/prepare-windows-runtime.ps1`
  depends on the runner's Visual Studio redistributable layout; if absent it
  warns and relies on the system VC++ runtime (unchanged from v0.3.3).
- **No compilation/execution verification**: per task constraints no
  `cargo build`/`cargo test`/packaging/signing commands were run locally. Only
  static inspection, `node --check`, `bash -n`, YAML parsing, and read-only
  Node guardrail runs were performed. Compiler/platform assumptions (GPUI 0.3
  and gpui-component rev `141aa755`, Candle/gaviota-sys linking, DuckDB git
  build, runner tools) remain to be proven by the first CI run.
- **v0.3.3 source gaps not packaging-owned**: some app/backend runtime parity
  items (`native/docs/audit-gaps.md`, e.g. updater install flow, DB worker
  wiring, real audio output) are source-crate work owned by other changes; this
  change only closes CI/build/packaging/release metadata gaps.
