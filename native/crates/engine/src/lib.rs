//! UCI engine parsing and supervised engine processes.
//!
//! This crate is GPUI-independent. The only public entry point that starts a
//! child process is [`EngineSupervisor`]: it owns every engine worker, stdin
//! writer and stdout/stderr reader, and callers interact with cloneable
//! [`SupervisorHandle`]s and bounded [`EventReceiver`]s.
//!
//! Events carry `(engine_id, generation, search_id)`. When a new generation of
//! an engine starts, the supervisor drops later events from older generations;
//! consumers should still check the fields defensively.
//!
//! Kibitzer selection for v0.3.3 lives in [`kibitzer`] and is pure data
//! selection so the UI can reuse it without spawning processes.

pub mod events;
pub mod kibitzer;
pub mod log;
pub mod supervisor;
pub mod types;
pub mod uci;

pub use events::{
    EVENT_QUEUE_CAPACITY, EngineEvent, EngineEventKind, EventReceiver, RecvTimeoutError,
    TryRecvError,
};
pub use kibitzer::{
    KibitzerCandidate, KibitzerTarget, select_kibitzer,
};
pub use log::{
    EngineLog, LOG_CAPACITY, LogKind, LogLine, MAX_LINE_BYTES,
};
pub use supervisor::{
    EngineSupervisor, SupervisorError, SupervisorHandle,
};
pub use types::{
    DEFAULT_HANDSHAKE_TIMEOUT, DEFAULT_KILL_GRACE, DEFAULT_STOP_TIMEOUT, EngineConfig, EngineId,
    EngineState, ExitReason, Generation, Limits, OwnerTag, SearchRequest, START_FEN,
    position_command,
};
pub use uci::{
    AnalysisInfo, EngineInfo, OptionKind, Score, UciLine, UciOption, Wdl, parse_line,
};
