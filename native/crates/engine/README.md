# `engine`

GPUI-independent UCI parsing and supervised engine processes. `EngineSupervisor`
is the only public API that spawns or signals a child process; callers use
cloneable `SupervisorHandle`s for commands and bounded `EventReceiver`s for
updates.

## Lifecycle and state machine

Each `EngineId` is owned by one persistent worker thread. `start(config)`
allocates a new monotonically increasing `Generation`, records it as current,
and asks that worker to replace its process. Killing/reaping the old process
happens inside the worker, never on the caller's thread.

```text
Stopped -> Starting -> Handshaking -> Ready -> Searching -> Stopping
                         |              |          |           |
                         v              v          v           v
                      Failed/Exited  Exited/Failed/Stopping   Exited/Failed
```

- `Starting`: `start` accepted; previous process (if any) is force-killed and
  reaped; new child spawned with stdin/stdout/stderr pipes.
- `Handshaking`: sends `uci`; on `uciok` applies configured options and
  `debug on` if configured, then sends `isready`; `readyok` moves to `Ready`.
  The whole handshake is bounded by `handshake_timeout`.
- `Ready`: idle. `analyze` sends `position` then `go` and moves to `Searching`.
- `Searching`: analysis `info` lines become `AnalysisInfo`; a normal `bestmove`
  moves to `Ready` and emits `BestMove`. A cancelled search drops output after
  `stop` and drops its `bestmove`.
- `Stopping`: either a search cancellation (`stop` sent, waiting for
  `bestmove` with `stop_timeout`) or a process exit (`stop`+`quit` for user
  stop/app shutdown, `quit` only for user kill, with the relevant timeout/deadline).
- `Exited`: process exited for a non-failure reason (`UserStop`, `UserKill`,
  `AppShutdown`, `Crash`).
- `Failed`: spawn error, handshake timeout, protocol error (malformed output or
  ignored `stop`), or I/O error.

Only one process per `EngineId` is live. A new `start` for the same id kills and
reaps the old child first.

## Event ordering

Every `EngineEvent` carries `engine_id`, `generation` and `search_id: Option<u64>`.
Events are emitted to each subscriber in this order:

1. Guard transitions emit `StateChanged(new_state)` first.
2. Handshake success: `StateChanged(Ready)` then `Ready(EngineInfo)`.
3. Search start: `StateChanged(Searching)` (with `search_id`); then zero or more
   `AnalysisInfo` events (each with `search_id`).
4. Completed search: `StateChanged(Ready)` then
   `BestMove { best, ponder }` (with `search_id`).
5. Cancelled search: stale `AnalysisInfo`/`BestMove` are not emitted; after the
   engine's `bestmove` the worker applies pending options / `ucinewgame`, emits
   `StateChanged(Ready)`, then launches any replacement/resumed search and emits
   `StateChanged(Searching)`.
6. Exit/failure: process is killed/reaped and pid unregistered **before**
   `StateChanged(Exited|Failed)` followed by `Exited(reason)` or `Failed(reason)`.
7. `Log` events are emitted as lines are sent/received or killed/reaped; ring
   buffer contents remain available through `handle.log(id)` after exit.

When a new generation starts for an `EngineId`, the supervisor drops any later
event whose generation is older than the current one. Consumers should still
filter on `(engine_id, generation)` defensively.

## Commands and timeouts

- **No other public API spawns processes.** One worker thread per engine owns
  the child and is the single stdin writer. Dedicated stdout and stderr reader
  threads parse/read bounded lines and push bounded messages to the worker.
- **Options while idle.** `set_option` on a searching engine sends `stop`,
  waits for `bestmove` (bounded by `stop_timeout`), applies the option while
  idle, then resumes the same request. If the engine ignores `stop`, it is
  killed and reported as `Failed(ProtocolError)`.
- **`analyze` replaces a prior search.** New analyses cancel the active search
  with `stop` and replace pending replacements; only the newest pending request
  is kept. `cancel_owner` only cancels when the owner tag matches.
- **Kill does not depend on `quit`.** `kill(id)` matches v0.3.3: it sends
  `quit`, then force-kills immediately (`kill_grace` defaults to zero), reaps,
  clears active/pondering/owner state and unregisters the pid. A non-zero
  `kill_grace` remains configurable for callers that want a short wait.
  `Process::drop` also force-kills and waits; `EngineSupervisor::drop` uses the
  same immediate forced cleanup path.
- **Shutdown.** `EngineSupervisor::shutdown()` and `Drop` request app shutdown
  from every worker (`AppShutdown`), send `stop`/`quit`, force-kill and reap
  immediately, join workers, and close subscribers. A busy engine that ignores
  `quit` is never waited on.
- **Process groups / Job Objects.** Unix children start in their own process
  group and are killed as a group with `SIGKILL` (plus `Child::kill`/`wait`).
  Windows children are assigned to a per-engine Job Object with
  `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`; kill/drop calls `TerminateJobObject`
  and closes the job handle (killing any remaining descendants), alongside
  `CREATE_NO_WINDOW` and the `Process::drop` guard.

## Bounded resources

- `EngineLog`: fixed ring of `LOG_CAPACITY = 512` lines; each line capped to
  `MAX_LINE_BYTES = 1024` bytes. Line reader discards excess without allocating.
- Input inbox per worker: at most 1024 queued stdout lines (backpressure on the
  child) and 256 queued commands (commands fail with `QueueFull` when full).
- `EventReceiver`: capacity `EVENT_QUEUE_CAPACITY = 256`; when full, old
  analysis/log events are replaced/dropped first so critical lifecycle and
  `BestMove` events survive. `AnalysisInfo` and `Log` from a flood are never
  queued unboundedly.
- No regex; parsing and line splitting are manual and bounded. Reader threads
  reuse one line buffer.

## Crazyhouse / variant support

UCI parsing preserves Crazyhouse drop moves (`N@f3`, `P@a2`) in `pv` lines and
`bestmove` tokens; `position` and `go ... searchmoves` pass move strings through
unchanged.

## Kibitzers (v0.3.3 rules)

`kibitzer::select_kibitzer(candidates, playing, configured_default)`
implements the v0.3.3 `findKibitzerEngines` rules exactly:

1. The single configured default selected from the engine matrix wins, even
   when it is playing or not loaded; those cases return `second_process = true`
   (a second process of that binary). Incompatible defaults are skipped.
2. Idle loaded compatible local engine.
3. Idle loaded compatible non-local engine.
4. Second process of a playing compatible local engine.
5. Second process of another playing compatible engine.

Starting the returned target (and giving a second process a distinct
`EngineId`) is left to the supervisor caller; the selection itself never spawns.

## Fake engine tests

`src/bin/fake_uci.rs` is a Rust scripted UCI binary used by
`tests/supervisor.rs` via `env!("CARGO_BIN_EXE_fake_uci")`. Modes: `normal`,
`hang_handshake`, `hang_ready`, `crash_on_go`, `garbage`, `flood`,
`slow_stop`. Tests use short config timeouts and cover handshake, analysis,
replacement, option-change ordering, kill/stop/crash/timeout/failure paths,
malformed output, stale-generation dropping, bounded flood/log behavior, rapid
restart and shutdown/drop reaping.
