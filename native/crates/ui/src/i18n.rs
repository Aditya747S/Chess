//! Localization runtime for the 19 shipped Chess locales.
//!
//! Locale JSON files are embedded at compile time and parsed once per locale on
//! first use. Keys are flat; dots are part of the key name (`keySeparator: false`
//! in the current app). Missing keys fall back to `en-US` without cloning maps.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

const EN_US_JSON: &str = include_str!("../locales/en-US.json");
const EN_GB_JSON: &str = include_str!("../locales/en-GB.json");
const PT_PT_JSON: &str = include_str!("../locales/pt-PT.json");
const ZH_CN_JSON: &str = include_str!("../locales/zh-CN.json");
const RU_RU_JSON: &str = include_str!("../locales/ru-RU.json");
const UK_UA_JSON: &str = include_str!("../locales/uk-UA.json");
const BE_BY_JSON: &str = include_str!("../locales/be-BY.json");
const NB_NO_JSON: &str = include_str!("../locales/nb-NO.json");
const PL_PL_JSON: &str = include_str!("../locales/pl-PL.json");
const ES_ES_JSON: &str = include_str!("../locales/es-ES.json");
const IT_IT_JSON: &str = include_str!("../locales/it-IT.json");
const FR_FR_JSON: &str = include_str!("../locales/fr-FR.json");
const TR_TR_JSON: &str = include_str!("../locales/tr-TR.json");
const KO_KR_JSON: &str = include_str!("../locales/ko-KR.json");
const ZH_TW_JSON: &str = include_str!("../locales/zh-TW.json");
const DE_DE_JSON: &str = include_str!("../locales/de-DE.json");
const CS_CZ_JSON: &str = include_str!("../locales/cs-CZ.json");
const AR_EG_JSON: &str = include_str!("../locales/ar-EG.json");
const HI_IN_JSON: &str = include_str!("../locales/hi-IN.json");

const RAW_LOCALES: [&str; Locale::COUNT] = [
    EN_US_JSON,
    EN_GB_JSON,
    PT_PT_JSON,
    ZH_CN_JSON,
    RU_RU_JSON,
    UK_UA_JSON,
    BE_BY_JSON,
    NB_NO_JSON,
    PL_PL_JSON,
    ES_ES_JSON,
    IT_IT_JSON,
    FR_FR_JSON,
    TR_TR_JSON,
    KO_KR_JSON,
    ZH_TW_JSON,
    DE_DE_JSON,
    CS_CZ_JSON,
    AR_EG_JSON,
    HI_IN_JSON,
];

/// Every locale shipped by the current app, in `i18next.config.ts` order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Locale {
    #[default]
    EnUs,
    EnGb,
    PtPt,
    ZhCn,
    RuRu,
    UkUa,
    BeBy,
    NbNo,
    PlPl,
    EsEs,
    ItIt,
    FrFr,
    TrTr,
    KoKr,
    ZhTw,
    DeDe,
    CsCz,
    ArEg,
    HiIn,
}

impl Locale {
    pub const COUNT: usize = 19;
    pub const ALL: [Self; Self::COUNT] = [
        Self::EnUs,
        Self::EnGb,
        Self::PtPt,
        Self::ZhCn,
        Self::RuRu,
        Self::UkUa,
        Self::BeBy,
        Self::NbNo,
        Self::PlPl,
        Self::EsEs,
        Self::ItIt,
        Self::FrFr,
        Self::TrTr,
        Self::KoKr,
        Self::ZhTw,
        Self::DeDe,
        Self::CsCz,
        Self::ArEg,
        Self::HiIn,
    ];

    pub const fn code(self) -> &'static str {
        match self {
            Self::EnUs => "en-US",
            Self::EnGb => "en-GB",
            Self::PtPt => "pt-PT",
            Self::ZhCn => "zh-CN",
            Self::RuRu => "ru-RU",
            Self::UkUa => "uk-UA",
            Self::BeBy => "be-BY",
            Self::NbNo => "nb-NO",
            Self::PlPl => "pl-PL",
            Self::EsEs => "es-ES",
            Self::ItIt => "it-IT",
            Self::FrFr => "fr-FR",
            Self::TrTr => "tr-TR",
            Self::KoKr => "ko-KR",
            Self::ZhTw => "zh-TW",
            Self::DeDe => "de-DE",
            Self::CsCz => "cs-CZ",
            Self::ArEg => "ar-EG",
            Self::HiIn => "hi-IN",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        let code = code.trim();
        Self::ALL
            .into_iter()
            .find(|locale| locale.code().eq_ignore_ascii_case(code))
    }

