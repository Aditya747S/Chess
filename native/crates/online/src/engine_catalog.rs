//! Engine catalog ported from v0.3.3 `src/utils/engineCatalog.ts` and its
//! generated mirror `src-tauri/data/engine-catalog.json`. The JSON copy in
//! this crate is byte-identical to the v0.3.3 manifest; the strength bands
//! and UCI Elo/Skill options below mirror the TypeScript table.

use std::sync::LazyLock;

use chess_core::Variant;
use serde::Deserialize;

pub const ENGINE_CATALOG_JSON: &str = include_str!("../data/engine-catalog.json");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EngineOS {
    Linux,
    Windows,
    Darwin,
}

pub const ENGINE_OSES: [EngineOS; 3] = [EngineOS::Linux, EngineOS::Windows, EngineOS::Darwin];

impl EngineOS {
    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "linux" => Some(Self::Linux),
            "windows" => Some(Self::Windows),
            "darwin" | "macos" => Some(Self::Darwin),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Windows => "windows",
            Self::Darwin => "darwin",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, Deserialize)]
pub struct EngineBinary {
    pub dir: String,
    pub binary: String,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, Deserialize)]
pub struct EngineStrengthOption {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub option: String,
    pub min: i64,
    pub max: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, Deserialize)]
pub struct EnginePlatforms {
    #[serde(default)]
    pub linux: Option<EngineBinary>,
    #[serde(default)]
    pub windows: Option<EngineBinary>,
    #[serde(default)]
    pub darwin: Option<EngineBinary>,
}

