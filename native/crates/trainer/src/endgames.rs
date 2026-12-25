//! Endgame library grouping and search helpers ported from v0.3.3
//! `src/utils/endgameLibrary.ts`.

use std::collections::BTreeMap;

use chess_core::GamePosition;
use serde::{Deserialize, Serialize};

use crate::formats::{IniEndingEntry, parse_endings_ini};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EndgameSourceId {
    Endings0,
    Endings1,
    EndingsM,
}

impl EndgameSourceId {
    pub const ALL: [Self; 3] = [Self::Endings0, Self::Endings1, Self::EndingsM];

    pub const fn file_name(self) -> &'static str {
        match self {
            Self::Endings0 => "endings0.ini",
            Self::Endings1 => "endings1.ini",
            Self::EndingsM => "endingsM.ini",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndgameSection {
    pub name: String,
    pub entries: Vec<IniEndingEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndgameSource {
    pub id: EndgameSourceId,
    pub label: String,
    pub sections: Vec<EndgameSection>,
}

/// Checks whether a FEN parses as a legal standard chess position.
pub fn is_playable_fen(fen: &str) -> bool {
    GamePosition::from_fen(fen).is_ok()
}

/// Groups flat INI ending entries by their section name while keeping order.
pub fn group_endgame_sections(entries: Vec<IniEndingEntry>) -> Vec<EndgameSection> {
    let mut order = Vec::new();
    let mut map: BTreeMap<String, Vec<IniEndingEntry>> = BTreeMap::new();
    for entry in entries {
        if !map.contains_key(&entry.section) {
            order.push(entry.section.clone());
        }
        map.entry(entry.section.clone()).or_default().push(entry);
    }
    order
        .into_iter()
        .filter_map(|name| {
            let entries = map.remove(&name)?;
            Some(EndgameSection { name, entries })
        })
        .collect()
}

/// Parses one or more raw INI texts into structured [`EndgameSource`] values.
pub fn endgame_library_from_texts(sources: &[(EndgameSourceId, &str, &str)]) -> Vec<EndgameSource> {
    sources
        .iter()
        .map(|(id, label, raw)| {
            let entries = parse_endings_ini(raw);
            EndgameSource {
                id: *id,
                label: (*label).to_owned(),
                sections: group_endgame_sections(entries),
            }
        })
        .collect()
}

/// Case-insensitive search across endgame entry section/label/FEN fields.
pub fn search_endgame_entries<'a>(
    sources: &'a [EndgameSource],
    query: &str,
) -> Vec<&'a IniEndingEntry> {
    let needle = query.trim().to_lowercase();
    let mut matches = Vec::new();
    for source in sources {
        for section in &source.sections {
            for entry in &section.entries {
                if needle.is_empty()
                    || entry.section.to_lowercase().contains(&needle)
                    || entry.label.to_lowercase().contains(&needle)
                    || entry.fen.to_lowercase().contains(&needle)
                {
                    matches.push(entry);
                }
            }
        }
    }
    matches
}
