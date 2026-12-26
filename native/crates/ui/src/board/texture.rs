//! Pure board colour/texture math ported from `boardTextures.ts` and
//! `ColorPickers.tsx`: luminance/coordinate contrast, exact grayscale grain
//! tinting, and the shared square texture palette.

use chess_core::Square;

use crate::theme::Color;

use super::style::BoardSquareTexture;

/// Simple RGB luminance used by `boardTextures.ts`.
pub fn luminance_01(color: Color) -> f32 {
    (0.299 * color.r as f32 + 0.587 * color.g as f32 + 0.114 * color.b as f32) / 255.0
}

/// Relative sRGB luminance used by `ColorPickers.tsx`.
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

/// `ColorPickers.tsx::getCoordColorForSquare`.
pub fn coord_color_for_square(color: Color) -> Color {
    if relative_luminance(color) > 0.45 {
        Color::rgba(20, 28, 40, 0.78)
    } else {
        Color::rgba(255, 255, 255, 0.88)
    }
}

/// `ColorPickers.tsx::desaturateHex`.
pub fn desaturate(color: Color, amount: f32) -> Color {
    let a = amount.clamp(0.0, 1.0);
    let lum = 0.299 * color.r as f32 + 0.587 * color.g as f32 + 0.114 * color.b as f32;
    let adjust = |channel: u8| -> u8 {
        (channel as f32 + (lum - channel as f32) * a)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color::rgb(adjust(color.r), adjust(color.g), adjust(color.b))
}

fn mix(a: Color, b: Color, weight_b: f32) -> Color {
    a.mix(b, weight_b)
}

/// Palette shared by every `squareTextureDefs()` variant in `ColorPickers.tsx`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TexturePalette {
    pub base: Color,
    pub is_light: bool,
    pub dark_tint: Color,
    pub deep_tint: Color,
    pub bright_spec: Color,
    pub mid_highlight: Color,
    pub soft_light: Color,
    pub dull_base: Color,
    pub dull_shade: Color,
    pub cool_metal_dark: Color,
    pub cool_metal_bright: Color,
    pub bevel_top: Color,
    pub bevel_bottom: Color,
}

impl TexturePalette {
    pub fn new(base: Color) -> Self {
        let is_light = relative_luminance(base) > 0.45;
        let dark_tint = mix(base, Color::hex(0x0b1018), 0.28);
        let deep_tint = mix(base, Color::hex(0x05070b), 0.44);
        let bright_spec = mix(base, Color::hex(0xffffff), if is_light { 0.82 } else { 0.62 });
        let mid_highlight = mix(base, Color::hex(0xffffff), if is_light { 0.42 } else { 0.34 });
        let soft_light = mix(base, Color::hex(0xffffff), if is_light { 0.26 } else { 0.22 });
        let dull_base = mix(
            desaturate(base, 0.48),
            if is_light {
                Color::hex(0xc9c4bc)
            } else {
                Color::hex(0x5e6268)
            },
            0.18,
        );
        let dull_shade = mix(dull_base, Color::hex(0x1f2226), 0.12);
        let cool_metal_dark = mix(
            base,
            Color::hex(0x1a2230),
            if is_light { 0.22 } else { 0.34 },
        );
        let cool_metal_bright = mix(
            base,
            Color::hex(0xf8fbff),
            if is_light { 0.86 } else { 0.68 },
        );
        let bevel_top = Color::rgba(
            255,
            255,
            255,
            if is_light { 0.55 } else { 0.28 },
        );
        let bevel_bottom = Color::rgba(0, 0, 0, if is_light { 0.12 } else { 0.34 });
        Self {
            base,
            is_light,
            dark_tint,
            deep_tint,
            bright_spec,
            mid_highlight,
            soft_light,
            dull_base,
            dull_shade,
            cool_metal_dark,
            cool_metal_bright,
            bevel_top,
            bevel_bottom,
        }
    }

