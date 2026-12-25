//! Streaming PGN import with bounded batches, progress and cancellation.
//!
//! Input is read through a single streaming `pgn_reader::Reader` (optionally
//! bzip2/zstd decompressed); each bounded batch is appended through a DuckDB
//! appender and flushed so cancellation retains already committed games.

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::codec::{read_pgn_batch, PgnParseOptions};
use crate::database::{game_appender, stored_game_values, Database};
use crate::import::{Cancellation, ImportPhase, ImportProgress};
use crate::Result;

pub const DEFAULT_IMPORT_BATCH_SIZE: usize = 2000;
const MAX_IMPORT_BATCH_SIZE: usize = 50_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PgnImportOptions {
    /// Skip games that start illegally and retain the valid prefix of a game
    /// with a later illegal move (v0.3.3 `convert_pgn` behavior).
    pub continue_on_invalid_move: bool,
    /// Skip games at or before this Unix-seconds timestamp cutoff.
    pub timestamp_cutoff: Option<i32>,
    /// Number of games per append/flush/cancellation-check batch.
    pub batch_size: usize,
}

impl Default for PgnImportOptions {
    fn default() -> Self {
        Self {
            continue_on_invalid_move: true,
            timestamp_cutoff: None,
            batch_size: DEFAULT_IMPORT_BATCH_SIZE,
        }
    }
}

impl PgnImportOptions {
    fn codec_options(&self) -> PgnParseOptions {
        PgnParseOptions {
            continue_on_invalid_move: self.continue_on_invalid_move,
            timestamp_cutoff: self.timestamp_cutoff,
        }
    }

    fn bounded_batch_size(&self) -> usize {
        self.batch_size.clamp(1, MAX_IMPORT_BATCH_SIZE)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportReport {
    pub progress: ImportProgress,
    /// First failure message when `progress.phase` is `Failed`; committed
    /// batches remain in the database and are reflected in `counts`.
    pub error: Option<String>,
}

impl ImportReport {
    pub fn is_cancelled(&self) -> bool {
        self.progress.phase == ImportPhase::Cancelled
    }

    pub fn is_failed(&self) -> bool {
        self.progress.phase == ImportPhase::Failed || self.error.is_some()
    }

    pub fn imported(&self) -> u64 {
        self.progress.counts.imported
    }
}

struct CountingReader<R: Read> {
    inner: R,
    count: Arc<AtomicU64>,
}

impl<R: Read> Read for CountingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buf)?;
        self.count.fetch_add(read as u64, Ordering::Relaxed);
        Ok(read)
    }
}

impl Database {
    /// Streams PGN files (`.pgn`, `.pgn.bz2`, `.pgn.zst`) into the open
    /// database. Checks cancellation between bounded batches; every batch is
    /// flushed before checking again so cancelled imports retain committed
    /// games and report their counts. Returns a report rather than dropping
    /// counts on parse/data errors; database setup errors are returned as
    /// `Err`.
    pub fn import_pgn_files(
        &mut self,
        files: &[PathBuf],
        options: &PgnImportOptions,
        cancel: &dyn Cancellation,
        mut on_progress: impl FnMut(&ImportProgress),
    ) -> Result<ImportReport> {
        let report = import_pgn_files_into(self.connection(), files, options, cancel, &mut on_progress)?;
        if report.progress.counts.imported > 0 {
            self.clear_caches();
        }
        Ok(report)
    }
}

/// Port of the `convert_pgn` command: creates a new database (`title`/
/// `description` stored) or opens the existing v2 database without changing
/// its metadata, then streams all files through [`Database::import_pgn_files`].
/// With no files, returns a finished empty report without creating a file.
pub fn import_pgn_to_file(
    files: &[PathBuf],
    db_path: &Path,
    title: &str,
    description: Option<&str>,
    options: &PgnImportOptions,
    cancel: &dyn Cancellation,
    on_progress: impl FnMut(&ImportProgress),
) -> Result<ImportReport> {
    if files.is_empty() {
        let mut progress = ImportProgress::new(None);
        progress.finish();
        return Ok(ImportReport {
            progress,
            error: None,
        });
    }
    let mut db = if db_path.exists() {
        Database::open_existing(db_path)?
    } else {
        Database::create(db_path, title, description.unwrap_or_default())?
    };
    db.import_pgn_files(files, options, cancel, on_progress)
}

