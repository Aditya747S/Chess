//! Application assets from the current repository (no invented art).
//!
//! GPUI loads images through its `AssetSource`:
//! - Always embedded (guaranteed default): `logo.png`, app icons,
//!   `board/aero-blue.svg`, and `pieces/merida.css`.
//! - Dynamically resolved from `public/` (dev checkout) or packaged resource
//!   roots: every 2D board (`board/*`), 3D board (`board-3d/*`), square texture
//!   (`board-textures/*`), 2D piece set (`pieces/<set>/<role>.<color>.svg|png`),
//!   and 3D piece set (`pieces-3d/<set>/<role>.<color>.svg|png`).
//!
//! All dynamic lookups reject path traversal (`..` / absolute paths).

use std::borrow::Cow;
use std::path::{Component, Path, PathBuf};

use chess_core::{Color, Piece, Role};
use gpui::{AssetSource, SharedString};

/// Asset path used by `img(...)` in the shell (matches the old `public/logo.png`).
pub const LOGO_ASSET: &str = "icons/logo.png";
/// Asset path used by `BoardView::with_board_image(...)` for the default Aero Blue board.
pub const DEFAULT_BOARD_ASSET: &str = "board/aero-blue.svg";

/// Existing repository icons; exposed for window-builder hooks and packaging.
pub const APP_ICON_128_2X_PNG: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../src-tauri/icons/128x128@2x.png"
));
pub const APP_ICON_32_PNG: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../src-tauri/icons/32x32.png"
));
pub const LOGO_PNG: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../public/logo.png"
));
pub const AERO_BLUE_BOARD_SVG: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../public/board/aero-blue.svg"
));
const MERIDA_CSS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../public/pieces/merida.css"
));

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Pawn => "pawn",
        Role::Knight => "knight",
        Role::Bishop => "bishop",
        Role::Rook => "rook",
        Role::Queen => "queen",
        Role::King => "king",
    }
}

fn color_name(color: Color) -> &'static str {
    match color {
        Color::White => "white",
        Color::Black => "black",
    }
}

/// Returns the `AssetSource` path for a piece in the bundled default Merida set.
pub fn piece_asset_path(piece: Piece) -> SharedString {
    piece_set_asset_path("merida", false, piece)
}

/// Returns the `AssetSource` path for a piece in any 2D or 3D set.
pub fn piece_set_asset_path(set: &str, is_3d: bool, piece: Piece) -> SharedString {
    let dir = if is_3d { "pieces-3d" } else { "pieces" };
    SharedString::from(format!(
        "{dir}/{set}/{}.{}.svg",
        role_name(piece.role),
        color_name(piece.color)
    ))
}

/// Returns the `AssetSource` path for any 2D or 3D board file.
pub fn board_asset_path(file: &str, is_3d: bool) -> SharedString {
    let dir = if is_3d { "board-3d" } else { "board" };
    SharedString::from(format!("{dir}/{file}"))
}

/// Option-returning adapter for `ui::board::TablePieceProvider::from_lookup`.
pub fn piece_asset_path_opt(piece: Piece) -> Option<SharedString> {
    Some(piece_asset_path(piece))
}

/// Builds a `TablePieceProvider` for any named 2D/3D piece set.
pub fn piece_provider_for_set(set: &str, is_3d: bool) -> ui::board::TablePieceProvider {
    if set == "merida" && !is_3d {
        return ui::board::TablePieceProvider::from_lookup(piece_asset_path_opt);
    }
    let set = set.to_owned();
    ui::board::TablePieceProvider::from_lookup(move |piece| {
        Some(piece_set_asset_path(&set, is_3d, piece))
    })
}

fn is_safe_relative(rel: &str) -> bool {
    let path = Path::new(rel);
    !rel.is_empty()
        && !path.is_absolute()
        && path
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

fn candidate_public_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            roots.push(dir.join("public"));
            roots.push(dir.join("resources/public"));
            roots.push(dir.join("../share/chess/public"));
            roots.push(dir.join("../lib/chess/public"));
            roots.push(dir.join("../Resources/public"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd.join("public"));
    }
    roots.push(PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../public"
    )));
    roots
}

fn read_public_file(rel: &str) -> Option<Vec<u8>> {
    if !is_safe_relative(rel) {
        return None;
    }
    for root in candidate_public_roots() {
        let candidate = root.join(rel);
        if candidate.is_file() {
            if let Ok(bytes) = std::fs::read(&candidate) {
                return Some(bytes);
            }
        }
    }
    None
}

