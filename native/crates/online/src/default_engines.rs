//! Default engine matrix/setup and fun-engine generators ported from v0.3.3
//! `defaultEngines.ts`, `defaultEngineSetup.ts`, `funEngines.ts` and the
//! `visibleEngineIdSet` helper in `src/state/atoms.ts`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use chess_core::Variant;
use serde::{Deserialize, Serialize};

use crate::engine_catalog::{
    catalog_entry_for_engine, engine_catalog, supports_variant, EngineCatalogEntry,
};
use crate::engines::{Engine, EngineSetting, LocalEngine};
use crate::util::generate_uuid_v4;

pub type DefaultEngineMatrix = BTreeMap<String, BTreeMap<String, String>>;

pub const GAME_SPEEDS: [&str; 5] = ["bullet", "blitz", "rapid", "classical", "correspondence"];

pub fn get_default_engine(
    matrix: &DefaultEngineMatrix,
    variant: &str,
    speed: &str,
) -> Option<String> {
    matrix
        .get(variant)
        .and_then(|variant| variant.get(speed))
        .filter(|engine| !engine.is_empty())
        .cloned()
}

pub fn apply_default_engine(
    matrix: &DefaultEngineMatrix,
    engine_id: &str,
    variants: &[String],
    speeds: &[String],
) -> DefaultEngineMatrix {
    if engine_id.is_empty() {
        return matrix.clone();
    }
    let mut next = matrix.clone();
    for variant in variants {
        let entry = next.entry(variant.clone()).or_default();
        for speed in speeds {
            entry.insert(speed.clone(), engine_id.to_owned());
        }
    }
    next
}

fn exposes_variants(engine: &LocalEngine) -> bool {
    engine
        .settings_slice()
        .iter()
        .any(|setting| setting.name == "UCI_Variant")
}

/// The strongest installed engine for `variant` (defaultEngineSetup.ts).
fn best_engine_for<'a>(engines: &'a [Engine], variant: Variant) -> Option<&'a LocalEngine> {
    let needs_variant = variant.requires_variant_engine();
    let mut candidates: Vec<(&LocalEngine, i64)> = Vec::new();
    for engine in engines {
        let Engine::Local(engine) = engine else {
            continue;
        };
        if let Some(entry) = catalog_entry_for_engine(&engine.id, &engine.name, &engine.path) {
            if supports_variant(entry, variant) {
                candidates.push((engine, entry.rating));
            }
        } else if needs_variant && exposes_variants(engine) {
            candidates.push((engine, engine.elo.unwrap_or(0)));
        }
    }
    candidates.sort_by(|a, b| b.1.cmp(&a.1));
    candidates.into_iter().next().map(|(engine, _)| engine)
}

pub fn bundled_standard_engine(engines: &[Engine]) -> Option<&LocalEngine> {
    best_engine_for(engines, Variant::Standard)
}

pub fn bundled_variant_engine(engines: &[Engine]) -> Option<&LocalEngine> {
    best_engine_for(engines, Variant::Antichess)
}

/// Out-of-the-box defaults for installed engines on all time controls.
pub fn default_engine_matrix_for(engines: &[Engine]) -> DefaultEngineMatrix {
    let mut matrix = DefaultEngineMatrix::new();
    for variant in Variant::ALL {
        let Some(preferred) = best_engine_for(engines, variant) else {
            continue;
        };
        let mut speeds = BTreeMap::new();
        for speed in GAME_SPEEDS {
            speeds.insert(speed.to_owned(), preferred.id.clone());
        }
        matrix.insert(variant.key().to_owned(), speeds);
    }
    matrix
}

/// Engines pinned in the analysis panel by default: standard then variant.
pub fn default_pinned_engine_ids(engines: &[Engine]) -> Vec<String> {
    let mut ids: Vec<String> = [
        bundled_standard_engine(engines).map(|engine| engine.id.clone()),
        bundled_variant_engine(engines).map(|engine| engine.id.clone()),
    ]
    .into_iter()
    .flatten()
    .filter(|id| !id.is_empty())
    .collect();
    let mut seen = BTreeSet::new();
    ids.retain(|id| seen.insert(id.clone()));
    ids
}

// ------------------------------------------------------------- fun engines

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunEnginePreset {
    pub name: String,
    pub elo: i64,
}

const VARIANT_TIER_NAMES: [&str; 8] = [
    "Pawn Storm Pete",
    "Rookie Rook",
    "Knight Owl",
    "Bishop Bandit",
    "Queen Bee",
    "Sharp Shooter",
    "Checkmate Charlie",
    "Grandmaster Grace",
];

