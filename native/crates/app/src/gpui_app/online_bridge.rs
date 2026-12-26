//! Bridge between the GPUI shell and the `online` crate.
//!
//! Pure helpers wrapping `online::download_options`, `online::explorer`,
//! `online::lichess`, `online::oauth`, and `online::util` with no blocking
//! HTTP on the UI thread and no logging of secrets.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::mpsc;
use std::time::Duration;

use chess_core::Variant;
use online::download_options::{
    DownloadOptions, build_lichess_download_url as online_build_lichess_download_url,
    chess_com_rules_to_variant_key, lichess_perf_types, validate_download_options,
};
use online::error::OnlineError;
use online::explorer::{
    LichessGamesOptions, MasterGamesOptions, get_lichess_games_query_params,
    get_master_games_query_params,
};
use online::lichess::{
    LICHESS_API_BASE, LICHESS_EXPLORER_BASE, LichessPerfs, lichess_game_export_url,
};
use online::oauth::{
    OAuthCallback, OAuthSession, parse_oauth_callback as online_parse_oauth_callback,
    verify_csrf_state,
};
use online::util::parse_http_url;

/// Handle returned by [`start_oauth_loopback`] owning the redirect URI, PKCE
/// session, and channel receiver for the single browser callback.
pub struct OAuthLoopbackHandle {
    pub redirect_uri: String,
    pub session: OAuthSession,
    pub receiver: mpsc::Receiver<Result<OAuthCallback, String>>,
}

fn write_loopback_response(
    stream: &mut std::net::TcpStream,
    status: &str,
    title: &str,
    message: &str,
) {
    let body = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>{title}</title></head>\
         <body><h1>{title}</h1><p>{message}</p></body></html>"
    );
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

/// Binds an ephemeral loopback HTTP listener on `127.0.0.1:0`, constructs an
/// [`OAuthSession`] targeting `http://127.0.0.1:<port>/callback`, and spawns a
/// background thread that waits for a single OAuth redirect callback, verifies
/// its CSRF state, responds with an HTML confirmation page, and delivers the
/// parsed [`OAuthCallback`] over the returned channel.
pub fn start_oauth_loopback() -> Result<OAuthLoopbackHandle, String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|err| format!("failed to bind oauth loopback listener: {err}"))?;
    let addr = listener
        .local_addr()
        .map_err(|err| format!("failed to read oauth loopback address: {err}"))?;
    let redirect_uri = format!("http://127.0.0.1:{}/callback", addr.port());
    let mut session = OAuthSession::with_redirect_uri(&redirect_uri)
        .map_err(|err| format!("failed to create oauth session: {err}"))?;
    session.socket_addr = Some(addr);
    let expected_state = session.csrf_token.clone();
    let (tx, rx) = mpsc::channel();

    std::thread::spawn(move || {
        let result = match listener.accept() {
            Ok((mut stream, _peer)) => {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                let mut reader = BufReader::new(&stream);
                let mut request_line = String::new();
                match reader.read_line(&mut request_line) {
                    Ok(0) => {
                        write_loopback_response(
                            &mut stream,
                            "400 Bad Request",
                            "Authorization Failed",
                            "Empty request received.",
                        );
                        Err("empty oauth callback request".to_owned())
                    }
                    Ok(_) => {
                        let mut parts = request_line.split_whitespace();
                        let method = parts.next().unwrap_or("");
                        let target = parts.next().unwrap_or("");
                        if method != "GET" {
                            write_loopback_response(
                                &mut stream,
                                "405 Method Not Allowed",
                                "Authorization Failed",
                                "Expected HTTP GET callback request.",
                            );
                            Err(format!("unexpected oauth callback method: {method}"))
                        } else if let Some((_, query)) = target.split_once('?') {
                            match online_parse_oauth_callback(query) {
                                Some(callback) => {
                                    if verify_csrf_state(&expected_state, &callback.state) {
                                        write_loopback_response(
                                            &mut stream,
                                            "200 OK",
                                            "Authorization Complete",
                                            "You may close this tab and return to Chess.",
                                        );
                                        Ok(callback)
                                    } else {
                                        write_loopback_response(
                                            &mut stream,
                                            "400 Bad Request",
                                            "Authorization Failed",
                                            "CSRF state verification failed.",
                                        );
                                        Err("oauth callback CSRF state mismatch".to_owned())
                                    }
                                }
                                None => {
                                    write_loopback_response(
                                        &mut stream,
                                        "400 Bad Request",
                                        "Authorization Failed",
                                        "Missing code or state parameter.",
                                    );
                                    Err("oauth callback missing code or state".to_owned())
                                }
                            }
                        } else {
                            write_loopback_response(
                                &mut stream,
                                "400 Bad Request",
                                "Authorization Failed",
                                "Missing query string in callback request.",
                            );
                            Err("oauth callback missing query string".to_owned())
                        }
                    }
                    Err(err) => Err(format!("failed to read oauth callback request: {err}")),
                }
            }
            Err(err) => Err(format!("failed to accept oauth callback connection: {err}")),
        };
        let _ = tx.send(result);
    });

    Ok(OAuthLoopbackHandle {
        redirect_uri,
        session,
        receiver: rx,
    })
}

