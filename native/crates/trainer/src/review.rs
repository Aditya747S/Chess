//! Attempt evidence, review history and resumable practice sessions.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::repertoire::{Drill, PositionKey};
use crate::scheduler::{Card, Grade, Timestamp};

/// Evidence collected while answering one drill. Retrying cannot erase a
/// failure or a reveal, matching the current app's review guard.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attempt {
    #[serde(default)]
    pub hints: u32,
    #[serde(default)]
    pub reveals: u32,
    #[serde(default)]
    pub failures: u32,
    #[serde(default)]
    pub elapsed_ms: u64,
}

impl Attempt {
    /// Maps the requested grade to the grade actually scheduled.
    pub fn scheduling_grade(&self, requested: Grade) -> Grade {
        if self.failures > 0 || self.reveals > 0 {
            Grade::Again
        } else if self.hints > 0 && matches!(requested, Grade::Good | Grade::Easy) {
            Grade::Hard
        } else {
            requested
        }
    }
}

/// One submitted review. The id makes submission exactly-once up to the
/// bounded history cap.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReviewEvent {
    pub id: u64,
    #[serde(default)]
    pub at: Timestamp,
    pub position: PositionKey,
    pub answer: Arc<str>,
    pub attempt: Attempt,
    pub requested: Grade,
    pub applied: Grade,
    pub before: Card,
    pub after: Card,
}

/// Practice queue mode, matching the practice panel's two modes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PracticeMode {
    #[default]
    Anki,
    Full,
}

/// Session counters matching the practice panel statistics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeStats {
    pub correct: u32,
    pub incorrect: u32,
    pub streak: u32,
    pub best_streak: u32,
}
/// Resumable practice progress: queue, cursor, attempts and counters.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PracticeSession {
    pub saved_at: Timestamp,
    pub queue: Vec<Drill>,
    /// Number of queue items finished so far; `queue[finished]` is current.
    pub finished: usize,
    pub total: usize,
    pub every_reply: bool,
    pub attempts: BTreeMap<String, Attempt>,
    pub phase: u8,
    pub mode: PracticeMode,
    pub stats: PracticeStats,
}

impl Default for PracticeSession {
    fn default() -> Self {
        Self {
            saved_at: Timestamp::default(),
            queue: Vec::new(),
            finished: 0,
            total: 0,
            every_reply: false,
            attempts: BTreeMap::new(),
            phase: 0,
            mode: PracticeMode::Anki,
            stats: PracticeStats::default(),
        }
    }
}

impl PracticeSession {
    pub fn new(queue: Vec<Drill>, mode: PracticeMode, every_reply: bool, now_ms: i64) -> Self {
        Self {
            saved_at: Timestamp(now_ms),
            total: queue.len(),
            queue,
            finished: 0,
            every_reply,
            attempts: BTreeMap::new(),
            phase: 0,
            mode,
            stats: PracticeStats::default(),
        }
    }

    /// The drill awaiting an answer, or `None` when the queue is done.
    pub fn current(&self) -> Option<&Drill> {
        self.queue.get(self.finished)
    }

    pub fn is_complete(&self) -> bool {
        self.finished >= self.queue.len()
    }

    pub fn remaining(&self) -> usize {
        self.queue.len().saturating_sub(self.finished)
    }

    /// Records an attempt for the current drill and updates session stats.
    pub fn record_attempt(&mut self, attempt: Attempt, correct: bool) -> bool {
        let Some(drill) = self.queue.get(self.finished) else {
            return false;
        };
        self.attempts.insert(drill.key(), attempt);
        if correct {
            self.stats.correct = self.stats.correct.saturating_add(1);
            self.stats.streak = self.stats.streak.saturating_add(1);
            self.stats.best_streak = self.stats.best_streak.max(self.stats.streak);
        } else {
            self.stats.incorrect = self.stats.incorrect.saturating_add(1);
            self.stats.streak = 0;
        }
        true
    }

    /// Moves to the next queued drill.
    pub fn advance(&mut self) -> bool {
        if self.finished < self.queue.len() {
            self.finished += 1;
            true
        } else {
            false
        }
    }

    /// Records the attempt and advances in one step.
    pub fn answer(&mut self, attempt: Attempt, correct: bool) -> bool {
        if self.record_attempt(attempt, correct) {
            self.advance();
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_cannot_erase_failure_or_help() {
        let mut attempt = Attempt {
            failures: 1,
            ..Default::default()
        };
        assert_eq!(attempt.scheduling_grade(Grade::Easy), Grade::Again);
        attempt.failures = 0;
        attempt.hints = 1;
        assert_eq!(attempt.scheduling_grade(Grade::Good), Grade::Hard);
        assert_eq!(attempt.scheduling_grade(Grade::Hard), Grade::Hard);
        attempt.reveals = 1;
        assert_eq!(attempt.scheduling_grade(Grade::Good), Grade::Again);
    }
}
