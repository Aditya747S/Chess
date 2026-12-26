//! Strategic Test Suite (STS) parser, session/scoring model and best scores.

use std::collections::BTreeMap;
use std::io::BufRead;
use std::sync::Arc;

use chess_core::GamePosition;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::formats::{BoundedLines, FormatError};

pub const STS_MAX_POINTS: u32 = 10;
pub const STS_BLOCK_SIZE: usize = 30;
pub const STS_BEST_SCORES_STORAGE_KEY: &str = "sts-best-scores-v1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StsMove {
    pub uci: String,
    pub points: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StsPosition {
    pub fen: String,
    /// Moves in file order (`best_move` ties keep that order).
    pub moves: Vec<StsMove>,
    pub best_move: String,
    pub best_points: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StsTheme {
    pub id: String,
    pub name: String,
    pub positions: Vec<StsPosition>,
}

fn parse_theme_header(line: &str) -> Option<(String, String)> {
    if line.len() < 4 || !line.starts_with('[') || !line.ends_with(']') {
        return None;
    }
    let inner = &line[1..line.len() - 1];
    let dot = inner.find('.')?;
    let id = &inner[..dot];
    if id.is_empty() || !id.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let rest = inner[dot + 1..].trim_start();
    if rest.is_empty() {
        return None;
    }
    Some((id.to_owned(), rest.trim().to_owned()))
}

fn parse_points(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
        return None;
    }
    if trimmed == "-" || trimmed.matches('-').count() > 1 || !trimmed.is_char_boundary(1) {
        return None;
    }
    let value = trimmed.parse::<i32>().ok()?;
    Some(value.clamp(0, STS_MAX_POINTS as i32) as u32)
}

fn parse_sts_position_line(line: &str) -> Option<StsPosition> {
    let separator = line.find('|')?;
    let fen = line[..separator].trim();
    let pos = GamePosition::from_fen(fen).ok()?;
    let mut moves: Vec<StsMove> = Vec::new();
    for entry in line[separator + 1..].split(',') {
        let Some((uci, raw_points)) = entry.split_once('=') else {
            continue;
        };
        let uci = uci.trim();
        if uci.is_empty() {
            continue;
        }
        let parsed_move = pos.parse_uci(uci).ok();
        if !parsed_move.is_some_and(|mv| pos.is_legal(mv)) {
            continue;
        }
        let Some(points) = parse_points(raw_points) else {
            continue;
        };
        if moves.iter().any(|entry| entry.uci == uci) {
            continue;
        }
        moves.push(StsMove {
            uci: uci.to_owned(),
            points,
        });
    }
    if moves.is_empty() {
        return None;
    }
    let mut best_move = String::new();
    let mut best_points = -1i32;
    for entry in &moves {
        if i32::try_from(entry.points).unwrap_or(i32::MAX) > best_points {
            best_move = entry.uci.clone();
            best_points = entry.points as i32;
        }
    }
    Some(StsPosition {
        fen: fen.to_owned(),
        moves,
        best_move,
        best_points: best_points.max(0) as u32,
    })
}

/// Streaming `STS.ini` reader yielding one theme at a time.
pub struct StsReader<R: BufRead> {
    lines: BoundedLines<R>,
    pending: Option<String>,
}

impl<R: BufRead> StsReader<R> {
    pub fn new(reader: R) -> Self {
        Self {
            lines: BoundedLines::new(reader),
            pending: None,
        }
    }

    fn next_raw_line(&mut self) -> Option<Result<String, FormatError>> {
        if let Some(line) = self.pending.take() {
            return Some(Ok(line));
        }
        match self.lines.next_line() {
            Ok(None) => None,
            Ok(Some(line)) => Some(Ok(line.to_owned())),
            Err(err) => Some(Err(err)),
        }
    }

