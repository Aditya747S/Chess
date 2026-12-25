# `trainer` crate

GPUI-independent training foundation for the native Chess rewrite. All code is
synchronous and path-free; callers pass epoch milliseconds (`i64`), seeds and
paths/keys in. No global state, no unbounded caches, and no dependency on GPUI.

## Scope implemented

- **Repertoire** (`repertoire.rs`)
  - Variant-aware arena (`Repertoire`, `RepNode`, `RepNodeId`) built from
    `chess_core::GamePosition`/`GameTree`; imports PGN via `parse_pgn` and
    merges multiple games/variations.
  - `Score`-side selection (`Side::{White, Black}`), SAN/UCI line insertion,
    tracks/moves with shared `Arc<str>` strings and compact `u32` arena ids.
  - Transposition-aware `PositionKey`: variant + FEN fields minus halfmove/
    fullmove clocks, retaining Crazyhouse pockets and Three-check counters.
  - Cards keyed by `(position, cleaned answer SAN)` so transpositions share
    scheduling state, coverage, gaps and drills without cloning the tree.
  - `coverage`, `card_status`, `gaps`, `all_drills`, `drills` (due oldest
    first, then new, deduplicated), `start_practice` resumable session,
    `grade`, exactly-once `submit_review` with bounded history (10,000).
  - Serialization round-trips (custom `Deserialize` rebuilds derived indexes).
- **Spaced repetition** (`scheduler.rs`, `review.rs`)
  - FSRS-4.5 formulas and default weights matching `ts-fsrs` 3.5.7 as used by
    the current app (`request_retention = 0.9`, `maximum_interval = 36500`,
    `enable_fuzz = true`).
  - Persisted `Card`/`ReviewLog` fields mirror the current app: `due`,
    `stability`, `difficulty`, `elapsed_days`, `scheduled_days`, `reps`,
    `lapses`, `state`, `last_review`. Timestamps are epoch milliseconds and
    deserialize from legacy ISO-8601 date strings too.
  - `Scheduler::{repeat, review, next_interval, next_review_times,
    get_retrievability, forget, rollback}`, `Rating`/`Grade`/`State` numeric
    compatibility, `Attempt` evidence mapping (`failures`/`reveals` -> Again,
    hints downgrade Good/Easy to Hard), `PracticeSession` queue/attempts/stats.
- **Puzzles** (`puzzle.rs`)
  - Lichess puzzle model with source (`Lichess` or `MyGame` personal puzzles),
    themes, rating filters, `PuzzleFilter`.
  - Streaming, bounded-line Lichess CSV reader (`LichessCsvReader`,
    `read_lichess_csv`) plus single-line `Puzzle::from_lichess_csv`.
  - Variant-aware `Solver` (`setup`, `play`, `play_uci`, `expected`, `hint`,
    `reveal_step`; alternative checkmates accepted), `PuzzleSession` with
    completion/timing/stats and resume serialization, Glicko-2 `PuzzleRating`.
  - Mistake hook: `leaks::mistake_hooks` yields pre-move FEN/position/prepared
    and played SAN; `Puzzle::from_mistake_hook`/`Puzzle::personal` construct a
    `MyGame` puzzle once the caller supplies the setup/solution line.
- **Leaks** (`leaks.rs`)
  - Transposition-aware `RepertoireIndex`, `find_leaks`, `find_book_gaps`,
    `RepertoireIndex::deviation`, all variant-aware and O(1) per ply lookup.
- **Progress** (`progress.rs`, `tactical.rs`)
  - Campaign/Path task progress (`TaskProgress`, sticky done, attempts, best),
    level/campaign completion and unlock threshold.
  - Washing machine queue (`WashQueue`, two clean cycles required).
  - Daily test history/strength attempts (capped), centipawn scoring,
    difficulty/Elo estimates, deterministic Mulberry32/FNV seeded selection.
  - Mate course blocks (pass with zero errors and non-zero time, best time,
    level unlock) with JSON round-trip.
  - Tutor progress (pass by winning both colours, points awarded once, rival
    unlock by points, summary).
  - Tactical jump-drill repetition (3/5/9/17 schedule, deterministic seeded
    repeats, error rewind, 2-cycle clean reinforcement).
- **Collections** (`collections.rs`)
  - Native collection readers for shipped formats: `.fns` (`parse_fns`),
    endings `.ini` (`parse_endings_ini`), mate `.lst` (`parse_mate_segments`,
    `parse_halfmate_lst`), games `.mfn` (`parse_games_mfn`), plus board-vision
    `.dkv`/`.vis` (`parse_find_all_moves_dkv`, `parse_board_at_a_glance_vis`).
    Also `normalize_fen` and `is_fen_like` helpers.
- **STS** (`sts.rs`)
  - STS `.ini` parsing (`parse_sts_ini`), per-move scoring (`score_for_move`),
    resumable session (`StsSession`/`record_sts_answer`/`next_sts_position`),
    block progress, and best-score normalization/update helpers.
