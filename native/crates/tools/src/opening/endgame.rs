//! Shipped endgame catalogs and the built-in endgame training catalog,
//! ported from `src/utils/endgameLibrary.ts`, `src/data/endgames.ts` and the
//! catalog/filter behavior of the `EndgameLibraryModal`/`EndgameTrainingModal`.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use chess_core::{GamePosition, Variant};
use serde::{Deserialize, Serialize};

use super::training_formats::{IniEndingEntry, parse_endings_ini};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EndgameSourceId {
    #[serde(rename = "endings0")]
    Endings0,
    #[serde(rename = "endings1")]
    Endings1,
    #[serde(rename = "endingsM")]
    EndingsM,
}

impl EndgameSourceId {
    pub const fn as_str(self) -> &'static str {
        match self {
            EndgameSourceId::Endings0 => "endings0",
            EndgameSourceId::Endings1 => "endings1",
            EndgameSourceId::EndingsM => "endingsM",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "endings0" => Some(EndgameSourceId::Endings0),
            "endings1" => Some(EndgameSourceId::Endings1),
            "endingsM" => Some(EndgameSourceId::EndingsM),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndgameSection {
    pub name: String,
    pub entries: Vec<IniEndingEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndgameSource {
    pub id: EndgameSourceId,
    pub label: String,
    pub sections: Vec<EndgameSection>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndgameSourceFile {
    pub id: EndgameSourceId,
    pub label: &'static str,
    pub url: &'static str,
}

/// Rows rendered at once in the modal; catalogs can hold thousands of positions.
pub const ENDGAME_VIRTUAL_ROW_ESTIMATE_PX: usize = 32;

pub const ENDGAME_SOURCE_FILES: [EndgameSourceFile; 3] = [
    EndgameSourceFile {
        id: EndgameSourceId::Endings0,
        label: "Endgame Catalog 1",
        url: "/training/endings0.ini",
    },
    EndgameSourceFile {
        id: EndgameSourceId::Endings1,
        label: "Endgame Catalog 2",
        url: "/training/endings1.ini",
    },
    EndgameSourceFile {
        id: EndgameSourceId::EndingsM,
        label: "Mate Endings",
        url: "/training/endingsM.ini",
    },
];

/// A FEN is kept only when chessops can set the position up as a real game.
pub fn is_playable_fen(fen: &str) -> bool {
    GamePosition::from_fen_variant(fen, Variant::Standard).is_ok()
}

/// Groups entries by their INI section, dropping unplayable positions.
pub fn group_endgame_sections(entries: Vec<IniEndingEntry>) -> Vec<EndgameSection> {
    let mut sections: Vec<EndgameSection> = Vec::new();
    let mut by_name: BTreeMap<String, usize> = BTreeMap::new();
    for entry in entries {
        if !is_playable_fen(&entry.fen) {
            continue;
        }
        if let Some(&index) = by_name.get(&entry.section) {
            sections[index].entries.push(entry);
        } else {
            let index = sections.len();
            by_name.insert(entry.section.clone(), index);
            sections.push(EndgameSection {
                name: entry.section.clone(),
                entries: vec![entry],
            });
        }
    }
    sections
}

/// Builds the library from already-read file contents; missing files are skipped.
pub fn endgame_library_from_texts(
    texts: &BTreeMap<String, String>,
) -> Vec<EndgameSource> {
    let mut sources = Vec::new();
    for file in ENDGAME_SOURCE_FILES {
        let Some(text) = texts.get(file.id.as_str()) else {
            continue;
        };
        let sections = group_endgame_sections(parse_endings_ini(text));
        if !sections.is_empty() {
            sources.push(EndgameSource {
                id: file.id,
                label: file.label.to_owned(),
                sections,
            });
        }
    }
    sources
}

pub fn endgame_library_from_source_texts(
    endings0: Option<&str>,
    endings1: Option<&str>,
    endings_m: Option<&str>,
) -> Vec<EndgameSource> {
    let mut texts = BTreeMap::new();
    if let Some(text) = endings0 {
        texts.insert("endings0".to_owned(), text.to_owned());
    }
    if let Some(text) = endings1 {
        texts.insert("endings1".to_owned(), text.to_owned());
    }
    if let Some(text) = endings_m {
        texts.insert("endingsM".to_owned(), text.to_owned());
    }
    endgame_library_from_texts(&texts)
}

/// Loads the three catalogs from a web `public/` directory (paths are
/// `/training/endings*.ini`); missing/unreadable files are skipped.
pub fn load_endgame_library_from_public(public_dir: &Path) -> Vec<EndgameSource> {
    let mut texts = BTreeMap::new();
    for file in ENDGAME_SOURCE_FILES {
        let path = public_dir.join(file.url.trim_start_matches('/'));
        if let Ok(text) = std::fs::read_to_string(path) {
            texts.insert(file.id.as_str().to_owned(), text);
        }
    }
    endgame_library_from_texts(&texts)
}

/// Caches the library once per session like `libraryCache` in
/// `src/utils/endgameLibrary.ts`.
#[derive(Default)]
pub struct EndgameLibraryCache {
    cache: Mutex<Option<(std::path::PathBuf, Arc<Vec<EndgameSource>>)>>,
}

impl EndgameLibraryCache {
    pub fn load(&self, public_dir: &Path) -> Arc<Vec<EndgameSource>> {
        let mut guard = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((cached_dir, sources)) = guard.as_ref()
            && cached_dir == public_dir
        {
            return Arc::clone(sources);
        }
        let loaded = Arc::new(load_endgame_library_from_public(public_dir));
        *guard = Some((public_dir.to_path_buf(), Arc::clone(&loaded)));
        loaded
    }

    pub fn clear(&self) {
        *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// Case-insensitive match on label, FEN or section name.
pub fn search_endgame_entries(
    sections: &[EndgameSection],
    query: &str,
) -> Vec<IniEndingEntry> {
    let entries: Vec<IniEndingEntry> = sections
        .iter()
        .flat_map(|section| section.entries.iter().cloned())
        .collect();
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return entries;
    }
    entries
        .into_iter()
        .filter(|entry| {
            entry.label.to_lowercase().contains(&needle)
                || entry.fen.to_lowercase().contains(&needle)
                || entry.section.to_lowercase().contains(&needle)
        })
        .collect()
}

pub fn entry_title(entry: &IniEndingEntry, index: usize) -> String {
    if !entry.label.is_empty() {
        entry.label.clone()
    } else {
        format!("{} \u{00b7} {}", entry.section, index + 1)
    }
}

/// Shape for the tablebase best-move arrow (`best_move.slice(0,2)` ->
/// `.slice(2,4)`) used by `EndgameTrainingModal.tsx`.
pub fn tablebase_shape(best_move: Option<&str>) -> Option<(&str, &str)> {
    let best = best_move?;
    if best.len() < 4 {
        return None;
    }
    Some((&best[0..2], &best[2..4]))
}

// ------------------------------------------------------------------ built-in catalog

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EndgameCategory {
    #[serde(rename = "Basic Mates")]
    BasicMates,
    #[serde(rename = "Pawn Endings")]
    PawnEndings,
    #[serde(rename = "Rook Endings")]
    RookEndings,
    #[serde(rename = "Minor Piece Endings")]
    MinorPieceEndings,
}

impl EndgameCategory {
    pub const fn label(self) -> &'static str {
        match self {
            EndgameCategory::BasicMates => "Basic Mates",
            EndgameCategory::PawnEndings => "Pawn Endings",
            EndgameCategory::RookEndings => "Rook Endings",
            EndgameCategory::MinorPieceEndings => "Minor Piece Endings",
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            EndgameCategory::BasicMates => "Endgame.Category.BasicMates",
            EndgameCategory::PawnEndings => "Endgame.Category.PawnEndings",
            EndgameCategory::RookEndings => "Endgame.Category.RookEndings",
            EndgameCategory::MinorPieceEndings => "Endgame.Category.MinorPieceEndings",
        }
    }

    pub const fn short_key(self) -> &'static str {
        match self {
            EndgameCategory::BasicMates => "Endgame.CategoryShort.BasicMates",
            EndgameCategory::PawnEndings => "Endgame.CategoryShort.PawnEndings",
            EndgameCategory::RookEndings => "Endgame.CategoryShort.RookEndings",
            EndgameCategory::MinorPieceEndings => "Endgame.CategoryShort.MinorPieceEndings",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndgameEntry {
    pub id: String,
    pub title: String,
    pub category: EndgameCategory,
    pub description: String,
    pub fen: String,
    pub goal: String,
}

impl EndgameEntry {
    pub fn title_key(&self) -> Option<&'static str> {
        endgame_title_key(&self.id)
    }

    pub fn description_key(&self) -> Option<&'static str> {
        endgame_description_key(&self.id)
    }

    pub fn goal_key(&self) -> Option<&'static str> {
        endgame_goal_key(&self.id)
    }
}

pub fn endgame_title_key(id: &str) -> Option<&'static str> {
    Some(match id {
        "kqk" => "Endgame.Kqk.Title",
        "krk" => "Endgame.Krk.Title",
        "kbbk" => "Endgame.Kbbk.Title",
        "kbnk" => "Endgame.Kbnk.Title",
        "kpk-opposition" => "Endgame.KpkOpposition.Title",
        "pawn-square" => "Endgame.PawnSquare.Title",
        "lucena" => "Endgame.Lucena.Title",
        "philidor" => "Endgame.Philidor.Title",
        "rook-vs-pawn" => "Endgame.RookVsPawn.Title",
        "bishop-vs-rook" => "Endgame.BishopVsRook.Title",
        "knight-vs-pawn" => "Endgame.KnightVsPawn.Title",
        "queen-vs-pawn-7th" => "Endgame.QueenVsPawn7th.Title",
        _ => return None,
    })
}

pub fn endgame_description_key(id: &str) -> Option<&'static str> {
    Some(match id {
        "kqk" => "Endgame.Kqk.Description",
        "krk" => "Endgame.Krk.Description",
        "kbbk" => "Endgame.Kbbk.Description",
        "kbnk" => "Endgame.Kbnk.Description",
        "kpk-opposition" => "Endgame.KpkOpposition.Description",
        "pawn-square" => "Endgame.PawnSquare.Description",
        "lucena" => "Endgame.Lucena.Description",
        "philidor" => "Endgame.Philidor.Description",
        "rook-vs-pawn" => "Endgame.RookVsPawn.Description",
        "bishop-vs-rook" => "Endgame.BishopVsRook.Description",
        "knight-vs-pawn" => "Endgame.KnightVsPawn.Description",
        "queen-vs-pawn-7th" => "Endgame.QueenVsPawn7th.Description",
        _ => return None,
    })
}

pub fn endgame_goal_key(id: &str) -> Option<&'static str> {
    Some(match id {
        "kqk" => "Endgame.Kqk.Goal",
        "krk" => "Endgame.Krk.Goal",
        "kbbk" => "Endgame.Kbbk.Goal",
        "kbnk" => "Endgame.Kbnk.Goal",
        "kpk-opposition" => "Endgame.KpkOpposition.Goal",
        "pawn-square" => "Endgame.PawnSquare.Goal",
        "lucena" => "Endgame.Lucena.Goal",
        "philidor" => "Endgame.Philidor.Goal",
        "rook-vs-pawn" => "Endgame.RookVsPawn.Goal",
        "bishop-vs-rook" => "Endgame.BishopVsRook.Goal",
        "knight-vs-pawn" => "Endgame.KnightVsPawn.Goal",
        "queen-vs-pawn-7th" => "Endgame.QueenVsPawn7th.Goal",
        _ => return None,
    })
}

