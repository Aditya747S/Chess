//! Aero/workbench design tokens ported from the current app.
//!
//! Sources of truth: `src/styles/theme.ts`, `src/styles/aero.css`,
//! `src/styles/global.css`, `src/components/settings/themePresets.ts`,
//! `src/components/workbench/ColorPickers.tsx` and the v0.3.3 component CSS
//! (`ExplainMovesModal.module.css`, `GameReport.module.css`, Competition/Elo
//! windows). This module is pure Rust and does not depend on GPUI.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

pub const SANS_STACK: &str = "\"Noto Sans\", \"Liberation Sans\", \"DejaVu Sans\", sans-serif";
pub const MONO_STACK: &str =
    "\"Liberation Mono\", \"DejaVu Sans Mono\", \"Noto Sans Mono\", ui-monospace, monospace";
pub const SERIF_STACK: &str = "\"Noto Serif\", \"Liberation Serif\", \"DejaVu Serif\", serif";
pub const SANS_FAMILIES: [&str; 4] = ["Noto Sans", "Liberation Sans", "DejaVu Sans", "sans-serif"];
pub const MONO_FAMILIES: [&str; 5] = [
    "Liberation Mono",
    "DejaVu Sans Mono",
    "Noto Sans Mono",
    "ui-monospace",
    "monospace",
];
pub const SERIF_FAMILIES: [&str; 4] = ["Noto Serif", "Liberation Serif", "DejaVu Serif", "serif"];

/// Red accent used by v0.3.3 ribbon icons (CompetitionRibbon).
pub const RIBBON_RED_ACCENT: Color = Color::hex(0xb52828);
/// Result green used by Elo game views.
pub const ELO_WIN_GREEN: Color = Color::hex(0x2f9e44);

/// Straight-alpha sRGB colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: f32,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// Opaque color from `0xRRGGBB`.
    pub const fn hex(value: u32) -> Self {
        Self {
            r: ((value >> 16) & 0xff) as u8,
            g: ((value >> 8) & 0xff) as u8,
            b: (value & 0xff) as u8,
            a: 1.0,
        }
    }

    /// Parses the current app's `#RRGGBB` format (case-insensitive).
    pub fn parse_hex(input: &str) -> Result<Self, ThemeError> {
        let raw = input
            .strip_prefix('#')
            .ok_or_else(|| ThemeError::InvalidColor(input.to_owned()))?;
        if raw.len() != 6 || !raw.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(ThemeError::InvalidColor(input.to_owned()));
        }
        let value =
            u32::from_str_radix(raw, 16).map_err(|_| ThemeError::InvalidColor(input.to_owned()))?;
        Ok(Self::hex(value))
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    pub const fn to_rgb_u32(self) -> u32 {
        ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
    }

    pub fn to_rgba_u32(self) -> u32 {
        let alpha = (self.a.clamp(0.0, 1.0) * 255.0).round() as u32;
        (self.to_rgb_u32() << 8) | (alpha & 0xff)
    }

    pub fn with_alpha(self, alpha: f32) -> Self {
        Self {
            a: alpha.clamp(0.0, 1.0),
            ..self
        }
    }

    /// Linear RGB mix matching `mixedHex()` in ColorPickers.tsx: `weight` is the
    /// weight of `other` (0..=1), result is opaque.
    pub fn mix(self, other: Self, weight_other: f32) -> Self {
        let weight = weight_other.clamp(0.0, 1.0);
        let channel = |a: u8, b: u8| -> u8 {
            let a = a as f32;
            let b = b as f32;
            (a * (1.0 - weight) + b * weight)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        Self::rgb(
            channel(self.r, other.r),
            channel(self.g, other.g),
            channel(self.b, other.b),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThemeError {
    InvalidColor(String),
    InvalidPreset(String),
}

impl fmt::Display for ThemeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidColor(value) => write!(f, "invalid hex color {value:?}; expected #RRGGBB"),
            Self::InvalidPreset(message) => write!(f, "invalid theme preset: {message}"),
        }
    }
}

impl std::error::Error for ThemeError {}

/// Resolved schema (what is painted).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorScheme {
    #[default]
    Light,
    Dark,
}

impl ColorScheme {
    pub const fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }

    pub const fn is_light(self) -> bool {
        matches!(self, Self::Light)
    }
}

/// Persisted preset/theme scheme, matching `ThemePresetScheme`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeScheme {
    Auto,
    #[default]
    Light,
    Dark,
}

impl ThemeScheme {
    pub const fn resolve(self, os: ColorScheme) -> ColorScheme {
        match self {
            Self::Auto => os,
            Self::Light => ColorScheme::Light,
            Self::Dark => ColorScheme::Dark,
        }
    }
}

/// Tokens from `workbenchTokens` in `src/styles/theme.ts`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkbenchTokens {
    pub font: &'static str,
    pub chrome_light: Color,
    pub chrome_mid: Color,
    pub chrome_border: Color,
    pub dock_header_top: Color,
    pub dock_header_mid: Color,
    pub dock_header_bottom: Color,
    pub dock_header_active: Color,
    pub board_canvas_start: Color,
    pub board_canvas_mid: Color,
    pub board_canvas_end: Color,
    pub board_frame: Color,
    pub panel_bg: Color,
    pub score_sheet_bg: Color,
    pub active_move_bg: Color,
    pub active_move_fg: Color,
    pub clock_bg: Color,
    pub clock_fg: Color,
    pub ink: Color,
    pub ink_soft: Color,
    pub accent: Color,
    pub warn: Color,
    pub danger: Color,
    pub success: Color,
}