/// Decodes `.role.color {background-image:url('data:image/...;base64,...')}` from a piece CSS.
fn decode_piece_svg_from_css(css: &str, selector: &str) -> Option<Vec<u8>> {
    let needle = format!(".{selector}");
    let mut pos = 0usize;
    while let Some(found) = css[pos..].find(&needle) {
        let abs = pos + found;
        let after = &css[abs + needle.len()..];
        if let Some(brace) = after.find('{') {
            let block_start = &after[brace..];
            if let Some(end_brace) = block_start.find('}') {
                let block = &block_start[..end_brace];
                if let Some(b64_marker) = block.find("base64,") {
                    let data = &block[b64_marker + "base64,".len()..];
                    let data_end = data
                        .find(['\'', '"', ')'])
                        .unwrap_or(data.len());
                    return decode_base64(&data[..data_end])
                        .map(upscale_svg_intrinsic_size);
                }
            }
        }
        pos = abs + needle.len();
    }
    None
}

/// Ensures piece SVGs rasterize cleanly in GPUI/resvg instead of using tiny
/// intrinsic sizes like `50mm` or `45px`. Preserves `viewBox` unchanged.
fn upscale_svg_intrinsic_size(bytes: Vec<u8>) -> Vec<u8> {
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return bytes;
    };
    let Some(svg_start) = text.find("<svg") else {
        return bytes;
    };
    let Some(rel_end) = text[svg_start..].find('>') else {
        return bytes;
    };
    let open_end = svg_start + rel_end;
    let tag = &text[svg_start..open_end];
    if !tag.contains("viewBox") {
        return bytes;
    }
    let rewritten = rewrite_svg_dim(tag, "width", "512");
    let rewritten = rewrite_svg_dim(&rewritten, "height", "512");
    if rewritten == tag {
        return bytes;
    }
    let mut out = String::with_capacity(text.len() + 16);
    out.push_str(&text[..svg_start]);
    out.push_str(&rewritten);
    out.push_str(&text[open_end..]);
    out.into_bytes()
}

fn rewrite_svg_dim(tag: &str, attr: &str, value: &str) -> String {
    let needle = format!(" {attr}=\"");
    let Some(pos) = tag.find(&needle) else {
        return tag.to_owned();
    };
    let val_start = pos + needle.len();
    let Some(val_rel_end) = tag[val_start..].find('"') else {
        return tag.to_owned();
    };
    let val_end = val_start + val_rel_end;
    let mut out = String::with_capacity(tag.len() + value.len());
    out.push_str(&tag[..val_start]);
    out.push_str(value);
    out.push_str(&tag[val_end..]);
    out
}

fn decode_merida_svg(selector: &str) -> Option<Vec<u8>> {
    decode_piece_svg_from_css(MERIDA_CSS, selector)
}

fn load_piece_from_dir(dir: &str, rest: &str) -> Option<Vec<u8>> {
    let (set, file) = rest.split_once('/')?;
    let selector = file
        .strip_suffix(".svg")
        .or_else(|| file.strip_suffix(".png"))?;
    if !is_safe_relative(set) || selector.contains('/') {
        return None;
    }
    let css_rel = format!("{dir}/{set}.css");
    if let Some(bytes) = read_public_file(&css_rel) {
        if let Ok(css) = std::str::from_utf8(&bytes) {
            if let Some(decoded) = decode_piece_svg_from_css(css, selector) {
                return Some(decoded);
            }
        }
    }
    if dir == "pieces" && set == "merida" {
        return decode_merida_svg(selector);
    }
    None
}

/// Lists all available 2D or 3D piece-set IDs (`*.css` stems under `public/pieces(-3d)`).
pub fn list_piece_sets(is_3d: bool) -> Vec<String> {
    let dir = if is_3d { "pieces-3d" } else { "pieces" };
    let mut sets = Vec::new();
    for root in candidate_public_roots() {
        let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("css") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    if !sets.iter().any(|s| s == stem) {
                        sets.push(stem.to_owned());
                    }
                }
            }
        }
        if !sets.is_empty() {
            break;
        }
    }
    if sets.is_empty() && !is_3d {
        sets.push("merida".to_owned());
    }
    sets.sort();
    sets
}

