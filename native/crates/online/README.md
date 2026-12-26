# `online`

GPUI-independent foundation for the v0.3.3 online/account/update services and
opening-book support in the native rewrite. Baseline: Tauri app at `6ec75e5`
(tag `v0.3.3`). No UI dependency; all network I/O takes `&dyn HttpTransport`
(production: `ReqwestTransport`, reqwest 0.13.5), so tests inject a fake.

> All code and tests here were written by inspection. No cargo/rustc/test run
> was performed in this pass.

## Source coverage (v0.3.3)

| v0.3.3 source | Native module | Notes |
| --- | --- | --- |
| `src-tauri/src/oauth.rs` | `oauth` | PKCE + CSRF, `preference:read`, `username` extra param, upfront CSRF rejection returning `authorized`, loopback `/callback`, token exchange via oauth2 5.0.0. |
| `src-tauri/src/updater.rs` | `updater` | `UpdateChannel` values `self-managed/store/package-manager`, env/marker/platform detection (`platform::updater` also has the same port). |
| `src-tauri/src/fs.rs` (`download_file`) | `download` | Space escaping, bearer token, progress, zip/tar/tar.gz extraction, archive detection; changed to bounded streaming temp-file writes. |
| `src/utils/http.ts` | `http` | `Chess/<version> (<repo>)` UA, fallback UA, `apiHeaders`, error mapping. |
| `src/utils/lichess/api.tsx` | `lichess` | Account, cloud eval + bounded cache, cloud best moves, explorer requests, game export, `convertToNormalized`, tablebase, FIDE lookup, import URL. |
| `src/utils/lichess/explorer.ts` | `explorer` | Exact variant keys (incl. `fromPosition`), ratings/speeds, URLSearchParams encoding for lichess and raw concatenation for masters, localStorage JSON Date handling. |
| `src/utils/chess.com/api.tsx`, `tcn.ts` | `chesscom` | Stats schema/order, archives/month filter, filtered download with variant tags, URL parsing, TCN decoding and PGN import. |
| `src/utils/chessdb/api.ts` | `chessdb` | JSON `queryall`/`querypv`, score conversion (cp/mate/dtz), bounded cache, best moves. |
| `src/utils/downloadOptions.ts` | `download_options` | Perf types, Lichess download URL (comma encoding, rated omission, sort/clocks), Chess.com rules/speed mapping, `ensureVariantTag`, game matching, validation. |
| `src/utils/session.ts`, `Accounts.tsx`, `AccountCards.tsx` | `session` | Exact `sessions` JSON shape (`accessToken`, `username`, `account`, `chessCom`, `stats`, `player`, `updatedAt`), add/replace/update/rename/remove/group helpers, redacted Debug. |
| `src/utils/updater.ts`, `src-tauri/tauri.conf.json`, Tauri updater `latest.json` flow | `updater` | Managed states never touch the network; self-managed fetches GitHub `latest.json`, semver compare, platform target selection/aliases, artifact download; pubkey/endpoint preserved. |
| `src/utils/polyglot.ts` | `polyglot` | Full 781-entry Zobrist table, keys, move encode/decode (castling/promotion/en passant), binary `.bin` read/write, dedupe/scale/merge, `buildBook`, `bookToPgn`. |
| `src/utils/polyglotBook.ts`, `src/utils/lkopBook.ts` | `polyglot_book` | Bundled book registry (50 books), Lucas `.lkop` parser, cached loader, `bookMovesForPosition` merging/percent/sorting. |
| `src/utils/openingTraining.ts`, `src/data/openingTraining.json` | `opening_training`, `opening_book` | Book candidates, top/weighted/uniform choices, strict mode, dataset JSON parser, next-line moves, line search (40 cap), PGN book generator. |
| `src-tauri/data/opening_book.sqlite` schema, `SqliteOpeningBook.tsx`, `scripts/generate-opening-book.mjs` | `opening_book` | SQLite `metadata`/`openings`/`fritz12_training` reader + writer helpers; PGN book formatting/tag escaping. |
| `src/utils/engines.ts` | `engines` | Local/remote/Go/Setting schemas, variant capability checks, Fairy-Stockfish download, public engine catalog URL/filter/with-fairy. |
| `src/utils/engineCatalog.ts`, `src-tauri/data/engine-catalog.json` | `engine_catalog` | Byte-identical catalog JSON + TS strength-band/UCI-Elo/skill overrides; platform/variant/ladder/installed helpers. |
| `src/utils/defaultEngines.ts`, `defaultEngineSetup.ts`, `funEngines.ts`, `gpuEngines.ts`, `engineCapabilities.ts`, `state/atoms.ts::visibleEngineIdSet` | `default_engines`, `engines` | Matrix apply/get, defaults/pinning, fun-engine presets/generation/planning, GPU pairing filter, config variant support, visible engine ids. |
| `src/utils/db.ts`, `AddDatabase.tsx`, `AddPuzzle.tsx`, `puzzles.ts` | `catalogs` | Database/puzzle catalog URLs/shapes, installed checks, download path names. |
| `src/utils/trainingResources.ts` | `training_resources` | Lucas GM list/manifest parsers, archive URLs, installed-size check, format table, resource dir helper. |

