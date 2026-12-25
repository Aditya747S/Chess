//! Lichess OAuth (authorization code + PKCE + local loopback callback),
//! token exchange/refresh and local callback server.
//!
//! Ported from v0.3.3 `src-tauri/src/oauth.rs` (oauth2 5.0.0, axum 0.6.20,
//! reqwest 0.13.5). The HTTP token exchange is behind [`OAuthTransport`] so
//! tests can inject a fake; the production transport uses oauth2 + reqwest
//! exactly like the current Rust backend. Tokens are never logged.

use std::fmt;
use std::net::{SocketAddr, TcpListener};
use std::sync::Arc;
use std::time::Duration;

use oauth2::{
    basic::BasicClient, AuthUrl, AuthorizationCode, ClientId, CsrfToken, EndpointNotSet,
    EndpointSet, PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, RefreshToken, Scope,
    TokenResponse, TokenUrl,
};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener as TokioTcpListener;
use tokio::sync::mpsc;

use crate::error::OnlineError;
use crate::http::BoxFuture;
use crate::secret::SecretString;
use crate::util::{parse_query_pairs, percent_decode};

pub const LICHESS_CLIENT_ID: &str = "app.chess.desktop";
pub const LICHESS_AUTH_URL: &str = "https://lichess.org/oauth";
pub const LICHESS_TOKEN_URL: &str = "https://lichess.org/api/token";
/// v0.3.3 requests only `preference:read` (`src-tauri/src/oauth.rs` line 76).
pub const LICHESS_DEFAULT_SCOPES: &[&str] = &["preference:read"];
pub const LICHESS_SCOPE: &str = "preference:read";
pub const CALLBACK_PATH: &str = "/callback";
pub const CALLBACK_BODY: &str = "authorized";

type LichessClient =
    BasicClient<EndpointSet, EndpointNotSet, EndpointNotSet, EndpointNotSet, EndpointSet>;

fn create_client(redirect_url: RedirectUrl) -> Result<LichessClient, OnlineError> {
    let auth_url = AuthUrl::new(LICHESS_AUTH_URL.to_owned())
        .map_err(|error| OnlineError::InvalidUrl {
            url: format!("{LICHESS_AUTH_URL}: {error}"),
        })?;
    let token_url = TokenUrl::new(LICHESS_TOKEN_URL.to_owned())
        .map_err(|error| OnlineError::InvalidUrl {
            url: format!("{LICHESS_TOKEN_URL}: {error}"),
        })?;
    Ok(BasicClient::new(ClientId::new(LICHESS_CLIENT_ID.to_owned()))
        .set_auth_uri(auth_url)
        .set_token_uri(token_url)
        .set_redirect_uri(redirect_url))
}

/// Picks a free loopback port the same way `get_available_addr` does.
pub fn available_loopback_addr() -> Result<SocketAddr, OnlineError> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|error| OnlineError::OAuthServer {
        message: error.to_string(),
    })?;
    listener.local_addr().map_err(|error| OnlineError::OAuthServer {
        message: error.to_string(),
    })
}

/// One authorization attempt: CSRF state, PKCE verifier/challenge and the
/// exact loopback redirect URL. Matches `AuthState::default`.
#[derive(Clone)]
pub struct OAuthSession {
    pub client_id: String,
    pub auth_url: String,
    pub token_url: String,
    pub redirect_uri: String,
    pub socket_addr: Option<SocketAddr>,
    pub csrf_token: String,
    pkce_challenge: PkceCodeChallenge,
    pkce_verifier: String,
}

impl fmt::Debug for OAuthSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OAuthSession")
            .field("client_id", &self.client_id)
            .field("redirect_uri", &self.redirect_uri)
            .field("socket_addr", &self.socket_addr)
            .field("csrf_token", &"<redacted>")
            .field("pkce_verifier", &"<redacted>")
            .finish()
    }
}