impl WorkbenchTokens {
    pub const DEFAULT: Self = Self {
        font: SANS_STACK,
        chrome_light: Color::hex(0xe6f0fc),
        chrome_mid: Color::hex(0xc9dff6),
        chrome_border: Color::hex(0x6f92b7),
        dock_header_top: Color::hex(0xdceafb),
        dock_header_mid: Color::hex(0xbad4f0),
        dock_header_bottom: Color::hex(0xa3c2e6),
        dock_header_active: Color::hex(0xf2bb42),
        board_canvas_start: Color::hex(0x617696),
        board_canvas_mid: Color::hex(0x475a78),
        board_canvas_end: Color::hex(0x32435e),
        board_frame: Color::hex(0x2f3845),
        panel_bg: Color::hex(0xf5f8fc),
        score_sheet_bg: Color::hex(0xffffff),
        active_move_bg: Color::hex(0x12171e),
        active_move_fg: Color::hex(0xffffff),
        clock_bg: Color::hex(0x07090d),
        clock_fg: Color::hex(0xf4f7fb),
        ink: Color::hex(0x142c48),
        ink_soft: Color::hex(0x4e6b89),
        accent: Color::hex(0x1f7fd4),
        warn: Color::hex(0xd98218),
        danger: Color::hex(0xc93636),
        success: Color::hex(0x2e8b43),
    };
}

impl Default for WorkbenchTokens {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Radii {
    pub xs: f32,
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
}

impl Default for Radii {
    fn default() -> Self {
        Self {
            xs: 3.0,
            sm: 4.0,
            md: 6.0,
            lg: 8.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Color,
}

impl Shadow {
    pub const fn new(x: f32, y: f32, blur: f32, spread: f32, color: Color) -> Self {
        Self {
            x,
            y,
            blur,
            spread,
            color,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowStack {
    pub first: Shadow,
    pub second: Option<Shadow>,
}

impl ShadowStack {
    pub const fn single(shadow: Shadow) -> Self {
        Self {
            first: shadow,
            second: None,
        }
    }

    pub const fn double(first: Shadow, second: Shadow) -> Self {
        Self {
            first,
            second: Some(second),
        }
    }
}

/// One status colour with its soft background and border (ExplainMoves v0.3.3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QualityColor {
    pub fg: Color,
    pub soft: Color,
    pub border: Color,
}

impl QualityColor {
    const fn new(fg: u32, r: u8, g: u8, b: u8, soft_alpha: f32, border_alpha: f32) -> Self {
        Self {
            fg: Color::hex(fg),
            soft: Color::rgba(r, g, b, soft_alpha),
            border: Color::rgba(r, g, b, border_alpha),
        }
    }
}

/// ExplainMoves and quality palette (light/dark differ).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExplainTokens {
    pub best: QualityColor,
    pub sacrifice: QualityColor,
    pub good: QualityColor,
    pub inaccuracy: QualityColor,
    pub mistake: QualityColor,
    pub blunder: QualityColor,
    pub turn_swatch_white: Color,
    pub turn_swatch_white_border: Color,
    pub turn_swatch_black: Color,
    pub turn_swatch_black_border: Color,
}

impl ExplainTokens {
    fn light() -> Self {
        Self {
            best: QualityColor::new(0x1d7a46, 29, 122, 70, 0.10, 0.38),
            sacrifice: QualityColor::new(0x0f766e, 15, 118, 110, 0.10, 0.38),
            good: QualityColor::new(0x2563a8, 37, 99, 168, 0.10, 0.38),
            inaccuracy: QualityColor::new(0xa16207, 161, 98, 7, 0.10, 0.38),
            mistake: QualityColor::new(0xc2410c, 194, 65, 12, 0.10, 0.38),
            blunder: QualityColor::new(0xc53030, 197, 48, 48, 0.10, 0.38),
            turn_swatch_white: Color::hex(0xf8fafc),
            turn_swatch_white_border: Color::hex(0x94a3b8),
            turn_swatch_black: Color::hex(0x1e293b),
            turn_swatch_black_border: Color::hex(0x475569),
        }
    }

    fn dark() -> Self {
        Self {
            best: QualityColor::new(0x4ac27d, 74, 194, 125, 0.14, 0.42),
            sacrifice: QualityColor::new(0x3cc4b8, 60, 196, 184, 0.14, 0.42),
            good: QualityColor::new(0x6aa9f0, 106, 169, 240, 0.14, 0.42),
            inaccuracy: QualityColor::new(0xe3b341, 227, 179, 65, 0.14, 0.42),
            mistake: QualityColor::new(0xeb8a44, 235, 138, 68, 0.14, 0.42),
            blunder: QualityColor::new(0xf06e6e, 240, 110, 110, 0.14, 0.42),
            turn_swatch_white: Color::hex(0xf1f5f9),
            turn_swatch_white_border: Color::hex(0xcbd5e1),
            turn_swatch_black: Color::hex(0x0b0b0b),
            turn_swatch_black_border: Color::hex(0x6b7280),
        }
    }
}

/// Board defaults and swatches (separate from app chrome).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoardTokens {
    pub default_image_2d: &'static str,
    pub default_image_3d: &'static str,
    pub default_piece_set_2d: &'static str,
    pub default_piece_set_3d: &'static str,
    /// Default aero-blue.svg square gradients.
    pub aero_light_start: Color,
    pub aero_light_end: Color,
    pub aero_dark_start: Color,
    pub aero_dark_end: Color,
    /// Default custom square colours in ColorPickers.tsx.
    pub custom_light_square: Color,
    pub custom_dark_square: Color,
    /// Default coordinate colours from chessgroundColorsOverride.css.
    pub coordinate_light: Color,
    pub coordinate_dark: Color,
}

impl Default for BoardTokens {
    fn default() -> Self {
        Self {
            default_image_2d: "aero-blue.svg",
            default_image_3d: "Classic-Blue.png",
            default_piece_set_2d: "merida",
            default_piece_set_3d: "Staunton",
            aero_light_start: Color::hex(0xf3f4f6),
            aero_light_end: Color::hex(0xe1e3e6),
            aero_dark_start: Color::hex(0x748ab5),
            aero_dark_end: Color::hex(0x6178a6),
            custom_light_square: Color::hex(0xf0d9b5),
            custom_dark_square: Color::hex(0x748ab5),
            coordinate_light: Color::rgba(255, 255, 255, 0.8),
            coordinate_dark: Color::rgba(72, 72, 72, 0.8),
        }
    }
}

/// Semantic `--ui-*`, Mantine and workbench tokens for one resolved scheme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThemeTokens {
    pub scheme: ColorScheme,
    pub workbench: WorkbenchTokens,
    pub radii: Radii,
    pub board: BoardTokens,
    pub explain: ExplainTokens,

    pub canvas: Color,
    pub chrome: Color,
    pub surface: Color,
    pub surface_subtle: Color,
    pub input: Color,
    pub border: Color,
    pub border_subtle: Color,

    pub ink: Color,
    pub ink_muted: Color,
    pub ink_subtle: Color,

    pub accent: Color,
    pub accent_hover: Color,
    pub accent_ink: Color,
    pub accent_soft: Color,
    pub accent_border: Color,
    pub focus_ring: Color,

    pub hover: Color,
    pub active: Color,
    pub danger: Color,
    pub danger_soft: Color,
    pub success: Color,
    pub warning: Color,

    pub scrollbar: Color,
    pub scrollbar_hover: Color,
    pub shadow_popover: ShadowStack,
    pub shadow_modal: ShadowStack,
    pub shadow_board: ShadowStack,
    pub board_frame: Color,
    pub board_backdrop: Option<Color>,

    // Mantine semantic equivalents.
    pub body: Color,
    pub text: Color,
    pub dimmed: Color,
    pub placeholder: Color,
    pub default: Color,
    pub default_hover: Color,
    pub default_color: Color,
    pub default_border: Color,
    pub disabled: Color,
    pub disabled_color: Color,
    pub disabled_border: Color,
    pub error: Color,
    pub anchor: Color,

    // Widget chrome tokens ported from aero.css (active modal/tooltip/chips).
    pub overlay: Color,
    pub on_accent: Color,
    pub tooltip_bg: Color,
    pub tooltip_fg: Color,
    pub tooltip_border: Color,
}

impl ThemeTokens {
    pub fn light() -> Self {
        let workbench = WorkbenchTokens::DEFAULT;
        Self {
            scheme: ColorScheme::Light,
            workbench,
            radii: Radii::default(),
            board: BoardTokens::default(),
            explain: ExplainTokens::light(),

            canvas: Color::hex(0xdce8f5),
            chrome: Color::hex(0xeff3f8),
            surface: Color::hex(0xffffff),
            surface_subtle: Color::hex(0xf5f8fb),
            input: Color::hex(0xffffff),
            border: Color::hex(0xd0d8e3),
            border_subtle: Color::hex(0xe1e7ef),

            ink: Color::hex(0x1e293b),
            ink_muted: Color::hex(0x4e5d70),
            ink_subtle: Color::hex(0x667589),

            accent: Color::hex(0x2563a8),
            accent_hover: Color::hex(0x1f5490),
            accent_ink: Color::hex(0x1a497f),
            accent_soft: Color::hex(0xe7f0fa),
            accent_border: Color::hex(0xb2cbe8),
            focus_ring: Color::rgba(37, 99, 168, 0.22),

            hover: Color::rgba(15, 23, 42, 0.055),
            active: Color::rgba(15, 23, 42, 0.1),
            danger: Color::hex(0xc53030),
            danger_soft: Color::rgba(197, 48, 48, 0.12),
            success: workbench.success,
            warning: workbench.warn,

            scrollbar: Color::rgba(30, 41, 59, 0.26),
            scrollbar_hover: Color::rgba(30, 41, 59, 0.44),
            shadow_popover: ShadowStack::double(
                Shadow::new(0.0, 8.0, 24.0, 0.0, Color::rgba(15, 23, 42, 0.12)),
                Shadow::new(0.0, 2.0, 6.0, 0.0, Color::rgba(15, 23, 42, 0.06)),
            ),
            shadow_modal: ShadowStack::single(Shadow::new(
                0.0,
                16.0,
                40.0,
                0.0,
                Color::rgba(15, 23, 42, 0.18),
            )),
            shadow_board: ShadowStack::single(Shadow::new(
                0.0,
                3.0,
                12.0,
                0.0,
                Color::rgba(15, 23, 42, 0.14),
            )),
            board_frame: Color::hex(0x526780),
            board_backdrop: None,

            body: Color::hex(0xf5f8fb),
            text: Color::hex(0x1e293b),
            dimmed: Color::hex(0x4e5d70),
            placeholder: Color::hex(0x667589),
            default: Color::hex(0xeff3f8),
            default_hover: Color::hex(0xe5ebf3),
            default_color: Color::hex(0x1e293b),
            default_border: Color::hex(0xd0d8e3),
            disabled: Color::hex(0xeef2f7),
            disabled_color: Color::hex(0x8290a2),
            disabled_border: Color::hex(0xe1e7ef),
            error: Color::hex(0xc53030),
            anchor: Color::hex(0x1a497f),
            overlay: Color::rgba(0, 0, 0, 0.56),
            on_accent: Color::rgb(255, 255, 255),
            tooltip_bg: Color::hex(0x1e293b),
            tooltip_fg: Color::hex(0xf8fafc),
            tooltip_border: Color::hex(0xd0d8e3),
        }
    }

