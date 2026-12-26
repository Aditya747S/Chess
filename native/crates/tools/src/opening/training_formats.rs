//! Plain-text training collection readers ported from
//! `src/utils/trainingFormats.ts` (`.fns` and Lucas `.ini` endgame catalogs).

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FnsEntry {
    pub fen: String,
    pub label: String,
    pub solution: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IniEndingEntry {
    pub section: String,
    pub fen: String,
    pub label: String,
    pub moves: Vec<String>,
}

/// Completes a placement-only/partial FEN with the usual defaults
/// (`w - - 0 1`), matching `normalizeFen`.
pub fn normalize_fen(fen: &str) -> String {
    let mut parts: Vec<&str> = fen.split_whitespace().filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return String::new();
    }
    let defaults = ["w", "-", "-", "0", "1"];
    while parts.len() < 6 {
        let index = parts.len().saturating_sub(1);
        parts.push(defaults[index]);
    }
    parts.truncate(6);
    parts.join(" ")
}

pub fn is_commented_line(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with('#') || line.starts_with(';') || line.starts_with("//")
}

/// Structural FEN check: eight ranks that each add up to eight squares.
pub fn is_fen_like(fen: &str) -> bool {
    let Some(placement) = fen.trim().split_whitespace().next() else {
        return false;
    };
    let ranks: Vec<&str> = placement.split('/').collect();
    if ranks.len() != 8 {
        return false;
    }
    ranks.into_iter().all(|rank| {
        let mut total = 0u32;
        for ch in rank.chars() {
            match ch {
                '1'..='8' => total += ch.to_digit(10).unwrap_or(0),
                'r' | 'n' | 'b' | 'q' | 'k' | 'p' | 'R' | 'N' | 'B' | 'Q' | 'K' | 'P' => {
                    total += 1;
                }
                _ => return false,
            }
        }
        total == 8
    })
}

/// `.fns` lines are `FEN|label|solution`. The solution is a PGN fragment and
/// may itself contain `|`, so only the first two separators are split.
pub fn parse_fns(text: &str) -> Vec<FnsEntry> {
    let mut entries = Vec::new();
    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let line = raw.trim();
        if line.is_empty() || is_commented_line(line) {
            continue;
        }
        let mut parts = line.splitn(3, '|');
        let fen = normalize_fen(parts.next().unwrap_or(""));
        if fen.is_empty() {
            continue;
        }
        let label = parts.next().unwrap_or("").trim().to_owned();
        let solution = parts.collect::<Vec<_>>().join("|").trim().to_owned();
        entries.push(FnsEntry {
            fen,
            label,
            solution,
        });
    }
    entries
}

/// Endgame catalogs are INI-like: `[M3]` sections with one entry per line,
/// either a bare FEN or `FEN|label|solution moves`.
pub fn parse_endings_ini(text: &str) -> Vec<IniEndingEntry> {
    let mut entries = Vec::new();
    let mut section = String::new();
    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let line = raw.trim();
        if line.is_empty() || is_commented_line(line) {
            continue;
        }
        if line.len() > 2 && line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_owned();
            continue;
        }
        let fields: Vec<&str> = line.split('|').collect();
        let fen = normalize_fen(fields.first().copied().unwrap_or(""));
        if fen.is_empty() {
            continue;
        }
        let label = fields.get(1).copied().unwrap_or("").trim().to_owned();
        let moves = fields
            .get(2)
            .copied()
            .unwrap_or("")
            .trim()
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        entries.push(IniEndingEntry {
            section: section.clone(),
            fen,
            label,
            moves,
        });
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_fen_fills_missing_fields() {
        assert_eq!(
            normalize_fen("8/8/8/8/8/8/8/K6k"),
            "8/8/8/8/8/8/8/K6k w - - 0 1"
        );
        assert_eq!(
            normalize_fen("8/8/8/8/8/8/8/K6k b"),
            "8/8/8/8/8/8/8/K6k b - - 0 1"
        );
        assert_eq!(
            normalize_fen("8/8/8/8/8/8/8/K6k b - - 3 12"),
            "8/8/8/8/8/8/8/K6k b - - 3 12"
        );
        assert_eq!(normalize_fen("   "), "");
    }

    #[test]
    fn parse_fns_reads_entries_and_keeps_pipes_in_solution() {
        let text = [
            "# a comment",
            "",
            "8/8/8/8/8/8/8/K6k w|mate in one|Qa1|Qa8",
            "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 4 4",
        ]
        .join("\n");
        let entries = parse_fns(&text);
        assert_eq!(entries.len(), 2);
        assert_eq!(
            entries[0],
            FnsEntry {
                fen: "8/8/8/8/8/8/8/K6k w - - 0 1".to_owned(),
                label: "mate in one".to_owned(),
                solution: "Qa1|Qa8".to_owned(),
            }
        );
        assert_eq!(
            entries[1].fen,
            "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 4 4"
        );
    }

    #[test]
    fn parse_endings_ini_groups_and_parses_moves() {
        let text = [
            "[BP]",
            "4B3/8/8/K7/P1k5/8/8/8 w",
            "[M3]",
            "2r3k1/1Q3p1p/p5P1/8/Pp4q1/3P1pP1/1PP1nP2/2R2K2 b - - 1 38|Blackpool; 1988|g4h3 f1e1 h3h1",
        ]
        .join("\n");
        let entries = parse_endings_ini(&text);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].section, "BP");
        assert!(entries[0].moves.is_empty());
        assert_eq!(entries[0].fen, "4B3/8/8/K7/P1k5/8/8/8 w - - 0 1");
        assert_eq!(
            entries[1],
            IniEndingEntry {
                section: "M3".to_owned(),
                fen: "2r3k1/1Q3p1p/p5P1/8/Pp4q1/3P1pP1/1PP1nP2/2R2K2 b - - 1 38".to_owned(),
                label: "Blackpool; 1988".to_owned(),
                moves: vec!["g4h3".to_owned(), "f1e1".to_owned(), "h3h1".to_owned()],
            }
        );
    }

    #[test]
    fn structural_fen_check_rejects_bad_ranks() {
        assert!(is_fen_like("8/8/8/8/8/8/8/K6k w - - 0 1"));
        assert!(!is_fen_like("not a fen"));
        assert!(!is_fen_like("9/8/8/8/8/8/8/K6k"));
        assert!(is_commented_line("  // comment"));
    }
}
