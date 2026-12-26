//! Bridge between the GPUI shell and the `online` crate.
//!
//! Pure helpers wrapping `online::download_options`, `online::explorer`,
//! `online::lichess`, `online::oauth`, and `online::util` with no blocking
//! HTTP on the UI thread and no logging of secrets.

use std::path::{Path, PathBuf};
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
use online::http::ReqwestTransport;
use online::lichess::{
    LICHESS_API_BASE, LICHESS_EXPLORER_BASE, LichessAccount, LichessPerfs,
    lichess_game_export_url,
};
use online::oauth::{
    OAuth2Transport, OAuthCallback, OAuthSession, OAuthToken,
    parse_oauth_callback as online_parse_oauth_callback, verify_csrf_state,
};
use online::secret::SecretString;
use online::util::parse_http_url;

/// Handle returned by [`start_oauth_loopback`] owning the redirect URI, PKCE
/// session, and channel receiver for the token exchange result.
pub struct OAuthLoopbackHandle {
    pub redirect_uri: String,
    pub session: OAuthSession,
    pub receiver: mpsc::Receiver<Result<OAuthToken, String>>,
}

/// Starts the Lichess loopback callback using `online::oauth`'s callback
/// server and production token transport. The returned receiver yields the
/// token exchange result once on a background thread.
pub fn start_oauth_loopback() -> Result<OAuthLoopbackHandle, String> {
    let session = OAuthSession::new().map_err(|err| err.to_string())?;
    let redirect_uri = session.redirect_uri.clone();
    let addr = session.socket_addr;
    let server_session = session.clone();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(err) => {
                let _ = tx.send(Err(format!("failed to start oauth runtime: {err}")));
                return;
            }
        };
        let result: Result<OAuthToken, String> = rt.block_on(async move {
            let transport = OAuth2Transport::new().map_err(|err| err.to_string())?;
            let (server, mut outcomes) = online::oauth::spawn_callback_server(
                server_session,
                std::sync::Arc::new(transport),
                addr,
            )
            .await
            .map_err(|err| err.to_string())?;
            let outcome = outcomes.recv().await;
            server.abort();
            let Some(outcome) = outcome else {
                return Err("oauth callback server closed without a result".to_owned());
            };
            if !outcome.matched {
                return Err("oauth callback CSRF state mismatch".to_owned());
            }
            match outcome.token {
                Some(Ok(token)) => Ok(token),
                Some(Err(err)) => Err(err.to_string()),
                None => Err("oauth callback did not return a token".to_owned()),
            }
        });
        let _ = tx.send(result);
    });
    Ok(OAuthLoopbackHandle {
        redirect_uri,
        session,
        receiver: rx,
    })
}

/// Runs the token exchange result continuation off the UI thread: persists the
/// access token into the sessions setting and refreshes the Lichess account.
/// Tokens are never logged or rendered.
pub fn finish_oauth_in_background(
    handle: OAuthLoopbackHandle,
    settings_file: PathBuf,
    player: String,
    username: String,
) {
    std::thread::spawn(move || {
        let Ok(Ok(token)) = handle
            .receiver
            .recv_timeout(Duration::from_secs(300))
        else {
            return;
        };
        let access = token.access_token.expose_secret().to_owned();
        if access.is_empty() {
            return;
        }
        let (mut settings, _) = platform::settings::load_settings(&settings_file)
            .unwrap_or_else(|_| (platform::settings::LegacySettings::new(), false));
        let mut sessions = settings
            .get("sessions")
            .unwrap_or_else(|| serde_json::Value::Array(Vec::new()));
        let lichess = lichess_session_value(&username, Some(&access), None);
        upsert_session(&mut sessions, &player, Some(lichess), None);
        settings.set("sessions", sessions);
        let _ = platform::settings::save_settings(&settings_file, &settings);
        // Refresh account metadata when possible using the new token. Persist
        // the fetched account JSON alongside the session (never logging it).
        if let Ok(account) = fetch_lichess_account_blocking(&username, Some(&access)) {
            let mut settings = platform::settings::load_settings(&settings_file)
                .map(|(loaded, _)| loaded)
                .unwrap_or_default();
            let mut sessions = settings
                .get("sessions")
                .unwrap_or_else(|| serde_json::Value::Array(Vec::new()));
            if let Some(arr) = sessions.as_array_mut() {
                for entry in arr.iter_mut() {
                    if entry
                        .get("lichess")
                        .and_then(|l| l.get("username"))
                        .and_then(|u| u.as_str())
                        == Some(username.as_str())
                    {
                        if let Some(lichess) = entry.get_mut("lichess").and_then(|l| l.as_object_mut()) {
                            lichess.insert(
                                "account".to_owned(),
                                serde_json::to_value(&account)
                                    .unwrap_or(serde_json::Value::Null),
                            );
                        }
                    }
                }
            }
            settings.set("sessions", sessions);
            let _ = platform::settings::save_settings(&settings_file, &settings);
        }
    });
}