const STANDARD_TIER_NAMES: [&str; 6] = [
    "Casual Carla",
    "Coffeehouse Carl",
    "Tactical Tina",
    "Club Champion Cleo",
    "Attacking Ace",
    "GM Final Boss",
];

fn round_down_to_100(value: i64) -> i64 {
    value.div_euclid(100) * 100
}

fn round_up_to_100(value: i64) -> i64 {
    let floor = value.div_euclid(100) * 100;
    if floor == value {
        value
    } else {
        floor + 100
    }
}

fn js_round(value: f64) -> i64 {
    (value + 0.5).floor() as i64
}

fn tier_presets(names: &[&str], min: i64, max: i64) -> Vec<FunEnginePreset> {
    let floor = round_down_to_100(min) as f64;
    let ceiling = round_up_to_100(max) as f64;
    if names.len() <= 1 {
        return names
            .iter()
            .map(|name| FunEnginePreset {
                name: (*name).to_owned(),
                elo: ceiling as i64,
            })
            .collect();
    }
    let step = (ceiling - floor) / (names.len() - 1) as f64;
    names
        .iter()
        .enumerate()
        .map(|(index, name)| FunEnginePreset {
            name: (*name).to_owned(),
            elo: js_round((floor + index as f64 * step) / 10.0) * 10,
        })
        .collect()
}

fn strength_range(entry: &EngineCatalogEntry) -> (i64, i64) {
    match &entry.uci_elo {
        Some(option) => (option.min, option.max),
        None => (entry.elo_band.min, entry.elo_band.max),
    }
}

fn strength_entries() -> Vec<&'static EngineCatalogEntry> {
    engine_catalog()
        .iter()
        .filter(|entry| entry.uci_elo.is_some() || entry.skill.is_some())
        .collect()
}

fn variant_source() -> Option<&'static EngineCatalogEntry> {
    let entries = strength_entries();
    if entries.is_empty() {
        return None;
    }
    let filtered: Vec<&'static EngineCatalogEntry> = entries
        .iter()
        .copied()
        .filter(|entry| strength_range(entry).0 > 0)
        .collect();
    let pool = if filtered.is_empty() { entries } else { filtered };
    pool.into_iter().reduce(|best, entry| {
        if strength_range(entry).0 < strength_range(best).0 {
            entry
        } else {
            best
        }
    })
}

fn standard_source() -> Option<&'static EngineCatalogEntry> {
    let mut with_uci: Vec<&'static EngineCatalogEntry> = strength_entries()
        .into_iter()
        .filter(|entry| entry.uci_elo.is_some())
        .collect();
    with_uci.sort_by(|a, b| b.rating.cmp(&a.rating));
    with_uci.into_iter().next().or_else(variant_source)
}

static FUN_ENGINE_PRESETS: LazyLock<Vec<FunEnginePreset>> = LazyLock::new(|| {
    variant_source()
        .map(|source| {
            let (min, max) = strength_range(source);
            tier_presets(&VARIANT_TIER_NAMES, min, max)
        })
        .unwrap_or_default()
});

static STANDARD_FUN_ENGINE_PRESETS: LazyLock<Vec<FunEnginePreset>> = LazyLock::new(|| {
    standard_source()
        .map(|source| {
            let (min, max) = strength_range(source);
            tier_presets(&STANDARD_TIER_NAMES, min, max)
        })
        .unwrap_or_default()
});

pub fn fun_engine_presets() -> &'static [FunEnginePreset] {
    &FUN_ENGINE_PRESETS
}

pub fn standard_fun_engine_presets() -> &'static [FunEnginePreset] {
    &STANDARD_FUN_ENGINE_PRESETS
}

static FUN_ENGINE_ELO_RANGE: LazyLock<(i64, i64)> = LazyLock::new(|| {
    let min = engine_catalog()
        .iter()
        .map(|entry| strength_range(entry).0)
        .min()
        .unwrap_or(0);
    let max = engine_catalog()
        .iter()
        .map(|entry| strength_range(entry).1)
        .max()
        .unwrap_or(0);
    (round_down_to_100(min).max(0), round_up_to_100(max))
});

pub fn fun_engine_elo_range_bounds() -> (i64, i64) {
    *FUN_ENGINE_ELO_RANGE
}

