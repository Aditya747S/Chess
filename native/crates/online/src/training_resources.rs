//! Public training-resource catalog and GM list parsing ported from v0.3.3
//! `src/utils/trainingResources.ts` (plus `.xgm` collection helpers already
//! covered by the trainer crate's `gm` module).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{OnlineError, Service};
use crate::http::{CancelToken, DownloadRequest};
use crate::util::encode_uri_component;

pub const RESOURCE_DOWNLOADS_URL: &str = "https://lucaschess.pythonanywhere.com/downloads";
pub const GM_LIST_URL: &str = "https://lucaschess.pythonanywhere.com/static/gm_mw/_listaGM.txt";
pub const GM_ARCHIVE_BASE_URL: &str = "https://lucaschess.pythonanywhere.com/static/gm_mw";
/// Server folder that holds the GM archives; mirrored locally to keep filenames intact.
pub const GM_SUBDIR: &str = "gm_mw";
pub const GM_LIST_FILE: &str = "_listaGM.txt";
pub const GM_MANIFEST_URL: &str = "/training/gm-manifest.json";
pub const TRAINING_RESOURCES_SUBDIR: &str = "training-resources";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmEntry {
    pub gm: String,
    pub name: String,
    pub file_size: i64,
    pub games: i64,
    #[serde(default)]
    pub sex: String,
    #[serde(default)]
    pub birth_year: Option<i64>,
}

fn parse_leading_i64(value: &str) -> Option<i64> {
    let trimmed = value.trim();
    let bytes = trimmed.as_bytes();
    let mut end = 0usize;
    if end < bytes.len() && (bytes[end] == b'+' || bytes[end] == b'-') {
        end += 1;
    }
    let digits_start = end;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    if end == digits_start {
        return None;
    }
    trimmed[..end].parse::<i64>().ok()
}

/// Parses `gm|fullname|filesize|games|wm|birthyear`, skipping malformed lines.
pub fn parse_gm_list(text: &str) -> Vec<GmEntry> {
    let mut entries = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        let gm = parts.first().copied().unwrap_or("");
        let name = parts.get(1).copied().unwrap_or("");
        let size = parts.get(2).copied().unwrap_or("");
        let games = parts.get(3).copied().unwrap_or("");
        let sex = parts.get(4).copied().unwrap_or("");
        let year = parts.get(5).copied().unwrap_or("");
        if gm.is_empty() || name.is_empty() || size.is_empty() || games.is_empty() {
            continue;
        }
        let file_size = match size.parse::<f64>() {
            Ok(value) if value.is_finite() && value > 0.0 => value,
            _ => continue,
        };
        let game_count = match games.parse::<f64>() {
            Ok(value) if value.is_finite() && value >= 0.0 => value,
            _ => continue,
        };
        let birth_year = parse_leading_i64(year);
        entries.push(GmEntry {
            gm: gm.to_owned(),
            name: name.to_owned(),
            file_size: file_size as i64,
            games: game_count as i64,
            sex: sex.to_owned(),
            birth_year,
        });
    }
    entries
}

fn is_gm_entry(value: &serde_json::Value) -> Option<GmEntry> {
    let object = value.as_object()?;
    let gm = object.get("gm")?.as_str()?;
    if gm.is_empty() {
        return None;
    }
    let name = object.get("name")?.as_str()?.to_owned();
    let file_size = object.get("fileSize")?.as_f64()?;
    if !file_size.is_finite() {
        return None;
    }
    let games = object.get("games")?.as_f64()?;
    if !games.is_finite() {
        return None;
    }
    let sex = object.get("sex")?.as_str()?.to_owned();
    let birth_year = match object.get("birthYear") {
        Some(serde_json::Value::Null) | None => None,
        Some(value) => Some(value.as_f64().filter(|value| value.is_finite())? as i64),
    };
    Some(GmEntry {
        gm: gm.to_owned(),
        name,
        file_size: file_size as i64,
        games: games as i64,
        sex,
        birth_year,
    })
}

