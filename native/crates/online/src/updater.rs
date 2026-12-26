//! Update services ported from v0.3.3 `src-tauri/src/updater.rs`,
//! `src/utils/updater.ts`, `src-tauri/tauri.conf.json` updater config and the
//! Tauri updater `latest.json` flow/version comparison.
//!
//! Channel detection matches v0.3.3 `src-tauri/src/updater.rs` (also available
//! in `platform::updater`; copied here so this crate stays self-contained).
//! The Tauri updater plugin (2.14.1) handles minisign signature verification
//! externally; this crate preserves the pubkey/signature and downloads the
//! artifact through the HTTP transport.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::download::{download_file, DownloadProgress, ProgressCallback};
use crate::error::{OnlineError, Service};
use crate::http::{api_headers, CancelToken, DownloadRequest, DownloadSummary, HttpRequest, HttpTransport};
use crate::keys::keys;

/// Where updates for this installation come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateChannel {
    /// The app updates itself through the Tauri updater.
    SelfManaged,
    /// A store delivers updates (Microsoft Store, Mac App Store, Flatpak, Snap).
    Store,
    /// The system package manager delivers updates (.deb, .rpm, Homebrew, distro package).
    PackageManager,
}

/// Explicit channel override env var / marker file next to the executable.
pub const CHANNEL_OVERRIDE: &str = "CHESS_UPDATE_CHANNEL";
pub const CHANNEL_MARKER: &str = "update-channel";

pub fn parse_channel(value: &str) -> Option<UpdateChannel> {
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

pub fn update_channel() -> UpdateChannel {
    channel_hint().unwrap_or_else(platform_channel)
}

#[cfg(target_os = "windows")]
fn platform_channel() -> UpdateChannel {
    let exe = std::env::current_exe()
        .map(|path| path.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    windows_channel_for_exe(&exe)
}

#[cfg(target_os = "macos")]
fn platform_channel() -> UpdateChannel {
    let Ok(exe) = std::env::current_exe() else {
        return UpdateChannel::SelfManaged;
    };
    let exe = exe.canonicalize().unwrap_or(exe);
    let has_mas_receipt = exe
        .parent()
        .and_then(|macos| macos.parent())
        .is_some_and(|contents| contents.join("_MASReceipt/receipt").exists());
    macos_channel_for_exe(&exe.to_string_lossy(), has_mas_receipt)
}

#[cfg(target_os = "linux")]
fn platform_channel() -> UpdateChannel {
    linux_channel_from_env(|key| std::env::var(key).ok())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn platform_channel() -> UpdateChannel {
    UpdateChannel::Store
}

#[cfg(not(any(
    target_os = "windows",
    target_os = "macos",
    target_os = "linux",
    target_os = "android",
    target_os = "ios"
)))]
fn platform_channel() -> UpdateChannel {
    UpdateChannel::SelfManaged
}

/// v0.3.3 `src-tauri/tauri.conf.json` `plugins.updater.endpoints`.
pub const UPDATE_ENDPOINT: &str =
    "https://github.com/Aditya747S/Chess/releases/latest/download/latest.json";
/// v0.3.3 `plugins.updater.pubkey` (minisign public key checked by the Tauri
/// updater plugin; verification itself is external to the app source).
pub const UPDATE_PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDdGNzM0QTM3MDM5Q0UwMkYKUldRdjRKd0ROMHB6ZitUSnhXemU4T205cGlqTmlycG9zeDgwalozenBCSEJPRStCT2FKV3JBUTQK";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdatePlatformArtifact {
    pub signature: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LatestJson {
    pub version: String,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default, rename = "pub_date")]
    pub pub_date: Option<String>,
    #[serde(default)]
    pub platforms: BTreeMap<String, UpdatePlatformArtifact>,
}

/// The subset of `@tauri-apps/plugin-updater`'s `Update` exposed to the UI.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvailableUpdate {
    pub version: String,
    pub current_version: String,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub pub_date: Option<String>,
    pub platform: String,
    pub url: String,
    pub signature: String,
    pub raw_json: String,
}

/// `UpdateCheck` from `src/utils/updater.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum UpdateCheck {
    Available { update: AvailableUpdate },
    None,
    Managed { channel: UpdateChannel },
}