impl OAuthSession {
    /// Generates fresh CSRF/PKCE values and binds a loopback redirect URL at
    /// `http://127.0.0.1:<port>/callback`.
    pub fn new() -> Result<Self, OnlineError> {
        let addr = available_loopback_addr()?;
        let redirect = format!("http://{addr}{CALLBACK_PATH}");
        let mut session = Self::with_redirect_uri(&redirect)?;
        session.socket_addr = Some(addr);
        Ok(session)
    }

    /// Deterministic-redirect constructor (tests / custom loopback address).
    pub fn with_redirect_uri(redirect_uri: &str) -> Result<Self, OnlineError> {
        let (pkce_challenge, pkce_verifier) = PkceCodeChallenge::new_random_sha256();
        let csrf_token = CsrfToken::new_random().secret().to_owned();
        let verifier = PkceCodeVerifier::secret(&pkce_verifier).to_owned();
        Ok(Self {
            client_id: LICHESS_CLIENT_ID.to_owned(),
            auth_url: LICHESS_AUTH_URL.to_owned(),
            token_url: LICHESS_TOKEN_URL.to_owned(),
            redirect_uri: redirect_uri.to_owned(),
            socket_addr: None,
            csrf_token,
            pkce_challenge,
            pkce_verifier: verifier,
        })
    }

    pub fn redirect_url(&self) -> Result<RedirectUrl, OnlineError> {
        RedirectUrl::new(self.redirect_uri.clone()).map_err(|error| OnlineError::InvalidUrl {
            url: format!("{}: {error}", self.redirect_uri),
        })
    }

    fn client(&self) -> Result<LichessClient, OnlineError> {
        create_client(self.redirect_url()?)
    }

    /// Builds the Lichess authorization URL with PKCE, CSRF state, scope
    /// `preference:read` and the extra `username` parameter.
    pub fn authorize_url(&self, username: &str) -> Result<String, OnlineError> {
        let client = self.client()?;
        let state = self.csrf_token.clone();
        let (url, _) = client
            .authorize_url(|| CsrfToken::new(state))
            .add_scope(Scope::new(LICHESS_SCOPE.to_owned()))
            .add_extra_param("username", username.to_owned())
            .set_pkce_challenge(self.pkce_challenge.clone())
            .url();
        Ok(url.to_string())
    }

    /// The PKCE verifier is only exposed to the token transport.
    #[allow(dead_code)]
    pub(crate) fn pkce_verifier(&self) -> &str {
        &self.pkce_verifier
    }

    pub fn verify_state(&self, state: &str) -> bool {
        verify_csrf_state(&self.csrf_token, state)
    }

    pub fn code_exchange_request(&self, code: &str) -> CodeExchangeRequest {
        CodeExchangeRequest {
            client_id: self.client_id.clone(),
            auth_url: self.auth_url.clone(),
            token_url: self.token_url.clone(),
            redirect_uri: self.redirect_uri.clone(),
            code: code.to_owned(),
            pkce_verifier: SecretString::new(self.pkce_verifier.clone()),
        }
    }

    pub fn refresh_request(&self, refresh_token: SecretString) -> RefreshTokenExchangeRequest {
        RefreshTokenExchangeRequest {
            client_id: self.client_id.clone(),
            auth_url: self.auth_url.clone(),
            token_url: self.token_url.clone(),
            redirect_uri: self.redirect_uri.clone(),
            refresh_token,
        }
    }

    /// Exchanges an authorization code through the injected transport.
    pub async fn exchange_code(
        &self,
        transport: &dyn OAuthTransport,
        code: &str,
    ) -> Result<OAuthToken, OnlineError> {
        transport
            .exchange_code(self.code_exchange_request(code))
            .await
    }