/// Parses the bundled-GM manifest, dropping entries with the wrong shape.
pub fn parse_gm_manifest(data: &serde_json::Value) -> Vec<GmEntry> {
    let Some(gms) = data.get("gms").and_then(serde_json::Value::as_array) else {
        return Vec::new();
    };
    gms.iter().filter_map(is_gm_entry).collect()
}

pub fn parse_gm_manifest_json(json: &str) -> Vec<GmEntry> {
    serde_json::from_str::<serde_json::Value>(json)
        .map(|value| parse_gm_manifest(&value))
        .unwrap_or_default()
}

pub fn gm_archive_url(gm: &str) -> String {
    format!("{GM_ARCHIVE_BASE_URL}/{}.zip", encode_uri_component(gm))
}

/// The archive contains a single collection file named after the player.
pub fn gm_xgm_file_name(gm: &str) -> String {
    format!("{gm}.xgm")
}

/// A GM is installed when its extracted collection file matches the listed size.
pub fn is_gm_installed(expected_size: i64, actual_size: Option<i64>) -> bool {
    actual_size.is_some_and(|actual| actual == expected_size)
}

pub const TRAINING_RESOURCE_FORMATS: [(&str, &str); 10] = [
    (".xgm", "Game collection"),
    (".fns", "Games file"),
    (".dkv", "Opening book"),
    (".mfn", "Move list"),
    (".vis", "Visualization data"),
    (".bm", "Book moves"),
    (".ini", "Settings file"),
    (".bin", "Binary data"),
    (".pgn", "PGN games"),
    (".zip", "ZIP archive"),
];

/// Locale keys for the v0.3.3 display-only format labels.
pub const TRAINING_RESOURCE_FORMAT_KEYS: [(&str, &str); 10] = [
    (".xgm", "Training.ResourceFormat.Xgm"),
    (".fns", "Training.ResourceFormat.Fns"),
    (".dkv", "Training.ResourceFormat.Dkv"),
    (".mfn", "Training.ResourceFormat.Mfn"),
    (".vis", "Training.ResourceFormat.Vis"),
    (".bm", "Training.ResourceFormat.Bm"),
    (".ini", "Training.ResourceFormat.Ini"),
    (".bin", "Training.ResourceFormat.Bin"),
    (".pgn", "Training.ResourceFormat.Pgn"),
    (".zip", "Training.ResourceFormat.Zip"),
];

pub fn training_resource_extensions() -> Vec<&'static str> {
    TRAINING_RESOURCE_FORMATS
        .iter()
        .map(|(extension, _)| *extension)
        .collect()
}

pub fn get_resource_extension(file_name: &str) -> Option<String> {
    let dot = file_name.rfind('.')?;
    Some(file_name[dot..].to_lowercase())
}

pub fn get_resource_format_label(file_name: &str) -> Option<&'static str> {
    let extension = get_resource_extension(file_name)?;
    TRAINING_RESOURCE_FORMATS
        .iter()
        .find(|(candidate, _)| *candidate == extension)
        .map(|(_, label)| *label)
}

/// Locale key for a training-resource format label (UI display path).
pub fn get_resource_format_key(file_name: &str) -> Option<&'static str> {
    let extension = get_resource_extension(file_name)?;
    TRAINING_RESOURCE_FORMAT_KEYS
        .iter()
        .find(|(candidate, _)| *candidate == extension)
        .map(|(_, key)| *key)
}

pub fn is_supported_training_resource(file_name: &str) -> bool {
    get_resource_format_label(file_name).is_some()
}

/// App-owned data folder mirrored from the server subfolders
/// (`appDataDir/training-resources/<subdirs>`).
pub fn training_resources_dir(app_data_dir: &Path, subdirs: &[&str]) -> PathBuf {
    let mut path = app_data_dir.join(TRAINING_RESOURCES_SUBDIR);
    for subdir in subdirs {
        path.push(subdir);
    }
    path
}

pub fn gm_list_request(cancel: CancelToken) -> DownloadRequest {
    DownloadRequest::new(Service::LucasChess, GM_LIST_URL).with_cancel(cancel)
}