pub fn fun_engine_elo_range(base: &LocalEngine) -> (i64, i64) {
    match catalog_entry_for_engine(&base.id, &base.name, &base.path) {
        Some(entry) => strength_range(entry),
        None => fun_engine_elo_range_bounds(),
    }
}

pub fn find_variant_engine(engines: &[Engine]) -> Option<&LocalEngine> {
    engines.iter().find_map(|engine| match engine {
        Engine::Local(engine)
            if engine.name.to_lowercase().contains("fairy") || exposes_variants(engine) =>
        {
            Some(engine)
        }
        _ => None,
    })
}

fn exposes_uci_elo(engine: &LocalEngine) -> bool {
    engine
        .settings_slice()
        .iter()
        .any(|setting| setting.name.eq_ignore_ascii_case("uci_elo"))
        || catalog_entry_for_engine(&engine.id, &engine.name, &engine.path)
            .is_some_and(|entry| entry.uci_elo.is_some())
}

pub fn find_standard_engine(engines: &[Engine]) -> Option<&LocalEngine> {
    let standard: Vec<&LocalEngine> = engines
        .iter()
        .filter_map(|engine| match engine {
            Engine::Local(engine) if !exposes_variants(engine) => Some(engine),
            _ => None,
        })
        .collect();
    standard
        .iter()
        .copied()
        .find(|engine| exposes_uci_elo(engine))
        .or_else(|| standard.first().copied())
}

pub fn missing_fun_engine_presets(
    engines: &[Engine],
    presets: &[FunEnginePreset],
) -> Vec<FunEnginePreset> {
    let names: Vec<&str> = engines.iter().map(Engine::name).collect();
    presets
        .iter()
        .filter(|preset| {
            !names.iter().any(|name| {
                **name == preset.name || name.starts_with(&format!("{} ", preset.name))
            })
        })
        .cloned()
        .collect()
}

const STRENGTH_OPTIONS: [&str; 3] = ["UCI_LimitStrength", "UCI_Elo", "Skill Level"];