    pub const fn is_rtl(self) -> bool {
        matches!(self, Self::ArEg)
    }
}

pub const FALLBACK_LOCALE: Locale = Locale::EnUs;

/// Failure parsing one embedded locale catalogue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocaleError {
    pub locale: Locale,
    pub message: String,
}

impl LocaleError {
    fn new(locale: Locale, message: impl Into<String>) -> Self {
        Self {
            locale,
            message: message.into(),
        }
    }
}

impl fmt::Display for LocaleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "failed to load locale {}: {}", self.locale.code(), self.message)
    }
}

impl std::error::Error for LocaleError {}

/// One parsed locale catalogue, flattened to dotted keys.
#[derive(Debug)]
pub struct Catalog {
    entries: HashMap<Box<str>, Box<str>>,
}

impl Catalog {
    fn parse(locale: Locale, raw: &str) -> Result<Self, LocaleError> {
        let root: serde_json::Value = serde_json::from_str(raw)
            .map_err(|err| LocaleError::new(locale, format!("invalid JSON: {err}")))?;
        let object = root
            .get("translation")
            .and_then(serde_json::Value::as_object)
            .ok_or_else(|| LocaleError::new(locale, "missing \"translation\" object"))?;
        let mut entries = HashMap::with_capacity(object.len());
        for (key, value) in object {
            let text = value.as_str().ok_or_else(|| {
                LocaleError::new(locale, format!("non-string value for key {key:?}"))
            })?;
            entries.insert(Box::from(key.as_str()), Box::from(text));
        }
        Ok(Self { entries })
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(|text| &**text)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> + '_ {
        self.entries.keys().map(|key| &**key)
    }
}

static CATALOGS: [OnceLock<Result<Catalog, LocaleError>>; Locale::COUNT] =
    [const { OnceLock::new() }; Locale::COUNT];
static CURRENT: AtomicU8 = AtomicU8::new(Locale::EnUs as u8);

/// Parses (once) and returns the catalogue for `locale`.
pub fn load_locale(locale: Locale) -> Result<&'static Catalog, &'static LocaleError> {
    CATALOGS[locale as usize]
        .get_or_init(|| Catalog::parse(locale, RAW_LOCALES[locale as usize]))
        .as_ref()
}

fn catalog(locale: Locale) -> Option<&'static Catalog> {
    load_locale(locale).ok()
}

/// The currently selected language, defaulting to `en-US`.
pub fn current_locale() -> Locale {
    Locale::ALL
        .get(CURRENT.load(Ordering::Relaxed) as usize)
        .copied()
        .unwrap_or(FALLBACK_LOCALE)
}

/// Switches the active language and returns the previous one.
pub fn set_locale(locale: Locale) -> Locale {
    let previous = current_locale();
    CURRENT.store(locale as u8, Ordering::Relaxed);
    previous
}

/// Switches the active language from a persisted code such as `"de-DE"`.
pub fn set_locale_code(code: &str) -> Option<Locale> {
    let locale = Locale::from_code(code)?;
    set_locale(locale);
    Some(locale)
}

/// CLDR cardinal plural categories used by `Intl.PluralRules` in i18next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluralCategory {
    Zero,
    One,
    Two,
    Few,
    Many,
    Other,
}

impl PluralCategory {
    pub const fn suffix(self) -> &'static str {
        match self {
            Self::Zero => "zero",
            Self::One => "one",
            Self::Two => "two",
            Self::Few => "few",
            Self::Many => "many",
            Self::Other => "other",
        }
    }
}

