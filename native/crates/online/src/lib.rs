//! GPUI-independent online services, accounts and update foundation for the
//! native Chess rewrite (v0.3.3 / `6ec75e5` behaviour).
//!
//! Modules:
//! - [`http`] / [`download`]: reqwest transport, User-Agent/headers, typed
//!   error mapping, bounded streaming downloads/cancellation, archive
//!   extraction, rate limiter and fixed-capacity cache.
//! - [`oauth`]: Lichess OAuth PKCE/CSRF authorization URL, loopback callback
//!   server, token exchange and refresh.
//! - [`lichess`] / [`chesscom`] / [`explorer`] / [`chessdb`]: accounts,
//!   stats, explorer requests, cloud evaluations, tablebase, FIDE lookup,
//!   game download/import and TCN decoding.
//! - [`download_options`]: Lichess/Chess.com account game filters and URLs.
//! - [`session`]: `sessions` localStorage session model and merge helpers.
//! - [`updater`]: update channels, managed states, latest.json flow, semver
//!   comparison and artifact download.
//! - [`polyglot`] / [`polyglot_book`] / [`opening_training`] /
//!   [`opening_book`]: Polyglot books, Lucas `.lkop`, bundled book registry,
//!   opening training policy and SQLite/JSON opening book support.
//! - [`engines`] / [`engine_catalog`] / [`default_engines`]: engine schemas,
//!   variant capability, public engine catalog, default/fun/GPU engines.
//! - [`catalogs`] / [`training_resources`]: public database/puzzle/GM/training
//!   resource catalogs.
//!
//! No UI dependency; all network calls accept `&dyn HttpTransport` so tests
//! use a fake transport. Tokens are wrapped in [`secret::SecretString`] and
//! are never logged.

pub mod catalogs;
pub mod chesscom;
pub mod chessdb;
pub mod default_engines;
pub mod download;
pub mod download_options;
pub mod engine_catalog;
pub mod engines;
pub mod error;
pub mod explorer;
pub mod http;
pub mod keys;
pub mod lichess;
pub mod oauth;
pub mod opening_book;
pub mod opening_training;
pub mod polyglot;
pub mod polyglot_book;
pub mod secret;
pub mod session;
pub mod training_resources;
pub mod updater;
pub mod util;

use serde::{Deserialize, Serialize};

pub use error::{LichessExplorerKind, Message, OnlineError, Service};
pub use http::{
    api_headers, current_user_agent, user_agent, CancelToken, DownloadRequest, DownloadSummary,
    HttpMethod, HttpRequest, HttpResponse, HttpTransport, ReqwestTransport,
};
pub use oauth::{
    LICHESS_AUTH_URL, LICHESS_CLIENT_ID, LICHESS_DEFAULT_SCOPES, LICHESS_TOKEN_URL,
    OAuthCallback, OAuthSession, OAuthToken, OAuthTransport, parse_oauth_callback,
    verify_csrf_state,
};
pub use secret::SecretString;
pub use updater::{
    UpdateChannel, UpdateChannelExt, UpdateCheck, check_for_update, parse_channel, update_channel,
};

/// Progress payload matching v0.3.3 bindings `ProgressEvent`
/// (`src/bindings/generated.ts`) emitted by `download_file`/account downloads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProgressEvent {
    pub id: String,
    pub progress: f32,
    pub finished: bool,
}