    pub fn dark() -> Self {
        let workbench = WorkbenchTokens::DEFAULT;
        Self {
            scheme: ColorScheme::Dark,
            workbench,
            radii: Radii::default(),
            board: BoardTokens::default(),
            explain: ExplainTokens::dark(),

            canvas: Color::hex(0x0a0a0a),
            chrome: Color::hex(0x111111),
            surface: Color::hex(0x161616),
            surface_subtle: Color::hex(0x121212),
            input: Color::hex(0x0d0d0d),
            border: Color::hex(0x2a2a2a),
            border_subtle: Color::hex(0x222222),

            ink: Color::hex(0xededed),
            ink_muted: Color::hex(0xa3a3a3),
            ink_subtle: Color::hex(0x9a9a9a),

            accent: Color::hex(0x4c93e6),
            accent_hover: Color::hex(0x62a3ee),
            accent_ink: Color::hex(0x8cc1fb),
            accent_soft: Color::rgba(76, 147, 230, 0.16),
            accent_border: Color::rgba(76, 147, 230, 0.42),
            focus_ring: Color::rgba(76, 147, 230, 0.28),

            hover: Color::rgba(255, 255, 255, 0.07),
            active: Color::rgba(255, 255, 255, 0.12),
            danger: Color::hex(0xe05252),
            danger_soft: Color::rgba(224, 82, 82, 0.2),
            success: workbench.success,
            warning: workbench.warn,

            scrollbar: Color::rgba(255, 255, 255, 0.18),
            scrollbar_hover: Color::rgba(255, 255, 255, 0.34),
            shadow_popover: ShadowStack::double(
                Shadow::new(0.0, 10.0, 28.0, 0.0, Color::rgba(0, 0, 0, 0.65)),
                Shadow::new(0.0, 2.0, 6.0, 0.0, Color::rgba(0, 0, 0, 0.4)),
            ),
            shadow_modal: ShadowStack::single(Shadow::new(
                0.0,
                18.0,
                44.0,
                0.0,
                Color::rgba(0, 0, 0, 0.72),
            )),
            shadow_board: ShadowStack::single(Shadow::new(
                0.0,
                4.0,
                18.0,
                0.0,
                Color::rgba(0, 0, 0, 0.6),
            )),
            board_frame: Color::hex(0x333333),
            board_backdrop: None,

            body: Color::hex(0x121212),
            text: Color::hex(0xededed),
            dimmed: Color::hex(0xa3a3a3),
            placeholder: Color::hex(0x9a9a9a),
            default: Color::hex(0x202020),
            default_hover: Color::hex(0x2b2b2b),
            default_color: Color::hex(0xededed),
            default_border: Color::hex(0x323232),
            disabled: Color::hex(0x191919),
            disabled_color: Color::hex(0x626262),
            disabled_border: Color::hex(0x222222),
            error: Color::hex(0xf06e6e),
            anchor: Color::hex(0x8cc1fb),
            overlay: Color::rgba(0, 0, 0, 0.56),
            on_accent: Color::rgb(255, 255, 255),
            tooltip_bg: Color::hex(0x242424),
            tooltip_fg: Color::hex(0xf8fafc),
            tooltip_border: Color::hex(0x383838),
        }
    }