/// Maps a `chess_core::Variant` to its Lichess perf type key for non-standard
/// variants using `online::download_options::lichess_perf_types`.
pub fn lichess_perf_key(variant: Variant) -> Option<&'static str> {
    let options = DownloadOptions {
        variants: vec![variant],
        speeds: Vec::new(),
        rated: true,
        casual: true,
        since: None,
        until: None,
    };
    let perfs = lichess_perf_types(&options);
    match perfs.first().map(String::as_str)? {
        "chess960" => Some("chess960"),
        "antichess" => Some("antichess"),
        "atomic" => Some("atomic"),
        "crazyhouse" => Some("crazyhouse"),
        "horde" => Some("horde"),
        "kingOfTheHill" => Some("kingOfTheHill"),
        "racingKings" => Some("racingKings"),
        "threeCheck" => Some("threeCheck"),
        _ => None,
    }
}

/// Maps a Chess.com API `rules` field to the app's canonical variant key.
pub fn chesscom_variant_key(rules: &str) -> Option<String> {
    chess_com_rules_to_variant_key(rules).map(|variant| variant.key().to_owned())
}

/// Validates download options and builds the Lichess game export URL.
pub fn build_lichess_download_url(
    player: &str,
    options: &DownloadOptions,
) -> Result<String, OnlineError> {
    validate_download_options(options)?;
    Ok(online_build_lichess_download_url(
        LICHESS_API_BASE,
        player,
        options,
    ))
}

/// Builds a Lichess opening explorer URL (`lichess` or `player` endpoint).
pub fn build_lichess_explorer_url(
    fen: &str,
    options: Option<&LichessGamesOptions>,
) -> String {
    let params = get_lichess_games_query_params(fen, options);
    let is_player = options
        .and_then(|opts| opts.player.as_deref())
        .is_some_and(|player| !player.is_empty());
    let endpoint = if is_player { "player" } else { "lichess" };
    format!("{LICHESS_EXPLORER_BASE}/{endpoint}?{params}")
}

/// Builds a Lichess masters opening explorer URL.
pub fn build_masters_explorer_url(
    fen: &str,
    options: Option<&MasterGamesOptions>,
) -> String {
    let params = get_master_games_query_params(fen, options);
    format!("{LICHESS_EXPLORER_BASE}/masters?{params}")
}

/// Creates a fresh Lichess OAuth PKCE session, optionally binding a specific
/// loopback redirect URI.
pub fn build_oauth_session(redirect_uri: Option<&str>) -> Result<OAuthSession, OnlineError> {
    match redirect_uri {
        Some(uri) => OAuthSession::with_redirect_uri(uri),
        None => OAuthSession::new(),
    }
}

/// Parses `code` and `state` from a Lichess OAuth callback query string.
pub fn parse_oauth_callback(query: &str) -> Option<OAuthCallback> {
    online_parse_oauth_callback(query)
}

/// Verifies the returned OAuth CSRF `state` token.
pub fn verify_oauth_state(expected: &str, actual: &str) -> bool {
    verify_csrf_state(expected, actual)
}

