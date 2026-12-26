//! Import progress, cancellation and count contracts.
//!
//! Cancellation is cooperative: callers check [`Cancellation::is_cancelled`]
//! between bounded batches, keep already committed rows, and report counts.
//! Nothing here allocates unbounded buffers or spawns threads.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportPhase {
    Reading,
    Converting,
    Writing,
    Finalizing,
    Done,
    Cancelled,
    Failed,
}

impl Default for ImportPhase {
    fn default() -> Self {
        Self::Reading
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImportCounts {
    pub imported: u64,
    pub skipped: u64,
    pub failed: u64,
    pub bytes_read: u64,
    pub total_bytes: Option<u64>,
}

impl ImportCounts {
    /// Fraction complete in `0.0..=1.0` when total bytes are known.
    pub fn progress_fraction(&self) -> Option<f32> {
        let total = self.total_bytes?;
        if total == 0 {
            Some(1.0)
        } else {
            Some((self.bytes_read.min(total) as f32 / total as f32).clamp(0.0, 1.0))
        }
    }
}

/// Cooperative cancellation token; cheap to clone across workers.
#[derive(Clone, Debug, Default)]
pub struct CancellationToken {
    flag: Arc<AtomicBool>,
}

impl CancellationToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

pub trait Cancellation {
    fn is_cancelled(&self) -> bool;
}

impl Cancellation for CancellationToken {
    fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

/// Bounded progress accumulator. The caller emits/display this snapshot at
/// its own cadence; counts are retained when cancelled.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportProgress {
    pub phase: ImportPhase,
    pub counts: ImportCounts,
    pub current_file: Option<String>,
}

impl ImportProgress {
    pub fn new(total_bytes: Option<u64>) -> Self {
        Self {
            phase: ImportPhase::Reading,
            counts: ImportCounts {
                total_bytes,
                ..ImportCounts::default()
            },
            current_file: None,
        }
    }

    /// Records committed work. Existing counts are never lost.
    pub fn record_batch(&mut self, imported: u64, skipped: u64, failed: u64, bytes_read: u64) {
        self.counts.imported = self.counts.imported.saturating_add(imported);
        self.counts.skipped = self.counts.skipped.saturating_add(skipped);
        self.counts.failed = self.counts.failed.saturating_add(failed);
        self.counts.bytes_read = self.counts.bytes_read.saturating_add(bytes_read);
    }

    pub fn record_file(&mut self, name: impl Into<String>, bytes_read: u64) {
        self.current_file = Some(name.into());
        self.counts.bytes_read = self.counts.bytes_read.saturating_add(bytes_read);
    }

    /// Returns true and transitions to [`ImportPhase::Cancelled`] when the
    /// token is set. The caller stops after its current bounded batch.
    pub fn check_cancelled(&mut self, token: &(impl Cancellation + ?Sized)) -> bool {
        if token.is_cancelled() {
            self.phase = ImportPhase::Cancelled;
            true
        } else {
            false
        }
    }

    pub fn finish(&mut self) {
        if self.phase != ImportPhase::Cancelled {
            self.phase = ImportPhase::Done;
        }
    }

    pub fn fail(&mut self) {
        self.phase = ImportPhase::Failed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_accumulate_and_progress_is_bounded() {
        let mut progress = ImportProgress::new(Some(1000));
        progress.record_batch(10, 2, 1, 400);
        progress.record_batch(5, 0, 0, 600);
        assert_eq!(
            progress.counts,
            ImportCounts {
                imported: 15,
                skipped: 2,
                failed: 1,
                bytes_read: 1000,
                total_bytes: Some(1000),
            }
        );
        assert_eq!(progress.counts.progress_fraction(), Some(1.0));
        let mut unknown = ImportCounts::default();
        assert_eq!(unknown.progress_fraction(), None);
        unknown.total_bytes = Some(0);
        assert_eq!(unknown.progress_fraction(), Some(1.0));
    }

    #[test]
    fn cancellation_is_sticky_and_retains_counts() {
        let token = CancellationToken::new();
        let observer = token.clone();
        let mut progress = ImportProgress::new(None);
        progress.record_batch(100, 0, 0, 1234);
        assert!(!progress.check_cancelled(&token));
        assert_eq!(progress.phase, ImportPhase::Reading);

        observer.cancel();
        assert!(progress.check_cancelled(&token));
        assert_eq!(progress.phase, ImportPhase::Cancelled);
        assert_eq!(progress.counts.imported, 100);
        assert_eq!(progress.counts.bytes_read, 1234);
        // Finishing after cancellation must not hide the cancelled state.
        progress.finish();
        assert_eq!(progress.phase, ImportPhase::Cancelled);
    }
}