    pub fn next_theme(&mut self) -> Option<Result<StsTheme, FormatError>> {
        let (id, name) = loop {
            let line = match self.next_raw_line()? {
                Ok(line) => line,
                Err(err) => return Some(Err(err)),
            };
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
                continue;
            }
            if trimmed.starts_with('[') {
                if let Some(header) = parse_theme_header(trimmed) {
                    break header;
                }
            }
        };
        let mut positions = Vec::new();
        loop {
            let Some(item) = self.next_raw_line() else {
                break;
            };
            let line = match item {
                Ok(line) => line,
                Err(err) => return Some(Err(err)),
            };
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
                continue;
            }
            if trimmed.starts_with('[') {
                self.pending = Some(trimmed.to_owned());
                break;
            }
            if let Some(position) = parse_sts_position_line(trimmed) {
                positions.push(position);
            }
        }
        Some(Ok(StsTheme { id, name, positions }))
    }
}

pub fn parse_sts_ini(text: &str) -> Vec<StsTheme> {
    let mut reader = StsReader::new(text.as_bytes());
    let mut themes = Vec::new();
    while let Some(item) = reader.next_theme() {
        if let Ok(theme) = item {
            themes.push(theme);
        }
    }
    themes
}

pub fn first_playable_sts_theme_id(themes: &[StsTheme]) -> Option<&str> {
    themes
        .iter()
        .find(|theme| !theme.positions.is_empty())
        .map(|theme| theme.id.as_str())
}

/// Keeps the previously selected theme id when it still exists, otherwise
/// picks the first theme with positions (modal theme selection behavior).
pub fn resolve_sts_theme_id<'a>(
    themes: &'a [StsTheme],
    previous_id: Option<&str>,
) -> Option<&'a str> {
    if let Some(previous) = previous_id
        && themes.iter().any(|theme| theme.id == previous)
    {
        return themes
            .iter()
            .find(|theme| theme.id == previous)
            .map(|theme| theme.id.as_str());
    }
    first_playable_sts_theme_id(themes)
}

