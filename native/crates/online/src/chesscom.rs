//! Chess.com game import helper delegated from `lichess::get_game_from_url`.

use crate::error::{OnlineError, Service};
use crate::http::{HttpRequest, HttpTransport};

/// Fetches a Chess.com game page/PGN via the provided [`HttpTransport`].
pub async fn get_chesscom_game(
    transport: &dyn HttpTransport,
    url: &str,
) -> Result<String, OnlineError> {
    let request = HttpRequest::get(Service::ChessCom, url.to_owned());
    let response = transport.send(request).await?;
    if !response.is_success() {
        return Err(OnlineError::HttpStatus {
            service: Service::ChessCom,
            url: url.to_owned(),
            status: response.status,
            status_text: response.status_text,
        });
    }
    Ok(response.text())
}