    /// Refreshes an access token if the server issued a refresh token.
    pub async fn refresh_token(
        &self,
        transport: &dyn OAuthTransport,
        refresh_token: SecretString,
    ) -> Result<OAuthToken, OnlineError> {
        transport
            .refresh_token(self.refresh_request(refresh_token))
            .await
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthCallback {
    pub code: String,
    pub state: String,
}

/// Parses `code` and `state` from a loopback redirect query string, decoding
/// percent/`+` encoding. Missing fields return `None` (axum's `Query` rejects
/// those requests before the handler runs).
pub fn parse_oauth_callback(query: &str) -> Option<OAuthCallback> {
    let mut code = None;
    let mut state = None;
    for (key, value) in parse_query_pairs(query) {
        match key.as_str() {
            "code" => code = Some(value),
            "state" => state = Some(value),
            _ => {}
        }
    }
    Some(OAuthCallback {
        code: code?,
        state: state?,
    })
}

/// Constant-time-ish CSRF comparison (no early return on mismatching bytes).
pub fn verify_csrf_state(expected: &str, actual: &str) -> bool {
    if expected.is_empty() || expected.len() != actual.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in expected.as_bytes().iter().zip(actual.as_bytes()) {
        diff |= a ^ b;
    }
    diff == 0
}

/// Token returned by Lichess (or a refresh endpoint). Debug never prints the
/// secret values.
#[derive(Clone, PartialEq, Eq)]
pub struct OAuthToken {
    pub access_token: SecretString,
    pub refresh_token: Option<SecretString>,
    pub expires_in_seconds: Option<u64>,
}

impl fmt::Debug for OAuthToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OAuthToken")
            .field("access_token", &"<redacted>")
            .field("refresh_token", &self.refresh_token.as_ref().map(|_| "<redacted>"))
            .field("expires_in_seconds", &self.expires_in_seconds)
            .finish()
    }
}

#[derive(Clone)]
pub struct CodeExchangeRequest {
    pub client_id: String,
    pub auth_url: String,
    pub token_url: String,
    pub redirect_uri: String,
    pub code: String,
    pub pkce_verifier: SecretString,
}

impl fmt::Debug for CodeExchangeRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CodeExchangeRequest")
            .field("client_id", &self.client_id)
            .field("token_url", &self.token_url)
            .field("redirect_uri", &self.redirect_uri)
            .field("code", &"<redacted>")
            .field("pkce_verifier", &"<redacted>")
            .finish()
    }
}

#[derive(Clone)]
pub struct RefreshTokenExchangeRequest {
    pub client_id: String,
    pub auth_url: String,
    pub token_url: String,
    pub redirect_uri: String,
    pub refresh_token: SecretString,
}

impl fmt::Debug for RefreshTokenExchangeRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RefreshTokenExchangeRequest")
            .field("client_id", &self.client_id)
            .field("token_url", &self.token_url)
            .field("redirect_uri", &self.redirect_uri)
            .field("refresh_token", &"<redacted>")
            .finish()
    }
}

pub trait OAuthTransport: Send + Sync {
    fn exchange_code<'a>(
        &'a self,
        request: CodeExchangeRequest,
    ) -> BoxFuture<'a, Result<OAuthToken, OnlineError>>;

    fn refresh_token<'a>(
        &'a self,
        request: RefreshTokenExchangeRequest,
    ) -> BoxFuture<'a, Result<OAuthToken, OnlineError>>;
}

/// oauth2 5.0.0 + reqwest (redirect policy none) production transport. Same
/// calls as v0.3.3 `authorize()` in `src-tauri/src/oauth.rs`.
#[derive(Clone)]
pub struct OAuth2Transport {
    http_client: oauth2::reqwest::Client,
}

impl fmt::Debug for OAuth2Transport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OAuth2Transport")
    }
}

impl OAuth2Transport {
    pub fn new() -> Result<Self, OnlineError> {
        let http_client = oauth2::reqwest::Client::builder()
            .redirect(oauth2::reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|error| OnlineError::OAuthTokenExchange {
                message: error.to_string(),
            })?;
        Ok(Self { http_client })
    }