/// Points the suite awards for a move; unlisted moves earn nothing.
pub fn score_for_move(position: &StsPosition, uci: &str) -> u32 {
    position
        .moves
        .iter()
        .find(|entry| entry.uci == uci)
        .map(|entry| entry.points)
        .unwrap_or(0)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StsAnswer {
    pub uci: String,
    pub earned: u32,
    pub best: u32,
    pub correct: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StsSession {
    pub theme_id: String,
    pub theme_name: String,
    pub positions: Arc<[StsPosition]>,
    pub block_size: usize,
    pub index: usize,
    pub answers: Vec<StsAnswer>,
    pub total: u32,
    pub max: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StsAnswerResult {
    pub earned: u32,
    pub best: u32,
    pub correct: bool,
    pub session: StsSession,
}

pub fn create_sts_session(theme: &StsTheme, block_size: usize) -> StsSession {
    let positions: Vec<StsPosition> = theme.positions.clone();
    StsSession {
        theme_id: theme.id.clone(),
        theme_name: theme.name.clone(),
        positions: Arc::from(positions),
        block_size: block_size.max(1),
        index: 0,
        answers: Vec::new(),
        total: 0,
        max: 0,
    }
}

pub fn current_sts_position(session: &StsSession) -> Option<&StsPosition> {
    session.positions.get(session.index)
}

pub fn current_sts_answer(session: &StsSession) -> Option<&StsAnswer> {
    session.answers.get(session.index)
}

pub fn record_sts_answer(session: &StsSession, uci: &str) -> StsAnswerResult {
    let Some(position) = current_sts_position(session) else {
        return StsAnswerResult {
            earned: 0,
            best: 0,
            correct: false,
            session: session.clone(),
        };
    };
    if let Some(existing) = current_sts_answer(session) {
        return StsAnswerResult {
            earned: existing.earned,
            best: existing.best,
            correct: existing.correct,
            session: session.clone(),
        };
    }
    let earned = score_for_move(position, uci);
    let answer = StsAnswer {
        uci: uci.to_owned(),
        earned,
        best: position.best_points,
        correct: uci == position.best_move,
    };
    let mut next = session.clone();
    next.answers.push(answer.clone());
    next.total = next.total.saturating_add(earned);
    next.max = next.max.saturating_add(STS_MAX_POINTS);
    StsAnswerResult {
        earned,
        best: answer.best,
        correct: answer.correct,
        session: next,
    }
}

pub fn next_sts_position(mut session: StsSession) -> StsSession {
    if current_sts_answer(&session).is_none() {
        return session;
    }
    if session.index + 1 >= session.positions.len() {
        return session;
    }
    session.index += 1;
    session
}

pub fn is_sts_session_complete(session: &StsSession) -> bool {
    !session.positions.is_empty()
        && session.index + 1 == session.positions.len()
        && current_sts_answer(session).is_some()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StsBlockProgress {
    pub block: usize,
    pub blocks: usize,
    pub position: usize,
    pub size: usize,
}

pub fn sts_block_progress(session: &StsSession) -> StsBlockProgress {
    let len = session.positions.len();
    let block_size = session.block_size.max(1);
    let blocks = len.div_ceil(block_size).max(1);
    let block = ((session.index / block_size) + 1).min(blocks);
    let start = (block - 1).saturating_mul(block_size);
    let size = block_size.min(len.saturating_sub(start));
    StsBlockProgress {
        block,
        blocks,
        position: session.index.saturating_sub(start) + 1,
        size,
    }
}

pub type StsBestScores = BTreeMap<String, u32>;

/// Keeps only positive integer scores under safe, non-empty theme ids.
pub fn normalize_sts_best_scores(raw: &Value) -> StsBestScores {
    let mut scores = StsBestScores::new();
    let Some(object) = raw.as_object() else {
        return scores;
    };
    for (theme_id, value) in object {
        if theme_id.is_empty()
            || matches!(theme_id.as_str(), "__proto__" | "constructor" | "prototype")
        {
            continue;
        }
        let Some(number) = value.as_f64() else {
            continue;
        };
        if !number.is_finite() || number <= 0.0 {
            continue;
        }
        scores.insert(
            theme_id.clone(),
            number.floor().min(f64::from(u32::MAX)) as u32,
        );
    }
    scores
}

pub fn load_sts_best_scores(json: &str) -> StsBestScores {
    serde_json::from_str::<Value>(json)
        .map(|value| normalize_sts_best_scores(&value))
        .unwrap_or_default()
}

pub fn save_sts_best_scores(scores: &StsBestScores) -> String {
    serde_json::to_string(scores).unwrap_or_else(|_| "{}".to_owned())
}

pub fn record_sts_best_score(scores: &mut StsBestScores, theme_id: &str, score: u32) -> bool {
    if theme_id.is_empty() || score == 0 || score <= scores.get(theme_id).copied().unwrap_or(0) {
        return false;
    }
    scores.insert(theme_id.to_owned(), score);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
    const AFTER_E4: &str = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";

    #[test]
    fn parse_sts_keeps_valid_themes_and_skips_bad_lines() {
        let fixture = vec![
            "[1. Test Theme]".to_owned(),
            format!("{START}|e2e4=99,d2d4=5,e2e5=7"),
            format!("{START}|e2e4=10,e2e4=1"),
            "not-a-fen|e2e4=10".to_owned(),
            format!("{START}|e2e4=ten,d2d4=abc"),
            format!("{START}|e2e4=-3"),
            "[Broken header]".to_owned(),
            format!("{START}|e2e4=10"),
            "[2. Second Theme]".to_owned(),
            format!("{AFTER_E4}|e7e5=10,g8f6=4"),
        ]
        .join("\n");
        let themes = parse_sts_ini(&fixture);
        assert_eq!(
            themes
                .iter()
                .map(|t| (t.id.as_str(), t.name.as_str()))
                .collect::<Vec<_>>(),
            vec![("1", "Test Theme"), ("2", "Second Theme")]
        );
        assert_eq!(themes[0].positions.len(), 3);
        assert_eq!(themes[0].positions[0].moves.len(), 2);
        assert_eq!(themes[0].positions[0].moves[0].uci, "e2e4");
        assert_eq!(themes[0].positions[0].moves[0].points, 10);
        assert_eq!(themes[0].positions[0].best_move, "e2e4");
        assert_eq!(themes[0].positions[1].moves.len(), 1);
        assert_eq!(themes[0].positions[2].moves[0].points, 0);
        assert_eq!(themes[1].positions.len(), 1);
        assert!(parse_sts_ini("").is_empty());
        assert!(parse_sts_ini("just text\nno headers").is_empty());
    }

    #[test]
    fn scoring_and_session_lifecycle() {
        let themes = parse_sts_ini(
            &vec![
                "[1. Test Theme]".to_owned(),
                format!("{START}|e2e4=99,d2d4=5"),
                format!("{START}|e2e4=10"),
                format!("{START}|e2e4=10"),
            ]
            .join("\n"),
        );
        let theme = &themes[0];
        assert_eq!(score_for_move(&theme.positions[0], "e2e4"), 10);
        assert_eq!(score_for_move(&theme.positions[0], "d2d4"), 5);
        assert_eq!(score_for_move(&theme.positions[0], "g1f3"), 0);

        let mut session = create_sts_session(theme, 1);
        assert_eq!(current_sts_position(&session).unwrap().fen, START);
        assert_eq!(
            sts_block_progress(&session),
            StsBlockProgress {
                block: 1,
                blocks: 3,
                position: 1,
                size: 1
            }
        );
        let first = record_sts_answer(&session, "d2d4");
        session = first.session;
        assert_eq!((first.earned, first.best, first.correct), (5, 10, false));
        assert_eq!(session.total, 5);
        assert_eq!(session.max, 10);
        assert_eq!(current_sts_answer(&session).unwrap().uci, "d2d4");
        assert_eq!(record_sts_answer(&session, "e2e4").session.total, 5);
        session = next_sts_position(session);
        assert_eq!(session.index, 1);
        assert_eq!(
            sts_block_progress(&session),
            StsBlockProgress {
                block: 2,
                blocks: 3,
                position: 1,
                size: 1
            }
        );
        let second = record_sts_answer(&session, "e2e4");
        session = second.session;
        assert_eq!((second.earned, second.best, second.correct), (10, 10, true));
        session = next_sts_position(session);
        session = next_sts_position(record_sts_answer(&session, "e2e4").session);
        assert!(is_sts_session_complete(&session));
        assert_eq!(next_sts_position(session).index, 2);

        let unanswered = create_sts_session(theme, 30);
        assert_eq!(next_sts_position(unanswered).index, 0);
    }

    #[test]
    fn best_scores_normalize_and_only_upgrade() {
        let raw = serde_json::json!({
            "1": 120,
            "2": "x",
            "3": -4,
            "4": 3.7,
            "5": 1e99,
            "": 9,
            "__proto__": 5
        });
        let scores = normalize_sts_best_scores(&raw);
        assert_eq!(scores.get("1"), Some(&120));
        assert_eq!(scores.get("4"), Some(&3));
        assert_eq!(scores.len(), 3);
        assert!(!scores.contains_key("2"));
        assert!(!scores.contains_key("3"));
        assert!(!scores.contains_key(""));
        assert!(!scores.contains_key("__proto__"));
        assert!(normalize_sts_best_scores(&serde_json::json!(null)).is_empty());
        assert!(normalize_sts_best_scores(&serde_json::json!([1, 2])).is_empty());

        assert!(load_sts_best_scores("{broken").is_empty());
        let mut current = load_sts_best_scores("{\"1\":120}");
        assert!(!record_sts_best_score(&mut current, "1", 100));
        assert!(record_sts_best_score(&mut current, "1", 130));
        assert_eq!(load_sts_best_scores(&save_sts_best_scores(&current)).get("1"), Some(&130));
    }
}