Adjacent v0.3.3 pieces are already ported in sibling crates and are not
duplicated as public APIs here: `platform::updater` channel detection
(`src-tauri/src/updater.rs`; duplicated in `online::updater`), `trainer::{formats,endgames,gm,mate,mate_course,
opening_training,tactics}` and `tools::opening::{rust_opening,training,
sqlite_book,polyglot}`. `src/utils/files.ts` is tab/session file orchestration
(UI state + Tauri dialogs/commands), covered by `app`/`db`.

## Key behaviours preserved

- Lichess Explorer is `https://explorer.lichess.org`; user agent is
  `Chess/<version> (https://github.com/Aditya747S/Chess)` with fallback
  `Chess (https://github.com/Aditya747S/Chess)`.
- OAuth uses only scope `preference:read` (not challenge/study), PKCE S256,
  random CSRF state, `username` extra query param, and silently answers
  `authorized` on CSRF mismatch without exchanging/emitting a token. Tokens are
  `SecretString` (redacted Debug/Display), never logged.
- `LichessAccount`, `LichessGamesOptions`, `MasterGamesOptions`, `ChessComStats`,
  `NormalizedGame`, `Session`, `UpdateCheck` keep v0.3.3 field names/casing and
  variant keys (`chess960`, `kingOfTheHill`, `threeCheck`, `fromPosition`, ...).
- Lichess download URL uses `URLSearchParams` encoding (`%2C` for comma lists,
  `+` for spaces, `encodeURIComponent` for player), omits `rated` when both
  kinds selected, and sets `sort=dateAsc&clocks=true`.
- Chess.com download filters rated/casual, rules, date range in ms; speed narrows
  standard only; bughouse is dropped; canonical `Variant` header is written when
  missing.
- Polyglot key/hash/move/IO exactly matches the shipped table and tests
  (`463b96181691fc9c`, `823c9b50fd114196`, ...). Book weights round/clamp to
  16 bits on write; `mergeBooks` sums and optionally flattens to 1.
- Engine catalog JSON is copied verbatim; only strength ranges/options differ
  from `rating±100` for cheng/ct800/eguzki/igel/k30/maia/patricia/stockfish/
  texel/fairy-stockfish, matching `engineCatalog.ts`. macOS Fairy-Stockfish
  returns `None` when no CPU arch is known (matches `engines.test.ts`); with an
  explicit arch the published x86_64 asset is offered.
- Update channels: Store/PackageManager return `UpdateCheck::Managed` with no
  network request; self-managed fetches only
  `https://github.com/Aditya747S/Chess/releases/latest/download/latest.json`,
  compares semver including prerelease rules, and selects exact or
  `darwin-universal` target.
- Errors are typed `OnlineError` values with `key()`/`message()` returning
  locale keys (existing `Home.Accounts.*`, `TimeControl.*`, `Databases.*`,
  `Openings.*`, `PolyglotFactory.*`, `Notifications.*`, `Common.*` keys are
  reused; `online.error.*` keys cover strings that were hardcoded in v0.3.3).

## API overview

- `http`: `HttpTransport`, `ReqwestTransport`, `HttpRequest`, `HttpResponse`,
  `DownloadRequest`, `DownloadSummary`, `CancelToken`, `RateLimiter` (5/s
  equivalent of the `governor` event limiter in `src-tauri/src/chess.rs`),
  `BoundedCache`, `api_headers`, `user_agent`, `init_user_agent`.
- `download`: `archive_kind`, `download_file` (streaming, bounded, cancellable,
  atomic temp write + `.previous`), `download_bytes`/`download_text`,
  `save_downloaded_file`, `extract_archive`, `DownloadProgress`,
  `verify_checksum` (no-op when expected is `None`), `ProgressEvent` in crate
  root.
- `oauth`: `OAuthSession::{new,with_redirect_uri,authorize_url,exchange_code,
  refresh_token}`, `OAuthTransport`, `OAuth2Transport`, callback parser,
  constant-time CSRF check, `spawn_callback_server`.
- `lichess`: `get_lichess_account(_opt)`, `LichessAccount::total_games/
  rating_stats`, `get_cloud_evaluation`, `get_cloud_best_moves`,
  `CloudEvalCache`, `get_lichess_games`, `get_master_games`,
  `get_player_games`, `get_lichess_game`, `convert_to_normalized`,
  `lichess_download_request`, `get_tablebase_info`, `get_fide_player`,
  `is_matching_fide_player`, `get_game_from_url`.
