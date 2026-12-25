//! Bundled Polyglot opening book registry, `.lkop` reader, cache and
//! position-move lookup, ported from `src/utils/polyglotBook.ts` and
//! `src/utils/lkopBook.ts` (v0.3.3).

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use chess_core::{Chess, EnPassantMode, Position, Role};
use serde::{Deserialize, Serialize};
use shakmaty::fen::Fen;
use shakmaty::san::SanPlus;
use shakmaty::uci::UciMove;

use crate::error::{Result as ToolsResult, ToolsError};

use super::polyglot::{
    DecodedPolyglotMove, PolyglotEntry, decode_polyglot_move, decode_polyglot_move_to_chess,
    encode_polyglot_move, polyglot_key, read_polyglot_book,
};

pub const POLYGLOT_BOOK_ROOT: &str = "/training/library/Openings";
pub const LKOP_BOOK_ID: &str = "lucas-openings";
pub const LKOP_BOOK_PATH: &str = "/training/library/Openings/openings.lkop";
pub const DEFAULT_BUNDLED_BOOK_ID: &str = "gmopenings";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundledBook {
    pub id: String,
    pub label: String,
    /// Public URL/path of the `.bin` or `.lkop` file.
    pub path: String,
}

fn bundled(folder: &str, names: &[&str]) -> Vec<BundledBook> {
    names
        .iter()
        .map(|name| BundledBook {
            id: format!("{}/{}", folder.to_lowercase(), name.to_lowercase()),
            label: format!("{name} ({folder})"),
            path: format!("{POLYGLOT_BOOK_ROOT}/{folder}/{name}.bin"),
        })
        .collect()
}

fn build_bundled_books() -> Vec<BundledBook> {
    let mut books = vec![
        BundledBook {
            id: "gmopenings".to_owned(),
            label: "GM openings".to_owned(),
            path: format!("{POLYGLOT_BOOK_ROOT}/GMopenings.bin"),
        },
        BundledBook {
            id: "fics15".to_owned(),
            label: "FICS 2015".to_owned(),
            path: format!("{POLYGLOT_BOOK_ROOT}/fics15.bin"),
        },
        BundledBook {
            id: "irina".to_owned(),
            label: "Irina".to_owned(),
            path: format!("{POLYGLOT_BOOK_ROOT}/irina.bin"),
        },
    ];
    books.extend(bundled(
        "Extras",
        &[
            "Ag2000", "Ch2100", "Ch2250", "Da1550", "Ga1900", "Ia2660", "Jack1918",
            "Javi6351", "Kk2440", "Mo2180", "Ob2600", "Pc1800", "Pe1600", "Pj1450",
            "Qs1450", "Ro1600", "Tca", "We1700", "Zv2300", "axel1950", "ceme1920",
            "clon2180",
        ],
    ));
    books.extend(bundled(
        "Players",
        &[
            "alekhine", "anand", "botvinnik", "capablanca", "carlsen", "euwe", "fischer",
            "karpov", "kasparov", "kramnik", "lasker", "petrosian", "smyslov", "spassky",
            "steinitz", "tal",
        ],
    ));
    books.push(BundledBook {
        id: LKOP_BOOK_ID.to_owned(),
        label: "Lucas openings".to_owned(),
        path: LKOP_BOOK_PATH.to_owned(),
    });
    books
}

pub fn bundled_books() -> &'static [BundledBook] {
    static BOOKS: OnceLock<Vec<BundledBook>> = OnceLock::new();
    BOOKS.get_or_init(build_bundled_books)
}

pub fn bundled_book_by_id(id: &str) -> Option<&'static BundledBook> {
    bundled_books().iter().find(|book| book.id == id)
}

/// Resolves a bundled book path against the web `public/` directory (the
/// bundle path starts with `/`).
pub fn bundled_book_file(public_dir: &Path, book: &BundledBook) -> PathBuf {
    public_dir.join(book.path.trim_start_matches('/'))
}