fn run_online_async<T, F>(future: F) -> mpsc::Receiver<Result<T, String>>
where
    T: Send + 'static,
    F: std::future::Future<Output = Result<T, String>> + Send + 'static,
{
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let result = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|err| format!("online runtime failed: {err}"))
            .and_then(|rt| rt.block_on(future));
        let _ = tx.send(result);
    });
    rx
}

fn fetch_lichess_account_blocking(
    username: &str,
    token: Option<&str>,
) -> Result<LichessAccount, String> {
    let username = username.to_owned();
    let token = token.map(|value| SecretString::new(value));
    let rx = run_online_async(async move {
        let transport = ReqwestTransport::new();
        online::lichess::get_lichess_account(&transport, token.as_ref(), Some(&username))
            .await
            .map_err(|err| err.to_string())
    });
    rx.recv()
        .map_err(|err| format!("online worker stopped: {err}"))?
}

pub fn spawn_fetch_lichess_account(
    username: String,
    token: Option<String>,
) -> mpsc::Receiver<Result<LichessAccount, String>> {
    run_online_async(async move {
        let transport = ReqwestTransport::new();
        let secret = token.map(SecretString::new);
        online::lichess::get_lichess_account(&transport, secret.as_ref(), Some(&username))
            .await
            .map_err(|err| err.to_string())
    })
}

pub fn spawn_fetch_chesscom_stats(
    username: String,
) -> mpsc::Receiver<Result<online::chesscom::ChessComStats, String>> {
    run_online_async(async move {
        let transport = ReqwestTransport::new();
        online::chesscom::get_chesscom_account(&transport, &username)
            .await
            .map_err(|err| err.to_string())
    })
}

/// Streams a Lichess user game archive to `path` using `online::download`.
pub fn spawn_download_lichess_games(
    player: String,
    options: DownloadOptions,
    path: PathBuf,
    token: Option<String>,
) -> mpsc::Receiver<Result<u64, String>> {
    run_online_async(async move {
        let transport = ReqwestTransport::new();
        let secret = token.map(SecretString::new);
        let (request, _name) = online::lichess::lichess_download_request(
            &player,
            &options,
            0,
            secret.as_ref(),
        )
        .map_err(|err| err.to_string())?;
        let mut progress = |_progress: online::download::DownloadProgress| {};
        let summary = online::download::download_file(
            &transport,
            request,
            &path,
            &mut progress,
        )
        .await
        .map_err(|err| err.to_string())?;
        Ok(summary.bytes)
    })
}

/// Downloads and converts Chess.com games to a PGN file using `online::chesscom`.
pub fn spawn_download_chesscom_games(
    player: String,
    options: DownloadOptions,
    path: PathBuf,
) -> mpsc::Receiver<Result<usize, String>> {
    run_online_async(async move {
        let transport = ReqwestTransport::new();
        let cancel = online::http::CancelToken::new();
        let mut progress = |_progress: f32| {};
        online::chesscom::download_chesscom_to_file(
            &transport,
            &player,
            &options,
            &path,
            &mut progress,
            &cancel,
        )
        .await
        .map_err(|err| err.to_string())
    })
}

