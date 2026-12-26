//! Board/piece asset catalogs and custom piece set helpers ported from
//! `src/utils/boardAssets.ts` and `src/utils/customPieceSets.ts`.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const BOARD_IMAGES_2D: [&str; 28] = [
    "aero-blue.svg",
    "blue.png",
    "blue2.jpg",
    "blue3.jpg",
    "blue4.svg",
    "blue-marble.jpg",
    "canvas2.jpg",
    "wood.jpg",
    "wood2.jpg",
    "wood3.jpg",
    "wood4.jpg",
    "maple.jpg",
    "maple2.jpg",
    "leather.jpg",
    "green.png",
    "brown.png",
    "pink-pyramid.png",
    "marble.jpg",
    "green-plastic.png",
    "grey.jpg",
    "metal.jpg",
    "olive.jpg",
    "newspaper.svg",
    "purple.png",
    "purple-diag.png",
    "ic.png",
    "horsey.jpg",
    "gray.svg",
];

pub const BOARD_IMAGES_3D: [&str; 20] = [
    "Black-White-Aluminium.png",
    "Brushed-Aluminium.png",
    "China-Blue.png",
    "China-Green.png",
    "China-Grey.png",
    "China-Scarlet.png",
    "China-Yellow.png",
    "Classic-Blue.png",
    "Glass.png",
    "Gold-Silver.png",
    "Green-Glass.png",
    "Jade.png",
    "Light-Wood.png",
    "Marble.png",
    "Power-Coated.png",
    "Purple-Black.png",
    "Rosewood.png",
    "Wax.png",
    "Wood-Glass.png",
    "Woodi.png",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PieceSetOption {
    pub label: &'static str,
    pub value: &'static str,
}

pub const PIECE_SETS_2D: [PieceSetOption; 32] = [
    PieceSetOption { label: "Alpha", value: "alpha" },
    PieceSetOption { label: "Anarcandy", value: "anarcandy" },
    PieceSetOption { label: "Blindfold", value: "blindfold" },
    PieceSetOption { label: "California", value: "california" },
    PieceSetOption { label: "Cardinal", value: "cardinal" },
    PieceSetOption { label: "Cburnett", value: "cburnett" },
    PieceSetOption { label: "Chess7", value: "chess7" },
    PieceSetOption { label: "Chessnut", value: "chessnut" },
    PieceSetOption { label: "Companion", value: "companion" },
    PieceSetOption { label: "Disguised", value: "disguised" },
    PieceSetOption { label: "Dubrovny", value: "dubrovny" },
    PieceSetOption { label: "Fantasy", value: "fantasy" },
    PieceSetOption { label: "Fresca", value: "fresca" },
    PieceSetOption { label: "Gioco", value: "gioco" },
    PieceSetOption { label: "Governor", value: "governor" },
    PieceSetOption { label: "Horsey", value: "horsey" },
    PieceSetOption { label: "ICpieces", value: "icpieces" },
    PieceSetOption { label: "Kiwen Suwi", value: "kiwen-suwi" },
    PieceSetOption { label: "Kosal", value: "kosal" },
    PieceSetOption { label: "Leipzig", value: "leipzig" },
    PieceSetOption { label: "Letter", value: "letter" },
    PieceSetOption { label: "Libra", value: "libra" },
    PieceSetOption { label: "Maestro", value: "maestro" },
    PieceSetOption { label: "Merida", value: "merida" },
    PieceSetOption { label: "Pirouetti", value: "pirouetti" },
    PieceSetOption { label: "Pixel", value: "pixel" },
    PieceSetOption { label: "Reillycraig", value: "reillycraig" },
    PieceSetOption { label: "Riohacha", value: "riohacha" },
    PieceSetOption { label: "Shapes", value: "shapes" },
    PieceSetOption { label: "Spatial", value: "spatial" },
    PieceSetOption { label: "Staunty", value: "staunty" },
    PieceSetOption { label: "Tatiana", value: "tatiana" },
];

pub const PIECE_SETS_3D: [PieceSetOption; 11] = [
    PieceSetOption { label: "Basic", value: "Basic" },
    PieceSetOption { label: "CubesAndPi", value: "CubesAndPi" },
    PieceSetOption { label: "Experimental", value: "Experimental" },
    PieceSetOption { label: "Glass", value: "Glass" },
    PieceSetOption { label: "Metal", value: "Metal" },
    PieceSetOption { label: "ModernJade", value: "ModernJade" },
    PieceSetOption { label: "ModernWood", value: "ModernWood" },
    PieceSetOption { label: "RedVBlue", value: "RedVBlue" },
    PieceSetOption { label: "Staunton", value: "Staunton" },
    PieceSetOption { label: "Trimmed", value: "Trimmed" },
    PieceSetOption { label: "Wood", value: "Wood" },
];

pub const PIECE_SET_STORAGE_KEY: &str = "piece-set-v3";
pub const BOARD_IMAGE_STORAGE_KEY: &str = "board-image-v3";
pub const CUSTOM_PIECE_SETS_STORAGE_KEY: &str = "custom-piece-sets";
pub const IS_3D_STORAGE_KEY: &str = "is-3d";
pub const DEFAULT_PIECE_SET: &str = "merida";
pub const DEFAULT_BOARD_IMAGE: &str = "aero-blue.svg";
pub const BOARD_2D_DIR: &str = "/board";
pub const BOARD_3D_DIR: &str = "/board-3d";
pub const PIECES_2D_DIR: &str = "/pieces";
pub const PIECES_3D_DIR: &str = "/pieces-3d";

pub fn normalize_board_image(board: Option<&str>, is_3d: bool) -> String {
    let images: &[&str] = if is_3d {
        BOARD_IMAGES_3D.as_slice()
    } else {
        BOARD_IMAGES_2D.as_slice()
    };
    if let Some(board) = board
        && images.contains(&board)
    {
        return board.to_owned();
    }
    if is_3d {
        "Classic-Blue.png".to_owned()
    } else {
        DEFAULT_BOARD_IMAGE.to_owned()
    }
}

/// Web asset path for the selected board image (`/board/...` or
/// `/board-3d/...`), matching `Chessground.tsx`/`BoardSelect.tsx`.
pub fn board_image_path(board: Option<&str>, is_3d: bool) -> String {
    let dir = if is_3d { BOARD_3D_DIR } else { BOARD_2D_DIR };
    format!("{dir}/{}", normalize_board_image(board, is_3d))
}

/// Web stylesheet path for the selected piece set, matching `App.tsx` and
/// `BoardGalleries.tsx`.
pub fn piece_stylesheet_path(piece_set: Option<&str>, is_3d: bool) -> String {
    let dir = if is_3d { PIECES_3D_DIR } else { PIECES_2D_DIR };
    format!("{dir}/{}.css", normalize_piece_set(piece_set, is_3d))
}

pub fn normalize_piece_set(piece_set: Option<&str>, is_3d: bool) -> String {
    if !is_3d
        && let Some(value) = piece_set
        && is_custom_piece_set_id(Some(value))
    {
        return value.to_owned();
    }
    if let Some(value) = piece_set {
        let valid = if is_3d {
            PIECE_SETS_3D.iter().any(|p| p.value == value)
        } else {
            PIECE_SETS_2D.iter().any(|p| p.value == value)
        };
        if valid {
            return value.to_owned();
        }
    }
    if is_3d {
        "Staunton".to_owned()
    } else {
        DEFAULT_PIECE_SET.to_owned()
    }
}

pub const CUSTOM_PIECE_PREFIX: &str = "custom-";
pub const CUSTOM_PIECE_COLORS: [&str; 2] = ["white", "black"];
pub const CUSTOM_PIECE_ROLES: [&str; 6] = ["pawn", "knight", "bishop", "rook", "queen", "king"];

pub const ALL_CUSTOM_PIECE_KEYS: [&str; 12] = [
    "white-pawn",
    "white-knight",
    "white-bishop",
    "white-rook",
    "white-queen",
    "white-king",
    "black-pawn",
    "black-knight",
    "black-bishop",
    "black-rook",
    "black-queen",
    "black-king",
];

/// localStorage safety margin used by `CustomPieceSetModal.tsx`.
pub const MAX_CUSTOM_PIECE_SET_CHARS: usize = 3_500_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomPieceSet {
    pub id: String,
    pub name: String,
    pub images: BTreeMap<String, String>,
    pub created_at: i64,
}

pub type CustomPieceImages = BTreeMap<String, String>;

static ID_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Generates a `custom-<uuid>` id. The value only needs to be unique for local
/// stored piece designs; it is not used as a security token.
pub fn new_custom_piece_set_id() -> String {
    // shortcut: time+counter UUID-shaped id is not cryptographic; replace with
    // a CSPRNG UUID if piece-set ids ever leave the local profile.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0);
    let counter = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    let a = (nanos ^ counter.rotate_left(17)) as u32;
    let b = (nanos >> 32) as u16;
    let c = 0x4000u16 | ((counter as u16) & 0x0fff);
    let d = 0x8000u16 | (((nanos >> 16) as u16) & 0x3fff);
    let e = ((nanos.rotate_left(23) ^ counter.wrapping_mul(0x9e37_79b9_7f4a_7c15)) as u64) & 0xffff_ffff_ffff;
    format!("{CUSTOM_PIECE_PREFIX}{a:08x}-{b:04x}-{c:04x}-{d:04x}-{e:012x}")
}

pub fn is_custom_piece_set_id(value: Option<&str>) -> bool {
    value.is_some_and(|value| value.starts_with(CUSTOM_PIECE_PREFIX))
}

pub fn missing_custom_pieces(images: &CustomPieceImages) -> Vec<&'static str> {
    ALL_CUSTOM_PIECE_KEYS
        .into_iter()
        .filter(|key| images.get(*key).is_none_or(|value| value.is_empty()))
        .collect()
}

