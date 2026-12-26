//! Engine events and bounded, coalescing subscriber queues.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub use std::sync::mpsc::{RecvTimeoutError, TryRecvError};

use crate::log::LogKind;
use crate::types::{EngineId, EngineState, ExitReason, Generation};
use crate::uci::{AnalysisInfo, EngineInfo};

/// Maximum queued events per subscriber. High-frequency analysis and log
/// events are replaced/dropped first; lifecycle and best-move events are kept.
pub const EVENT_QUEUE_CAPACITY: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineEvent {
    pub engine_id: EngineId,
    pub generation: Generation,
    /// Present for search-scoped events (`AnalysisInfo`, `BestMove`), and for
    /// `StateChanged` while a search is active; otherwise `None`.
    pub search_id: Option<u64>,
    pub kind: EngineEventKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineEventKind {
    Ready(EngineInfo),
    AnalysisInfo(AnalysisInfo),
    BestMove {
        best: Option<String>,
        ponder: Option<String>,
    },
    StateChanged(EngineState),
    Exited(ExitReason),
    Failed(ExitReason),
    Log {
        kind: LogKind,
        text: Arc<str>,
        seq: u64,
    },
}

struct SubscriberState {
    queue: VecDeque<EngineEvent>,
    closed: bool,
}

impl SubscriberState {
    fn evict_analysis(&mut self) -> bool {
        if let Some(index) = self
            .queue
            .iter()
            .position(|queued| matches!(&queued.kind, EngineEventKind::AnalysisInfo(_)))
        {
            self.queue.remove(index);
            return true;
        }
        false
    }

    fn evict_log(&mut self) -> bool {
        if let Some(index) = self
            .queue
            .iter()
            .position(|queued| matches!(&queued.kind, EngineEventKind::Log { .. }))
        {
            self.queue.remove(index);
            return true;
        }
        false
    }
}

pub(crate) struct Subscriber {
    state: Mutex<SubscriberState>,
    ready: Condvar,
}

impl Subscriber {
    pub(crate) fn new() -> Self {
        Self {
            state: Mutex::new(SubscriberState {
                queue: VecDeque::with_capacity(EVENT_QUEUE_CAPACITY),
                closed: false,
            }),
            ready: Condvar::new(),
        }
    }

    pub(crate) fn close(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.closed = true;
        self.ready.notify_all();
    }

    pub(crate) fn push(&self, event: EngineEvent) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.closed {
            return;
        }
        if state.queue.len() >= EVENT_QUEUE_CAPACITY {
            let incoming_is_analysis = matches!(&event.kind, EngineEventKind::AnalysisInfo(_));
            let incoming_is_log = matches!(&event.kind, EngineEventKind::Log { .. });
            if incoming_is_log {
                if !state.evict_log() {
                    return;
                }
            } else if incoming_is_analysis {
                if !state.evict_analysis() && !state.evict_log() {
                    return;
                }
            } else if !state.evict_analysis() && !state.evict_log() {
                // Only critical events are queued: drop the oldest one.
                state.queue.pop_front();
            }
        }
        state.queue.push_back(event);
        self.ready.notify_one();
    }

    fn pop(&self, timeout: Option<Duration>) -> Result<EngineEvent, PopError> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let deadline = timeout.map(|duration| Instant::now() + duration);
        loop {
            if let Some(event) = state.queue.pop_front() {
                return Ok(event);
            }
            if state.closed {
                return Err(PopError::Disconnected);
            }
            match deadline {
                None => {
                    state = self
                        .ready
                        .wait(state)
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                }
                Some(deadline) => {
                    let now = Instant::now();
                    if now >= deadline {
                        return Err(PopError::Timeout);
                    }
                    let (guard, _) = self
                        .ready
                        .wait_timeout(state, deadline - now)
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    state = guard;
                }
            }
        }
    }

    fn try_pop(&self) -> Result<EngineEvent, PopError> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(event) = state.queue.pop_front() {
            return Ok(event);
        }
        if state.closed {
            Err(PopError::Disconnected)
        } else {
            Err(PopError::Empty)
        }
    }
    pub(crate) fn drain(&self) -> Vec<EngineEvent> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.queue.drain(..).collect()
    }
}

enum PopError {
    Timeout,
    Empty,
    Disconnected,
}

/// Bounded receiver for engine events. Clones share one subscriber queue.
#[derive(Clone)]
pub struct EventReceiver {
    subscriber: Arc<Subscriber>,
}

impl EventReceiver {
    pub(crate) fn new(subscriber: Arc<Subscriber>) -> Self {
        Self { subscriber }
    }

    /// Block until the next event. Returns `None` once the supervisor closed
    /// and all queued events were drained.
    pub fn recv(&self) -> Option<EngineEvent> {
        match self.subscriber.pop(None) {
            Ok(event) => Some(event),
            Err(PopError::Disconnected) => None,
            Err(_) => None,
        }
    }

    pub fn recv_timeout(&self, timeout: Duration) -> Result<EngineEvent, RecvTimeoutError> {
        match self.subscriber.pop(Some(timeout)) {
            Ok(event) => Ok(event),
            Err(PopError::Timeout) => Err(RecvTimeoutError::Timeout),
            Err(PopError::Disconnected | PopError::Empty) => Err(RecvTimeoutError::Disconnected),
        }
    }

    pub fn try_recv(&self) -> Result<EngineEvent, TryRecvError> {
        match self.subscriber.try_pop() {
            Ok(event) => Ok(event),
            Err(PopError::Empty) => Err(TryRecvError::Empty),
            Err(PopError::Disconnected | PopError::Timeout) => Err(TryRecvError::Disconnected),
        }
    }

    /// Drain currently queued events atomically without blocking.
    pub fn drain(&self) -> Vec<EngineEvent> {
        self.subscriber.drain()
    }
}
