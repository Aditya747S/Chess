//! Pure engine/variant compatibility helpers matching v0.3.3
//! `src/utils/variants.ts`, `engines.ts`, `engineCapabilities.ts` and
//! `kibitzers.ts`. No processes are spawned here.

use chess_core::Variant;

use crate::i18n::Message;
use crate::model::EngineOption;

/// Minimal pure view of a configured engine used for variant/kibitzer checks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EngineDescriptor {
    pub id: String,
    pub name: String,
    pub local: bool,
    pub loaded: bool,
    /// The engine's settings include a `UCI_Variant` option (the app's
    /// `engineSupportsVariants` check).
    pub has_uci_variant_setting: bool,
}

impl EngineDescriptor {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            local: true,
            loaded: false,
            has_uci_variant_setting: false,
        }
    }

    pub fn local(mut self, local: bool) -> Self {
        self.local = local;
        self
    }

    pub fn loaded(mut self, loaded: bool) -> Self {
        self.loaded = loaded;
        self
    }

    pub fn variant_setting(mut self, has_uci_variant_setting: bool) -> Self {
        self.has_uci_variant_setting = has_uci_variant_setting;
        self
    }
}

fn normalize_variant(name: Option<&str>) -> String {
    name.unwrap_or("")
        .trim()
        .to_lowercase()
        .chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '_' && *ch != '-')
        .collect()
}

/// `rulesFromVariant`: maps Lichess names, UCI names and aliases to the
/// chessops ruleset. Unknown names and Chess960 map to standard chess rules
/// (Chess960 is chess with Chess960 castling and is selected via
/// `UCI_Chess960`, not `UCI_Variant`).
pub fn rules_from_variant(name: Option<&str>) -> Variant {
    match normalize_variant(name).as_str() {
        "antichess" | "giveaway" | "giveawaychess" | "giveaway(antichess)" | "suicide" => {
            Variant::Antichess
        }
        "atomic" => Variant::Atomic,
        "crazyhouse" => Variant::Crazyhouse,
        "horde" => Variant::Horde,
        "kingofthehill" => Variant::KingOfTheHill,
        "racingkings" => Variant::RacingKings,
        "threecheck" | "3check" => Variant::ThreeCheck,
        _ => Variant::Standard,
    }
}

/// `variantInfo(name).key === "chess960"`.
pub fn is_chess960_variant(name: Option<&str>) -> bool {
    normalize_variant(name) == "chess960"
}

/// `isVariantEngineRequired`: Standard and Chess960 work with any UCI engine.
pub fn requires_variant_engine(name: Option<&str>) -> bool {
    rules_from_variant(name).requires_variant_engine()
}

/// `isAntichessVariant` as used by `coach.ts` helper branches (all Giveaway
/// aliases handled by `rulesFromVariant`).
pub fn is_antichess_variant(name: Option<&str>) -> bool {
    rules_from_variant(name) == Variant::Antichess
}

/// Parse a FEN with the app's variant-name rules. Chess960 castling mode is
/// selected explicitly so Shredder/king-takes-rook rights work.
pub fn parse_position(fen: &str, variant: Option<&str>) -> Result<chess_core::GamePosition, chess_core::CoreError> {
    let rules = rules_from_variant(variant);
    let resolved = if is_chess960_variant(variant) && rules == Variant::Standard {
        Variant::Chess960
    } else {
        rules
    };
    chess_core::GamePosition::from_fen_variant(fen, resolved)
}

/// `UCI_Variant` value for engine options (`None` for standard/Chess960,
/// which use `UCI_Chess960` instead).
pub fn uci_variant_option_value(name: Option<&str>) -> Option<&'static str> {
    let rules = rules_from_variant(name);
    if rules.requires_variant_engine() {
        Some(rules.uci_variant())
    } else {
        None
    }
}

/// `engineSupportsVariant` from `engines.ts`: standard/Chess960 accept any
/// engine; other variants require a local engine whose settings declare
/// `UCI_Variant`.
pub fn engine_supports_variant(
    engine: Option<&EngineDescriptor>,
    variant_name: Option<&str>,
) -> bool {
    let Some(engine) = engine else {
        return false;
    };
    if !requires_variant_engine(variant_name) {
        return true;
    }
    engine.local && engine.has_uci_variant_setting
}

