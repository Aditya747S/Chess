//! Typography contract for the Aero workbench.
//!
//! Every screen takes text sizes from [`TextRole`] / [`Typography`], never raw
//! numbers. The new 100% baseline equals the old CSS rendered with root
//! `font-size: 125%`: rem-derived baselines multiply by 1.25, fixed CSS px
//! baselines stay unchanged (see [`SizeBasis`]). The app font scale
//! `font-size-v3` (default 100, clamped 70..=150, v0.3.3 snap-to-5-within-1 on
//! commit) is a multiplier on top of that baseline. The OS/DPI scale factor
//! stays separate.

/// Persisted setting key (`localStorage`) in v3.
pub const FONT_SIZE_STORAGE_KEY: &str = "font-size-v3";
/// Previous keys stay untouched for rollback; migrate their values with
/// [`FontScale::migrate_legacy`].
pub const LEGACY_FONT_SIZE_V2_STORAGE_KEY: &str = "font-size-v2";
pub const LEGACY_FONT_SIZE_STORAGE_KEY: &str = "font-size";
pub const FONT_SCALE_MIN: u16 = 70;
pub const FONT_SCALE_MAX: u16 = 150;
pub const FONT_SCALE_DEFAULT: u16 = 100;
pub const FONT_SCALE_STEP: u16 = 5;
/// Exact v0.3.3 `snapToFive(value, threshold = 1)` threshold.
pub const FONT_SCALE_SNAP_THRESHOLD: f32 = 1.0;
/// Old root font-size multiplier: old 125% is the new 100% baseline.
pub const BASELINE_SCALE_FROM_LEGACY: f32 = 1.25;
/// CSS root font size in the old app at 100%: `1rem = 16px`.
pub const CSS_ROOT_REM_PX: f32 = 16.0;
/// New baseline root size at app scale 100% (old 125%): `1rem = 20px`.
pub const BASELINE_REM_PX: f32 = 20.0;

/// How a size was authored in the current CSS.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SizeBasis {
    /// Root-relative CSS `rem`; new 100% baseline is `rem * 20px` (old 125%).
    Rem(f32),
    /// Fixed CSS `px` value from the old app; unchanged at the new 100%
    /// baseline because fixed px did not respond to the old root font-size.
    Fixed(f32),
}

impl SizeBasis {
    /// Logical size at the new 100% baseline (old CSS at root 125%).
    pub fn baseline_px(self) -> f32 {
        match self {
            Self::Rem(rem) => rem * BASELINE_REM_PX,
            Self::Fixed(px) => px,
        }
    }

    /// Logical size at the new app font scale.
    ///
    /// Both variants scale with the new app setting (`N / 100`) so every text
    /// role changes together. `Fixed` only records that the new 100% baseline
    /// came from an old fixed CSS px rule (which the old WebView did not scale).
    pub fn scaled_px(self, scale: FontScale) -> f32 {
        self.baseline_px() * scale.factor()
    }

    pub fn physical_px(self, scale: FontScale, dpi: DpiScale) -> f32 {
        dpi.to_physical(self.scaled_px(scale))
    }

    pub const fn is_rem(self) -> bool {
        matches!(self, Self::Rem(_))
    }
}

