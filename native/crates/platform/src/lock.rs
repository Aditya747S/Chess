//! Single-instance / data lock helper.
//!
//! Uses an exclusive lock file (`create_new`) next to app data. Acquisition is
//! bounded by a deadline with a minimum sleep, never a busy loop. The lock file
//! is removed on drop; a crash-left lock can be surfaced with the path for
//! explicit recovery (stale PID checking is platform-specific and not hidden).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

use crate::error::PlatformError;

/// Name used in the app data directory.
pub const INSTANCE_LOCK_FILE: &str = ".instance.lock";

#[derive(Debug)]
pub struct InstanceLock {
    path: PathBuf,
}

impl InstanceLock {
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Attempts once to create the lock file.
    pub fn try_acquire(path: &Path) -> Result<Self, PlatformError> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(|e| PlatformError::io(parent, e))?;
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        match options.open(path) {
            Ok(mut file) => {
                let seconds = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let info = format!("pid={} started_unix={seconds}\n", std::process::id());
                // Lock ownership is established by create_new; a failed info
                // write does not make another process able to create it.
                let _ = file.write_all(info.as_bytes());
                let _ = file.sync_all();
                Ok(Self {
                    path: path.to_path_buf(),
                })
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                Err(PlatformError::LockHeld(path.to_path_buf()))
            }
            Err(e) => Err(PlatformError::io(path, e)),
        }
    }

    /// Retries until `timeout` with a bounded `retry_interval` (at least 10ms).
    pub fn acquire(
        path: &Path,
        timeout: Duration,
        retry_interval: Duration,
    ) -> Result<Self, PlatformError> {
        let interval = retry_interval.max(Duration::from_millis(10));
        let deadline = Instant::now() + timeout;
        loop {
            match Self::try_acquire(path) {
                Ok(lock) => return Ok(lock),
                Err(PlatformError::LockHeld(held)) => {
                    let now = Instant::now();
                    let Some(remaining) = deadline.checked_duration_since(now) else {
                        return Err(PlatformError::LockTimeout(held));
                    };
                    std::thread::sleep(interval.min(remaining));
                }
                Err(other) => return Err(other),
            }
        }
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_is_exclusive_and_released_on_drop() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app-data").join(INSTANCE_LOCK_FILE);
        let first = InstanceLock::try_acquire(&path).unwrap();
        assert_eq!(first.path(), path.as_path());
        let info = fs::read_to_string(&path).unwrap();
        assert!(info.contains("pid="));

        let held = InstanceLock::try_acquire(&path).unwrap_err();
        assert!(matches!(held, PlatformError::LockHeld(_)));

        drop(first);
        assert!(!path.exists());
        let second = InstanceLock::try_acquire(&path).unwrap();
        assert_eq!(second.path(), path.as_path());
    }

    #[cfg(unix)]
    #[test]
    fn lock_file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(INSTANCE_LOCK_FILE);
        let _lock = InstanceLock::try_acquire(&path).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn acquire_times_out_without_spinning_forever() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(INSTANCE_LOCK_FILE);
        let _held = InstanceLock::try_acquire(&path).unwrap();
        let started = Instant::now();
        let error = InstanceLock::acquire(&path, Duration::from_millis(30), Duration::ZERO)
            .unwrap_err();
        assert!(matches!(error, PlatformError::LockTimeout(_)));
        // Bounded: zero interval is raised to 10ms and the deadline is honoured.
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}