pub fn spawn_import_game_url(url: String) -> mpsc::Receiver<Result<String, String>> {
    run_online_async(async move {
        let transport = ReqwestTransport::new();
        online::lichess::get_game_from_url(&transport, &url)
            .await
            .map_err(|err| err.to_string())
    })
}

pub fn spawn_explorer_lichess(
    fen: String,
    options: Option<LichessGamesOptions>,
    token: Option<String>,
) -> mpsc::Receiver<Result<online::lichess::PositionData, String>> {
    run_online_async(async move {
        let transport = ReqwestTransport::new();
        let secret = token.map(SecretString::new);
        online::lichess::get_lichess_games(
            &transport,
            &fen,
            options.as_ref(),
            secret.as_ref(),
        )
        .await
        .map_err(|err| err.to_string())
    })
}

pub fn spawn_explorer_masters(
    fen: String,
    options: Option<MasterGamesOptions>,
    token: Option<String>,
) -> mpsc::Receiver<Result<online::lichess::PositionData, String>> {
    run_online_async(async move {
        let transport = ReqwestTransport::new();
        let secret = token.map(SecretString::new);
        online::lichess::get_master_games(
            &transport,
            &fen,
            options.as_ref(),
            secret.as_ref(),
        )
        .await
        .map_err(|err| err.to_string())
    })
}

pub fn spawn_check_update() -> mpsc::Receiver<Result<online::updater::UpdateCheck, String>> {
    run_online_async(async move {
        let transport = ReqwestTransport::new();
        let channel = online::updater::update_channel();
        let platform = online::updater::current_platform_key();
        online::updater::check_for_update(
            &transport,
            channel,
            env!("CARGO_PKG_VERSION"),
            &platform,
        )
        .await
        .map_err(|err| err.to_string())
    })
}

pub fn spawn_download_update(
    update: online::updater::AvailableUpdate,
    path: PathBuf,
) -> mpsc::Receiver<Result<PathBuf, String>> {
    run_online_async(async move {
        let transport = ReqwestTransport::new();
        let cancel = online::http::CancelToken::new();
        let mut progress = |_progress: online::download::DownloadProgress| {};
        online::updater::download_update_artifact(
            &transport,
            &update,
            &path,
            &mut progress,
            cancel,
        )
        .await
        .map_err(|err| err.to_string())?;
        platform::updater::verify_update_file(
            &path,
            &update.signature,
            platform::updater::UPDATE_PUBKEY,
            &update.version,
            true,
        )
        .map_err(|err| format!("update signature verification failed: {err}"))?;
        Ok(path)
    })
}