/// Single semantic type scale. Baselines are the old CSS at root 125%:
/// rem-derived roles multiply old px by 1.25; fixed CSS px roles stay unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextRole {
    /// 0.625rem = 12.5px at new 100% (old 10px).
    Micro,
    /// 0.6875rem = 13.75px at new 100% (old 11px): workbench root, tooltips.
    Caption,
    /// 0.71875rem = 14.375px at new 100% (old 11.5px): subtitle/metadata.
    Fine,
    /// 0.73rem = 14.6px at new 100% (old 11.68px): dock tabs.
    Tab,
    /// 0.75rem = 15px at new 100% (old 12px): app title, labels.
    Label,
    /// 0.77rem = 15.4px at new 100% (old 12.32px): Aero buttons.
    Button,
    /// 0.78125rem = 15.625px at new 100% (old 12.5px): ribbon controls.
    Compact,
    /// 0.8rem = 16px at new 100% (old 12.8px): compact notation metadata.
    Notation,
    /// 0.8125rem = 16.25px at new 100% (old 13px): body/menus/popovers.
    Body,
    /// 13.5px fixed CSS px, unchanged at new 100%.
    DenseBody,
    /// 0.875rem = 17.5px at new 100% (old 14px): menu items/moves.
    BodyLarge,
    /// 0.88rem = 17.6px at new 100% (old 14.08px): modal titles.
    ModalTitle,
    /// 15px fixed CSS px, unchanged at new 100%.
    Subhead,
    /// 16px fixed CSS px, unchanged at new 100%.
    Title,
    /// 1.125rem = 22.5px at new 100% (old 18px): heading.
    Heading,
    /// 1.25rem = 25px at new 100% (old 20px): display.
    Display,
    /// 22px fixed CSS px, unchanged at new 100%.
    DisplayLarge,
}

impl TextRole {
    pub const ALL: [Self; 17] = [
        Self::Micro,
        Self::Caption,
        Self::Fine,
        Self::Tab,
        Self::Label,
        Self::Button,
        Self::Compact,
        Self::Notation,
        Self::Body,
        Self::DenseBody,
        Self::BodyLarge,
        Self::ModalTitle,
        Self::Subhead,
        Self::Title,
        Self::Heading,
        Self::Display,
        Self::DisplayLarge,
    ];

    pub const fn basis(self) -> SizeBasis {
        match self {
            Self::Micro => SizeBasis::Rem(0.625),
            Self::Caption => SizeBasis::Rem(0.6875),
            Self::Fine => SizeBasis::Rem(0.71875),
            Self::Tab => SizeBasis::Rem(0.73),
            Self::Label => SizeBasis::Rem(0.75),
            Self::Button => SizeBasis::Rem(0.77),
            Self::Compact => SizeBasis::Rem(0.78125),
            Self::Notation => SizeBasis::Rem(0.8),
            Self::Body => SizeBasis::Rem(0.8125),
            Self::DenseBody => SizeBasis::Fixed(13.5),
            Self::BodyLarge => SizeBasis::Rem(0.875),
            Self::ModalTitle => SizeBasis::Rem(0.88),
            Self::Subhead => SizeBasis::Fixed(15.0),
            Self::Title => SizeBasis::Fixed(16.0),
            Self::Heading => SizeBasis::Rem(1.125),
            Self::Display => SizeBasis::Rem(1.25),
            Self::DisplayLarge => SizeBasis::Fixed(22.0),
        }
    }

    pub fn baseline_px(self) -> f32 {
        self.basis().baseline_px()
    }

    pub fn px(self, scale: FontScale) -> f32 {
        self.basis().scaled_px(scale)
    }

    /// Line-height multiplier matching the current CSS/Mantine defaults.
    pub const fn line_height(self) -> f32 {
        match self {
            Self::Micro => 1.4,
            Self::Caption => 1.45,
            Self::Fine => 1.45,
            Self::Tab => 1.0,
            Self::Label => 1.25,
            Self::Button => 1.0,
            Self::Compact => 1.12,
            Self::Notation => 1.4,
            Self::Body => 1.55,
            Self::DenseBody => 1.42,
            Self::BodyLarge => 1.25,
            Self::ModalTitle => 1.25,
            Self::Subhead => 1.25,
            Self::Title => 1.25,
            Self::Heading => 1.2,
            Self::Display => 1.1,
            Self::DisplayLarge => 1.1,
        }
    }