impl EnginePlatforms {
    pub fn get(&self, os: EngineOS) -> Option<&EngineBinary> {
        match os {
            EngineOS::Linux => self.linux.as_ref(),
            EngineOS::Windows => self.windows.as_ref(),
            EngineOS::Darwin => self.darwin.as_ref(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineCatalogEntry {
    pub id: String,
    pub name: String,
    pub rating: i64,
    pub elo_band: EngineStrengthOption,
    pub uci_elo: Option<EngineStrengthOption>,
    pub skill: Option<EngineStrengthOption>,
    pub variants: Vec<Variant>,
    pub platforms: EnginePlatforms,
}

impl EngineCatalogEntry {
    pub fn binary(&self, os: EngineOS) -> Option<&EngineBinary> {
        self.platforms.get(os)
    }

    pub fn supports_variant(&self, variant: Variant) -> bool {
        self.variants.contains(&variant)
    }
}

#[derive(Deserialize)]
struct RawCatalog {
    engines: Vec<RawEntry>,
}

#[derive(Deserialize)]
struct RawEntry {
    id: String,
    name: String,
    rating: i64,
    variants: Vec<String>,
    platforms: serde_json::Value,
}

fn parse_platforms(value: serde_json::Value) -> EnginePlatforms {
    let mut platforms = EnginePlatforms::default();
    let Some(object) = value.as_object() else {
        return platforms;
    };
    let parse_binary = |value: &serde_json::Value| -> Option<EngineBinary> {
        let object = value.as_object()?;
        Some(EngineBinary {
            dir: object.get("dir")?.as_str()?.to_owned(),
            binary: object.get("binary")?.as_str()?.to_owned(),
        })
    };
    platforms.linux = object.get("linux").and_then(parse_binary);
    platforms.windows = object.get("windows").and_then(parse_binary);
    platforms.darwin = object.get("darwin").and_then(parse_binary);
    platforms
}

fn options(option: &str, min: i64, max: i64) -> EngineStrengthOption {
    EngineStrengthOption {
        option: option.to_owned(),
        min,
        max,
    }
}

fn apply_overrides(entry: &mut EngineCatalogEntry) {
    let defaults = entry.rating - 100;
    let defaults_max = entry.rating + 100;
    entry.elo_band = options("", defaults, defaults_max);
    match entry.id.as_str() {
        "cheng" => {
            entry.elo_band = options("", 800, 2850);
            entry.uci_elo = Some(options("UCI_Elo", 800, 2500));
        }
        "ct800" => {
            entry.elo_band = options("", 1000, 2700);
            entry.uci_elo = Some(options("UCI_Elo", 1000, 2550));
        }
        "eguzki" => {
            entry.elo_band = options("", 1000, 2700);
            entry.uci_elo = Some(options("UCI_Elo", 1000, 2700));
        }
        "igel" => {
            entry.skill = Some(options("Skill Level", 0, 20));
        }
        "k30" => {
            entry.elo_band = options("", 0, 2500);
            entry.uci_elo = Some(options("UCI_Elo", 0, 2000));
        }
        "maia" => {
            entry.elo_band = options("", 1100, 2200);
        }
        "patricia" => {
            entry.elo_band = options("", 500, 3600);
            entry.uci_elo = Some(options("UCI_Elo", 500, 3001));
            entry.skill = Some(options("Skill_Level", 1, 21));
        }
        "stockfish" => {
            entry.elo_band = options("", 1320, 3800);
            entry.uci_elo = Some(options("UCI_Elo", 1320, 3190));
            entry.skill = Some(options("Skill Level", 0, 20));
        }
        "texel" => {
            entry.elo_band = options("", 0, 3200);
            entry.uci_elo = Some(options("UCI_Elo", -625, 2540));
        }
        "fairy-stockfish" => {
            entry.elo_band = options("", 3200, 3400);
            entry.uci_elo = Some(options("UCI_Elo", 500, 2850));
        }
        _ => {}
    }
}

static CATALOG: LazyLock<Vec<EngineCatalogEntry>> = LazyLock::new(|| {
    let raw: RawCatalog =
        serde_json::from_str(ENGINE_CATALOG_JSON).expect("bundled engine catalog is valid JSON");
    raw.engines
        .into_iter()
        .map(|entry| {
            let variants = entry
                .variants
                .iter()
                .filter_map(|name| Variant::from_name(name))
                .collect();
            let mut catalog_entry = EngineCatalogEntry {
                id: entry.id,
                name: entry.name,
                rating: entry.rating,
                elo_band: options("", 0, 0),
                uci_elo: None,
                skill: None,
                variants,
                platforms: parse_platforms(entry.platforms),
            };
            apply_overrides(&mut catalog_entry);
            catalog_entry
        })
        .collect()
});

pub fn engine_catalog() -> &'static [EngineCatalogEntry] {
    CATALOG.as_slice()
}

/// Engines shipped for `os` (the only place that branches on the OS).
pub fn platform_engines(os: EngineOS) -> Vec<&'static EngineCatalogEntry> {
    engine_catalog()
        .iter()
        .filter(|entry| entry.platforms.get(os).is_some())
        .collect()
}

pub fn catalog_entry(id: &str) -> Option<&'static EngineCatalogEntry> {
    engine_catalog().iter().find(|entry| entry.id == id)
}

pub fn engine_binary(entry: &EngineCatalogEntry, os: EngineOS) -> Option<&EngineBinary> {
    platform_engines(os)
        .into_iter()
        .find(|item| item.id == entry.id)
        .and_then(|item| item.platforms.get(os))
}

pub fn supports_variant(entry: &EngineCatalogEntry, variant: Variant) -> bool {
    entry.variants.contains(&variant)
}

pub fn engines_for_variant(
    variant: Variant,
    os: Option<EngineOS>,
) -> Vec<&'static EngineCatalogEntry> {
    let pool: Vec<&'static EngineCatalogEntry> = match os {
        Some(os) => platform_engines(os),
        None => engine_catalog().iter().collect(),
    };
    pool.into_iter()
        .filter(|entry| supports_variant(entry, variant))
        .collect()
}

/// Matches an installed engine back to its catalog entry by `bundled-` id,
/// path segment or longest catalog-name prefix (engineCatalog.ts).
pub fn catalog_entry_for_engine(
    id: &str,
    name: &str,
    path: &str,
) -> Option<&'static EngineCatalogEntry> {
    if let Some(bundled) = id.strip_prefix("bundled-") {
        if let Some(entry) = catalog_entry(bundled) {
            return Some(entry);
        }
    }
    let normalized = path.replace('\\', "/");
    let segments: Vec<&str> = normalized.split('/').collect();
    if let Some(by_path) = engine_catalog().iter().find(|entry| {
        [entry.platforms.linux.as_ref(), entry.platforms.windows.as_ref(), entry.platforms.darwin.as_ref()]
            .into_iter()
            .flatten()
            .any(|binary| segments.contains(&binary.dir.as_str()))
    }) {
        return Some(by_path);
    }
    let lower_name = name.to_lowercase();
    let mut candidates: Vec<&'static EngineCatalogEntry> = engine_catalog()
        .iter()
        .filter(|entry| lower_name.starts_with(&entry.name.to_lowercase()))
        .collect();
    candidates.sort_by(|a, b| b.name.len().cmp(&a.name.len()));
    candidates.into_iter().next()
}