/// Extracts (when the update URL is an archive) and installs a verified
/// update artifact over the running executable, then relaunches the app.
/// Returns `Ok(true)` when the process was replaced/relaunched.
pub fn install_and_relaunch_update(
    update: &online::updater::AvailableUpdate,
    downloaded: &Path,
    platform: platform::paths::PlatformKind,
) -> Result<bool, String> {
    let install_source = if let Some(kind) = online::download::archive_kind(&update.url) {
        let bytes = std::fs::read(downloaded).map_err(|err| err.to_string())?;
        let staging = downloaded.with_extension("extracted");
        if staging.exists() {
            let _ = std::fs::remove_dir_all(&staging);
        }
        online::download::extract_archive(kind, &bytes, &staging)
            .map_err(|err| format!("extract update archive: {err}"))?;
        let current_name = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.file_name().map(|name| name.to_os_string()));
        find_extracted_executable(&staging, current_name.as_deref())
            .ok_or_else(|| "update archive did not contain a runnable executable".to_owned())?
    } else {
        downloaded.to_path_buf()
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let metadata = std::fs::metadata(&install_source).map_err(|err| err.to_string())?;
        let mut permissions = metadata.permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&install_source, permissions)
            .map_err(|err| err.to_string())?;
    }
    let current_exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let parent = current_exe
        .parent()
        .ok_or_else(|| "current executable has no parent directory".to_owned())?;
    let temp_target = parent.join(format!(
        ".{}.update-{}",
        current_exe
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("chess"),
        std::process::id()
    ));
    std::fs::copy(&install_source, &temp_target).map_err(|err| err.to_string())?;
    std::fs::rename(&temp_target, &current_exe).map_err(|err| {
        let _ = std::fs::remove_file(&temp_target);
        format!("replace running executable: {err}")
    })?;
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    match platform {
        platform::paths::PlatformKind::Windows => {
            // Windows locks the running executable only until it exits; the
            // caller exits after spawning the installed binary.
            std::process::Command::new(&current_exe)
                .args(&args)
                .spawn()
                .map(|_| true)
                .map_err(|err| format!("relaunch update: {err}"))
        }
        _ => {
            use std::os::unix::process::CommandExt;
            let _ = args;
            let error = std::process::Command::new(&current_exe).exec();
            Err(format!("relaunch update: {error}"))
        }
    }
}

fn find_extracted_executable(root: &Path, preferred_name: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        visited += 1;
        if visited > 2048 {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if let Some(preferred) = preferred_name {
                if entry.file_name() == preferred {
                    return Some(path);
                }
            }
            if let Some(ext) = path.extension().and_then(|ext| ext.to_str()) {
                if ext.eq_ignore_ascii_case("appimage") || ext.eq_ignore_ascii_case("exe") {
                    candidates.push(path);
                }
            } else if cfg!(unix) {
                candidates.push(path);
            }
        }
    }
    candidates.into_iter().next()
}

pub fn spawn_fetch_default_databases() -> mpsc::Receiver<
    Result<Vec<online::catalogs::RemoteDatabase>, String>,
> {
    run_online_async(async move {
        let transport = ReqwestTransport::new();
        online::catalogs::fetch_default_databases(&transport)
            .await
            .map_err(|err| err.to_string())
    })
}

pub fn spawn_fetch_default_puzzle_databases() -> mpsc::Receiver<
    Result<Vec<online::catalogs::PuzzleDatabaseInfo>, String>,
> {
    run_online_async(async move {
        let transport = ReqwestTransport::new();
        online::catalogs::fetch_default_puzzle_databases(&transport)
            .await
            .map_err(|err| err.to_string())
    })
}

pub fn spawn_fetch_gm_list() -> mpsc::Receiver<Result<Vec<online::training_resources::GmEntry>, String>>
{
    run_online_async(async move {
        let transport = ReqwestTransport::new();
        online::training_resources::fetch_gm_list(&transport)
            .await
            .map_err(|err| err.to_string())
    })
}