impl UpdateCheck {
    pub fn is_available(&self) -> bool {
        matches!(self, Self::Available { .. })
    }
}

pub trait UpdateChannelExt {
    /// Locale key for the managed-channel message shown by `__root.tsx`
    /// (these two strings were hardcoded in v0.3.3).
    fn managed_message_key(self) -> Option<&'static str>;
}

impl UpdateChannelExt for UpdateChannel {
    fn managed_message_key(self) -> Option<&'static str> {
        match self {
            Self::Store => Some(keys::UPDATE_MANAGED_STORE),
            Self::PackageManager => Some(keys::UPDATE_MANAGED_PACKAGE_MANAGER),
            Self::SelfManaged => None,
        }
    }
}

// --------------------------------------------------------- platform / channel

/// Pure Linux channel detection (`linux_channel` in v0.3.3 updater.rs).
pub fn linux_channel_from_env(get: impl Fn(&str) -> Option<String>) -> UpdateChannel {
    if ["FLATPAK_ID", "SNAP", "SNAP_NAME"]
        .iter()
        .any(|key| get(key).is_some())
    {
        UpdateChannel::Store
    } else if get("APPIMAGE").is_some() {
        UpdateChannel::SelfManaged
    } else {
        UpdateChannel::PackageManager
    }
}

pub fn windows_channel_for_exe(exe_path: &str) -> UpdateChannel {
    if exe_path.to_lowercase().contains(r"\windowsapps\") {
        UpdateChannel::Store
    } else {
        UpdateChannel::SelfManaged
    }
}

pub fn macos_channel_for_exe(exe_path: &str, has_mas_receipt: bool) -> UpdateChannel {
    if has_mas_receipt {
        return UpdateChannel::Store;
    }
    if exe_path.contains("/Caskroom/") || exe_path.contains("/Cellar/") {
        return UpdateChannel::PackageManager;
    }
    UpdateChannel::SelfManaged
}

// --------------------------------------------------------- semver comparison

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub prerelease: Vec<String>,
}

impl SemVer {
    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim().trim_start_matches('v');
        let (core, prerelease_raw) = match raw.split_once('-') {
            Some((core, pre)) => (core, Some(pre.split('+').next().unwrap_or(pre))),
            None => (raw.split('+').next().unwrap_or(raw), None),
        };
        let mut parts = core.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next().unwrap_or("0").parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        let prerelease = prerelease_raw
            .map(|pre| pre.split('.').map(str::to_owned).collect())
            .unwrap_or_default();
        Some(Self {
            major,
            minor,
            patch,
            prerelease,
        })
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.major
            .cmp(&other.major)
            .then(self.minor.cmp(&other.minor))
            .then(self.patch.cmp(&other.patch))
            .then_with(|| {
                use std::cmp::Ordering;
                match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
                    (true, true) => Ordering::Equal,
                    (true, false) => Ordering::Greater,
                    (false, true) => Ordering::Less,
                    (false, false) => {
                        for (a, b) in self.prerelease.iter().zip(&other.prerelease) {
                            let ordering = match (a.parse::<u64>(), b.parse::<u64>()) {
                                (Ok(a), Ok(b)) => a.cmp(&b),
                                (Ok(_), Err(_)) => Ordering::Less,
                                (Err(_), Ok(_)) => Ordering::Greater,
                                (Err(_), Err(_)) => a.cmp(b),
                            };
                            if ordering != Ordering::Equal {
                                return ordering;
                            }
                        }
                        self.prerelease.len().cmp(&other.prerelease.len())
                    }
                }
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// True when `remote` is a newer semantic version than `current`.
pub fn is_newer_version(remote: &str, current: &str) -> Option<bool> {
    let remote = SemVer::parse(remote)?;
    let current = SemVer::parse(current)?;
    Some(remote > current)
}

// ----------------------------------------------------------- platform target

/// Maps the host OS/arch to Tauri's latest.json platform key. Returns aliases
/// in priority order (e.g. darwin-aarch64 then darwin-universal).
pub fn platform_target_key(os: &str, arch: &str) -> String {
    let os = match os {
        "macos" => "darwin",
        "windows" => "windows",
        other => other,
    };
    let arch = match arch {
        "x86_64" | "amd64" => "x86_64",
        "aarch64" | "arm64" => "aarch64",
        other => other,
    };
    format!("{os}-{arch}")
}

pub fn platform_target_aliases(key: &str) -> Vec<String> {
    let mut aliases = vec![key.to_owned()];
    if key.starts_with("darwin-") {
        aliases.push("darwin-universal".to_owned());
    }
    aliases.dedup();
    aliases
}

pub fn select_platform_artifact<'a>(
    latest: &'a LatestJson,
    platform_key: &str,
) -> Option<(&'a str, &'a UpdatePlatformArtifact)> {
    for key in platform_target_aliases(platform_key) {
        if let Some(artifact) = latest.platforms.get(&key) {
            return Some((latest.platforms.get_key_value(&key).unwrap().0.as_str(), artifact));
        }
    }
    None
}

// ------------------------------------------------------------ update check

pub fn latest_json_url() -> &'static str {
    UPDATE_ENDPOINT
}

