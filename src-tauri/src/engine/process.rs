use std::{
    collections::{HashSet, VecDeque},
    fmt::Display,
    path::PathBuf,
    process::Stdio,
    sync::{Arc, Mutex as StdMutex},
    time::Duration,
};

use log::error;
use once_cell::sync::Lazy;
use serde::Serialize;
use specta::Type;
use sysinfo::{Pid, PidExt, ProcessExt, System, SystemExt};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::Notify,
};

use crate::error::Error;

use super::{normalize_uci_moves_for_fen, types::GoMode};

#[cfg(target_os = "windows")]
pub const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Serialize, Type)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum EngineLog {
    Gui(String),
    Engine(String),
}

pub type EngineReader = Lines<BufReader<ChildStdout>>;

// Engine output is unbounded during long analyses, so logs keep only the tail.
const MAX_LOG_LINES: usize = 5_000;

// Recent stderr is kept so startup failures can include the loader/engine message.
const MAX_STDERR_LINES: usize = 50;
const MAX_STDERR_LINE_CHARS: usize = 500;
const STDERR_GRACE: Duration = Duration::from_millis(200);

/// Pids of every live engine, so app exit can kill them even while another task
/// holds their `EngineProcess` lock and `try_lock` would skip them.
// shortcut: keyed by pid; reuse can only happen after a child is reaped, and the
// OS would have to recycle the id before this app exits to hit another process.
static ENGINE_PIDS: Lazy<StdMutex<HashSet<u32>>> = Lazy::new(Default::default);

fn register_engine(pid: u32) {
    ENGINE_PIDS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(pid);
}

fn unregister_engine(pid: u32) {
    ENGINE_PIDS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(&pid);
}

/// Kills every engine this app spawned, including ones busy in a search.
pub fn kill_all_engines() {
    let pids: Vec<u32> = ENGINE_PIDS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .drain()
        .collect();
    if pids.is_empty() {
        return;
    }
    let mut system = System::new();
    system.refresh_processes();
    for pid in pids {
        if let Some(process) = system.process(Pid::from_u32(pid)) {
            process.kill();
        }
    }
}

pub struct BaseEngine {
    pub stdin: ChildStdin,
    pub reader: Option<EngineReader>,
    #[allow(dead_code)]
    child: Child,
    pid: Option<u32>,
    logs: VecDeque<EngineLog>,
    stderr_tail: Arc<StdMutex<VecDeque<String>>>,
    stderr_done: Arc<Notify>,
}

impl BaseEngine {
    pub async fn spawn(path: PathBuf) -> Result<Self, Error> {
        if path.as_os_str().is_empty() {
            return Err(Error::EngineNotFound("<no path selected>".to_string()));
        }
        let mut command = Command::new(&path);
        // A bare command name has an empty parent; current_dir("") fails with ENOENT.
        if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
            command.current_dir(parent);
            // Engines may keep shared libraries next to the binary.
            #[cfg(target_os = "linux")]
            {
                let lib_dir = std::fs::canonicalize(parent).unwrap_or_else(|_| {
                    std::env::current_dir()
                        .map(|cwd| cwd.join(parent))
                        .unwrap_or_else(|_| parent.to_path_buf())
                });
                let existing = std::env::var_os("LD_LIBRARY_PATH").unwrap_or_default();
                let mut value = lib_dir.into_os_string();
                if !existing.is_empty() {
                    value.push(":");
                    value.push(existing);
                }
                command.env("LD_LIBRARY_PATH", value);
            }
        }
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Never leave an engine alive if its handle is dropped, including
            // when an analysis future is cancelled before its cleanup runs.
            .kill_on_drop(true);

        #[cfg(target_os = "windows")]
        command.creation_flags(CREATE_NO_WINDOW);

        let mut child = command
            .spawn()
            .map_err(|err| Error::EngineNotFound(format!("{}: {err}", path.display())))?;

        let pid = child.id();
        let stdin = child.stdin.take().ok_or(Error::NoStdin)?;
        let stdout = child.stdout.take().ok_or(Error::NoStdout)?;
        let reader = BufReader::new(stdout).lines();
        if let Some(pid) = pid {
            register_engine(pid);
        }

        let stderr_tail = Arc::new(StdMutex::new(VecDeque::new()));
        let stderr_done = Arc::new(Notify::new());
        if let Some(stderr) = child.stderr.take() {
            let tail = Arc::clone(&stderr_tail);
            let done = Arc::clone(&stderr_done);
            tokio::spawn(async move {
                let mut stderr_reader = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = stderr_reader.next_line().await {
                    error!("Engine stderr: {}", line);
                    let clipped: String = line.chars().take(MAX_STDERR_LINE_CHARS).collect();
                    let mut tail = tail.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                    if tail.len() == MAX_STDERR_LINES {
                        tail.pop_front();
                    }
                    tail.push_back(clipped);
                }
                done.notify_one();
            });
        }

