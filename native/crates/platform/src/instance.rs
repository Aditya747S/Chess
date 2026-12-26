//! Single-instance detection and argument handoff.
//!
//! v0.3.3 uses `tauri-plugin-single-instance` (2.5.5): Linux D-Bus name
//! `app.chess.desktop.SingleInstance`, macOS `/tmp/<id>_si.sock` Unix socket
//! with `cwd\0\0arg\0arg`, Windows named mutex + `WM_COPYDATA`. The observable
//! behaviour is: a second launch forwards its CLI args and cwd to the primary
//! instance, brings the primary window forward, and exits; the primary turns
//! those args/cwd into file-open and deep-link launch events.
//!
//! This module implements that behaviour portably with an exclusive lock file
//! plus a loopback TCP endpoint protected by a per-process nonce stored in a
//! `0600` endpoint file. The listener is loopback-only, frames are bounded and
//! expire after a read timeout, and a crashed primary is recovered from its
//! stale lock/endpoint (PID liveness is checked on Unix; elsewhere a bounded
//! retry/timeout gates takeover).

use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::atomic::{atomic_write_with_mode, read_bounded};
use crate::error::PlatformError;
use crate::lock::InstanceLock;
use crate::paths::AppPaths;

/// Endpoint handoff file next to `.instance.lock` in app data.
pub const INSTANCE_ENDPOINT_FILE: &str = ".instance.endpoint";
pub const MAX_HANDOFF_FRAME_BYTES: usize = 64 * 1024;
const MAX_ENDPOINT_BYTES: usize = 1024;
const FORWARD_RETRY_TIMEOUT: Duration = Duration::from_millis(1000);
const FORWARD_RETRY_INTERVAL: Duration = Duration::from_millis(25);
const IO_TIMEOUT: Duration = Duration::from_millis(750);

/// CLI arguments (including argv[0], matching Tauri's `std::env::args_os`
/// semantics) and current working directory forwarded by a second instance.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffPayload {
    pub args: Vec<String>,
    pub cwd: String,
}

impl HandoffPayload {
    /// Collects the current process arguments/cwd lossily, matching
    /// `tauri-plugin-single-instance`'s lossy conversion of non-Unicode parts.
    pub fn from_env() -> Self {
        let args = std::env::args_os()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let cwd = std::env::current_dir()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        Self { args, cwd }
    }