/// Selects the cardinal plural category for an integer count.
///
/// This mirrors `Intl.PluralRules(locale, { type: "cardinal" })` for the
/// languages the app ships, including the newer `many` category for exact
/// millions in es/fr/it/pt.
pub fn plural_category(locale: Locale, count: i64) -> PluralCategory {
    let n = count.unsigned_abs();
    let n10 = n % 10;
    let n100 = n % 100;
    match locale {
        Locale::EnUs | Locale::EnGb | Locale::DeDe | Locale::NbNo | Locale::TrTr => {
            if n == 1 {
                PluralCategory::One
            } else {
                PluralCategory::Other
            }
        }
        Locale::EsEs | Locale::ItIt | Locale::PtPt => {
            if n == 1 {
                PluralCategory::One
            } else if n != 0 && n % 1_000_000 == 0 {
                PluralCategory::Many
            } else {
                PluralCategory::Other
            }
        }
        Locale::FrFr => {
            if n <= 1 {
                PluralCategory::One
            } else if n % 1_000_000 == 0 {
                PluralCategory::Many
            } else {
                PluralCategory::Other
            }
        }
        Locale::PlPl => {
            if n == 1 {
                PluralCategory::One
            } else if matches!(n10, 2..=4) && !matches!(n100, 12..=14) {
                PluralCategory::Few
            } else if matches!(n10, 0 | 1 | 5..=9) || matches!(n100, 12..=14) {
                PluralCategory::Many
            } else {
                PluralCategory::Other
            }
        }
        Locale::CsCz => {
            if n == 1 {
                PluralCategory::One
            } else if (2..=4).contains(&n) {
                PluralCategory::Few
            } else {
                PluralCategory::Other
            }
        }
        Locale::RuRu | Locale::UkUa | Locale::BeBy => {
            if n10 == 1 && n100 != 11 {
                PluralCategory::One
            } else if matches!(n10, 2..=4) && !matches!(n100, 12..=14) {
                PluralCategory::Few
            } else if n10 == 0 || matches!(n10, 5..=9) || matches!(n100, 11..=14) {
                PluralCategory::Many
            } else {
                PluralCategory::Other
            }
        }
        Locale::ArEg => {
            if n == 0 {
                PluralCategory::Zero
            } else if n == 1 {
                PluralCategory::One
            } else if n == 2 {
                PluralCategory::Two
            } else if matches!(n100, 3..=10) {
                PluralCategory::Few
            } else if matches!(n100, 11..=99) {
                PluralCategory::Many
            } else {
                PluralCategory::Other
            }
        }
        Locale::HiIn => {
            if n <= 1 {
                PluralCategory::One
            } else {
                PluralCategory::Other
            }
        }
        Locale::KoKr | Locale::ZhCn | Locale::ZhTw => PluralCategory::Other,
    }
}

fn lookup_in_locale<'c>(
    locale: Locale,
    catalog: &'c Catalog,
    key: &str,
    count: Option<i64>,
) -> Option<&'c str> {
    if let Some(count) = count {
        // i18next tries an explicit `_zero` key for count 0 in every locale,
        // even when CLDR selects `other` for that language.
        if count == 0 {
            let zero_key = format!("{key}_zero");
            if let Some(text) = catalog.get(&zero_key) {
                return Some(text);
            }
        }
        let plural_key = format!("{key}_{}", plural_category(locale, count).suffix());
        if let Some(text) = catalog.get(&plural_key) {
            return Some(text);
        }
    }
    catalog.get(key)
}

fn resolve_in<'c>(
    locale: Locale,
    local: Option<&'c Catalog>,
    fallback: Option<&'c Catalog>,
    key: &str,
    count: Option<i64>,
) -> Option<&'c str> {
    local
        .and_then(|catalog| lookup_in_locale(locale, catalog, key, count))
        .or_else(|| {
            if locale == FALLBACK_LOCALE {
                None
            } else {
                fallback.and_then(|catalog| lookup_in_locale(FALLBACK_LOCALE, catalog, key, count))
            }
        })
}

fn resolve_static(locale: Locale, key: &str, count: Option<i64>) -> Option<&'static str> {
    let local = catalog(locale);
    let fallback = if locale == FALLBACK_LOCALE {
        None
    } else {
        catalog(FALLBACK_LOCALE)
    };
    resolve_in(locale, local, fallback, key, count)
}

fn count_arg(args: &[(&str, &str)]) -> Option<i64> {
    args.iter()
        .find(|entry| entry.0 == "count")
        .and_then(|entry| entry.1.trim().parse::<i64>().ok())
}

#[cfg(test)]
fn placeholders(text: &str) -> std::collections::BTreeSet<&str> {
    let mut found = std::collections::BTreeSet::new();
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            break;
        };
        let raw = after[..end].trim();
        let name = raw.strip_prefix('-').map(str::trim_start).unwrap_or(raw);
        if !name.is_empty() {
            found.insert(name);
        }
        rest = &after[end + 2..];
    }
    found
}

