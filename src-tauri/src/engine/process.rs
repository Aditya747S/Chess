use std::{
    collections::{HashSet, VecDeque},
    fmt::Display,
    path::PathBuf,
    process::Stdio,
    sync::Mutex as StdMutex,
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

        if let Some(stderr) = child.stderr.take() {
            tokio::spawn(async move {
                let mut stderr_reader = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = stderr_reader.next_line().await {
                    error!("Engine stderr: {}", line);
                }
            });
        }

        Ok(Self {
            stdin,
            reader: Some(reader),
            child,
            pid,
            logs: VecDeque::new(),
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

    pub async fn send(&mut self, cmd: &str) -> Result<(), Error> {
        self.log_gui(cmd);
        let msg = format!("{}\n", cmd);
        self.stdin.write_all(msg.as_bytes()).await?;
        Ok(())
    }

    pub async fn wait_for(&mut self, expected: &str) -> Result<(), Error> {
        loop {
            let line = {
                let reader = self.reader.as_mut().ok_or(Error::EngineDisconnected)?;
                reader.next_line().await?
            };
            let Some(line) = line else {
                return Err(Error::EngineDisconnected);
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
}

impl Drop for BaseEngine {
    fn drop(&mut self) {
        if let Some(pid) = self.pid {
            unregister_engine(pid);
        }
        let _ = self.child.start_kill();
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
}