    pub fn for_scheme(scheme: ColorScheme) -> Self {
        match scheme {
            ColorScheme::Light => Self::light(),
            ColorScheme::Dark => Self::dark(),
        }
    }

    pub fn for_theme_scheme(scheme: ThemeScheme, os: ColorScheme) -> Self {
        Self::for_scheme(scheme.resolve(os))
    }

    /// Applies the accent override derived by `AccentColorSync` in ColorPickers.tsx.
    pub fn with_accent(mut self, accent: Option<Color>) -> Self {
        let Some(accent) = accent else {
            return self;
        };
        let white = Color::rgb(255, 255, 255);
        let black = Color::rgb(0, 0, 0);
        if self.scheme.is_dark() {
            let bright = accent.mix(white, 0.18);
            self.accent = bright;
            self.accent_hover = bright.mix(white, 0.16);
            self.accent_ink = accent.mix(white, 0.5);
            self.accent_soft = Color::rgba(bright.r, bright.g, bright.b, 0.18);
            self.accent_border = Color::rgba(bright.r, bright.g, bright.b, 0.44);
            self.focus_ring = Color::rgba(bright.r, bright.g, bright.b, 0.3);
        } else {
            self.accent = accent;
            self.accent_hover = accent.mix(black, 0.16);
            self.accent_ink = accent.mix(black, 0.24);
            self.accent_soft = accent.mix(white, 0.88);
            self.accent_border = accent.mix(white, 0.58);
            self.focus_ring = Color::rgba(accent.r, accent.g, accent.b, 0.24);
        }
        self.anchor = self.accent_ink;
        self
    }

    /// Applies the custom surface tint derived by `AccentColorSync`.
    pub fn with_surface(mut self, surface: Option<Color>) -> Self {
        let Some(surface) = surface else {
            return self;
        };
        let white = Color::rgb(255, 255, 255);
        let black = Color::rgb(0, 0, 0);
        let to_white = |weight: f32| surface.mix(white, weight);
        let to_black = |weight: f32| surface.mix(black, weight);
        if self.scheme.is_dark() {
            let ink = to_white(0.9);
            self.canvas = to_black(0.86);
            self.chrome = to_black(0.8);
            self.surface = to_black(0.72);
            self.surface_subtle = to_black(0.78);
            self.input = to_black(0.88);
            self.border = to_white(0.16);
            self.border_subtle = to_white(0.09);
            self.ink = ink;
            self.ink_muted = to_white(0.62);
            self.ink_subtle = to_white(0.5);
            self.hover = Color::rgba(255, 255, 255, 0.07);
            self.active = Color::rgba(255, 255, 255, 0.12);
            self.body = to_black(0.78);
            self.text = ink;
            self.dimmed = to_white(0.62);
            self.placeholder = to_white(0.5);
            self.default = to_black(0.76);
            self.default_hover = to_black(0.66);
            self.default_color = ink;
            self.default_border = to_white(0.18);
        } else {
            let ink = to_black(0.82);
            self.canvas = to_white(0.62);
            self.chrome = to_white(0.84);
            self.surface = to_white(0.93);
            self.surface_subtle = to_white(0.89);
            self.input = to_white(0.96);
            self.border = to_white(0.55);
            self.border_subtle = to_white(0.72);
            self.ink = ink;
            self.ink_muted = to_black(0.62);
            self.ink_subtle = to_black(0.45);
            self.hover = Color::rgba(ink.r, ink.g, ink.b, 0.055);
            self.active = Color::rgba(ink.r, ink.g, ink.b, 0.1);
            self.body = to_white(0.89);
            self.text = ink;
            self.dimmed = to_black(0.62);
            self.placeholder = to_black(0.45);
            self.default = to_white(0.84);
            self.default_hover = to_white(0.76);
            self.default_color = ink;
            self.default_border = to_white(0.55);
        }
        self
    }

    pub fn with_board_background(mut self, board_background: Option<Color>) -> Self {
        self.board_backdrop = board_background;
        self
    }

    /// Resolves a saved preset: its scheme (auto uses the OS scheme), accent and
    /// optional surface, matching `applyPreset` in ColorControl.tsx.
    pub fn for_preset(os: ColorScheme, preset: &ThemePreset) -> Self {
        Self::for_scheme(preset.scheme.resolve(os))
            .with_accent(Some(preset.accent))
            .with_surface(preset.surface)
    }
}

/// Saved custom preset, matching the persisted `theme-presets-v1` JSON shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThemePreset {
    pub id: String,
    pub name: String,
    #[serde(
        serialize_with = "serialize_color",
        deserialize_with = "deserialize_color"
    )]
    pub accent: Color,
    #[serde(
        default,
        serialize_with = "serialize_optional_color",
        deserialize_with = "deserialize_optional_color"
    )]
    pub surface: Option<Color>,
    pub scheme: ThemeScheme,
}

