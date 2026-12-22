use serde::{Deserialize, Serialize};
use specta::Type;

/// Where updates for this installation come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateChannel {
    /// The app updates itself through the Tauri updater.
    SelfManaged,
    /// A store delivers updates (Microsoft Store, Mac App Store, Flatpak, Snap).
    Store,
    /// The system package manager delivers updates (.deb, .rpm, Homebrew, distro package).
    PackageManager,
}

/// Explicit channel for installers that leave no detectable marker (e.g. a
/// Microsoft Store .msi/.exe), as an environment variable or a file next to
/// the executable. Values: `store`, `self-managed`, `package-manager`.
const CHANNEL_OVERRIDE: &str = "CHESS_UPDATE_CHANNEL";
const CHANNEL_MARKER: &str = "update-channel";

fn parse_channel(value: &str) -> Option<UpdateChannel> {
    match value.trim().to_ascii_lowercase().as_str() {
        "store" => Some(UpdateChannel::Store),
        "self-managed" | "self" => Some(UpdateChannel::SelfManaged),
        "package-manager" | "package" => Some(UpdateChannel::PackageManager),
        _ => None,
    }
}

fn channel_hint() -> Option<UpdateChannel> {
    let from_env = std::env::var(CHANNEL_OVERRIDE)
        .ok()
        .and_then(|value| parse_channel(&value));
    from_env.or_else(|| {
        let path = std::env::current_exe().ok()?.parent()?.join(CHANNEL_MARKER);
        parse_channel(&std::fs::read_to_string(path).ok()?)
    })
}

#[tauri::command]
#[specta::specta]
pub fn update_channel() -> UpdateChannel {
    channel_hint().unwrap_or_else(platform_channel)
}

#[cfg(target_os = "windows")]
fn platform_channel() -> UpdateChannel {
    // MSIX installs live under a WindowsApps directory (on any drive); the
    // Microsoft Store owns their updates. A Store .msi/.exe has no such marker,
    // so it must ship the CHANNEL_MARKER file.
    let exe = std::env::current_exe()
        .map(|path| path.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if exe.contains(r"\windowsapps\") {
        UpdateChannel::Store
    } else {
        UpdateChannel::SelfManaged
    }
}

#[cfg(target_os = "macos")]
fn platform_channel() -> UpdateChannel {
    let Ok(exe) = std::env::current_exe() else {
        return UpdateChannel::SelfManaged;
    };
    // Resolve /Applications symlinks so Homebrew casks show their Caskroom path.
    let exe = exe.canonicalize().unwrap_or(exe);
    // Mac App Store builds carry a receipt and must not update themselves.
    if exe
        .parent()
        .and_then(|macos| macos.parent())
        .is_some_and(|contents| contents.join("_MASReceipt/receipt").exists())
    {
        return UpdateChannel::Store;
    }
    let path = exe.to_string_lossy();
    if path.contains("/Caskroom/") || path.contains("/Cellar/") {
        return UpdateChannel::PackageManager;
    }
    UpdateChannel::SelfManaged
}

#[cfg(target_os = "linux")]
fn platform_channel() -> UpdateChannel {
    linux_channel(|key| std::env::var(key).ok())
}

#[cfg(target_os = "linux")]
fn linux_channel(get: impl Fn(&str) -> Option<String>) -> UpdateChannel {
    if ["FLATPAK_ID", "SNAP", "SNAP_NAME"]
        .iter()
        .any(|key| get(key).is_some())
    {
        UpdateChannel::Store
    } else if get("APPIMAGE").is_some() {
        // The Tauri updater can only replace an AppImage on Linux.
        UpdateChannel::SelfManaged
    } else {
        UpdateChannel::PackageManager
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn platform_channel() -> UpdateChannel {
    UpdateChannel::Store
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_channel_values() {
        assert_eq!(parse_channel("store"), Some(UpdateChannel::Store));
        assert_eq!(
            parse_channel(" Self-Managed "),
            Some(UpdateChannel::SelfManaged)
        );
        assert_eq!(
            parse_channel("package-manager"),
            Some(UpdateChannel::PackageManager)
        );
        assert_eq!(parse_channel("nightly"), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_prefers_store_then_appimage_then_package_manager() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |key: &str| {
                pairs
                    .iter()
                    .find(|(name, _)| *name == key)
                    .map(|(_, value)| value.to_string())
            }
        };
        assert_eq!(
            linux_channel(env(&[("FLATPAK_ID", "app.chess.desktop")])),
            UpdateChannel::Store
        );
        assert_eq!(
            linux_channel(env(&[("SNAP", "/snap/chess/1")])),
            UpdateChannel::Store
        );
        assert_eq!(
            linux_channel(env(&[("APPIMAGE", "/tmp/Chess.AppImage")])),
            UpdateChannel::SelfManaged
        );
        assert_eq!(linux_channel(env(&[])), UpdateChannel::PackageManager);
    }
}