/// Converts `openings.lkop` text into Polyglot entries.
pub fn parse_lkop(text: &str) -> Vec<PolyglotEntry> {
    let mut start = Chess::default();
    let _ = &mut start;
    let mut order: Vec<String> = Vec::new();
    let mut merged: HashMap<String, PolyglotEntry> = HashMap::new();

    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let Some(field) = line.split('|').nth(1) else {
            continue;
        };
        let moves: Vec<&str> = field.split_whitespace().filter(|m| !m.is_empty()).collect();
        if moves.is_empty() {
            continue;
        }
        let mut pos = Chess::default();
        for uci in moves {
            let Ok(parsed) = UciMove::from_ascii(uci.as_bytes()) else {
                break;
            };
            let Ok(mv) = parsed.to_move(&pos) else {
                break;
            };
            if !pos.is_legal(mv) {
                break;
            }
            let key = polyglot_key(&pos);
            let Ok(raw) = encode_polyglot_move(&pos, mv) else {
                break;
            };
            let id = format!("{key}:{raw}");
            if let Some(entry) = merged.get_mut(&id) {
                entry.weight = entry.weight.saturating_add(1);
            } else {
                order.push(id.clone());
                merged.insert(
                    id,
                    PolyglotEntry {
                        key,
                        move: raw,
                        weight: 1,
                        learn: 0,
                    },
                );
            }
            pos.play_unchecked(mv);
        }
    }

    order
        .into_iter()
        .filter_map(|id| merged.remove(&id))
        .collect()
}

pub fn read_lkop_file(path: &Path) -> ToolsResult<Vec<PolyglotEntry>> {
    let text = std::fs::read_to_string(path).map_err(|err| {
        ToolsError::message(format!(
            "Failed to load {}: {err}",
            path.to_string_lossy()
        ))
    })?;
    Ok(parse_lkop(&text))
}

/// Loads a bundled book by id from the web `public/` directory.
pub fn load_bundled_book_from_public(
    public_dir: &Path,
    id: &str,
) -> ToolsResult<Arc<Vec<PolyglotEntry>>> {
    let Some(book) = bundled_book_by_id(id) else {
        return Err(ToolsError::message(format!("Unknown bundled book: {id}")));
    };
    let file = bundled_book_file(public_dir, book);
    let entries = if id == LKOP_BOOK_ID {
        read_lkop_file(&file)?
    } else {
        let bytes = std::fs::read(&file).map_err(|err| {
            ToolsError::message(format!("Failed to load {}: {err}", book.path))
        })?;
        read_polyglot_book(&bytes)?
    };
    Ok(Arc::new(entries))
}

/// Bounded per-session book cache. Successful books are cached; failed loads
/// are not cached so selecting the book again retries. The oldest book is
/// released past `max_entries` to keep RAM bounded (v0.3.3 cached every book
/// for the whole WebView session).
pub struct BookCache {
    max_entries: usize,
    entries: HashMap<String, Arc<Vec<PolyglotEntry>>>,
    order: VecDeque<String>,
}

pub const DEFAULT_BOOK_CACHE_ENTRIES: usize = 4;

impl Default for BookCache {
    fn default() -> Self {
        Self::new(DEFAULT_BOOK_CACHE_ENTRIES)
    }
}

