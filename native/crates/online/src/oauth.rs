//! Lichess OAuth configuration and loopback callback query parsing ported
//! from v0.3.3 `src-tauri/src/oauth.rs` (runtime loopback HTTP server wired
//! separately once an async HTTP/OAuth crate is enabled).

use serde::{Deserialize, Serialize};

pub const LICHESS_CLIENT_ID: &str = "app.chess.desktop";
pub const LICHESS_AUTH_URL: &str = "https://lichess.org/oauth";
pub const LICHESS_TOKEN_URL: &str = "https://lichess.org/api/token";
pub const LICHESS_DEFAULT_SCOPES: &[&str] = &["preference:read", "challenge:read", "study:read"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthCallback {
    pub code: String,
    pub state: String,
}

/// Parses `code` and `state` from a loopback redirect query string (`code=...&state=...`).
pub fn parse_oauth_callback(query: &str) -> Option<OAuthCallback> {
    let q = query.trim_start_matches('?');
    let mut code = None;
    let mut state = None;
    for pair in q.split('&') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        match k {
            "code" => code = Some(v.to_owned()),
            "state" => state = Some(v.to_owned()),
            _ => {}
        }
    }
    Some(OAuthCallback {
        code: code?,
        state: state?,
    })
}

/// Checks CSRF state token match using constant-length comparison.
pub fn verify_csrf_state(expected: &str, actual: &str) -> bool {
    !expected.is_empty() && expected.len() == actual.len() && expected == actual
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_callback_query() {
        let cb = parse_oauth_callback("?code=abc123&state=xyz789").expect("callback");
        assert_eq!(cb.code, "abc123");
        assert_eq!(cb.state, "xyz789");
        assert!(verify_csrf_state("xyz789", &cb.state));
        assert!(!verify_csrf_state("other", &cb.state));
    }
}
