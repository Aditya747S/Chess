<div align="center">
  <img width="115" height="115" src="src-tauri/icons/icon.png" alt="Chess">

  <h3 align="center">Chess</h3>

  <p align="center">A modern desktop chess workbench (GPL-3.0) — v0.4.0 Rust-native rewrite.</p>
</div>

Chess is a desktop workbench for playing, studying, and analysing chess games.

**v0.4.0** is the in-progress all-Rust native (GPUI) rewrite. The legacy Tauri app at `v0.3.3` (`6ec75e5`) remains the behavioural/visual parity baseline while native screens and wiring are completed.

![Chess Workbench analyzing a game](Infinite%20Analysis.png)

## Variants

Every chess variant from lichess is integrated with the app:

**Standard · Chess960 · Crazyhouse · Atomic · Horde · King of the Hill · Racing Kings · Three-check · Antichess (Giveaway)**

The same variant-aware pipeline powers everything—boards, legal moves, notation, PGN import/export, databases, engine play, analysis, reports, coaching, and tournaments. Crazyhouse pockets let you drop pieces with a click or a drag, Chess960 castling highlights the proper rook-square destinations, Three-check counters and King-of-the-Hill goal squares are displayed right on the board, and Atomic, Horde, and Racing Kings outcomes are handled natively by the rules engine.

## Engines and kibitzers

- **Full UCI support:** Use your favourite UCI engines for playing, deep analysis, game reports, and coaching.
- **Automatic variant discovery:** Variant support is read directly from each engine's `UCI_Variant` option list, so custom engines work out of the box without hardcoded names.
- **Pre-flight checks:** Before a game, report, explanation session, or tournament begins, the app verifies variant support with a quick dry-run search in a temporary process.
- **Single-process play:** When you play against an engine, it stays in a single process that feeds both the evaluation bar and the engine panel.
- **On-demand kibitzers:** Coach hints, spy, threatened squares, plans, assisted calculation, Explain Moves, and detached evaluation run in separate kibitzer processes—and only while those features are actually turned on.
- **Flexible engine reuse:** A kibitzer can reuse your playing engine's binary as a second process with its own separate options.

## Analysis and training

- **Multi-engine analysis** with an evaluation bar, board arrows, threat view, and live engine logs.
- **Opening book and explorer**, including Lichess explorer integration for whichever variant you are studying.
- **Explain Moves** for any engine you are testing, backed by dynamic variant validation.
- **Active coaching tools** including Coach Is Watching, dynamic hints, spy, plans, and assisted calculation.
- **Calculation training** with full support for pocket drops during assisted calculation.
- **Dataset analysis** where you can set default and fallback engines per variant and per time control.
- **Repertoire preparation** built around spaced repetition.

## Tournaments and engine matches

- Set up round-robin, knockout, or custom pairings with per-game rules across every supported variant.
- Mix humans and engines in the same event (`Player 1`, `Player 2`, and so on).
- Follow live matches in a dedicated competition window and ribbon, complete with a standings popup.
- Every engine is pre-validated against all scheduled variants before the tournament kicks off.

## Other features

- Import, store, and analyse your games from [lichess.org](https://lichess.org) and [chess.com](https://chess.com).
- Build, manage, and search large game databases with filters and fast position search.
- Install and manage engines and databases without hassle.
- Adjust the left/right split panes in the Accounts, Databases, Files, and Engines managers—your layout is remembered per page.
- Navigate cleanly through a ribbon-based desktop shell organised into Home, Insert, Board, Training, Coach, Analysis, Engine, Library, Users, and View tabs.

## Builds

Release builds are produced by GitHub workflows (no local build required). The native Rust workspace lives in [`native/`](native/) (`chess` binary, GPUI app feature); see [`native/README.md`](native/README.md) and [`native/STATUS.md`](native/STATUS.md) for architecture/status.

The legacy Tauri shell (`src-tauri/`) is kept only as the v0.3.3 parity reference.

## License

Chess is licensed under GPL-3.0. Some of the bundled chess piece sets are distributed under their own separate licenses.