impl BookCache {
    pub fn new(max_entries: usize) -> Self {
        Self {
            max_entries: max_entries.max(1),
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, id: &str) -> Option<Arc<Vec<PolyglotEntry>>> {
        self.entries.get(id).cloned()
    }

    pub fn invalidate(&mut self, id: &str) {
        self.entries.remove(id);
        self.order.retain(|item| item != id);
    }

    pub fn load(&mut self, public_dir: &Path, id: &str) -> ToolsResult<Arc<Vec<PolyglotEntry>>> {
        if let Some(cached) = self.get(id) {
            return Ok(cached);
        }
        let loaded = load_bundled_book_from_public(public_dir, id)?;
        if !self.entries.contains_key(id) {
            self.order.push_back(id.to_owned());
        }
        self.entries.insert(id.to_owned(), Arc::clone(&loaded));
        while self.entries.len() > self.max_entries {
            if let Some(oldest) = self.order.pop_front() {
                self.entries.remove(&oldest);
            } else {
                break;
            }
        }
        Ok(loaded)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BookMove {
    pub r#move: DecodedPolyglotMove,
    pub san: String,
    pub weight: u32,
    /// Share of the position's total book weight, 0-100.
    pub percent: f64,
}

fn promotion_key(promotion: Option<Role>) -> &'static str {
    match promotion {
        None => "",
        Some(Role::Knight) => "n",
        Some(Role::Bishop) => "b",
        Some(Role::Rook) => "r",
        Some(Role::Queen) => "q",
        Some(_) => "?",
    }
}

/// The moves a book has for `pos`, merged by move and sorted by weight.
/// Entries for other positions and illegal moves are ignored.
pub fn book_moves_for_position(pos: &Chess, entries: &[PolyglotEntry]) -> Vec<BookMove> {
    let key = polyglot_key(pos);
    let mut merged: HashMap<String, (DecodedPolyglotMove, String, u32)> = HashMap::new();
    for entry in entries {
        if entry.key != key {
            continue;
        }
        let Some(decoded) = decode_polyglot_move(pos, entry.move) else {
            continue;
        };
        let Some(chess_move) = decode_polyglot_move_to_chess(pos, entry.move) else {
            continue;
        };
        if !pos.is_legal(chess_move) {
            continue;
        }
        let id = format!(
            "{}:{}:{}",
            decoded.from,
            decoded.to,
            promotion_key(decoded.promotion)
        );
        if let Some(current) = merged.get_mut(&id) {
            current.2 = current.2.saturating_add(entry.weight);
        } else {
            merged.insert(
                id,
                (
                    decoded,
                    SanPlus::from_move(pos.clone(), chess_move).to_string(),
                    entry.weight,
                ),
            );
        }
    }
    let total: u64 = merged.values().map(|(_, _, weight)| u64::from(*weight)).sum();
    let mut moves: Vec<BookMove> = merged
        .into_values()
        .map(|(r#move, san, weight)| BookMove {
            r#move,
            san,
            weight,
            percent: if total > 0 {
                f64::from(weight) / total as f64 * 100.0
            } else {
                0.0
            },
        })
        .collect();
    moves.sort_by(|a, b| {
        b.weight
            .cmp(&a.weight)
            .then_with(|| a.san.cmp(&b.san))
    });
    moves
}

/// The FEN of a position in the exact `makeFen(toSetup())` shape used by the
/// TS helpers (legal en-passant field, six fields).
pub fn position_fen(pos: &Chess) -> String {
    Fen::from_position(pos, EnPassantMode::Legal).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chess_core::Square;
    use shakmaty::san::San;

    const START_KEY: &str = "463b96181691fc9c";
    const E4: u16 = (12 << 6) | 28;
    const D4: u16 = (11 << 6) | 27;

    fn entry(key: &str, mv: u16, weight: u32) -> PolyglotEntry {
        PolyglotEntry {
            key: key.to_owned(),
            move: mv,
            weight,
            learn: 0,
        }
    }

    #[test]
    fn bundled_registry_has_unique_ids_and_shipped_paths() {
        let ids: Vec<&str> = bundled_books().iter().map(|b| b.id.as_str()).collect();
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), ids.len());
        for book in bundled_books() {
            assert!(book.path.starts_with(&format!("{POLYGLOT_BOOK_ROOT}/")));
            assert!(book.path.ends_with(".bin") || book.path.ends_with(".lkop"));
        }
        assert!(bundled_book_by_id(DEFAULT_BUNDLED_BOOK_ID).is_some());
        assert_eq!(bundled_books().len(), 42);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        for book in bundled_books() {
            let file = bundled_book_file(&root.join("public"), book);
            assert!(file.is_file(), "missing {}", file.display());
        }
    }

