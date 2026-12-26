//! CLI argument and deep-link handling ported from v0.3.3
//! `src-tauri/src/main.rs` (`file_from_args`), `src/App.tsx` startup
//! (`open-cli-file`, CLI matches, `getCurrent`/`onOpenUrl`), `src/utils/launch.ts`
//! (`chess://import?url=...`) and `src/routes/__root.tsx` drag-and-drop PGNs.

use std::path::{Path, PathBuf};

use crate::error::PlatformError;
use crate::instance::HandoffPayload;

/// `chess` deep link schemes from `src-tauri/tauri.conf.json`
/// (`plugins.deep-link.desktop.schemes`).
pub const DEEP_LINK_SCHEME: &str = "chess";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeepLinkAction {
    /// `chess://import?url=<game url>`; the caller fetches the PGN and opens it
    /// as an analysis tab (v0.3.3 `handleDeepLink`).
    ImportGameUrl(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeepLink {
    pub raw: String,
    pub action: DeepLinkAction,
}

impl DeepLink {
    pub fn import_url(&self) -> &str {
        match &self.action {
            DeepLinkAction::ImportGameUrl(url) => url,
        }
    }
}

/// Launch event consumed by the app shell. On startup the app processes events
/// in order; a second instance forwards its args/cwd via
/// [`crate::instance::SingleInstance`] and the primary converts them with the
/// same parser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchEvent {
    OpenFile(PathBuf),
    DeepLink(DeepLink),
}

/// Port of `file_from_args` in v0.3.3 `src-tauri/src/main.rs`:
/// accepts one non-flag argument (optionally after `--`), rejects `chess:`
/// URLs and extra arguments, and resolves relative paths against `cwd`.
pub fn file_from_args(args: &[String], cwd: &str) -> Option<String> {
    let mut args = args.iter().skip(1);
    let first = args.next()?;
    let file = if first == "--" {
        args.next()?
    } else if first.starts_with('-') {
        return None;
    } else {
        first
    };
    if args.next().is_some() || file.to_ascii_lowercase().starts_with("chess:") {
        return None;
    }
    Some(
        Path::new(cwd)
            .join(file)
            .to_string_lossy()
            .into_owned(),
    )
}

fn decode_query_component(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let high = (bytes[index + 1] as char).to_digit(16);
                let low = (bytes[index + 2] as char).to_digit(16);
                if let (Some(high), Some(low)) = (high, low) {
                    out.push(((high << 4) | low) as u8);
                    index += 3;
                } else {
                    out.push(bytes[index]);
                    index += 1;
                }
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Parses the `chess` custom-scheme URL like `new URL(urlStr)` in v0.3.3
/// `src/utils/launch.ts`: non-`chess:`/non-`import` URLs return `Ok(None)`;
/// an `import` URL without a non-empty `url` query parameter is an error.
pub fn parse_deep_link(input: &str) -> Result<Option<DeepLink>, PlatformError> {
    let raw = input.trim_matches(|c: char| c <= ' ');
    let Some(colon) = raw.find(':') else {
        return Err(PlatformError::InvalidUrl(format!(
            "URL has no scheme: {input}"
        )));
    };
    let scheme = &raw[..colon];
    if scheme.is_empty()
        || !scheme
            .chars()
            .enumerate()
            .all(|(i, c)| {
                if i == 0 {
                    c.is_ascii_alphabetic()
                } else {
                    c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')
                }
            })
    {
        return Err(PlatformError::InvalidUrl(format!(
            "URL has an invalid scheme: {input}"
        )));
    }
    if !scheme.eq_ignore_ascii_case(DEEP_LINK_SCHEME) {
        return Ok(None);
    }
    let Some(rest) = raw[colon + 1..].strip_prefix("//") else {
        // Non-hierarchical `chess:...` URLs have an empty host in WHATWG URL;
        // v0.3.3 checks `url.host === "import"`, so they are ignored.
        return Ok(None);
    };
    let host_end = rest
        .find(['/', '?', '#'])
        .unwrap_or(rest.len());
    let host = &rest[..host_end];
    if !host.eq_ignore_ascii_case("import") {
        return Ok(None);
    }
    let after_host = &rest[host_end..];
    let query = after_host
        .split_once('?')
        .map(|(_, query)| query.split('#').next().unwrap_or(""))
        .unwrap_or("");
    let mut game_url: Option<String> = None;
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        if decode_query_component(name) == "url" {
            game_url = Some(decode_query_component(value));
            break;
        }
    }
    let Some(game_url) = game_url.filter(|value| !value.is_empty()) else {
        return Err(PlatformError::InvalidUrl(
            "chess://import deep link is missing the `url` parameter".into(),
        ));
    };
    validate_import_game_url(&game_url)?;
    Ok(Some(DeepLink {
        raw: raw.to_owned(),
        action: DeepLinkAction::ImportGameUrl(game_url),
    }))
}

/// Basic validation for a game import URL before it is handed to the HTTP
/// client: only http/https and no whitespace/control characters.
pub fn validate_import_game_url(url: &str) -> Result<(), PlatformError> {
    if url.is_empty() || url.len() > 2048 {
        return Err(PlatformError::InvalidUrl("invalid game URL length".into()));
    }
    if url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(PlatformError::InvalidUrl(
            "game URL contains whitespace or control characters".into(),
        ));
    }
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return Err(PlatformError::InvalidUrl(format!(
            "unsupported game URL scheme: {url}"
        )));
    }
    Ok(())
}

