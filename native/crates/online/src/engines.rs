//! Engine schemas, variant capability checks, public engine download catalog
//! normalization and GPU filters ported from v0.3.3 `engines.ts`,
//! `engineCapabilities.ts`, `gpuEngines.ts` and `funEngines.ts`.

use chess_core::Variant;
use serde::{Deserialize, Serialize};

use crate::error::{OnlineError, Service};
use crate::http::{HttpRequest, HttpTransport};
use crate::util::generate_uuid_v4;

pub const REQUIRED_ENGINE_SETTINGS: [&str; 4] = ["MultiPV", "Threads", "Hash", "UCI_Variant"];
pub const FAIRY_STOCKFISH_VERSION: &str = "14.0.1";
pub const FAIRY_STOCKFISH_RELEASE: &str =
    "https://github.com/fairy-stockfish/Fairy-Stockfish/releases/download/fairy_sf_14_0_1_xq";
/// komodochess.com removed these binaries, so the catalog's install buttons 404.
pub const UNAVAILABLE_ENGINE_LINKS: [&str; 2] = [
    "https://komodochess.com/pub/dragon.zip",
    "https://komodochess.com/pub/komodo-14.zip",
];
pub const DEFAULT_ENGINE_CATALOG_URL: &str = "https://www.encroissant.org/engines";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LocalEngineKind {
    Local,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum GoMode {
    Depth { c: f64 },
    Time { c: f64 },
    Nodes { c: f64 },
    Infinite,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EngineSetting {
    pub name: String,
    #[serde(default)]
    pub value: serde_json::Value,
}

impl EngineSetting {
    pub fn new(name: impl Into<String>, value: impl Into<serde_json::Value>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }

    pub fn value_string(&self) -> Option<String> {
        match &self.value {
            serde_json::Value::String(value) => Some(value.clone()),
            serde_json::Value::Number(value) => Some(value.to_string()),
            serde_json::Value::Bool(value) => Some(value.to_string()),
            serde_json::Value::Null => None,
            other => Some(other.to_string()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalEngine {
    #[serde(rename = "type")]
    pub kind: LocalEngineKind,
    #[serde(default = "generate_uuid_v4")]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub elo: Option<i64>,
    #[serde(default)]
    pub download_size: Option<i64>,
    #[serde(default)]
    pub download_link: Option<String>,
    #[serde(default)]
    pub loaded: Option<bool>,
    #[serde(default)]
    pub go: Option<GoMode>,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub settings: Option<Vec<EngineSetting>>,
}

impl LocalEngine {
    pub fn new(id: impl Into<String>, name: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            kind: LocalEngineKind::Local,
            id: id.into(),
            name: name.into(),
            version: String::new(),
            path: path.into(),
            image: None,
            elo: None,
            download_size: None,
            download_link: None,
            loaded: None,
            go: None,
            enabled: None,
            settings: None,
        }
    }

    pub fn settings_slice(&self) -> &[EngineSetting] {
        self.settings.as_deref().unwrap_or(&[])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RemoteEngineKind {
    Chessdb,
    Lichess,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteEngine {
    #[serde(rename = "type")]
    pub kind: RemoteEngineKind,
    #[serde(default = "generate_uuid_v4")]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub loaded: Option<bool>,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub go: Option<GoMode>,
    #[serde(default)]
    pub settings: Option<Vec<EngineSetting>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Engine {
    Local(LocalEngine),
    Remote(RemoteEngine),
}

impl Engine {
    pub fn id(&self) -> &str {
        match self {
            Self::Local(engine) => &engine.id,
            Self::Remote(engine) => &engine.id,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Local(engine) => &engine.name,
            Self::Remote(engine) => &engine.name,
        }
    }

    pub fn is_local(&self) -> bool {
        matches!(self, Self::Local(_))
    }

    pub fn settings(&self) -> Option<&[EngineSetting]> {
        match self {
            Self::Local(engine) => engine.settings.as_deref(),
            Self::Remote(engine) => engine.settings.as_deref(),
        }
    }
}

/// `engineSupportsVariants` / `engineSupportsAntichess`.
pub fn engine_supports_variants(engine: Option<&Engine>) -> bool {
    let Some(Engine::Local(engine)) = engine else {
        return false;
    };
    engine
        .settings_slice()
        .iter()
        .any(|setting| setting.name.eq_ignore_ascii_case("uci_variant"))
}

/// Compatibility alias from v0.3.3 `engines.ts`.
pub fn engine_supports_antichess(engine: Option<&Engine>) -> bool {
    engine_supports_variants(engine)
}

/// Standard/960 work with any UCI engine; other variants need UCI_Variant.
pub fn engine_supports_variant(engine: Option<&Engine>, variant_name: Option<&str>) -> bool {
    let variant = variant_name
        .and_then(Variant::from_name)
        .unwrap_or(Variant::Standard);
    if !variant.requires_variant_engine() {
        return engine.is_some();
    }
    engine_supports_variants(engine)
}

/// Official Fairy-Stockfish download entry (`getFairyStockfishDownload`).
/// The baseline v0.3.3 test expects `None` for macOS without a detected CPU
/// architecture; with an explicit architecture the published x86_64 asset is
/// offered (runs under Rosetta on arm64).
pub fn get_fairy_stockfish_download(
    os: &str,
    bmi2: bool,
    cpu_arch: Option<&str>,
) -> Option<LocalEngine> {
    let is_mac = os == "macos";
    let is_arm = matches!(cpu_arch, Some("aarch64") | Some("arm64"));
    if os != "linux" && os != "windows" && !is_mac {
        return None;
    }
    if is_mac && cpu_arch.is_none() {
        return None;
    }
    let arch_suffix = if is_mac && is_arm {
        ""
    } else if bmi2 {
        "-bmi2"
    } else {
        ""
    };
    let file_name = format!(
        "fairy-stockfish-largeboard_x86-64{}{}",
        arch_suffix,
        if os == "windows" { ".exe" } else { "" }
    );
    let download_size = if os == "windows" {
        24_401_920
    } else if bmi2 {
        25_001_768
    } else {
        25_060_208
    };
    Some(LocalEngine {
        kind: LocalEngineKind::Local,
        id: "fairy-stockfish-download".to_owned(),
        name: "Fairy-Stockfish".to_owned(),
        version: FAIRY_STOCKFISH_VERSION.to_owned(),
        elo: Some(3300),
        download_size: Some(download_size),
        download_link: Some(format!("{FAIRY_STOCKFISH_RELEASE}/{file_name}")),
        path: file_name,
        image: None,
        loaded: Some(false),
        go: None,
        enabled: None,
        settings: None,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefaultEnginesQuery {
    /// Tauri `Platform` string: `linux`, `windows`, `macos`, ...
    pub os: String,
    pub bmi2: bool,
    pub cpu_arch: Option<String>,
}

impl DefaultEnginesQuery {
    pub fn url(&self) -> String {
        format!(
            "{DEFAULT_ENGINE_CATALOG_URL}?os={}&bmi2={}",
            self.os, self.bmi2
        )
    }

    pub fn is_arm(&self) -> bool {
        matches!(self.cpu_arch.as_deref(), Some("aarch64") | Some("arm64"))
    }
}

fn value_string(value: &serde_json::Value, key: &str) -> Option<String> {
    value.get(key).and_then(serde_json::Value::as_str).map(str::to_owned)
}

fn filter_and_normalize_engines(
    raw: &serde_json::Value,
    query: &DefaultEnginesQuery,
) -> Vec<LocalEngine> {
    let Some(entries) = raw.as_array() else {
        return Vec::new();
    };
    let is_arm = query.is_arm();
    let mut out = Vec::new();
    for entry in entries {
        if value_string(entry, "os").as_deref() != Some(query.os.as_str()) {
            continue;
        }
        let arch = value_string(entry, "arch");
        if let (Some(arch), Some(cpu_arch)) = (arch.as_deref(), query.cpu_arch.as_deref()) {
            if arch != cpu_arch {
                continue;
            }
        }
        if let Some(link) = value_string(entry, "downloadLink") {
            if UNAVAILABLE_ENGINE_LINKS.contains(&link.as_str()) {
                continue;
            }
        }
        if !is_arm {
            let bmi2 = entry.get("bmi2").and_then(serde_json::Value::as_bool);
            if bmi2 != Some(query.bmi2) {
                continue;
            }
        }
        let Some(object) = entry.as_object() else {
            continue;
        };
        let mut normalized = object.clone();
        normalized.insert(
            "type".to_owned(),
            serde_json::Value::String("local".to_owned()),
        );
        let existing_id = normalized
            .get("id")
            .and_then(serde_json::Value::as_str)
            .filter(|id| !id.is_empty())
            .map(str::to_owned);
        normalized.insert(
            "id".to_owned(),
            serde_json::Value::String(existing_id.unwrap_or_else(generate_uuid_v4)),
        );
        let value = serde_json::Value::Object(normalized);
        if let Ok(engine) = serde_json::from_value::<LocalEngine>(value) {
            out.push(engine);
        }
    }
    out
}

/// Filters the encroissant.org engine list by OS/arch/BMI2 and appends the
/// official Fairy-Stockfish build when no Fairy engine is already listed.
pub fn normalize_default_engines(
    raw: &serde_json::Value,
    query: &DefaultEnginesQuery,
) -> Vec<LocalEngine> {
    let engines = filter_and_normalize_engines(raw, query);
    with_fairy(engines, query)
}

fn with_fairy(mut engines: Vec<LocalEngine>, query: &DefaultEnginesQuery) -> Vec<LocalEngine> {
    let fairy = get_fairy_stockfish_download(
        &query.os,
        if query.is_arm() { false } else { query.bmi2 },
        query.cpu_arch.as_deref(),
    );
    if let Some(fairy) = fairy {
        if !engines
            .iter()
            .any(|engine| engine.name.to_lowercase().contains("fairy"))
        {
            engines.push(fairy);
        }
    }
    engines
}

/// Source `useDefaultEngines` swallows fetch/JSON failures and falls back to
/// `withFairy([])`; this typed variant preserves the error for callers while
/// `fetch_default_engines_compat` mirrors the nullish fallback.
pub async fn fetch_default_engines(
    transport: &dyn HttpTransport,
    query: &DefaultEnginesQuery,
) -> Result<Vec<LocalEngine>, OnlineError> {
    let url = query.url();
    let request = HttpRequest::get(Service::Encroissant, url);
    let response = transport.send(request).await?;
    if !response.is_success() {
        return Err(OnlineError::EngineCatalog {
            message: format!("status {} for {}", response.status, response.url),
        });
    }
    let raw: serde_json::Value = response.json()?;
    Ok(normalize_default_engines(&raw, query))
}

/// Matches v0.3.3 UI behaviour: any failure yields the fallback Fairy entry.
pub async fn load_default_engines(
    transport: &dyn HttpTransport,
    query: &DefaultEnginesQuery,
) -> Vec<LocalEngine> {
    fetch_default_engines(transport, query)
        .await
        .unwrap_or_else(|_| with_fairy(Vec::new(), query))
}

// ------------------------------------------------------- engine capabilities

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineConfigOption {
    /// `"combo"`, `"string"`, `"spin"`, etc. from the Rust EngineConfig.
    pub kind: String,
    pub name: String,
    pub default: Option<String>,
    pub values: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EngineConfig {
    pub name: String,
    pub options: Vec<EngineConfigOption>,
}

/// `rulesFromVariant` from variants.ts (normalized rules key).
pub fn rules_key(name: &str) -> &'static str {
    let normalized: String = name
        .trim()
        .to_lowercase()
        .chars()
        .filter(|ch| !matches!(ch, ' ' | '_' | '-'))
        .collect();
    match normalized.as_str() {
        "antichess" | "giveaway" | "giveawaychess" | "giveaway(antichess)" | "suicide" => {
            "antichess"
        }
        "atomic" => "atomic",
        "crazyhouse" => "crazyhouse",
        "horde" => "horde",
        "kingofthehill" | "koth" => "kingofthehill",
        "racingkings" => "racingkings",
        "threecheck" | "3check" => "3check",
        _ => "chess",
    }
}

/// `configSupportsVariant` from `engineCapabilities.ts`: reads the engine's own
/// UCI_Variant option list instead of assuming variant support.
pub fn config_supports_variant(config: Option<&EngineConfig>, variant: &str) -> bool {
    let variant_value = Variant::from_name(variant).unwrap_or(Variant::Standard);
    if !variant_value.requires_variant_engine() {
        return true;
    }
    let Some(config) = config else {
        return false;
    };
    let Some(option) = config
        .options
        .iter()
        .find(|option| option.name.eq_ignore_ascii_case("uci_variant"))
    else {
        return false;
    };
    if !option.kind.eq_ignore_ascii_case("combo") {
        return true;
    }
    let wanted = rules_key(variant);
    option
        .values
        .iter()
        .any(|name| rules_key(name) == wanted)
}

// ------------------------------------------------------------ GPU filtering

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuCapability {
    pub has_gpu: bool,
    pub nvidia: bool,
    pub metal: bool,
}

pub fn engine_gpu_variant(id: &str) -> Option<&'static str> {
    if id.ends_with("-gpu") {
        Some("gpu")
    } else if id.ends_with("-cpu") {
        Some("cpu")
    } else {
        None
    }
}

pub fn paired_gpu_engine_id(id: &str) -> Option<String> {
    if let Some(prefix) = id.strip_suffix("-gpu") {
        Some(format!("{prefix}-cpu"))
    } else if let Some(prefix) = id.strip_suffix("-cpu") {
        Some(format!("{prefix}-gpu"))
    } else {
        None
    }
}

/// Hides the non-matching CPU/GPU variant when its pair exists.
pub fn filter_engines_by_gpu<T>(
    engines: &[T],
    capability: Option<&GpuCapability>,
    id_of: impl Fn(&T) -> &str,
) -> Vec<T>
where
    T: Clone,
{
    let ids: Vec<&str> = engines.iter().map(&id_of).collect();
    engines
        .iter()
        .filter(|engine| {
            let id = id_of(engine);
            let Some(variant) = engine_gpu_variant(id) else {
                return true;
            };
            let Some(pair) = paired_gpu_engine_id(id) else {
                return true;
            };
            if !ids.contains(&pair.as_str()) {
                return true;
            }
            match capability {
                None => variant == "cpu",
                Some(capability) => {
                    if capability.has_gpu {
                        variant == "gpu"
                    } else {
                        variant == "cpu"
                    }
                }
            }
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(name: &str) -> LocalEngine {
        LocalEngine::new("engine-1", name, "/engines/stockfish")
    }

    #[test]
    fn fairy_stockfish_download_matches_published_assets() {
        assert_eq!(
            get_fairy_stockfish_download("linux", false, None)
                .unwrap()
                .download_link
                .as_deref(),
            Some(format!("{FAIRY_STOCKFISH_RELEASE}/fairy-stockfish-largeboard_x86-64").as_str())
        );
        assert_eq!(
            get_fairy_stockfish_download("linux", true, None)
                .unwrap()
                .download_link
                .as_deref(),
            Some(format!("{FAIRY_STOCKFISH_RELEASE}/fairy-stockfish-largeboard_x86-64-bmi2").as_str())
        );
        assert_eq!(
            get_fairy_stockfish_download("windows", false, None)
                .unwrap()
                .path,
            "fairy-stockfish-largeboard_x86-64.exe"
        );
        assert!(get_fairy_stockfish_download("macos", false, None).is_none());
        let mac_arm = get_fairy_stockfish_download("macos", true, Some("arm64")).unwrap();
        assert_eq!(mac_arm.path, "fairy-stockfish-largeboard_x86-64");
        assert!(get_fairy_stockfish_download("android", false, None).is_none());
    }

    #[test]
    fn variant_capability_comes_from_uci_options() {
        let with_variant = LocalEngine {
            settings: Some(vec![EngineSetting::new("UCI_Variant", "chess")]),
            ..local("Custom")
        };
        assert!(engine_supports_antichess(Some(&Engine::Local(
            with_variant.clone()
        ))));
        assert!(!engine_supports_antichess(Some(&Engine::Local(local(
            "Fairy-Stockfish"
        )))));
        assert!(!engine_supports_antichess(None));
        assert!(engine_supports_variant(
            Some(&Engine::Local(with_variant)),
            Some("giveaway")
        ));
        assert!(!engine_supports_variant(
            Some(&Engine::Local(local("Stockfish"))),
            Some("crazyhouse")
        ));
        assert!(engine_supports_variant(
            Some(&Engine::Local(local("Stockfish"))),
            Some("standard")
        ));
    }

    #[test]
    fn engine_schema_round_trips_local_and_remote() {
        let json = r#"{"type":"local","id":"x","name":"S","version":"","path":"/e/s","settings":[{"name":"MultiPV","value":1}],"go":{"t":"Infinite"}}"#;
        let engine: Engine = serde_json::from_str(json).unwrap();
        let Engine::Local(local_engine) = &engine else {
            panic!("expected local");
        };
        assert_eq!(local_engine.id, "x");
        assert_eq!(local_engine.settings_slice()[0].value, serde_json::json!(1));
        let remote: Engine = serde_json::from_str(
            r#"{"type":"lichess","id":"r","name":"Lichess Cloud","url":"https://lichess.org"}"#,
        )
        .unwrap();
        assert!(matches!(remote, Engine::Remote(_)));
    }

    #[tokio::test]
    async fn default_engines_filter_os_arch_bmi2_and_unavailable_links() {
        let raw: serde_json::Value = serde_json::from_str(
            r#"[
                {"id":"sf","name":"Stockfish","version":"1","path":"stockfish","os":"linux","bmi2":false,"arch":"x86_64","downloadLink":"https://x/sf"},
                {"id":"sf-bmi2","name":"Stockfish BMI2","version":"1","path":"stockfish","os":"linux","bmi2":true,"arch":"x86_64","downloadLink":"https://x/sf2"},
                {"id":"dragon","name":"Dragon","version":"1","path":"dragon","os":"linux","bmi2":false,"arch":"x86_64","downloadLink":"https://komodochess.com/pub/dragon.zip"},
                {"id":"win","name":"WinOnly","version":"1","path":"win","os":"windows","bmi2":false},
                {"id":"","name":"NoId","version":"1","path":"no","os":"linux","bmi2":false}
            ]"#,
        )
        .unwrap();
        let query = DefaultEnginesQuery {
            os: "linux".to_owned(),
            bmi2: false,
            cpu_arch: Some("x86_64".to_owned()),
        };
        let engines = normalize_default_engines(&raw, &query);
        let names: Vec<&str> = engines.iter().map(|e| e.name.as_str()).collect();
        assert!(names.contains(&"Stockfish"));
        assert!(!names.contains(&"Stockfish BMI2"));
        assert!(!names.contains(&"Dragon"));
        assert!(!names.contains(&"WinOnly"));
        assert!(names.contains(&"NoId"));
        assert!(names.contains(&"Fairy-Stockfish"));
        let no_id = engines.iter().find(|e| e.name == "NoId").unwrap();
        assert!(!no_id.id.is_empty());
        assert_eq!(query.url(), "https://www.encroissant.org/engines?os=linux&bmi2=false");
    }

    #[test]
    fn config_supports_variant_reads_combo_and_non_combo() {
        let combo = EngineConfig {
            name: "Custom".into(),
            options: vec![EngineConfigOption {
                kind: "combo".into(),
                name: "UCI_Variant".into(),
                default: Some("chess".into()),
                values: vec!["chess".into(), "atomic".into(), "crazyhouse".into()],
            }],
        };
        assert!(config_supports_variant(None, "standard"));
        assert!(config_supports_variant(None, "chess960"));
        assert!(config_supports_variant(Some(&combo), "atomic"));
        assert!(config_supports_variant(Some(&combo), "crazyhouse"));
        assert!(!config_supports_variant(Some(&combo), "giveaway"));
        let aliases = EngineConfig {
            name: "Aliases".into(),
            options: vec![EngineConfigOption {
                kind: "combo".into(),
                name: "UCI_Variant".into(),
                default: None,
                values: vec!["chess".into(), "giveaway".into(), "3check".into()],
            }],
        };
        assert!(config_supports_variant(Some(&aliases), "antichess"));
        assert!(config_supports_variant(Some(&aliases), "threeCheck"));
        let non_combo = EngineConfig {
            name: "Odd".into(),
            options: vec![EngineConfigOption {
                kind: "string".into(),
                name: "UCI_Variant".into(),
                default: Some("chess".into()),
                values: Vec::new(),
            }],
        };
        assert!(config_supports_variant(Some(&non_combo), "horde"));
        assert!(!config_supports_variant(Some(&EngineConfig::default()), "atomic"));
    }

    #[test]
    fn gpu_filter_hides_unpaired_or_non_matching_variant() {
        let engines = vec![
            LocalEngine::new("lc0-gpu", "GPU", "/e/g"),
            LocalEngine::new("lc0-cpu", "CPU", "/e/c"),
            LocalEngine::new("sf", "SF", "/e/s"),
        ];
        fn ids(engine: &LocalEngine) -> &str {
            engine.id.as_str()
        }
        let filtered = filter_engines_by_gpu(&engines, None, ids);
        assert_eq!(filtered.len(), 2);
        assert!(filtered.iter().any(|e| e.id == "lc0-cpu"));
        assert!(filtered.iter().any(|e| e.id == "sf"));
        let gpu = GpuCapability {
            has_gpu: true,
            nvidia: false,
            metal: false,
        };
        let filtered = filter_engines_by_gpu(&engines, Some(&gpu), ids);
        assert!(filtered.iter().any(|e| e.id == "lc0-gpu"));
        assert!(!filtered.iter().any(|e| e.id == "lc0-cpu"));
        assert_eq!(paired_gpu_engine_id("lc0-gpu").as_deref(), Some("lc0-cpu"));
    }
}