    fn client_for(
        client_id: &str,
        auth_url: &str,
        token_url: &str,
        redirect_uri: &str,
    ) -> Result<LichessClient, OnlineError> {
        let auth = AuthUrl::new(auth_url.to_owned()).map_err(|error| {
            OnlineError::InvalidUrl {
                url: format!("{auth_url}: {error}"),
            }
        })?;
        let token = TokenUrl::new(token_url.to_owned()).map_err(|error| {
            OnlineError::InvalidUrl {
                url: format!("{token_url}: {error}"),
            }
        })?;
        let redirect = RedirectUrl::new(redirect_uri.to_owned()).map_err(|error| {
            OnlineError::InvalidUrl {
                url: format!("{redirect_uri}: {error}"),
            }
        })?;
        Ok(BasicClient::new(ClientId::new(client_id.to_owned()))
            .set_auth_uri(auth)
            .set_token_uri(token)
            .set_redirect_uri(redirect))
    }

    fn convert_token<T: TokenResponse>(token: &T) -> OAuthToken {
        OAuthToken {
            access_token: SecretString::new(token.access_token().secret().clone()),
            refresh_token: token
                .refresh_token()
                .map(|refresh| SecretString::new(refresh.secret().clone())),
            expires_in_seconds: token.expires_in().map(|duration| duration.as_secs()),
        }
    }
}

