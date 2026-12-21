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
    /// The system package manager delivers updates (.deb, .rpm, distro package).
    PackageManager,
}

#[tauri::command]
#[specta::specta]
pub fn update_channel() -> UpdateChannel {
    platform_channel()
}

#[cfg(target_os = "windows")]
fn platform_channel() -> UpdateChannel {
    // MSIX installs live under WindowsApps; the Microsoft Store owns their updates.
    let is_msix = std::env::current_exe()
        .map(|path| {
            path.to_string_lossy()
                .to_lowercase()
                .contains(r"\program files\windowsapps\")
        })
        .unwrap_or(false);
    if is_msix {
        UpdateChannel::Store
    } else {
        UpdateChannel::SelfManaged
    }
}

#[cfg(target_os = "macos")]
fn platform_channel() -> UpdateChannel {
    // Mac App Store builds carry a receipt and must not update themselves.
    let is_mas = std::env::current_exe()
        .ok()
        .and_then(|exe| {
            exe.parent()?
                .parent()
                .map(|contents| contents.join("_MASReceipt/receipt"))
        })
        .is_some_and(|receipt| receipt.exists());
    if is_mas {
        UpdateChannel::Store
    } else {
        UpdateChannel::SelfManaged
    }
}

#[cfg(target_os = "linux")]
fn platform_channel() -> UpdateChannel {
    if ["FLATPAK_ID", "SNAP", "SNAP_NAME"]
        .iter()
        .any(|key| std::env::var_os(key).is_some())
    {
        UpdateChannel::Store
    } else if std::env::var_os("APPIMAGE").is_some() {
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