        Ok(Self {
            stdin,
            reader: Some(reader),
            child,
            pid,
            logs: VecDeque::new(),
            stderr_tail,
            stderr_done,
        })
    }

    pub fn take_reader(&mut self) -> Option<EngineReader> {
        self.reader.take()
    }

    pub fn reader_mut(&mut self) -> Option<&mut EngineReader> {
        self.reader.as_mut()
    }

    pub fn get_logs(&self) -> Vec<EngineLog> {
        self.logs.iter().cloned().collect()
    }

    fn push_log(&mut self, entry: EngineLog) {
        if self.logs.len() == MAX_LOG_LINES {
            self.logs.pop_front();
        }
        self.logs.push_back(entry);
    }

    fn log_gui(&mut self, cmd: &str) {
        self.push_log(EngineLog::Gui(format!("{}\n", cmd)));
    }

    pub fn log_engine(&mut self, line: &str) {
        self.push_log(EngineLog::Engine(line.to_string()));
    }

    pub async fn init_uci(&mut self) -> Result<(), Error> {
        self.send("uci").await?;
        tokio::time::timeout(Duration::from_secs(20), self.wait_for("uciok"))
            .await
            .map_err(|_| Error::EngineTimeout("uci handshake timed out".to_string()))??;
        self.send("isready").await?;
        tokio::time::timeout(Duration::from_secs(20), self.wait_for("readyok"))
            .await
            .map_err(|_| Error::EngineTimeout("engine did not become ready".to_string()))??;
        Ok(())
    }

    async fn failure(&self, message: impl Into<String>) -> Error {
        // Let the stderr reader catch up with a process that just exited.
        tokio::select! {
            _ = self.stderr_done.notified() => {}
            _ = tokio::time::sleep(STDERR_GRACE) => {}
        }
        let message = message.into();
        let tail = self
            .stderr_tail
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let details: Vec<&str> = tail
            .iter()
            .map(String::as_str)
            .filter(|line| !line.trim().is_empty())
            .collect();
        if details.is_empty() {
            Error::EngineError(message)
        } else {
            Error::EngineError(format!("{message}\n{}", details.join("\n")))
        }
    }

    pub async fn send(&mut self, cmd: &str) -> Result<(), Error> {
        self.log_gui(cmd);
        let msg = format!("{}\n", cmd);
        if let Err(err) = self.stdin.write_all(msg.as_bytes()).await {
            return Err(self
                .failure(format!("failed to write `{cmd}` to engine: {err}"))
                .await);
        }
        Ok(())
    }

    pub async fn wait_for(&mut self, expected: &str) -> Result<(), Error> {
        loop {
            let next = match self.reader.as_mut() {
                Some(reader) => Some(reader.next_line().await),
                None => None,
            };
            let line = match next {
                Some(Ok(line)) => line,
                Some(Err(err)) => {
                    return Err(self
                        .failure(format!("failed to read engine output: {err}"))
                        .await)
                }
                None => {
                    return Err(self.failure("engine output reader is unavailable").await);
                }
            };
            let Some(line) = line else {
                return Err(self.failure("engine closed its output").await);
            };
            self.log_engine(&line);
            if line.starts_with(expected) {
                return Ok(());
            }
        }
    }

    pub async fn set_option<T>(&mut self, name: &str, value: T) -> Result<(), Error>
    where
        T: Display,
    {
        let cmd = format!("setoption name {} value {}", name, value);
        self.send(&cmd).await
    }

    pub async fn set_position(
        &mut self,
        fen: &str,
        moves: &[String],
        variant: shakmaty::variant::Variant,
    ) -> Result<(), Error> {
        let normalized_moves = normalize_uci_moves_for_fen(fen, moves, variant)?;
        let cmd = if moves.is_empty() {
            format!("position fen {}", fen)
        } else {
            format!("position fen {} moves {}", fen, normalized_moves.join(" "))
        };
        self.send(&cmd).await
    }

    pub async fn go(&mut self, mode: &GoMode) -> Result<(), Error> {
        let cmd = mode.to_uci_string();
        self.send(&cmd).await
    }

    pub async fn stop(&mut self) -> Result<(), Error> {
        self.send("stop").await
    }

    pub async fn quit(&mut self) -> Result<(), Error> {
        self.send("quit").await
    }

    /// Force-terminates the child even if it ignores `quit`, and releases its pid.
    pub fn kill(&mut self) {
        if let Some(pid) = self.pid.take() {
            unregister_engine(pid);
        }
        let _ = self.child.start_kill();
    }
}

impl Drop for BaseEngine {
    fn drop(&mut self) {
        self.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_drops_a_pid_once_its_engine_is_gone() {
        register_engine(4242);
        unregister_engine(4242);
        assert!(!ENGINE_PIDS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .contains(&4242));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn handshake_failure_includes_engine_stderr() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("broken-engine");
        std::fs::write(
            &script,
            "#!/bin/sh\necho 'libcublas.so.12: cannot open shared object file' >&2\nexit 1\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        let mut engine = BaseEngine::spawn(script).await.unwrap();
        let message = engine.init_uci().await.unwrap_err().to_string();
        assert!(message.contains("libcublas"), "missing stderr in: {message}");
    }
}