/// Extracts `(perf_key, rating, prog)` summaries across the standard speeds and
/// supported chess variants from a Lichess account's `perfs` payload.
pub fn parse_lichess_perf_summary(perfs: &LichessPerfs) -> Vec<(String, u32, i32)> {
    let entries = [
        ("bullet", perfs.bullet.as_ref()),
        ("blitz", perfs.blitz.as_ref()),
        ("rapid", perfs.rapid.as_ref()),
        ("classical", perfs.classical.as_ref()),
        ("chess960", perfs.chess960.as_ref()),
        ("antichess", perfs.antichess.as_ref()),
        ("atomic", perfs.atomic.as_ref()),
        ("crazyhouse", perfs.crazyhouse.as_ref()),
        ("horde", perfs.horde.as_ref()),
        ("kingOfTheHill", perfs.king_of_the_hill.as_ref()),
        ("racingKings", perfs.racing_kings.as_ref()),
        ("threeCheck", perfs.three_check.as_ref()),
    ];
    let mut out = Vec::new();
    for (key, perf) in entries {
        if let Some(perf) = perf {
            let rating = perf.rating.max(0) as u32;
            let prog = perf.prog.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
            out.push((key.to_owned(), rating, prog));
        }
    }
    out
}

/// Validates and normalizes a Lichess or Chess.com game URL.
///
/// Lichess URLs are converted to the canonical PGN export endpoint via
/// `online::lichess::lichess_game_export_url`. Chess.com URLs are normalized
/// to `https://<host><path>` when they include a non-root path.
pub fn format_game_source_url(url: &str) -> Option<String> {
    let parsed = parse_http_url(url)?;
    if parsed.schema != "http" && parsed.schema != "https" {
        return None;
    }
    let host = parsed.host.as_str();
    if host == "lichess.org" || host.ends_with(".lichess.org") {
        let excluded = ["game", "export", "white", "black"];
        let game_id = parsed
            .path
            .split('/')
            .find(|segment| !segment.is_empty() && !excluded.contains(segment))?;
        return Some(lichess_game_export_url(game_id));
    }
    if host == "chess.com" || host.ends_with(".chess.com") {
        let path = parsed.path.trim();
        if path.is_empty() || path == "/" {
            return None;
        }
        return Some(format!("https://{host}{path}"));
    }
    None
}

// ---------------------------------------------------------------------------
// Account/session helpers (no token logging, no token rendering)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DownloadProgress {
    pub downloaded_games: u64,
    pub total_games: u64,
    pub phase: String,
}

impl DownloadProgress {
    pub fn ratio(&self) -> f32 {
        if self.total_games == 0 {
            0.0
        } else {
            (self.downloaded_games as f32 / self.total_games as f32).clamp(0.0, 1.0)
        }
    }
}

/// Builds a Lichess games download URL for the given username and draft.
/// Caller is responsible for HTTP and writing; this only validates/builds.
pub fn lichess_download_url_for_draft(
    username: &str,
    draft: &super::screens::accounts::DownloadGamesDraft,
) -> Result<String, OnlineError> {
    let options = super::screens::accounts::download_options_from_draft(draft);
    build_lichess_download_url(username, &options)
}

pub fn normalize_username(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.to_owned())
}

/// Returns a safe display label for an OAuth token state (never the token).
pub fn oauth_token_status(has_token: bool) -> &'static str {
    if has_token {
        "authenticated"
    } else {
        "not authenticated"
    }
}

/// Builds a redacted session JSON value for persistence. Preserves existing
/// token field value when `access_token` is None; never logs secrets.
pub fn lichess_session_value(
    username: &str,
    access_token: Option<&str>,
    existing_token: Option<&str>,
) -> serde_json::Value {
    let mut obj = serde_json::Map::new();
    obj.insert(
        "username".to_owned(),
        serde_json::Value::String(username.to_owned()),
    );
    let token = access_token.or(existing_token).unwrap_or("");
    if !token.is_empty() {
        obj.insert(
            "accessToken".to_owned(),
            serde_json::Value::String(token.to_owned()),
        );
    }
    serde_json::Value::Object(obj)
}

pub fn chesscom_session_value(username: &str) -> serde_json::Value {
    serde_json::json!({ "username": username })
}