impl ThemePreset {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        accent: Color,
        surface: Option<Color>,
        scheme: ThemeScheme,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            accent,
            surface,
            scheme,
        }
    }

    /// Parses the JSON array stored in `theme-presets-v1`.
    pub fn parse_all(json: &str) -> Result<Vec<Self>, ThemeError> {
        let presets: Vec<Self> = serde_json::from_str(json)
            .map_err(|err| ThemeError::InvalidPreset(err.to_string()))?;
        for preset in &presets {
            if preset.id.trim().is_empty() || preset.name.trim().is_empty() {
                return Err(ThemeError::InvalidPreset(
                    "preset id and name must be non-empty".to_owned(),
                ));
            }
        }
        Ok(presets)
    }

    pub fn to_json(presets: &[Self]) -> Result<String, ThemeError> {
        serde_json::to_string(presets).map_err(|err| ThemeError::InvalidPreset(err.to_string()))
    }

    pub fn resolved_scheme(&self, os: ColorScheme) -> ColorScheme {
        self.scheme.resolve(os)
    }
}

pub fn add_theme_preset(presets: &mut Vec<ThemePreset>, preset: ThemePreset) {
    presets.push(preset);
}

pub fn remove_theme_preset(presets: &mut Vec<ThemePreset>, id: &str) -> Option<ThemePreset> {
    let index = presets.iter().position(|preset| preset.id == id)?;
    Some(presets.remove(index))
}

pub fn rename_theme_preset(
    presets: &mut [ThemePreset],
    id: &str,
    name: impl Into<String>,
) -> bool {
    let name = name.into();
    if let Some(preset) = presets.iter_mut().find(|preset| preset.id == id) {
        preset.name = name;
        true
    } else {
        false
    }
}

fn serialize_color<S: Serializer>(color: &Color, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&color.to_hex())
}

fn deserialize_color<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Color, D::Error> {
    let raw = String::deserialize(deserializer)?;
    Color::parse_hex(&raw).map_err(serde::de::Error::custom)
}

fn serialize_optional_color<S: Serializer>(
    color: &Option<Color>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match color {
        Some(color) => serializer.serialize_some(&color.to_hex()),
        None => serializer.serialize_none(),
    }
}

fn deserialize_optional_color<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Color>, D::Error> {
    let raw = Option::<String>::deserialize(deserializer)?;
    match raw {
        Some(value) => Color::parse_hex(&value)
            .map(Some)
            .map_err(serde::de::Error::custom),
        None => Ok(None),
    }
}

/// Accent swatches from `ACCENT_SWATCHES` in ColorControl.tsx / ColorPickers.tsx.
pub const ACCENT_SWATCHES: [Color; 10] = [
    Color::hex(0x2563a8),
    Color::hex(0x4f46e5),
    Color::hex(0x7c3aed),
    Color::hex(0x0d9488),
    Color::hex(0x16a34a),
    Color::hex(0xd97706),
    Color::hex(0xe11d48),
    Color::hex(0xdc2626),
    Color::hex(0x0284c7),
    Color::hex(0x475569),
];

/// Surface swatches from `SURFACE_SWATCHES` in ColorControl.tsx.
pub const SURFACE_SWATCHES: [Color; 12] = [
    Color::hex(0xeaf1fa),
    Color::hex(0xe8eef7),
    Color::hex(0xeef1ec),
    Color::hex(0xf7f0e8),
    Color::hex(0xf3eef7),
    Color::hex(0xe9f4f2),
    Color::hex(0x1b2432),
    Color::hex(0x231f2e),
    Color::hex(0x1f2a24),
    Color::hex(0x2b2420),
    Color::hex(0x2a2333),
    Color::hex(0x182a2e),
];

/// Board square swatches from `BOARD_COLOR_SWATCHES` in ColorPickers.tsx.
pub const BOARD_COLOR_SWATCHES: [Color; 12] = [
    Color::hex(0xf0d9b5),
    Color::hex(0xeeeed2),
    Color::hex(0xf3f4f6),
    Color::hex(0xeae6dd),
    Color::hex(0xe8ceab),
    Color::hex(0xd8d8d8),
    Color::hex(0x748ab5),
    Color::hex(0x769656),
    Color::hex(0xb58863),
    Color::hex(0x546f82),
    Color::hex(0x6d6655),
    Color::hex(0x4b5563),
];