    #[test]
    fn book_moves_merge_and_percentages() {
        let pos = Chess::default();
        assert_eq!(polyglot_key(&pos), START_KEY);
        let moves = book_moves_for_position(
            &pos,
            &[
                entry(START_KEY, E4, 3),
                entry(START_KEY, D4, 1),
                entry(START_KEY, E4, 1),
            ],
        );
        let summary: Vec<(&str, u32)> = moves.iter().map(|m| (m.san.as_str(), m.weight)).collect();
        assert_eq!(summary, vec![("e4", 4), ("d4", 1)]);
        assert_eq!(moves[0].percent, 80.0);
        assert_eq!(moves[1].percent, 20.0);

        let ignored = book_moves_for_position(
            &pos,
            &[
                entry("0000000000000001", E4, 10),
                entry(START_KEY, 63, 10),
                entry(START_KEY, D4, 2),
            ],
        );
        assert_eq!(ignored.iter().map(|m| m.san.as_str()).collect::<Vec<_>>(), vec!["d4"]);
        assert!(book_moves_for_position(&pos, &[]).is_empty());
        assert_eq!(
            book_moves_for_position(&pos, &[entry(START_KEY, E4, 0)])[0].percent,
            0.0
        );
        assert_eq!(
            moves[0].r#move,
            DecodedPolyglotMove {
                from: 12,
                to: 28,
                promotion: None
            }
        );
    }

    #[test]
    fn lkop_merges_repeated_moves_and_skips_illegal_lines() {
        let line = |moves: &str| format!("Test opening|{moves}|pgn|C20|N|fen|children|parent|line fens");
        let entries = parse_lkop(
            &[
                line("e2e4 e7e5"),
                line("e2e4 c7c5"),
                line("d2d4"),
            ]
            .join("\n"),
        );
        let e4 = (12 << 6) | 28;
        let d4 = (11 << 6) | 27;
        let at_start: Vec<_> = entries.iter().filter(|e| e.key == START_KEY).collect();
        assert_eq!(at_start.iter().find(|e| e.move == e4).unwrap().weight, 2);
        assert_eq!(at_start.iter().find(|e| e.move == d4).unwrap().weight, 1);

        let pos_after_two = {
            let mut pos = Chess::default();
            for uci in ["e2e4", "e7e5"] {
                let mv = UciMove::from_ascii(uci.as_bytes())
                    .unwrap()
                    .to_move(&pos)
                    .unwrap();
                pos.play_unchecked(mv);
            }
            pos
        };
        let nf3 = encode_polyglot_move(
            &pos_after_two,
            San::from_ascii(b"Nf3")
                .unwrap()
                .to_move(&pos_after_two)
                .unwrap(),
        )
        .unwrap();
        let three = parse_lkop(&line("e2e4 e7e5 g1f3"));
        assert!(three
            .iter()
            .any(|e| e.key == polyglot_key(&pos_after_two) && e.move == nf3));

        assert!(parse_lkop("").is_empty());
        assert!(parse_lkop("no separators").is_empty());
        assert_eq!(parse_lkop(&line("e2e4 e7e5 e7e5")).len(), 2);

        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let lkop_path = root.join("public/training/library/Openings/openings.lkop");
        if lkop_path.is_file() {
            assert!(parse_lkop(&std::fs::read_to_string(lkop_path).unwrap()).len() > 1000);
        }
        let _ = Square::A1;
    }

    #[test]
    fn cache_rejects_unknown_books_and_bounds_entries() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let public = root.join("public");
        let mut cache = BookCache::new(2);
        assert!(cache.load(&public, "nope").is_err());
        assert!(cache.is_empty());
        if public.is_dir() {
            let _ = cache.load(&public, "fics15");
            let _ = cache.load(&public, "irina");
            let _ = cache.load(&public, "gmopenings");
            assert!(cache.len() <= 2);
            cache.invalidate("irina");
            assert!(cache.get("irina").is_none());
        }
    }
}
