//! Startup data seeding and resource installation.
//!
//! Mirrors v0.3.3 `install_bundled_engines` and resource handling: bundled
//! opening-book, repertoires, vision weights and Gaviota tables are copied into
//! app-owned directories when missing; `engines.json` is seeded only when
//! missing/empty and existing user changes are never overwritten.

use std::path::{Path, PathBuf};

use platform::paths::{AppPaths, PlatformEnv, PlatformKind};
use platform::settings::LegacySettings;
use serde_json::Value;

use crate::gpui_app::screens::engines::{
    StoredEngineSummary, StoredEngineOption, StoredGoMode, load_engine_summaries,
    save_engine_summaries,
};
use crate::resources::ResourcePaths;

const OPENING_BOOK_FILE: &str = "opening-training-book.pgn";
const BUNDLED_REPERTOIRES_SEEDED_KEY: &str = "bundled-repertoires-seeded-v3";

/// Runs all startup resource seeding. Returns human-readable warnings for
/// non-fatal failures; never fails app startup.
pub fn seed_bundled_data(
    paths: &AppPaths,
    resources: &ResourcePaths,
    settings: &mut LegacySettings,
) -> Vec<String> {
    let mut warnings = Vec::new();
    if let Err(err) = paths.ensure_standard_dirs() {
        warnings.push(format!("create app dirs: {err}"));
    }
    seed_opening_book(paths, resources, &mut warnings);
    seed_repertoires(paths, resources, settings, &mut warnings);
    seed_vision(paths, resources, settings, &mut warnings);
    seed_gaviota(paths, resources, settings, &mut warnings);
    seed_engines(paths, resources, &mut warnings);
    warnings
}

fn seed_opening_book(paths: &AppPaths, resources: &ResourcePaths, warnings: &mut Vec<String>) {
    let Some(source) = resources.opening_training_book() else {
        return;
    };
    let target = paths.openings_dir.join(OPENING_BOOK_FILE);
    if target.is_file() {
        return;
    }
    if let Err(err) = copy_file_if_changed(&source, &target) {
        warnings.push(format!("install opening book: {err}"));
    }
}

fn seed_repertoires(
    paths: &AppPaths,
    resources: &ResourcePaths,
    settings: &mut LegacySettings,
    warnings: &mut Vec<String>,
) {
    if settings.get_bool(BUNDLED_REPERTOIRES_SEEDED_KEY).unwrap_or(false) {
        return;
    }
    let Some(source_dir) = resources.repertoires_dir.as_ref() else {
        return;
    };
    if !source_dir.join("manifest.json").is_file() {
        return;
    }
    let target_dir = paths.document_dir.join("bundled-repertoires");
    match copy_dir_merge(source_dir, &target_dir) {
        Ok(()) => {
            settings.set(BUNDLED_REPERTOIRES_SEEDED_KEY, Value::Bool(true));
        }
        Err(err) => warnings.push(format!("install bundled repertoires: {err}")),
    }
}

fn seed_vision(
    paths: &AppPaths,
    resources: &ResourcePaths,
    settings: &mut LegacySettings,
    warnings: &mut Vec<String>,
) {
    let Some(source_dir) = resources.vision_model_dir() else {
        return;
    };
    let target_dir = paths.dirs.app_data.join("vision");
    if let Err(err) = copy_dir_merge(&source_dir, &target_dir) {
        warnings.push(format!("install vision model: {err}"));
        return;
    }
    if !settings.contains_key("vision-model-dir") {
        settings.set(
            "vision-model-dir",
            Value::String(target_dir.to_string_lossy().into_owned()),
        );
    }
}

fn seed_gaviota(
    paths: &AppPaths,
    resources: &ResourcePaths,
    settings: &mut LegacySettings,
    warnings: &mut Vec<String>,
) {
    let Some(source_dir) = resources.gaviota_tablebase_dir() else {
        return;
    };
    let target_dir = paths.dirs.app_data.join("gaviota");
    if let Err(err) = copy_dir_merge(&source_dir, &target_dir) {
        warnings.push(format!("install Gaviota tablebases: {err}"));
        return;
    }
    if settings
        .get_string("tablebase-gaviota-dir")
        .map_or(true, |v| v.trim().is_empty())
    {
        settings.set(
            "tablebase-gaviota-dir",
            Value::String(target_dir.to_string_lossy().into_owned()),
        );
    }
}

fn seed_engines(paths: &AppPaths, resources: &ResourcePaths, warnings: &mut Vec<String>) {
    let engines_json = paths.engines_file();
    let existing = load_engine_summaries(&engines_json);
    if !existing.is_empty() {
        return;
    }
    let env = PlatformEnv::from_process();
    let os = match env.os {
        PlatformKind::Linux => online::engine_catalog::EngineOS::Linux,
        PlatformKind::MacOs => online::engine_catalog::EngineOS::Darwin,
        PlatformKind::Windows => online::engine_catalog::EngineOS::Windows,
    };
    let bundled_root = resources.engines_dir.as_deref();
    let mut seeded: Vec<StoredEngineSummary> = Vec::new();
    for entry in online::engine_catalog::platform_engines(os) {
        let Some(binary) = entry.binary(os) else {
            continue;
        };
        let target_dir = paths.engines_dir.join(&binary.dir);
        if let Some(root) = bundled_root {
            let source_dir = root.join(&binary.dir);
            if source_dir.is_dir() {
                if let Err(err) = copy_dir_merge(&source_dir, &target_dir) {
                    warnings.push(format!("install bundled engine {}: {err}", entry.id));
                    continue;
                }
            }
        }
        let target = target_dir.join(&binary.binary);
        if !target.is_file() {
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Err(err) = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)) {
                warnings.push(format!("chmod bundled engine {}: {err}", entry.id));
            }
        }
        seeded.push(seed_entry(entry, &target));
    }
    if seeded.is_empty() {
        return;
    }
    if let Err(err) = save_engine_summaries(&engines_json, &seeded) {
        warnings.push(format!("seed engines.json: {err}"));
    }
}