fn interpolate<'a>(template: &'a str, args: &[(&str, &str)]) -> Cow<'a, str> {
    if !template.contains("{{") {
        return Cow::Borrowed(template);
    }
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            break;
        };
        out.push_str(&rest[..start]);
        let raw = after[..end].trim();
        let name = raw.strip_prefix('-').map(str::trim_start).unwrap_or(raw);
        let value = args
            .iter()
            .find(|entry| entry.0 == name)
            .map(|entry| entry.1)
            .unwrap_or("");
        out.push_str(value);
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// Text for `key` in `locale`, falling back to `en-US`, then to the key itself.
pub fn t_locale<'a>(locale: Locale, key: &'a str) -> &'a str {
    let text: &'a str = match resolve_static(locale, key, None) {
        Some(text) => text,
        None => key,
    };
    text
}

/// Text for `key` in the current locale.
pub fn t<'a>(key: &'a str) -> &'a str {
    t_locale(current_locale(), key)
}

/// Text for `key` in `locale` with `{{name}}` interpolation and plural selection
/// from a `"count"` argument. Borrows the catalogue string unless interpolation
/// is needed.
pub fn t_with_locale<'a>(
    locale: Locale,
    key: &'a str,
    args: &[(&str, &str)],
) -> Cow<'a, str> {
    let text: &'a str = match resolve_static(locale, key, count_arg(args)) {
        Some(text) => text,
        None => key,
    };
    interpolate(text, args)
}