/// Pure update comparison used by `check_for_update`.
pub fn evaluate_update(
    channel: UpdateChannel,
    latest: &LatestJson,
    current_version: &str,
    platform_key: &str,
    raw_json: &str,
) -> Result<UpdateCheck, OnlineError> {
    if channel != UpdateChannel::SelfManaged {
        return Ok(UpdateCheck::Managed { channel });
    }
    let newer = is_newer_version(&latest.version, current_version).ok_or_else(|| {
        OnlineError::UpdateParse {
            message: format!(
                "invalid version comparison: remote={} current={}",
                latest.version, current_version
            ),
        }
    })?;
    if !newer {
        return Ok(UpdateCheck::None);
    }
    let Some((key, artifact)) = select_platform_artifact(latest, platform_key) else {
        return Err(OnlineError::UpdatePlatformUnsupported {
            platform: platform_key.to_owned(),
        });
    };
    Ok(UpdateCheck::Available {
        update: AvailableUpdate {
            version: latest.version.clone(),
            current_version: current_version.to_owned(),
            notes: latest.notes.clone(),
            pub_date: latest.pub_date.clone(),
            platform: key.to_owned(),
            url: artifact.url.clone(),
            signature: artifact.signature.clone(),
            raw_json: raw_json.to_owned(),
        },
    })
}

/// Port of `checkForUpdate` in `src/utils/updater.ts`: managed installs never
/// contact the network; self-managed installs fetch `latest.json` and compare
/// semantic versions.
pub async fn check_for_update(
    transport: &dyn HttpTransport,
    channel: UpdateChannel,
    current_version: &str,
    platform_key: &str,
) -> Result<UpdateCheck, OnlineError> {
    if channel != UpdateChannel::SelfManaged {
        return Ok(UpdateCheck::Managed { channel });
    }
    let url = latest_json_url();
    let request = HttpRequest::get(Service::GitHub, url).with_headers(api_headers(&[]));
    let response = transport.send(request).await?;
    if !response.is_success() {
        return Err(OnlineError::UpdateFetch {
            message: format!("status {} for {}", response.status, response.url),
        });
    }
    let text = response.text();
    let latest: LatestJson = serde_json::from_str(&text).map_err(|error| {
        OnlineError::UpdateParse {
            message: error.to_string(),
        }
    })?;
    evaluate_update(channel, &latest, current_version, platform_key, &text)
}

/// Downloads the update artifact through the HTTP transport. The caller must
/// verify `update.signature` with the platform's update verifier before
/// installing; current v0.3.3 delegates that check to `tauri-plugin-updater`
/// (an external platform plugin, see README).
pub async fn download_update_artifact(
    transport: &dyn HttpTransport,
    update: &AvailableUpdate,
    path: &Path,
    progress: ProgressCallback<'_>,
    cancel: CancelToken,
) -> Result<DownloadSummary, OnlineError> {
    let request = DownloadRequest::new(Service::GitHub, update.url.clone()).with_cancel(cancel);
    download_file(transport, request, path, progress).await
}

/// Helper converting a progress callback without exposing token/secret data.
pub fn update_progress(downloaded: u64, total: Option<u64>) -> DownloadProgress {
    DownloadProgress::new(downloaded, total)
}

