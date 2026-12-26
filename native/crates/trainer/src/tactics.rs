//! Bundled tactics collections (`.fns`, `tactic0.bm`), generated library
//! manifest, even sampling for huge files and the tactic-drill solver state.

use chess_core::{Color, GamePosition};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::formats::{FnsEntry, parse_fns};
use crate::lines::{play_uci, solution_to_uci, uci_line_to_san};

pub const GM_MATE_TACTICS_ROOT: &str = "/training/library/Trainings/Checkmates in GM games";
pub const UWE_TACTICS_ROOT: &str = "/training/library/Tactics/Tactics by Uwe Auerswald";
pub const LIBRARY_TACTICS_URL: &str = "/training/library-tactics.json";
pub const LIBRARY_DATA_ROOT: &str = "/training/library";
pub const LIBRARY_SAMPLE_LIMIT: usize = 300;
pub const TACTIC0_DEFAULT_SAMPLE: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TacticsFamily {
    Mate,
    Theme,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TacticsFormat {
    Fns,
    Tactic0,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TacticsCollection {
    pub id: String,
    pub label: String,
    pub family: TacticsFamily,
    pub files: Vec<String>,
    #[serde(default)]
    pub mate_in: Option<u32>,
    #[serde(default)]
    pub root: Option<String>,
    #[serde(default)]
    pub sample: Option<usize>,
    #[serde(default)]
    pub format: Option<TacticsFormat>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TacticPuzzle {
    pub id: String,
    pub collection_id: String,
    pub fen: String,
    pub label: String,
    pub solution: Vec<String>,
    #[serde(default)]
    pub mate_in: Option<u32>,
}

fn files(prefix: &str, count: usize) -> Vec<String> {
    (0..count).map(|i| format!("{prefix}_{i}.fns")).collect()
}

/// The bundled mate and Uwe Auerswald tactic collections.
pub fn tactics_collections() -> Vec<TacticsCollection> {
    let mut collections = Vec::new();
    for mate_in in 1..=9u32 {
        collections.push(TacticsCollection {
            id: format!("mate-{mate_in}"),
            label: format!("Mate in {mate_in}"),
            family: TacticsFamily::Mate,
            files: vec![format!("Mate in {mate_in}.fns")],
            mate_in: Some(mate_in),
            root: Some(GM_MATE_TACTICS_ROOT.to_owned()),
            sample: None,
            format: None,
        });
    }
    let themes = [
        ("pin", "Pin", files("Pin", 5)),
        ("decoy", "Decoy", files("Decoy", 5)),
        ("deflection", "Deflection", files("Deflection", 5)),
        ("interference", "Interference", files("Interference", 4)),
        ("removal", "Removal", files("Removal", 5)),
        (
            "removal-of-defence",
            "Removal of defence",
            files("Removal of defence", 5),
        ),
        (
            "drawing",
            "Drawing combinations",
            files("Drawing Combinations", 5),
        ),
        (
            "promotion",
            "Pawn promotion",
            files("Pawn promotion", 5),
        ),
        ("mixed", "Different themes", files("Different themes", 5)),
    ];
    for (id, label, files) in themes {
        collections.push(TacticsCollection {
            id: id.to_owned(),
            label: label.to_owned(),
            family: TacticsFamily::Theme,
            files,
            mate_in: None,
            root: Some(UWE_TACTICS_ROOT.to_owned()),
            sample: None,
            format: None,
        });
    }
    collections
}

pub fn collection_by_id(id: &str) -> Option<TacticsCollection> {
    tactics_collections()
        .into_iter()
        .find(|collection| collection.id == id)
}

pub fn tactic0_collection() -> TacticsCollection {
    TacticsCollection {
        id: "library:tactic0".to_owned(),
        label: "Washing Machine tactics".to_owned(),
        family: TacticsFamily::Theme,
        files: vec!["IntFiles/tactic0.bm".to_owned()],
        mate_in: None,
        root: Some(LIBRARY_DATA_ROOT.to_owned()),
        sample: Some(TACTIC0_DEFAULT_SAMPLE),
        format: Some(TacticsFormat::Tactic0),
    }
}



#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionOption {
    pub value: String,
    pub label: String,
}

pub fn collection_options(collections: &[TacticsCollection]) -> Vec<CollectionOption> {
    collections
        .iter()
        .map(|collection| CollectionOption {
            value: collection.id.clone(),
            label: if collection.mate_in.is_some() {
                collection.label.clone()
            } else if collection.files.len() > 1 {
                format!("{} ({} files)", collection.label, collection.files.len())
            } else {
                collection.label.clone()
            },
        })
        .collect()
}

fn encode_component(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        let unreserved = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')');
        if unreserved {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn collection_file_url(collection: &TacticsCollection, file: &str) -> String {
    let root = collection.root.as_deref().unwrap_or(LIBRARY_DATA_ROOT);
    let encoded = file
        .split('/')
        .map(encode_component)
        .collect::<Vec<_>>()
        .join("/");
    format!("{root}/{encoded}")
}

/// Loads one collection using the host's text reader; mirrors the async
/// `loadTacticsCollection` error behaviour (any missing file yields empty).
pub fn load_tactics_collection_with(
    collection: &TacticsCollection,
    mut read_text: impl FnMut(&str) -> Option<String>,
) -> Vec<TacticPuzzle> {
    let mut texts = Vec::with_capacity(collection.files.len());
    for file in &collection.files {
        let url = collection_file_url(collection, file);
        let Some(text) = read_text(&url) else {
            return Vec::new();
        };
        texts.push(text);
    }
    load_tactics_collection_from_texts(collection, &texts)
}

/// Synchronous form of `loadTacticsCollection` for already-read files.
pub fn load_tactics_collection_from_texts(
    collection: &TacticsCollection,
    texts: &[String],
) -> Vec<TacticPuzzle> {
    let mut puzzles = Vec::new();
    for (file_index, text) in texts.iter().enumerate() {
        let prepared: String = match collection.sample {
            Some(limit) => sample_fns_text(text, limit),
            None => text.clone(),
        };
        if collection.format == Some(TacticsFormat::Tactic0) {
            puzzles.extend(tactic0_puzzles_from_text(&prepared, collection));
        } else {
            puzzles.extend(tactic_puzzles_from_text(
                &prepared,
                collection,
                &format!("{file_index}:"),
            ));
        }
    }
    puzzles
}

fn br_tag_len(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes.len() < 4 || bytes[0] != b'<' {
        return None;
    }
    if !bytes[1].eq_ignore_ascii_case(&b'b') || !bytes[2].eq_ignore_ascii_case(&b'r') {
        return None;
    }
    let mut i = 3;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b'/' {
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b'>' {
        Some(i + 1)
    } else {
        None
    }
}

/// Strips `<br>` markup/tags and converts `&nbsp;` for display.
pub fn plain_label(label: &str) -> String {
    let mut out = String::new();
    let mut rest = label;
    while let Some(pos) = rest.find('<') {
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        if let Some(len) = br_tag_len(after) {
            out.push_str(" · ");
            rest = &after[len..];
        } else if let Some(end) = after[1..].find('>') {
            if end == 0 {
                out.push('<');
                rest = &after[1..];
            } else {
                rest = &after[end + 2..];
            }
        } else {
            out.push_str(after);
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out.replace("&nbsp;", " ").trim().to_owned()
}

pub fn tactic_puzzles_from_text(
    text: &str,
    collection: &TacticsCollection,
    source: &str,
) -> Vec<TacticPuzzle> {
    let mut puzzles = Vec::new();
    for (index, entry) in parse_fns(text).into_iter().enumerate() {
        let solution = solution_to_uci(&entry.fen, &entry.solution);
        if solution.is_empty() {
            continue;
        }
        let label = plain_label(&entry.label);
        puzzles.push(TacticPuzzle {
            id: format!("{}:{}{}", collection.id, source, index),
            collection_id: collection.id.clone(),
            fen: entry.fen,
            label: if label.is_empty() {
                format!("Position {}", index + 1)
            } else {
                label
            },
            solution,
            mate_in: collection.mate_in,
        });
    }
    puzzles
}

/// `tactic0.bm`: `FEN|key move|SAN continuation|game tags|difficulty`.
pub fn tactic0_puzzles_from_text(
    text: &str,
    collection: &TacticsCollection,
) -> Vec<TacticPuzzle> {
    let mut puzzles = Vec::new();
    for (index, raw) in text.split('\n').enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let mut fields = line.split('|');
        let fen = fields.next().unwrap_or("").trim();
        let key_move = fields.next().unwrap_or("").trim();
        let pgn = fields.next().unwrap_or("");
        let _tags = fields.next();
        let difficulty = fields.next().unwrap_or("").trim();
        if fen.is_empty() || key_move.is_empty() {
            continue;
        }
        if GamePosition::from_fen(fen).is_err() {
            continue;
        }
        let solution = solution_to_uci(fen, pgn);
        let moves = if solution.is_empty() {
            vec![key_move.to_owned()]
        } else {
            solution
        };
        if moves.is_empty() || moves[0].is_empty() {
            continue;
        }
        puzzles.push(TacticPuzzle {
            id: format!("{}:{}", collection.id, index),
            collection_id: collection.id.clone(),
            fen: fen.to_owned(),
            label: format!(
                "Difficulty {}",
                if difficulty.is_empty() { "?" } else { difficulty }
            ),
            solution: moves,
            mate_in: None,
        });
    }
    puzzles
}

/// Evenly spaced raw entries of a huge `.fns` file, sampled before parsing.
pub fn sample_fns_text(text: &str, limit: usize) -> String {
    if limit == 0 {
        return text.to_owned();
    }
    let lines: Vec<&str> = text
        .split('\n')
        .map(|line| line.trim_end_matches('\r'))
        .filter(|line| {
            let trimmed = line.trim();
            !trimmed.is_empty()
                && !trimmed.starts_with('#')
                && !trimmed.starts_with(';')
                && !trimmed.starts_with("//")
        })
        .collect();
    if lines.len() <= limit {
        return lines.join("\n");
    }
    let step = lines.len() as f64 / limit as f64;
    (0..limit)
        .filter_map(|index| lines.get((index as f64 * step).floor() as usize).copied())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn library_collections_from_manifest(raw: &Value) -> Vec<TacticsCollection> {
    let Some(files) = raw.get("files").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut collections = Vec::new();
    for entry in files {
        let Some(record) = entry.as_object() else {
            continue;
        };
        let Some(path) = record.get("path").and_then(Value::as_str) else {
            continue;
        };
        if !path.to_ascii_lowercase().ends_with(".fns") {
            continue;
        }
        let label = match record.get("label").and_then(Value::as_str) {
            Some(label) if !label.is_empty() => label.to_owned(),
            _ => path[..path.len() - 4].to_owned(),
        };
        collections.push(TacticsCollection {
            id: format!("library:{path}"),
            label,
            family: TacticsFamily::Theme,
            files: vec![path.to_owned()],
            mate_in: None,
            root: Some(LIBRARY_DATA_ROOT.to_owned()),
            sample: Some(LIBRARY_SAMPLE_LIMIT),
            format: None,
        });
    }
    collections
}

pub fn library_collections(raw: &Value) -> Vec<TacticsCollection> {
    let mut collections = library_collections_from_manifest(raw);
    collections.push(tactic0_collection());
    collections
}

/// Pure loader matching `loadLibraryCollections` with a host JSON reader.
pub fn load_library_collections_with(
    mut read_json: impl FnMut(&str) -> Option<String>,
) -> Vec<TacticsCollection> {
    let mut collections = read_json(LIBRARY_TACTICS_URL)
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .map(|raw| library_collections_from_manifest(&raw))
        .unwrap_or_default();
    collections.push(tactic0_collection());
    collections
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TacticPlayState {
    pub fen: String,
    pub index: usize,
    pub errors: u32,
    pub hint: Option<String>,
    pub finished: bool,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(skip)]
    pub user_side: Option<Color>,
}

pub fn create_tactic_play_state(puzzle: &TacticPuzzle) -> Option<TacticPlayState> {
    let pos = GamePosition::from_fen(&puzzle.fen).ok()?;
    if puzzle.solution.is_empty() {
        return None;
    }
    Some(TacticPlayState {
        fen: puzzle.fen.clone(),
        index: 0,
        errors: 0,
        hint: None,
        finished: false,
        message: None,
        user_side: Some(pos.turn()),
    })
}

pub fn expected_tactic_move<'a>(
    state: &TacticPlayState,
    puzzle: &'a TacticPuzzle,
) -> Option<&'a str> {
    puzzle.solution.get(state.index).map(String::as_str)
}

pub fn play_tactic_move(
    state: &TacticPlayState,
    puzzle: &TacticPuzzle,
    uci: &str,
) -> TacticPlayState {
    if state.finished {
        return state.clone();
    }
    let Some(expected) = expected_tactic_move(state, puzzle) else {
        return state.clone();
    };
    if uci != expected {
        let mut next = state.clone();
        next.errors = next.errors.saturating_add(1);
        next.message = Some("Training.WrongAnswer".to_owned());
        if next.errors >= 2 {
            next.hint = Some(expected.to_owned());
        }
        return next;
    }
    let Some(after) = play_uci(&state.fen, uci) else {
        return state.clone();
    };
    let mut next = state.clone();
    next.fen = after;
    next.index = state.index + 1;
    next.hint = None;
    next.message = None;
    let user_side = state.user_side.unwrap_or(Color::White);
    let mut finished = next.index >= puzzle.solution.len();
    if !finished {
        if let Ok(pos) = GamePosition::from_fen(&next.fen) {
            if pos.is_checkmate() {
                finished = true;
                next.index = puzzle.solution.len();
                next.message = finish_message(next.errors);
            }
        }
    }
    while !finished && next.index < puzzle.solution.len() {
        let Ok(pos) = GamePosition::from_fen(&next.fen) else {
            finished = true;
            break;
        };
        if pos.turn() == user_side {
            break;
        }
        let reply = &puzzle.solution[next.index];
        let Some(next_fen) = play_uci(&next.fen, reply) else {
            break;
        };
        next.fen = next_fen;
        next.index += 1;
        if next.index >= puzzle.solution.len() {
            finished = true;
            break;
        }
        if let Ok(pos) = GamePosition::from_fen(&next.fen) {
            if pos.is_checkmate() {
                finished = true;
                break;
            }
        }
    }
    next.finished = finished;
    if finished && next.message.is_none() {
        next.message = finish_message(next.errors);
    }
    next
}

fn finish_message(errors: u32) -> Option<String> {
    if errors == 0 {
        Some("Training.Solved".to_owned())
    } else {
        Some(format!("Training.SolvedWithErrors:{errors}"))
    }
}

pub fn show_tactic_hint(state: &TacticPlayState, puzzle: &TacticPuzzle) -> TacticPlayState {
    if state.finished {
        return state.clone();
    }
    let mut next = state.clone();
    next.hint = puzzle.solution.get(state.index).cloned();
    next.errors = next.errors.saturating_add(1);
    next.message = Some("Training.HelpAddsError".to_owned());
    next
}

pub fn show_tactic_solution(state: &TacticPlayState, puzzle: &TacticPuzzle) -> TacticPlayState {
    if state.finished {
        return state.clone();
    }
    let mut next = state.clone();
    let san = uci_line_to_san(&state.fen, &puzzle.solution[state.index.min(puzzle.solution.len())..]).join(" ");
    next.hint = puzzle.solution.get(state.index).cloned();
    next.errors = next.errors.saturating_add(1);
    next.finished = true;
    next.message = Some(format!("Solution: {}", if san.is_empty() { "—" } else { &san }));
    next
}

pub fn restart_tactic(puzzle: &TacticPuzzle) -> Option<TacticPlayState> {
    create_tactic_play_state(puzzle)
}

pub fn fns_entry_label(entry: &FnsEntry) -> String {
    plain_label(&entry.label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collections_cover_mate_1_to_9_and_themes() {
        for mate_in in 1..=9u32 {
            let collection = collection_by_id(&format!("mate-{mate_in}")).unwrap();
            assert_eq!(collection.mate_in, Some(mate_in));
            assert_eq!(collection.files, vec![format!("Mate in {mate_in}.fns")]);
        }
        assert_eq!(collection_by_id("pin").unwrap().files.len(), 5);
        assert_eq!(collection_by_id("interference").unwrap().files.len(), 4);
        assert!(collection_by_id("nope").is_none());
    }

    #[test]
    fn fns_puzzles_parse_and_strip_labels() {
        let text = [
            "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1|Back rank<br>mate|1. Rd8#",
            "not-a-fen|broken|1. e4",
            "8/8/8/8/8/8/8/K6k w - - 0 1|no solution|",
        ]
        .join("\n");
        let collection = collection_by_id("mate-1").unwrap();
        let puzzles = tactic_puzzles_from_text(&text, &collection, "");
        assert_eq!(puzzles.len(), 1);
        assert_eq!(puzzles[0].solution, vec!["d1d8"]);
        assert_eq!(puzzles[0].label, "Back rank · mate");
        assert_eq!(puzzles[0].mate_in, Some(1));
        assert_eq!(puzzles[0].collection_id, "mate-1");
        let ids: Vec<String> = ["0:", "1:", "2:"]
            .iter()
            .flat_map(|source| {
                tactic_puzzles_from_text(
                    "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1|Back rank|1. Rd8#",
                    &collection,
                    source,
                )
                .into_iter()
                .map(|p| p.id)
            })
            .collect();
        assert_eq!(ids.len(), 3);
    }

    #[test]
    fn sampling_and_manifest() {
        let text = (0..100)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let sampled_text = sample_fns_text(&text, 10);
        let sampled: Vec<&str> = sampled_text.split('\n').collect();
        assert_eq!(sampled.len(), 10);
        assert_eq!(sampled[0], "line 0");
        assert_eq!(sample_fns_text("a\nb", 10), "a\nb");
        assert_eq!(sample_fns_text("a\nb", 0), "a\nb");

        let manifest = serde_json::json!({
            "files": [
                { "path": "Trainings/Pin/Mate in 2.fns", "label": "Pin · Mate in 2" },
                { "path": "Trainings/not-a-collection.txt" },
                { "nope": true }
            ]
        });
        let collections = library_collections_from_manifest(&manifest);
        assert_eq!(collections.len(), 1);
        assert_eq!(collections[0].id, "library:Trainings/Pin/Mate in 2.fns");
        assert_eq!(collections[0].label, "Pin · Mate in 2");
        assert_eq!(collections[0].root.as_deref(), Some(LIBRARY_DATA_ROOT));
        assert!(collections[0].sample.unwrap_or(0) > 0);
        assert!(library_collections_from_manifest(&serde_json::json!(null)).is_empty());
        assert_eq!(library_collections(&manifest).len(), 2);
    }

    #[test]
    fn tactic0_parses_playable_lines() {
        let text = "6k1/5ppp/5PPP/8/8/8/8/3R2K1 w - - 0 1|d1d8|1. Rd8#|tag|3\nnot a line\n";
        let puzzles = tactic0_puzzles_from_text(text, &tactic0_collection());
        assert_eq!(puzzles.len(), 1);
        assert_eq!(puzzles[0].solution, vec!["d1d8"]);
        assert_eq!(puzzles[0].label, "Difficulty 3");
    }

    #[test]
    fn tactic_play_state_handles_wrong_move_hint_and_solve() {
        let puzzle = TacticPuzzle {
            id: "p".into(),
            collection_id: "mate-1".into(),
            fen: "2r3k1/1Q3p1p/p5P1/8/Pp4q1/3P1pP1/1PP1nP2/2R2K2 b - - 1 38".into(),
            label: "x".into(),
            solution: vec![
                "g4h3".into(),
                "f1e1".into(),
                "h3h1".into(),
                "e1d2".into(),
                "h1c1".into(),
            ],
            mate_in: Some(3),
        };
        let mut state = create_tactic_play_state(&puzzle).unwrap();
        assert_eq!(expected_tactic_move(&state, &puzzle), Some("g4h3"));
        state = play_tactic_move(&state, &puzzle, "g4h2");
        assert_eq!(state.errors, 1);
        state = play_tactic_move(&state, &puzzle, "g4h2");
        assert_eq!(state.errors, 2);
        assert_eq!(state.hint.as_deref(), Some("g4h3"));
        state = play_tactic_move(&state, &puzzle, "g4h3");
        assert_eq!(state.index, 2);
        let hinted = show_tactic_hint(&state, &puzzle);
        assert_eq!(hinted.errors, state.errors + 1);
        assert_eq!(hinted.hint.as_deref(), Some("h3h1"));
        let solution = show_tactic_solution(&state, &puzzle);
        assert!(solution.finished);
        assert!(solution.message.as_deref().unwrap_or("").starts_with("Solution:"));
        state = play_tactic_move(&state, &puzzle, "h3h1");
        state = play_tactic_move(&state, &puzzle, "h1c1");
        assert!(state.finished);
        assert_eq!(state.index, puzzle.solution.len());
    }
    #[test]
    fn collection_urls_options_and_text_loading() {
        let collection = collection_by_id("pin").unwrap();
        let url = collection_file_url(&collection, "Sub dir/Pin_0.fns");
        assert!(url.starts_with("/training/library/Tactics/Tactics by Uwe Auerswald/"));
        assert!(url.contains("Sub%20dir/Pin_0.fns"));
        let options = collection_options(&tactics_collections());
        assert_eq!(options.len(), tactics_collections().len());
        assert!(options.iter().any(|o| o.label == "Pin (5 files)"));
        assert!(options.iter().any(|o| o.label == "Mate in 1"));
        let text = "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1|Back rank|1. Rd8#";
        let collection = TacticPuzzleCollectionHelper::mate1();
        let loaded = load_tactics_collection_from_texts(&collection, &[text.to_owned()]);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, "mate-1:0:0");
        let with_reader = load_tactics_collection_with(&collection, |url| {
            url.ends_with("/Mate%20in%201.fns").then(|| text.to_owned())
        });
        assert_eq!(with_reader.len(), 1);
        assert!(load_tactics_collection_with(&collection, |_| None).is_empty());
        let tactic0 = tactic0_collection();
        let t0 = load_tactics_collection_from_texts(
            &tactic0,
            &["6k1/5ppp/5PPP/8/8/8/8/3R2K1 w - - 0 1|d1d8|1. Rd8#|tag|3".to_owned()],
        );
        assert_eq!(t0.len(), 1);
        let library = load_library_collections_with(|url| {
            assert_eq!(url, LIBRARY_TACTICS_URL);
            Some(r#"{"files":[{"path":"Pin/Mate in 2.fns","label":"Pin"}]}"#.to_owned())
        });
        assert_eq!(library.len(), 2);
        assert_eq!(library[1].id, "library:tactic0");
    }

    struct TacticPuzzleCollectionHelper;
    impl TacticPuzzleCollectionHelper {
        fn mate1() -> TacticsCollection {
            collection_by_id("mate-1").unwrap()
        }
    }

}
