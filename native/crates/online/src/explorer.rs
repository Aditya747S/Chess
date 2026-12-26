//! Lichess opening-explorer option schemas and query builders ported from
//! `src/utils/lichess/explorer.ts` (v0.3.3). Variant keys are preserved
//! exactly (`chess960`, `kingOfTheHill`, `threeCheck`, `fromPosition`, ...).

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::download_options::DownloadSpeed;
use crate::util::{form_url_encode, format_iso8601_utc, parse_timestamp, year_month_from_epoch_ms};

pub use crate::download_options::DownloadSpeed as LichessGameSpeed;

pub const LICHESS_VARIANTS: [&str; 10] = [
    "standard",
    "chess960",
    "crazyhouse",
    "antichess",
    "atomic",
    "horde",
    "kingOfTheHill",
    "racingKings",
    "threeCheck",
    "fromPosition",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LichessVariant {
    #[serde(rename = "standard")]
    Standard,
    #[serde(rename = "chess960")]
    Chess960,
    #[serde(rename = "crazyhouse")]
    Crazyhouse,
    #[serde(rename = "antichess")]
    Antichess,
    #[serde(rename = "atomic")]
    Atomic,
    #[serde(rename = "horde")]
    Horde,
    #[serde(rename = "kingOfTheHill")]
    KingOfTheHill,
    #[serde(rename = "racingKings")]
    RacingKings,
    #[serde(rename = "threeCheck")]
    ThreeCheck,
    #[serde(rename = "fromPosition")]
    FromPosition,
}

impl LichessVariant {
    pub const ALL: [Self; 10] = [
        Self::Standard,
        Self::Chess960,
        Self::Crazyhouse,
        Self::Antichess,
        Self::Atomic,
        Self::Horde,
        Self::KingOfTheHill,
        Self::RacingKings,
        Self::ThreeCheck,
        Self::FromPosition,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Chess960 => "chess960",
            Self::Crazyhouse => "crazyhouse",
            Self::Antichess => "antichess",
            Self::Atomic => "atomic",
            Self::Horde => "horde",
            Self::KingOfTheHill => "kingOfTheHill",
            Self::RacingKings => "racingKings",
            Self::ThreeCheck => "threeCheck",
            Self::FromPosition => "fromPosition",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|variant| variant.as_str() == value)
    }
}

pub const LICHESS_RATINGS: [u32; 9] = [0, 1000, 1200, 1400, 1600, 1800, 2000, 2200, 2500];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExplorerColor {
    #[default]
    White,
    Black,
}

impl ExplorerColor {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::White => "white",
            Self::Black => "black",
        }
    }
}

fn date_to_string<S>(value: &Option<i64>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match value {
        Some(ms) => serializer.serialize_some(&format_iso8601_utc(*ms)),
        None => serializer.serialize_none(),
    }
}

fn date_from_string<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum RawDate {
        Number(i64),
        Float(f64),
        String(String),
        Null,
    }

    let raw = Option::<RawDate>::deserialize(deserializer)?;
    match raw {
        None | Some(RawDate::Null) => Ok(None),
        Some(RawDate::Number(value)) => Ok(Some(value)),
        Some(RawDate::Float(value)) if value.is_finite() => Ok(Some(value as i64)),
        Some(RawDate::String(value)) => parse_timestamp(&value)
            .map(Some)
            .ok_or_else(|| serde::de::Error::custom("invalid date")),
        Some(RawDate::Float(_)) => Err(serde::de::Error::custom("invalid date")),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LichessGamesOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<LichessVariant>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speeds: Option<Vec<LichessGameSpeed>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratings: Option<Vec<u32>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "date_to_string",
        deserialize_with = "date_from_string"
    )]
    pub since: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "date_to_string",
        deserialize_with = "date_from_string"
    )]
    pub until: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moves: Option<u32>,
    #[serde(rename = "topGames", default, skip_serializing_if = "Option::is_none")]
    pub top_games: Option<u32>,
    #[serde(rename = "recentGames", default, skip_serializing_if = "Option::is_none")]
    pub recent_games: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player: Option<String>,
    #[serde(default)]
    pub color: ExplorerColor,
}

impl Default for LichessGamesOptions {
    fn default() -> Self {
        // Matches `lichessOptionsAtom` default in src/state/atoms.ts.
        Self {
            variant: None,
            speeds: Some(vec![
                LichessGameSpeed::Bullet,
                LichessGameSpeed::Blitz,
                LichessGameSpeed::Rapid,
                LichessGameSpeed::Classical,
                LichessGameSpeed::Correspondence,
            ]),
            ratings: Some(vec![1000, 1200, 1400, 1600, 1800, 2000, 2200, 2500]),
            since: None,
            until: None,
            moves: None,
            top_games: None,
            recent_games: None,
            player: None,
            color: ExplorerColor::White,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MasterGamesOptions {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "date_to_string",
        deserialize_with = "date_from_string"
    )]
    pub since: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "date_to_string",
        deserialize_with = "date_from_string"
    )]
    pub until: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moves: Option<u32>,
    #[serde(rename = "topGames", default, skip_serializing_if = "Option::is_none")]
    pub top_games: Option<u32>,
}

