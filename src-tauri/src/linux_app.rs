use std::{
    fs,
    path::{Path, PathBuf},
};

const APP_ID: &str = "app.chess";
const APP_NAME: &str = "Chess";
const APP_ICON: &[u8] = include_bytes!("../icons/128x128@2x.png");

/// Wayland compositors match a window to its launcher by the GTK program name.
/// Keep it equal to the desktop entry name, so the window never falls back to
/// the generic "Wayland" icon.
pub fn configure() {
    let (app_id, managed) = identity();
    glib::set_prgname(Some(app_id.as_str()));

    // Flatpak and Snap already install a desktop entry on the host. Writing
    // into their sandbox would not reach it, so only the program name matters.
    if managed {
        return;
    }

    let Some(paths) = IdentityPaths::from_env(&app_id) else {
        return;
    };
    if let Err(err) = paths.write_identity_files(&app_id) {
        log::warn!("Could not install the Linux desktop identity: {err}");
    }
}

fn identity() -> (String, bool) {
    for key in ["FLATPAK_ID", "SNAP_INSTANCE_NAME", "SNAP_NAME"] {
        if let Ok(id) = std::env::var(key) {
            if !id.is_empty() {
                return (id, true);
            }
        }
    }
    (APP_ID.to_string(), false)
}

struct IdentityPaths {
    applications: PathBuf,
    icon: PathBuf,
}

impl IdentityPaths {
    fn from_env(app_id: &str) -> Option<Self> {
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
            })?;
        Some(Self {
            applications: data_home.join("applications"),
            icon: data_home.join("icons").join(format!("{app_id}.png")),
        })
    }

    fn write_identity_files(&self, app_id: &str) -> std::io::Result<()> {
        fs::create_dir_all(&self.applications)?;
        if let Some(parent) = self.icon.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&self.icon, APP_ICON)?;

        let exec = executable();
        let contents = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name={APP_NAME}\n\
             Comment=Chess GUI\n\
             Exec={} %U\n\
             Icon={}\n\
             Terminal=false\n\
             Categories=Game;BoardGame;\n\
             StartupWMClass={app_id}\n\
             NoDisplay={}\n",
            quote_exec(&exec),
            self.icon.display(),
            if std::env::var_os("APPIMAGE").is_some() {
                "false"
            } else {
                "true"
            },
        );

        let desktop = self.applications.join(format!("{app_id}.desktop"));
        if fs::read_to_string(&desktop).ok().as_deref() != Some(contents.as_str()) {
            fs::write(desktop, contents)?;
        }
        Ok(())
    }
}

fn executable() -> PathBuf {
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok())
        .unwrap_or_else(|| PathBuf::from("chess"))
}

fn quote_exec(path: &Path) -> String {
    let escaped = path
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
        .replace('$', "\\$");
    format!("\"{escaped}\"")
}