    pub fn line_height_px(self, scale: FontScale) -> f32 {
        self.px(scale) * self.line_height()
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Micro => "micro",
            Self::Caption => "caption",
            Self::Fine => "fine",
            Self::Tab => "tab",
            Self::Label => "label",
            Self::Button => "button",
            Self::Compact => "compact",
            Self::Notation => "notation",
            Self::Body => "body",
            Self::DenseBody => "dense-body",
            Self::BodyLarge => "body-large",
            Self::ModalTitle => "modal-title",
            Self::Subhead => "subhead",
            Self::Title => "title",
            Self::Heading => "heading",
            Self::Display => "display",
            Self::DisplayLarge => "display-large",
        }
    }
}

/// Committed app font scale (`font-size-v3`), 70..=150 percent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FontScale(u16);

impl Default for FontScale {
    fn default() -> Self {
        Self(FONT_SCALE_DEFAULT)
    }
}

impl FontScale {
    pub fn new(percent: i32) -> Self {
        Self(percent.clamp(FONT_SCALE_MIN as i32, FONT_SCALE_MAX as i32) as u16)
    }

    pub fn from_f32(percent: f32) -> Self {
        if percent.is_finite() {
            Self::new(percent.round() as i32)
        } else {
            Self::default()
        }
    }

    /// Commit a slider draft using the v0.3.3 snap-to-5-within-1 rule.
    pub fn from_snap(percent: f32) -> Self {
        Self(snap_to_five(percent))
    }

    /// Migrates an old `font-size-v2` (or legacy `font-size`) value:
    /// old O -> clamp 70..=150, `round(O / 1.25)`, then clamp 70..=150.
    /// Examples: old 125 -> 100, old 100 -> 80, old 150 -> 120.
    pub fn migrate_legacy(old_percent: f32) -> Self {
        if !old_percent.is_finite() {
            return Self::default();
        }
        let old = old_percent.clamp(70.0, 150.0);
        let migrated = (old / BASELINE_SCALE_FROM_LEGACY).round();
        Self::new(migrated as i32)
    }

    pub const fn percent(self) -> u16 {
        self.0
    }

    pub fn factor(self) -> f32 {
        self.0 as f32 / 100.0
    }

    /// Parse a persisted `font-size-v3` value; invalid values are `None`.
    pub fn parse_stored(raw: &str) -> Option<Self> {
        let value = raw.trim().parse::<f32>().ok()?;
        if value.is_finite() {
            Some(Self::from_f32(value))
        } else {
            None
        }
    }

    /// Parse an old `font-size-v2` / `font-size` value and migrate it to v3.
    pub fn parse_legacy_stored(raw: &str) -> Option<Self> {
        let value = raw.trim().parse::<f32>().ok()?;
        if value.is_finite() {
            Some(Self::migrate_legacy(value))
        } else {
            None
        }
    }

    /// Resolve persisted values without deleting old keys: prefer a valid v3
    /// value, else migrate the legacy value, else default to 100%.
    pub fn resolve_persisted(v3_raw: Option<&str>, legacy_raw: Option<&str>) -> Self {
        v3_raw
            .and_then(Self::parse_stored)
            .or_else(|| legacy_raw.and_then(Self::parse_legacy_stored))
            .unwrap_or_default()
    }
}

/// Exact v0.3.3 `snapToFive(value, threshold = 1)` behavior, clamped 70..=150.
pub fn snap_to_five_exact(value: f32) -> f32 {
    let clamped = if value.is_finite() {
        value.clamp(FONT_SCALE_MIN as f32, FONT_SCALE_MAX as f32)
    } else {
        FONT_SCALE_DEFAULT as f32
    };
    let nearest = (clamped / FONT_SCALE_STEP as f32).round() * FONT_SCALE_STEP as f32;
    if (clamped - nearest).abs() <= FONT_SCALE_SNAP_THRESHOLD {
        nearest
    } else {
        clamped
    }
}

/// Integer form of [`snap_to_five_exact`]; slider steps are whole percents.
pub fn snap_to_five(value: f32) -> u16 {
    snap_to_five_exact(value)
        .round()
        .clamp(FONT_SCALE_MIN as f32, FONT_SCALE_MAX as f32) as u16
}

