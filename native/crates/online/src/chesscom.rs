//! Chess.com account stats, game archives/download, game import and TCN
//! decoding ported from `src/utils/chess.com/api.tsx` and `tcn.ts` (v0.3.3).

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use chess_core::{Color, GamePosition, Role, Square, Variant};
use serde::{Deserialize, Serialize};

use crate::download_options::{
    chess_com_game_matches, ensure_variant_tag, is_download_options_valid, ChessComGameMeta,
    DownloadOptions,
};
use crate::error::{OnlineError, Service};
use crate::http::{api_headers, CancelToken, HttpRequest, HttpTransport};
use crate::util::{parse_http_url, year_month_from_epoch_ms};

pub const CHESSCOM_API_BASE: &str = "https://api.chess.com";
pub const CHESSCOM_CALLBACK_BASE: &str = "https://www.chess.com/callback";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ChessComPerfLast {
    #[serde(default)]
    pub rating: i64,
    #[serde(default)]
    pub date: i64,
    #[serde(default)]
    pub rd: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChessComPerfRecord {
    #[serde(default)]
    pub win: i64,
    #[serde(default)]
    pub loss: i64,
    #[serde(default)]
    pub draw: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ChessComPerf {
    pub last: ChessComPerfLast,
    pub record: ChessComPerfRecord,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ChessComStats {
    #[serde(default)]
    pub chess_daily: Option<ChessComPerf>,
    #[serde(default)]
    pub chess_rapid: Option<ChessComPerf>,
    #[serde(default)]
    pub chess_blitz: Option<ChessComPerf>,
    #[serde(default)]
    pub chess_bullet: Option<ChessComPerf>,
}

impl ChessComStats {
    /// Sum of wins/losses/draws across every present perf (AccountCards.tsx).
    pub fn total_games(&self) -> i64 {
        [
            self.chess_bullet.as_ref(),
            self.chess_blitz.as_ref(),
            self.chess_rapid.as_ref(),
            self.chess_daily.as_ref(),
        ]
        .into_iter()
        .flatten()
        .map(|perf| perf.record.win + perf.record.loss + perf.record.draw)
        .sum()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChessComStat {
    pub value: i64,
    pub label: String,
}

/// `getStats` in `chess.com/api.tsx`: Bullet, Blitz, Rapid, Daily.
pub fn get_stats(stats: &ChessComStats) -> Vec<ChessComStat> {
    let mut out = Vec::new();
    if let Some(perf) = &stats.chess_bullet {
        out.push(ChessComStat {
            value: perf.last.rating,
            label: "Bullet".to_owned(),
        });
    }
    if let Some(perf) = &stats.chess_blitz {
        out.push(ChessComStat {
            value: perf.last.rating,
            label: "Blitz".to_owned(),
        });
    }
    if let Some(perf) = &stats.chess_rapid {
        out.push(ChessComStat {
            value: perf.last.rating,
            label: "Rapid".to_owned(),
        });
    }
    if let Some(perf) = &stats.chess_daily {
        out.push(ChessComStat {
            value: perf.last.rating,
            label: "Daily".to_owned(),
        });
    }
    out
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChessComPlayer {
    #[serde(default)]
    pub rating: i64,
    #[serde(default)]
    pub result: String,
    #[serde(default)]
    pub username: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChessComGame {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub pgn: Option<String>,
    #[serde(default)]
    pub time_control: String,
    #[serde(default)]
    pub time_class: Option<String>,
    #[serde(default)]
    pub end_time: i64,
    #[serde(default)]
    pub rated: bool,
    #[serde(default)]
    pub initial_setup: String,
    #[serde(default)]
    pub fen: String,
    #[serde(default)]
    pub rules: String,
    #[serde(default)]
    pub white: ChessComPlayer,
    #[serde(default)]
    pub black: ChessComPlayer,
}

impl ChessComGame {
    pub fn meta(&self) -> ChessComGameMeta {
        ChessComGameMeta {
            rules: self.rules.clone(),
            time_class: self.time_class.clone(),
            rated: self.rated,
            end_time: self.end_time,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChessComArchive {
    #[serde(default)]
    pub archives: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChessComGames {
    #[serde(default)]
    pub games: Vec<ChessComGame>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ChessComHeaderValue {
    String(String),
    Int(i64),
    Float(f64),
}

impl ChessComHeaderValue {
    pub fn to_header_string(&self) -> String {
        match self {
            Self::String(value) => value.clone(),
            Self::Int(value) => value.to_string(),
            Self::Float(value) => {
                if value.fract() == 0.0 {
                    format!("{:.1}", value)
                } else {
                    value.to_string()
                }
            }
        }
    }
}

impl<'de> Deserialize<'de> for ChessComHeaderValue {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            String(String),
            Int(i64),
            Float(f64),
            Bool(bool),
        }
        match Raw::deserialize(deserializer)? {
            Raw::String(value) => Ok(Self::String(value)),
            Raw::Int(value) => Ok(Self::Int(value)),
            Raw::Float(value) => Ok(Self::Float(value)),
            Raw::Bool(value) => Ok(Self::String(value.to_string())),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChessComGameData {
    pub move_list: String,
    pub pgn_headers: BTreeMap<String, ChessComHeaderValue>,
}

#[derive(Clone, Debug, Deserialize)]
struct ChessComGameEnvelope {
    game: ChessComGameData,
}

impl<'de> Deserialize<'de> for ChessComGameData {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct Raw {
            #[serde(rename = "moveList")]
            move_list: String,
            #[serde(rename = "pgnHeaders")]
            pgn_headers: BTreeMap<String, ChessComHeaderValue>,
        }
        let raw = Raw::deserialize(deserializer)?;
        Ok(Self {
            move_list: raw.move_list,
            pgn_headers: raw.pgn_headers,
        })
    }
}

pub fn chesscom_account_url(player: &str) -> String {
    format!("{CHESSCOM_API_BASE}/pub/player/{}/stats", player.to_lowercase())
}

/// Fetches Chess.com stats; non-OK and invalid-schema responses are typed.
pub async fn get_chesscom_account(
    transport: &dyn HttpTransport,
    player: &str,
) -> Result<ChessComStats, OnlineError> {
    let url = chesscom_account_url(player);
    let request = HttpRequest::get(Service::ChessCom, url).with_headers(api_headers(&[]));
    let response = transport.send(request).await?;
    if !response.is_success() {
        return Err(OnlineError::ChessComAccountUnavailable {
            player: player.to_owned(),
            status: Some(response.status),
            url: response.url,
        });
    }
    let value: serde_json::Value = response.json().map_err(|error| {
        OnlineError::ChessComAccountInvalid {
            player: player.to_owned(),
            status: Some(response.status),
            url: response.url.clone(),
            detail: error.to_string(),
        }
    })?;
    if !value.is_object() {
        return Err(OnlineError::ChessComAccountInvalid {
            player: player.to_owned(),
            status: Some(response.status),
            url: response.url,
            detail: "expected a JSON object".to_owned(),
        });
    }
    serde_json::from_value::<ChessComStats>(value).map_err(|error| {
        OnlineError::ChessComAccountInvalid {
            player: player.to_owned(),
            status: Some(response.status),
            url: response.url,
            detail: error.to_string(),
        }
    })
}

/// v0.3.3 `getChessComAccount` returns `null` on HTTP/schema failure.
pub async fn get_chesscom_account_opt(
    transport: &dyn HttpTransport,
    player: &str,
) -> Result<Option<ChessComStats>, OnlineError> {
    match get_chesscom_account(transport, player).await {
        Ok(stats) => Ok(Some(stats)),
        Err(OnlineError::ChessComAccountUnavailable { .. })
        | Err(OnlineError::ChessComAccountInvalid { .. }) => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn chesscom_archives_url(player: &str) -> String {
    format!("{CHESSCOM_API_BASE}/pub/player/{player}/games/archives")
}

pub async fn get_game_archives(
    transport: &dyn HttpTransport,
    player: &str,
) -> Result<ChessComArchive, OnlineError> {
    let url = chesscom_archives_url(player);
    let request = HttpRequest::get(Service::ChessCom, url.clone()).with_headers(api_headers(&[]));
    let response = transport.send(request).await?;
    if !response.is_success() {
        return Err(OnlineError::ChessComGamesUnavailable {
            player: player.to_owned(),
            archive: "archives".to_owned(),
            status: Some(response.status),
            url: response.url,
        });
    }
    response.json::<ChessComArchive>().map_err(|error| OnlineError::Decode {
        service: Service::ChessCom,
        url,
        message: error.to_string(),
    })
}

fn parse_archive_month(url: &str) -> Option<(i64, u32)> {
    let segments: Vec<&str> = url.split('/').filter(|segment| !segment.is_empty()).collect();
    if segments.len() < 2 {
        return None;
    }
    let year = segments[segments.len() - 2].parse::<i64>().ok()?;
    let month = segments[segments.len() - 1].parse::<u32>().ok()?;
    if !(1..=12).contains(&month) {
        return None;
    }
    Some((year, month))
}

/// Filters archive URLs by month, matching `downloadChessCom` in v0.3.3.
pub fn filter_chesscom_archives(
    archives: &[String],
    since: Option<i64>,
    until: Option<i64>,
) -> Vec<String> {
    let first_month = since.map(year_month_from_epoch_ms);
    let last_month = until.map(year_month_from_epoch_ms);
    archives
        .iter()
        .filter(|archive| {
            let Some((year, month)) = parse_archive_month(archive) else {
                // Invalid Date in JS compares false to both bounds -> kept.
                return true;
            };
            let date = (year, month);
            if first_month.is_some_and(|first| date < first) {
                return false;
            }
            if last_month.is_some_and(|last| date > last) {
                return false;
            }
            true
        })
        .cloned()
        .collect()
}

pub fn chesscom_download_path(player: &str) -> String {
    format!("{player}_chesscom.pgn")
}

/// Core archive download loop. `write` receives each filtered archive's PGN
/// block (`pgns.join("\n")`), appended in order; callers truncate the target
/// file first, matching `writeTextFile(file, "", { append: false })`.
pub async fn download_chesscom_games(
    transport: &dyn HttpTransport,
    player: &str,
    options: &DownloadOptions,
    write: &mut (dyn FnMut(&str) -> Result<(), OnlineError> + Send),
    progress: &mut (dyn FnMut(f32) + Send),
    cancel: &CancelToken,
) -> Result<usize, OnlineError> {
    if !is_download_options_valid(options) {
        return Err(OnlineError::InvalidDownloadOptions);
    }
    let archives = get_game_archives(transport, player).await?;
    let filtered = filter_chesscom_archives(&archives.archives, options.since, options.until);
    let total = filtered.len() as f32;
    let mut written_games = 0usize;
    for (index, archive) in filtered.iter().enumerate() {
        cancel.check(archive)?;
        let request = HttpRequest::get(Service::ChessCom, archive.clone())
            .with_headers(api_headers(&[]));
        let response = transport.send(request).await?;
        if !response.is_success() {
            return Err(OnlineError::ChessComGamesUnavailable {
                player: player.to_owned(),
                archive: archive.clone(),
                status: Some(response.status),
                url: response.url,
            });
        }
        let games: ChessComGames = response.json().map_err(|_| {
            OnlineError::ChessComGamesUnavailable {
                player: player.to_owned(),
                archive: archive.clone(),
                status: Some(response.status),
                url: response.url.clone(),
            }
        })?;
        let pgns: Vec<String> = games
            .games
            .iter()
            .filter(|game| chess_com_game_matches(&game.meta(), options))
            .filter_map(|game| ensure_variant_tag(game.pgn.as_deref(), &game.rules))
            .collect();
        written_games += pgns.len();
        write(&pgns.join("\n"))?;
        if total > 0.0 {
            progress((index as f32 / total) * 100.0);
        }
    }
    progress(100.0);
    Ok(written_games)
}

/// File-writing wrapper used by the AccountCard download flow.
pub async fn download_chesscom_to_file(
    transport: &dyn HttpTransport,
    player: &str,
    options: &DownloadOptions,
    path: &Path,
    progress: &mut (dyn FnMut(f32) + Send),
    cancel: &CancelToken,
) -> Result<usize, OnlineError> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|error| OnlineError::Io {
            path: Some(parent.to_path_buf()),
            message: error.to_string(),
        })?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(path)
        .map_err(|error| OnlineError::Io {
            path: Some(path.to_path_buf()),
            message: error.to_string(),
        })?;
    let count = download_chesscom_games(
        transport,
        player,
        options,
        &mut |block| {
            file.write_all(block.as_bytes()).map_err(|error| OnlineError::Io {
                path: Some(path.to_path_buf()),
                message: error.to_string(),
            })
        },
        progress,
        cancel,
    )
    .await?;
    file.sync_all().map_err(|error| OnlineError::Io {
        path: Some(path.to_path_buf()),
        message: error.to_string(),
    })?;
    Ok(count)
}

// ------------------------------------------------------------------ TCN game

const PIECE_ENCODING: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!?{~}(^)[_]@#$,./&-*++=";
const TCN_PROMOTIONS: [Role; 6] = [
    Role::Queen,
    Role::Knight,
    Role::Rook,
    Role::Bishop,
    Role::King,
    Role::Pawn,
];

/// Decodes a Chess.com TCN move chunk into `(from, to, promotion)`.
/// Mirrors `decodeTCN` in `src/utils/chess.com/tcn.ts`.
pub fn decode_tcn(move_code: &str) -> Result<(Square, Square, Option<Role>), String> {
    if move_code.len() < 2 {
        return Err("TCN move is shorter than 2 characters".to_owned());
    }
    // The JS implementation reuses one object and returns decodedMoves[0];
    // every normal caller passes 2-character chunks. For compatibility decode
    // pairs left to right and keep the last pair like the shared-object loop.
    let bytes = move_code.as_bytes();
    let mut result = None;
    let mut index = 0usize;
    while index + 1 < bytes.len() {
        let first_char = bytes[index] as char;
        let second_char = bytes[index + 1] as char;
        let piece_index1 = PIECE_ENCODING
            .find(first_char)
            .ok_or_else(|| format!("invalid TCN character {first_char:?}"))?
            as i32;
        let mut piece_index2 = PIECE_ENCODING
            .find(second_char)
            .map(|value| value as i32)
            .ok_or_else(|| format!("invalid TCN character {second_char:?}"))?;
        if piece_index1 < 0 || piece_index1 > 63 {
            return Err("invalid TCN from square".to_owned());
        }
        let mut promotion = None;
        if piece_index2 > 63 {
            let promotion_index = ((piece_index2 - 64) / 3) as usize;
            if promotion_index >= TCN_PROMOTIONS.len() {
                return Err("invalid TCN promotion".to_owned());
            }
            promotion = Some(TCN_PROMOTIONS[promotion_index]);
            let new_index = piece_index1
                + if piece_index1 < 16 { -8 } else { 8 }
                + ((piece_index2 - 1) % 3)
                - 1;
            piece_index2 = new_index;
        }
        if !(0..64).contains(&piece_index2) {
            return Err("invalid TCN to square".to_owned());
        }
        result = Some((
            Square::new(piece_index1 as u32),
            Square::new(piece_index2 as u32),
            promotion,
        ));
        index += 2;
    }
    result.ok_or_else(|| "no TCN move".to_owned())
}

fn tcn_to_uci(from: Square, to: Square, promotion: Option<Role>) -> String {
    let mut uci = format!("{from}{to}");
    if let Some(role) = promotion {
        uci.push(role.char());
    }
    uci
}

fn push_pgn_header(out: &mut String, key: &str, value: &str) {
    out.push('[');
    out.push_str(key);
    out.push_str(" \"");
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            other => out.push(other),
        }
    }
    out.push_str("\"]\n");
}

/// Builds a PGN from the Chess.com callback payload (`moveList` TCN +
/// `pgnHeaders`), matching `getChesscomGame`.
pub fn chesscom_game_to_pgn(
    url: &str,
    game: &ChessComGameData,
) -> Result<String, OnlineError> {
    if game.move_list.is_empty() {
        return Ok(String::new());
    }
    let mut headers: BTreeMap<String, String> = game
        .pgn_headers
        .iter()
        .map(|(key, value)| (key.clone(), value.to_header_string()))
        .collect();
    headers
        .entry("Result".to_owned())
        .or_insert_with(|| "*".to_owned());
    let mut pos = GamePosition::start(Variant::Standard);
    let mut sans = Vec::new();
    let bytes = game.move_list.as_bytes();
    let mut offset = 0usize;
    while offset < bytes.len() {
        let end = (offset + 2).min(bytes.len());
        let chunk = std::str::from_utf8(&bytes[offset..end]).map_err(|error| {
            OnlineError::ChessComGameDecode {
                url: url.to_owned(),
                detail: error.to_string(),
            }
        })?;
        let (from, to, promotion) =
            decode_tcn(chunk).map_err(|detail| OnlineError::ChessComGameDecode {
                url: url.to_owned(),
                detail,
            })?;
        let uci = tcn_to_uci(from, to, promotion);
        let san = pos.play_uci_and_san(&uci).map_err(|error| {
            OnlineError::ChessComGameDecode {
                url: url.to_owned(),
                detail: error.to_string(),
            }
        })?;
        sans.push(san);
        offset = end;
    }
    let result = headers
        .get("Result")
        .cloned()
        .unwrap_or_else(|| "*".to_owned());
    let mut out = String::new();
    for (key, value) in &headers {
        push_pgn_header(&mut out, key, value);
    }
    out.push('\n');
    let mut tokens: Vec<String> = Vec::new();
    for (index, san) in sans.iter().enumerate() {
        if index % 2 == 0 {
            tokens.push(format!("{}. {}", index / 2 + 1, san));
        } else {
            tokens.push(san.clone());
        }
    }
    tokens.push(result);
    out.push_str(&tokens.join(" "));
    out.push('\n');
    Ok(out)
}

/// Extracts `(live|daily, game id)` using the v0.3.3 regex behaviour.
pub fn parse_chesscom_game_url(game_url: &str) -> Result<(String, String), OnlineError> {
    let Some(index) = game_url.rfind("/game/") else {
        if game_url.contains("chess.com/events") {
            return Err(OnlineError::ChessComEventUrl {
                url: game_url.to_owned(),
            });
        }
        return Err(OnlineError::ChessComUnsupportedUrl {
            url: game_url.to_owned(),
        });
    };
    let rest = &game_url[index + "/game/".len()..];
    let (game_type, rest) = if let Some(rest) = rest.strip_prefix("live/") {
        ("live", rest)
    } else if let Some(rest) = rest.strip_prefix("daily/") {
        ("daily", rest)
    } else {
        ("live", rest)
    };
    let digits: String = rest.chars().take_while(|ch| ch.is_ascii_digit()).collect();
    if digits.is_empty() {
        if game_url.contains("chess.com/events") {
            return Err(OnlineError::ChessComEventUrl {
                url: game_url.to_owned(),
            });
        }
        return Err(OnlineError::ChessComUnsupportedUrl {
            url: game_url.to_owned(),
        });
    }
    Ok((game_type.to_owned(), digits))
}

pub fn chesscom_callback_url(game_type: &str, game_id: &str) -> String {
    format!("{CHESSCOM_CALLBACK_BASE}/{game_type}/game/{game_id}")
}

/// Fetches and converts a Chess.com game URL to PGN. Mirrors
/// `getChesscomGame`, returning typed errors instead of `null` notifications.
pub async fn get_chesscom_game(
    transport: &dyn HttpTransport,
    game_url: &str,
) -> Result<String, OnlineError> {
    let (game_type, game_id) = parse_chesscom_game_url(game_url)?;
    let url = chesscom_callback_url(&game_type, &game_id);
    let request = HttpRequest::get(Service::ChessComCallback, url).with_headers(api_headers(&[]));
    let response = transport.send(request).await?;
    if !response.is_success() {
        return Err(OnlineError::ChessComGameUnavailable {
            url: game_url.to_owned(),
            response_url: response.url,
            status: Some(response.status),
        });
    }
    let envelope: ChessComGameEnvelope =
        serde_json::from_slice(&response.body).map_err(|error| {
            OnlineError::ChessComGameInvalid {
                url: game_url.to_owned(),
                status: Some(response.status),
                response_url: response.url.clone(),
                detail: error.to_string(),
            }
        })?;
    chesscom_game_to_pgn(game_url, &envelope.game)
}

pub fn chesscom_game_url_from_url(raw: &str) -> Option<SimpleGameUrl> {
    let parsed = parse_http_url(raw)?;
    if !parsed.host.ends_with("chess.com") {
        return None;
    }
    Some(SimpleGameUrl {
        host: parsed.host,
        path: parsed.path,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimpleGameUrl {
    pub host: String,
    pub path: String,
}

pub fn is_chesscom_event_url(url: &str) -> bool {
    url.contains("chess.com/events")
}

/// Uses the same color constants as `pgn_headers` for tests/UI mapping.
pub fn side_label(color: Color) -> &'static str {
    match color {
        Color::White => "white",
        Color::Black => "black",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{BoxFuture, DownloadRequest, DownloadSummary, HttpResponse};
    use crate::download_options::DownloadSpeed;
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeTransport {
        responses: Mutex<Vec<Result<HttpResponse, OnlineError>>>,
        requests: Mutex<Vec<HttpRequest>>,
    }

    impl FakeTransport {
        fn push_json(&self, body: &str) {
            self.responses.lock().unwrap().push(Ok(HttpResponse {
                service: Service::Other,
                status: 200,
                status_text: "OK".to_owned(),
                url: "https://example.test".to_owned(),
                headers: Vec::new(),
                body: body.as_bytes().to_vec(),
            }));
        }
        fn push_response(&self, response: HttpResponse) {
            self.responses.lock().unwrap().push(Ok(response));
        }
        fn requests(&self) -> Vec<HttpRequest> {
            self.requests.lock().unwrap().clone()
        }
    }

    impl HttpTransport for FakeTransport {
        fn send<'a>(&'a self, request: HttpRequest) -> BoxFuture<'a, Result<HttpResponse, OnlineError>> {
            Box::pin(async move {
                self.requests.lock().unwrap().push(request);
                self.responses.lock().unwrap().remove(0)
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

    const STATS: &str = r#"{
        "chess_bullet":{"last":{"rating":3000,"date":1,"rd":50},"record":{"win":5,"loss":2,"draw":1}},
        "chess_blitz":{"last":{"rating":2900,"date":2},"record":{"win":10,"loss":3,"draw":2}}
    }"#;

    #[test]
    fn stats_parse_and_order_labels() {
        let stats: ChessComStats = serde_json::from_str(STATS).unwrap();
        assert_eq!(stats.chess_bullet.as_ref().unwrap().last.rating, 3000);
        let labels = get_stats(&stats);
        assert_eq!(labels.len(), 2);
        assert_eq!(labels[0].label, "Bullet");
        assert_eq!(labels[0].value, 3000);
        assert_eq!(labels[1].label, "Blitz");
        assert_eq!(stats.total_games(), 23);
    }

    #[tokio::test]
    async fn account_uses_lowercase_player_path_and_validates_schema() {
        let transport = FakeTransport::default();
        transport.push_json(STATS);
        let stats = get_chesscom_account(&transport, "MagnusCarlsen").await.unwrap();
        assert_eq!(stats.chess_blitz.unwrap().last.rating, 2900);
        assert_eq!(
            transport.requests()[0].url,
            "https://api.chess.com/pub/player/magnuscarlsen/stats"
        );

        transport.push_json(r#"{"chess_bullet":{"last":{"rating":"oops"}}}"#);
        let error = get_chesscom_account(&transport, "bad").await.unwrap_err();
        assert!(matches!(error, OnlineError::ChessComAccountInvalid { .. }));
        assert_eq!(error.key(), crate::keys::keys::ERR_CHESSCOM_ACCOUNT_INVALID);
    }

    #[tokio::test]
    async fn fetches_archives_and_filters_by_month() {
        let transport = FakeTransport::default();
        transport.push_json(
            r#"{"archives":["https://api.chess.com/pub/player/me/games/2023/10","https://api.chess.com/pub/player/me/games/2023/11","https://api.chess.com/pub/player/me/games/2023/12"]}"#,
        );
        let archives = get_game_archives(&transport, "me").await.unwrap();
        let filtered = filter_chesscom_archives(
            &archives.archives,
            Some(1_699_000_000_000), // 2023-11-03 UTC
            Some(1_701_000_000_000), // 2023-11-25 UTC
        );
        assert_eq!(
            filtered,
            vec!["https://api.chess.com/pub/player/me/games/2023/11".to_owned()]
        );
    }

    #[tokio::test]
    async fn downloads_filtered_games_and_emits_variant_tag() {
        let transport = FakeTransport::default();
        transport.push_json(
            r#"{"archives":["https://api.chess.com/pub/player/me/games/2023/11"]}"#,
        );
        transport.push_json(
            r#"{"games":[
                {"url":"u1","pgn":"[Event \"Blitz\"]\n\n1. e4 e5 1-0","time_control":"180","time_class":"blitz","end_time":1700000000,"rated":true,"initial_setup":"","fen":"","rules":"chess","white":{"rating":1,"result":"win","username":"me"},"black":{"rating":2,"result":"resigned","username":"x"}},
                {"url":"u2","pgn":"[Event \"CH\"]\n\n1. e4 e5 1-0","time_control":"180","time_class":"blitz","end_time":1700000100,"rated":true,"initial_setup":"","fen":"","rules":"crazyhouse","white":{"rating":1,"result":"win","username":"me"},"black":{"rating":2,"result":"resigned","username":"x"}},
                {"url":"u3","pgn":"[Event \"Bughouse\"]\n\n1. e4 1-0","time_control":"60","time_class":"bullet","end_time":1700000200,"rated":true,"initial_setup":"","fen":"","rules":"bughouse","white":{"rating":1,"result":"win","username":"me"},"black":{"rating":2,"result":"resigned","username":"x"}}
            ]}"#,
        );
        let options = DownloadOptions {
            variants: vec![Variant::Crazyhouse],
            speeds: vec![DownloadSpeed::Blitz],
            rated: true,
            casual: true,
            since: None,
            until: None,
        };
        let mut blocks = Vec::new();
        let mut progress = Vec::new();
        let cancel = CancelToken::new();
        let count = download_chesscom_games(
            &transport,
            "me",
            &options,
            &mut |block| {
                blocks.push(block.to_owned());
                Ok(())
            },
            &mut |value| progress.push(value),
            &cancel,
        )
        .await
        .unwrap();
        assert_eq!(count, 1);
        assert!(blocks.join("").contains("[Variant \"Crazyhouse\"]"));
        assert!(!blocks.join("").contains("Bughouse"));
        assert_eq!(progress.last(), Some(&100.0));
    }

    #[test]
    fn decodes_tcn_moves_and_promotions() {
        // e2e4 is FV (e2 code? square b2=9 -> 'J'? use source encoding positions).
        // Encoding: e2 = index 12 -> PIECE_ENCODING[12] = 'm'; e4 = index 28 -> 'A'.
        let (from, to, promotion) = decode_tcn("mA").unwrap();
        assert_eq!(from, Square::E2);
        assert_eq!(to, Square::E4);
        assert_eq!(promotion, None);

        // Promotion: e7e8q: e7 index 52 -> '0'; e8 index 60; q encoded
        // as pieceIndex2 > 63 where floor((idx2-64)/3)=0 (queen), newIndex
        // adjusts to 60: idx2 = 65; ((idx2-1)%3)-1 + 8 = 0 + 8 = 60-52.
        let c_from = PIECE_ENCODING.chars().nth(52).unwrap();
        let c_to = PIECE_ENCODING.chars().nth(65).unwrap();
        let code = format!("{c_from}{c_to}");
        let (from, to, promotion) = decode_tcn(&code).unwrap();
        assert_eq!(from, Square::E7);
        assert_eq!(to, Square::E8);
        assert_eq!(promotion, Some(Role::Queen));
        assert!(decode_tcn("F").is_err());
    }

    #[tokio::test]
    async fn imports_chesscom_game_from_callback_payload() {
        let transport = FakeTransport::default();
        // e2e4 = mA, e7e5: e7=52 '0', e5=36 'Y'
        let c_e2 = PIECE_ENCODING.chars().nth(12).unwrap();
        let c_e4 = PIECE_ENCODING.chars().nth(28).unwrap();
        let c_e7 = PIECE_ENCODING.chars().nth(52).unwrap();
        let c_e5 = PIECE_ENCODING.chars().nth(36).unwrap();
        let moves = format!("{c_e2}{c_e4}{c_e7}{c_e5}");
        let body = format!(
            r#"{{"game":{{"moveList":"{moves}","pgnHeaders":{{"Event":"Live Chess","White":"alice","Black":"bob","Result":"*"}}}}}}"#
        );
        transport.push_json(&body);
        let pgn = get_chesscom_game(&transport, "https://www.chess.com/game/live/12345")
            .await
            .unwrap();
        assert!(pgn.contains("[Event \"Live Chess\"]"));
        assert!(pgn.contains("1. e4 e5 *"));
        assert_eq!(
            transport.requests()[0].url,
            "https://www.chess.com/callback/live/game/12345"
        );
    }

    #[test]
    fn classifies_game_urls() {
        assert_eq!(
            parse_chesscom_game_url("https://www.chess.com/game/live/12345").unwrap(),
            ("live".to_owned(), "12345".to_owned())
        );
        assert_eq!(
            parse_chesscom_game_url("https://www.chess.com/game/daily/99").unwrap(),
            ("daily".to_owned(), "99".to_owned())
        );
        assert_eq!(
            parse_chesscom_game_url("https://www.chess.com/game/77").unwrap(),
            ("live".to_owned(), "77".to_owned())
        );
        assert!(matches!(
            parse_chesscom_game_url("https://www.chess.com/events/1"),
            Err(OnlineError::ChessComEventUrl { .. })
        ));
        assert!(matches!(
            parse_chesscom_game_url("https://www.chess.com/foo/bar"),
            Err(OnlineError::ChessComUnsupportedUrl { .. })
        ));
    }
}