/// Stylesheet for a custom set. Matches the shape of the bundled piece CSS:
/// the board renders pieces as `class="color role"`.
pub fn custom_piece_set_css(set: &CustomPieceSet) -> String {
    ALL_CUSTOM_PIECE_KEYS
        .into_iter()
        .filter_map(|key| {
            let url = set.images.get(key)?;
            if url.is_empty() {
                return None;
            }
            let (color, role) = key.split_once('-')?;
            Some(format!(".{role}.{color} {{ background-image: url('{url}'); }}"))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Role -> image for the hover preview, preferring the white pieces.
pub fn custom_piece_preview(images: &CustomPieceImages) -> BTreeMap<String, String> {
    let mut preview = BTreeMap::new();
    for role in CUSTOM_PIECE_ROLES {
        let white = format!("white-{role}");
        let black = format!("black-{role}");
        let url = match images.get(&white) {
            Some(value) => Some(value),
            None => images.get(&black),
        };
        if let Some(url) = url
            && !url.is_empty()
        {
            preview.insert(role.to_owned(), url.clone());
        }
    }
    preview
}

fn color_word(token: &str) -> Option<&'static str> {
    match token {
        "white" | "w" => Some("white"),
        "black" | "b" => Some("black"),
        _ => None,
    }
}

fn role_word(token: &str) -> Option<&'static str> {
    match token {
        "pawn" | "p" => Some("pawn"),
        "knight" | "n" => Some("knight"),
        "bishop" | "b" => Some("bishop"),
        "rook" | "r" => Some("rook"),
        "queen" | "q" => Some("queen"),
        "king" | "k" => Some("king"),
        _ => None,
    }
}

const COLOR_WORDS: [(&str, &str); 4] = [
    ("white", "white"),
    ("w", "white"),
    ("black", "black"),
    ("b", "black"),
];

const ROLE_WORDS: [(&str, &str); 12] = [
    ("pawn", "pawn"),
    ("p", "pawn"),
    ("knight", "knight"),
    ("n", "knight"),
    ("bishop", "bishop"),
    ("b", "bishop"),
    ("rook", "rook"),
    ("r", "rook"),
    ("queen", "queen"),
    ("q", "queen"),
    ("king", "king"),
    ("k", "king"),
];

/// Reads a piece from a filename: `wK.svg`, `black-queen.png`,
/// `king_white.svg` and `bq.svg` map to a color/role pair.
pub fn match_custom_piece_file(file_name: &str) -> Option<String> {
    let base = match file_name.rsplit_once('.') {
        Some((stem, ext)) if !ext.is_empty() && !ext.contains('.') => stem,
        _ => file_name,
    }
    .to_ascii_lowercase();
    let tokens: Vec<&str> = base
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect();

    if tokens.len() == 1 && tokens[0].len() == 2 {
        let chars: Vec<char> = tokens[0].chars().collect();
        let color = color_word(&chars[0].to_string());
        let role = role_word(&chars[1].to_string());
        if let (Some(color), Some(role)) = (color, role) {
            return Some(format!("{color}-{role}"));
        }
    }

    let mut color: Option<&'static str> = None;
    let mut role: Option<&'static str> = None;

    for token in &tokens {
        if token.len() < 2 {
            continue;
        }
        if color.is_none()
            && let Some(found) = color_word(token)
        {
            color = Some(found);
        }
        if role.is_none()
            && let Some(found) = role_word(token)
        {
            role = Some(found);
        }
    }
    for token in &tokens {
        if token.len() != 1 {
            continue;
        }
        if color.is_none()
            && let Some(found) = color_word(token)
        {
            color = Some(found);
        } else if role.is_none()
            && let Some(found) = role_word(token)
        {
            role = Some(found);
        }
    }

    if role.is_none() {
        role = ROLE_WORDS
            .iter()
            .find(|entry| entry.0.len() > 1 && base.contains(entry.0))
            .map(|entry| entry.1);
    }
    if color.is_none() {
        color = COLOR_WORDS
            .iter()
            .find(|entry| entry.0.len() > 1 && base.contains(entry.0))
            .map(|entry| entry.1);
    }

    match (color, role) {
        (Some(color), Some(role)) => Some(format!("{color}-{role}")),
        _ => None,
    }
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum CustomPieceSetError {
    #[error("name is required")]
    EmptyName,
    #[error("missing pieces: {0}")]
    MissingPieces(String),
    #[error("custom piece set is too large ({size_mb} MB)")]
    TooLarge { size_mb: String },
}

impl CustomPieceSetError {
    /// Translation key used by `CustomPieceSetModal.tsx`.
    pub fn translation_key(&self) -> Option<&'static str> {
        match self {
            CustomPieceSetError::EmptyName => Some("Common.RequireName"),
            CustomPieceSetError::MissingPieces(_) => Some("Workbench.CustomPieceMissing"),
            CustomPieceSetError::TooLarge { .. } => Some("Workbench.CustomPieceTooLarge"),
        }
    }
}

/// Validates a new custom set and enforces the localStorage size margin.
pub fn validate_custom_piece_set(
    id: String,
    name: &str,
    images: CustomPieceImages,
    created_at: i64,
    existing_sets: &[CustomPieceSet],
) -> std::result::Result<CustomPieceSet, CustomPieceSetError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(CustomPieceSetError::EmptyName);
    }
    let missing = missing_custom_pieces(&images);
    if !missing.is_empty() {
        return Err(CustomPieceSetError::MissingPieces(missing.join(", ")));
    }
    let set = CustomPieceSet {
        id,
        name: name.to_owned(),
        images,
        created_at,
    };
    let mut next = existing_sets.to_vec();
    next.push(set.clone());
    let serialized = serde_json::to_string(&next).unwrap_or_default();
    if serialized.len() > MAX_CUSTOM_PIECE_SET_CHARS {
        let size_mb = format!("{:.1}", serialized.len() as f64 / 1024.0 / 1024.0);
        return Err(CustomPieceSetError::TooLarge { size_mb });
    }
    Ok(set)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_asset_normalization_matches_source() {
        assert_eq!(normalize_board_image(Some("aero-blue.svg"), true), "Classic-Blue.png");
        assert_eq!(normalize_piece_set(Some("merida"), true), "Staunton");
        assert_eq!(normalize_board_image(Some("Jade.png"), false), "aero-blue.svg");
        assert_eq!(normalize_piece_set(Some("Basic"), false), "merida");
        assert_eq!(normalize_board_image(Some("Jade.png"), true), "Jade.png");
        assert_eq!(normalize_piece_set(Some("Wood"), true), "Wood");
        assert_eq!(normalize_board_image(Some("wood3.jpg"), false), "wood3.jpg");
        assert_eq!(normalize_piece_set(Some("staunty"), false), "staunty");
        assert_eq!(normalize_piece_set(Some("custom-abc"), false), "custom-abc");
        assert_eq!(normalize_piece_set(Some("custom-abc"), true), "Staunton");
        assert_eq!(normalize_board_image(None, false), "aero-blue.svg");
        assert_eq!(board_image_path(Some("Jade.png"), true), "/board-3d/Jade.png");
        assert_eq!(board_image_path(Some("aero-blue.svg"), true), "/board-3d/Classic-Blue.png");
        assert_eq!(piece_stylesheet_path(Some("merida"), false), "/pieces/merida.css");
        assert_eq!(piece_stylesheet_path(Some("Basic"), true), "/pieces-3d/Staunton.css");
    }

    #[test]
    fn custom_piece_filenames_and_css_match_source() {
        assert_eq!(match_custom_piece_file("wK.svg").as_deref(), Some("white-king"));
        assert_eq!(match_custom_piece_file("black-queen.png").as_deref(), Some("black-queen"));
        assert_eq!(match_custom_piece_file("king_white.svg").as_deref(), Some("white-king"));
        assert_eq!(match_custom_piece_file("bishop-black.svg").as_deref(), Some("black-bishop"));
        assert_eq!(match_custom_piece_file("bq.svg").as_deref(), Some("black-queen"));
        assert_eq!(match_custom_piece_file("queenwhite.png").as_deref(), Some("white-queen"));
        assert_eq!(match_custom_piece_file("logo.png"), None);

        let mut images = CustomPieceImages::new();
        images.insert("white-king".to_owned(), "data:image/svg+xml,a".to_owned());
        assert_eq!(missing_custom_pieces(&images).len(), 11);
        let set = CustomPieceSet {
            id: "custom-1".to_owned(),
            name: "Test".to_owned(),
            images,
            created_at: 0,
        };
        assert_eq!(
            custom_piece_set_css(&set),
            ".king.white { background-image: url('data:image/svg+xml,a'); }"
        );
        assert_eq!(custom_piece_preview(&set.images).get("king").map(String::as_str), Some("data:image/svg+xml,a"));
        assert!(is_custom_piece_set_id(Some("custom-x")));
        assert!(new_custom_piece_set_id().starts_with("custom-"));
        let json = serde_json::to_string(&set).unwrap();
        assert!(json.contains("\"createdAt\""));
        assert!(json.contains("\"white-king\""));
        assert_eq!(serde_json::from_str::<CustomPieceSet>(&json).unwrap(), set);
        let mut full = CustomPieceImages::new();
        for key in ALL_CUSTOM_PIECE_KEYS {
            full.insert(key.to_owned(), "data:image/png;base64,x".to_owned());
        }
        assert!(validate_custom_piece_set(
            "custom-1".to_owned(),
            "My set",
            full.clone(),
            5,
            &[],
        )
        .is_ok());
        assert!(matches!(
            validate_custom_piece_set("custom-2".to_owned(), "  ", full.clone(), 5, &[]),
            Err(CustomPieceSetError::EmptyName)
        ));
        assert!(matches!(
            validate_custom_piece_set(
                "custom-3".to_owned(),
                "set",
                CustomPieceImages::new(),
                5,
                &[]
            ),
            Err(CustomPieceSetError::MissingPieces(_))
        ));
    }
}