/// Label shown while dragging: preview is snapped/clamped but the committed
/// value (and app layout) do not change until [`FontSizeControl::commit`].
pub fn preview_percent(committed: FontScale, draft: Option<f32>) -> u16 {
    match draft {
        Some(value) => snap_to_five(value),
        None => committed.percent(),
    }
}

/// Commits a slider draft into a clamped, snapped setting.
pub fn commit_draft(draft: f32) -> FontScale {
    FontScale(snap_to_five(draft))
}

/// Slider preview/commit state matching `FontSizeSlider.tsx`: dragging only
/// changes the preview label; releasing commits and clears the draft.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontSizeControl {
    committed: FontScale,
    draft: Option<u16>,
}

impl FontSizeControl {
    pub fn new(committed: FontScale) -> Self {
        Self {
            committed,
            draft: None,
        }
    }

    pub const fn committed(&self) -> FontScale {
        self.committed
    }

    pub const fn draft(&self) -> Option<u16> {
        self.draft
    }

    pub const fn is_previewing(&self) -> bool {
        self.draft.is_some()
    }

    /// Update only the preview label; returns the label value.
    pub fn preview(&mut self, slider_value: f32) -> u16 {
        let value = snap_to_five(slider_value);
        self.draft = Some(value);
        value
    }

    /// Current label value: preview draft when present, otherwise committed.
    pub fn preview_percent(&self) -> u16 {
        self.draft.unwrap_or_else(|| self.committed.percent())
    }

    /// Commit the current draft (if any) and return the new committed scale.
    pub fn commit(&mut self) -> FontScale {
        if let Some(value) = self.draft.take() {
            self.committed = FontScale(value);
        }
        self.committed
    }

    pub fn commit_value(&mut self, slider_value: f32) -> FontScale {
        self.draft = Some(snap_to_five(slider_value));
        self.commit()
    }

    pub fn cancel(&mut self) {
        self.draft = None;
    }

    pub fn reset(&mut self) -> FontScale {
        self.draft = None;
        self.committed = FontScale::default();
        self.committed
    }
}

/// OS/DPI scale factor, independent from the app font scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DpiScale(f32);

impl Default for DpiScale {
    fn default() -> Self {
        Self(1.0)
    }
}

impl DpiScale {
    pub fn new(factor: f32) -> Self {
        if factor.is_finite() && factor > 0.0 {
            Self(factor)
        } else {
            Self(1.0)
        }
    }

    pub const fn factor(self) -> f32 {
        self.0
    }

    pub fn to_physical(self, logical_px: f32) -> f32 {
        logical_px * self.0
    }

    pub fn to_logical(self, physical_px: f32) -> f32 {
        physical_px / self.0
    }
}

/// Resolved typography values: app font scale plus independent DPI scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Typography {
    pub scale: FontScale,
    pub dpi: DpiScale,
}

impl Default for Typography {
    fn default() -> Self {
        Self {
            scale: FontScale::default(),
            dpi: DpiScale::default(),
        }
    }
}

impl Typography {
    pub fn new(scale: FontScale, dpi: DpiScale) -> Self {
        Self { scale, dpi }
    }

    pub fn with_scale(self, scale: FontScale) -> Self {
        Self { scale, ..self }
    }

    pub fn with_dpi(self, dpi: DpiScale) -> Self {
        Self { dpi, ..self }
    }

    /// Logical px for a role (what GPUI lays out with).
    pub fn px(&self, role: TextRole) -> f32 {
        role.px(self.scale)
    }

    /// Physical px after applying DPI (for raster/export calculations only).
    pub fn physical_px(&self, role: TextRole) -> f32 {
        self.dpi.to_physical(self.px(role))
    }

    /// Convert a rem-derived CSS size. 1rem is 16 logical px at 100%.
    pub fn rem_px(&self, rem: f32) -> f32 {
        rem * BASELINE_REM_PX * self.scale.factor()
    }

