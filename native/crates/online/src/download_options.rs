//! Lichess/Chess.com download options ported from
//! `src/utils/downloadOptions.ts` (v0.3.3).

use chess_core::Variant;
use serde::{Deserialize, Serialize};

use crate::error::OnlineError;
use crate::util::{encode_uri_component, query_string};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DownloadSpeed {
    UltraBullet,
    Bullet,
    Blitz,
    Rapid,
    Classical,
    Correspondence,
}

impl DownloadSpeed {
    pub const ALL: [Self; 6] = [
        Self::UltraBullet,
        Self::Bullet,
        Self::Blitz,
        Self::Rapid,
        Self::Classical,
        Self::Correspondence,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UltraBullet => "ultraBullet",
            Self::Bullet => "bullet",
            Self::Blitz => "blitz",
            Self::Rapid => "rapid",
            Self::Classical => "classical",
            Self::Correspondence => "correspondence",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "ultraBullet" => Self::UltraBullet,
            "bullet" => Self::Bullet,
            "blitz" => Self::Blitz,
            "rapid" => Self::Rapid,
            "classical" => Self::Classical,
            "correspondence" => Self::Correspondence,
            _ => return None,
        })
    }

    /// Locale key from `TimeControl.*` (`DownloadGamesModal.speedLabel`).
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::UltraBullet => "TimeControl.UltraBullet",
            Self::Bullet => "TimeControl.Bullet",
            Self::Blitz => "TimeControl.Blitz",
            Self::Rapid => "TimeControl.Rapid",
            Self::Classical => "TimeControl.Classical",
            Self::Correspondence => "TimeControl.Correspondence",
        }
    }
}

pub const DOWNLOAD_SPEEDS: [DownloadSpeed; 6] = DownloadSpeed::ALL;

/// What the user chose to download from an account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadOptions {
    pub variants: Vec<Variant>,
    pub speeds: Vec<DownloadSpeed>,
    pub rated: bool,
    pub casual: bool,
    /// Epoch milliseconds, inclusive.
    pub since: Option<i64>,
    /// Epoch milliseconds, inclusive.
    pub until: Option<i64>,
}

impl Default for DownloadOptions {
    fn default() -> Self {
        Self {
            variants: Vec::new(),
            speeds: Vec::new(),
            rated: true,
            casual: true,
            since: None,
            until: None,
        }
    }
}

fn lichess_perf_for_speed(speed: DownloadSpeed) -> &'static str {
    speed.as_str()
}

fn lichess_perf_for_variant(variant: Variant) -> Option<&'static str> {
    Some(match variant {
        Variant::Chess960 => "chess960",
        Variant::Antichess => "antichess",
        Variant::Atomic => "atomic",
        Variant::Crazyhouse => "crazyhouse",
        Variant::Horde => "horde",
        Variant::KingOfTheHill => "kingOfTheHill",
        Variant::RacingKings => "racingKings",
        Variant::ThreeCheck => "threeCheck",
        Variant::Standard => return None,
    })
}

/// Lichess perf types for the selected variants and speeds, preserving the
/// first-seen order of the JavaScript `Set`.
pub fn lichess_perf_types(options: &DownloadOptions) -> Vec<String> {
    let mut perfs = Vec::new();
    for &variant in &options.variants {
        if variant == Variant::Standard {
            for &speed in &options.speeds {
                let perf = lichess_perf_for_speed(speed);
                if !perfs.iter().any(|existing| existing == perf) {
                    perfs.push(perf.to_owned());
                }
            }
        } else if let Some(perf) = lichess_perf_for_variant(variant) {
            if !perfs.iter().any(|existing| existing == perf) {
                perfs.push(perf.to_owned());
            }
        }
    }
    perfs
}

