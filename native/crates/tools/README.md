# `tools` crate — media, vision, tablebases, openings, endgames

GPUI-independent port of the v0.3.3 (`6ec75e5`) media/vision/sound/tablebase
and opening/endgame tool foundations. All chess rules come from `chess_core`.
Asset bytes stay in their original repository locations; nothing is re-encoded
or copied into this crate.

## Modules

| Module | v0.3.3 source | Contents |
| --- | --- | --- |
| `vision` | `src-tauri/src/vision.rs`, `ImportImageButton.tsx` | ChessQ Lite V4 644×644 antialiased resize + ImageNet normalization, placement/FEN decoding, exact error/limit messages, lazy cached Candle model (`cfg(feature = "candle")`), `image` file decoding (`cfg(feature = "image")`), default `" w - - 0 1"` import FEN helper |
| `vision_training` | `src/utils/visionTraining.ts`, `VisionTrainingModal.tsx`, `state/visionTraining.ts` | Re-exports the full board-vision drills/parsers from `trainer::vision` plus modal fallback helpers and `wb-vision-best-scores` key |
| `sound` | `src/utils/sound.ts`, `SoundSelect.tsx`, `VolumeSlider.tsx`, `src-tauri/src/sound.rs` | 8-collection catalog, exact file names, `standard` Check-suppression rule, 0.8 default volume, 75 ms throttle, decoded-asset cache/preload-once behavior, backend trait + concrete URL backend, Linux Range HTTP response/path-containment helpers |
| `assets` | `src/utils/boardAssets.ts`, `customPieceSets.ts`, `BoardSelect`/`PiecesSelect`/`CustomPieceSetModal.tsx` | 2D/3D board and piece-set catalogs/defaults/normalizers, custom set ids/CSS/preview/filename matching/missing-piece checks and localStorage size margin |
| `html_entities` | `src/utils/htmlEntities.ts` | Numeric and named entity decoding with unknown entities preserved |
| `gaviota` | `src-tauri/src/gaviota.rs`, `EndgameTrainingModal.tsx` | FEN→libgtb arrays (≤4 pieces, castling/EP rules), WDL outcome/DTM decoding, legal-move ranking, lazy serialized `libgtb` init/cache/probe (`cfg(feature = "gaviota")`, `gaviota-sys 0.1.28`) |
| `opening::rust_opening` | `src-tauri/src/opening.rs`, `game.rs` opening-book code, `main.rs` setup | TSV/FRC opening lookup table (by FEN/setup/name/position key, similarity search), `.pgn`/`.epd`/`.bin`/single-file `.zip` game-book selection, streaming/seek Polyglot game-book lookup, weighted choice, default opening-book install |
| `opening::polyglot` | `src/utils/polyglot.ts` | Polyglot 781-entry Zobrist key, castling/promotion move encoding+decoding, `.bin` read/write, dedupe/merge/uniform/weight scaling, PGN→book builder/streaming accumulator, book→PGN exporter, file helpers |
| `opening::polyglot_book` | `src/utils/polyglotBook.ts`, `lkopBook.ts` | 42-book bundled registry, `.lkop` parser, bounded per-session cache, `bookMovesForPosition` merge/percent/sort |
| `opening::sqlite_book` | `SqliteOpeningBook.tsx`, `src-tauri/data/opening_book.sqlite` | book-panel next-move/line stats/filter/play-line logic, read-only SQLite readers/search, observed schema writer |
| `opening::training` | `src/utils/openingTraining.ts`, `OpeningTrainingModal.tsx`, `OpeningTrainingController.tsx`, `ThemeBlitzModal.tsx`, `generate-opening-book.mjs` | 150-entry catalog parser/filter, book candidates/top/uniform/proportional/strict selectors, learn-moves session state machine, theme-blitz options, PGN book generator/writer |
| `opening::training_formats` | `src/utils/trainingFormats.ts` | FEN normalization, `.fns` and `.ini` parsers |
| `opening::endgame` | `src/utils/endgameLibrary.ts`, `src/data/endgames.ts` | three INI catalog sources, playable-FEN grouping, search, session cache, 12-entry built-in endgame catalog with translation keys |
| `opening::repertoire` | `src/components/files/opening.ts`, `tournament.ts` opening branch | tree→practice-position builder, branch-answer validation/deck sync, EPD/tournament opening FEN helper |

The crate also retains the concurrent tournament/simulation/time-control helpers
in `lib.rs`, `simulation.rs` and `simulation_runner.rs`.

## Features

```toml
# pure preprocess/placement + all opening/sound/gaviota-logic/asset APIs:
tools = { workspace = true }

# optional heavy features:
tools = { workspace = true, features = ["candle"] }       # full ChessQ Lite V4 (also "vision")
tools = { workspace = true, features = ["gaviota"] }      # libgtb FFI probing
```

## Usage examples

```rust
use tools::opening::polyglot::{polyglot_key, read_polyglot_book, book_to_pgn};
use tools::opening::polyglot_book::book_moves_for_position;
use tools::opening::rust_opening::{get_opening_from_fen, PolyglotBook};
use tools::opening::endgame::{load_endgame_library_from_public, search_endgame_entries};
use tools::opening::rust_opening::try_polyglot_book_move;
use tools::vision::{placement, imported_fen, resize_normalize, RgbImageBuffer};
use tools::sound::{SoundController, UrlSoundBackend};
use tools::gaviota::{parse_tb_position, outcome};
```

Resource layouts match v0.3.3:

- sound files: `sound/<collection>/{Move,Capture,Check,Castles}.mp3`
- vision model: `src-tauri/resources/vision/chessq-lite-v4.safetensors`
- Gaviota tables: `src-tauri/resources/gaviota/*.gtb.cp4`
- bundled Polyglot/LKOP books: `public/training/library/Openings/...`
- endgame catalogs: `public/training/endings{0,1,M}.ini`
- opening training JSON/TSV/FRC/SQLite data: `native/crates/trainer/data/openingTraining.json`,
  `src-tauri/data/{a..e,frc}.tsv`, `src-tauri/data/opening_book.sqlite`

## True external/platform boundaries

- **Audio device output**: v0.3.3 played sound in the WebView (`src/utils/sound.ts`,
  Web Audio) and only ran the localhost Range server on Linux
  (`src-tauri/src/sound.rs`). Native GPUI has no WebView; this crate provides the
  catalog/controller/cache and `SoundBackend` + `UrlSoundBackend` for the UI's
  audio device integration. Asset encoding/bytes are unchanged.
- **Tauri async command wrappers**: `#[tauri::command]` + `tokio::task::spawn_blocking`
  in `vision.rs`/`gaviota.rs` are replaced by synchronous APIs with the same
  outputs/errors; callers must run model/tablebase I/O off the UI thread.
- **Bundled model/tablebase files**: model loading (`candle`) and probing
  (`gaviota`) require the optional Cargo features and the shipped resource files;
  tablebase files themselves remain external resources, not embedded.
- **ZIP/Polyglot/strsim/SQLite deps**: match v0.3.3 (`zip 9.5`, `strsim 0.11`,
  `rusqlite` workspace bundled, `gaviota-sys 0.1.28`, `candle-core/nn 0.11`,
  `image 0.25.10`).