pub fn endgame_catalog() -> &'static [EndgameEntry] {
    static CATALOG: std::sync::OnceLock<Vec<EndgameEntry>> = std::sync::OnceLock::new();
    CATALOG.get_or_init(|| {
        vec![
            EndgameEntry {
                id: "kqk".to_owned(),
                title: "Queen vs King (KQK)".to_owned(),
                category: EndgameCategory::BasicMates,
                description: "Restrict the lone king to the edge using the queen and bring your king close to deliver checkmate.".to_owned(),
                fen: "4k3/8/8/8/8/8/3Q4/4K3 w - - 0 1".to_owned(),
                goal: "Checkmate as White (or hold as Black)".to_owned(),
            },
            EndgameEntry {
                id: "krk".to_owned(),
                title: "Rook vs King (KRK)".to_owned(),
                category: EndgameCategory::BasicMates,
                description: "Use opposition and the rook box method to push the defending king to the rim.".to_owned(),
                fen: "4k3/8/8/8/8/8/3R4/4K3 w - - 0 1".to_owned(),
                goal: "Checkmate with rook and king".to_owned(),
            },
            EndgameEntry {
                id: "kbbk".to_owned(),
                title: "Two Bishops vs King (KBBK)".to_owned(),
                category: EndgameCategory::BasicMates,
                description: "Coordinate the bishop pair diagonally to drive the king into a corner.".to_owned(),
                fen: "4k3/8/8/8/8/8/2BB4/4K3 w - - 0 1".to_owned(),
                goal: "Checkmate using both bishops".to_owned(),
            },
            EndgameEntry {
                id: "kbnk".to_owned(),
                title: "Bishop & Knight vs King (KBNK)".to_owned(),
                category: EndgameCategory::BasicMates,
                description: "Force the defending king into the corner controlled by your bishop.".to_owned(),
                fen: "4k3/8/8/8/8/8/3BN3/4K3 w - - 0 1".to_owned(),
                goal: "Checkmate in the light-square corner".to_owned(),
            },
            EndgameEntry {
                id: "kpk-opposition".to_owned(),
                title: "King & Pawn Opposition".to_owned(),
                category: EndgameCategory::PawnEndings,
                description: "Take key squares in front of your passed pawn before pushing.".to_owned(),
                fen: "4k3/8/8/4P3/4K3/8/8/8 w - - 0 1".to_owned(),
                goal: "Promote the pawn and win".to_owned(),
            },
            EndgameEntry {
                id: "pawn-square".to_owned(),
                title: "Rule of the Square".to_owned(),
                category: EndgameCategory::PawnEndings,
                description: "Evaluate whether the defending king can catch the advancing passed pawn.".to_owned(),
                fen: "8/8/8/P7/8/5k2/8/4K3 w - - 0 1".to_owned(),
                goal: "Race to promote the a-pawn".to_owned(),
            },
            EndgameEntry {
                id: "lucena".to_owned(),
                title: "Lucena Position (Bridge)".to_owned(),
                category: EndgameCategory::RookEndings,
                description: "Build a bridge with your rook on the 4th rank to shelter the king from checks.".to_owned(),
                fen: "1K6/1P1k4/8/8/8/8/r7/4R3 w - - 0 1".to_owned(),
                goal: "Win by building the bridge".to_owned(),
            },
            EndgameEntry {
                id: "philidor".to_owned(),
                title: "Philidor Defense".to_owned(),
                category: EndgameCategory::RookEndings,
                description: "Hold the 3rd/6th rank with the rook until the pawn advances, then check from behind.".to_owned(),
                fen: "8/8/4k3/4P3/4K3/8/2r5/5R2 b - - 0 1".to_owned(),
                goal: "Hold the draw as Black".to_owned(),
            },
            EndgameEntry {
                id: "rook-vs-pawn".to_owned(),
                title: "Rook vs Passed Pawn".to_owned(),
                category: EndgameCategory::RookEndings,
                description: "Stop the advanced pawn using active rook checks and king approach.".to_owned(),
                fen: "8/8/8/8/2p5/2k5/8/R3K3 w - - 0 1".to_owned(),
                goal: "Stop and win the pawn".to_owned(),
            },
            EndgameEntry {
                id: "bishop-vs-rook".to_owned(),
                title: "Bishop vs Rook (Defense)".to_owned(),
                category: EndgameCategory::MinorPieceEndings,
                description: "Keep your king in the safe corner opposite the bishop's color to hold the draw.".to_owned(),
                fen: "7k/8/5KB1/8/8/8/8/6r1 b - - 0 1".to_owned(),
                goal: "Press with the rook or defend with the bishop".to_owned(),
            },
            EndgameEntry {
                id: "knight-vs-pawn".to_owned(),
                title: "Knight vs Passed Pawn".to_owned(),
                category: EndgameCategory::MinorPieceEndings,
                description: "Blockade the pawn and keep the king from forcing the knight away.".to_owned(),
                fen: "8/8/8/4k3/4p3/8/4N3/4K3 w - - 0 1".to_owned(),
                goal: "Blockade the e-pawn".to_owned(),
            },
            EndgameEntry {
                id: "queen-vs-pawn-7th".to_owned(),
                title: "Queen vs 7th-Rank Pawn".to_owned(),
                category: EndgameCategory::PawnEndings,
                description: "Force the king in front of the pawn with checks to gain time to bring your own king.".to_owned(),
                fen: "8/8/8/5Q2/8/2K5/4p3/3k4 w - - 0 1".to_owned(),
                goal: "Win the pawn and checkmate".to_owned(),
            },
        ]
    }).as_slice()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_sections_and_filters_bad_fens() {
        let fixture = [
            "[BP]",
            "4B3/8/8/K7/P1k5/8/8/8 w",
            "not-a-fen",
            "[M3]",
            "2r3k1/1Q3p1p/p5P1/8/Pp4q1/3P1pP1/1PP1nP2/2R2K2 b - - 1 38|Blackpool; 1988|g4h3 f1e1 h3h1",
            "[BP]",
            "8/8/8/8/8/8/8/K6k w",
        ]
        .join("\n");
        let sources = endgame_library_from_source_texts(Some(fixture.as_str()), None, None);
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].id, EndgameSourceId::Endings0);
        let names: Vec<&str> = sources[0].sections.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, vec!["BP", "M3"]);
        assert_eq!(sources[0].sections[0].entries.len(), 2);
        assert_eq!(sources[0].sections[1].entries[0].label, "Blackpool; 1988");
        assert_eq!(
            sources[0].sections[1].entries[0].moves,
            vec!["g4h3".to_owned(), "f1e1".to_owned(), "h3h1".to_owned()]
        );

        let sections = group_endgame_sections(parse_endings_ini(&fixture));
        let entries: Vec<&IniEndingEntry> = sections
            .iter()
            .flat_map(|section| section.entries.iter())
            .collect();
        assert_eq!(entries.len(), 3);
        for entry in entries {
            assert!(is_playable_fen(&entry.fen), "{}", entry.fen);
        }
        assert!(!is_playable_fen("not-a-fen"));
        assert!(is_playable_fen("8/8/8/8/8/8/8/K6k w - - 0 1"));

        assert_eq!(search_endgame_entries(&sections, "").len(), 3);
        assert_eq!(search_endgame_entries(&sections, "blackpool").len(), 1);
        assert_eq!(search_endgame_entries(&sections, "m3").len(), 1);
        assert_eq!(search_endgame_entries(&sections, "4b3").len(), 1);
        assert!(search_endgame_entries(&sections, "nothing here").is_empty());
        assert_eq!(
            entry_title(&sections[1].entries[0], 0),
            "Blackpool; 1988"
        );
        assert_eq!(entry_title(&sections[0].entries[0], 0), "BP \u{00b7} 1");
        assert_eq!(tablebase_shape(Some("e2e4")), Some(("e2", "e4")));
        assert_eq!(tablebase_shape(Some("e2")), None);
    }

    #[test]
    fn shipped_catalog_and_source_files_are_available() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let public = root.join("public");
        if public.is_dir() {
            let sources = load_endgame_library_from_public(&public);
            assert_eq!(sources.len(), 3);
            let endings0 = sources
                .iter()
                .find(|source| source.id == EndgameSourceId::Endings0)
                .unwrap();
            assert!(endings0.sections.len() > 1);
            let count: usize = endings0
                .sections
                .iter()
                .map(|section| section.entries.len())
                .sum();
            assert!(count > 100);
            for section in &endings0.sections {
                for entry in &section.entries {
                    assert!(is_playable_fen(&entry.fen), "{}", entry.fen);
                }
            }
            let cache = EndgameLibraryCache::default();
            let first = cache.load(&public);
            let second = cache.load(&public);
            assert!(Arc::ptr_eq(&first, &second));
        }
    }

    #[test]
    fn catalog_has_all_entries_translation_keys_and_valid_fens() {
        let catalog = endgame_catalog();
        assert_eq!(catalog.len(), 12);
        for entry in catalog {
            assert!(entry.title_key().is_some());
            assert!(entry.description_key().is_some());
            assert!(entry.goal_key().is_some());
            assert!(is_playable_fen(&entry.fen), "{}", entry.fen);
            assert!(!entry.category.key().is_empty());
            assert!(!entry.category.short_key().is_empty());
        }
        assert_eq!(endgame_title_key("kqk"), Some("Endgame.Kqk.Title"));
        assert_eq!(
            EndgameCategory::BasicMates.label(),
            "Basic Mates"
        );
    }

    #[test]
    fn missing_texts_are_skipped() {
        let texts = BTreeMap::new();
        assert!(endgame_library_from_texts(&texts).is_empty());
        let mut texts = BTreeMap::new();
        texts.insert("endingsM".to_owned(), "[M1]\n7k/5Q2/6K1/8/8/8/8/8 b - - 0 1|label|".to_owned());
        let sources = endgame_library_from_texts(&texts);
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].id, EndgameSourceId::EndingsM);
        assert_eq!(sources[0].label, "Mate Endings");
    }
}