    pub fn encode(&self) -> Result<Vec<u8>, PlatformError> {
        let bytes = serde_json::to_vec(self)?;
        if bytes.len() > MAX_HANDOFF_FRAME_BYTES {
            return Err(PlatformError::InvalidSettings(
                "single-instance handoff payload is too large".into(),
            ));
        }
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, PlatformError> {
        if bytes.len() > MAX_HANDOFF_FRAME_BYTES {
            return Err(PlatformError::InvalidSettings(
                "single-instance handoff payload is too large".into(),
            ));
        }
        Ok(serde_json::from_slice(bytes)?)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Endpoint {
    port: u16,
    nonce: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct HandoffFrame {
    nonce: String,
    payload: HandoffPayload,
}

/// Result of claiming single-instance ownership.
pub enum InstanceStatus {
    /// This process is the primary instance and owns the lock/listener.
    Primary(SingleInstance),
    /// Another live instance accepted the forwarded args/cwd; exit now.
    Forwarded,
}

/// Primary-instance owner. Dropping it removes the endpoint and lock file.
pub struct SingleInstance {
    _lock: InstanceLock,
    listener: TcpListener,
    endpoint_path: PathBuf,
    nonce: String,
}

impl SingleInstance {
    /// Acquires single-instance ownership using the paths resolved for the app.
    pub fn acquire_for_paths(paths: &AppPaths) -> Result<InstanceStatus, PlatformError> {
        let lock_path = paths.instance_lock_file();
        let endpoint_path = paths.dirs.app_data.join(INSTANCE_ENDPOINT_FILE);
        Self::acquire(&lock_path, &endpoint_path)
    }

    /// Acquires or forwards using explicit lock/endpoint paths (testable).
    pub fn acquire(lock_path: &Path, endpoint_path: &Path) -> Result<InstanceStatus, PlatformError> {
        let payload = HandoffPayload::from_env();
        for attempt in 0..2 {
            match InstanceLock::try_acquire(lock_path) {
                Ok(lock) => {
                    return Self::start_primary(lock, endpoint_path).map(InstanceStatus::Primary)
                }
                Err(PlatformError::LockHeld(_)) => {
                    #[cfg(unix)]
                    if attempt == 0 && stale_lock(lock_path) {
                        let _ = fs::remove_file(lock_path);
                        let _ = fs::remove_file(endpoint_path);
                        continue;
                    }
                    match forward_with_retry(endpoint_path, &payload, FORWARD_RETRY_TIMEOUT) {
                        Ok(()) => return Ok(InstanceStatus::Forwarded),
                        Err(error) => {
                            if attempt == 0 && stale_lock(lock_path) {
                                let _ = fs::remove_file(lock_path);
                                let _ = fs::remove_file(endpoint_path);
                                continue;
                            }
                            return Err(error);
                        }
                    }
                }
                Err(error) => return Err(error),
            }
        }
        Err(PlatformError::LockTimeout(lock_path.to_path_buf()))
    }

    fn start_primary(lock: InstanceLock, endpoint_path: &Path) -> Result<Self, PlatformError> {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .map_err(|e| PlatformError::io("127.0.0.1", e))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| PlatformError::io("127.0.0.1", e))?;
        let port = listener
            .local_addr()
            .map_err(|e| PlatformError::io("127.0.0.1", e))?
            .port();
        let nonce = generate_nonce(port);
        let bytes = serde_json::to_vec(&Endpoint {
            port,
            nonce: nonce.clone(),
        })?;
        #[cfg(unix)]
        let mode = Some(0o600);
        #[cfg(not(unix))]
        let mode = None;
        atomic_write_with_mode(endpoint_path, &bytes, mode)?;
        Ok(Self {
            _lock: lock,
            listener,
            endpoint_path: endpoint_path.to_path_buf(),
            nonce,
        })
    }

    pub fn endpoint_path(&self) -> &Path {
        &self.endpoint_path
    }

    /// Non-blocking poll for handoff payloads accepted since the last call.
    /// Each connection is bounded by [`IO_TIMEOUT`] and [`MAX_HANDOFF_FRAME_BYTES`].
    pub fn poll(&self) -> Result<Vec<HandoffPayload>, PlatformError> {
        let mut payloads = Vec::new();
        loop {
            match self.listener.accept() {
                Ok((mut stream, _addr)) => {
                    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
                    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
                    match read_handoff_frame(&mut stream, &self.nonce) {
                        Ok(payload) => payloads.push(payload),
                        Err(_) => continue,
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(PlatformError::io("instance listener", error)),
            }
        }
        Ok(payloads)
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.endpoint_path);
    }
}

fn generate_nonce(port: u16) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let mut first = std::collections::hash_map::RandomState::new().build_hasher();
    first.write_u32(std::process::id());
    first.write_u128(nanos);
    first.write_u16(port);
    let first_finish = first.finish();
    let mut second = std::collections::hash_map::RandomState::new().build_hasher();
    second.write_u64(first_finish);
    second.write_u32(std::process::id());
    format!("{:016x}{:016x}", first_finish, second.finish())
}

fn read_endpoint(endpoint_path: &Path) -> Result<Endpoint, PlatformError> {
    let bytes = read_bounded(endpoint_path, MAX_ENDPOINT_BYTES)?;
    let endpoint: Endpoint = serde_json::from_slice(&bytes)?;
    if endpoint.port == 0 || endpoint.nonce.is_empty() {
        return Err(PlatformError::InvalidSettings(
            "single-instance endpoint file is invalid".into(),
        ));
    }
    Ok(endpoint)
}

fn write_handoff_frame(
    stream: &mut TcpStream,
    nonce: &str,
    payload: &HandoffPayload,
) -> Result<(), PlatformError> {
    let frame = HandoffFrame {
        nonce: nonce.to_owned(),
        payload: payload.clone(),
    };
    let bytes = serde_json::to_vec(&frame)?;
    if bytes.len() > MAX_HANDOFF_FRAME_BYTES {
        return Err(PlatformError::InvalidSettings(
            "single-instance handoff frame is too large".into(),
        ));
    }
    let len = (bytes.len() as u32).to_be_bytes();
    stream
        .write_all(&len)
        .and_then(|_| stream.write_all(&bytes))
        .and_then(|_| stream.flush())
        .map_err(|e| PlatformError::io("instance handoff", e))
}

fn read_handoff_frame(
    stream: &mut TcpStream,
    expected_nonce: &str,
) -> Result<HandoffPayload, PlatformError> {
    let mut len_buf = [0u8; 4];
    stream
        .read_exact(&mut len_buf)
        .map_err(|e| PlatformError::io("instance handoff", e))?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len == 0 || len > MAX_HANDOFF_FRAME_BYTES {
        return Err(PlatformError::InvalidSettings(
            "single-instance handoff frame length is invalid".into(),
        ));
    }
    let mut bytes = vec![0u8; len];
    stream
        .read_exact(&mut bytes)
        .map_err(|e| PlatformError::io("instance handoff", e))?;
    let frame: HandoffFrame = serde_json::from_slice(&bytes)?;
    if frame.nonce != expected_nonce {
        return Err(PlatformError::InvalidSettings(
            "single-instance handoff nonce mismatch".into(),
        ));
    }
    Ok(frame.payload)
}

fn forward_with_retry(
    endpoint_path: &Path,
    payload: &HandoffPayload,
    timeout: Duration,
) -> Result<(), PlatformError> {
    let deadline = Instant::now() + timeout;
    let mut last_error: Option<PlatformError>;
    loop {
        match read_endpoint(endpoint_path) {
            Ok(endpoint) => {
                let address = std::net::SocketAddr::from(([127, 0, 0, 1], endpoint.port));
                match TcpStream::connect_timeout(&address, IO_TIMEOUT) {
                    Ok(mut stream) => {
                        let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
                        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
                        match write_handoff_frame(&mut stream, &endpoint.nonce, payload) {
                            Ok(()) => return Ok(()),
                            Err(error) => last_error = Some(error),
                        }
                    }
                    Err(error) => {
                        last_error = Some(PlatformError::io(endpoint_path, error));
                    }
                }
            }
            Err(error) => last_error = Some(error),
        }
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        std::thread::sleep(FORWARD_RETRY_INTERVAL.min(deadline.saturating_duration_since(now)));
    }
    Err(last_error.unwrap_or_else(|| {
        PlatformError::Unavailable("could not hand off to the running instance".into())
    }))
}

fn read_lock_pid(lock_path: &Path) -> Option<u32> {
    let bytes = read_bounded(lock_path, 256).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    for part in text.split_whitespace() {
        if let Some(pid) = part.strip_prefix("pid=") {
            return pid.parse::<u32>().ok();
        }
    }
    None
}

#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    if pid == 0 || pid > i32::MAX as u32 {
        return false;
    }
    #[cfg(target_os = "linux")]
    {
        if Path::new(&format!("/proc/{pid}")).exists() {
            return true;
        }
    }
    // kill(pid, 0) checks existence without sending a signal. EPERM (1) means
    // the process exists but belongs to another user.
    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    let result = unsafe { kill(pid as i32, 0) };
    if result == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(1)
}

#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ACCESS_DENIED};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    const STILL_ACTIVE: u32 = 259;
    if pid == 0 {
        return false;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return GetLastError() == ERROR_ACCESS_DENIED;
        }
        let mut exit_code = 0u32;
        let ok = GetExitCodeProcess(handle, &mut exit_code);
        CloseHandle(handle);
        ok != 0 && exit_code == STILL_ACTIVE
    }
}