    /// Vertical colour stops approximating the SVG pattern's main fill; used by
    /// the GPUI painter while the exact SVG/grain formulas stay available here.
    pub fn stops(&self, texture: BoardSquareTexture) -> [Color; 3] {
        match texture {
            BoardSquareTexture::Flat | BoardSquareTexture::Linen => {
                [self.base, self.base, self.base]
            }
            BoardSquareTexture::Glossy => {
                [self.mid_highlight, self.base, self.dark_tint]
            }
            BoardSquareTexture::Metallic => {
                [self.cool_metal_dark, self.cool_metal_bright, self.cool_metal_dark]
            }
            BoardSquareTexture::Dull => [self.dull_base, self.dull_base, self.dull_shade],
            BoardSquareTexture::Wood => [self.soft_light, self.base, self.dark_tint],
            BoardSquareTexture::Marble => [self.soft_light, self.base, self.dark_tint],
            BoardSquareTexture::Leather => [self.soft_light, self.base, self.dark_tint],
        }
    }

    pub fn sheen(&self, texture: BoardSquareTexture) -> Option<Color> {
        match texture {
            BoardSquareTexture::Flat => None,
            BoardSquareTexture::Glossy => Some(Color::rgba(
                255,
                255,
                255,
                if self.is_light { 0.68 } else { 0.46 },
            )),
            BoardSquareTexture::Metallic => Some(Color::rgba(255, 255, 255, 0.5)),
            BoardSquareTexture::Dull => Some(Color::rgba(0x2c, 0x2d, 0x30, 0.16)),
            BoardSquareTexture::Wood
            | BoardSquareTexture::Marble
            | BoardSquareTexture::Leather
            | BoardSquareTexture::Linen => Some(Color::rgba(
                0x05,
                0x07,
                0x0b,
                if texture == BoardSquareTexture::Leather {
                    0.16
                } else {
                    0.09
                },
            )),
        }
    }
}

/// Grayscale grain mask decoded from `public/board-textures/*.png` (the old
/// app samples a 100x100 RGBA canvas and uses `(R - 128) / 128`).
#[derive(Clone, Debug, PartialEq)]
pub struct GrainMask {
    pub width: usize,
    pub height: usize,
    /// Normalized grain delta in `[-1, 1]`.
    pub deltas: Vec<f32>,
}

impl GrainMask {
    pub fn from_gray(width: usize, height: usize, red: &[u8]) -> Option<Self> {
        if width == 0 || height == 0 || red.len() < width * height {
            return None;
        }
        let deltas = red[..width * height]
            .iter()
            .map(|&value| (value as f32 - 128.0) / 128.0)
            .collect();
        Some(Self {
            width,
            height,
            deltas,
        })
    }

    /// Interprets RGBA pixels (for example a decoded 100x100 PNG) like
    /// `loadGrainData()`.
    pub fn from_rgba(width: usize, height: usize, rgba: &[u8]) -> Option<Self> {
        if width == 0 || height == 0 || rgba.len() < width * height * 4 {
            return None;
        }
        let mut gray = Vec::with_capacity(width * height);
        for pixel in rgba.chunks_exact(4).take(width * height) {
            gray.push(pixel[0]);
        }
        Self::from_gray(width, height, &gray)
    }

    pub fn sample(&self, x: usize, y: usize) -> f32 {
        let x = x.min(self.width - 1);
        let y = y.min(self.height - 1);
        self.deltas[y * self.width + x]
    }
}

/// Grain strength by texture from `boardTextures.ts::applyDynamicGrain`.
pub const fn grain_strength(texture: BoardSquareTexture) -> f32 {
    match texture {
        BoardSquareTexture::Wood => 58.0,
        BoardSquareTexture::Marble => 62.0,
        BoardSquareTexture::Leather => 52.0,
        BoardSquareTexture::Metallic => 46.0,
        _ => 34.0,
    }
}

/// Deterministic per-square orientation from `applyDynamicGrain`.
pub const fn grain_orientation(
    texture: BoardSquareTexture,
    column: usize,
    row: usize,
) -> (bool, bool, bool) {
    let hash = (column * 7 + row * 13) % 8;
    let flip_x = (hash & 1) != 0;
    let flip_y = (hash & 2) != 0;
    let rotate_90 = match texture {
        BoardSquareTexture::Marble | BoardSquareTexture::Leather => (hash & 4) != 0,
        BoardSquareTexture::Metallic => (column + row) % 2 == 1,
        _ => false,
    };
    (flip_x, flip_y, rotate_90)
}