/// Target strength range for the graded opponent ladder.
pub const LADDER_RANGE: std::ops::RangeInclusive<i64> = 0..=3600;

/// Catalog engines sorted by representative strength.
pub fn ladder_engines(os: Option<EngineOS>) -> Vec<&'static EngineCatalogEntry> {
    let mut pool: Vec<&'static EngineCatalogEntry> = match os {
        Some(os) => platform_engines(os),
        None => engine_catalog().iter().collect(),
    };
    pool.sort_by_key(|entry| entry.rating);
    pool
}

/// Closest engine to `target` strength, for matchmaking at any ladder rung.
pub fn ladder_engine_for(target: f64, os: Option<EngineOS>) -> Option<&'static EngineCatalogEntry> {
    let pool = ladder_engines(os);
    if pool.is_empty() {
        return None;
    }
    let clamped = target.clamp(*LADDER_RANGE.start() as f64, *LADDER_RANGE.end() as f64);
    pool.into_iter().reduce(|best, engine| {
        if (engine.rating as f64 - clamped).abs() < (best.rating as f64 - clamped).abs() {
            engine
        } else {
            best
        }
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LadderRung {
    pub target: f64,
    pub engine: &'static EngineCatalogEntry,
}

/// Evenly spaced rungs across the ladder, each backed by the closest engine.
pub fn ladder_rungs(step: f64, os: Option<EngineOS>) -> Vec<LadderRung> {
    let mut rungs = Vec::new();
    if !(step.is_finite() && step > 0.0) {
        return rungs;
    }
    let min = *LADDER_RANGE.start() as f64;
    let max = *LADDER_RANGE.end() as f64;
    let mut target = min;
    while target <= max {
        if let Some(engine) = ladder_engine_for(target, os) {
            rungs.push(LadderRung { target, engine });
        }
        target += step;
    }
    rungs
}

pub fn installed_engines(engines: &[crate::engines::Engine]) -> Vec<&crate::engines::LocalEngine> {
    engines
        .iter()
        .filter_map(|engine| match engine {
            crate::engines::Engine::Local(local) if !local.path.is_empty() => Some(local),
            _ => None,
        })
        .collect()
}

pub fn has_usable_engine(engines: &[crate::engines::Engine]) -> bool {
    !installed_engines(engines).is_empty()
}

pub fn has_engine_for_variant(engines: &[crate::engines::Engine], variant: Variant) -> bool {
    installed_engines(engines).into_iter().any(|engine| {
        if let Some(entry) = catalog_entry_for_engine(&engine.id, &engine.name, &engine.path) {
            return supports_variant(entry, variant);
        }
        if variant == Variant::Standard {
            return true;
        }
        engine
            .settings
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .any(|setting| setting.name == "UCI_Variant")
    })
}

pub fn strength_limited_engines(
    engines: &[crate::engines::Engine],
) -> Vec<&crate::engines::LocalEngine> {
    installed_engines(engines)
        .into_iter()
        .filter(|engine| {
            catalog_entry_for_engine(&engine.id, &engine.name, &engine.path)
                .is_some_and(|entry| entry.uci_elo.is_some() || entry.skill.is_some())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_unique_ids_and_platform_entries() {
        let catalog = engine_catalog();
        let mut ids: Vec<&str> = catalog.iter().map(|entry| entry.id.as_str()).collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), before);
        assert!(!platform_engines(EngineOS::Linux).is_empty());
        assert!(!platform_engines(EngineOS::Windows).is_empty());
        let darwin: Vec<&str> = platform_engines(EngineOS::Darwin)
            .iter()
            .map(|entry| entry.id.as_str())
            .collect();
        assert!(darwin.contains(&"stockfish"));
        assert!(darwin.contains(&"lc0-cpu"));
        for os in ENGINE_OSES {
            for entry in platform_engines(os) {
                let binary = entry.platforms.get(os).unwrap();
                assert!(!binary.dir.is_empty());
                assert!(!binary.binary.is_empty());
            }
        }
    }

    #[test]
    fn only_engines_with_shipped_binary_appear_on_platform() {
        let linux: Vec<&str> = platform_engines(EngineOS::Linux).iter().map(|e| e.id.as_str()).collect();
        assert!(linux.contains(&"stockfish"));
        assert!(!linux.contains(&"umko"));
        let windows: Vec<&str> = platform_engines(EngineOS::Windows).iter().map(|e| e.id.as_str()).collect();
        assert!(windows.contains(&"umko"));
    }

    #[test]
    fn lc0_linux_binaries_are_executables() {
        for id in ["lc0-cpu", "lc0-gpu"] {
            let entry = catalog_entry(id).unwrap();
            let binary = &entry.binary(EngineOS::Linux).unwrap().binary;
            assert!(!binary.ends_with(".so"));
        }
    }

    #[test]
    fn variant_support_matches_engine_options() {
        let chess960 = engines_for_variant(Variant::Chess960, None);
        assert!(!chess960.is_empty());
        assert!(chess960.iter().all(|e| e.supports_variant(Variant::Chess960)));
        assert_eq!(
            engines_for_variant(Variant::Standard, None).len(),
            engine_catalog().len()
        );
        for variant in [
            Variant::Chess960,
            Variant::Antichess,
            Variant::Atomic,
            Variant::Crazyhouse,
            Variant::Horde,
            Variant::KingOfTheHill,
            Variant::RacingKings,
            Variant::ThreeCheck,
        ] {
            assert!(engines_for_variant(variant, None)
                .iter()
                .any(|entry| entry.id == "fairy-stockfish"));
        }
    }

    #[test]
    fn ladder_is_monotonic_across_full_range() {
        let ladder = ladder_engines(Some(EngineOS::Linux));
        let ratings: Vec<i64> = ladder.iter().map(|entry| entry.rating).collect();
        let mut sorted = ratings.clone();
        sorted.sort();
        assert_eq!(ratings, sorted);
        let rungs = ladder_rungs(100.0, Some(EngineOS::Linux));
        assert_eq!(rungs[0].target, 0.0);
        assert_eq!(rungs[rungs.len() - 1].target, 3600.0);
        for pair in rungs.windows(2) {
            assert!(pair[1].engine.rating >= pair[0].engine.rating);
        }
    }

    #[test]
    fn matches_installed_ignore_case_and_paths() {
        assert_eq!(
            catalog_entry_for_engine("bundled-stockfish", "anything", "/e/x")
                .unwrap()
                .id,
            "stockfish"
        );
        assert_eq!(
            catalog_entry_for_engine("x", "Stockfish 19", "/engines/sf")
                .unwrap()
                .id,
            "stockfish"
        );
        assert_eq!(
            catalog_entry_for_engine("x", "Fairy-Stockfish", "/engines/fairy")
                .unwrap()
                .id,
            "fairy-stockfish"
        );
        assert_eq!(
            catalog_entry_for_engine("x", "unknown", "C:\\engines\\stockfish\\stockfish.exe")
                .unwrap()
                .id,
            "stockfish"
        );
    }

    #[test]
    fn strength_ranges_match_typescript_overrides() {
        let stockfish = catalog_entry("stockfish").unwrap();
        assert_eq!((stockfish.elo_band.min, stockfish.elo_band.max), (1320, 3800));
        assert_eq!(stockfish.uci_elo.as_ref().unwrap().max, 3190);
        assert!(stockfish.skill.is_some());
        let cheng = catalog_entry("cheng").unwrap();
        assert_eq!((cheng.elo_band.min, cheng.elo_band.max), (800, 2850));
        let fairy = catalog_entry("fairy-stockfish").unwrap();
        assert_eq!(fairy.uci_elo.as_ref().unwrap().min, 500);
        let texel = catalog_entry("texel").unwrap();
        assert_eq!(texel.uci_elo.as_ref().unwrap().min, -625);
    }
}