/// Converts argv/cwd into launch events. Mirrors the startup sequence:
/// `tauri-plugin-deep-link::handle_cli_arguments` only treats a single argument
/// with the configured `chess` scheme as a deep link (other args are ignored
/// there), then `file_from_args` handles the PGN path.
pub fn launch_events_from_args(
    args: &[String],
    cwd: &str,
) -> Result<Vec<LaunchEvent>, PlatformError> {
    let mut events = Vec::new();
    let mut rest = args.iter().skip(1);
    let first = rest.next();
    let single_argument = rest.next().is_none();
    if single_argument {
        if let Some(argument) = first {
            if argument.to_ascii_lowercase().starts_with("chess:") {
                if let Some(link) = parse_deep_link(argument)? {
                    events.push(LaunchEvent::DeepLink(link));
                }
                return Ok(events);
            }
        }
    }
    if let Some(file) = file_from_args(args, cwd) {
        events.push(LaunchEvent::OpenFile(PathBuf::from(file)));
    }
    Ok(events)
}

/// Converts a forwarded second-instance payload into launch events.
pub fn launch_events_from_handoff(
    payload: &HandoffPayload,
) -> Result<Vec<LaunchEvent>, PlatformError> {
    launch_events_from_args(&payload.args, &payload.cwd)
}

/// Drag-and-drop handler from `src/routes/__root.tsx`: only `.pgn` files
/// (case-insensitive) are opened.
pub fn pgn_files_from_drop(paths: &[PathBuf]) -> Vec<PathBuf> {
    paths
        .iter()
        .filter(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .map(|extension| extension.eq_ignore_ascii_case("pgn"))
                .unwrap_or(false)
        })
        .cloned()
        .collect()
}

