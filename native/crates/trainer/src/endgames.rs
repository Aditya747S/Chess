//! Bundled endgame catalog data and Lucas `endings*.ini` library grouping/search.

use std::collections::BTreeMap;

use chess_core::GamePosition;
use serde::{Deserialize, Serialize};

use crate::formats::{IniEndingEntry, parse_endings_ini};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EndgameCategory {
    BasicMates,
    PawnEndings,
    RookEndings,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndgameEntry {
    pub id: &'static str,
    pub title: &'static str,
    pub category: EndgameCategory,
    pub description: &'static str,
    pub fen: &'static str,
    pub goal: &'static str,
}

pub const ENDGAME_CATALOG: [EndgameEntry; 12] = [
    EndgameEntry {
        id: "kqk",
        title: "Queen vs King (KQK)",
        category: EndgameCategory::BasicMates,
        description: "Restrict the lone king to the edge using the queen and bring your king close to deliver checkmate.",
        fen: "4k3/8/8/8/8/8/3Q4/4K3 w - - 0 1",
        goal: "Checkmate as White (or hold as Black)",
    },
    EndgameEntry {
        id: "krk",
        title: "Rook vs King (KRK)",
        category: EndgameCategory::BasicMates,
        description: "Use opposition and the rook box method to push the defending king to the rim.",
        fen: "4k3/8/8/8/8/8/3R4/4K3 w - - 0 1",
        goal: "Checkmate with rook and king",
    },
    EndgameEntry {
        id: "kbbk",
        title: "Two Bishops vs King (KBBK)",
        category: EndgameCategory::BasicMates,
        description: "Coordinate the bishop pair diagonally to drive the king into a corner.",
        fen: "4k3/8/8/8/8/8/2BB4/4K3 w - - 0 1",
        goal: "Checkmate using both bishops",
    },
    EndgameEntry {
        id: "kbnk",
        title: "Bishop & Knight vs King (KBNK)",
        category: EndgameCategory::BasicMates,
        description: "Force the defending king into the corner controlled by your bishop.",
        fen: "4k3/8/8/8/8/8/3BN3/4K3 w - - 0 1",
        goal: "Checkmate in the light-square corner",
    },
    EndgameEntry {
        id: "kpk-opposition",
        title: "King & Pawn Opposition",
        category: EndgameCategory::PawnEndings,
        description: "Take key squares in front of your passed pawn before pushing.",
        fen: "4k3/8/8/4P3/4K3/8/8/8 w - - 0 1",
        goal: "Promote the pawn and win",
    },
    EndgameEntry {
        id: "pawn-square",
        title: "Rule of the Square",
        category: EndgameCategory::PawnEndings,
        description: "Evaluate whether the defending king can catch the advancing passed pawn.",
        fen: "8/8/8/P7/8/5k2/8/4K3 w - - 0 1",
        goal: "Race to promote the a-pawn",
    },
    EndgameEntry {
        id: "lucena",
        title: "Lucena Position (Bridge)",
        category: EndgameCategory::RookEndings,
        description: "Build a bridge with your rook on the 4th rank to shelter the king from checks.",
        fen: "1K6/1P1k4/8/8/8/8/r7/4R3 w - - 0 1",
        goal: "Win by building the bridge",
    },
    EndgameEntry {
        id: "philidor",
        title: "Philidor Defense",
        category: EndgameCategory::RookEndings,
        description: "Hold the 3rd/6th rank with the rook until the pawn advances, then check from behind.",
        fen: "8/8/4k3/4P3/4K3/8/2r5/5R2 b - - 0 1",
        goal: "Hold the draw as Black",
    },
    EndgameEntry {
        id: "rook-vs-pawn",
        title: "Rook vs Passed Pawn",
        category: EndgameCategory::RookEndings,
        description: "Stop the advanced pawn using active rook checks and king approach.",
        fen: "8/8/8/8/2p5/2k5/8/R3K3 w - - 0 1",
        goal: "Stop and win the pawn",
    },
    EndgameEntry {
        id: "bishop-vs-rook",
        title: "Bishop vs Rook (Defense)",
        category: EndgameCategory::MinorPieceEndings,
        description: "Keep your king in the safe corner opposite the bishop's color to hold the draw.",
        fen: "7k/8/5KB1/8/8/8/8/6r1 b - - 0 1",
        goal: "Press with the rook or defend with the bishop",
    },
    EndgameEntry {
        id: "knight-vs-pawn",
        title: "Knight vs Passed Pawn",
        category: EndgameCategory::MinorPieceEndings,
        description: "Blockade the pawn and keep the king from forcing the knight away.",
        fen: "8/8/8/4k3/4p3/8/4N3/4K3 w - - 0 1",
        goal: "Blockade the e-pawn",
    },
    EndgameEntry {
        id: "queen-vs-pawn-7th",
        title: "Queen vs 7th-Rank Pawn",
        category: EndgameCategory::PawnEndings,
        description: "Force the king in front of the pawn with checks to gain time to bring your own king.",
        fen: "8/8/8/5Q2/8/2K5/4p3/3k4 w - - 0 1",
        goal: "Win the pawn and checkmate",
    },
];

pub const ENDGAME_TITLE_KEYS: [(&str, &str); 12] = [
    ("kqk", "Endgame.Kqk.Title"),
    ("krk", "Endgame.Krk.Title"),
    ("kbbk", "Endgame.Kbbk.Title"),
    ("kbnk", "Endgame.Kbnk.Title"),
    ("kpk-opposition", "Endgame.KpkOpposition.Title"),
    ("pawn-square", "Endgame.PawnSquare.Title"),
    ("lucena", "Endgame.Lucena.Title"),
    ("philidor", "Endgame.Philidor.Title"),
    ("rook-vs-pawn", "Endgame.RookVsPawn.Title"),
    ("bishop-vs-rook", "Endgame.BishopVsRook.Title"),
    ("knight-vs-pawn", "Endgame.KnightVsPawn.Title"),
    ("queen-vs-pawn-7th", "Endgame.QueenVsPawn7th.Title"),
];

pub const ENDGAME_DESCRIPTION_KEYS: [(&str, &str); 12] = [
    ("kqk", "Endgame.Kqk.Description"),
    ("krk", "Endgame.Krk.Description"),
    ("kbbk", "Endgame.Kbbk.Description"),
    ("kbnk", "Endgame.Kbnk.Description"),
    ("kpk-opposition", "Endgame.KpkOpposition.Description"),
    ("pawn-square", "Endgame.PawnSquare.Description"),
    ("lucena", "Endgame.Lucena.Description"),
    ("philidor", "Endgame.Philidor.Description"),
    ("rook-vs-pawn", "Endgame.RookVsPawn.Description"),
    ("bishop-vs-rook", "Endgame.BishopVsRook.Description"),
    ("knight-vs-pawn", "Endgame.KnightVsPawn.Description"),
    ("queen-vs-pawn-7th", "Endgame.QueenVsPawn7th.Description"),
];

pub const ENDGAME_GOAL_KEYS: [(&str, &str); 12] = [
    ("kqk", "Endgame.Kqk.Goal"),
    ("krk", "Endgame.Krk.Goal"),
    ("kbbk", "Endgame.Kbbk.Goal"),
    ("kbnk", "Endgame.Kbnk.Goal"),
    ("kpk-opposition", "Endgame.KpkOpposition.Goal"),
    ("pawn-square", "Endgame.PawnSquare.Goal"),
    ("lucena", "Endgame.Lucena.Goal"),
    ("philidor", "Endgame.Philidor.Goal"),
    ("rook-vs-pawn", "Endgame.RookVsPawn.Goal"),
    ("bishop-vs-rook", "Endgame.BishopVsRook.Goal"),
    ("knight-vs-pawn", "Endgame.KnightVsPawn.Goal"),
    ("queen-vs-pawn-7th", "Endgame.QueenVsPawn7th.Goal"),
];

pub fn endgame_title_key(id: &str) -> Option<&'static str> {
    ENDGAME_TITLE_KEYS
        .iter()
        .find(|(key, _)| *key == id)
        .map(|(_, value)| *value)
}