pub fn create_fun_engines(
    base: &LocalEngine,
    existing: &[Engine],
    presets: &[FunEnginePreset],
) -> Vec<LocalEngine> {
    let mut taken: BTreeSet<String> = existing
        .iter()
        .map(|engine| engine.name().to_owned())
        .collect();
    let mut unique_name = |name: &str| -> String {
        let mut candidate = name.to_owned();
        let mut index = 2;
        while taken.contains(&candidate) {
            candidate = format!("{name} {index}");
            index += 1;
        }
        taken.insert(candidate.clone());
        candidate
    };
    let (min, max) = fun_engine_elo_range(base);
    presets
        .iter()
        .map(|preset| {
            let uci_elo = preset.elo.clamp(min, max);
            let mut settings: Vec<EngineSetting> = base
                .settings_slice()
                .iter()
                .filter(|setting| !STRENGTH_OPTIONS.contains(&setting.name.as_str()))
                .cloned()
                .collect();
            settings.push(EngineSetting::new("UCI_LimitStrength", true));
            settings.push(EngineSetting::new("UCI_Elo", uci_elo));
            LocalEngine {
                id: generate_uuid_v4(),
                name: unique_name(&preset.name),
                elo: Some(preset.elo),
                loaded: Some(true),
                settings: Some(settings),
                ..base.clone()
            }
        })
        .collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunEngineSeeds {
    pub variant: bool,
    pub standard: bool,
}

pub fn plan_fun_engines(
    engines: &[Engine],
    seeded: FunEngineSeeds,
) -> (Vec<LocalEngine>, FunEngineSeeds) {
    let mut seeds = seeded;
    let mut created: Vec<LocalEngine> = Vec::new();
    let add = |base: Option<&LocalEngine>,
                   presets: &[FunEnginePreset],
                   key: &str,
                   seeds: &mut FunEngineSeeds,
                   created: &mut Vec<LocalEngine>| {
        let Some(base) = base else {
            return;
        };
        let seeded = if key == "variant" {
            seeds.variant
        } else {
            seeds.standard
        };
        if seeded {
            return;
        }
        let missing = {
            let mut all: Vec<Engine> = engines.to_vec();
            all.extend(created.iter().cloned().map(Engine::Local));
            missing_fun_engine_presets(&all, presets)
        };
        if key == "variant" {
            seeds.variant = true;
        } else {
            seeds.standard = true;
        }
        if !missing.is_empty() {
            let mut all: Vec<Engine> = engines.to_vec();
            all.extend(created.iter().cloned().map(Engine::Local));
            created.extend(create_fun_engines(base, &all, &missing));
        }
    };
    add(
        find_variant_engine(engines),
        fun_engine_presets(),
        "variant",
        &mut seeds,
        &mut created,
    );
    add(
        find_standard_engine(engines),
        standard_fun_engine_presets(),
        "standard",
        &mut seeds,
        &mut created,
    );
    (created, seeds)
}

/// `visibleEngineIdSet` from `src/state/atoms.ts`.
pub fn visible_engine_id_set(
    engines: &[Engine],
    pinned_ids: &[String],
    playing_ids: &BTreeSet<String>,
) -> BTreeSet<String> {
    let pinned: BTreeSet<&str> = pinned_ids.iter().map(String::as_str).collect();
    let mut visible = BTreeSet::new();
    for engine in engines {
        let id = engine.id();
        if pinned.contains(id) || playing_ids.contains(id) {
            visible.insert(id.to_owned());
        }
    }
    if pinned_ids.is_empty() && playing_ids.is_empty() {
        for engine in engines {
            visible.insert(engine.id().to_owned());
        }
    }
    visible
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::LocalEngineKind;

    fn local(id: &str, name: &str, variant: bool) -> Engine {
        Engine::Local(LocalEngine {
            kind: LocalEngineKind::Local,
            id: id.to_owned(),
            name: name.to_owned(),
            version: String::new(),
            path: format!("/engines/{id}"),
            image: None,
            elo: None,
            download_size: None,
            download_link: None,
            loaded: None,
            go: None,
            enabled: None,
            settings: if variant {
                Some(vec![EngineSetting::new("UCI_Variant", "chess")])
            } else {
                Some(Vec::new())
            },
        })
    }

    #[test]
    fn matrix_round_trip_matches_typescript() {
        let mut matrix = DefaultEngineMatrix::new();
        matrix.insert(
            "standard".to_owned(),
            BTreeMap::from([("blitz".to_owned(), "sf".to_owned())]),
        );
        matrix.insert(
            "chess960".to_owned(),
            BTreeMap::from([("rapid".to_owned(), "sf".to_owned())]),
        );
        let next = apply_default_engine(
            &matrix,
            "fairy",
            &["chess960".to_owned(), "antichess".to_owned()],
            &["bullet".to_owned(), "blitz".to_owned()],
        );
        assert_eq!(
            get_default_engine(&next, "chess960", "rapid").as_deref(),
            Some("sf")
        );
        assert_eq!(
            get_default_engine(&next, "chess960", "blitz").as_deref(),
            Some("fairy")
        );
        assert_eq!(
            get_default_engine(&next, "antichess", "bullet").as_deref(),
            Some("fairy")
        );
        assert_eq!(get_default_engine(&next, "standard", "rapid"), None);
        let mut blanks = DefaultEngineMatrix::new();
        blanks.insert(
            "standard".to_owned(),
            BTreeMap::from([("rapid".to_owned(), String::new())]),
        );
        assert_eq!(get_default_engine(&blanks, "standard", "rapid"), None);
    }

    #[test]
    fn default_setup_prefers_stockfish_and_fairy() {
        let stockfish = local("sf", "Stockfish 19", false);
        let fairy = local("fairy", "Fairy-Stockfish", true);
        let engines = vec![stockfish.clone(), fairy.clone()];
        let matrix = default_engine_matrix_for(&engines);
        for speed in GAME_SPEEDS {
            assert_eq!(
                matrix["standard"][speed], "sf",
                "standard {speed}"
            );
            assert_eq!(matrix["chess960"][speed], "sf");
            assert_eq!(matrix["crazyhouse"][speed], "fairy");
            assert_eq!(matrix["antichess"][speed], "fairy");
        }
        assert_eq!(matrix.len(), Variant::ALL.len());
        let standard_only = default_engine_matrix_for(&[stockfish]);
        assert_eq!(standard_only["standard"]["blitz"], "sf");
        assert!(!standard_only.contains_key("crazyhouse"));
        let komodo = local("komodo", "Komodo 14", false);
        assert!(default_engine_matrix_for(&[komodo.clone()]).is_empty());
        assert!(default_pinned_engine_ids(&[komodo]).is_empty());
        assert_eq!(
            default_pinned_engine_ids(&[local("sf", "Stockfish 19", false), local("fairy", "Fairy-Stockfish", true)]),
            vec!["sf".to_owned(), "fairy".to_owned()]
        );
        assert_eq!(default_pinned_engine_ids(&[fairy]), vec!["fairy".to_owned()]);
    }

    fn preset(entry: &FunEnginePreset) -> FunEnginePreset {
        entry.clone()
    }

    #[test]
    fn fun_engine_presets_cover_honest_strength_ranges() {
        let presets = fun_engine_presets();
        assert_eq!(presets.len(), 8);
        assert_eq!(presets[0].elo, 500);
        let standard = standard_fun_engine_presets();
        assert_eq!(standard.len(), 6);
        assert_eq!(standard.last().unwrap().name, "GM Final Boss");
        assert_eq!(standard.last().unwrap().elo, 3200);
        assert!(standard[0].elo >= 1300);
        let bounds = fun_engine_elo_range_bounds();
        assert!(bounds.0 <= 0);
        assert!(bounds.1 >= 3600);
        let _ = preset(&presets[0]);
    }

    #[test]
    fn creates_uniquely_named_strength_limited_engines() {
        let base_engine = local("fairy-1", "Fairy-Stockfish", true);
        let Engine::Local(base) = &base_engine else {
            panic!()
        };
        let existing = vec![local("x", "Queen Bee", true)];
        let created = create_fun_engines(base, &existing, fun_engine_presets());
        let names: Vec<&str> = created.iter().map(|engine| engine.name.as_str()).collect();
        assert!(names.contains(&"Queen Bee 2"));
        assert_eq!(created.len(), 8);
        let first = &created[0];
        assert_eq!(first.path, "/engines/fairy-1");
        assert_ne!(first.id, "fairy-1");
        let settings = first.settings.as_ref().unwrap();
        assert!(settings
            .iter()
            .any(|setting| setting.name == "UCI_LimitStrength" && setting.value == serde_json::json!(true)));
        let elo_values: Vec<&serde_json::Value> = settings
            .iter()
            .filter(|setting| setting.name == "UCI_Elo")
            .map(|setting| &setting.value)
            .collect();
        assert_eq!(elo_values.len(), 1);
        assert_eq!(elo_values[0], &serde_json::json!(500));
    }

    #[test]
    fn skips_existing_presets_and_plans_seeds() {
        let standard = local("sf", "Stockfish 19", false);
        let fairy = local("fairy", "Fairy-Stockfish", true);
        let existing = vec![fairy.clone()];
        let missing = missing_fun_engine_presets(&existing, &[FunEnginePreset { name: "Queen Bee".into(), elo: 1 }]);
        assert_eq!(missing.len(), 1);
        let (created, seeds) = plan_fun_engines(&[standard.clone(), fairy.clone()], FunEngineSeeds::default());
        assert_eq!(
            created.len(),
            fun_engine_presets().len() + standard_fun_engine_presets().len()
        );
        assert!(seeds.variant && seeds.standard);
        let (created, seeds) = plan_fun_engines(&[standard.clone()], FunEngineSeeds::default());
        assert_eq!(created.len(), standard_fun_engine_presets().len());
        assert!(!seeds.variant && seeds.standard);
        let (created, seeds) = plan_fun_engines(
            &[fairy, standard],
            FunEngineSeeds {
                variant: true,
                standard: true,
            },
        );
        assert!(created.is_empty());
        assert_eq!(
            seeds,
            FunEngineSeeds {
                variant: true,
                standard: true
            }
        );
        let (created, seeds) = plan_fun_engines(&[], FunEngineSeeds::default());
        assert!(created.is_empty());
        assert_eq!(seeds, FunEngineSeeds::default());
    }

    #[test]
    fn visible_engine_ids_keep_pinned_and_playing() {
        let engines = vec![local("a", "a", false), local("b", "b", false), local("c", "c", false)];
        let playing = BTreeSet::from(["c".to_owned()]);
        let visible = visible_engine_id_set(&engines, &["b".to_owned()], &playing);
        assert_eq!(visible, BTreeSet::from(["b".to_owned(), "c".to_owned()]));
        let visible = visible_engine_id_set(&engines, &[], &BTreeSet::from(["b".to_owned()]));
        assert_eq!(visible, BTreeSet::from(["b".to_owned()]));
        let visible = visible_engine_id_set(&engines, &[], &BTreeSet::new());
        assert_eq!(visible.len(), 3);
        let visible = visible_engine_id_set(&engines[..1], &["deleted".to_owned()], &BTreeSet::new());
        assert!(visible.is_empty());
    }
}