/// Current platform key derived from compile-time host constants.
pub fn current_platform_key() -> String {
    platform_target_key(std::env::consts::OS, std::env::consts::ARCH)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{BoxFuture, DownloadSummary, HttpResponse};
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeTransport {
        body: Mutex<Option<(u16, String)>>,
        requests: Mutex<Vec<HttpRequest>>,
    }

    impl HttpTransport for FakeTransport {
        fn send<'a>(&'a self, request: HttpRequest) -> BoxFuture<'a, Result<HttpResponse, OnlineError>> {
            Box::pin(async move {
                self.requests.lock().unwrap().push(request);
                let (status, body) = self
                    .body
                    .lock()
                    .unwrap()
                    .clone()
                    .unwrap_or((200, String::new()));
                Ok(HttpResponse {
                    service: Service::GitHub,
                    status,
                    status_text: if status == 200 { "OK" } else { "Error" }.to_owned(),
                    url: "https://github.com/Aditya747S/Chess/releases/latest/download/latest.json".to_owned(),
                    headers: Vec::new(),
                    body: body.into_bytes(),
                })
            })
        }
        fn download<'a>(
            &'a self,
            _request: DownloadRequest,
            _sink: crate::http::ChunkSink<'a>,
        ) -> BoxFuture<'a, Result<DownloadSummary, OnlineError>> {
            Box::pin(async {
                Ok(DownloadSummary {
                    bytes: 10,
                    total_size: Some(10),
                })
            })
        }
    }

    #[test]
    fn parses_channel_values_matches_v0_3_3() {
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
        assert_eq!(parse_channel("self"), Some(UpdateChannel::SelfManaged));
        assert_eq!(parse_channel("package"), Some(UpdateChannel::PackageManager));
    }

    #[test]
    fn linux_channel_prefers_store_then_appimage_then_package_manager() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |key: &str| {
                pairs
                    .iter()
                    .find(|(name, _)| *name == key)
                    .map(|(_, value)| value.to_string())
            }
        };
        assert_eq!(
            linux_channel_from_env(env(&[("FLATPAK_ID", "app.chess.desktop")])),
            UpdateChannel::Store
        );
        assert_eq!(
            linux_channel_from_env(env(&[("SNAP", "/snap/chess/1")])),
            UpdateChannel::Store
        );
        assert_eq!(
            linux_channel_from_env(env(&[("APPIMAGE", "/tmp/Chess.AppImage")])),
            UpdateChannel::SelfManaged
        );
        assert_eq!(
            linux_channel_from_env(env(&[])),
            UpdateChannel::PackageManager
        );
    }

    #[test]
    fn windows_and_macos_channel_helpers_match_source() {
        assert_eq!(
            windows_channel_for_exe(r"C:\Program Files\WindowsApps\Chess\chess.exe"),
            UpdateChannel::Store
        );
        assert_eq!(
            windows_channel_for_exe(r"C:\Program Files\Chess\chess.exe"),
            UpdateChannel::SelfManaged
        );
        assert_eq!(
            macos_channel_for_exe("/Applications/Chess.app/Contents/MacOS/chess", true),
            UpdateChannel::Store
        );
        assert_eq!(
            macos_channel_for_exe("/opt/homebrew/Caskroom/chess/1/Chess.app", false),
            UpdateChannel::PackageManager
        );
        assert_eq!(
            macos_channel_for_exe("/Applications/Chess.app/Contents/MacOS/chess", false),
            UpdateChannel::SelfManaged
        );
    }

    #[test]
    fn semver_ordering_handles_prerelease_and_build_metadata() {
        assert_eq!(is_newer_version("0.4.0", "0.3.3"), Some(true));
        assert_eq!(is_newer_version("0.3.3", "0.3.3"), Some(false));
        assert_eq!(is_newer_version("0.3.4", "0.3.3"), Some(true));
        assert_eq!(is_newer_version("0.4.0-beta.1", "0.4.0"), Some(false));
        assert_eq!(is_newer_version("0.4.0", "0.4.0-beta.1"), Some(true));
        assert_eq!(is_newer_version("0.4.0-beta.2", "0.4.0-beta.1"), Some(true));
        assert_eq!(is_newer_version("0.4.0+build", "0.4.0"), Some(false));
        assert_eq!(is_newer_version("not-a-version", "0.3.3"), None);
    }

    fn latest_json() -> LatestJson {
        LatestJson {
            version: "0.4.0".into(),
            notes: Some("notes".into()),
            pub_date: Some("2026-01-01".into()),
            platforms: BTreeMap::from([
                (
                    "linux-x86_64".to_owned(),
                    UpdatePlatformArtifact {
                        signature: "sig-linux".into(),
                        url: "https://github.com/x/chess.AppImage".into(),
                    },
                ),
                (
                    "darwin-aarch64".to_owned(),
                    UpdatePlatformArtifact {
                        signature: "sig-mac".into(),
                        url: "https://github.com/x/chess.app.tar.gz".into(),
                    },
                ),
            ]),
        }
    }

    #[test]
    fn managed_channels_never_offer_update() {
        let latest = LatestJson {
            version: "99.0.0".into(),
            notes: None,
            pub_date: None,
            platforms: BTreeMap::new(),
        };
        assert_eq!(
            evaluate_update(
                UpdateChannel::Store,
                &latest,
                "0.3.3",
                "linux-x86_64",
                "{}"
            )
            .unwrap(),
            UpdateCheck::Managed {
                channel: UpdateChannel::Store
            }
        );
        assert_eq!(
            UpdateChannel::Store.managed_message_key(),
            Some(keys::UPDATE_MANAGED_STORE)
        );
        assert_eq!(
            UpdateChannel::PackageManager.managed_message_key(),
            Some(keys::UPDATE_MANAGED_PACKAGE_MANAGER)
        );
        assert_eq!(UpdateChannel::SelfManaged.managed_message_key(), None);
    }

    #[test]
    fn evaluates_available_none_and_missing_platform() {
        let latest = latest_json();
        let check = evaluate_update(
            UpdateChannel::SelfManaged,
            &latest,
            "0.3.3",
            "linux-x86_64",
            "{}",
        )
        .unwrap();
        match check {
            UpdateCheck::Available { update } => {
                assert_eq!(update.version, "0.4.0");
                assert_eq!(update.platform, "linux-x86_64");
                assert_eq!(update.signature, "sig-linux");
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(
            evaluate_update(
                UpdateChannel::SelfManaged,
                &latest,
                "0.4.0",
                "linux-x86_64",
                "{}"
            )
            .unwrap(),
            UpdateCheck::None
        );
        let error = evaluate_update(
            UpdateChannel::SelfManaged,
            &latest,
            "0.3.3",
            "windows-x86_64",
            "{}",
        )
        .unwrap_err();
        assert!(matches!(error, OnlineError::UpdatePlatformUnsupported { .. }));
    }

    #[test]
    fn resolves_universal_macos_fallback() {
        let mut latest = latest_json();
        latest.platforms.insert(
            "darwin-universal".into(),
            UpdatePlatformArtifact {
                signature: "sig-universal".into(),
                url: "https://x/universal".into(),
            },
        );
        let (key, artifact) = select_platform_artifact(&latest, "darwin-x86_64").unwrap();
        assert_eq!(key, "darwin-universal");
        assert_eq!(artifact.signature, "sig-universal");
        assert_eq!(platform_target_key("macos", "aarch64"), "darwin-aarch64");
        assert_eq!(platform_target_key("linux", "x86_64"), "linux-x86_64");
    }

    #[tokio::test]
    async fn check_for_update_fetches_latest_json_only_when_self_managed() {
        let transport = FakeTransport::default();
        let managed = check_for_update(&transport, UpdateChannel::Store, "0.3.3", "linux-x86_64")
            .await
            .unwrap();
        assert!(matches!(managed, UpdateCheck::Managed { .. }));
        assert!(transport.requests.lock().unwrap().is_empty());

        let json = serde_json::to_string(&latest_json()).unwrap();
        *transport.body.lock().unwrap() = Some((200, json));
        let checked = check_for_update(
            &transport,
            UpdateChannel::SelfManaged,
            "0.3.3",
            "linux-x86_64",
        )
        .await
        .unwrap();
        assert!(checked.is_available());
        assert_eq!(transport.requests.lock().unwrap()[0].url, UPDATE_ENDPOINT);
    }

    #[test]
    fn pubkey_and_endpoint_match_tauri_conf() {
        assert!(UPDATE_ENDPOINT.ends_with("/releases/latest/download/latest.json"));
        assert!(UPDATE_PUBKEY.starts_with("dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6"));
        let _ = update_progress(1, Some(2));
    }
}