/// Exact port of `applyDynamicGrain()` for one `size` x `size` RGBA buffer.
///
/// For non-metallic textures each pixel is overwritten with `base + delta`; for
/// metallic the delta is added to the existing pixel (`* 0.75` on RGB, `* 0.78`
/// on blue), matching the source. Returns false if the buffer is too small.
pub fn apply_dynamic_grain(
    base: Color,
    texture: BoardSquareTexture,
    grain: &GrainMask,
    column: usize,
    row: usize,
    size: usize,
    width: usize,
    height: usize,
    pixels: &mut [u8],
) -> bool {
    if width == 0 || height == 0 || pixels.len() < width * height * 4 {
        return false;
    }
    let luminance = luminance_01(base);
    let (flip_x, flip_y, rotate_90) = grain_orientation(texture, column, row);
    let strength = grain_strength(texture);
    let light_scale = if luminance > 0.78 {
        0.45
    } else if luminance < 0.22 {
        1.35
    } else {
        1.0
    };
    let dark_scale = if luminance > 0.78 {
        1.25
    } else if luminance < 0.22 {
        0.45
    } else {
        1.0
    };
    let base_rgb = [base.r as f32, base.g as f32, base.b as f32];
    let clamp_channel = |value: f32| -> u8 { value.round().clamp(0.0, 255.0) as u8 };
    for py in 0..height {
        for px in 0..width {
            let (mut sx, mut sy) = if rotate_90 { (py, px) } else { (px, py) };
            if flip_x {
                sx = size.saturating_sub(1).saturating_sub(sx);
            }
            if flip_y {
                sy = size.saturating_sub(1).saturating_sub(sy);
            }
            let gx = ((sx * grain.width) / size.max(1)).min(grain.width - 1);
            let gy = ((sy * grain.height) / size.max(1)).min(grain.height - 1);
            let delta_sample = grain.sample(gx, gy);
            let delta = delta_sample
                * strength
                * if delta_sample >= 0.0 {
                    light_scale
                } else {
                    dark_scale
                };
            let index = (py * width + px) * 4;
            if texture == BoardSquareTexture::Metallic {
                pixels[index] = clamp_channel(pixels[index] as f32 + delta * 0.75);
                pixels[index + 1] = clamp_channel(pixels[index + 1] as f32 + delta * 0.75);
                pixels[index + 2] = clamp_channel(pixels[index + 2] as f32 + delta * 0.78);
            } else {
                pixels[index] = clamp_channel(base_rgb[0] + delta);
                pixels[index + 1] = clamp_channel(base_rgb[1] + delta);
                pixels[index + 2] = clamp_channel(base_rgb[2] + delta);
            }
            pixels[index + 3] = 255;
        }
    }
    true
}

