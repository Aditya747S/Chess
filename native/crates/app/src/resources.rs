//! Resource path resolution for packaged and development builds.
//!
//! Bundled/read-only resources (fonts, icons, sound, openings, engine
//! manifests/binaries, the AIX DuckDB extension) may live next to the
//! executable in a packaged build, under a `resources/` or `share/chess/`
//! prefix, or in the source tree during development. Every lookup probes real
//! candidate paths and returns the first one that exists; nothing is guessed.

use std::path::{Path, PathBuf};

use crate::shell_model::APP_IDENTIFIER;

/// A resolved bundle of resource roots. Fields are `None` when no existing
/// candidate was found; callers fall back to system defaults or app-data dirs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResourcePaths {
    /// Directory containing font files (`.ttf`/`.otf`) to register.
    pub fonts_dir: Option<PathBuf>,
    /// Directory containing app icons.
    pub icons_dir: Option<PathBuf>,
    /// Directory containing sound packs (e.g. `standard/`, `sfx/`).
    pub sound_dir: Option<PathBuf>,
    /// Directory containing bundled opening data/books.
    pub openings_dir: Option<PathBuf>,
    /// Directory containing bundled repertoire PGN files and manifest.
    pub repertoires_dir: Option<PathBuf>,
    /// Directory containing bundled training assets (`public/training`).
    pub training_dir: Option<PathBuf>,
    /// Directory containing bundled engine manifests/binaries.
    pub engines_dir: Option<PathBuf>,
    /// Directory containing bundled tablebase/vision assets.
    pub vision_dir: Option<PathBuf>,
    /// Directory containing bundled Gaviota tablebases.
    pub gaviota_dir: Option<PathBuf>,
    /// Path to the AIX DuckDB extension (`.duckdb_extension`).
    pub aix_extension: Option<PathBuf>,
}

impl ResourcePaths {
    /// Resolves resource roots using the current executable location and,
    /// when running from a source checkout, the workspace source paths.
    pub fn discover() -> Self {
        let exe = std::env::current_exe().ok();
        let exe_dir = exe
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        let cwd = std::env::current_dir().ok();
        Self::resolve(exe_dir.as_deref(), cwd.as_deref())
    }

    /// Pure resolver used by `discover()`; takes explicit base directories so
    /// callers can test or override probing without touching process globals.
    pub fn resolve(exe_dir: Option<&Path>, cwd: Option<&Path>) -> Self {
        let mut roots = Vec::new();
        if let Some(exe_dir) = exe_dir {
            push_unique(&mut roots, exe_dir.to_path_buf());
            push_unique(&mut roots, exe_dir.join("resources"));
            // Linux installs: <prefix>/bin/chess -> <prefix>/share/chess/
            push_unique(&mut roots, exe_dir.join("../share/chess"));
            push_unique(&mut roots, exe_dir.join("../share").join(APP_IDENTIFIER));
            // Flatpak: /app/bin/chess -> /app/lib/chess/
            push_unique(&mut roots, exe_dir.join("../lib/chess"));
            push_unique(&mut roots, exe_dir.join("../lib").join(APP_IDENTIFIER));
            // macOS bundle: Contents/MacOS/chess -> Contents/Resources/
            push_unique(&mut roots, exe_dir.join("../Resources"));
        }
        if let Some(cwd) = cwd {
            // Dev/source checkout roots (only real existing paths are returned).
            push_unique(&mut roots, cwd.to_path_buf());
            push_unique(&mut roots, cwd.join("src-tauri"));
        }

        Self {
            fonts_dir: first_existing_dir(&roots, &["fonts", "assets/fonts"]),
            icons_dir: first_existing_dir(
                &roots,
                &["icons", "src-tauri/icons", "public/icons", "assets/icons"],
            ),
            sound_dir: first_existing_dir(
                &roots,
                &["sound", "assets/sound", "resources/sound", "src-tauri/resources/sound"],
            ),
            openings_dir: first_existing_dir(
                &roots,
                &[
                    "openings",
                    "resources/openings",
                    "src-tauri/resources/openings",
                ],
            ),
            repertoires_dir: first_existing_dir(
                &roots,
                &[
                    "public/repertoires",
                    "repertoires",
                    "resources/repertoires",
                    "src-tauri/resources/repertoires",
                ],
            ),
            training_dir: first_existing_dir(
                &roots,
                &["public/training", "training", "resources/training"],
            ),
            engines_dir: first_existing_dir(
                &roots,
                &["engines", "resources/engines", "src-tauri/resources/engines"],
            ),
            vision_dir: first_existing_dir(
                &roots,
                &["vision", "resources/vision", "src-tauri/resources/vision"],
            ),
            gaviota_dir: first_existing_dir(
                &roots,
                &["gaviota", "resources/gaviota", "src-tauri/resources/gaviota"],
            ),
            aix_extension: first_existing_file(
                &roots,
                &[
                    "aixchess.duckdb_extension",
                    "resources/aixchess.duckdb_extension",
                ],
            ),
        }
    }

