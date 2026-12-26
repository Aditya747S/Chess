//! Bundled Polyglot book registry, Lucas `.lkop` reader and position move
//! extraction ported from v0.3.3 `polyglotBook.ts` and `lkopBook.ts`.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use chess_core::{GamePosition, Variant};

use crate::error::{OnlineError, Service};
use crate::http::{HttpRequest, HttpTransport};
use crate::polyglot::{
    decode_polyglot_legal_move, decode_polyglot_move, encode_polyglot_move, polyglot_key,
    read_polyglot_book, DecodedPolyglotMove, PolyglotEntry,
};
use crate::util::encode_uri_component;

pub const POLYGLOT_BOOK_ROOT: &str = "/training/library/Openings";
pub const LKOP_BOOK_ID: &str = "lucas-openings";
pub const LKOP_BOOK_PATH: &str = "/training/library/Openings/openings.lkop";
pub const DEFAULT_BUNDLED_BOOK_ID: &str = "gmopenings";

#[derive(Clone, Debug, PartialEq, Eq)]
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

pub fn bundled_books() -> Vec<BundledBook> {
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

pub fn bundled_book_by_id(id: &str) -> Option<BundledBook> {
    bundled_books().into_iter().find(|book| book.id == id)
}

/// Converts `openings.lkop` text into Polyglot entries (`parseLkop`).
pub fn parse_lkop(text: &str) -> Vec<PolyglotEntry> {
    let mut order: Vec<String> = Vec::new();
    let mut merged: HashMap<String, PolyglotEntry> = HashMap::new();
    for line in text.lines() {
        let mut fields = line.split('|');
        let _name = fields.next();
        let Some(moves_field) = fields.next() else {
            continue;
        };
        let moves: Vec<&str> = moves_field.split_whitespace().filter(|s| !s.is_empty()).collect();
        if moves.is_empty() {
            continue;
        }
        let mut pos = GamePosition::start(Variant::Standard);
        for uci in moves {
            let Ok(mv) = pos.parse_uci(uci) else {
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
                        r#move: raw,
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

#[derive(Clone, Debug, PartialEq)]
pub struct BookMove {
    pub mv: DecodedPolyglotMove,
    pub san: String,
    pub weight: u32,
    /// Share of the position's total book weight, 0-100.
    pub percent: f64,
}

/// The moves a book has for `pos`, merged by move and sorted by weight.
pub fn book_moves_for_position(pos: &GamePosition, entries: &[PolyglotEntry]) -> Vec<BookMove> {
    let key = polyglot_key(pos);
    struct Merged {
        mv: DecodedPolyglotMove,
        legal: chess_core::Move,
        san: String,
        weight: u32,
    }
    let mut order: Vec<String> = Vec::new();
    let mut merged: HashMap<String, Merged> = HashMap::new();
    for entry in entries {
        if entry.key != key {
            continue;
        }
        let Some(decoded) = decode_polyglot_move(pos, entry.r#move) else {
            continue;
        };
        let Some(legal) = decode_polyglot_legal_move(pos, entry.r#move) else {
            continue;
        };
        let id = format!(
            "{}:{}:{}",
            decoded.from, decoded.to, decoded.promotion.map(|role| role.char()).unwrap_or(' ')
        );
        if let Some(current) = merged.get_mut(&id) {
            current.weight = current.weight.saturating_add(entry.weight);
        } else {
            order.push(id.clone());
            merged.insert(
                id,
                Merged {
                    mv: decoded,
                    legal,
                    san: pos.san(legal),
                    weight: entry.weight,
                },
            );
        }
    }
    let total: u64 = merged.values().map(|item| item.weight as u64).sum();
    let mut moves: Vec<BookMove> = merged
        .into_values()
        .map(|item| BookMove {
            mv: item.mv,
            san: item.san,
            weight: item.weight,
            percent: if total > 0 {
                (item.weight as f64 / total as f64) * 100.0
            } else {
                0.0
            },
        })
        .collect();
    moves.sort_by(|a, b| b.weight.cmp(&a.weight).then_with(|| a.san.cmp(&b.san)));
    moves
}

/// Per-session cache of parsed bundled books (failed loads are not cached,
/// matching `polyglotBook.ts`).
#[derive(Debug)]
pub struct BundledBookCache {
    entries: Mutex<HashMap<String, Vec<PolyglotEntry>>>,
    order: Mutex<VecDeque<String>>,
    capacity: usize,
}

impl BundledBookCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            order: Mutex::new(VecDeque::new()),
            capacity: capacity.max(1),
        }
    }

    pub fn get(&self, id: &str) -> Option<Vec<PolyglotEntry>> {
        self.entries
            .lock()
            .ok()
            .and_then(|guard| guard.get(id).cloned())
    }

    fn insert(&self, id: String, entries: Vec<PolyglotEntry>) {
        if let Ok(mut map) = self.entries.lock() {
            map.insert(id.clone(), entries);
        }
        if let Ok(mut order) = self.order.lock() {
            order.push_back(id);
            while order.len() > self.capacity {
                if let Some(oldest) = order.pop_front() {
                    if let Ok(mut map) = self.entries.lock() {
                        map.remove(&oldest);
                    }
                } else {
                    break;
                }
            }
        }
    }
}

impl Default for BundledBookCache {
    fn default() -> Self {
        Self::new(64)
    }
}

/// Fetches and parses a bundled book (`loadBundledBook`), caching successes.
pub async fn load_bundled_book(
    transport: &dyn HttpTransport,
    cache: &BundledBookCache,
    id: &str,
) -> Result<Vec<PolyglotEntry>, OnlineError> {
    if let Some(cached) = cache.get(id) {
        return Ok(cached);
    }
    let book = bundled_book_by_id(id).ok_or_else(|| OnlineError::UnknownBundledBook {
        id: id.to_owned(),
    })?;
    let request = HttpRequest::get(Service::LocalAsset, book.path.clone());
    let response = transport.send(request).await?;
    if !response.is_success() {
        return Err(OnlineError::AssetLoad {
            url: book.path,
            status: Some(response.status),
        });
    }
    let entries = if id == LKOP_BOOK_ID {
        parse_lkop(&response.text())
    } else {
        read_polyglot_book(&response.body)?
    };
    cache.insert(id.to_owned(), entries.clone());
    Ok(entries)
}

/// Alias used by UI callers when resolving a relative asset URL.
pub fn encode_book_path(path: &str) -> String {
    path.split('/').map(encode_uri_component).collect::<Vec<_>>().join("/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chess_core::Square;

    fn line(moves: &str) -> String {
        format!("Test opening|{moves}|pgn|C20|N|fen|children|parent|line fens")
    }

    #[test]
    fn parses_lkop_and_merges_repeated_moves() {
        let text = [
            line("e2e4 e7e5"),
            line("e2e4 c7c5"),
            line("d2d4"),
        ]
        .join("\n");
        let entries = parse_lkop(&text);
        let start = GamePosition::start(Variant::Standard);
        let start_key = polyglot_key(&start);
        let e4 = encode_polyglot_move(&start, start.parse_uci("e2e4").unwrap()).unwrap();
        let d4 = encode_polyglot_move(&start, start.parse_uci("d2d4").unwrap()).unwrap();
        let at_start: Vec<&PolyglotEntry> = entries.iter().filter(|e| e.key == start_key).collect();
        assert_eq!(at_start.iter().find(|e| e.move == e4).unwrap().weight, 2);
        assert_eq!(at_start.iter().find(|e| e.move == d4).unwrap().weight, 1);

        let after = parse_lkop(&line("e2e4 e7e5 g1f3"));
        let mut pos = GamePosition::start(Variant::Standard);
        pos.play_uci("e2e4").unwrap();
        pos.play_uci("e7e5").unwrap();
        let nf3 = encode_polyglot_move(&pos, pos.parse_uci("g1f3").unwrap()).unwrap();
        assert!(after
            .iter()
            .any(|entry| entry.key == polyglot_key(&pos) && entry.move == nf3));
    }

    #[test]
    fn skips_malformed_and_illegal_lkop_lines() {
        assert!(parse_lkop("").is_empty());
        assert!(parse_lkop("no separators").is_empty());
        assert_eq!(parse_lkop(&line("e2e4 e7e5 e7e5")).len(), 2);
    }

    #[test]
    fn registry_ids_and_paths_are_unique_and_valid() {
        let books = bundled_books();
        let mut ids: Vec<&str> = books.iter().map(|book| book.id.as_str()).collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), before);
        for book in &books {
            assert!(book.path.starts_with(&format!("{POLYGLOT_BOOK_ROOT}/")));
            assert!(book.path.ends_with(".bin") || book.path.ends_with(".lkop"));
        }
        assert!(bundled_book_by_id(DEFAULT_BUNDLED_BOOK_ID).is_some());
        assert!(bundled_book_by_id("nope").is_none());
    }

    #[test]
    fn book_moves_merge_and_percent_sort() {
        let pos = GamePosition::start(Variant::Standard);
        let key = polyglot_key(&pos);
        let e4 = (12u16 << 6) | 28;
        let d4 = (11u16 << 6) | 27;
        let entries = vec![
            PolyglotEntry {
                key: key.clone(),
                move: e4,
                weight: 3,
                learn: 0,
            },
            PolyglotEntry {
                key: key.clone(),
                move: d4,
                weight: 1,
                learn: 0,
            },
            PolyglotEntry {
                key: key.clone(),
                move: e4,
                weight: 1,
                learn: 0,
            },
        ];
        let moves = book_moves_for_position(&pos, &entries);
        assert_eq!(moves.len(), 2);
        assert_eq!(moves[0].san, "e4");
        assert_eq!(moves[0].weight, 4);
        assert_eq!(moves[0].percent, 80.0);
        assert_eq!(moves[0].mv.from, Square::E2);
        assert_eq!(moves[1].san, "d4");
        assert_eq!(moves[1].percent, 20.0);
    }

    #[test]
    fn ignores_other_positions_and_illegal_moves() {
        let pos = GamePosition::start(Variant::Standard);
        let key = polyglot_key(&pos);
        let entries = vec![
            PolyglotEntry {
                key: "0000000000000001".into(),
                r#move: (12 << 6) | 28,
                weight: 10,
                learn: 0,
            },
            PolyglotEntry {
                key: key.clone(),
                move: (0 << 6) | 63,
                weight: 10,
                learn: 0,
            },
            PolyglotEntry {
                key,
                move: (11 << 6) | 27,
                weight: 2,
                learn: 0,
            },
        ];
        let moves = book_moves_for_position(&pos, &entries);
        assert_eq!(moves.iter().map(|m| m.san.as_str()).collect::<Vec<_>>(), vec!["d4"]);
        assert!(book_moves_for_position(&pos, &[]).is_empty());
        let zero = book_moves_for_position(
            &pos,
            &[PolyglotEntry {
                key: polyglot_key(&pos),
                r#move: (12 << 6) | 28,
                weight: 0,
                learn: 0,
            }],
        );
        assert_eq!(zero[0].percent, 0.0);
    }
}