fn seed_entry(
    entry: &online::engine_catalog::EngineCatalogEntry,
    target: &Path,
) -> StoredEngineSummary {
    let mut settings = vec![
        option("Threads", serde_json::json!(1)),
    ];
    if !matches!(entry.id.as_str(), "lc0-cpu" | "lc0-gpu" | "maia") {
        settings.push(option("Hash", serde_json::json!(16)));
    }
    settings.push(option("MultiPV", serde_json::json!(1)));
    if entry.id == "fairy-stockfish" {
        settings.push(option("UCI_Variant", serde_json::json!("chess")));
    }
    if entry.id == "maia" {
        settings.push(option("WeightsFile", serde_json::json!("maia-1800.pb.gz")));
    }
    StoredEngineSummary {
        id: format!("bundled-{}", entry.id),
        name: entry.name.clone(),
        kind: "local".to_owned(),
        version: Some(String::new()),
        path: Some(target.to_string_lossy().into_owned()),
        url: None,
        image: None,
        elo: Some(entry.rating),
        loaded: Some(true),
        enabled: None,
        multipv: None,
        go: Some(StoredGoMode::infinite()),
        settings,
        variants: entry.variants.iter().map(|v| v.key().to_owned()).collect(),
        extra: Default::default(),
    }
}

fn option(name: &str, value: Value) -> StoredEngineOption {
    StoredEngineOption {
        name: name.to_owned(),
        kind: String::new(),
        value,
        min: None,
        max: None,
        options: Vec::new(),
    }
}

/// Copies `source` over `destination` when missing or stale, preserving
/// files already present in a target directory.
pub fn copy_dir_merge(source: &Path, destination: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(destination)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let path = entry.path();
        let target = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_merge(&path, &target)?;
        } else {
            copy_file_if_changed(&path, &target)?;
        }
    }
    Ok(())
}

/// Copies a file when the target is missing or older/different in size.
pub fn copy_file_if_changed(source: &Path, destination: &Path) -> std::io::Result<()> {
    if let (Ok(src), Ok(dst)) = (std::fs::metadata(source), std::fs::metadata(destination)) {
        if src.len() == dst.len()
            && matches!(
                (src.modified().ok(), dst.modified().ok()),
                (Some(src_time), Some(dst_time)) if dst_time >= src_time
            )
        {
            return Ok(());
        }
    }
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(source, destination)?;
    Ok(())
}

/// Copies a single bundled resource file into a target directory if missing.
pub fn seed_file_if_missing(
    source: &Path,
    destination: &Path,
    warnings: &mut Vec<String>,
    label: &str,
) {
    if destination.is_file() {
        return;
    }
    if let Err(err) = copy_file_if_changed(source, destination) {
        warnings.push(format!("install {label}: {err}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_dir_merge_installs_and_updates_files() {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(source.path().join("lc0")).unwrap();
        std::fs::write(source.path().join("lc0/lc0"), b"v1").unwrap();
        std::fs::write(source.path().join("lc0/net.pb.gz"), b"weights").unwrap();
        copy_dir_merge(&source.path().join("lc0"), &target.path().join("lc0")).unwrap();
        assert_eq!(std::fs::read(target.path().join("lc0/net.pb.gz")).unwrap(), b"weights");
        std::fs::write(source.path().join("lc0/lc0"), b"binary-v2").unwrap();
        std::fs::remove_file(target.path().join("lc0/net.pb.gz")).unwrap();
        copy_dir_merge(&source.path().join("lc0"), &target.path().join("lc0")).unwrap();
        assert_eq!(std::fs::read(target.path().join("lc0/lc0")).unwrap(), b"binary-v2");
        assert_eq!(std::fs::read(target.path().join("lc0/net.pb.gz")).unwrap(), b"weights");
    }

    #[test]
    fn seeded_engine_entry_matches_v033_shape() {
        let catalog = online::engine_catalog::engine_catalog();
        let entry = catalog
            .iter()
            .find(|entry| entry.id == "fairy-stockfish")
            .expect("catalog contains fairy-stockfish");
        let seeded = seed_entry(entry, Path::new("/opt/engines/fairy/fairy-stockfish"));
        assert_eq!(seeded.id, "bundled-fairy-stockfish");
        assert_eq!(seeded.kind, "local");
        assert!(seeded.settings.iter().any(|opt| opt.name == "UCI_Variant"));
        assert!(seeded.settings.iter().any(|opt| opt.name == "Threads"));
        assert!(seeded.settings.iter().any(|opt| opt.name == "MultiPV"));
    }
}
