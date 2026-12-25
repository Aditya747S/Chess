//! Lichess opening explorer query options and URL query builders ported from
//! v0.3.3 `src/utils/lichess/explorer.ts`.

use serde::{Deserialize, Serialize};

use crate::util::encode_uri_component;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LichessGamesOptions {
    #[serde(default)]
    pub variant: Option<String>,
    #[serde(default)]
    pub speeds: Vec<String>,
    #[serde(default)]
    pub ratings: Vec<u32>,
    #[serde(default)]
    pub since: Option<String>,
    #[serde(default)]
    pub until: Option<String>,
    #[serde(default)]
    pub moves: Option<usize>,
    #[serde(default)]
    pub top_games: Option<usize>,
    #[serde(default)]
    pub recent_games: Option<usize>,
    #[serde(default)]
    pub player: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MasterGamesOptions {
    #[serde(default)]
    pub since: Option<String>,
    #[serde(default)]
    pub until: Option<String>,
    #[serde(default)]
    pub moves: Option<usize>,
    #[serde(default)]
    pub top_games: Option<usize>,
}

pub fn get_lichess_games_query_params(fen: &str, options: Option<&LichessGamesOptions>) -> String {
    let mut params = vec![format!("fen={}", encode_uri_component(fen))];
    if let Some(opts) = options {
        if let Some(variant) = opts.variant.as_deref().filter(|v| !v.is_empty()) {
            params.push(format!("variant={}", encode_uri_component(variant)));
        }
        if !opts.speeds.is_empty() {
            params.push(format!("speeds={}", opts.speeds.join(",")));
        }
        if !opts.ratings.is_empty() {
            let joined = opts
                .ratings
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(",");
            params.push(format!("ratings={joined}"));
        }
        if let Some(since) = opts.since.as_deref().filter(|s| !s.is_empty()) {
            params.push(format!("since={}", encode_uri_component(since)));
        }
        if let Some(until) = opts.until.as_deref().filter(|s| !s.is_empty()) {
            params.push(format!("until={}", encode_uri_component(until)));
        }
        if let Some(moves) = opts.moves {
            params.push(format!("moves={moves}"));
        }
        if let Some(top_games) = opts.top_games {
            params.push(format!("topGames={top_games}"));
        }
        if let Some(recent_games) = opts.recent_games {
            params.push(format!("recentGames={recent_games}"));
        }
        if let Some(player) = opts.player.as_deref().filter(|s| !s.is_empty()) {
            params.push(format!("player={}", encode_uri_component(player)));
        }
        if let Some(color) = opts.color.as_deref().filter(|s| !s.is_empty()) {
            params.push(format!("color={}", encode_uri_component(color)));
        }
    }
    params.join("&")
}

pub fn get_master_games_query_params(fen: &str, options: Option<&MasterGamesOptions>) -> String {
    let mut params = vec![format!("fen={}", encode_uri_component(fen))];
    if let Some(opts) = options {
        if let Some(since) = opts.since.as_deref().filter(|s| !s.is_empty()) {
            params.push(format!("since={}", encode_uri_component(since)));
        }
        if let Some(until) = opts.until.as_deref().filter(|s| !s.is_empty()) {
            params.push(format!("until={}", encode_uri_component(until)));
        }
        if let Some(moves) = opts.moves {
            params.push(format!("moves={moves}"));
        }
        if let Some(top_games) = opts.top_games {
            params.push(format!("topGames={top_games}"));
        }
    }
    params.join("&")
}