/// `configSupportsVariant` from `engineCapabilities.ts`: reads the engine's
/// own advertised `UCI_Variant` option. Combo choices are compared by ruleset
/// aliases (`giveaway` == `antichess`, `3check` == `threeCheck`).
pub fn config_supports_variant(config: Option<&engine::EngineInfo>, variant: &str) -> bool {
    if !requires_variant_engine(Some(variant)) {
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
    match &option.kind {
        engine::OptionKind::Combo { choices, .. } => {
            let wanted = rules_from_variant(Some(variant));
            choices
                .iter()
                .any(|choice| rules_from_variant(Some(choice)) == wanted)
        }
        _ => true,
    }
}

/// `engineDryRunVariant` option list: engine settings minus `MultiPV` and
/// `UCI_Variant`, plus `UCI_Variant` for variant rulesets.
pub fn dry_run_options(
    settings: Option<&[EngineOption]>,
    variant: Option<&str>,
) -> Vec<EngineOption> {
    let mut options: Vec<EngineOption> = settings
        .unwrap_or(&[])
        .iter()
        .filter(|option| {
            !option.name_matches("multipv") && !option.name_matches("uci_variant")
        })
        .cloned()
        .collect();
    if let Some(value) = uci_variant_option_value(variant) {
        options.push(EngineOption::new("UCI_Variant", value));
    }
    options
}

/// `variant_from_options` from the v0.3.3 engine layer: first `UCI_Variant`
/// option, falling back to standard chess.
pub fn variant_from_options(options: &[EngineOption]) -> Variant {
    options
        .iter()
        .find(|option| option.name.eq_ignore_ascii_case("UCI_Variant"))
        .and_then(|option| Variant::from_name(&option.value))
        .unwrap_or(Variant::Standard)
}

pub const KIBITZER_SUFFIX: &str = "::kibitzer";

/// A kibitzer process running the same binary as another engine gets its own id.
pub fn kibitzer_instance_id(engine_id: &str) -> String {
    if engine_id.ends_with(KIBITZER_SUFFIX) {
        engine_id.to_owned()
    } else {
        format!("{engine_id}{KIBITZER_SUFFIX}")
    }
}

pub fn is_kibitzer_instance(engine_id: &str) -> bool {
    engine_id.ends_with(KIBITZER_SUFFIX)
}

/// Localized name for a synthetic kibitzer instance unless already suffixed.
pub fn kibitzer_instance_name(engine_name: &str) -> Message {
    Message::new("Kibitzers.InstanceName").param("engine", engine_name)
}

/// `findDefaultKibitzer`: first id in the variant's speed-ordered list that is
/// installed, not playing and compatible. `ordered_ids` is the matrix row for
/// the variant (e.g. `[blitz, long]`).
pub fn find_default_kibitzer<'a>(
    engines: &'a [EngineDescriptor],
    playing_ids: &[String],
    variant: Option<&str>,
    ordered_ids: &[String],
) -> Option<&'a EngineDescriptor> {
    let _ = variant;
    for id in ordered_ids {
        if let Some(engine) = engines.iter().find(|engine| &engine.id == id) {
            if !playing_ids.iter().any(|playing| playing == &engine.id)
                && engine_supports_variant(Some(engine), variant)
            {
                return Some(engine);
            }
        }
    }
    None
}

/// `findCompatibleKibitzers`: loaded engines that can analyze this variant
/// and are not playing the game.
pub fn find_compatible_kibitzers<'a>(
    engines: &'a [EngineDescriptor],
    playing_ids: &[String],
    variant: Option<&str>,
) -> Vec<&'a EngineDescriptor> {
    engines
        .iter()
        .filter(|engine| {
            engine.loaded
                && !playing_ids.iter().any(|playing| playing == &engine.id)
                && engine_supports_variant(Some(engine), variant)
        })
        .collect()
}