impl OAuthTransport for OAuth2Transport {
    fn exchange_code<'a>(
        &'a self,
        request: CodeExchangeRequest,
    ) -> BoxFuture<'a, Result<OAuthToken, OnlineError>> {
        Box::pin(async move {
            let client = Self::client_for(
                &request.client_id,
                &request.auth_url,
                &request.token_url,
                &request.redirect_uri,
            )?;
            let token = client
                .exchange_code(AuthorizationCode::new(request.code))
                .set_pkce_verifier(PkceCodeVerifier::new(
                    request.pkce_verifier.expose_secret().to_owned(),
                ))
                .request_async(&self.http_client)
                .await
                .map_err(|error| OnlineError::OAuthTokenExchange {
                    message: error.to_string(),
                })?;
            Ok(Self::convert_token(&token))
        })
    }

    fn refresh_token<'a>(
        &'a self,
        request: RefreshTokenExchangeRequest,
    ) -> BoxFuture<'a, Result<OAuthToken, OnlineError>> {
        Box::pin(async move {
            let client = Self::client_for(
                &request.client_id,
                &request.auth_url,
                &request.token_url,
                &request.redirect_uri,
            )?;
            let refresh = RefreshToken::new(request.refresh_token.expose_secret().to_owned());
            let token = client
                .exchange_refresh_token(&refresh)
                .request_async(&self.http_client)
                .await
                .map_err(|error| OnlineError::OAuthTokenExchange {
                    message: error.to_string(),
                })?;
            Ok(Self::convert_token(&token))
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallbackOutcome {
    /// `None` when CSRF state did not match or the request was malformed; the
    /// response body is always `"authorized"` for state mismatches, matching
    /// the anti-MITM behaviour in v0.3.3.
    pub matched: bool,
    pub token: Option<Result<OAuthToken, OnlineError>>,
}

/// Pure callback handling (used by tests and the local server).
pub async fn handle_callback_query(
    session: &OAuthSession,
    query: &str,
    transport: &dyn OAuthTransport,
) -> (u16, &'static str, CallbackOutcome) {
    let Some(callback) = parse_oauth_callback(query) else {
        return (
            400,
            "bad request",
            CallbackOutcome {
                matched: false,
                token: None,
            },
        );
    };
    if !session.verify_state(&callback.state) {
        // Never let a mismatching state know why: same 200/body, no exchange.
        return (
            200,
            CALLBACK_BODY,
            CallbackOutcome {
                matched: false,
                token: None,
            },
        );
    }
    let result = session.exchange_code(transport, &callback.code).await;
    (
        200,
        CALLBACK_BODY,
        CallbackOutcome {
            matched: true,
            token: Some(result),
        },
    )
}

pub struct CallbackServer {
    pub addr: SocketAddr,
    pub handle: tokio::task::JoinHandle<Result<(), OnlineError>>,
}

impl CallbackServer {
    pub fn abort(&self) {
        self.handle.abort();
    }
}

/// Starts the loopback callback listener. Returns the bound address and a
/// receiver that yields exactly one callback outcome (token or error). Matches
/// v0.3.3's `run_server` (`GET /callback`, responds `"authorized"`), but returns
/// structured errors instead of panicking and never logs the token.
pub async fn spawn_callback_server(
    session: OAuthSession,
    transport: Arc<dyn OAuthTransport>,
    addr: Option<SocketAddr>,
) -> Result<(CallbackServer, mpsc::Receiver<CallbackOutcome>), OnlineError> {
    let addr = addr.or(session.socket_addr).ok_or_else(|| OnlineError::OAuthServer {
        message: "callback address is not configured".to_owned(),
    })?;
    let listener = TokioTcpListener::bind(addr)
        .await
        .map_err(|error| OnlineError::OAuthServer {
            message: error.to_string(),
        })?;
    let bound = listener
        .local_addr()
        .map_err(|error| OnlineError::OAuthServer {
            message: error.to_string(),
        })?;
    let (tx, rx) = mpsc::channel(1);
    let session = Arc::new(session);
    let handle = tokio::spawn(async move {
        loop {
            let (mut stream, _peer) = match listener.accept().await {
                Ok(connection) => connection,
                Err(error) => {
                    return Err(OnlineError::OAuthServer {
                        message: error.to_string(),
                    });
                }
            };
            let mut buffer = vec![0u8; 16 * 1024];
            let read = match tokio::time::timeout(Duration::from_secs(10), stream.read(&mut buffer))
                .await
            {
                Ok(Ok(read)) => read,
                Ok(Err(error)) => {
                    return Err(OnlineError::OAuthServer {
                        message: error.to_string(),
                    });
                }
                Err(_) => continue,
            };
            let request = String::from_utf8_lossy(&buffer[..read]);
            let Some(line) = request.lines().next() else {
                let _ = write_http_response(&mut stream, 400, "bad request").await;
                continue;
            };
            let mut parts = line.split_whitespace();
            let method = parts.next().unwrap_or("");
            let target = parts.next().unwrap_or("");
            if method != "GET" {
                let _ = write_http_response(&mut stream, 405, "method not allowed").await;
                continue;
            }
            let path_and_query = target;
            let (path, query) = path_and_query
                .split_once('?')
                .map_or((path_and_query, ""), |(path, query)| (path, query));
            if path != CALLBACK_PATH {
                let _ = write_http_response(&mut stream, 404, "not found").await;
                continue;
            }
            let (status, body, outcome) =
                handle_callback_query(&session, query, transport.as_ref()).await;
            let _ = write_http_response(&mut stream, status, body).await;
            if outcome.matched || outcome.token.is_some() {
                let _ = tx.send(outcome).await;
            }
        }
    });
    Ok((CallbackServer { addr: bound, handle }, rx))
}

async fn write_http_response(
    stream: &mut tokio::net::TcpStream,
    status: u16,
    body: &str,
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Error",
    };
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).await?;
    stream.shutdown().await
}

/// Convenience: exchange a callback query string synchronously through a
/// transport (used by tests and deep-link OAuth flows).
pub async fn complete_callback(
    session: &OAuthSession,
    query: &str,
    transport: &dyn OAuthTransport,
) -> Result<Option<OAuthToken>, OnlineError> {
    let (_, _, outcome) = handle_callback_query(session, query, transport).await;
    if !outcome.matched {
        return Ok(None);
    }
    match outcome.token {
        Some(result) => result.map(Some),
        None => Ok(None),
    }
}

