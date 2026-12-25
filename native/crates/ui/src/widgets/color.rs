//! Pure colour helpers matching v0.3.3 `ColorPickers.tsx` / Mantine Color
//! components: strict hex normalization, luminance, swatch contrast, HSV/hex
//! conversions for the colour picker.

use crate::theme::Color;

/// Strict current-app hex input: trimmed `#RRGGBB` (case-insensitive).
pub fn normalize_hex_strict(value: &str) -> Option<Color> {
    let trimmed = value.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() != 7 || bytes[0] != b'#' || !bytes[1..].iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    Color::parse_hex(trimmed).ok()
}

/// Strict lower-case `#rrggbb` string, matching `normalizeHex` fallback shape.
pub fn normalize_hex_string(value: &str) -> Option<String> {
    normalize_hex_strict(value).map(Color::to_hex)
}

/// Relative luminance from `ColorPickers.tsx` (`getRelativeLuminance`).
pub fn relative_luminance(color: Color) -> f32 {
    let channel = |v: u8| {
        let s = v as f32 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
}

/// Board coordinate colour for a square (threshold 0.45 from ColorPickers).
pub fn coord_color_for_square(color: Color) -> Color {
    if relative_luminance(color) > 0.45 {
        Color::rgba(20, 28, 40, 0.78)
    } else {
        Color::rgba(255, 255, 255, 0.88)
    }
}

/// Mantine `isLightColor` used to pick a readable check icon on swatches.
pub fn is_light_color(color: Color) -> bool {
    relative_luminance(color) > 0.6
}

/// Hue/saturation/value with hue in degrees `0..360`, s/v in `0..=1`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

pub fn rgb_to_hsv(color: Color) -> Hsv {
    let r = color.r as f32 / 255.0;
    let g = color.g as f32 / 255.0;
    let b = color.b as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let h = if delta <= f32::EPSILON {
        0.0
    } else if (max - r).abs() <= f32::EPSILON {
        60.0 * (((g - b) / delta) % 6.0)
    } else if (max - g).abs() <= f32::EPSILON {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };
    Hsv {
        h,
        s: if max <= f32::EPSILON { 0.0 } else { delta / max },
        v: max,
    }
}

pub fn hsv_to_rgb(hsv: Hsv) -> Color {
    let h = hsv.h.rem_euclid(360.0) / 60.0;
    let s = hsv.s.clamp(0.0, 1.0);
    let v = hsv.v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h.floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to_u8 = |channel: f32| ((channel + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::rgb(to_u8(r), to_u8(g), to_u8(b))
}

pub fn hex_to_hsv(value: &str) -> Option<Hsv> {
    normalize_hex_strict(value).map(rgb_to_hsv)
}

pub fn hsv_to_hex(hsv: Hsv) -> String {
    hsv_to_rgb(hsv).to_hex()
}

/// Mantine `ColorSwatch` check-icon colour: light swatches get dark ink.
pub fn swatch_check_color(color: Color, tokens: &crate::theme::ThemeTokens) -> Color {
    if is_light_color(color) {
        tokens.ink
    } else {
        tokens.on_accent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "expected {b}, got {a}");
    }

    #[test]
    fn strict_hex_matches_current_app_regex() {
        assert_eq!(normalize_hex_strict("#2563a8"), Some(Color::hex(0x2563a8)));
        assert_eq!(normalize_hex_strict(" #ABCDEF "), Some(Color::hex(0xabcdef)));
        assert_eq!(normalize_hex_string("#ABCDEF").as_deref(), Some("#abcdef"));
        assert_eq!(normalize_hex_strict("2563a8"), None);
        assert_eq!(normalize_hex_strict("#12345"), None);
        assert_eq!(normalize_hex_strict("#gggggg"), None);
    }

    #[test]
    fn luminance_coordinate_and_swatch_contrast() {
        let white = Color::rgb(255, 255, 255);
        let black = Color::rgb(0, 0, 0);
        approx(relative_luminance(white), 1.0);
        approx(relative_luminance(black), 0.0);
        assert!(relative_luminance(Color::hex(0xf0d9b5)) > 0.45);
        assert!(relative_luminance(Color::hex(0x748ab5)) < 0.45);
        assert_eq!(
            coord_color_for_square(Color::hex(0xf0d9b5)),
            Color::rgba(20, 28, 40, 0.78)
        );
        assert_eq!(
            coord_color_for_square(Color::hex(0x748ab5)),
            Color::rgba(255, 255, 255, 0.88)
        );
        assert!(is_light_color(white));
        assert!(!is_light_color(black));
        let tokens = crate::theme::ThemeTokens::light();
        assert_eq!(swatch_check_color(white, &tokens), tokens.ink);
        assert_eq!(swatch_check_color(black, &tokens), tokens.on_accent);
    }

    #[test]
    fn hsv_round_trips_primaries_and_arbitrary_colors() {
        for hex in [0x2563a8, 0x4f46e5, 0xff0000, 0x00ff00, 0x0000ff, 0x808080, 0xffffff, 0x000000] {
            let color = Color::hex(hex);
            let hsv = rgb_to_hsv(color);
            assert_eq!(hsv_to_rgb(hsv), color, "roundtrip #{hex:06x}");
        }
        let red = rgb_to_hsv(Color::rgb(255, 0, 0));
        approx(red.h, 0.0);
        approx(red.s, 1.0);
        approx(red.v, 1.0);
        let green = rgb_to_hsv(Color::rgb(0, 255, 0));
        approx(green.h, 120.0);
        let blue = rgb_to_hsv(Color::rgb(0, 0, 255));
        approx(blue.h, 240.0);
        let grey = rgb_to_hsv(Color::rgb(120, 120, 120));
        approx(grey.s, 0.0);
        approx(grey.v, 120.0 / 255.0);
        assert_eq!(hsv_to_hex(hex_to_hsv("#2563a8").unwrap()), "#2563a8");
        assert_eq!(hex_to_hsv("bad"), None);
    }
}