#[cfg(not(any(unix, windows)))]
fn process_alive(_pid: u32) -> bool {
    false
}

fn stale_lock(lock_path: &Path) -> bool {
    match read_lock_pid(lock_path) {
        Some(pid) => pid != std::process::id() && !process_alive(pid),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn payload_roundtrips_and_rejects_oversized_frames() {
        let payload = HandoffPayload {
            args: vec!["chess".into(), "game.pgn".into()],
            cwd: "/tmp".into(),
        };
        let encoded = payload.encode().unwrap();
        assert_eq!(HandoffPayload::decode(&encoded).unwrap(), payload);
        assert!(HandoffPayload::decode(&vec![b' '; MAX_HANDOFF_FRAME_BYTES + 1]).is_err());
    }

    #[test]
    fn primary_receives_handoff_and_forwarding_returns() {
        let dir = tempfile::tempdir().unwrap();
        let lock = dir.path().join(".instance.lock");
        let endpoint = dir.path().join(INSTANCE_ENDPOINT_FILE);
        let primary = match SingleInstance::acquire(&lock, &endpoint).unwrap() {
            InstanceStatus::Primary(primary) => primary,
            InstanceStatus::Forwarded => panic!("expected primary"),
        };
        let payload = HandoffPayload {
            args: vec!["chess".into(), "a.pgn".into()],
            cwd: dir.path().to_string_lossy().into_owned(),
        };
        forward_with_retry(&endpoint, &payload, Duration::from_millis(100)).unwrap();
        let received = primary.poll().unwrap();
        assert_eq!(received, vec![payload]);

        // A real second acquire forwards its own env args and does not panic.
        assert!(matches!(
            SingleInstance::acquire(&lock, &endpoint).unwrap(),
            InstanceStatus::Forwarded
        ));
        let forwarded = primary.poll().unwrap();
        assert_eq!(forwarded.len(), 1);
        assert!(!forwarded[0].args.is_empty());

        drop(primary);
        assert!(!lock.exists());
        assert!(!endpoint.exists());
        assert!(matches!(
            SingleInstance::acquire(&lock, &endpoint).unwrap(),
            InstanceStatus::Primary(_)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn stale_lock_with_dead_pid_is_reclaimed() {
        let dir = tempfile::tempdir().unwrap();
        let lock = dir.path().join(".instance.lock");
        let endpoint = dir.path().join(INSTANCE_ENDPOINT_FILE);
        fs::write(&lock, b"pid=4294967295 started_unix=1\n").unwrap();
        assert!(matches!(
            SingleInstance::acquire(&lock, &endpoint).unwrap(),
            InstanceStatus::Primary(_)
        ));
    }

    #[test]
    fn wrong_nonce_frame_is_rejected() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = write_handoff_frame(
                &mut stream,
                "wrong-nonce",
                &HandoffPayload {
                    args: vec!["chess".into()],
                    cwd: "/".into(),
                },
            );
        });
        let mut client = TcpStream::connect(addr).unwrap();
        let payload = read_handoff_frame(&mut client, "expected-nonce");
        handle.join().unwrap();
        assert!(payload.is_err());
    }
}
