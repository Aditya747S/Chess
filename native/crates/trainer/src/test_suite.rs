//! EPD test-suite helpers used by the training test-suite modal: parse EPD
//! lines into expected/avoid move lists, score engine moves, and build result
//! rows without depending on an engine or UI.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestSuiteEntry {
    pub id: String,
    pub fen: String,
    pub best_moves: Vec<String>,
    pub avoid_moves: Vec<String>,
    pub raw: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestSuiteResultRow {
    pub id: String,
    pub expected: String,
    pub played: String,
    pub hit: bool,
}

fn find_word_field(text: &str, keyword: &str) -> Option<usize> {
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let needle = keyword.as_bytes();
    if needle.is_empty() || bytes.len() < needle.len() {
        return None;
    }
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut start = 0usize;
    while let Some(found) = lower[start..].find(keyword) {
        let index = start + found;
        let end = index + needle.len();
        let before_ok = index == 0 || !is_word(bytes[index - 1]);
        let after_ok = end >= bytes.len() || !is_word(bytes[end]);
        if before_ok && after_ok {
            return Some(end);
        }
        start = end;
    }
    None
}

fn capture_until_semicolon(text: &str, after_keyword: usize) -> Option<&str> {
    let rest = &text[after_keyword..];
    if !rest.chars().next().is_some_and(char::is_whitespace) {
        return None;
    }
    let body = rest.trim_start();
    if body.is_empty() {
        return None;
    }
    let end = body.find(';').unwrap_or(body.len());
    Some(body[..end].trim())
}

fn capture_quoted_id(text: &str, after_keyword: usize) -> Option<&str> {
    let rest = text[after_keyword..].trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn split_moves(raw: &str) -> Vec<String> {
    raw.split_whitespace()
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Parses standard EPD lines into the modal's lightweight entries.
pub fn parse_test_suite(text: &str) -> Vec<TestSuiteEntry> {
    let mut entries = Vec::new();
    for raw_line in text.lines() {
        let raw = raw_line.trim();
        if raw.is_empty() || raw.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = raw.split_whitespace().collect();
        if parts.len() < 4 {
            continue;
        }
        let fen = format!("{} {} {} {} 0 1", parts[0], parts[1], parts[2], parts[3]);
        let ops_text = if parts.len() > 4 {
            parts[4..].join(" ")
        } else {
            String::new()
        };
        let best_moves = find_word_field(&ops_text, "bm")
            .and_then(|end| capture_until_semicolon(&ops_text, end))
            .map(split_moves)
            .unwrap_or_default();
        let avoid_moves = find_word_field(&ops_text, "am")
            .and_then(|end| capture_until_semicolon(&ops_text, end))
            .map(split_moves)
            .unwrap_or_default();
        let id = find_word_field(&ops_text, "id")
            .and_then(|end| capture_quoted_id(&ops_text, end))
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Position {}", entries.len() + 1));
        entries.push(TestSuiteEntry {
            id,
            fen,
            best_moves,
            avoid_moves,
            raw: raw.to_owned(),
        });
    }
    entries
}

fn strip_suffix(san: &str) -> &str {
    san.trim_end_matches(['+', '#', '!', '?'])
}

pub fn is_epd_hit(entry: &TestSuiteEntry, engine_san: &str) -> bool {
    let normalized = strip_suffix(engine_san);
    if !entry.best_moves.is_empty() {
        return entry
            .best_moves
            .iter()
            .any(|moved| strip_suffix(moved) == normalized);
    }
    if !entry.avoid_moves.is_empty() {
        return !entry
            .avoid_moves
            .iter()
            .any(|moved| strip_suffix(moved) == normalized);
    }
    false
}

pub fn test_suite_expected(entry: &TestSuiteEntry) -> String {
    if !entry.best_moves.is_empty() {
        format!("bm {}", entry.best_moves.join(" "))
    } else {
        format!("am {}", entry.avoid_moves.join(" "))
    }
}

pub fn test_suite_result_row(entry: &TestSuiteEntry, played_san: Option<&str>) -> TestSuiteResultRow {
    let played = played_san.unwrap_or("—").to_owned();
    let hit = played_san
        .is_some_and(|played| played != "—" && is_epd_hit(entry, played));
    TestSuiteResultRow {
        id: entry.id.clone(),
        expected: test_suite_expected(entry),
        played,
        hit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - bm Qxf7#; id "Scholar Mate";
6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - bm Rd8#; id "Back Rank";
8/8/8/8/8/8/8/K6k w - - am Kb1 Kb2;
# comment
bad line"#;

    #[test]
    fn parses_epd_operations_and_default_ids() {
        let entries = parse_test_suite(SAMPLE);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].id, "Scholar Mate");
        assert_eq!(entries[0].best_moves, vec!["Qxf7#"]);
        assert_eq!(
            entries[0].fen,
            "r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 0 1"
        );
        assert_eq!(entries[1].id, "Back Rank");
        assert_eq!(entries[2].id, "Position 3");
        assert_eq!(entries[2].avoid_moves, vec!["Kb1", "Kb2"]);
        assert_eq!(entries[2].best_moves.len(), 0);
    }

    #[test]
    fn scores_hits_and_result_rows() {
        let entries = parse_test_suite(SAMPLE);
        assert!(is_epd_hit(&entries[0], "Qxf7#"));
        assert!(is_epd_hit(&entries[0], "Qxf7+"));
        assert!(!is_epd_hit(&entries[0], "Nf3"));
        assert!(!is_epd_hit(&entries[2], "Kb1"));
        assert!(is_epd_hit(&entries[2], "Ka2"));
        let row = test_suite_result_row(&entries[0], Some("Qxf7#"));
        assert!(row.hit);
        assert_eq!(row.expected, "bm Qxf7#");
        let miss = test_suite_result_row(&entries[0], None);
        assert!(!miss.hit);
        assert_eq!(miss.played, "—");
    }
}