/// Text for `key` in the current locale with interpolation/plural arguments.
pub fn t_with<'a>(key: &'a str, args: &[(&str, &str)]) -> Cow<'a, str> {
    t_with_locale(current_locale(), key, args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    const EXPECTED_COUNTS: [(Locale, usize); Locale::COUNT] = [
        (Locale::EnUs, 2914),
        (Locale::EnGb, 2914),
        (Locale::PtPt, 2985),
        (Locale::ZhCn, 2914),
        (Locale::RuRu, 3055),
        (Locale::UkUa, 3054),
        (Locale::BeBy, 3054),
        (Locale::NbNo, 2914),
        (Locale::PlPl, 3054),
        (Locale::EsEs, 2984),
        (Locale::ItIt, 2984),
        (Locale::FrFr, 2985),
        (Locale::TrTr, 2914),
        (Locale::KoKr, 2914),
        (Locale::ZhTw, 2914),
        (Locale::DeDe, 2914),
        (Locale::CsCz, 3054),
        (Locale::ArEg, 3188),
        (Locale::HiIn, 2914),
    ];

    const PLURAL_SUFFIXES: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];

    fn plural_base(key: &str) -> Option<&str> {
        PLURAL_SUFFIXES
            .iter()
            .find_map(|suffix| key.strip_suffix(&format!("_{suffix}")))
    }

    #[test]
    fn locale_listing_and_codes() {
        assert_eq!(Locale::ALL.len(), 19);
        let codes: Vec<&str> = Locale::ALL.iter().map(|locale| locale.code()).collect();
        assert_eq!(
            codes,
            vec![
                "en-US", "en-GB", "pt-PT", "zh-CN", "ru-RU", "uk-UA", "be-BY", "nb-NO",
                "pl-PL", "es-ES", "it-IT", "fr-FR", "tr-TR", "ko-KR", "zh-TW", "de-DE",
                "cs-CZ", "ar-EG", "hi-IN",
            ]
        );
        assert_eq!(Locale::from_code("de-DE"), Some(Locale::DeDe));
        assert_eq!(Locale::from_code(" ar-eg "), Some(Locale::ArEg));
        assert_eq!(Locale::from_code("xx-XX"), None);
        assert_eq!(Locale::default(), Locale::EnUs);
        assert!(Locale::ArEg.is_rtl());
        assert!(!Locale::EnUs.is_rtl());
    }

    #[test]
    fn all_19_locales_parse_with_expected_key_counts() {
        for (locale, expected) in EXPECTED_COUNTS {
            let catalog = load_locale(locale).unwrap_or_else(|err| panic!("{err}"));
            assert_eq!(catalog.len(), expected, "key count changed for {}", locale.code());
        }
    }

    #[test]
    fn every_english_key_exists_in_every_locale() {
        let english = load_locale(Locale::EnUs).expect("en-US");
        assert_eq!(english.len(), 2914);
        for locale in Locale::ALL {
            let catalog = load_locale(locale).unwrap_or_else(|err| panic!("{err}"));
            for key in english.keys() {
                assert!(
                    catalog.get(key).is_some(),
                    "{} is missing en-US key {key}",
                    locale.code()
                );
            }
            assert!(catalog.len() >= english.len());
        }
    }

    #[test]
    fn placeholder_sets_match_across_locales() {
        let english = load_locale(Locale::EnUs).expect("en-US");
        let mut plural_bases = BTreeSet::new();
        let mut base_placeholders: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for key in english.keys() {
            if let Some(base) = plural_base(key) {
                plural_bases.insert(base);
                base_placeholders
                    .entry(base)
                    .or_default()
                    .extend(placeholders(english.get(key).expect("english key")));
            }
        }

        for locale in Locale::ALL {
            let catalog = load_locale(locale).unwrap_or_else(|err| panic!("{err}"));
            for key in english.keys() {
                let en_text = english.get(key).expect("english key");
                let local_text = catalog
                    .get(key)
                    .unwrap_or_else(|| panic!("{} is missing {key}", locale.code()));
                // Arabic zero/one/two forms legitimately spell out the count and
                // omit `{{count}}`; compare the union of each plural base below.
                if plural_base(key).is_some_and(|base| plural_bases.contains(base)) {
                    continue;
                }
                assert_eq!(
                    placeholders(en_text),
                    placeholders(local_text),
                    "{} placeholder mismatch for {key}",
                    locale.code()
                );
            }

            for base in &plural_bases {
                let allowed = &base_placeholders[*base];
                let mut union = BTreeSet::new();
                for suffix in PLURAL_SUFFIXES {
                    let key = format!("{base}_{suffix}");
                    if let Some(text) = catalog.get(&key) {
                        let found = placeholders(text);
                        assert!(
                            found.is_subset(allowed),
                            "{} has a placeholder in {key} that en-US lacks",
                            locale.code()
                        );
                        union.extend(found);
                    }
                }
                assert_eq!(
                    &union,
                    allowed,
                    "{} plural placeholder union mismatch for {base}",
                    locale.code()
                );
            }
        }
    }

    #[test]
    fn interpolation_and_borrowing() {
        assert_eq!(
            t_with_locale(
                Locale::EnUs,
                "Board.Analysis.Coverage",
                &[("evaluated", "3"), ("total", "5")]
            )
            .as_ref(),
            "3/5 analyzed"
        );
        // Missing variables become empty strings, matching i18next.
        assert_eq!(
            t_with_locale(Locale::EnUs, "Board.Analysis.Coverage", &[("evaluated", "3")]).as_ref(),
            "3/ analyzed"
        );
        assert!(matches!(
            t_with_locale(Locale::EnUs, "Common.Save", &[]),
            Cow::Borrowed(_)
        ));
        assert_eq!(t_locale(Locale::DeDe, "Common.Save"), "Speichern");
        assert_eq!(t_locale(Locale::DeDe, "Missing.Key"), "Missing.Key");
        assert_eq!(t_locale(Locale::EnUs, "Unknown.Key"), "Unknown.Key");
    }

    #[test]
    fn fallback_to_english_when_locale_lacks_key() {
        let local = Catalog::parse(
            Locale::DeDe,
            r#"{"translation":{"Only.Local":"lokal","With.Var":"Hallo {{name}}"}}"#,
        )
        .expect("partial local catalogue");
        let fallback = Catalog::parse(
            Locale::EnUs,
            r#"{"translation":{"Only.Local":"local","Only.English":"english","With.Var":"Hello {{name}}"}}"#,
        )
        .expect("partial English catalogue");

        assert_eq!(
            resolve_in(Locale::DeDe, Some(&local), Some(&fallback), "Only.Local", None),
            Some("lokal")
        );
        assert_eq!(
            resolve_in(
                Locale::DeDe,
                Some(&local),
                Some(&fallback),
                "Only.English",
                None
            ),
            Some("english")
        );
        assert_eq!(
            resolve_in(Locale::DeDe, Some(&local), Some(&fallback), "Missing.Key", None),
            None
        );
        assert_eq!(
            interpolate(
                resolve_in(
                    Locale::DeDe,
                    Some(&local),
                    Some(&fallback),
                    "Only.English",
                    None
                )
                .unwrap(),
                &[("name", "Ada")]
            )
            .as_ref(),
            "english"
        );
        assert_eq!(
            interpolate(
                resolve_in(Locale::DeDe, Some(&local), Some(&fallback), "With.Var", None).unwrap(),
                &[("name", "Ada")]
            )
            .as_ref(),
            "Hallo Ada"
        );
    }

    #[test]
    fn plural_rules_and_plural_lookup() {
        assert_eq!(plural_category(Locale::EnUs, 0), PluralCategory::Other);
        assert_eq!(plural_category(Locale::EnUs, 1), PluralCategory::One);
        assert_eq!(plural_category(Locale::FrFr, 0), PluralCategory::One);
        assert_eq!(plural_category(Locale::ArEg, 0), PluralCategory::Zero);
        assert_eq!(plural_category(Locale::ArEg, 1), PluralCategory::One);
        assert_eq!(plural_category(Locale::ArEg, 2), PluralCategory::Two);
        assert_eq!(plural_category(Locale::ArEg, 3), PluralCategory::Few);
        assert_eq!(plural_category(Locale::ArEg, 11), PluralCategory::Many);
        assert_eq!(plural_category(Locale::ArEg, 100), PluralCategory::Other);
        assert_eq!(plural_category(Locale::PlPl, 1), PluralCategory::One);
        assert_eq!(plural_category(Locale::PlPl, 2), PluralCategory::Few);
        assert_eq!(plural_category(Locale::PlPl, 5), PluralCategory::Many);
        assert_eq!(plural_category(Locale::PlPl, 12), PluralCategory::Many);
        assert_eq!(plural_category(Locale::PlPl, 22), PluralCategory::Few);
        assert_eq!(plural_category(Locale::RuRu, 1), PluralCategory::One);
        assert_eq!(plural_category(Locale::RuRu, 2), PluralCategory::Few);
        assert_eq!(plural_category(Locale::RuRu, 11), PluralCategory::Many);
        assert_eq!(plural_category(Locale::CsCz, 3), PluralCategory::Few);
        assert_eq!(plural_category(Locale::EsEs, 1_000_000), PluralCategory::Many);
        assert_eq!(plural_category(Locale::HiIn, 0), PluralCategory::One);
        assert_eq!(plural_category(Locale::HiIn, 2), PluralCategory::Other);
        assert_eq!(plural_category(Locale::ZhCn, 1), PluralCategory::Other);

        let ar = load_locale(Locale::ArEg).expect("ar-EG");
        for (count, suffix) in [
            ("0", "zero"),
            ("1", "one"),
            ("2", "two"),
            ("3", "few"),
            ("11", "many"),
            ("100", "other"),
        ] {
            let key = format!("Home.Personal.DrawCount_{suffix}");
            let expected = ar.get(&key).expect("Arabic plural form");
            let actual = t_with_locale(
                Locale::ArEg,
                "Home.Personal.DrawCount",
                &[("count", count)],
            );
            // `zero`/`one`/`two` omit {{count}}, so compare the selected template
            // by interpolating with count where present.
            let expected_interpolated = interpolate(expected, &[("count", count)]);
            assert_eq!(actual.as_ref(), expected_interpolated.as_ref(), "count {count}");
        }

        let en = load_locale(Locale::EnUs).expect("en-US");
        assert_eq!(
            t_with_locale(Locale::EnUs, "Home.Personal.DrawCount", &[("count", "1")]).as_ref(),
            "1 draw"
        );
        // Explicit zero keys are preferred for count 0, matching i18next.
        assert_eq!(
            t_with_locale(Locale::EnUs, "Home.Personal.DrawCount", &[("count", "0")]).as_ref(),
            "0 draws"
        );
        let en_one = interpolate(
            en.get("Home.Personal.DrawCount_one").expect("one"),
            &[("count", "1")],
        );
        assert_eq!(en_one.as_ref(), "1 draw");
    }

    #[test]
    fn switching_locale_changes_t() {
        let previous = current_locale();
        assert_eq!(set_locale(Locale::DeDe), previous);
        assert_eq!(current_locale(), Locale::DeDe);
        assert_eq!(t("Common.Save"), "Speichern");
        assert_eq!(t_with("Common.Save", &[]).as_ref(), "Speichern");
        assert_eq!(set_locale_code("fr-FR"), Some(Locale::FrFr));
        assert_eq!(current_locale(), Locale::FrFr);
        assert_eq!(set_locale_code("bad"), None);
        set_locale(previous);
    }

    #[test]
    fn parse_errors_are_reported_with_locale() {
        let error = Catalog::parse(Locale::DeDe, "{not json").expect_err("invalid JSON");
        assert_eq!(error.locale, Locale::DeDe);
        assert!(error.message.contains("invalid JSON"));
        let error = Catalog::parse(Locale::EnUs, r#"{"translation":[]}"#)
            .expect_err("missing translation object");
        assert!(error.message.contains("translation"));
        let error = Catalog::parse(Locale::EnUs, r#"{"translation":{"A":1}}"#)
            .expect_err("non-string value");
        assert!(error.message.contains("non-string"));
    }
}