- **Mate lines** (`mate.rs`)
  - `solution_to_uci`, `play_uci`, `legal_line`, `uci_line_to_san`,
    `build_mate_line`/`format_mate_line` (alternatives `-` supported),
    `mate_entries_from_fns`, bounded forced-mate search `find_mate_line`, and
    `pick_defender_move`.
- **Game-derived drills** (`game_derived.rs`)
  - Game replay/step extraction, capture/threat tactical features and answer
    scoring, legal-move counting, learn-a-game line/expected-move checks,
    half-mate (`mate*.lst`) parsing and staged drill state (hint/tries/solve),
    and drill/half-mate progress records.
- **Board vision** (`vision.rs`)
  - Coordinates/knight path, move-target listing, glance questions, memory
    placement check, move-sequence/apply-move-input/same-position helpers,
    game-window/recall-line builders, and best-score/time update helpers.
- **Resistance** (`resistance.rs`)
  - Resistance state/config, score normalization (mover POV -> user POV),
    strike/win evaluation, formatting, and persisted record update helper.
- **Campaigns** (`campaigns.rs`)
  - Campaign model/builders for map, railway, Everest and washer from native
    text sources; mate/endings/puzzle seed parsing (including mate turn
    resolution and `-` alternatives); Everest XPV decode and best-effort
    `.str` extraction; progress/unlock/next-node helpers and wash-queue helpers.
- **Path to 2000** (`path_to_2000.rs`)
  - Opening-line/player parsing, 6-level campaign builder from bundled text,
    transport legality/cost helpers, task/progress/unlock/completion helpers,
    and task icon mapping.
- **Shared format/line helpers** (`formats.rs`, `lines.rs`)
  - Bounded plain-text readers and parsers for shipped training formats
    (`.fns`, `.ini`, `.lst`, `.mfn`, `.dkv`/`.vis`, `.str`, tactic manifests)
    plus UCI/SAN replay, variation stripping and bounded mate-line helpers.
    `collections.rs` remains the stable collection API used by existing code;
    `formats.rs`/`lines.rs` are the shared low-level layer used by
    campaigns/sts/vision/game-derived code.

## Notes / remaining parity work

- `ts-fsrs` fuzz uses `seedrandom`; this crate uses a deterministic replacement
  seeded from review time and reps. Fuzz bounds/fields match, but the exact
  value inside the range can differ for the same timestamp. Short-term
  scheduling values (minutes) and review log shapes match FSRS-4.5.
- Legacy localStorage deck migration (Indian/ISO `deck-*` keys, `syncDeck`
  semantics keyed by full FEN, and preserving old `ReviewLog` history) belongs
  to platform/db migration; this crate accepts old `Card`/`ReviewLog` fields
  and ISO timestamps but does not read browser storage.
- PGN import currently uses `chess_core::parse_pgn` (collects games); streaming
  huge PGN files remains a platform/db concern. PGN files are treated as
  training lines, not user databases.
- Puzzle-database querying (DuckDB/SQLite) stays in `db`; this crate streams CSV
  and holds only session batches.
- `path_to_2000::build_campaign`/campaign builders compute tasks from in-memory
  text sources (no fetch/IO). The TS app's file loading/caching stays in the
  app layer.
- Everest `.str` parsing is best-effort (XPV/LABELS extraction) for shipped
  Lucas Chess files; malformed records are skipped.
- Board-vision attack/defense/threat classification uses legal-move based
  heuristics from FEN turn-flip views (no full coach engine); it covers the
  shipped drill cases but may differ on rare en-passant/illegal-flip edges.
  <!-- shortcut: turn-flip attack map instead of full attack generator; sufficient for shipped vision/game-derived drills, upgrade if drill parity requires exact attack masks. -->
- `find_mate_line` is a bounded minimax (small node budget / ply cap) matching
  the TS helper's intent; it may return `None` when the search budget is
  exhausted.

## Replacement Rust API (no TS/Tauri command layer)

The old TS/Tauri trainer command surface no longer exists. Native callers use
this crate directly:

- Repertoire: `Repertoire` / `Drill` / `PracticeSession` / `ReviewEvent`.
- Spaced repetition: `scheduler::Scheduler` + `review::PracticeSession`.
- Puzzles: `puzzle::Puzzle` (CSV/DB-row via `Puzzle::from_db_row`),
  `PuzzleSession`, `PuzzleFilter`, `PuzzleRating`.
- Campaigns/progress: `campaigns::*`, `path_to_2000::*`, `progress::*`,
  `tactical::*`, `mate::*`, `sts::*`, `vision::*`, `game_derived::*`.

Puzzle DB rows come from `db::puzzle_db` (`PuzzleDatabase`/`get_puzzle` etc.)
and map to the trainer domain via `puzzle::Puzzle::from_db_row(...)` (pass
themes from `db::get_themes_for_puzzle` when needed). Filesystem loading,
app-data paths and UI scheduling remain in the host/native app layer.