pub fn gm_archive_request(gm: &str, cancel: CancelToken) -> DownloadRequest {
    DownloadRequest::new(Service::LucasChess, gm_archive_url(gm)).with_cancel(cancel)
}

/// Convenience: fetch and parse the remote GM list through the HTTP transport.
pub async fn fetch_gm_list(
    transport: &dyn crate::http::HttpTransport,
) -> Result<Vec<GmEntry>, OnlineError> {
    let response = transport
        .send(crate::http::HttpRequest::get(Service::LucasChess, GM_LIST_URL))
        .await?;
    if !response.is_success() {
        return Err(OnlineError::TrainingResource {
            message: format!("status {} for {}", response.status, response.url),
        });
    }
    Ok(parse_gm_list(&response.text()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gm_list_and_handles_crlf_missing_year() {
        let entries = parse_gm_list(
            "Abasov|Abasov, Nijat|118457|500|m|1995\r\nAbdul|Abdul, A|193973|794|w|\r\n",
        );
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].gm, "Abasov");
        assert_eq!(entries[0].file_size, 118457);
        assert_eq!(entries[0].birth_year, Some(1995));
        assert_eq!(entries[1].birth_year, None);
        let trimmed = parse_gm_list(" Adams | Adams, Michael | 748089 | 3365 | m | ");
        assert_eq!(trimmed[0].gm, "Adams");
        assert_eq!(trimmed[0].birth_year, None);
        let malformed = parse_gm_list(
            "no separators here\nMissingName||100|10|m|1990\nBadSize|Bad Size|not-a-number|10|m|1990\nZeroSize|Zero|0|10|m|1990\nBadGames|Bad Games|100|many|m|1990\nOk|Ok, Player|100|10|m|1990",
        );
        assert_eq!(malformed.len(), 1);
        assert_eq!(malformed[0].gm, "Ok");
    }

    #[test]
    fn parses_gm_manifest_and_rejects_bad_shapes() {
        let entry = serde_json::json!({
            "gm":"Carlsen","name":"Carlsen, Magnus","fileSize":1234,"games":500,"sex":"m","birthYear":1990
        });
        let parsed = parse_gm_manifest(&serde_json::json!({"version":1,"gms":[entry.clone()]}));
        assert_eq!(parsed.len(), 1);
        let bad = parse_gm_manifest(&serde_json::json!({
            "gms":[entry, {"gm":""}, null, "Carlsen", {"gm":"x","name":"y","fileSize":1,"games":2,"sex":"m","birthYear":"1990"}]
        }));
        assert_eq!(bad.len(), 1);
        assert!(parse_gm_manifest(&serde_json::Value::Null).is_empty());
        assert!(parse_gm_manifest(&serde_json::json!({"gms":"Carlsen"})).is_empty());
    }

    #[test]
    fn builds_archive_urls_and_checks_installed_size() {
        assert!(gm_archive_url("Abasov").ends_with("/Abasov.zip"));
        assert!(gm_archive_url("A B").ends_with("/A%20B.zip"));
        assert_eq!(gm_xgm_file_name("Abasov"), "Abasov.xgm");
        assert!(is_gm_installed(118457, Some(118457)));
        assert!(!is_gm_installed(118457, Some(100)));
        assert!(!is_gm_installed(118457, None));
    }

    #[test]
    fn resource_format_helpers_match_extensions() {
        for extension in training_resource_extensions() {
            assert!(get_resource_format_label(&format!("collection{}", extension.to_uppercase())).is_some());
            assert!(is_supported_training_resource(&format!("collection{extension}")));
        }
        assert_eq!(get_resource_format_label("games.pgn"), Some("PGN games"));
        assert_eq!(get_resource_format_key("games.pgn"), Some("Training.ResourceFormat.Pgn"));
        assert_eq!(get_resource_format_label("book.dkv"), Some("Opening book"));
        assert_eq!(get_resource_format_label("readme.txt"), None);
        assert_eq!(get_resource_extension("no-extension"), None);
    }
}
