//! Job progress and cancellation models ported from v0.3.3
//! `src-tauri/src/progress.rs` and the simulation/dataset job cancellation
//! flags. The store is thread-safe and bounded (v0.3.3 used an unbounded map).

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

/// Hard cap on remembered progress entries. Oldest entries are dropped first;
/// job ids are normally cleared after completion anyway.
pub const MAX_PROGRESS_ENTRIES: usize = 256;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProgressItem {
    pub id: String,
    pub progress: f32,
    pub finished: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProgressEvent {
    pub id: String,
    pub progress: f32,
    pub finished: bool,
}

impl From<&ProgressItem> for ProgressEvent {
    fn from(item: &ProgressItem) -> Self {
        Self {
            id: item.id.clone(),
            progress: item.progress,
            finished: item.finished,
        }
    }
}

#[derive(Default)]
struct ProgressInner {
    entries: HashMap<String, ProgressItem>,
    order: VecDeque<String>,
}

#[derive(Default)]
pub struct ProgressStore {
    inner: Mutex<ProgressInner>,
}

impl ProgressStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Stores the latest progress and returns the event to broadcast.
    pub fn update_progress(&self, id: String, progress: f32, finished: bool) -> ProgressEvent {
        let item = ProgressItem {
            id: id.clone(),
            progress,
            finished,
        };
        let mut inner = self.inner.lock().unwrap_or_else(|poison| poison.into_inner());
        if !inner.entries.contains_key(&id) {
            inner.order.push_back(id.clone());
            while inner.entries.len() >= MAX_PROGRESS_ENTRIES {
                let Some(oldest) = inner.order.pop_front() else {
                    break;
                };
                inner.entries.remove(&oldest);
            }
        }
        inner.entries.insert(id, item.clone());
        ProgressEvent::from(&item)
    }

    pub fn get_progress(&self, id: &str) -> Option<ProgressItem> {
        let inner = self.inner.lock().unwrap_or_else(|poison| poison.into_inner());
        inner.entries.get(id).cloned()
    }

    pub fn clear_progress(&self, id: &str) {
        let mut inner = self.inner.lock().unwrap_or_else(|poison| poison.into_inner());
        inner.entries.remove(id);
        inner.order.retain(|entry| entry != id);
    }

    pub fn len(&self) -> usize {
        let inner = self.inner.lock().unwrap_or_else(|poison| poison.into_inner());
        inner.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Shared cancellation flag matching `SimulationHandle.cancel` /
/// `cancel_simulation` / `cancelAnalysis`. Cloneable across worker threads.
#[derive(Clone, Debug, Default)]
pub struct CancelToken {
    flag: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }

    pub fn reset(&self) {
        self.flag.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_updates_get_and_clear() {
        let store = ProgressStore::new();
        assert!(store.get_progress("job").is_none());
        let event = store.update_progress("job".into(), 25.0, false);
        assert_eq!(
            event,
            ProgressEvent {
                id: "job".into(),
                progress: 25.0,
                finished: false
            }
        );
        assert_eq!(store.get_progress("job").unwrap().progress, 25.0);
        store.update_progress("job".into(), 100.0, true);
        assert!(store.get_progress("job").unwrap().finished);
        store.clear_progress("job");
        assert!(store.get_progress("job").is_none());
    }

    #[test]
    fn progress_store_is_bounded() {
        let store = ProgressStore::new();
        for index in 0..MAX_PROGRESS_ENTRIES + 10 {
            store.update_progress(format!("job-{index}"), 1.0, false);
        }
        assert!(store.len() <= MAX_PROGRESS_ENTRIES);
        assert!(store.get_progress("job-0").is_none());
        assert!(store.get_progress(&format!("job-{}", MAX_PROGRESS_ENTRIES + 9)).is_some());
    }

    #[test]
    fn cancel_token_is_shared_and_resettable() {
        let token = CancelToken::new();
        let clone = token.clone();
        assert!(!token.is_cancelled());
        clone.cancel();
        assert!(token.is_cancelled());
        token.reset();
        assert!(!clone.is_cancelled());
    }
}