- `chesscom`: `get_chesscom_account(_opt)`, `get_stats`, `get_game_archives`,
  `filter_chesscom_archives`, `download_chesscom_games`,
  `download_chesscom_to_file`, `decode_tcn`, `chesscom_game_to_pgn`,
  `parse_chesscom_game_url`, `get_chesscom_game`.
- `chessdb`: `query_position_chessdb`, `query_best_chessdb`,
  `get_best_moves_chessdb`, `chessdb_eval_to_score`, `ChessDbCache`.
- `explorer`: `LichessGamesOptions`, `MasterGamesOptions`,
  `get_lichess_games_query_params`, `get_master_games_query_params`,
  `parse/serialize_*_options`, validation.
- `download_options`: `DownloadOptions`, `DownloadSpeed`, `lichess_perf_types`,
  `build_lichess_download_url`, `ensure_variant_tag`, `chess_com_game_matches`,
  `is_download_options_valid`.
- `updater`: `UpdateChannel`, `UpdateChannelExt::managed_message_key`,
  `LatestJson`, `AvailableUpdate`, `UpdateCheck`, `evaluate_update`,
  `check_for_update`, `download_update_artifact`, `is_newer_version`,
  `platform_target_key`, `select_platform_artifact`.
- `polyglot` / `polyglot_book` / `opening_training` / `opening_book`: listed in
  source coverage above, including `SqliteOpeningBook::{open,open_read_only,
  in_memory,metadata,openings,training_entries,insert_*}` and
  `generate_opening_book_pgn`.
- `engines` / `engine_catalog` / `default_engines`: engine schemas, catalog
  queries, default matrix/pinning, fun-engine presets/creation/planning, GPU
  filter, Fairy-Stockfish download, default engine catalog fetch/filter.
- `catalogs` / `training_resources`: catalog fetch/parse/install checks and
  download paths.

## True blockers / external boundaries (with source citations)

1. **Minisign update signature verification** is implemented by the Tauri
   plugin, not by app source: `src-tauri/Cargo.toml:72`
   (`tauri-plugin-updater = "2.14.1"`), key/endpoints in
   `src-tauri/tauri.conf.json` `plugins.updater`. This crate preserves
   `UPDATE_PUBKEY`, `signature` and the artifact URL and downloads the file;
   the platform updater/installer must verify the signature and apply/relaunch
   (`tauri-plugin-process`, Cargo.toml:73) before installing.
2. **OS packaging/install/relaunch and store/package-manager updates** are
   external: `src/utils/updater.ts` delegates `downloadAndInstall`/`relaunch` to
   the Tauri updater/process plugins and `src-tauri/src/updater.rs` delegates
   platform detection to OS layout checks (ported in `online::updater`).
   Our crate returns `UpdateCheck::Managed`/`Available` and downloads the
   artifact.
3. **OS protocol/deep-link registration** (`src-tauri/src/main.rs` plugin setup)
   and file dialogs/opener are platform-owned; the URL→PGN import logic
   (`src/utils/import.ts`) is ported in `lichess::get_game_from_url`.
4. **No online challenge API exists in v0.3.3.** "Challenge" in the source is
   the local daily Puzzle Challenge 101 (`src/components/puzzles/Puzzles.tsx`,
   `src/state/dailyTest.ts`), already in trainer/progress; no network endpoint
   was omitted.
5. **No checksum fields exist in v0.3.3 catalogs or updater metadata**; the
   engine/database/GM catalogs have no checksums, and the updater uses minisign
   signatures (blocker 1). `download::verify_checksum` is available if a future
   catalog supplies one; `None` is a no-op.
6. **Token refresh**: `src-tauri/src/oauth.rs` only performs authorization-code
   exchange and never requests/uses refresh tokens. `OAuthSession::refresh_token`
   is implemented generically through oauth2 `exchange_refresh_token` for
   future servers, but the Lichess flow does not call it, matching v0.3.3.
7. **Secure storage**: v0.3.3 stores `accessToken` as plain text inside the
   `sessions` WebView localStorage value (`src/state/atoms.ts:387`,
   `src/utils/session.ts`). This crate preserves that exact serialized shape and
   only provides a `SecretString` redaction/logging boundary; migration into
   `platform` settings doesn't encrypt it (platform README notes `sessions` is
   sensitive). OS keychain storage was not in v0.3.3.

## Tests (by inspection)

Inline `#[cfg(test)]` tests cover URL/query builders, response parsing and error
mapping, OAuth authorize/callback/CSRF/token exchange with a fake transport,
session serialization/merges, updater channels/semver/latest.json/platform
selection, download options/variant tags/Chess.com matching/TCN, Polyglot
hash/move/IO/build/merge/export and `.lkop`, opening JSON/SQLite/PGN generation,
engine catalog filters/ladder/fun/GPU/config capability, default engine
catalog filtering, rate limiter/cache bounds, and typed error keys.