/// Port of `isInTempDir` in v0.3.3 `src/utils/tabs.ts`: normalizes path
/// separators and ASCII case before prefix matching.
pub fn is_in_temp_dir(file_path: &Path, temp_dir: &Path) -> bool {
    fn normalize(path: &Path) -> String {
        let text = path.to_string_lossy().replace('\\', "/");
        let collapsed = text
            .split('/')
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("/");
        collapsed.to_ascii_lowercase()
    }
    let file = normalize(file_path);
    let temp = normalize(temp_dir);
    if temp.is_empty() {
        return false;
    }
    file == temp || file.starts_with(&format!("{temp}/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn file_from_args_matches_v033_rules() {
        assert_eq!(
            file_from_args(&args(&["chess", "game.pgn"]), "/work"),
            Some("/work/game.pgn".into())
        );
        assert_eq!(
            file_from_args(&args(&["chess", "--", "game.pgn"]), "/work"),
            Some("/work/game.pgn".into())
        );
        assert_eq!(
            file_from_args(&args(&["chess", "/abs/game.pgn"]), "/work"),
            Some("/abs/game.pgn".into())
        );
        assert_eq!(file_from_args(&args(&["chess", "--flag"]), "/work"), None);
        assert_eq!(file_from_args(&args(&["chess"]), "/work"), None);
        assert_eq!(
            file_from_args(&args(&["chess", "a.pgn", "b.pgn"]), "/work"),
            None
        );
        assert_eq!(
            file_from_args(&args(&["chess", "CHESS://import?url=x"]), "/work"),
            None
        );
    }

    #[test]
    fn deep_link_parses_import_urls() {
        let link = parse_deep_link("chess://import?url=https%3A%2F%2Flichess.org%2Fabc123")
            .unwrap()
            .unwrap();
        assert_eq!(link.import_url(), "https://lichess.org/abc123");
        assert_eq!(
            link.action,
            DeepLinkAction::ImportGameUrl("https://lichess.org/abc123".into())
        );

        let encoded_plus =
            parse_deep_link("chess://import?url=https%3A%2F%2Flichess.org%2Fa%2Bb")
                .unwrap()
                .unwrap();
        assert_eq!(encoded_plus.import_url(), "https://lichess.org/a+b");

        assert!(parse_deep_link("chess://import").is_err());
        assert!(parse_deep_link("chess://import?url=").is_err());
        assert!(parse_deep_link("chess://import?url=javascript%3Aalert(1)").is_err());
        assert_eq!(parse_deep_link("https://example.com/x").unwrap(), None);
        assert_eq!(parse_deep_link("chess://other?url=x").unwrap(), None);
        assert_eq!(parse_deep_link("chess:import?url=x").unwrap(), None);
        assert!(parse_deep_link("not a url").is_err());
    }

    #[test]
    fn launch_events_cover_cli_and_deep_links() {
        let events = launch_events_from_args(&args(&["chess", "game.pgn"]), "/work").unwrap();
        assert_eq!(events, vec![LaunchEvent::OpenFile(PathBuf::from("/work/game.pgn"))]);

        let events = launch_events_from_args(
            &args(&["chess", "chess://import?url=https%3A%2F%2Fchess.com%2Fgame%2Flive%2F1"]),
            "/work",
        )
        .unwrap();
        assert_eq!(events.len(), 1);
        match &events[0] {
            LaunchEvent::DeepLink(link) => {
                assert_eq!(link.import_url(), "https://chess.com/game/live/1")
            }
            other => panic!("unexpected {other:?}"),
        }

        // Deep-link plugin only handles a single argument; file_from_args also
        // rejects the extra argument.
        assert!(launch_events_from_args(&args(&["chess", "chess://import?url=x", "a.pgn"]), "/w")
            .unwrap()
            .is_empty());
        assert_eq!(
            launch_events_from_handoff(&HandoffPayload {
                args: args(&["chess", "a.pgn"]),
                cwd: "/tmp".into(),
            })
            .unwrap(),
            vec![LaunchEvent::OpenFile(PathBuf::from("/tmp/a.pgn"))]
        );
    }

    #[test]
    fn drop_filter_accepts_only_pgn_extension_case_insensitively() {
        let paths = vec![
            PathBuf::from("/a/Game.PGN"),
            PathBuf::from("/a/notes.txt"),
            PathBuf::from("/a/b.pgn"),
            PathBuf::from("/a/pgn"),
        ];
        assert_eq!(
            pgn_files_from_drop(&paths),
            vec![PathBuf::from("/a/Game.PGN"), PathBuf::from("/a/b.pgn")]
        );
    }

    #[test]
    fn temp_dir_detection_normalizes_separators_and_case() {
        assert!(is_in_temp_dir(
            Path::new("C:\\Temp\\Chess\\tab.pgn"),
            Path::new("c:/temp")
        ));
        assert!(!is_in_temp_dir(
            Path::new("/tmp2/tab.pgn"),
            Path::new("/tmp")
        ));
    }
}