fn date_query_year_month(ms: i64) -> String {
    let (year, month) = year_month_from_epoch_ms(ms);
    format!("{year}-{month}")
}

fn date_query_year(ms: i64) -> String {
    let (year, _) = year_month_from_epoch_ms(ms);
    format!("{year}")
}

fn form_query(params: &[(&str, String)]) -> String {
    let mut out = String::new();
    for (index, (key, value)) in params.iter().enumerate() {
        if index > 0 {
            out.push('&');
        }
        out.push_str(&form_url_encode(key));
        out.push('=');
        out.push_str(&form_url_encode(value));
    }
    out
}

/// `getLichessGamesQueryParams` from `src/utils/lichess/explorer.ts`.
/// Uses `URLSearchParams` encoding (spaces as `+`, commas as `%2C`).
pub fn get_lichess_games_query_params(
    fen: &str,
    options: Option<&LichessGamesOptions>,
) -> String {
    let Some(options) = options else {
        return String::new();
    };
    let mut params: Vec<(&str, String)> = Vec::new();
    params.push(("fen", fen.to_owned()));
    if let Some(player) = options.player.as_deref().filter(|player| !player.is_empty()) {
        params.push(("player", player.to_owned()));
        params.push(("color", options.color.as_str().to_owned()));
    }
    if let Some(variant) = options.variant {
        params.push(("variant", variant.as_str().to_owned()));
    }
    if let Some(speeds) = options.speeds.as_ref().filter(|speeds| !speeds.is_empty()) {
        params.push((
            "speeds",
            speeds
                .iter()
                .map(|speed| speed.as_str())
                .collect::<Vec<_>>()
                .join(","),
        ));
    }
    if let Some(ratings) = options.ratings.as_ref().filter(|ratings| !ratings.is_empty()) {
        params.push((
            "ratings",
            ratings
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(","),
        ));
    }
    if let Some(since) = options.since {
        params.push(("since", date_query_year_month(since)));
    }
    if let Some(until) = options.until {
        params.push(("until", date_query_year_month(until)));
    }
    if let Some(moves) = options.moves {
        params.push(("moves", moves.to_string()));
    }
    if let Some(top_games) = options.top_games.filter(|value| *value <= 4) {
        params.push(("topGames", top_games.to_string()));
    }
    if let Some(recent_games) = options.recent_games.filter(|value| *value <= 4) {
        params.push(("recentGames", recent_games.to_string()));
    }
    form_query(&params)
}

/// `getMasterGamesQueryParams`: raw string concatenation without URL encoding
/// (preserved exactly from v0.3.3).
pub fn get_master_games_query_params(
    fen: &str,
    options: Option<&MasterGamesOptions>,
) -> String {
    let Some(options) = options else {
        return String::new();
    };
    let mut parts: Vec<String> = Vec::new();
    parts.push(format!("fen={fen}"));
    if let Some(since) = options.since {
        parts.push(format!("since={}", date_query_year(since)));
    }
    if let Some(until) = options.until {
        parts.push(format!("until={}", date_query_year(until)));
    }
    if let Some(moves) = options.moves {
        parts.push(format!("moves={moves}"));
    }
    if let Some(top_games) = options.top_games.filter(|value| *value <= 15) {
        parts.push(format!("topGames={top_games}"));
    }
    parts.join("&")
}

pub fn validate_lichess_games_options(options: &LichessGamesOptions) -> Result<(), String> {
    if let Some(ratings) = &options.ratings {
        for rating in ratings {
            if !LICHESS_RATINGS.contains(rating) {
                return Err(format!("invalid Lichess rating {rating}"));
            }
        }
    }
    if let Some(since) = options.since {
        if since < -62_135_596_800_000 {
            return Err("date before year 1".to_owned());
        }
    }
    if let Some(top_games) = options.top_games {
        if top_games > 4 {
            return Err("topGames must be <= 4".to_owned());
        }
    }
    if let Some(recent_games) = options.recent_games {
        if recent_games > 4 {
            return Err("recentGames must be <= 4".to_owned());
        }
    }
    Ok(())
}

pub fn validate_master_games_options(options: &MasterGamesOptions) -> Result<(), String> {
    if let Some(top_games) = options.top_games {
        if top_games > 15 {
            return Err("topGames must be <= 15".to_owned());
        }
    }
    Ok(())
}