/// One selected kibitzer target matching `findKibitzerEngines`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KibitzerChoice {
    pub engine_id: String,
    /// True when the target must run as a second process of the same binary.
    pub second_process: bool,
}

/// `findKibitzerEngines`: configured default wins (playing/not-loaded becomes
/// a second process), then idle loaded local, idle loaded other, second
/// process of a playing local, then another playing engine.
pub fn find_kibitzer_engine(
    engines: &[EngineDescriptor],
    playing_ids: &[String],
    variant: Option<&str>,
    default_ordered_ids: Option<&[String]>,
) -> Option<KibitzerChoice> {
    if let Some(ordered_ids) = default_ordered_ids {
        if let Some(configured) =
            find_default_kibitzer(engines, &[], variant, ordered_ids)
        {
            let reuse = configured.loaded
                && !playing_ids.iter().any(|playing| playing == &configured.id);
            return Some(KibitzerChoice {
                engine_id: if reuse {
                    configured.id.clone()
                } else {
                    kibitzer_instance_id(&configured.id)
                },
                second_process: !reuse,
            });
        }
    }
    let compatible: Vec<&EngineDescriptor> = engines
        .iter()
        .filter(|engine| {
            engine.loaded && engine_supports_variant(Some(engine), variant)
        })
        .collect();
    let idle = |engine: &&EngineDescriptor| {
        !playing_ids.iter().any(|playing| playing == &engine.id)
    };
    let pick = |engine: &EngineDescriptor, second_process: bool| KibitzerChoice {
        engine_id: if second_process {
            kibitzer_instance_id(&engine.id)
        } else {
            engine.id.clone()
        },
        second_process,
    };
    if let Some(engine) = compatible.iter().find(|engine| idle(engine) && engine.local) {
        return Some(pick(*engine, false));
    }
    if let Some(engine) = compatible.iter().find(|engine| idle(engine)) {
        return Some(pick(*engine, false));
    }
    if let Some(engine) = compatible
        .iter()
        .find(|engine| engine.local && !idle(engine))
    {
        return Some(pick(*engine, true));
    }
    compatible
        .iter()
        .find(|engine| !idle(engine))
        .map(|engine| pick(*engine, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine(id: &str, variant_support: bool) -> EngineDescriptor {
        EngineDescriptor::new(id, id).variant_setting(variant_support)
    }

    #[test]
    fn variant_rules_cover_aliases_and_standard_defaults() {
        assert_eq!(rules_from_variant(None), Variant::Standard);
        assert_eq!(rules_from_variant(Some("Standard")), Variant::Standard);
        assert_eq!(rules_from_variant(Some("Chess960")), Variant::Standard);
        assert_eq!(rules_from_variant(Some("Giveaway")), Variant::Antichess);
        assert_eq!(rules_from_variant(Some("Antichess")), Variant::Antichess);
        assert_eq!(rules_from_variant(Some("3check")), Variant::ThreeCheck);
        assert_eq!(rules_from_variant(Some("threeCheck")), Variant::ThreeCheck);
        assert_eq!(rules_from_variant(Some("kingOfTheHill")), Variant::KingOfTheHill);
        assert_eq!(rules_from_variant(Some("racingKings")), Variant::RacingKings);
        assert!(requires_variant_engine(Some("Standard")).eq(&false));
        assert!(!requires_variant_engine(Some("Chess960")));
        assert!(requires_variant_engine(Some("Antichess")));
        assert_eq!(uci_variant_option_value(Some("Crazyhouse")), Some("crazyhouse"));
        assert_eq!(uci_variant_option_value(Some("Standard")), None);
        assert_eq!(uci_variant_option_value(Some("Chess960")), None);
        assert!(is_chess960_variant(Some("chess960")));
    }

    #[test]
    fn engine_support_semantics_follow_v033() {
        let plain = engine("sf", false);
        let fairy = engine("fairy", true);
        let remote = EngineDescriptor::new("cloud", "cloud")
            .local(false)
            .variant_setting(true);
        assert!(engine_supports_variant(Some(&plain), Some("Standard")));
        assert!(engine_supports_variant(Some(&plain), Some("Chess960")));
        assert!(engine_supports_variant(Some(&remote), Some("Standard")));
        assert!(!engine_supports_variant(Some(&plain), Some("Antichess")));
        assert!(engine_supports_variant(Some(&fairy), Some("Antichess")));
        assert!(!engine_supports_variant(Some(&remote), Some("Antichess")));
        assert!(!engine_supports_variant(None, Some("Standard")));
    }

    #[test]
    fn config_support_reads_advertised_variant_choices() {
        let combo = engine::EngineInfo {
            name: "Custom".into(),
            author: String::new(),
            options: vec![engine::UciOption {
                name: "UCI_Variant".into(),
                kind: engine::OptionKind::Combo {
                    default: "chess".into(),
                    choices: vec!["chess".into(), "giveaway".into(), "3check".into()],
                },
            }],
        };
        assert!(config_supports_variant(None, "standard"));
        assert!(config_supports_variant(None, "chess960"));
        assert!(config_supports_variant(Some(&combo), "atomic").eq(&false));
        assert!(config_supports_variant(Some(&combo), "antichess"));
        assert!(config_supports_variant(Some(&combo), "threeCheck"));
        assert!(!config_supports_variant(Some(&combo), "crazyhouse"));
        let plain = engine::EngineInfo {
            name: "Plain".into(),
            author: String::new(),
            options: vec![engine::UciOption {
                name: "Threads".into(),
                kind: engine::OptionKind::Spin {
                    default: 1,
                    min: 1,
                    max: 128,
                },
            }],
        };
        assert!(!config_supports_variant(Some(&plain), "atomic"));
        let odd = engine::EngineInfo {
            name: "Odd".into(),
            author: String::new(),
            options: vec![engine::UciOption {
                name: "UCI_Variant".into(),
                kind: engine::OptionKind::String {
                    default: "chess".into(),
                },
            }],
        };
        assert!(config_supports_variant(Some(&odd), "horde"));
    }

    #[test]
    fn dry_run_options_filter_and_add_variant() {
        let settings = vec![
            EngineOption::new("MultiPV", "3"),
            EngineOption::new("Threads", "2"),
            EngineOption::new("UCI_Variant", "chess"),
        ];
        let options = dry_run_options(Some(&settings), Some("Antichess"));
        assert_eq!(
            options,
            vec![
                EngineOption::new("Threads", "2"),
                EngineOption::new("UCI_Variant", "antichess")
            ]
        );
        let standard = dry_run_options(Some(&settings), Some("Chess960"));
        assert_eq!(standard, vec![EngineOption::new("Threads", "2")]);
    }

    #[test]
    fn kibitzer_selection_and_instance_ids() {
        assert_eq!(kibitzer_instance_id("sf"), "sf::kibitzer");
        assert_eq!(kibitzer_instance_id("sf::kibitzer"), "sf::kibitzer");
        assert!(is_kibitzer_instance("sf::kibitzer"));
        assert!(!is_kibitzer_instance("sf"));
        assert_eq!(
            kibitzer_instance_name("Stockfish").key,
            "Kibitzers.InstanceName"
        );

        let engines = vec![
            engine("sf", false),
            engine("fairy", true).loaded(true),
        ];
        let default = ["fairy".to_owned()];
        let choice = find_kibitzer_engine(
            &engines,
            &[],
            Some("Antichess"),
            Some(&default),
        )
        .unwrap();
        assert_eq!(choice.engine_id, "fairy");
        assert!(!choice.second_process);

        let playing = vec!["sf".to_owned()];
        let choice = find_kibitzer_engine(
            &[engine("sf", false).loaded(true)],
            &playing,
            Some("Standard"),
            None,
        )
        .unwrap();
        assert_eq!(choice.engine_id, "sf::kibitzer");
        assert!(choice.second_process);

        let compatible = find_compatible_kibitzers(
            &[engine("sf", false).loaded(true), engine("fairy", true).loaded(true)],
            &[],
            Some("Antichess"),
        );
        assert_eq!(compatible.len(), 1);
        assert_eq!(compatible[0].id, "fairy");
    }
}
