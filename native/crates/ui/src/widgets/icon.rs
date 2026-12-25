//! Icon asset hooks matching the v0.3.3 icon set: 145 Tabler outline icons and
//! 19 custom multi-tone ribbon icons (`RibbonIcons.tsx`). No SVG binaries are
//! invented here; the app ships/embeds the SVG files and this module maps
//! stable icon names to canonical public asset paths. GPUI rendering accepts
//! SVG asset paths or glyph fallbacks.

/// Public directory for Tabler-derived SVG icons (app-supplied assets).
pub const TABLER_ICON_DIR: &str = "icons/tabler";
/// Public directory for custom ribbon SVG icons (app-supplied assets).
pub const RIBBON_ICON_DIR: &str = "icons/ribbon";

/// Custom ribbon icons exported by v0.3.3 `RibbonIcons.tsx`.
pub const RIBBON_ICON_NAMES: [&str; 19] = [
    "FiSaveAero",
    "FiClipboard",
    "FiNewGame",
    "FiGameSetup",
    "FiUndoMove",
    "FiFlipBoard",
    "FiInfiniteAnalysis",
    "FiBlitzGame",
    "FiLongGame",
    "FiLevels",
    "FiHintBulb",
    "FiDatabase",
    "FiOpeningsBook",
    "FiOpenFolder",
    "FiCube3D",
    "FiEngineChip",
    "FiTrophy",
    "FiPlayCircle",
    "FiKibitzer",
];

/// Canonical asset path for a Tabler icon name (e.g. `IconChevronDown` ->
/// `icons/tabler/chevron-down.svg`).
pub fn tabler_asset_path(name: &str) -> String {
    let stripped = name.strip_prefix("Icon").unwrap_or(name);
    let mut out = String::with_capacity(stripped.len() + 8);
    out.push_str(TABLER_ICON_DIR);
    out.push('/');
    for (index, ch) in stripped.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if index > 0 {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out.push_str(".svg");
    out
}

/// Canonical asset path for a custom ribbon icon (`FiSaveAero` ->
/// `icons/ribbon/fi-save-aero.svg`).
pub fn ribbon_asset_path(name: &str) -> String {
    let stripped = name.strip_prefix("Fi").unwrap_or(name);
    let mut out = String::with_capacity(stripped.len() + 14);
    out.push_str(RIBBON_ICON_DIR);
    out.push('/');
    for (index, ch) in stripped.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if index > 0 {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out.push_str(".svg");
    out
}

pub fn is_ribbon_icon(name: &str) -> bool {
    RIBBON_ICON_NAMES.contains(&name)
}

/// Resolves any current-app icon name to its canonical asset path. Callers
/// that already know a path can load it directly through the icon provider.
pub fn icon_asset_path(name: &str) -> String {
    if is_ribbon_icon(name) || name.starts_with("Fi") {
        ribbon_asset_path(name)
    } else {
        tabler_asset_path(name)
    }
}

/// Icon sources a widget can paint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IconSource {
    /// SVG asset path relative to the app asset root (e.g. `icons/tabler/x.svg`).
    Asset(String),
    /// Text glyph fallback (e.g. `×`, `−`, arrow).
    Glyph(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconSpec {
    pub source: IconSource,
}

impl IconSpec {
    pub fn asset(path: impl Into<String>) -> Self {
        Self {
            source: IconSource::Asset(path.into()),
        }
    }

    pub fn glyph(glyph: impl Into<String>) -> Self {
        Self {
            source: IconSource::Glyph(glyph.into()),
        }
    }

    /// Resolves a current-app icon name (`IconX` or `FiSaveAero`) to an asset.
    pub fn named(name: &str) -> Self {
        Self::asset(icon_asset_path(name))
    }

    pub fn is_asset(&self) -> bool {
        matches!(self.source, IconSource::Asset(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabler_and_ribbon_paths_follow_current_names() {
        assert_eq!(tabler_asset_path("IconChevronDown"), "icons/tabler/chevron-down.svg");
        assert_eq!(tabler_asset_path("IconX"), "icons/tabler/x.svg");
        assert_eq!(tabler_asset_path("IconCPU"), "icons/tabler/c-p-u.svg");
        assert_eq!(tabler_asset_path("IconPlayerPlayFilled"), "icons/tabler/player-play-filled.svg");
        assert_eq!(ribbon_asset_path("FiSaveAero"), "icons/ribbon/fi-save-aero.svg");
        assert_eq!(ribbon_asset_path("FiCube3D"), "icons/ribbon/fi-cube3-d.svg");
        assert_eq!(ribbon_asset_path("FiOpeningsBook"), "icons/ribbon/fi-openings-book.svg");
        assert!(is_ribbon_icon("FiSaveAero"));
        assert!(!is_ribbon_icon("IconX"));
        assert_eq!(icon_asset_path("FiTrophy"), "icons/ribbon/fi-trophy.svg");
        assert_eq!(icon_asset_path("IconSearch"), "icons/tabler/search.svg");
    }

    #[test]
    fn all_ribbon_icons_are_listed() {
        assert_eq!(RIBBON_ICON_NAMES.len(), 19);
        for name in RIBBON_ICON_NAMES {
            let path = icon_asset_path(name);
            assert!(path.starts_with("icons/ribbon/"));
            assert!(path.ends_with(".svg"));
            assert!(is_ribbon_icon(name));
        }
        assert!(IconSpec::named("IconX").is_asset());
        assert!(!IconSpec::glyph("×").is_asset());
    }
}