/// Decodes a percent-encoded query value (public helper for UI callbacks).
pub fn decode_callback_value(value: &str) -> String {
    percent_decode(value, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeOAuth {
        calls: Mutex<Vec<CodeExchangeRequest>>,
    }

    impl OAuthTransport for FakeOAuth {
        fn exchange_code<'a>(
            &'a self,
            request: CodeExchangeRequest,
        ) -> BoxFuture<'a, Result<OAuthToken, OnlineError>> {
            Box::pin(async move {
                self.calls.lock().unwrap().push(request);
                Ok(OAuthToken {
                    access_token: SecretString::new("token-123"),
                    refresh_token: Some(SecretString::new("refresh-456")),
                    expires_in_seconds: Some(3600),
                })
            })
        }

        fn refresh_token<'a>(
            &'a self,
            _request: RefreshTokenExchangeRequest,
        ) -> BoxFuture<'a, Result<OAuthToken, OnlineError>> {
            Box::pin(async move {
                Ok(OAuthToken {
                    access_token: SecretString::new("refreshed"),
                    refresh_token: None,
                    expires_in_seconds: None,
                })
            })
        }
    }

    #[test]
    fn parses_callback_query_with_decoding() {
        let cb = parse_oauth_callback("?code=abc%2F123&state=xyz+789").expect("callback");
        assert_eq!(cb.code, "abc/123");
        assert_eq!(cb.state, "xyz 789");
        assert!(verify_csrf_state("xyz 789", &cb.state));
        assert!(!verify_csrf_state("other", &cb.state));
        assert!(parse_oauth_callback("code=abc").is_none());
    }

    #[test]
    fn authorize_url_has_expected_parameters() {
        let session = OAuthSession::with_redirect_uri("http://127.0.0.1:1234/callback").unwrap();
        let url = session.authorize_url("alice").unwrap();
        let parsed = crate::util::parse_http_url(&url).unwrap();
        assert_eq!(parsed.host, "lichess.org");
        assert_eq!(parsed.path, "/oauth");
        let pairs = crate::util::parse_query_pairs(parsed.query.as_deref().unwrap_or(""));
        let get = |key: &str| {
            pairs
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.as_str())
        };
        assert_eq!(get("client_id"), Some(LICHESS_CLIENT_ID));
        assert_eq!(get("response_type"), Some("code"));
        assert_eq!(get("state"), Some(session.csrf_token.as_str()));
        assert_eq!(get("redirect_uri"), Some("http://127.0.0.1:1234/callback"));
        assert_eq!(get("scope"), Some("preference:read"));
        assert_eq!(get("username"), Some("alice"));
        assert_eq!(get("code_challenge_method"), Some("S256"));
        assert!(get("code_challenge").is_some());
    }

    #[tokio::test]
    async fn matching_state_exchanges_code_and_mismatch_is_silent() {
        let session = OAuthSession::with_redirect_uri("http://127.0.0.1:9/callback").unwrap();
        let transport = FakeOAuth::default();
        let mismatch = handle_callback_query(
            &session,
            "code=abc&state=wrong",
            &transport,
        )
        .await;
        assert_eq!(mismatch.0, 200);
        assert_eq!(mismatch.1, "authorized");
        assert!(!mismatch.2.matched);
        assert!(transport.calls.lock().unwrap().is_empty());

        let query = format!("code=abc&state={}", session.csrf_token);
        let matched = handle_callback_query(&session, &query, &transport).await;
        assert_eq!(matched.0, 200);
        assert_eq!(matched.1, "authorized");
        assert!(matched.2.matched);
        let token = matched.2.token.unwrap().unwrap();
        assert_eq!(token.access_token.expose_secret(), "token-123");
        assert_eq!(transport.calls.lock().unwrap().len(), 1);
        assert_eq!(
            transport.calls.lock().unwrap()[0].pkce_verifier.expose_secret(),
            session.pkce_verifier()
        );
    }

    #[test]
    fn token_debug_redacts_secrets() {
        let token = OAuthToken {
            access_token: SecretString::new("do-not-print"),
            refresh_token: Some(SecretString::new("also-secret")),
            expires_in_seconds: None,
        };
        let debug = format!("{token:?}");
        assert!(!debug.contains("do-not-print"));
        assert!(!debug.contains("also-secret"));
    }

    #[test]
    fn default_scopes_match_v0_3_3() {
        assert_eq!(LICHESS_DEFAULT_SCOPES, &["preference:read"]);
    }
}