/// Updates or inserts a session entry in a `sessions` JSON array value.
pub fn upsert_session(
    sessions: &mut serde_json::Value,
    player: &str,
    lichess: Option<serde_json::Value>,
    chesscom: Option<serde_json::Value>,
) {
    if !sessions.is_array() {
        *sessions = serde_json::Value::Array(Vec::new());
    }
    let arr = sessions.as_array_mut().expect("array");
    let player_norm = player.trim().to_ascii_lowercase();
    let mut found = None;
    for (i, entry) in arr.iter().enumerate() {
        let p = entry.get("player").and_then(|v| v.as_str()).unwrap_or("");
        if p.trim().to_ascii_lowercase() == player_norm && !player_norm.is_empty() {
            found = Some(i);
            break;
        }
    }
    let mut obj = match found.and_then(|i| arr.get(i)).and_then(|v| v.as_object()) {
        Some(existing) => existing.clone(),
        None => serde_json::Map::new(),
    };
    obj.insert(
        "player".to_owned(),
        serde_json::Value::String(player.to_owned()),
    );
    obj.insert(
        "updatedAt".to_owned(),
        serde_json::Value::Number(serde_json::Number::from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
        )),
    );
    if let Some(l) = lichess {
        // preserve existing token if new value omits it
        if let Some(existing_lichess) = obj.get("lichess").and_then(|v| v.as_object()) {
            if let Some(new_obj) = l.as_object() {
                let mut merged = existing_lichess.clone();
                for (k, v) in new_obj {
                    merged.insert(k.clone(), v.clone());
                }
                obj.insert("lichess".to_owned(), serde_json::Value::Object(merged));
            } else {
                obj.insert("lichess".to_owned(), l);
            }
        } else {
            obj.insert("lichess".to_owned(), l);
        }
    }
    if let Some(c) = chesscom {
        obj.insert("chessCom".to_owned(), c);
    }
    let value = serde_json::Value::Object(obj);
    if let Some(i) = found {
        arr[i] = value;
    } else {
        arr.push(value);
    }
}

pub fn remove_session(sessions: &mut serde_json::Value, index: usize) {
    if let Some(arr) = sessions.as_array_mut() {
        if index < arr.len() {
            arr.remove(index);
        }
    }
}

pub fn chesscom_profile_url(username: &str) -> String {
    format!("https://api.chess.com/pub/player/{}", username.trim())
}
pub fn chesscom_stats_url(username: &str) -> String {
    format!(
        "https://api.chess.com/pub/player/{}/stats",
        username.trim()
    )
}
pub fn chesscom_archives_url(username: &str) -> String {
    format!(
        "https://api.chess.com/pub/player/{}/games/archives",
        username.trim()
    )
}
pub fn lichess_account_url() -> String {
    format!("{LICHESS_API_BASE}/api/account")
}
pub fn lichess_user_url(username: &str) -> String {
    format!("{LICHESS_API_BASE}/api/user/{}", username.trim())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpStream;

    #[test]
    fn oauth_loopback_binds_and_parses_callback() {
        let handle = start_oauth_loopback().expect("loopback listener should bind");
        assert!(handle.redirect_uri.starts_with("http://127.0.0.1:"));
        assert!(handle.redirect_uri.ends_with("/callback"));
        assert_eq!(handle.session.redirect_uri, handle.redirect_uri);

        let addr = handle.session.socket_addr.expect("socket_addr set");
        let mut client = TcpStream::connect(addr).expect("connect to loopback");
        let request = format!(
            "GET /callback?code=abc%2F123&state={} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
            handle.session.csrf_token
        );
        client
            .write_all(request.as_bytes())
            .expect("send callback request");
        let mut response = String::new();
        client
            .read_to_string(&mut response)
            .expect("read loopback response");
        assert!(response.starts_with("HTTP/1.1 200 OK"));
        assert!(response.contains("Authorization Complete"));

        let callback = handle
            .receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("receive callback result")
            .expect("callback should succeed");
        assert_eq!(callback.code, "abc/123");
        assert_eq!(callback.state, handle.session.csrf_token);
    }

    #[test]
    fn oauth_loopback_rejects_mismatched_csrf_state() {
        let handle = start_oauth_loopback().expect("loopback listener should bind");
        let addr = handle.session.socket_addr.expect("socket_addr set");
        let mut client = TcpStream::connect(addr).expect("connect to loopback");
        let request = "GET /callback?code=abc&state=wrong-state HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n";
        client
            .write_all(request.as_bytes())
            .expect("send callback request");
        let mut response = String::new();
        client
            .read_to_string(&mut response)
            .expect("read loopback response");
        assert!(response.starts_with("HTTP/1.1 400 Bad Request"));

        let err = handle
            .receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("receive callback result")
            .expect_err("mismatched state must error");
        assert!(err.contains("CSRF"));
    }
}
