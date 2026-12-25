//! Online services models, explorer query builders and response parsers
//! ported from v0.3.3 `src/utils/lichess/*`, `src/utils/chess.com/*`,
//! `src/utils/chessdb/*` and `src/utils/session.ts`.
//!
//! Pure data/protocol layer — no blocking HTTP on the UI thread and no logging
//! of access tokens.

pub mod chesscom;
pub mod download;
pub mod download_options;
pub mod error;
pub mod explorer;
pub mod http;
pub mod keys;
pub mod lichess;
pub mod oauth;
pub mod secret;
pub mod util;

use serde::{Deserialize, Serialize};

pub use oauth::{
    LICHESS_AUTH_URL, LICHESS_CLIENT_ID, LICHESS_DEFAULT_SCOPES, LICHESS_TOKEN_URL,
    OAuthCallback, parse_oauth_callback, verify_csrf_state,
};

pub const LICHESS_EXPLORER_URL: &str = "https://explorer.lichess.ovh/lichess";
pub const LICHESS_MASTERS_URL: &str = "https://explorer.lichess.ovh/masters";
pub const CHESSDB_API_URL: &str = "https://www.chessdb.cn/cdb.php";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplorerMoveStat {
    pub uci: String,
    pub san: String,
    pub white: u64,
    pub draws: u64,
    pub black: u64,
    #[serde(default)]
    pub average_rating: Option<u32>,
}

impl ExplorerMoveStat {
    pub fn total_games(&self) -> u64 {
        self.white + self.draws + self.black
    }

    pub fn white_score_pct(&self) -> f64 {
        let total = self.total_games();
        if total == 0 {
            0.0
        } else {
            ((self.white as f64 + 0.5 * self.draws as f64) / total as f64) * 100.0
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplorerOpening {
    pub eco: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplorerResponse {
    pub white: u64,
    pub draws: u64,
    pub black: u64,
    #[serde(default)]
    pub moves: Vec<ExplorerMoveStat>,
    #[serde(default)]
    pub opening: Option<ExplorerOpening>,
}

impl ExplorerResponse {
    pub fn total_games(&self) -> u64 {
        self.white + self.draws + self.black
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LichessExplorerQuery {
    pub fen: String,
    #[serde(default)]
    pub variant: Option<String>,
    #[serde(default)]
    pub speeds: Vec<String>,
    #[serde(default)]
    pub ratings: Vec<u32>,
    #[serde(default)]
    pub moves: Option<usize>,
    #[serde(default)]
    pub since: Option<String>,
    #[serde(default)]
    pub until: Option<String>,
}

impl LichessExplorerQuery {
    pub fn to_query_string(&self) -> String {
        let mut params = vec![format!("fen={}", url_encode(&self.fen))];
        if let Some(variant) = self.variant.as_deref().filter(|v| !v.is_empty()) {
            params.push(format!("variant={}", url_encode(variant)));
        }
        if !self.speeds.is_empty() {
            params.push(format!("speeds={}", self.speeds.join(",")));
        }
        if !self.ratings.is_empty() {
            let joined = self
                .ratings
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(",");
            params.push(format!("ratings={joined}"));
        }
        if let Some(moves) = self.moves {
            params.push(format!("moves={moves}"));
        }
        if let Some(since) = self.since.as_deref().filter(|s| !s.is_empty()) {
            params.push(format!("since={}", url_encode(since)));
        }
        if let Some(until) = self.until.as_deref().filter(|s| !s.is_empty()) {
            params.push(format!("until={}", url_encode(until)));
        }
        params.join("&")
    }

    pub fn build_url(&self) -> String {
        format!("{LICHESS_EXPLORER_URL}?{}", self.to_query_string())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChessDbMove {
    pub uci: String,
    pub score: i32,
    pub rank: u8,
    #[serde(default)]
    pub note: String,
}

/// Parses ChessDB `queryall` plain-text response (`move:e2e4,score:30,rank:2,...|...`).
pub fn parse_chessdb_queryall(raw: &str) -> Vec<ChessDbMove> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with("unknown") || trimmed.starts_with("nobestmove") {
        return Vec::new();
    }
    trimmed
        .split('|')
        .filter_map(|entry| {
            let mut uci = None;
            let mut score = 0i32;
            let mut rank = 0u8;
            let mut note = String::new();
            for pair in entry.split(',') {
                let (k, v) = pair.split_once(':')?;
                match k.trim() {
                    "move" => uci = Some(v.trim().to_owned()),
                    "score" => score = v.trim().parse().unwrap_or(0),
                    "rank" => rank = v.trim().parse().unwrap_or(0),
                    "note" => note = v.trim().to_owned(),
                    _ => {}
                }
            }
            Some(ChessDbMove {
                uci: uci?,
                score,
                rank,
                note,
            })
        })
        .collect()
}

/// Non-sensitive summary of a stored Lichess / Chess.com account session.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountSessionSummary {
    pub player: Option<String>,
    pub lichess_username: Option<String>,
    pub has_lichess_token: bool,
    pub chesscom_username: Option<String>,
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push_str("%20"),
            _ => {
                out.push('%');
                out.push_str(&format!("{byte:02X}"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chessdb_moves() {
        let parsed = parse_chessdb_queryall("move:e2e4,score:32,rank:2,note:!|move:d2d4,score:28,rank:1");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].uci, "e2e4");
        assert_eq!(parsed[0].score, 32);
        assert_eq!(parsed[1].uci, "d2d4");
    }

    #[test]
    fn builds_explorer_url() {
        let q = LichessExplorerQuery {
            fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".to_owned(),
            speeds: vec!["blitz".to_owned(), "rapid".to_owned()],
            ratings: vec![1600, 1800],
            moves: Some(12),
            ..Default::default()
        };
        let url = q.build_url();
        assert!(url.starts_with(LICHESS_EXPLORER_URL));
        assert!(url.contains("speeds=blitz,rapid"));
        assert!(url.contains("ratings=1600,1800"));
        assert!(url.contains("moves=12"));
    }
}
