//! Lichess account, cloud evaluation, tablebase, FIDE player lookup, explorer
//! requests, game export/import and download URL helpers ported from v0.3.3
//! `src/utils/lichess/api.tsx` and `src/utils/lichess/explorer.ts`.

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::error::{LichessExplorerKind, OnlineError, Service};
use crate::explorer::{
    get_lichess_games_query_params, get_master_games_query_params, LichessGamesOptions,
    MasterGamesOptions,
};
use crate::http::{
    api_headers, BoundedCache, CancelToken, DownloadRequest, HttpResponse, HttpTransport,
};
use crate::keys::keys;
use crate::secret::SecretString;
use crate::util::{
    encode_uri_component, form_url_encode, is_js_number, parse_http_url, query_string,
};

pub const LICHESS_API_BASE: &str = "https://lichess.org/api";
pub const LICHESS_EXPLORER_BASE: &str = "https://explorer.lichess.org";
pub const LICHESS_TABLEBASE_BASE: &str = "https://tablebase.lichess.org";
pub const LICHESS_GAME_EXPORT_BASE: &str = "https://lichess.org/game/export";
pub const START_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
pub const MIN_DATE_MS: i64 = -568_080_000_000; // 1952-01-01T00:00:00.000Z

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LichessPerf {
    #[serde(default)]
    pub games: i64,
    #[serde(default)]
    pub rating: i64,
    #[serde(default)]
    pub rd: i64,
    #[serde(default)]
    pub prog: i64,
    #[serde(default)]
    pub prov: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LichessStorm {
    #[serde(default)]
    pub runs: i64,
    #[serde(default)]
    pub score: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LichessPerfs {
    #[serde(default)]
    pub chess960: Option<LichessPerf>,
    #[serde(default)]
    pub atomic: Option<LichessPerf>,
    #[serde(default)]
    pub racing_kings: Option<LichessPerf>,
    #[serde(default)]
    pub ultra_bullet: Option<LichessPerf>,
    #[serde(default)]
    pub blitz: Option<LichessPerf>,
    #[serde(default)]
    pub king_of_the_hill: Option<LichessPerf>,
    #[serde(default)]
    pub bullet: Option<LichessPerf>,
    #[serde(default)]
    pub correspondence: Option<LichessPerf>,
    #[serde(default)]
    pub horde: Option<LichessPerf>,
    #[serde(default)]
    pub antichess: Option<LichessPerf>,
    #[serde(default)]
    pub crazyhouse: Option<LichessPerf>,
    #[serde(default)]
    pub three_check: Option<LichessPerf>,
    #[serde(default)]
    pub puzzle: Option<LichessPerf>,
    #[serde(default)]
    pub classical: Option<LichessPerf>,
    #[serde(default)]
    pub rapid: Option<LichessPerf>,
    #[serde(default)]
    pub storm: Option<LichessStorm>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LichessProfile {
    #[serde(default)]
    pub country: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub bio: String,
    #[serde(default)]
    pub first_name: String,
    #[serde(default)]
    pub last_name: String,
    #[serde(default)]
    pub fide_rating: i64,
    #[serde(default)]
    pub uscf_rating: i64,
    #[serde(default)]
    pub ecf_rating: i64,
    #[serde(default)]
    pub links: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LichessPlayTime {
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub tv: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LichessCounts {
    #[serde(default)]
    pub all: i64,
    #[serde(default)]
    pub rated: i64,
    #[serde(default)]
    pub ai: i64,
    #[serde(default)]
    pub draw: i64,
    #[serde(default, rename = "drawH")]
    pub draw_h: i64,
    #[serde(default)]
    pub loss: i64,
    #[serde(default, rename = "lossH")]
    pub loss_h: i64,
    #[serde(default)]
    pub win: i64,
    #[serde(default, rename = "winH")]
    pub win_h: i64,
    #[serde(default)]
    pub bookmark: i64,
    #[serde(default)]
    pub playing: i64,
    #[serde(default)]
    pub import: i64,
    #[serde(default)]
    pub me: i64,
}

/// All account fields preserved from v0.3.3 `LichessAccount`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LichessAccount {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub perfs: Option<LichessPerfs>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub tos_violation: bool,
    #[serde(default)]
    pub profile: LichessProfile,
    #[serde(default)]
    pub seen_at: i64,
    #[serde(default)]
    pub patron: bool,
    #[serde(default)]
    pub verified: bool,
    #[serde(default)]
    pub play_time: LichessPlayTime,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub playing: String,
    #[serde(default)]
    pub completion_rate: f64,
    #[serde(default)]
    pub count: LichessCounts,
    #[serde(default)]
    pub streaming: bool,
    #[serde(default)]
    pub followable: bool,
    #[serde(default)]
    pub following: bool,
    #[serde(default)]
    pub blocking: bool,
    #[serde(default)]
    pub follows_you: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LichessSpeed {
    Bullet,
    Blitz,
    Rapid,
    Classical,
}

impl LichessSpeed {
    pub const ALL: [Self; 4] = [Self::Bullet, Self::Blitz, Self::Rapid, Self::Classical];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bullet => "bullet",
            Self::Blitz => "blitz",
            Self::Rapid => "rapid",
            Self::Classical => "classical",
        }
    }

    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Bullet => keys::TIME_CONTROL_BULLET,
            Self::Blitz => keys::TIME_CONTROL_BLITZ,
            Self::Rapid => keys::TIME_CONTROL_RAPID,
            Self::Classical => keys::TIME_CONTROL_CLASSICAL,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatingStat {
    /// Raw label used by v0.3.3 `AccountCards.tsx` (`bullet`, ...).
    pub label: String,
    pub value: i64,
    pub diff: i64,
}

impl LichessAccount {
    /// Sum of the six rated time-control game counts shown on the account card.
    pub fn total_games(&self) -> i64 {
        let Some(perfs) = &self.perfs else {
            return 0;
        };
        [
            perfs.ultra_bullet.as_ref(),
            perfs.bullet.as_ref(),
            perfs.blitz.as_ref(),
            perfs.rapid.as_ref(),
            perfs.classical.as_ref(),
            perfs.correspondence.as_ref(),
        ]
        .into_iter()
        .flatten()
        .map(|perf| perf.games)
        .sum()
    }

    /// Bullet, Blitz, Rapid, Classical stats in the card order.
    pub fn rating_stats(&self) -> Vec<RatingStat> {
        let Some(perfs) = &self.perfs else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for speed in [LichessSpeed::Bullet, LichessSpeed::Blitz, LichessSpeed::Rapid, LichessSpeed::Classical] {
            let perf = match speed {
                LichessSpeed::Bullet => perfs.bullet.as_ref(),
                LichessSpeed::Blitz => perfs.blitz.as_ref(),
                LichessSpeed::Rapid => perfs.rapid.as_ref(),
                LichessSpeed::Classical => perfs.classical.as_ref(),
            };
            if let Some(perf) = perf {
                out.push(RatingStat {
                    label: speed.as_str().to_owned(),
                    value: perf.rating,
                    diff: perf.prog,
                });
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TablebaseCategory {
    #[serde(rename = "win")]
    Win,
    #[default]
    #[serde(rename = "unknown")]
    Unknown,
    #[serde(rename = "maybe-win")]
    MaybeWin,
    #[serde(rename = "cursed-win")]
    CursedWin,
    #[serde(rename = "draw")]
    Draw,
    #[serde(rename = "blessed-loss")]
    BlessedLoss,
    #[serde(rename = "maybe-loss")]
    MaybeLoss,
    #[serde(rename = "loss")]
    Loss,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TablebaseMove {
    pub uci: String,
    pub san: String,
    #[serde(default)]
    pub zeroing: bool,
    #[serde(default)]
    pub checkmate: bool,
    #[serde(default)]
    pub stalemate: bool,
    #[serde(default)]
    pub variant_win: bool,
    #[serde(default)]
    pub variant_loss: bool,
    #[serde(default)]
    pub insufficient_material: bool,
    #[serde(default)]
    pub dtz: i64,
    #[serde(default)]
    pub precise_dtz: Option<i64>,
    #[serde(default)]
    pub dtm: Option<i64>,
    pub category: TablebaseCategory,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TablebaseData {
    pub checkmate: bool,
    pub stalemate: bool,
    pub variant_win: bool,
    pub variant_loss: bool,
    pub insufficient_material: bool,
    pub dtz: i64,
    pub precise_dtz: Option<i64>,
    pub dtm: Option<i64>,
    pub category: TablebaseCategory,
    #[serde(default)]
    pub moves: Vec<TablebaseMove>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionGamePlayer {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub rating: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionGame {
    pub uci: String,
    pub id: String,
    #[serde(default)]
    pub winner: Option<String>,
    #[serde(default)]
    pub speed: String,
    #[serde(default)]
    pub mode: String,
    pub black: PositionGamePlayer,
    pub white: PositionGamePlayer,
    pub year: i64,
    pub month: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionMove {
    pub uci: String,
    pub san: String,
    #[serde(rename = "averageRating", default)]
    pub average_rating: Option<i64>,
    #[serde(default)]
    pub white: i64,
    #[serde(default)]
    pub black: i64,
    #[serde(default)]
    pub draws: i64,
}

/// Lichess opening-explorer response (`PositionData` in `lichess/api.tsx`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionData {
    #[serde(default)]
    pub white: i64,
    #[serde(default)]
    pub black: i64,
    #[serde(default)]
    pub draws: i64,
    #[serde(default)]
    pub moves: Vec<PositionMove>,
    #[serde(default, rename = "recentGames")]
    pub recent_games: Option<Vec<PositionGame>>,
    #[serde(default, rename = "topGames")]
    pub top_games: Option<Vec<PositionGame>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedGame {
    pub id: i64,
    #[serde(default)]
    pub fen: String,
    #[serde(default)]
    pub event: String,
    #[serde(default)]
    pub site: String,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub time: Option<String>,
    #[serde(default)]
    pub round: Option<String>,
    #[serde(default)]
    pub white: String,
    #[serde(default)]
    pub white_elo: Option<i64>,
    #[serde(default)]
    pub black: String,
    #[serde(default)]
    pub black_elo: Option<i64>,
    #[serde(default)]
    pub result: String,
    #[serde(default)]
    pub ply_count: Option<i64>,
    #[serde(default)]
    pub moves: String,
    #[serde(default)]
    pub time_control: Option<String>,
    #[serde(default)]
    pub other: Option<BTreeMap<String, String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LichessCloudData {
    #[serde(default)]
    pub fen: String,
    #[serde(default)]
    pub knodes: i64,
    #[serde(default)]
    pub depth: u32,
    #[serde(default)]
    pub pvs: Vec<LichessCloudPv>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LichessCloudPv {
    Cp { cp: i32, moves: String },
    Mate { mate: i32, moves: String },
}

impl LichessCloudPv {
    pub fn moves(&self) -> &str {
        match self {
            Self::Cp { moves, .. } | Self::Mate { moves, .. } => moves,
        }
    }

    pub fn score_value(&self) -> ScoreValue {
        match self {
            Self::Cp { cp, .. } => ScoreValue::Cp { value: *cp },
            Self::Mate { mate, .. } => ScoreValue::Mate { value: *mate },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ScoreValue {
    Cp { value: i32 },
    Mate { value: i32 },
    Dtz { value: i32 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BestScore {
    pub value: ScoreValue,
    #[serde(default)]
    pub wdl: Option<[u32; 3]>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BestMoves {
    pub score: BestScore,
    #[serde(default)]
    pub nodes: u64,
    #[serde(default)]
    pub depth: u32,
    #[serde(default)]
    pub multipv: u32,
    #[serde(default)]
    pub nps: u64,
    #[serde(default)]
    pub san_moves: Vec<String>,
    #[serde(default)]
    pub uci_moves: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudBestMoves {
    pub progress: u32,
    pub lines: Vec<BestMoves>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EngineOptionPair {
    pub name: String,
    pub value: String,
}

// ------------------------------------------------------------------ account

pub fn lichess_account_url(token: Option<&str>, username: Option<&str>) -> String {
    if token.is_some_and(|token| !token.is_empty()) {
        format!("{LICHESS_API_BASE}/account")
    } else {
        format!(
            "{LICHESS_API_BASE}/user/{}",
            username.unwrap_or_default()
        )
    }
}

/// Fetches `/api/account` (token) or `/api/user/{username}` with the exact
/// header set from `getLichessAccount`.
pub async fn get_lichess_account(
    transport: &dyn HttpTransport,
    token: Option<&SecretString>,
    username: Option<&str>,
) -> Result<LichessAccount, OnlineError> {
    let token_str = token.map(SecretString::expose_secret).filter(|t| !t.is_empty());
    let url = lichess_account_url(token_str, username);
    let extra_auth = token_str.map(|token| format!("Bearer {token}"));
    let mut extra: Vec<(&str, &str)> = Vec::new();
    if let Some(auth) = &extra_auth {
        extra.push(("Authorization", auth.as_str()));
    }
    let request = crate::http::HttpRequest::get(Service::Lichess, url.clone())
        .with_headers(api_headers(&extra));
    let response = transport.send(request).await?;
    if !response.is_success() {
        return Err(OnlineError::LichessAccountUnavailable {
            username: username.map(str::to_owned),
            status: Some(response.status),
            url: response.url,
        });
    }
    response.json::<LichessAccount>().map_err(|error| OnlineError::Decode {
        service: Service::Lichess,
        url,
        message: error.to_string(),
    })
}

/// v0.3.3 `getLichessAccount` returns `null` on any non-OK response.
pub async fn get_lichess_account_opt(
    transport: &dyn HttpTransport,
    token: Option<&SecretString>,
    username: Option<&str>,
) -> Result<Option<LichessAccount>, OnlineError> {
    match get_lichess_account(transport, token, username).await {
        Ok(account) => Ok(Some(account)),
        Err(OnlineError::LichessAccountUnavailable { .. }) => Ok(None),
        Err(error) => Err(error),
    }
}

// ------------------------------------------------------------ cloud eval

pub const CLOUD_EVAL_CACHE_CAPACITY: usize = 1024;

#[derive(Debug)]
pub struct CloudEvalCache {
    cache: Mutex<BoundedCache<String, LichessCloudData>>,
}

impl Default for CloudEvalCache {
    fn default() -> Self {
        Self::new(CLOUD_EVAL_CACHE_CAPACITY)
    }
}

impl CloudEvalCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            cache: Mutex::new(BoundedCache::new(capacity)),
        }
    }

    pub fn get(&self, key: &str) -> Option<LichessCloudData> {
        self.cache
            .lock()
            .ok()
            .and_then(|guard| guard.get(&key.to_owned()).cloned())
    }

    pub fn insert(&self, key: String, data: LichessCloudData) {
        if let Ok(mut guard) = self.cache.lock() {
            guard.insert(key, data);
        }
    }

    pub fn len(&self) -> usize {
        self.cache.lock().map(|guard| guard.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

pub fn cloud_eval_url(fen: &str, multipv: u32) -> String {
    format!(
        "{LICHESS_API_BASE}/cloud-eval?{}",
        query_string(&[("fen", fen.to_owned()), ("multiPv", multipv.to_string())])
    )
}

/// Cached Lichess cloud evaluation (`getCloudEvaluation` in `api.tsx`).
pub async fn get_cloud_evaluation(
    transport: &dyn HttpTransport,
    cache: &CloudEvalCache,
    fen: &str,
    multipv: u32,
) -> Result<LichessCloudData, OnlineError> {
    let key = format!("{fen}-{multipv}");
    if let Some(cached) = cache.get(&key) {
        return Ok(cached);
    }
    let url = cloud_eval_url(fen, multipv);
    let request = crate::http::HttpRequest::get(Service::Lichess, url.clone())
        .with_headers(api_headers(&[]));
    let response = transport.send(request).await?;
    let data: LichessCloudData = response.json().map_err(|error| OnlineError::Decode {
        service: Service::Lichess,
        url,
        message: error.to_string(),
    })?;
    cache.insert(key, data.clone());
    Ok(data)
}

fn parse_leading_i32(value: &str) -> Option<i32> {
    let trimmed = value.trim_start();
    let mut end = 0usize;
    for (index, ch) in trimmed.char_indices() {
        if index == 0 && (ch == '-' || ch == '+') {
            end = index + ch.len_utf8();
            continue;
        }
        if ch.is_ascii_digit() {
            end = index + ch.len_utf8();
        } else {
            break;
        }
    }
    if end == 0 {
        return None;
    }
    trimmed[..end].parse().ok()
}

/// Port of `lichess/api.tsx::getBestMoves` (cloud evaluation path).
pub async fn get_cloud_best_moves(
    transport: &dyn HttpTransport,
    cache: &CloudEvalCache,
    fen: &str,
    moves: &[String],
    extra_options: &[EngineOptionPair],
) -> Result<Option<CloudBestMoves>, OnlineError> {
    let variant_name = extra_options
        .iter()
        .find(|option| option.name.eq_ignore_ascii_case("uci_variant"))
        .map(|option| option.value.clone());
    let variant = variant_name
        .as_deref()
        .and_then(chess_core::Variant::from_name);
    let Some(mut pos) = (match variant {
        Some(variant) => chess_core::GamePosition::from_fen_variant(fen, variant),
        None => chess_core::GamePosition::from_fen(fen),
    })
    .ok() else {
        return Ok(None);
    };
    for uci in moves {
        if pos.parse_uci(uci).is_err() {
            return Ok(None);
        }
        if pos.play_uci(uci).is_err() {
            return Ok(None);
        }
    }
    let multipv = extra_options
        .iter()
        .find(|option| option.name == "MultiPV")
        .and_then(|option| parse_leading_i32(&option.value))
        .unwrap_or(1)
        .max(0) as u32;
    let data = get_cloud_evaluation(transport, cache, &pos.to_fen(), multipv).await?;
    let mut lines = Vec::with_capacity(data.pvs.len());
    for (index, pv) in data.pvs.iter().enumerate() {
        let mut pos_copy = pos.clone();
        let mut san_moves = Vec::new();
        let mut uci_moves = Vec::new();
        for uci in pv.moves().split_whitespace() {
            let Ok(mv) = pos_copy.parse_uci(uci) else {
                return Ok(None);
            };
            let normalized = pos_copy.uci(mv);
            let san = pos_copy.play_and_san(mv);
            san_moves.push(san);
            uci_moves.push(normalized);
        }
        lines.push(BestMoves {
            score: BestScore {
                value: pv.score_value(),
                wdl: None,
            },
            nodes: (data.knodes.max(0) as u64).saturating_mul(1000),
            depth: data.depth,
            multipv: (index + 1) as u32,
            nps: 0,
            san_moves,
            uci_moves,
        });
    }
    Ok(Some(CloudBestMoves {
        progress: 100,
        lines,
    }))
}

// ------------------------------------------------------------- explorer API

fn explorer_headers(token: Option<&SecretString>) -> Vec<(String, String)> {
    if let Some(token) = token.filter(|token| !token.is_empty()) {
        let auth = format!("Bearer {}", token.expose_secret());
        api_headers(&[("Authorization", auth.as_str())])
    } else {
        api_headers(&[])
    }
}

pub async fn get_lichess_games(
    transport: &dyn HttpTransport,
    fen: &str,
    options: Option<&LichessGamesOptions>,
    token: Option<&SecretString>,
) -> Result<PositionData, OnlineError> {
    let params = get_lichess_games_query_params(fen, options);
    let is_player = options
        .and_then(|options| options.player.as_deref())
        .is_some_and(|player| !player.is_empty());
    let base = if is_player { "player" } else { "lichess" };
    let url = format!("{LICHESS_EXPLORER_BASE}/{base}?{params}");
    let request = crate::http::HttpRequest::get(Service::LichessExplorer, url.clone())
        .with_headers(explorer_headers(token));
    let response = transport.send(request).await?;
    if !response.is_success() {
        return Err(OnlineError::LichessExplorerUnavailable {
            kind: LichessExplorerKind::All,
            status: response.status,
            status_text: response.status_text,
        });
    }
    response.json::<PositionData>().map_err(|error| OnlineError::Decode {
        service: Service::LichessExplorer,
        url,
        message: error.to_string(),
    })
}

pub async fn get_master_games(
    transport: &dyn HttpTransport,
    fen: &str,
    options: Option<&MasterGamesOptions>,
    token: Option<&SecretString>,
) -> Result<PositionData, OnlineError> {
    let params = get_master_games_query_params(fen, options);
    let url = format!("{LICHESS_EXPLORER_BASE}/masters?{params}");
    let request = crate::http::HttpRequest::get(Service::LichessExplorer, url.clone())
        .with_headers(explorer_headers(token));
    let response = transport.send(request).await?;
    if !response.is_success() {
        return Err(OnlineError::LichessExplorerUnavailable {
            kind: LichessExplorerKind::Masters,
            status: response.status,
            status_text: response.status_text,
        });
    }
    response.json::<PositionData>().map_err(|error| OnlineError::Decode {
        service: Service::LichessExplorer,
        url,
        message: error.to_string(),
    })
}

pub async fn get_player_games(
    transport: &dyn HttpTransport,
    fen: &str,
    player: &str,
    color: &str,
    token: Option<&SecretString>,
) -> Result<PositionData, OnlineError> {
    let url = format!("{LICHESS_EXPLORER_BASE}/player?fen={fen}&player={player}&color={color}");
    let request = crate::http::HttpRequest::get(Service::LichessExplorer, url.clone())
        .with_headers(explorer_headers(token));
    let response = transport.send(request).await?;
    if !response.is_success() {
        return Err(OnlineError::LichessExplorerUnavailable {
            kind: LichessExplorerKind::Player,
            status: response.status,
            status_text: response.status_text,
        });
    }
    response.json::<PositionData>().map_err(|error| OnlineError::Decode {
        service: Service::LichessExplorer,
        url,
        message: error.to_string(),
    })
}

// ------------------------------------------------------- game import/download

pub fn lichess_game_export_url(game_id: &str) -> String {
    let short: String = game_id.chars().take(8).collect();
    format!("{LICHESS_GAME_EXPORT_BASE}/{short}?clocks=true")
}

pub async fn get_lichess_game(
    transport: &dyn HttpTransport,
    game_id: &str,
) -> Result<String, OnlineError> {
    let url = lichess_game_export_url(game_id);
    // Source `getLichessGame` calls fetch without apiHeaders.
    let request = crate::http::HttpRequest::get(Service::Lichess, url);
    let response = transport.send(request).await?;
    if !response.is_success() {
        return Err(OnlineError::LichessGameLoad {
            game_id: game_id.to_owned(),
            status_text: response.status_text,
        });
    }
    Ok(response.text())
}

pub fn lichess_archive_path(player: &str) -> String {
    format!("{player}_lichess.pgn")
}

/// Builds the streaming download request for `downloadLichess` (progress is
/// delivered by `download::download_file`).
pub fn lichess_download_request(
    player: &str,
    options: &crate::download_options::DownloadOptions,
    games: i64,
    token: Option<&SecretString>,
) -> Result<(DownloadRequest, String), OnlineError> {
    crate::download_options::validate_download_options(options)?;
    let url = crate::download_options::build_lichess_download_url(
        LICHESS_API_BASE,
        player,
        options,
    );
    let mut request = DownloadRequest::new(Service::Lichess, url)
        .with_token(token)
        .with_total_size_hint(if games > 0 {
            Some((games as u64).saturating_mul(900))
        } else {
            None
        })
        // Source uses `commands.downloadFile` and no explicit API headers.
        ;
    request.headers = Vec::new();
    Ok((request, lichess_archive_path(player)))
}

fn parse_rating_tag(value: Option<&str>) -> Option<i64> {
    let value = value?;
    let trimmed = value.trim();
    let digits = trimmed.strip_prefix('+').unwrap_or(trimmed);
    if digits.is_empty() || !digits.chars().all(|ch| ch.is_ascii_digit()) {
        return Some(0);
    }
    let rating: i64 = digits.parse().unwrap_or(0);
    if rating > 0 && rating <= 32767 {
        Some(rating)
    } else {
        Some(0)
    }
}

fn valid_outcome(value: Option<&str>) -> String {
    match value {
        Some(value) if matches!(value, "*" | "1-0" | "0-1" | "1/2-1/2") => value.to_owned(),
        _ => "*".to_owned(),
    }
}

fn normalize_game_from_pgn(pgn: &str, id: i64) -> Option<NormalizedGame> {
    let games = chess_core::parse_pgn(pgn).ok()?;
    let tree = games.first()?;
    let mut headers: BTreeMap<String, String> = tree
        .headers
        .iter()
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    // Canonicalize case-insensitive PGN tags the way `parsePGN` does.
    for key in ["FEN", "Variant", "SetUp", "Result"] {
        if let Some(value) = headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, value)| value.clone())
        {
            headers.insert(key.to_owned(), value);
        }
    }
    let header = |name: &str| headers.get(name).map(String::as_str);
    let mut other = BTreeMap::new();
    for (key, value) in &headers {
        let known = matches!(
            key.as_str(),
            "Black"
                | "White"
                | "BlackElo"
                | "WhiteElo"
                | "Date"
                | "UTCTime"
                | "Site"
                | "Event"
                | "Result"
                | "FEN"
                | "Round"
                | "Start"
                | "Orientation"
                | "TimeControl"
                | "Variant"
                | "SetUp"
        );
        if !known {
            other.insert(key.clone(), value.clone());
        }
    }
    let ply_count = tree.mainline().len() as i64;
    Some(NormalizedGame {
        id,
        fen: header("FEN").unwrap_or(START_FEN).to_owned(),
        event: header("Event").unwrap_or("").to_owned(),
        site: header("Site").unwrap_or("").to_owned(),
        date: Some(header("Date").unwrap_or("").to_owned()),
        time: header("UTCTime").map(str::to_owned),
        round: Some(header("Round").unwrap_or("?").to_owned()),
        white: header("White").unwrap_or("?").to_owned(),
        white_elo: parse_rating_tag(header("WhiteElo")),
        black: header("Black").unwrap_or("?").to_owned(),
        black_elo: parse_rating_tag(header("BlackElo")),
        result: valid_outcome(header("Result")),
        ply_count: Some(ply_count),
        moves: pgn.to_owned(),
        time_control: header("TimeControl").map(str::to_owned),
        other: if other.is_empty() { None } else { Some(other) },
    })
}

/// Port of `convertToNormalized`: fetches each game PGN and keeps successful
/// parses (ids are the original index, matching `Promise.allSettled`).
pub async fn convert_to_normalized(
    transport: &dyn HttpTransport,
    games: &[PositionGame],
) -> Vec<NormalizedGame> {
    let mut out = Vec::new();
    for (index, game) in games.iter().enumerate() {
        let Ok(pgn) = get_lichess_game(transport, &game.id).await else {
            continue;
        };
        if let Some(normalized) = normalize_game_from_pgn(&pgn, index as i64) {
            out.push(normalized);
        }
    }
    out
}

// ----------------------------------------------------------------- tablebase

pub fn tablebase_url(fen: &str) -> String {
    // v0.3.3 interpolates the FEN directly (`${tablebaseURL}/standard?fen=${fen}`).
    format!("{LICHESS_TABLEBASE_BASE}/standard?fen={fen}")
}

pub async fn get_tablebase_info(
    transport: &dyn HttpTransport,
    fen: &str,
) -> Result<TablebaseData, OnlineError> {
    let url = tablebase_url(fen);
    let request = crate::http::HttpRequest::get(Service::LichessTablebase, url.clone())
        .with_headers(api_headers(&[]));
    let response = transport.send(request).await?;
    if !response.is_success() {
        return Err(OnlineError::TablebaseUnavailable {
            fen: fen.to_owned(),
        });
    }
    response.json::<TablebaseData>().map_err(|error| OnlineError::Decode {
        service: Service::LichessTablebase,
        url,
        message: error.to_string(),
    })
}

// ---------------------------------------------------------------------- FIDE

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FideId {
    Int(i64),
    Str(String),
    #[default]
    Empty,
}

impl std::fmt::Display for FideId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Int(value) => write!(f, "{value}"),
            Self::Str(value) => f.write_str(value),
            Self::Empty => f.write_str(""),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FideRating {
    Int(i64),
    Float(f64),
    Text(String),
    Bool(bool),
    Null,
}

impl Default for FideRating {
    fn default() -> Self {
        Self::Null
    }
}

impl FideRating {
    pub fn is_rated(&self) -> bool {
        match self {
            Self::Int(value) => *value != 0,
            Self::Float(value) => *value != 0.0 && value.is_finite(),
            Self::Text(value) => !value.is_empty(),
            Self::Bool(value) => *value,
            Self::Null => false,
        }
    }

    pub fn display(&self) -> Option<String> {
        if !self.is_rated() {
            return None;
        }
        Some(match self {
            Self::Int(value) => value.to_string(),
            Self::Float(value) => value.to_string(),
            Self::Text(value) => value.clone(),
            Self::Bool(value) => value.to_string(),
            Self::Null => return None,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FidePhoto {
    #[serde(default)]
    pub small: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FidePlayer {
    #[serde(default)]
    pub id: FideId,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub federation: Option<String>,
    #[serde(default)]
    pub year: Option<i64>,
    #[serde(default)]
    pub standard: FideRating,
    #[serde(default)]
    pub rapid: FideRating,
    #[serde(default)]
    pub blitz: FideRating,
    #[serde(default)]
    pub photo: Option<FidePhoto>,
}

pub fn normalize_fide_name(name: &str) -> String {
    let collapsed = name.trim().split_whitespace().collect::<Vec<_>>().join(" ");
    let mut normalized = String::with_capacity(collapsed.len());
    let mut previous_comma = false;
    for ch in collapsed.chars() {
        if ch == ',' {
            if normalized.ends_with(' ') {
                normalized.pop();
            }
            normalized.push(',');
            previous_comma = true;
            continue;
        }
        if previous_comma && ch == ' ' {
            continue;
        }
        previous_comma = false;
        normalized.push(ch);
    }
    normalized.to_lowercase()
}

/// Port of `fideMatch.ts::isMatchingFidePlayer`.
pub fn is_matching_fide_player(query: &str, player: Option<&FidePlayer>) -> bool {
    let Some(player) = player else {
        return false;
    };
    let trimmed = query.trim();
    if !trimmed.is_empty() && trimmed.chars().all(|ch| ch.is_ascii_digit()) {
        return player.id.to_string() == trimmed;
    }
    !player.name.is_empty() && normalize_fide_name(&player.name) == normalize_fide_name(trimmed)
}

/// Port of `getFidePlayer`: numeric queries hit `/fide/player/{id}`, other
/// queries hit `/fide/player?q=...` and take the first array item.
pub async fn get_fide_player(
    transport: &dyn HttpTransport,
    query: &str,
) -> Result<FidePlayer, OnlineError> {
    let accept = [("Accept", "application/json")];
    if is_js_number(query) {
        let url = format!("{LICHESS_API_BASE}/fide/player/{query}");
        let request = crate::http::HttpRequest::get(Service::Lichess, url.clone())
            .with_headers(api_headers(&accept));
        let response = transport.send(request).await?;
        if response.is_success() {
            return response.json::<FidePlayer>().map_err(|error| OnlineError::Decode {
                service: Service::Lichess,
                url,
                message: error.to_string(),
            });
        }
    } else {
        let url = format!("{LICHESS_API_BASE}/fide/player?q={query}");
        let request = crate::http::HttpRequest::get(Service::Lichess, url.clone())
            .with_headers(api_headers(&accept));
        let response = transport.send(request).await?;
        if response.is_success() {
            let players: Vec<FidePlayer> =
                response.json().map_err(|error| OnlineError::Decode {
                    service: Service::Lichess,
                    url,
                    message: error.to_string(),
                })?;
            return players
                .into_iter()
                .next()
                .ok_or(OnlineError::PlayerNotFound);
        }
    }
    Err(OnlineError::PlayerNotFound)
}

// --------------------------------------------------------------- import URL

/// Port of `src/utils/import.ts::getGameFromUrl` for Lichess URLs (Chess.com
/// is delegated to `chesscom::get_chesscom_game`).
pub async fn get_game_from_url(
    transport: &dyn HttpTransport,
    url: &str,
) -> Result<String, OnlineError> {
    if url.to_ascii_lowercase().contains("chess.com") {
        return crate::chesscom::get_chesscom_game(transport, url).await;
    }
    if url.to_ascii_lowercase().contains("lichess.org") {
        let parsed = parse_http_url(url).ok_or(OnlineError::LichessInvalidGameUrl)?;
        let excluded = ["game", "export", "white", "black"];
        let game_id = parsed
            .path
            .split('/')
            .find(|segment| !segment.is_empty() && !excluded.contains(segment))
            .ok_or(OnlineError::LichessInvalidGameUrl)?;
        return get_lichess_game(transport, game_id).await;
    }
    Err(OnlineError::UnsupportedImportUrl {
        url: url.to_owned(),
    })
}

/// Builds a FIDE/lichess profile URL helper used by the UI's FideInfo link.
pub fn fide_profile_url(id: &FideId) -> Option<String> {
    match id {
        FideId::Empty => None,
        other => Some(format!("https://ratings.fide.com/profile/{other}")),
    }
}

pub fn percent_encode_query(value: &str) -> String {
    encode_uri_component(value)
}

pub fn encode_fen_form(fen: &str) -> String {
    form_url_encode(fen)
}

pub fn empty_cancel_token() -> CancelToken {
    CancelToken::new()
}

pub fn response_json<T: serde::de::DeserializeOwned>(
    response: &HttpResponse,
    service: Service,
    url: &str,
) -> Result<T, OnlineError> {
    response.json().map_err(|error| OnlineError::Decode {
        service,
        url: url.to_owned(),
        message: error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{BoxFuture, DownloadRequest, DownloadSummary, HttpRequest, HttpResponse};
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeTransport {
        responses: Mutex<Vec<Result<HttpResponse, OnlineError>>>,
        requests: Mutex<Vec<HttpRequest>>,
    }

    impl FakeTransport {
        fn push(&self, response: Result<HttpResponse, OnlineError>) {
            self.responses.lock().unwrap().push(response);
        }
        fn push_json(&self, body: &str) {
            self.push(Ok(HttpResponse {
                service: Service::Other,
                status: 200,
                status_text: "OK".to_owned(),
                url: "https://example.test".to_owned(),
                headers: Vec::new(),
                body: body.as_bytes().to_vec(),
            }));
        }
        fn requests(&self) -> Vec<HttpRequest> {
            self.requests.lock().unwrap().clone()
        }
    }

    impl HttpTransport for FakeTransport {
        fn send<'a>(&'a self, request: HttpRequest) -> BoxFuture<'a, Result<HttpResponse, OnlineError>> {
            Box::pin(async move {
                self.requests.lock().unwrap().push(request);
                self.responses
                    .lock()
                    .unwrap()
                    .remove(0)
            })
        }
        fn download<'a>(
            &'a self,
            _request: DownloadRequest,
            _sink: crate::http::ChunkSink<'a>,
        ) -> BoxFuture<'a, Result<DownloadSummary, OnlineError>> {
            Box::pin(async { Err(OnlineError::InvalidResponse { detail: "unused".into() }) })
        }
    }

    fn sample_account() -> &'static str {
        r#"{
            "id":"alice","username":"alice","createdAt":1,"disabled":false,"tosViolation":false,
            "profile":{"country":"US","location":"","bio":"","firstName":"","lastName":"","fideRating":0,"uscfRating":0,"ecfRating":0,"links":""},
            "seenAt":2,"patron":false,"verified":true,
            "playTime":{"total":10,"tv":2},
            "perfs":{"bullet":{"games":3,"rating":2000,"rd":50,"prog":25,"prov":false},"blitz":{"games":7,"rating":1800,"rd":60,"prog":-5,"prov":false}},
            "title":"GM","url":"https://lichess.org/@/alice","playing":"","completionRate":99,
            "count":{"all":10,"rated":10,"ai":0,"draw":1,"drawH":1,"loss":2,"lossH":2,"win":7,"winH":7,"bookmark":0,"playing":0,"import":0,"me":0},
            "streaming":false,"followable":true,"following":false,"blocking":false,"followsYou":false
        }"#
    }

    #[test]
    fn account_json_fields_and_stats_match() {
        let account: LichessAccount = serde_json::from_str(sample_account()).unwrap();
        assert_eq!(account.username, "alice");
        assert_eq!(account.tos_violation, false);
        assert_eq!(account.play_time.total, 10);
        assert_eq!(account.count.win_h, 7);
        assert_eq!(account.total_games(), 10);
        let stats = account.rating_stats();
        assert_eq!(stats[0].label, "bullet");
        assert_eq!(stats[0].value, 2000);
        assert_eq!(stats[0].diff, 25);
        assert_eq!(stats[1].label, "blitz");
        assert_eq!(stats[1].diff, -5);
    }

    #[test]
    fn account_url_and_headers_match_source() {
        let token = SecretString::new("secret");
        assert_eq!(
            lichess_account_url(Some(token.expose_secret()), Some("ignored")),
            "https://lichess.org/api/account"
        );
        assert_eq!(
            lichess_account_url(None, Some("alice")),
            "https://lichess.org/api/user/alice"
        );
    }

    #[tokio::test]
    async fn fetches_account_with_bearer_or_username() {
        let transport = FakeTransport::default();
        transport.push_json(sample_account());
        let token = SecretString::new("tok");
        let account = get_lichess_account(&transport, Some(&token), Some("alice"))
            .await
            .unwrap();
        assert_eq!(account.id, "alice");
        let requests = transport.requests();
        assert_eq!(requests[0].url, "https://lichess.org/api/account");
        assert!(requests[0]
            .headers
            .iter()
            .any(|(name, value)| name == "Authorization" && value == "Bearer tok"));
        assert!(requests[0]
            .headers
            .iter()
            .any(|(name, value)| name == "User-Agent" && value.starts_with("Chess")));

        transport.push_json(sample_account());
        get_lichess_account(&transport, None, Some("alice")).await.unwrap();
        assert_eq!(transport.requests()[1].url, "https://lichess.org/api/user/alice");
    }

    #[tokio::test]
    async fn account_not_found_is_typed() {
        let transport = FakeTransport::default();
        transport.push(Ok(HttpResponse {
            service: Service::Lichess,
            status: 404,
            status_text: "Not Found".to_owned(),
            url: "https://lichess.org/api/user/nobody".to_owned(),
            headers: Vec::new(),
            body: Vec::new(),
        }));
        let error = get_lichess_account(&transport, None, Some("nobody"))
            .await
            .unwrap_err();
        assert!(matches!(error, OnlineError::LichessAccountUnavailable { .. }));
        assert_eq!(error.key(), keys::ERR_LICHESS_ACCOUNT_FETCH);
    }

    #[test]
    fn cloud_eval_url_encodes_fen_and_cache_bounds() {
        let url = cloud_eval_url("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1", 3);
        assert!(url.contains("fen=rnbqkbnr%2Fpppppppp%2F8%2F8%2F8%2F8%2FPPPPPPPP%2FRNBQKBNR+w+KQkq+-+0+1"));
        assert!(url.ends_with("&multiPv=3"));
        let cache = CloudEvalCache::new(2);
        cache.insert(
            "a".into(),
            LichessCloudData {
                fen: String::new(),
                knodes: 0,
                depth: 0,
                pvs: Vec::new(),
            },
        );
        cache.insert(
            "b".into(),
            LichessCloudData {
                fen: String::new(),
                knodes: 0,
                depth: 0,
                pvs: Vec::new(),
            },
        );
        cache.insert(
            "c".into(),
            LichessCloudData {
                fen: String::new(),
                knodes: 0,
                depth: 0,
                pvs: Vec::new(),
            },
        );
        assert!(cache.get("a").is_none());
        assert_eq!(cache.len(), 2);
    }

    #[tokio::test]
    async fn cloud_eval_best_moves_converts_pv_san_and_uci() {
        let transport = FakeTransport::default();
        transport.push_json(
            r#"{"fen":"start","knodes":2,"depth":15,"pvs":[{"cp":30,"moves":"e2e4 e7e5 g1f3"},{"mate":3,"moves":"e2e4"}]}"#,
        );
        let cache = CloudEvalCache::default();
        let result = get_cloud_best_moves(
            &transport,
            &cache,
            START_FEN,
            &[],
            &[EngineOptionPair {
                name: "MultiPV".into(),
                value: "2".into(),
            }],
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(result.progress, 100);
        assert_eq!(result.lines.len(), 2);
        assert_eq!(
            result.lines[0].san_moves,
            vec!["e4".to_owned(), "e5".to_owned(), "Nf3".to_owned()]
        );
        assert_eq!(
            result.lines[0].uci_moves,
            vec!["e2e4".to_owned(), "e7e5".to_owned(), "g1f3".to_owned()]
        );
        assert_eq!(result.lines[0].nodes, 2000);
        assert_eq!(result.lines[0].depth, 15);
        assert_eq!(result.lines[0].score.value, ScoreValue::Cp { value: 30 });
        assert_eq!(result.lines[1].score.value, ScoreValue::Mate { value: 3 });
    }

    #[test]
    fn normalizes_pgn_headers_like_parse_pgn() {
        let pgn = "[Event \"Test\"]\n[Site \"?\" ]\n";
        let _ = pgn;
        let game = "[Event \"Test\"]\n[Site \"https://x\"]\n[Date \"2020.01.01\"]\n[Round \"1\"]\n[White \"A\"]\n[Black \"B\"]\n[Result \"1-0\"]\n[WhiteElo \"2100\"]\n[BlackElo \"?\"]\n\n1. e4 e5 2. Nf3 1-0";
        let normalized = normalize_game_from_pgn(game, 4).unwrap();
        assert_eq!(normalized.id, 4);
        assert_eq!(normalized.event, "Test");
        assert_eq!(normalized.white_elo, Some(2100));
        assert_eq!(normalized.black_elo, Some(0));
        assert_eq!(normalized.ply_count, Some(3));
        assert_eq!(normalized.result, "1-0");
    }

    #[test]
    fn parses_tablebase_and_fide_shapes() {
        let tablebase: TablebaseData = serde_json::from_str(
            r#"{"checkmate":false,"stalemate":false,"variant_win":false,"variant_loss":false,"insufficient_material":false,"dtz":1,"precise_dtz":2,"dtm":3,"category":"win","moves":[{"uci":"a1a2","san":"Ka2","zeroing":false,"checkmate":false,"stalemate":false,"variant_win":false,"variant_loss":false,"insufficient_material":false,"dtz":1,"precise_dtz":2,"dtm":3,"category":"loss"}]}"#,
        )
        .unwrap();
        assert_eq!(tablebase.moves[0].san, "Ka2");
        assert_eq!(tablebase.category, TablebaseCategory::Win);
        let player: FidePlayer = serde_json::from_str(
            r#"{"id":123,"name":"Carlsen, Magnus","title":"GM","federation":"NOR","year":1990,"standard":2850,"rapid":2800,"blitz":2900,"photo":{"small":"https://x.jpg"}}"#,
        )
        .unwrap();
        assert_eq!(player.id.to_string(), "123");
        assert!(FideRating::Int(2850).is_rated());
        assert!(FideRating::Int(0).display().is_none());
        assert!(is_matching_fide_player("Carlsen,  Magnus", Some(&player)));
        assert!(is_matching_fide_player("123", Some(&player)));
        assert!(!is_matching_fide_player("Carlsen", Some(&player)));
    }

    #[tokio::test]
    async fn game_from_url_extracts_lichess_id() {
        let transport = FakeTransport::default();
        transport.push(Ok(HttpResponse {
            service: Service::Lichess,
            status: 200,
            status_text: "OK".to_owned(),
            url: "https://lichess.org/game/export/abcdefgh?clocks=true".to_owned(),
            headers: Vec::new(),
            body: b"[Event \"x\"]\n\n1. e4 *".to_vec(),
        }));
        let pgn = get_game_from_url(&transport, "https://lichess.org/abcdefgh/black")
            .await
            .unwrap();
        assert!(pgn.contains("1. e4"));
        assert_eq!(
            transport.requests()[0].url,
            "https://lichess.org/game/export/abcdefgh?clocks=true"
        );
    }
}
