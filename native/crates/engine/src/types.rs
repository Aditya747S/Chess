//! Core engine identifiers, configuration, states and search requests.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Stable identifier for one configured engine. Callers choose the value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EngineId(pub u64);

impl EngineId {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }
}

impl From<u64> for EngineId {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl fmt::Display for EngineId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Monotonically increasing instance generation for one engine. A new process
/// (including every restart and rapid replace) gets a new generation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Generation(pub u64);

impl Generation {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }
}

impl fmt::Display for Generation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Caller-supplied tag for the role/owner requesting a search (analysis, game
/// play, review, ...). Analyze requests replace a search from the same owner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct OwnerTag(pub u64);

impl OwnerTag {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }
}

impl From<u64> for OwnerTag {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

/// Lifecycle states from `ARCHITECTURE.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EngineState {
    Stopped,
    Starting,
    Handshaking,
    Ready,
    Searching,
    Stopping,
    Exited,
    Failed,
}

impl fmt::Display for EngineState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Stopped => "stopped",
            Self::Starting => "starting",
            Self::Handshaking => "handshaking",
            Self::Ready => "ready",
            Self::Searching => "searching",
            Self::Stopping => "stopping",
            Self::Exited => "exited",
            Self::Failed => "failed",
        };
        f.write_str(name)
    }
}

/// Why an engine process stopped or failed. Every exit path carries one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExitReason {
    /// Caller asked for a graceful stop (forced kill after the stop timeout
    /// still reports `UserStop`).
    UserStop,
    /// Caller asked to kill the process: `quit` gets a short grace period, then
    /// the child is force-killed.
    UserKill,
    /// Could not spawn the configured executable.
    SpawnError(String),
    /// The engine did not complete `uci` / `isready` before the timeout.
    HandshakeTimeout,
    /// The engine ignored `stop` past the timeout or wrote malformed output.
    ProtocolError(String),
    /// Reading from or writing to the child failed.
    IoError(String),
    /// The application is shutting down; children are stopped and killed.
    AppShutdown,
    /// The process exited unexpectedly (including during a search).
    Crash(String),
}

impl ExitReason {
    /// Failure reasons move the engine to [`EngineState::Failed`]; the rest move
    /// it to [`EngineState::Exited`].
    pub fn is_failure(&self) -> bool {
        matches!(
            self,
            Self::SpawnError(_)
                | Self::HandshakeTimeout
                | Self::ProtocolError(_)
                | Self::IoError(_)
        )
    }
}

impl fmt::Display for ExitReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UserStop => f.write_str("user stop"),
            Self::UserKill => f.write_str("user kill"),
            Self::SpawnError(message) => write!(f, "spawn error: {message}"),
            Self::HandshakeTimeout => f.write_str("handshake timeout"),
            Self::ProtocolError(message) => write!(f, "protocol error: {message}"),
            Self::IoError(message) => write!(f, "io error: {message}"),
            Self::AppShutdown => f.write_str("app shutdown"),
            Self::Crash(message) => write!(f, "crash: {message}"),
        }
    }
}

pub const DEFAULT_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
pub const DEFAULT_STOP_TIMEOUT: Duration = Duration::from_secs(2);
/// v0.3.3 kill behaviour: send `quit` and force-kill immediately, never wait
/// for a busy engine to honour `quit`. Kept configurable for callers that want
/// a longer grace period.
pub const DEFAULT_KILL_GRACE: Duration = Duration::ZERO;

fn default_handshake_timeout() -> Duration {
    DEFAULT_HANDSHAKE_TIMEOUT
}

fn default_stop_timeout() -> Duration {
    DEFAULT_STOP_TIMEOUT
}

fn default_kill_grace() -> Duration {
    DEFAULT_KILL_GRACE
}

/// Configuration for one engine process. `options` are applied during the
/// handshake, before `isready`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineConfig {
    pub id: EngineId,
    pub path: PathBuf,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub options: BTreeMap<String, String>,
    #[serde(default = "default_handshake_timeout")]
    pub handshake_timeout: Duration,
    /// Grace period after sending `stop`/`quit` before force-killing.
    #[serde(default = "default_stop_timeout")]
    pub stop_timeout: Duration,
    /// Grace period after sending `quit` for `kill` before force-killing.
    /// Defaults to zero (v0.3.3: send `quit`, then `start_kill` immediately).
    #[serde(default = "default_kill_grace")]
    pub kill_grace: Duration,
    #[serde(default)]
    pub debug: bool,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            id: EngineId(0),
            path: PathBuf::new(),
            args: Vec::new(),
            options: BTreeMap::new(),
            handshake_timeout: DEFAULT_HANDSHAKE_TIMEOUT,
            stop_timeout: DEFAULT_STOP_TIMEOUT,
            kill_grace: DEFAULT_KILL_GRACE,
            debug: false,
        }
    }
}

impl EngineConfig {
    pub fn new(id: impl Into<EngineId>, path: impl Into<PathBuf>) -> Self {
        Self {
            id: id.into(),
            path: path.into(),
            ..Self::default()
        }
    }
}

/// UCI `go` limits. `infinite` (or no finite limit at all) sends `go infinite`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    pub movetime_ms: Option<u64>,
    pub depth: Option<u32>,
    pub nodes: Option<u64>,
    pub mate: Option<u32>,
    pub white_ms: Option<u64>,
    pub black_ms: Option<u64>,
    pub white_inc_ms: Option<u64>,
    pub black_inc_ms: Option<u64>,
    pub infinite: bool,
    #[serde(default)]
    pub search_moves: Vec<String>,
}