/// Parses persisted localStorage JSON for `lichess-all-options`.
pub fn parse_lichess_games_options(json: &str) -> Result<LichessGamesOptions, String> {
    let options: LichessGamesOptions =
        serde_json::from_str(json).map_err(|error| error.to_string())?;
    validate_lichess_games_options(&options)?;
    Ok(options)
}

/// Parses persisted localStorage JSON for `lichess-master-options`.
pub fn parse_master_games_options(json: &str) -> Result<MasterGamesOptions, String> {
    let options: MasterGamesOptions =
        serde_json::from_str(json).map_err(|error| error.to_string())?;
    validate_master_games_options(&options)?;
    Ok(options)
}

/// Serializes options the same way `JSON.stringify(Date)` stores them (ISO
/// strings with milliseconds in UTC).
pub fn serialize_lichess_games_options(options: &LichessGamesOptions) -> Result<String, String> {
    validate_lichess_games_options(options)?;
    serde_json::to_string(options).map_err(|error| error.to_string())
}

pub fn serialize_master_games_options(options: &MasterGamesOptions) -> Result<String, String> {
    validate_master_games_options(options)?;
    serde_json::to_string(options).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_lichess_query_params_in_source_order() {
        let options = LichessGamesOptions {
            variant: Some(LichessVariant::KingOfTheHill),
            speeds: Some(vec![LichessGameSpeed::Blitz, LichessGameSpeed::Rapid]),
            ratings: Some(vec![1600, 1800]),
            since: Some(0),
            until: Some(1_700_000_000_000),
            moves: Some(12),
            top_games: Some(4),
            recent_games: Some(2),
            player: Some("alice".to_owned()),
            color: ExplorerColor::Black,
            ..Default::default()
        };
        let query = get_lichess_games_query_params("8/8/8/8/8/8/8/K6k w - - 0 1", Some(&options));
        assert_eq!(
            query,
            "fen=8%2F8%2F8%2F8%2F8%2F8%2F8%2FK6k+w+-+-+0+1&player=alice&color=black&variant=kingOfTheHill&speeds=blitz%2Crapid&ratings=1600%2C1800&since=1970-1&until=2023-11&moves=12&topGames=4&recentGames=2"
        );
    }

    #[test]
    fn omits_empty_player_and_out_of_range_top_games() {
        let options = LichessGamesOptions {
            player: Some(String::new()),
            top_games: Some(5),
            recent_games: Some(5),
            speeds: Some(Vec::new()),
            ratings: Some(Vec::new()),
            ..Default::default()
        };
        let query = get_lichess_games_query_params("fen", Some(&options));
        assert_eq!(query, "fen=fen");
    }

    #[test]
    fn builds_master_query_with_raw_fen() {
        let options = MasterGamesOptions {
            since: Some(0),
            until: Some(1_700_000_000_000),
            moves: Some(10),
            top_games: Some(15),
        };
        assert_eq!(
            get_master_games_query_params("8/8/8/8/8/8/8/K6k w - - 0 1", Some(&options)),
            "fen=8/8/8/8/8/8/8/K6k w - - 0 1&since=1970&until=2023&moves=10&topGames=15"
        );
        assert_eq!(get_master_games_query_params("x", None), "");
        assert_eq!(
            get_master_games_query_params(
                "x",
                Some(&MasterGamesOptions {
                    top_games: Some(16),
                    ..Default::default()
                })
            ),
            "fen=x"
        );
    }

    #[test]
    fn option_json_matches_localstorage_shape() {
        let options = LichessGamesOptions {
            variant: Some(LichessVariant::ThreeCheck),
            ratings: Some(vec![0, 2500]),
            since: Some(0),
            player: Some("me".to_owned()),
            color: ExplorerColor::White,
            ..Default::default()
        };
        let json = serialize_lichess_games_options(&options).unwrap();
        assert!(json.contains("\"since\":\"1970-01-01T00:00:00.000Z\""));
        assert!(json.contains("\"variant\":\"threeCheck\""));
        let parsed = parse_lichess_games_options(&json).unwrap();
        assert_eq!(parsed.variant, Some(LichessVariant::ThreeCheck));
        assert_eq!(parsed.since, Some(0));
        assert_eq!(parsed.ratings, Some(vec![0, 2500]));
        let master_json = serialize_master_games_options(&MasterGamesOptions {
            since: Some(0),
            ..Default::default()
        })
        .unwrap();
        assert!(master_json.contains("\"since\":\"1970-01-01T00:00:00.000Z\""));
        assert_eq!(
            parse_master_games_options(&master_json).unwrap().since,
            Some(0)
        );
        let _ = master_json;
    }

    #[test]
    fn rejects_invalid_rating_values() {
        let json = r#"{"ratings":[1000,9999],"color":"white"}"#;
        assert!(parse_lichess_games_options(json).is_err());
    }
}