/// URL builder from `downloadOptions.ts` (`buildLichessDownloadUrl`).
pub fn build_lichess_download_url(
    base_url: &str,
    player: &str,
    options: &DownloadOptions,
) -> String {
    let mut params: Vec<(&str, String)> = Vec::new();
    let perfs = lichess_perf_types(options);
    if !perfs.is_empty() {
        params.push(("perfType", perfs.join(",")));
    }
    // Omit `rated` to download both rated and casual games.
    if options.rated != options.casual {
        params.push(("rated", options.rated.to_string()));
    }
    if let Some(since) = options.since {
        params.push(("since", since.to_string()));
    }
    if let Some(until) = options.until {
        params.push(("until", until.to_string()));
    }
    params.push(("sort", "dateAsc".to_owned()));
    params.push(("clocks", "true".to_owned()));
    format!(
        "{base_url}/games/user/{}?{}",
        encode_uri_component(player),
        query_string(&params)
    )
}

pub fn chess_com_rules_to_variant_key(rules: &str) -> Option<Variant> {
    Some(match rules.to_lowercase().as_str() {
        "chess" => Variant::Standard,
        "chess960" => Variant::Chess960,
        "crazyhouse" => Variant::Crazyhouse,
        "kingofthehill" => Variant::KingOfTheHill,
        "threecheck" => Variant::ThreeCheck,
        "atomic" => Variant::Atomic,
        "horde" => Variant::Horde,
        _ => return None,
    })
}

