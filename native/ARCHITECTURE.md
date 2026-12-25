# Architecture

Crates:

| Crate | GPUI | Responsibility |
| --- | --- | --- |
| `chess_core` | no | Variant-aware rules, game tree, PGN/FEN/EPD, notation, opening classification |
| `engine` | no | UCI parsing, supervised engine processes, analysis streams, kibitzers |
| `trainer` | no | Repertoires, SRS, puzzles, leak detection |
| `db` | no | Current database formats, imports, filters, position search, insights, migrations |
| `platform` | no | Config/data paths, atomic persistence, settings migration, dialogs, updater, deep links |
| `ui` | yes | Aero design tokens, typography, i18n, widgets, board, charts, rich text |
| `app` | yes | Windows, shell, tabs, state, feature screens |

Domain crates (`chess_core`, `engine`, `trainer`, `db`, `platform`) must not
depend on GPUI.

## Engine lifecycle contract

`EngineSupervisor` is the only owner of child processes. Callers request
operations and subscribe to events.

States: `Stopped -> Starting -> Handshaking -> Ready -> Searching -> Stopping ->
Exited | Failed`. Every instance has an `engine_id` and a monotonically
increasing `generation`. Events from an older generation are ignored by
consumers. Exit/failure events always carry `ExitReason` (user stop, user kill,
spawn error, handshake timeout, protocol error, io error, app shutdown).

Rules:

- One writer owns engine stdin; replies and `bestmove` are read on dedicated
  reader threads.
- Set UCI options only while idle. If a search is running, stop it, wait for
  `bestmove`, apply the option, then resume.
- `analyze` replaces any prior search for the same owner. Cancellation always
  sends `stop` and waits with a timeout before falling back to kill.
- Logs are fixed-size ring buffers. High-volume output is bounded and batched.
- On app quit, stop then kill every child, wait for reaping, and leave no
  orphans. Unix: new process group. Windows: job object/kill-on-drop.
- Killing never depends on the engine obeying `quit` while busy: after sending
  `quit` with a short grace period, force-kill the child, unregister its pid
  and clear running/pondering/owner state (v0.3.3 behaviour). `Drop` must force
  kill too.
- Multi-owner rules from v0.3.3: a configured default kibitzer may be a second
  process of the playing binary; when no default is configured prefer an idle
  loaded compatible local engine, then the configured fallback, then a second
  process of the playing local engine, then another playing compatible engine.
- Engine stdout never blocks rendering. Consumers receive bounded channels.
- Spawn failure, crash during search, hang during handshake, and malformed
  output produce explicit failed/exited states and user-visible errors.

## Typography contract

- The baseline at 100% equals the current CSS at old root font size 125%
  (old 125% is the new 100%): rem-derived text and spacing baselines multiply
  by 1.25; fixed-px baselines stay at their CSS pixel values. New
  `font-size-v3` persists the scale (default 100, 70–150); old
  `font-size-v2`/`font-size` values migrate as `round(old / 1.25)` (old 125 →
  100, old 100 → 80, old 150 → 120), keeping old keys for rollback.
- No raw font size outside `ui::typography`.
- At 100% the baseline matches current screenshots. At other percentages the
  whole type scale changes together, and layout must wrap/ellipsize instead of
  clipping.
- The old CSS left some gaps/heights fixed and did not adapt perfectly to
  translations or font size. The native UI must adapt: control heights, row
  heights, padding and gaps come from `ui::metrics` (derived from the active
  text role line height plus scaled spacing tokens), never hardcoded pixels.
  Longer localized labels grow the control, wrap, or ellipsize with a tooltip;
  fixed-width areas (tables, toolbars, side panels) must stay usable without
  overlap. At 100% `en-US` the values match the current design.
- `FontMetrics`/layout helpers measure actual text where available; locale
  expansion tests use the longest shipped translations as well as a pseudo
  long-string case. Dialogs and panels scroll or grow rather than clip.
- OS scale factor (DPI) and app font scale are separate multipliers.

## i18n contract

- Flat JSON keys (dots are part of the key), same 19 locale codes, existing
  keys preserved. Missing keys fall back to `en-US`.
- Runtime interpolation, plural and fallback rules must match existing
  translations. CI checks key parity and placeholder parity per locale.
- No hardcoded user-facing strings, including native menus, errors, dialogs,
  notifications and updater messages.
- Bundle fonts covering every shipped script; verify shaping for Arabic, CJK,
  Devanagari and Cyrillic.

## Persistence and data safety

- Existing settings (including current WebView local storage keys), engine
  lists, databases and training data must be migrated with backup and
  rollback.
- Atomic writes: write temp file in same directory, sync, rename, retain
  previous copy. Do not hold database locks across UI operations.
- Stream large imports and query pages; never load whole PGNs/databases into
  memory. Cancellation retains committed batches and reports counts.

## Threading and memory

- Render/UI code runs on the GPUI main thread only. Never block it.
- Domain crates are synchronous or use dedicated worker threads; UI receives
  updates via channels/entities.
- Prefer bounded channels, fixed-capacity caches and streaming iterators.
  Avoid per-frame allocations and cloning large collections/strings.
- Engine streams coalesce updates per frame; logs and results have hard caps.

## Reference material

- Current app: repository root `src/`, `src-tauri/src/`.
- GPUI reference: `/home/aditya/Coding/Chess/Fast/fast` (crates `chess_core`,
  `engine`, `db`, `trainer`, `ui`, app infrastructure). Do not copy its theme
  or screens.
