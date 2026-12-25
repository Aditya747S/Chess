//! Fixed-capacity, bounded-line log ring shared by readers, the supervisor and
//! callers. The latest log is retained after a process exits so failures can be
//! inspected.

use std::collections::VecDeque;
use std::io::{self, BufRead};
use std::sync::{Arc, Mutex};

/// Hard cap on retained log lines per engine generation.
pub const LOG_CAPACITY: usize = 512;
/// Hard cap on bytes retained from any single stdout/stderr line.
pub const MAX_LINE_BYTES: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LogKind {
    /// Written to engine stdin by the single worker/writer.
    Sent,
    /// Read from engine stdout.
    Received,
    /// Read from engine stderr.
    Stderr,
    /// Supervisor diagnostics (start, exit, failures).
    System,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub kind: LogKind,
    /// `Arc<str>` so the ring and the `Log` event share one bounded allocation.
    pub text: Arc<str>,
    /// Monotonic sequence number across the ring's lifetime.
    pub seq: u64,
}

impl LogLine {
    pub fn text(&self) -> &str {
        &self.text
    }
}

struct LogInner {
    lines: VecDeque<LogLine>,
    next_seq: u64,
    revision: u64,
}

#[derive(Clone)]
pub struct EngineLog {
    inner: Arc<Mutex<LogInner>>,
}

impl Default for EngineLog {
    fn default() -> Self {
        Self {
            inner: Arc::new(Mutex::new(LogInner {
                lines: VecDeque::with_capacity(LOG_CAPACITY),
                next_seq: 0,
                revision: 0,
            })),
        }
    }
}

impl EngineLog {
    /// Append one line, returning the stored record (the ring keeps a clone).
    pub fn record(&self, kind: LogKind, text: &str) -> LogLine {
        let capped = cap_text(text);
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let seq = inner.next_seq;
        inner.next_seq = inner.next_seq.saturating_add(1);
        if inner.lines.len() >= LOG_CAPACITY {
            inner.lines.pop_front();
        }
        let line = LogLine {
            kind,
            text: capped,
            seq,
        };
        inner.lines.push_back(line.clone());
        inner.revision = inner.revision.saturating_add(1);
        line
    }

    pub fn push(&self, kind: LogKind, text: &str) {
        let _ = self.record(kind, text);
    }

    /// Copy of the retained lines, oldest first. Cloning lines only bumps the
    /// `Arc` refcounts.
    pub fn snapshot(&self) -> Vec<LogLine> {
        let inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        inner.lines.iter().cloned().collect()
    }

    pub fn revision(&self) -> u64 {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .revision
    }

    pub fn len(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .lines
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn clear(&self) {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        inner.lines.clear();
        inner.revision = inner.revision.saturating_add(1);
    }
}

fn cap_text(text: &str) -> Arc<str> {
    if text.len() <= MAX_LINE_BYTES {
        return Arc::from(text);
    }
    let mut end = MAX_LINE_BYTES;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    Arc::from(&text[..end])
}

/// Read one line into `buf`, copying at most `max` bytes and discarding the
/// rest of an overlong line without allocating. Returns `Ok(None)` at EOF,
/// otherwise `Ok(Some(truncated))`. Trailing `\n` and `\r` are removed.
pub(crate) fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    buf: &mut Vec<u8>,
    max: usize,
) -> io::Result<Option<bool>> {
    buf.clear();
    let mut saw_bytes = false;
    let mut truncated = false;
    loop {
        let (take, newline) = {
            let available = match reader.fill_buf() {
                Ok(bytes) => bytes,
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(err) => return Err(err),
            };
            if available.is_empty() {
                if !saw_bytes && buf.is_empty() {
                    return Ok(None);
                }
                if buf.last() == Some(&b'\r') {
                    buf.pop();
                }
                return Ok(Some(truncated));
            }
            saw_bytes = true;
            match available.iter().position(|&byte| byte == b'\n') {
                Some(pos) => {
                    let content = &available[..pos];
                    if buf.len() < max {
                        let room = max - buf.len();
                        let copy = content.len().min(room);
                        buf.extend_from_slice(&content[..copy]);
                        if copy < content.len() {
                            truncated = true;
                        }
                    } else if !content.is_empty() {
                        truncated = true;
                    }
                    (pos + 1, true)
                }
                None => {
                    if buf.len() < max {
                        let room = max - buf.len();
                        let copy = available.len().min(room);
                        buf.extend_from_slice(&available[..copy]);
                        if copy < available.len() {
                            truncated = true;
                        }
                    } else {
                        truncated = true;
                    }
                    (available.len(), false)
                }
            }
        };
        reader.consume(take);
        if newline {
            if buf.last() == Some(&b'\r') {
                buf.pop();
            }
            return Ok(Some(truncated));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn ring_is_bounded_and_revision_changes() {
        let log = EngineLog::default();
        log.push(LogKind::Sent, "uci");
        log.push(LogKind::Received, "uciok");
        assert_eq!(log.snapshot().len(), 2);
        let before = log.revision();
        for index in 0..LOG_CAPACITY + 25 {
            log.push(LogKind::Sent, &index.to_string());
        }
        let lines = log.snapshot();
        assert_eq!(lines.len(), LOG_CAPACITY);
        assert_eq!(lines.last().unwrap().text(), (LOG_CAPACITY + 24).to_string());
        assert!(log.revision() > before);
        assert!(lines[0].seq > 1);
        log.clear();
        assert!(log.is_empty());
    }

    #[test]
    fn lines_are_capped() {
        let log = EngineLog::default();
        let long = "x".repeat(MAX_LINE_BYTES * 4);
        let line = log.record(LogKind::Stderr, &long);
        assert_eq!(line.text.len(), MAX_LINE_BYTES);
        assert_eq!(log.snapshot()[0].text.len(), MAX_LINE_BYTES);
    }

    #[test]
    fn bounded_reader_truncates_without_allocating_rest() {
        let input = format!("{}\nshort\r\nlast", "a".repeat(10_000));
        let mut reader = io::BufReader::new(Cursor::new(input.into_bytes()));
        let mut buf = Vec::new();
        assert_eq!(read_bounded_line(&mut reader, &mut buf, 8).unwrap(), Some(true));
        assert_eq!(buf.len(), 8);
        assert_eq!(read_bounded_line(&mut reader, &mut buf, 8).unwrap(), Some(false));
        assert_eq!(buf, b"short");
        assert_eq!(read_bounded_line(&mut reader, &mut buf, 8).unwrap(), Some(false));
        assert_eq!(buf, b"last");
        assert_eq!(read_bounded_line(&mut reader, &mut buf, 8).unwrap(), None);
    }
}