fn chess_com_time_class(time_class: &str) -> Option<DownloadSpeed> {
    Some(match time_class.to_lowercase().as_str() {
        "ultrabullet" => DownloadSpeed::UltraBullet,
        "bullet" => DownloadSpeed::Bullet,
        "blitz" => DownloadSpeed::Blitz,
        "rapid" => DownloadSpeed::Rapid,
        "classical" => DownloadSpeed::Classical,
        "daily" => DownloadSpeed::Correspondence,
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChessComGameMeta {
    pub rules: String,
    #[serde(default)]
    pub time_class: Option<String>,
    pub rated: bool,
    /// Epoch seconds in the Chess.com API.
    pub end_time: i64,
}

fn find_multiline_variant_line(pgn: &str) -> Option<usize> {
    let bytes = pgn.as_bytes();
    let mut line_start = 0usize;
    while line_start <= bytes.len() {
        let line_end = match pgn[line_start..].find('\n') {
            Some(offset) => line_start + offset,
            None => bytes.len(),
        };
        let line = &pgn[line_start..line_end];
        if let Some(rest) = line.strip_prefix("[Variant") {
            if rest.chars().next().is_some_and(char::is_whitespace) {
                return Some(line_start);
            }
        }
        if line_end == bytes.len() {
            break;
        }
        line_start = line_end + 1;
    }
    None
}

fn find_header_end(pgn: &str) -> Option<(usize, usize)> {
    let bytes = pgn.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'\n' {
            // \n\n or \n\r\n
            if index + 1 < bytes.len() && bytes[index + 1] == b'\n' {
                return Some((index, 2));
            }
            if index + 2 < bytes.len()
                && bytes[index + 1] == b'\r'
                && bytes[index + 2] == b'\n'
            {
                return Some((index, 3));
            }
        }
        if bytes[index] == b'\r'
            && index + 1 < bytes.len()
            && bytes[index + 1] == b'\n'
        {
            // \r\n\r\n or \r\n\n
            if index + 3 < bytes.len()
                && bytes[index + 2] == b'\r'
                && bytes[index + 3] == b'\n'
            {
                return Some((index, 4));
            }
            if index + 2 < bytes.len() && bytes[index + 2] == b'\n' {
                return Some((index, 3));
            }
        }
        index += 1;
    }
    None
}

/// Writes the canonical `Variant` header from Chess.com's API `rules` field.
/// Bughouse cannot be represented by the app and is dropped (`null`).
pub fn ensure_variant_tag(pgn: Option<&str>, rules: &str) -> Option<String> {
    let pgn = pgn?;
    if rules.to_lowercase() == "bughouse" {
        return None;
    }
    let Some(key) = chess_com_rules_to_variant_key(rules) else {
        return Some(pgn.to_owned());
    };
    if key == Variant::Standard {
        return Some(pgn.to_owned());
    }
    let name = key.pgn_header();
    if let Some(line_start) = find_multiline_variant_line(pgn) {
        let line_end = pgn[line_start..]
            .find('\n')
            .map_or(pgn.len(), |offset| line_start + offset);
        let line = &pgn[line_start..line_end];
        let rest = &line["[Variant".len()..];
        let trimmed_start = rest.trim_start();
        if !trimmed_start.is_empty() && line.ends_with(']') && !trimmed_start[..trimmed_start.len() - 1].contains(']') {
            let mut out = String::with_capacity(pgn.len() + name.len());
            out.push_str(&pgn[..line_start]);
            out.push_str(&format!("[Variant \"{name}\"]"));
            out.push_str(&pgn[line_end..]);
            return Some(out);
        }
        return Some(pgn.to_owned());
    }
    let Some((header_end, matched_len)) = find_header_end(pgn) else {
        return Some(pgn.to_owned());
    };
    let separator = if pgn[header_end..].starts_with("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut out = String::with_capacity(pgn.len() + name.len() + 16);
    out.push_str(&pgn[..header_end]);
    out.push_str(separator);
    out.push_str(&format!("[Variant \"{name}\"]"));
    out.push_str(&pgn[header_end..]);
    let _ = matched_len;
    Some(out)
}

pub fn chess_com_game_matches(game: &ChessComGameMeta, options: &DownloadOptions) -> bool {
    if game.rated && !options.rated {
        return false;
    }
    if !game.rated && !options.casual {
        return false;
    }
    let Some(variant) = chess_com_rules_to_variant_key(&game.rules) else {
        return false;
    };
    if !options.variants.contains(&variant) {
        return false;
    }
    // Time control narrows standard games; variant games in both APIs keep
    // every speed.
    if variant == Variant::Standard {
        if let Some(speed) = game
            .time_class
            .as_deref()
            .and_then(chess_com_time_class)
        {
            if !options.speeds.contains(&speed) {
                return false;
            }
        }
    }
    let played_at = game.end_time.saturating_mul(1000);
    if let Some(since) = options.since {
        if played_at < since {
            return false;
        }
    }
    if let Some(until) = options.until {
        if played_at > until {
            return false;
        }
    }
    true
}

pub fn is_download_options_valid(options: &DownloadOptions) -> bool {
    if !options.rated && !options.casual {
        return false;
    }
    if options.variants.is_empty() {
        return false;
    }
    if options.variants.contains(&Variant::Standard) && options.speeds.is_empty() {
        return false;
    }
    if let (Some(since), Some(until)) = (options.since, options.until) {
        if since > until {
            return false;
        }
    }
    true
}

pub fn validate_download_options(options: &DownloadOptions) -> Result<(), OnlineError> {
    if is_download_options_valid(options) {
        Ok(())
    } else {
        Err(OnlineError::InvalidDownloadOptions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_variants() -> Vec<Variant> {
        Variant::ALL.to_vec()
    }

    fn options() -> DownloadOptions {
        DownloadOptions {
            variants: all_variants(),
            speeds: DOWNLOAD_SPEEDS.to_vec(),
            rated: true,
            casual: true,
            since: None,
            until: None,
        }
    }

    #[test]
    fn covers_every_variant_and_speed_by_default() {
        let perfs = lichess_perf_types(&options());
        for perf in [
            "ultraBullet",
            "bullet",
            "blitz",
            "rapid",
            "classical",
            "correspondence",
            "chess960",
            "antichess",
            "atomic",
            "crazyhouse",
            "horde",
            "kingOfTheHill",
            "racingKings",
            "threeCheck",
        ] {
            assert!(perfs.iter().any(|item| item == perf), "missing {perf}");
        }
    }

    #[test]
    fn keeps_variant_games_regardless_of_speed_selection() {
        let options = DownloadOptions {
            variants: vec![Variant::Crazyhouse],
            speeds: vec![],
            ..options()
        };
        assert_eq!(
            lichess_perf_types(&options),
            vec!["crazyhouse".to_owned()]
        );
    }

    #[test]
    fn uses_speeds_for_standard_games() {
        let options = DownloadOptions {
            variants: vec![Variant::Standard],
            speeds: vec![DownloadSpeed::Blitz, DownloadSpeed::Bullet],
            ..options()
        };
        assert_eq!(
            lichess_perf_types(&options),
            vec!["blitz".to_owned(), "bullet".to_owned()]
        );
    }

    #[test]
    fn omits_rated_for_both_and_sets_single_kind() {
        let both = build_lichess_download_url("https://lichess.org", "me", &options());
        assert!(!both.contains("rated="));
        let rated = build_lichess_download_url(
            "https://lichess.org",
            "me",
            &DownloadOptions {
                casual: false,
                ..options()
            },
        );
        assert!(rated.contains("rated=true"));
        let casual = build_lichess_download_url(
            "https://lichess.org",
            "me",
            &DownloadOptions {
                rated: false,
                ..options()
            },
        );
        assert!(casual.contains("rated=false"));
    }

    #[test]
    fn builds_variant_only_url_for_magnus() {
        let url = build_lichess_download_url(
            "https://lichess.org",
            "DrNykterstein",
            &DownloadOptions {
                variants: vec![Variant::Crazyhouse],
                speeds: vec![],
                ..options()
            },
        );
        assert!(url.starts_with("https://lichess.org/games/user/DrNykterstein?"));
        assert!(url.contains("perfType=crazyhouse"));
        assert!(!url.contains("rated="));
    }

    #[test]
    fn filters_chesscom_games_like_v0_3_3() {
        let game = ChessComGameMeta {
            rules: "chess".to_owned(),
            time_class: Some("blitz".to_owned()),
            rated: true,
            end_time: 1_700_000_000,
        };
        assert!(chess_com_game_matches(&game, &options()));
        assert!(!chess_com_game_matches(
            &game,
            &DownloadOptions {
                rated: false,
                ..options()
            }
        ));
        assert!(!chess_com_game_matches(
            &ChessComGameMeta {
                rated: false,
                ..game.clone()
            },
            &DownloadOptions {
                casual: false,
                ..options()
            }
        ));
        assert!(chess_com_game_matches(
            &ChessComGameMeta {
                rules: "crazyhouse".to_owned(),
                time_class: Some("bullet".to_owned()),
                ..game.clone()
            },
            &DownloadOptions {
                variants: vec![Variant::Crazyhouse],
                speeds: vec![DownloadSpeed::Blitz],
                ..options()
            }
        ));
        assert!(!chess_com_game_matches(
            &ChessComGameMeta {
                rules: "bughouse".to_owned(),
                ..game
            },
            &options()
        ));
    }

    #[test]
    fn writes_variant_header_without_overwriting_crlf() {
        let pgn = "[Event \"Blitz\"]\n\n1. e4 e5 1-0";
        let tagged = ensure_variant_tag(Some(pgn), "crazyhouse").unwrap();
        assert!(tagged.contains("[Variant \"Crazyhouse\"]"));
        assert!(tagged.ends_with("\n\n1. e4 e5 1-0"));
        let existing = "[Event \"X\"]\n[Variant \"Standard\"]\n\n1. e4 *";
        let replaced = ensure_variant_tag(Some(existing), "atomic").unwrap();
        assert!(replaced.contains("[Variant \"Atomic\"]"));
        assert!(!replaced.contains("Standard"));
        assert_eq!(ensure_variant_tag(Some(pgn), "bughouse"), None);
        assert_eq!(ensure_variant_tag(None, "chess"), None);
        assert_eq!(ensure_variant_tag(Some("[Event \"x\"]\n\n1. e4 *"), "chess"), Some("[Event \"x\"]\n\n1. e4 *".to_owned()));
    }

    #[test]
    fn validates_options() {
        assert!(is_download_options_valid(&options()));
        assert!(!is_download_options_valid(&DownloadOptions {
            rated: false,
            casual: false,
            ..options()
        }));
        assert!(!is_download_options_valid(&DownloadOptions {
            variants: vec![],
            ..options()
        }));
        assert!(!is_download_options_valid(&DownloadOptions {
            speeds: vec![],
            ..options()
        }));
        assert!(is_download_options_valid(&DownloadOptions {
            variants: vec![Variant::Crazyhouse],
            speeds: vec![],
            ..options()
        }));
        assert!(!is_download_options_valid(&DownloadOptions {
            since: Some(2000),
            until: Some(1000),
            ..options()
        }));
    }
}