/// Lists all available 2D or 3D board image filenames (excluding thumbnails).
pub fn list_board_images(is_3d: bool) -> Vec<String> {
    let dir = if is_3d { "board-3d" } else { "board" };
    let mut boards = Vec::new();
    for root in candidate_public_roots() {
        let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name.contains(".thumbnail.") {
                continue;
            }
            if !boards.iter().any(|b| b == name) {
                boards.push(name.to_owned());
            }
        }
        if !boards.is_empty() {
            break;
        }
    }
    if boards.is_empty() && !is_3d {
        boards.push("aero-blue.svg".to_owned());
    }
    boards.sort();
    boards
}

/// Minimal standard base64 decoder (zero extra crate dependencies).
fn decode_base64(input: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for chunk in clean.chunks(4) {
        if chunk.len() < 2 {
            break;
        }
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk.len() > 2 && chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk.len() > 3 && chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Some(out)
}

pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        if let Some(rest) = path.strip_prefix("pieces/") {
            return Ok(load_piece_from_dir("pieces", rest).map(Cow::Owned));
        }
        if let Some(rest) = path.strip_prefix("pieces-3d/") {
            return Ok(load_piece_from_dir("pieces-3d", rest).map(Cow::Owned));
        }
        if let Some(rest) = path.strip_prefix("custom-pieces/") {
            if is_safe_relative(rest) {
                if let Ok(paths) = platform::paths::AppPaths::resolve(crate::shell_model::APP_IDENTIFIER) {
                    let candidate = paths.dirs.app_data.join("piece-sets").join(rest);
                    if candidate.is_file() {
                        if let Ok(bytes) = std::fs::read(&candidate) {
                            return Ok(Some(Cow::Owned(bytes)));
                        }
                    }
                }
            }
            return Ok(None);
        }
        if path.starts_with("board/")
            || path.starts_with("board-3d/")
            || path.starts_with("board-textures/")
            || path.starts_with("ribbon-icons/")
        {
            if path == DEFAULT_BOARD_ASSET {
                return Ok(Some(Cow::Borrowed(AERO_BLUE_BOARD_SVG)));
            }
            return Ok(read_public_file(path).map(Cow::Owned));
        }
        Ok(match path {
            LOGO_ASSET | "logo.png" => Some(Cow::Borrowed(LOGO_PNG)),
            "icons/icon.png" => Some(Cow::Borrowed(APP_ICON_128_2X_PNG)),
            "icons/32x32.png" => Some(Cow::Borrowed(APP_ICON_32_PNG)),
            _ => None,
        })
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        let mut all = vec![
            LOGO_ASSET.to_owned(),
            DEFAULT_BOARD_ASSET.to_owned(),
            "icons/icon.png".to_owned(),
            "icons/32x32.png".to_owned(),
        ];
        for color in ["white", "black"] {
            for role in ["pawn", "knight", "bishop", "rook", "queen", "king"] {
                all.push(format!("pieces/merida/{role}.{color}.svg"));
            }
        }
        for root in candidate_public_roots() {
            let Ok(entries) = std::fs::read_dir(root.join("ribbon-icons")) else {
                continue;
            };
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    let item = format!("ribbon-icons/{name}");
                    if !all.contains(&item) {
                        all.push(item);
                    }
                }
            }
        }
        Ok(all
            .into_iter()
            .filter(|item| item.starts_with(path))
            .map(SharedString::from)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_repository_assets_are_embedded() {
        assert!(!LOGO_PNG.is_empty());
        assert!(!APP_ICON_128_2X_PNG.is_empty());
        assert!(!APP_ICON_32_PNG.is_empty());
        assert!(!AERO_BLUE_BOARD_SVG.is_empty());
        assert!(LOGO_ASSET.ends_with("logo.png"));
        let wp = decode_merida_svg("pawn.white").expect("merida white pawn");
        assert!(wp.starts_with(b"<svg"));
    }

    #[test]
    fn rejects_path_traversal() {
        assert!(!is_safe_relative("../Cargo.toml"));
        assert!(!is_safe_relative("/etc/passwd"));
        assert!(is_safe_relative("board/aero-blue.svg"));
    }

    #[test]
    fn ribbon_icons_resolve_from_public() {
        let bytes = AppAssets
            .load("ribbon-icons/new-game.svg")
            .expect("asset lookup")
            .expect("embedded public ribbon icon");
        assert!(bytes.starts_with(b"<svg"));
        assert!(AppAssets.load("ribbon-icons/../Cargo.toml").unwrap().is_none());
    }
}