/// Board backdrop swatches from `BOARD_BG_SWATCHES` in ColorPickers.tsx.
pub const BOARD_BG_SWATCHES: [Color; 10] = [
    Color::hex(0xdce8f5),
    Color::hex(0x475a78),
    Color::hex(0x2f3845),
    Color::hex(0x1e293b),
    Color::hex(0x121821),
    Color::hex(0x0a0a0a),
    Color::hex(0xe6dfd3),
    Color::hex(0x3b4a3f),
    Color::hex(0x3f2e24),
    Color::hex(0x2d2a3e),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workbench_defaults_match_theme_ts() {
        let tokens = WorkbenchTokens::default();
        assert_eq!(tokens.font, SANS_STACK);
        assert_eq!(tokens.chrome_light, Color::hex(0xe6f0fc));
        assert_eq!(tokens.chrome_mid, Color::hex(0xc9dff6));
        assert_eq!(tokens.chrome_border, Color::hex(0x6f92b7));
        assert_eq!(tokens.dock_header_top, Color::hex(0xdceafb));
        assert_eq!(tokens.dock_header_mid, Color::hex(0xbad4f0));
        assert_eq!(tokens.dock_header_bottom, Color::hex(0xa3c2e6));
        assert_eq!(tokens.dock_header_active, Color::hex(0xf2bb42));
        assert_eq!(tokens.board_canvas_start, Color::hex(0x617696));
        assert_eq!(tokens.board_canvas_mid, Color::hex(0x475a78));
        assert_eq!(tokens.board_canvas_end, Color::hex(0x32435e));
        assert_eq!(tokens.board_frame, Color::hex(0x2f3845));
        assert_eq!(tokens.panel_bg, Color::hex(0xf5f8fc));
        assert_eq!(tokens.score_sheet_bg, Color::hex(0xffffff));
        assert_eq!(tokens.active_move_bg, Color::hex(0x12171e));
        assert_eq!(tokens.active_move_fg, Color::hex(0xffffff));
        assert_eq!(tokens.clock_bg, Color::hex(0x07090d));
        assert_eq!(tokens.clock_fg, Color::hex(0xf4f7fb));
        assert_eq!(tokens.ink, Color::hex(0x142c48));
        assert_eq!(tokens.ink_soft, Color::hex(0x4e6b89));
        assert_eq!(tokens.accent, Color::hex(0x1f7fd4));
        assert_eq!(tokens.warn, Color::hex(0xd98218));
        assert_eq!(tokens.danger, Color::hex(0xc93636));
        assert_eq!(tokens.success, Color::hex(0x2e8b43));
        assert_eq!(SANS_STACK, "\"Noto Sans\", \"Liberation Sans\", \"DejaVu Sans\", sans-serif");
    }

    #[test]
    fn light_and_dark_aero_semantic_tokens() {
        let light = ThemeTokens::light();
        assert_eq!(light.scheme, ColorScheme::Light);
        assert_eq!(light.canvas, Color::hex(0xdce8f5));
        assert_eq!(light.chrome, Color::hex(0xeff3f8));
        assert_eq!(light.surface, Color::hex(0xffffff));
        assert_eq!(light.surface_subtle, Color::hex(0xf5f8fb));
        assert_eq!(light.input, Color::hex(0xffffff));
        assert_eq!(light.border, Color::hex(0xd0d8e3));
        assert_eq!(light.border_subtle, Color::hex(0xe1e7ef));
        assert_eq!(light.ink, Color::hex(0x1e293b));
        assert_eq!(light.ink_muted, Color::hex(0x4e5d70));
        assert_eq!(light.ink_subtle, Color::hex(0x667589));
        assert_eq!(light.accent, Color::hex(0x2563a8));
        assert_eq!(light.accent_hover, Color::hex(0x1f5490));
        assert_eq!(light.accent_ink, Color::hex(0x1a497f));
        assert_eq!(light.accent_soft, Color::hex(0xe7f0fa));
        assert_eq!(light.accent_border, Color::hex(0xb2cbe8));
        assert_eq!(light.focus_ring, Color::rgba(37, 99, 168, 0.22));
        assert_eq!(light.hover, Color::rgba(15, 23, 42, 0.055));
        assert_eq!(light.active, Color::rgba(15, 23, 42, 0.1));
        assert_eq!(light.danger, Color::hex(0xc53030));
        assert_eq!(light.danger_soft, Color::rgba(197, 48, 48, 0.12));
        assert_eq!(light.board_frame, Color::hex(0x526780));
        assert_eq!(light.default, Color::hex(0xeff3f8));
        assert_eq!(light.default_hover, Color::hex(0xe5ebf3));
        assert_eq!(light.disabled, Color::hex(0xeef2f7));
        assert_eq!(light.error, Color::hex(0xc53030));
        assert_eq!(light.anchor, Color::hex(0x1a497f));
        assert_eq!(light.overlay, Color::rgba(0, 0, 0, 0.56));
        assert_eq!(light.on_accent, Color::rgb(255, 255, 255));
        assert_eq!(light.tooltip_bg, Color::hex(0x1e293b));
        assert_eq!(light.tooltip_fg, Color::hex(0xf8fafc));
        assert_eq!(light.tooltip_border, Color::hex(0xd0d8e3));
        assert_eq!(light.success, Color::hex(0x2e8b43));
        assert_eq!(light.warning, Color::hex(0xd98218));
        assert_eq!(light.radii, Radii { xs: 3.0, sm: 4.0, md: 6.0, lg: 8.0 });
        assert_eq!(light.shadow_popover.first.blur, 24.0);
        assert_eq!(light.shadow_popover.second.map(|shadow| shadow.blur), Some(6.0));
        assert_eq!(light.shadow_modal.first.blur, 40.0);
        assert_eq!(light.shadow_board.first.blur, 12.0);
        assert_eq!(light.explain.best.fg, Color::hex(0x1d7a46));
        assert_eq!(light.explain.blunder.soft, Color::rgba(197, 48, 48, 0.1));
        assert_eq!(light.explain.turn_swatch_white_border, Color::hex(0x94a3b8));
        assert_eq!(light.explain.turn_swatch_black_border, Color::hex(0x475569));

        let dark = ThemeTokens::dark();
        assert_eq!(dark.scheme, ColorScheme::Dark);
        assert_eq!(dark.canvas, Color::hex(0x0a0a0a));
        assert_eq!(dark.chrome, Color::hex(0x111111));
        assert_eq!(dark.surface, Color::hex(0x161616));
        assert_eq!(dark.surface_subtle, Color::hex(0x121212));
        assert_eq!(dark.input, Color::hex(0x0d0d0d));
        assert_eq!(dark.border, Color::hex(0x2a2a2a));
        assert_eq!(dark.border_subtle, Color::hex(0x222222));
        assert_eq!(dark.ink, Color::hex(0xededed));
        assert_eq!(dark.ink_muted, Color::hex(0xa3a3a3));
        assert_eq!(dark.ink_subtle, Color::hex(0x9a9a9a));
        assert_eq!(dark.accent, Color::hex(0x4c93e6));
        assert_eq!(dark.accent_hover, Color::hex(0x62a3ee));
        assert_eq!(dark.accent_ink, Color::hex(0x8cc1fb));
        assert_eq!(dark.accent_soft, Color::rgba(76, 147, 230, 0.16));
        assert_eq!(dark.accent_border, Color::rgba(76, 147, 230, 0.42));
        assert_eq!(dark.focus_ring, Color::rgba(76, 147, 230, 0.28));
        assert_eq!(dark.hover, Color::rgba(255, 255, 255, 0.07));
        assert_eq!(dark.active, Color::rgba(255, 255, 255, 0.12));
        assert_eq!(dark.danger, Color::hex(0xe05252));
        assert_eq!(dark.danger_soft, Color::rgba(224, 82, 82, 0.2));
        assert_eq!(dark.board_frame, Color::hex(0x333333));
        assert_eq!(dark.default, Color::hex(0x202020));
        assert_eq!(dark.default_hover, Color::hex(0x2b2b2b));
        assert_eq!(dark.error, Color::hex(0xf06e6e));
        assert_eq!(dark.tooltip_bg, Color::hex(0x242424));
        assert_eq!(dark.tooltip_border, Color::hex(0x383838));
        assert_eq!(dark.overlay, Color::rgba(0, 0, 0, 0.56));
        assert_eq!(dark.explain.best.fg, Color::hex(0x4ac27d));
        assert_eq!(dark.explain.turn_swatch_black, Color::hex(0x0b0b0b));
        assert_eq!(dark.shadow_popover.first.blur, 28.0);
        assert_eq!(dark.shadow_modal.first.blur, 44.0);
        assert_eq!(dark.shadow_board.first.blur, 18.0);
        assert_eq!(ThemeTokens::for_scheme(ColorScheme::Dark), dark);
        assert_eq!(ThemeTokens::for_theme_scheme(ThemeScheme::Auto, ColorScheme::Dark), dark);
    }

    #[test]
    fn board_defaults_and_swatches_match_current_app() {
        let board = BoardTokens::default();
        assert_eq!(board.default_image_2d, "aero-blue.svg");
        assert_eq!(board.default_image_3d, "Classic-Blue.png");
        assert_eq!(board.default_piece_set_2d, "merida");
        assert_eq!(board.default_piece_set_3d, "Staunton");
        assert_eq!(board.aero_light_start, Color::hex(0xf3f4f6));
        assert_eq!(board.aero_light_end, Color::hex(0xe1e3e6));
        assert_eq!(board.aero_dark_start, Color::hex(0x748ab5));
        assert_eq!(board.aero_dark_end, Color::hex(0x6178a6));
        assert_eq!(board.custom_light_square, Color::hex(0xf0d9b5));
        assert_eq!(board.custom_dark_square, Color::hex(0x748ab5));
        assert_eq!(board.coordinate_light, Color::rgba(255, 255, 255, 0.8));
        assert_eq!(board.coordinate_dark, Color::rgba(72, 72, 72, 0.8));

        assert_eq!(ACCENT_SWATCHES.len(), 10);
        assert_eq!(ACCENT_SWATCHES[0], Color::hex(0x2563a8));
        assert_eq!(SURFACE_SWATCHES.len(), 12);
        assert_eq!(SURFACE_SWATCHES[0], Color::hex(0xeaf1fa));
        assert_eq!(BOARD_COLOR_SWATCHES.len(), 12);
        assert_eq!(BOARD_COLOR_SWATCHES[0], Color::hex(0xf0d9b5));
        assert_eq!(BOARD_BG_SWATCHES.len(), 10);
        assert_eq!(BOARD_BG_SWATCHES[0], Color::hex(0xdce8f5));
        assert_eq!(RIBBON_RED_ACCENT, Color::hex(0xb52828));
        assert_eq!(ELO_WIN_GREEN, Color::hex(0x2f9e44));
    }

    #[test]
    fn color_parsing_mixing_and_alpha() {
        assert_eq!(Color::parse_hex("#2563a8").unwrap(), Color::hex(0x2563a8));
        assert_eq!(Color::parse_hex("#ABCDEF").unwrap(), Color::hex(0xabcdef));
        assert_eq!(Color::hex(0x0a0a0a).to_hex(), "#0a0a0a");
        assert!(matches!(
            Color::parse_hex("2563a8"),
            Err(ThemeError::InvalidColor(_))
        ));
        assert!(Color::parse_hex("#12345").is_err());
        assert!(Color::parse_hex("#zzzzzz").is_err());

        let white = Color::rgb(255, 255, 255);
        let black = Color::rgb(0, 0, 0);
        assert_eq!(Color::hex(0x808080).mix(white, 0.5), Color::rgb(192, 192, 192));
        assert_eq!(Color::hex(0x123456).with_alpha(0.24), Color::rgba(0x12, 0x34, 0x56, 0.24));
        assert_eq!(Color::hex(0x123456).to_rgb_u32(), 0x00123456);
        assert_eq!(Color::rgb(1, 2, 3).to_rgba_u32(), 0x010203ff);
        assert_eq!(Color::hex(0x123456).mix(black, 2.0), black);
        assert_eq!(Color::hex(0x123456).mix(black, -1.0), Color::hex(0x123456));
    }

    #[test]
    fn accent_preset_override_matches_accent_color_sync() {
        let accent = Color::hex(0xdc2626);
        let white = Color::rgb(255, 255, 255);
        let black = Color::rgb(0, 0, 0);

        let light = ThemeTokens::light().with_accent(Some(accent));
        assert_eq!(light.accent, accent);
        assert_eq!(light.accent_hover, accent.mix(black, 0.16));
        assert_eq!(light.accent_ink, accent.mix(black, 0.24));
        assert_eq!(light.accent_soft, accent.mix(white, 0.88));
        assert_eq!(light.accent_border, accent.mix(white, 0.58));
        assert_eq!(light.focus_ring, Color::rgba(220, 38, 38, 0.24));
        assert_eq!(light.anchor, light.accent_ink);

        let dark = ThemeTokens::dark().with_accent(Some(accent));
        let bright = accent.mix(white, 0.18);
        assert_eq!(dark.accent, bright);
        assert_eq!(dark.accent_hover, bright.mix(white, 0.16));
        assert_eq!(dark.accent_ink, accent.mix(white, 0.5));
        assert_eq!(
            dark.accent_soft,
            Color::rgba(bright.r, bright.g, bright.b, 0.18)
        );
        assert_eq!(
            dark.accent_border,
            Color::rgba(bright.r, bright.g, bright.b, 0.44)
        );
        assert_eq!(
            dark.focus_ring,
            Color::rgba(bright.r, bright.g, bright.b, 0.3)
        );
        assert_eq!(dark.anchor, dark.accent_ink);

        assert_eq!(ThemeTokens::light().with_accent(None), ThemeTokens::light());
    }

    #[test]
    fn surface_preset_override_matches_accent_color_sync() {
        let surface = Color::hex(0xeaf1fa);
        let white = Color::rgb(255, 255, 255);
        let black = Color::rgb(0, 0, 0);
        let to_white = |weight: f32| surface.mix(white, weight);
        let to_black = |weight: f32| surface.mix(black, weight);

        let light = ThemeTokens::light().with_surface(Some(surface));
        let ink = to_black(0.82);
        assert_eq!(light.canvas, to_white(0.62));
        assert_eq!(light.chrome, to_white(0.84));
        assert_eq!(light.surface, to_white(0.93));
        assert_eq!(light.surface_subtle, to_white(0.89));
        assert_eq!(light.input, to_white(0.96));
        assert_eq!(light.border, to_white(0.55));
        assert_eq!(light.border_subtle, to_white(0.72));
        assert_eq!(light.ink, ink);
        assert_eq!(light.ink_muted, to_black(0.62));
        assert_eq!(light.ink_subtle, to_black(0.45));
        assert_eq!(light.hover, Color::rgba(ink.r, ink.g, ink.b, 0.055));
        assert_eq!(light.active, Color::rgba(ink.r, ink.g, ink.b, 0.1));
        assert_eq!(light.body, to_white(0.89));
        assert_eq!(light.text, ink);
        assert_eq!(light.dimmed, to_black(0.62));
        assert_eq!(light.placeholder, to_black(0.45));
        assert_eq!(light.default, to_white(0.84));
        assert_eq!(light.default_hover, to_white(0.76));
        assert_eq!(light.default_border, to_white(0.55));
        // Accent is independent of the surface tint.
        assert_eq!(light.accent, ThemeTokens::light().accent);

        let dark_surface = Color::hex(0x1b2432);
        let dark_white = |weight: f32| dark_surface.mix(white, weight);
        let dark_black = |weight: f32| dark_surface.mix(black, weight);
        let dark = ThemeTokens::dark().with_surface(Some(dark_surface));
        assert_eq!(dark.canvas, dark_black(0.86));
        assert_eq!(dark.chrome, dark_black(0.8));
        assert_eq!(dark.surface, dark_black(0.72));
        assert_eq!(dark.surface_subtle, dark_black(0.78));
        assert_eq!(dark.input, dark_black(0.88));
        assert_eq!(dark.border, dark_white(0.16));
        assert_eq!(dark.border_subtle, dark_white(0.09));
        assert_eq!(dark.ink, dark_white(0.9));
        assert_eq!(dark.ink_muted, dark_white(0.62));
        assert_eq!(dark.ink_subtle, dark_white(0.5));
        assert_eq!(dark.default, dark_black(0.76));
        assert_eq!(dark.default_hover, dark_black(0.66));
        assert_eq!(dark.default_border, dark_white(0.18));
        assert_eq!(dark.body, dark_black(0.78));

        assert_eq!(
            ThemeTokens::light().with_surface(None),
            ThemeTokens::light()
        );
        assert_eq!(
            ThemeTokens::light()
                .with_board_background(Some(Color::hex(0x1e293b)))
                .board_backdrop,
            Some(Color::hex(0x1e293b))
        );
    }

    #[test]
    fn custom_preset_json_parse_round_trip_and_apply() {
        let json = r##"[
            {"id":"a","name":"Midnight","accent":"#2563a8","surface":null,"scheme":"dark"},
            {"id":"b","name":"Day","accent":"#dc2626","surface":"#eaf1fa","scheme":"auto"}
        ]"##;
        let presets = ThemePreset::parse_all(json).expect("valid presets");
        assert_eq!(presets.len(), 2);
        assert_eq!(presets[0].accent, Color::hex(0x2563a8));
        assert_eq!(presets[0].surface, None);
        assert_eq!(presets[0].scheme, ThemeScheme::Dark);
        assert_eq!(presets[1].surface, Some(Color::hex(0xeaf1fa)));
        assert_eq!(presets[1].resolved_scheme(ColorScheme::Dark), ColorScheme::Dark);
        assert_eq!(presets[0].resolved_scheme(ColorScheme::Light), ColorScheme::Dark);

        let round_trip = ThemePreset::to_json(&presets).expect("serialize");
        let reparsed = ThemePreset::parse_all(&round_trip).expect("reparse");
        assert_eq!(reparsed, presets);

        // Auto resolves against the OS scheme; accent and surface are applied.
        let theme = ThemeTokens::for_preset(ColorScheme::Light, &presets[1]);
        assert_eq!(theme.scheme, ColorScheme::Light);
        let expected = ThemeTokens::light()
            .with_accent(Some(Color::hex(0xdc2626)))
            .with_surface(Some(Color::hex(0xeaf1fa)));
        assert_eq!(theme, expected);
        let dark_theme = ThemeTokens::for_preset(ColorScheme::Light, &presets[0]);
        assert_eq!(dark_theme.scheme, ColorScheme::Dark);
        assert_eq!(
            dark_theme,
            ThemeTokens::dark().with_accent(Some(Color::hex(0x2563a8)))
        );

        assert!(matches!(
            ThemePreset::parse_all(r#"[{"id":"x","name":"Bad","accent":"red","scheme":"light"}]"#),
            Err(ThemeError::InvalidPreset(_))
        ));
        assert!(matches!(
            ThemePreset::parse_all(r##"[{"id":"x","name":"Bad","accent":"#ffffff","scheme":"neon"}]"##),
            Err(ThemeError::InvalidPreset(_))
        ));
        assert!(ThemePreset::parse_all(r##"[{"id":"","name":"x","accent":"#ffffff","scheme":"light"}]"##).is_err());

        let mut list = Vec::new();
        add_theme_preset(
            &mut list,
            ThemePreset::new(
                "id-1",
                "One",
                Color::hex(0x2563a8),
                None,
                ThemeScheme::Light,
            ),
        );
        assert_eq!(list.len(), 1);
        assert!(rename_theme_preset(&mut list, "id-1", "Renamed"));
        assert_eq!(list[0].name, "Renamed");
        assert!(!rename_theme_preset(&mut list, "missing", "Nope"));
        let removed = remove_theme_preset(&mut list, "id-1").expect("removed");
        assert_eq!(removed.id, "id-1");
        assert!(list.is_empty());
    }
}