    /// Convert a CSS fixed-pixel size for text. It still scales with the app
    /// font setting so the whole type scale changes together.
    pub fn fixed_px(&self, px: f32) -> f32 {
        px * self.scale.factor()
    }
}

/// One raw size finding from [`audit_raw_font_sizes`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawFontSizeUsage {
    pub line: usize,
    pub column: usize,
    pub snippet: String,
}

/// Lightweight source lint for raw font sizes in native screens/CSS.
///
/// Screens should call [`TextRole`] / [`Typography`] helpers instead. Lines
/// carrying `// typography-ok` are skipped for deliberate exceptions.
pub fn audit_raw_font_sizes(source: &str) -> Vec<RawFontSizeUsage> {
    const NEEDLES: [&str; 5] = [
        "text_size(",
        "font_size(",
        "font_size:",
        "font-size:",
        "fontSize:",
    ];
    let mut findings = Vec::new();
    for (line_index, line) in source.lines().enumerate() {
        if line.contains("typography-ok") {
            continue;
        }
        for needle in NEEDLES {
            let mut offset = 0;
            while let Some(found) = line[offset..].find(needle) {
                let column = offset + found;
                let after = &line[column + needle.len()..];
                let scope_end = after
                    .find(|ch: char| matches!(ch, ')' | ';' | ',' | '}'))
                    .unwrap_or(after.len());
                if after[..scope_end].chars().any(|ch| ch.is_ascii_digit()) {
                    findings.push(RawFontSizeUsage {
                        line: line_index + 1,
                        column: column + 1,
                        snippet: line.trim().to_owned(),
                    });
                }
                offset = column + needle.len();
            }
        }
    }
    findings.sort_by_key(|finding| (finding.line, finding.column));
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-4,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn storage_contract_migration_and_clamp_snap() {
        assert_eq!(FONT_SIZE_STORAGE_KEY, "font-size-v3");
        assert_eq!(LEGACY_FONT_SIZE_V2_STORAGE_KEY, "font-size-v2");
        assert_eq!(LEGACY_FONT_SIZE_STORAGE_KEY, "font-size");
        assert_eq!(BASELINE_SCALE_FROM_LEGACY, 1.25);
        assert_eq!(CSS_ROOT_REM_PX * BASELINE_SCALE_FROM_LEGACY, BASELINE_REM_PX);
        assert_eq!(FontScale::default().percent(), 100);
        assert_eq!(FontScale::new(0).percent(), 70);
        assert_eq!(FontScale::new(69).percent(), 70);
        assert_eq!(FontScale::new(151).percent(), 150);
        assert_eq!(FontScale::new(999).percent(), 150);
        assert_eq!(FontScale::from_f32(f32::NAN).percent(), 100);

        // New v3 key parses directly.
        assert_eq!(FontScale::parse_stored("110").map(FontScale::percent), Some(110));
        assert_eq!(FontScale::parse_stored(" 90 ").map(FontScale::percent), Some(90));
        assert_eq!(FontScale::parse_stored("nope"), None);

        // Old v2/legacy key migration: old 125 -> 100, old 100 -> 80, old 150 -> 120.
        assert_eq!(FontScale::migrate_legacy(125.0).percent(), 100);
        assert_eq!(FontScale::migrate_legacy(100.0).percent(), 80);
        assert_eq!(FontScale::migrate_legacy(150.0).percent(), 120);
        assert_eq!(FontScale::migrate_legacy(70.0).percent(), 70);
        assert_eq!(FontScale::migrate_legacy(87.5).percent(), 70);
        assert_eq!(FontScale::migrate_legacy(130.0).percent(), 104);
        assert_eq!(FontScale::parse_legacy_stored("125").map(FontScale::percent), Some(100));
        assert_eq!(FontScale::parse_legacy_stored("100").map(FontScale::percent), Some(80));
        assert_eq!(FontScale::parse_legacy_stored("150").map(FontScale::percent), Some(120));
        assert_eq!(FontScale::parse_legacy_stored("nope"), None);
        assert_eq!(FontScale::resolve_persisted(Some("110"), Some("125")).percent(), 110);
        assert_eq!(FontScale::resolve_persisted(None, Some("125")).percent(), 100);
        assert_eq!(FontScale::resolve_persisted(None, Some("100")).percent(), 80);
        assert_eq!(FontScale::resolve_persisted(Some("bad"), Some("150")).percent(), 120);
        assert_eq!(FontScale::resolve_persisted(None, None).percent(), 100);

        assert_eq!(snap_to_five(60.0), 70);
        // v0.3.3 only snaps when within 1 of a multiple of 5.
        assert_eq!(snap_to_five(70.0), 70);
        assert_eq!(snap_to_five(71.0), 70);
        assert_eq!(snap_to_five(72.0), 72);
        assert_eq!(snap_to_five(73.0), 73);
        assert_eq!(snap_to_five(74.0), 75);
        assert_eq!(snap_to_five(76.0), 75);
        assert_eq!(snap_to_five(77.0), 77);
        assert_eq!(snap_to_five(78.0), 80);
        assert_eq!(snap_to_five(100.0), 100);
        assert_eq!(snap_to_five(122.0), 122);
        assert_eq!(snap_to_five(123.0), 123);
        assert_eq!(snap_to_five(124.0), 125);
        assert_eq!(snap_to_five(148.0), 148);
        assert_eq!(snap_to_five(149.0), 150);
        assert_eq!(snap_to_five(175.0), 150);
        assert_eq!(snap_to_five(f32::NAN), 100);
        assert_eq!(FontScale::from_snap(77.0).percent(), 77);
        assert_eq!(FontScale::from_snap(74.0).percent(), 75);
    }

    #[test]
    fn preview_does_not_resize_and_commit_updates() {
        let mut control = FontSizeControl::new(FontScale::default());
        assert_eq!(control.preview_percent(), 100);
        assert!(!control.is_previewing());

        assert_eq!(control.preview(123.0), 123);
        assert_eq!(control.draft(), Some(123));
        assert_eq!(control.committed().percent(), 100);
        assert_eq!(control.preview_percent(), 123);
        assert_eq!(preview_percent(control.committed(), Some(123.0)), 123);
        assert_eq!(preview_percent(control.committed(), None), 100);

        assert_eq!(control.commit().percent(), 123);
        assert!(!control.is_previewing());
        assert_eq!(control.draft(), None);

        assert_eq!(control.preview(65.0), 70);
        control.cancel();
        assert_eq!(control.committed().percent(), 123);

        assert_eq!(commit_draft(123.0).percent(), 123);
        assert_eq!(commit_draft(74.0).percent(), 75);
        assert_eq!(control.commit_value(80.0).percent(), 80);
        assert_eq!(control.reset().percent(), 100);
        assert_eq!(control.committed().percent(), 100);
    }

    #[test]
    fn baseline_tokens_match_old_css_at_125() {
        // Old rem values at 100% * 1.25; fixed CSS px baselines unchanged.
        approx(TextRole::Micro.baseline_px(), 0.625 * 16.0 * 1.25);
        approx(TextRole::Caption.baseline_px(), 0.6875 * 16.0 * 1.25);
        approx(TextRole::Fine.baseline_px(), 0.71875 * 16.0 * 1.25);
        approx(TextRole::Tab.baseline_px(), 0.73 * 16.0 * 1.25);
        approx(TextRole::Label.baseline_px(), 0.75 * 16.0 * 1.25);
        approx(TextRole::Button.baseline_px(), 0.77 * 16.0 * 1.25);
        approx(TextRole::Compact.baseline_px(), 0.78125 * 16.0 * 1.25);
        approx(TextRole::Notation.baseline_px(), 0.8 * 16.0 * 1.25);
        approx(TextRole::Body.baseline_px(), 16.25);
        approx(TextRole::DenseBody.baseline_px(), 13.5);
        approx(TextRole::BodyLarge.baseline_px(), 0.875 * 16.0 * 1.25);
        approx(TextRole::ModalTitle.baseline_px(), 0.88 * 16.0 * 1.25);
        approx(TextRole::Subhead.baseline_px(), 15.0);
        approx(TextRole::Title.baseline_px(), 16.0);
        approx(TextRole::Heading.baseline_px(), 1.125 * 16.0 * 1.25);
        approx(TextRole::Display.baseline_px(), 1.25 * 16.0 * 1.25);
        approx(TextRole::DisplayLarge.baseline_px(), 22.0);

        assert_eq!(TextRole::DenseBody.basis(), SizeBasis::Fixed(13.5));
        assert_eq!(TextRole::Body.basis(), SizeBasis::Rem(0.8125));
        approx(SizeBasis::Rem(1.0).baseline_px(), 20.0);
        approx(SizeBasis::Fixed(13.5).baseline_px(), 13.5);
        assert!(SizeBasis::Rem(0.75).is_rem());
        assert!(!SizeBasis::Fixed(12.0).is_rem());

        assert_eq!(TextRole::Tab.line_height(), 1.0);
        assert_eq!(TextRole::Button.line_height(), 1.0);
        assert_eq!(TextRole::BodyLarge.line_height(), 1.25);
        approx(TextRole::Body.line_height_px(FontScale::default()), 16.25 * 1.55);
        approx(
            TextRole::DenseBody.line_height_px(FontScale::default()),
            13.5 * 1.42,
        );
    }

    #[test]
    fn every_role_scales_uniformly_and_dpi_is_independent() {
        let base = Typography::default();
        let high = base.with_scale(FontScale::new(150));
        let low = base.with_scale(FontScale::new(70));
        for role in TextRole::ALL {
            let baseline = role.baseline_px();
            approx(base.px(role), baseline);
            approx(high.px(role), baseline * 1.5);
            approx(low.px(role), baseline * 0.7);
            // Same factor across every role, rem-derived and fixed alike.
            approx(high.px(role) / base.px(role), 1.5);
        }

        let hd = base.with_dpi(DpiScale::new(2.0));
        for role in TextRole::ALL {
            approx(hd.px(role), base.px(role));
            approx(hd.physical_px(role), base.px(role) * 2.0);
        }
        assert_eq!(DpiScale::new(0.0).factor(), 1.0);
        assert_eq!(DpiScale::new(f32::NAN).factor(), 1.0);
        assert_eq!(DpiScale::new(1.5).factor(), 1.5);
        approx(DpiScale::new(1.5).to_logical(15.0), 10.0);
    }

    #[test]
    fn rem_and_fixed_helpers_scale_together() {
        let base = Typography::default();
        approx(base.rem_px(0.875), 17.5);
        approx(base.fixed_px(13.5), 13.5);
        let scaled = base.with_scale(FontScale::new(150));
        approx(scaled.rem_px(1.0), 30.0);
        approx(scaled.fixed_px(13.5), 20.25);
        approx(SizeBasis::Rem(0.75).scaled_px(FontScale::new(150)), 22.5);
        approx(
            SizeBasis::Fixed(14.0).physical_px(FontScale::new(150), DpiScale::new(2.0)),
            42.0,
        );
    }

    #[test]
    fn raw_font_size_audit_flags_literals_only() {
        let clean = "div().text_size(px(TextRole::Body.px(scale))).font_size(px(named_size))";
        assert!(audit_raw_font_sizes(clean).is_empty());

        let dirty = "div().text_size(px(13.));\nlet css = \"font-size: 12px\";\n// typography-ok font-size: 9px";
        let findings = audit_raw_font_sizes(dirty);
        assert_eq!(findings.len(), 2);
        assert_eq!(findings[0].line, 1);
        assert_eq!(findings[1].line, 2);
    }
}