pub fn endgame_description_key(id: &str) -> Option<&'static str> {
    ENDGAME_DESCRIPTION_KEYS
        .iter()
        .find(|(key, _)| *key == id)
        .map(|(_, value)| *value)
}

pub fn endgame_goal_key(id: &str) -> Option<&'static str> {
    ENDGAME_GOAL_KEYS
        .iter()
        .find(|(key, _)| *key == id)
        .map(|(_, value)| *value)
}

pub fn endgame_entry(id: &str) -> Option<&'static EndgameEntry> {
    ENDGAME_CATALOG.iter().find(|entry| entry.id == id)
}

// ------------------------------------------------------------------ library

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EndgameSourceId {
    Endings0,
    Endings1,
    EndingsM,
}

impl EndgameSourceId {
    pub const ALL: [Self; 3] = [Self::Endings0, Self::Endings1, Self::EndingsM];

    pub const fn id(self) -> &'static str {
        match self {
            EndgameSourceId::Endings0 => "endings0",
            EndgameSourceId::Endings1 => "endings1",
            EndgameSourceId::EndingsM => "endingsM",
        }
    }

    pub const fn file_name(self) -> &'static str {
        match self {
            EndgameSourceId::Endings0 => "endings0.ini",
            EndgameSourceId::Endings1 => "endings1.ini",
            EndgameSourceId::EndingsM => "endingsM.ini",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndgameSourceFile {
    pub id: EndgameSourceId,
    pub label: &'static str,
    pub url: &'static str,
}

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

pub fn endgame_entry_title(entry: &IniEndingEntry, index: usize) -> String {
    if entry.label.is_empty() {
        format!("Position {}", index + 1)
    } else {
        entry.label.clone()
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

pub type EndgameTexts = BTreeMap<EndgameSourceId, String>;

pub fn is_playable_fen(fen: &str) -> bool {
    GamePosition::from_fen(fen).is_ok()
}

/// Groups entries by section, preserving first-seen order and dropping
/// unplayable positions.
pub fn group_endgame_sections(entries: Vec<IniEndingEntry>) -> Vec<EndgameSection> {
    let mut sections: Vec<EndgameSection> = Vec::new();
    let mut by_name: BTreeMap<String, usize> = BTreeMap::new();
    for entry in entries {
        if !is_playable_fen(&entry.fen) {
            continue;
        }
        let name = entry.section.clone();
        if let Some(index) = by_name.get(&name).copied() {
            sections[index].entries.push(entry);
        } else {
            let index = sections.len();
            by_name.insert(name.clone(), index);
            sections.push(EndgameSection {
                name,
                entries: vec![entry],
            });
        }
    }
    sections
}

pub fn endgame_library_from_texts(texts: &EndgameTexts) -> Vec<EndgameSource> {
    let mut sources = Vec::new();
    for file in ENDGAME_SOURCE_FILES {
        let Some(text) = texts.get(&file.id) else {
            continue;
        };
        let sections = group_endgame_sections(parse_endings_ini(text));
        if sections.is_empty() {
            continue;
        }
        sources.push(EndgameSource {
            id: file.id,
            label: file.label.to_owned(),
            sections,
        });
    }
    sources
}

/// Pure loader matching `loadEndgameLibrary` with a host text reader.
pub fn load_endgame_library_with(
    mut read_text: impl FnMut(&str) -> Option<String>,
) -> Vec<EndgameSource> {
    let mut texts = EndgameTexts::new();
    for file in ENDGAME_SOURCE_FILES {
        if let Some(text) = read_text(file.url) {
            texts.insert(file.id, text);
        }
    }
    endgame_library_from_texts(&texts)
}

pub fn search_endgame_entries<'a>(
    sections: &'a [EndgameSection],
    query: &str,
) -> Vec<&'a IniEndingEntry> {
    let needle = query.trim().to_lowercase();
    let mut out = Vec::new();
    for section in sections {
        let section_matches = !needle.is_empty() && section.name.to_lowercase().contains(&needle);
        for entry in &section.entries {
            if needle.is_empty()
                || section_matches
                || entry.label.to_lowercase().contains(&needle)
                || entry.fen.to_lowercase().contains(&needle)
            {
                out.push(entry);
            }
        }
    }
    out
}

pub fn search_source<'a>(
    source: &'a EndgameSource,
    query: &str,
) -> Vec<&'a IniEndingEntry> {
    search_endgame_entries(&source.sections, query)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_playable_and_complete() {
        assert_eq!(ENDGAME_CATALOG.len(), 12);
        for entry in &ENDGAME_CATALOG {
            assert!(GamePosition::from_fen(entry.fen).is_ok(), "invalid FEN in {}", entry.id);
            assert!(endgame_title_key(entry.id).is_some());
            assert!(endgame_description_key(entry.id).is_some());
            assert!(endgame_goal_key(entry.id).is_some());
        }
        assert_eq!(endgame_entry("lucena").unwrap().category, EndgameCategory::RookEndings);
        assert_eq!(EndgameCategory::BasicMates.label(), "Basic Mates");
        assert_eq!(EndgameCategory::RookEndings.key(), "Endgame.Category.RookEndings");
    }

    #[test]
    fn library_groups_merges_repeats_and_searches() {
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
        let mut texts = EndgameTexts::new();
        texts.insert(EndgameSourceId::Endings0, fixture.clone());
        let sources = endgame_library_from_texts(&texts);
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].id, EndgameSourceId::Endings0);
        assert_eq!(sources[0].sections[0].name, "BP");
        assert_eq!(sources[0].sections[0].entries.len(), 2);
        assert_eq!(sources[0].sections[1].name, "M3");
        assert_eq!(sources[0].sections[1].entries[0].moves, vec!["g4h3", "f1e1", "h3h1"]);
        let sections = &sources[0].sections;
        assert_eq!(search_endgame_entries(sections, "").len(), 3);
        assert_eq!(search_endgame_entries(sections, "blackpool").len(), 1);
        assert_eq!(search_endgame_entries(sections, "m3").len(), 1);
        assert_eq!(search_endgame_entries(sections, "4b3").len(), 1);
        assert_eq!(search_endgame_entries(sections, "nothing").len(), 0);
        assert!(!is_playable_fen("not-a-fen"));
        assert!(is_playable_fen("8/8/8/8/8/8/8/K6k w - - 0 1"));
        let sources = load_endgame_library_with(|url| {
            (url == "/training/endings0.ini").then(|| fixture.clone())
        });
        assert_eq!(sources.len(), 1);
        assert_eq!(endgame_entry_title(&sources[0].sections[0].entries[0], 0), "Position 1");
    }
}
