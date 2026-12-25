//! Embedded application assets from the current repository (no invented art).
//!
//! GPUI loads images through its `AssetSource`; the primary logo is the
//! existing `public/logo.png`, and the window/application icons are the
//! existing `src-tauri/icons/*` files used by the Tauri baseline. Bundled
//! fonts are resolved separately by `resources::ResourcePaths` when present.

use std::borrow::Cow;

use gpui::{AssetSource, SharedString};

/// Asset path used by `img(...)` in the shell (matches the old `public/logo.png`).
pub const LOGO_ASSET: &str = "icons/logo.png";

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

pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        Ok(match path {
            LOGO_ASSET | "logo.png" => Some(Cow::Borrowed(LOGO_PNG)),
            "icons/icon.png" => Some(Cow::Borrowed(APP_ICON_128_2X_PNG)),
            "icons/32x32.png" => Some(Cow::Borrowed(APP_ICON_32_PNG)),
            _ => None,
        })
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        let all = [LOGO_ASSET, "icons/icon.png", "icons/32x32.png"];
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
        assert!(LOGO_ASSET.ends_with("logo.png"));
    }
}
