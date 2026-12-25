//! Database file format detection and migration metadata.
//!
//! Detection is pure header inspection. SQLite's header is fixed and exact;
//! DuckDB's `DUCK` magic accepts start/offset-8 conservatively and still needs
//! validation against real fixture files (see `README.md` fixture plan).

use std::fs::File;
use std::io::Read;
use std::path::Path;

use crate::{DbError, Result};

pub const SQLITE_HEADER: &[u8; 16] = b"SQLite format 3\0";
/// DuckDB files carry `DUCK` at the start / offset 8 depending on version.
/// We accept either location, then confirm with fixtures before opening.
const DUCKDB_MAGIC: &[u8; 4] = b"DUCK";

/// The current backend only supports these two on-disk game database formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatabaseFormat {
    /// Released SQLite schema (`Games`, `Players`, `Events`, `Sites`, `Info`).
    LegacySqlite,
    /// Current DuckDB format with `game_id_sequence`, `db_info`, `games`.
    DuckDb,
    Unknown,
}

impl DatabaseFormat {
    pub fn detect_bytes(header: &[u8]) -> Self {
        if header.len() >= SQLITE_HEADER.len() && &header[..SQLITE_HEADER.len()] == SQLITE_HEADER {
            return Self::LegacySqlite;
        }
        let duck_at_start = header.get(..4) == Some(DUCKDB_MAGIC.as_slice());
        let duck_at_offset_8 = header.get(8..12) == Some(DUCKDB_MAGIC.as_slice());
        if duck_at_start || duck_at_offset_8 {
            return Self::DuckDb;
        }
        Self::Unknown
    }

    /// Reads only the first 16 bytes; no database engine is opened.
    pub fn detect_file(path: &Path) -> Result<Self> {
        let mut header = [0u8; 16];
        let mut file = File::open(path)?;
        let mut read = 0usize;
        while read < header.len() {
            match file.read(&mut header[read..]) {
                Ok(0) => break,
                Ok(n) => read += n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(DbError::Io(e)),
            }
        }
        Ok(Self::detect_bytes(&header[..read]))
    }

    pub fn is_legacy_sqlite(self) -> bool {
        self == Self::LegacySqlite
    }

    pub fn is_duckdb(self) -> bool {
        self == Self::DuckDb
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_sqlite_header() {
        assert_eq!(
            DatabaseFormat::detect_bytes(b"SQLite format 3\0rest"),
            DatabaseFormat::LegacySqlite
        );
        assert_eq!(
            DatabaseFormat::detect_bytes(b"SQLite format 3"),
            DatabaseFormat::Unknown
        );
    }

    #[test]
    fn detects_duckdb_candidates_and_rejects_garbage() {
        let mut offset = vec![0u8; 16];
        offset[8..12].copy_from_slice(b"DUCK");
        assert_eq!(DatabaseFormat::detect_bytes(&offset), DatabaseFormat::DuckDb);
        assert_eq!(
            DatabaseFormat::detect_bytes(b"DUCK\x00\x00\x00\x00"),
            DatabaseFormat::DuckDb
        );
        assert_eq!(
            DatabaseFormat::detect_bytes(b"not a database"),
            DatabaseFormat::Unknown
        );
        assert_eq!(DatabaseFormat::detect_bytes(b""), DatabaseFormat::Unknown);
    }

    #[test]
    fn detect_file_reads_only_header() {
        let dir = tempfile::tempdir().unwrap();
        let sqlite = dir.path().join("old.db3");
        std::fs::write(&sqlite, b"SQLite format 3\0more bytes").unwrap();
        assert_eq!(
            DatabaseFormat::detect_file(&sqlite).unwrap(),
            DatabaseFormat::LegacySqlite
        );
    }
}