fn import_pgn_files_into(
    conn: &duckdb::Connection,
    files: &[PathBuf],
    options: &PgnImportOptions,
    cancel: &dyn Cancellation,
    on_progress: &mut dyn FnMut(&ImportProgress),
) -> Result<ImportReport> {
    let total_bytes = {
        let mut total = Some(0u64);
        for file in files {
            match std::fs::metadata(file) {
                Ok(meta) => {
                    if let Some(value) = total {
                        total = Some(value.saturating_add(meta.len()));
                    }
                }
                Err(_) => total = None,
            }
        }
        total
    };
    let mut progress = ImportProgress::new(total_bytes);
    let mut error: Option<String> = None;

    if progress.check_cancelled(cancel) {
        on_progress(&progress);
        return Ok(ImportReport { progress, error });
    }

    let batch_size = options.bounded_batch_size();
    let codec_options = options.codec_options();

    'files: for file_path in files {
        if progress.check_cancelled(cancel) {
            break;
        }
        let current_file_name = file_path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| file_path.to_string_lossy().into_owned());
        progress.current_file = Some(current_file_name);
        on_progress(&progress);

        let raw_file = match File::open(file_path) {
            Ok(file) => file,
            Err(err) => {
                progress.phase = ImportPhase::Failed;
                error = Some(format!("Failed to open '{}': {err}", file_path.display()));
                break;
            }
        };
        let counter = Arc::new(AtomicU64::new(0));
        let raw = CountingReader {
            inner: raw_file,
            count: counter.clone(),
        };
        let extension = file_path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase());
        let uncompressed: Box<dyn Read> = match extension.as_deref() {
            Some("bz2") => Box::new(bzip2::read::MultiBzDecoder::new(raw)),
            Some("zst") => match zstd::Decoder::new(raw) {
                Ok(decoder) => Box::new(decoder),
                Err(err) => {
                    progress.phase = ImportPhase::Failed;
                    error = Some(format!(
                        "Failed to decode '{}': {err}",
                        file_path.display()
                    ));
                    break;
                }
            },
            _ => Box::new(raw),
        };
        let mut reader = pgn_reader::Reader::new(uncompressed);
        let mut bytes_seen = 0u64;

        loop {
            if progress.check_cancelled(cancel) {
                break 'files;
            }
            let mut appender = match game_appender(conn) {
                Ok(appender) => appender,
                Err(err) => {
                    progress.phase = ImportPhase::Failed;
                    error = Some(format!("Failed to open game appender: {err}"));
                    break 'files;
                }
            };
            let outcome = read_pgn_batch(&mut reader, &codec_options, batch_size, |game| {
                let values = stored_game_values(game);
                appender.append_row(duckdb::appender_params_from_iter(values))?;
                Ok(())
            });
            let flush_result = appender.flush();
            drop(appender);

            let bytes_now = counter.load(Ordering::Relaxed);
            let bytes_delta = bytes_now.saturating_sub(bytes_seen);
            bytes_seen = bytes_now;
            progress.record_batch(
                outcome.stats.stored as u64,
                outcome.stats.skipped as u64,
                0,
                bytes_delta,
            );

            if let Err(err) = flush_result {
                progress.phase = ImportPhase::Failed;
                error = Some(format!(
                    "Failed to import '{}': {err}",
                    file_path.display()
                ));
                break 'files;
            }
            if let Some(err) = outcome.error {
                progress.phase = ImportPhase::Failed;
                error = Some(format!(
                    "Failed to import '{}': {err}",
                    file_path.display()
                ));
                break 'files;
            }
            on_progress(&progress);
            if outcome.stats.done || outcome.stats.read == 0 {
                break;
            }
        }
    }

    if progress.phase != ImportPhase::Failed && progress.phase != ImportPhase::Cancelled {
        progress.finish();
    }
    if let Err(err) = conn.execute_batch("CHECKPOINT;") {
        if error.is_none() {
            error = Some(format!("Failed to checkpoint imported games: {err}"));
            progress.phase = ImportPhase::Failed;
        }
    }
    on_progress(&progress);
    Ok(ImportReport { progress, error })
}