/// Whether a square is light in the pure geometry sense (`h1` light).
pub fn square_is_light(square: Square) -> bool {
    super::geometry::square_is_light(square)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Color;

    #[test]
    fn luminance_and_coord_contrast_match_color_pickers() {
        let light = Color::hex(0xf0d9b5);
        assert!(relative_luminance(light) > 0.45);
        assert_eq!(coord_color_for_square(light), Color::rgba(20, 28, 40, 0.78));
        let dark = Color::hex(0x748ab5);
        assert!(relative_luminance(dark) < 0.45);
        assert_eq!(
            coord_color_for_square(dark),
            Color::rgba(255, 255, 255, 0.88)
        );
        assert!((luminance_01(Color::rgb(255, 255, 255)) - 1.0).abs() < 1e-4);
        assert!((relative_luminance(Color::rgb(255, 255, 255)) - 1.0).abs() < 1e-3);
        assert!((relative_luminance(Color::rgb(0, 0, 0))).abs() < 1e-4);
    }

    #[test]
    fn texture_palette_matches_source_mixes() {
        let base = Color::hex(0xf0d9b5);
        let palette = TexturePalette::new(base);
        assert!(palette.is_light);
        assert_eq!(palette.base, base);
        assert_eq!(
            palette.dark_tint,
            base.mix(Color::hex(0x0b1018), 0.28)
        );
        assert_eq!(
            palette.deep_tint,
            base.mix(Color::hex(0x05070b), 0.44)
        );
        assert_eq!(
            palette.mid_highlight,
            base.mix(Color::hex(0xffffff), 0.42)
        );
        assert_eq!(
            palette.bevel_top,
            Color::rgba(255, 255, 255, 0.55)
        );
        assert_eq!(palette.bevel_bottom, Color::rgba(0, 0, 0, 0.12));

        let dark = TexturePalette::new(Color::hex(0x748ab5));
        assert!(!dark.is_light);
        assert_eq!(dark.bevel_top, Color::rgba(255, 255, 255, 0.28));
        assert_eq!(dark.bevel_bottom, Color::rgba(0, 0, 0, 0.34));

        for texture in BoardSquareTexture::ALL {
            let stops = palette.stops(texture);
            assert_eq!(stops.len(), 3);
            let _ = palette.sheen(texture);
        }
        assert_eq!(
            palette.sheen(BoardSquareTexture::Flat),
            None
        );
        assert_eq!(
            palette.sheen(BoardSquareTexture::Glossy),
            Some(Color::rgba(255, 255, 255, 0.68))
        );
        assert_eq!(desaturate(Color::rgb(200, 100, 50), 0.5), Color::rgb(162, 112, 87));
    }

    #[test]
    fn grain_mask_orientation_strength_and_tint_are_exact() {
        assert_eq!(grain_strength(BoardSquareTexture::Wood), 58.0);
        assert_eq!(grain_strength(BoardSquareTexture::Marble), 62.0);
        assert_eq!(grain_strength(BoardSquareTexture::Leather), 52.0);
        assert_eq!(grain_strength(BoardSquareTexture::Metallic), 46.0);
        assert_eq!(grain_strength(BoardSquareTexture::Linen), 34.0);
        assert_eq!(
            grain_orientation(BoardSquareTexture::Wood, 0, 0),
            (false, false, false)
        );
        assert_eq!(
            grain_orientation(BoardSquareTexture::Metallic, 1, 0),
            (true, false, true)
        );

        // 2x2 mask: all 128 => zero delta; all 255 => +0.992.
        let zero = GrainMask::from_gray(2, 2, &[128; 4]).unwrap();
        assert_eq!(zero.sample(0, 0), 0.0);
        let full = GrainMask::from_rgba(
            1,
            1,
            &[255, 200, 10, 255],
        )
        .unwrap();
        assert_eq!(full.sample(0, 0), (255.0 - 128.0) / 128.0);

        // Non-metallic: base + delta*strength*scale.
        let base = Color::hex(0x808080); // lum 0.5 => scales 1
        let mut pixels = vec![0u8; 16]; // 2x2
        assert!(apply_dynamic_grain(
            base,
            BoardSquareTexture::Wood,
            &full,
            0,
            0,
            2,
            2,
            2,
            &mut pixels,
        ));
        let expected = (128.0_f64 + (127.0 / 128.0) * 58.0)
            .clamp(0.0, 255.0)
            .round() as u8;
        assert_eq!(pixels[0], expected);
        assert_eq!(pixels[1], expected);
        assert_eq!(pixels[2], expected);
        assert_eq!(pixels[3], 255);

        // Near-black biases positive deltas brighter (lightScale 1.35).
        let mut black_pixels = vec![0u8; 4];
        apply_dynamic_grain(
            Color::rgb(0, 0, 0),
            BoardSquareTexture::Wood,
            &full,
            0,
            0,
            1,
            1,
            1,
            &mut black_pixels,
        );
        let expected_black = ((127.0_f64 / 128.0) * 58.0 * 1.35).round() as u8;
        assert_eq!(black_pixels[0], expected_black);

        // Metallic adds 0.75/0.75/0.78 to existing pixels (clamped, rounded).
        let mut metal = vec![100, 100, 100, 255, 0, 0, 0, 0];
        apply_dynamic_grain(
            Color::hex(0x808080),
            BoardSquareTexture::Metallic,
            &full,
            0,
            0,
            1,
            2,
            1,
            &mut metal,
        );
        let delta: f64 = (127.0 / 128.0) * 46.0;
        assert_eq!(metal[0], (100.0 + delta * 0.75).round() as u8);
        assert_eq!(metal[1], (100.0 + delta * 0.75).round() as u8);
        assert_eq!(metal[2], (100.0 + delta * 0.78).round() as u8);
        assert_eq!(metal[4], (delta * 0.75).round() as u8);
        assert_eq!(metal[7], 255);

        assert_eq!(GrainMask::from_gray(0, 1, &[]), None);
        assert_eq!(GrainMask::from_rgba(1, 1, &[0; 3]), None);
        let mut too_small = vec![0u8; 3];
        assert!(!apply_dynamic_grain(
            base,
            BoardSquareTexture::Wood,
            &full,
            0,
            0,
            1,
            1,
            1,
            &mut too_small,
        ));
    }
}