/// Loads a bundled opening book from the checkout `public/` tree using the
/// `online` crate registry/parsers.
pub fn load_bundled_book_from_public(
    id: &str,
) -> Result<Vec<online::polyglot::PolyglotEntry>, String> {
    let book = online::polyglot_book::bundled_book_by_id(id)
        .ok_or_else(|| format!("unknown bundled book: {id}"))?;
    let rel = book.path.trim_start_matches('/');
    let candidates = [
        std::env::current_dir().ok().map(|d| d.join("public")),
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().and_then(|p| p.parent()).and_then(|p| p.parent()).map(|p| p.join("public")),
    ];
    for root in candidates.into_iter().flatten() {
        let path = root.join(rel);
        if !path.is_file() {
            continue;
        }
        if id == online::polyglot_book::LKOP_BOOK_ID {
            let text = std::fs::read_to_string(&path).map_err(|err| err.to_string())?;
            return Ok(online::polyglot_book::parse_lkop(&text));
        }
        let bytes = std::fs::read(&path).map_err(|err| err.to_string())?;
        return online::polyglot::read_polyglot_book(&bytes).map_err(|err| err.to_string());
    }
    Err(format!("bundled book not found: {}", book.path))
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
        ("ultraBullet", perfs.ultra_bullet.as_ref()),
        ("bullet", perfs.bullet.as_ref()),
        ("blitz", perfs.blitz.as_ref()),
        ("rapid", perfs.rapid.as_ref()),
        ("classical", perfs.classical.as_ref()),
        ("correspondence", perfs.correspondence.as_ref()),
        ("chess960", perfs.chess960.as_ref()),
        ("antichess", perfs.antichess.as_ref()),
        ("atomic", perfs.atomic.as_ref()),
        ("crazyhouse", perfs.crazyhouse.as_ref()),
        ("horde", perfs.horde.as_ref()),
        ("kingOfTheHill", perfs.king_of_the_hill.as_ref()),
        ("racingKings", perfs.racing_kings.as_ref()),
        ("threeCheck", perfs.three_check.as_ref()),
        ("puzzle", perfs.puzzle.as_ref()),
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
    format!(
        "{}/pub/player/{}",
        online::chesscom::CHESSCOM_API_BASE,
        username.trim().to_lowercase()
    )
}
pub fn chesscom_stats_url(username: &str) -> String {
    online::chesscom::chesscom_account_url(username.trim())
}
pub fn chesscom_archives_url(username: &str) -> String {
    online::chesscom::chesscom_archives_url(username.trim())
}
pub fn lichess_account_url() -> String {
    format!("{LICHESS_API_BASE}/account")
}
pub fn lichess_user_url(username: &str) -> String {
    online::lichess::lichess_account_url(None, Some(username.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lichess_urls_have_single_api_prefix() {
        assert_eq!(lichess_account_url(), "https://lichess.org/api/account");
        assert_eq!(
            lichess_user_url("alice"),
            "https://lichess.org/api/user/alice"
        );
        assert!(!lichess_account_url().contains("/api/api"));
    }

    #[test]
    fn perf_summary_includes_all_lichess_perfs_fields() {
        let mut perfs = LichessPerfs::default();
        perfs.ultra_bullet = Some(online::lichess::LichessPerf {
            rating: 1500,
            prog: 10,
            ..Default::default()
        });
        perfs.correspondence = Some(online::lichess::LichessPerf {
            rating: 1600,
            ..Default::default()
        });
        perfs.puzzle = Some(online::lichess::LichessPerf {
            rating: 2100,
            ..Default::default()
        });
        let summary = parse_lichess_perf_summary(&perfs);
        assert!(summary.iter().any(|(key, rating, _)| key == "ultraBullet" && *rating == 1500));
        assert!(summary.iter().any(|(key, rating, _)| key == "correspondence" && *rating == 1600));
        assert!(summary.iter().any(|(key, rating, _)| key == "puzzle" && *rating == 2100));
    }

    #[test]
    fn game_source_url_uses_online_helpers() {
        assert_eq!(
            format_game_source_url("https://lichess.org/abcd1234efgh").as_deref(),
            Some("https://lichess.org/game/export/abcd1234?clocks=true")
        );
        assert_eq!(
            format_game_source_url("https://www.chess.com/game/live/123"),
            Some("https://www.chess.com/game/live/123".to_owned())
        );
        assert_eq!(format_game_source_url("not a url"), None);
    }

    #[test]
    fn oauth_session_redirect_and_csrf() {
        let session = build_oauth_session(None).expect("session");
        assert!(session.redirect_uri.starts_with("http://127.0.0.1:"));
        assert!(session.redirect_uri.ends_with("/callback"));
        assert!(verify_oauth_state(&session.csrf_token, &session.csrf_token));
        assert!(!verify_oauth_state(&session.csrf_token, "wrong"));
        let url = session.authorize_url("alice").expect("authorize url");
        assert!(url.contains("lichess.org/oauth"));
    }
}