    /// Returns font files (`.ttf`/`.otf`) found in the resolved fonts dir.
    pub fn font_files(&self) -> Vec<PathBuf> {
        let Some(dir) = &self.fonts_dir else {
            return Vec::new();
        };
        let mut files = Vec::new();
        let Ok(entries) = std::fs::read_dir(dir) else {
            return files;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_font = path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ttf") || ext.eq_ignore_ascii_case("otf"));
            if is_font && path.is_file() {
                files.push(path);
            }
        }
        files.sort();
        files
    }

    /// Returns the first existing app icon file from the resolved icons dir.
    pub fn app_icon_file(&self) -> Option<PathBuf> {
        let dir = self.icons_dir.as_ref()?;
        for name in ["icon.png", "128x128@2x.png", "32x32.png", "logo.png"] {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }

    /// Resolved AIX extension path (if bundled).
    pub fn aix_extension_path(&self) -> Option<&Path> {
        self.aix_extension.as_deref()
    }

    /// Bundled opening training book path (`opening-training-book.pgn`).
    pub fn opening_training_book(&self) -> Option<PathBuf> {
        let path = self.openings_dir.as_ref()?.join("opening-training-book.pgn");
        path.is_file().then_some(path)
    }

    /// Bundled repertoire manifest path.
    pub fn repertoire_manifest(&self) -> Option<PathBuf> {
        let path = self.repertoires_dir.as_ref()?.join("manifest.json");
        path.is_file().then_some(path)
    }

    /// Vision model directory when weights are present.
    pub fn vision_model_dir(&self) -> Option<PathBuf> {
        let dir = self.vision_dir.clone()?;
        let has_weights = std::fs::read_dir(&dir).ok().is_some_and(|entries| {
            entries.flatten().any(|entry| {
                entry
                    .path()
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("safetensors"))
            })
        });
        has_weights.then_some(dir)
    }

    /// Gaviota directory when at least one `.gtb` file is present.
    pub fn gaviota_tablebase_dir(&self) -> Option<PathBuf> {
        let dir = self.gaviota_dir.clone()?;
        let has_table = std::fs::read_dir(&dir).ok().is_some_and(|entries| {
            entries.flatten().any(|entry| {
                entry
                    .path()
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("gtb") || ext.eq_ignore_ascii_case("cp4"))
            })
        });
        has_table.then_some(dir)
    }
}

fn push_unique(roots: &mut Vec<PathBuf>, path: PathBuf) {
    if !roots.iter().any(|existing| existing == &path) {
        roots.push(path);
    }
}

fn first_existing_dir(roots: &[PathBuf], relatives: &[&str]) -> Option<PathBuf> {
    for root in roots {
        for rel in relatives {
            let candidate = root.join(rel);
            if candidate.is_dir() {
                return Some(candidate);
            }
        }
    }
    None
}

fn first_existing_file(roots: &[PathBuf], relatives: &[&str]) -> Option<PathBuf> {
    for root in roots {
        for rel in relatives {
            let candidate = root.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}