impl Limits {
    fn has_finite_limit(&self) -> bool {
        self.movetime_ms.is_some()
            || self.depth.is_some()
            || self.nodes.is_some()
            || self.mate.is_some()
            || self.white_ms.is_some()
            || self.black_ms.is_some()
    }

    /// Build the `go` command line in a deterministic order.
    pub fn go_command(&self) -> String {
        use std::fmt::Write as _;

        let mut go = String::from("go");
        if self.infinite || !self.has_finite_limit() {
            go.push_str(" infinite");
        } else {
            if let Some(movetime) = self.movetime_ms {
                let _ = write!(go, " movetime {movetime}");
            }
            if let Some(depth) = self.depth {
                let _ = write!(go, " depth {depth}");
            }
            if let Some(nodes) = self.nodes {
                let _ = write!(go, " nodes {nodes}");
            }
            if let Some(mate) = self.mate {
                let _ = write!(go, " mate {mate}");
            }
            if let Some(white_ms) = self.white_ms {
                let _ = write!(go, " wtime {white_ms}");
            }
            if let Some(black_ms) = self.black_ms {
                let _ = write!(go, " btime {black_ms}");
            }
            if let Some(white_inc) = self.white_inc_ms {
                let _ = write!(go, " winc {white_inc}");
            }
            if let Some(black_inc) = self.black_inc_ms {
                let _ = write!(go, " binc {black_inc}");
            }
        }
        if !self.search_moves.is_empty() {
            go.push_str(" searchmoves");
            for mv in &self.search_moves {
                go.push(' ');
                go.push_str(mv);
            }
        }
        go
    }
}

pub const START_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

/// Build the UCI `position` command for a FEN and moves from that FEN.
pub fn position_command(fen: &str, moves: &[String]) -> String {
    let trimmed = fen.trim();
    let mut command = if trimmed == START_FEN {
        String::from("position startpos")
    } else {
        let mut text = String::with_capacity(trimmed.len() + 16);
        text.push_str("position fen ");
        text.push_str(trimmed);
        text
    };
    if !moves.is_empty() {
        command.push_str(" moves");
        for mv in moves {
            command.push(' ');
            command.push_str(mv);
        }
    }
    command
}

/// One analysis/search request. Crazyhouse drops (`N@f3`, `P@a2`) are passed
/// through unchanged in `moves`, `search_moves` and engine output.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchRequest {
    pub search_id: u64,
    #[serde(default)]
    pub owner: OwnerTag,
    pub fen: String,
    #[serde(default)]
    pub moves: Vec<String>,
    #[serde(default)]
    pub limits: Limits,
    /// Start the search with `go ponder` and wait for `ponderhit`/stop.
    #[serde(default)]
    pub ponder: bool,
}

impl SearchRequest {
    pub fn new(
        search_id: u64,
        owner: impl Into<OwnerTag>,
        fen: impl Into<String>,
        limits: Limits,
    ) -> Self {
        Self {
            search_id,
            owner: owner.into(),
            fen: fen.into(),
            moves: Vec::new(),
            limits,
            ponder: false,
        }
    }

    pub fn position_command(&self) -> String {
        position_command(&self.fen, &self.moves)
    }

    pub fn go_command(&self) -> String {
        let mut go = self.limits.go_command();
        if self.ponder && go.starts_with("go") {
            go.insert_str(2, " ponder");
        }
        go
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_build_expected_go_commands() {
        let limits = Limits {
            depth: Some(4),
            mate: Some(3),
            movetime_ms: Some(500),
            ..Default::default()
        };
        assert_eq!(limits.go_command(), "go movetime 500 depth 4 mate 3");

        let mut clocks = Limits {
            white_ms: Some(60_000),
            black_ms: Some(60_000),
            white_inc_ms: Some(1_000),
            black_inc_ms: Some(1_000),
            search_moves: vec!["e2e4".into(), "N@f3".into()],
            ..Default::default()
        };
        assert_eq!(
            clocks.go_command(),
            "go wtime 60000 btime 60000 winc 1000 binc 1000 searchmoves e2e4 N@f3"
        );
        clocks.infinite = true;
        assert!(clocks.go_command().starts_with("go infinite searchmoves "));
        assert_eq!(Limits::default().go_command(), "go infinite");

        let mut ponder = SearchRequest::new(1, 0u64, START_FEN, Limits::default());
        ponder.ponder = true;
        assert_eq!(ponder.go_command(), "go ponder infinite");
        ponder.limits.depth = Some(10);
        ponder.limits.infinite = false;
        assert_eq!(ponder.go_command(), "go ponder depth 10");
    }

    #[test]
    fn start_position_is_sent_as_startpos() {
        assert_eq!(position_command(START_FEN, &[]), "position startpos");
        assert_eq!(
            position_command(START_FEN, &["e2e4".into(), "e7e5".into()]),
            "position startpos moves e2e4 e7e5"
        );
        let fen = "8/8/8/8/8/8/k7/K7 w - - 0 1";
        assert_eq!(position_command(fen, &[]), format!("position fen {fen}"));
        assert_eq!(
            position_command(fen, &["N@f3".into()]),
            format!("position fen {fen} moves N@f3")
        );
    }

    #[test]
    fn ponder_go_is_prefixed() {
        let mut request = SearchRequest::new(1, 2, START_FEN, Limits::default());
        assert_eq!(request.go_command(), "go infinite");
        request.ponder = true;
        assert_eq!(request.go_command(), "go ponder infinite");
    }
}
