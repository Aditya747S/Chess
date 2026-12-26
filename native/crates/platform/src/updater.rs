//! Update channel detection and minisign verification ported from v0.3.3.
//!
//! Channel detection is a verbatim port of `src-tauri/src/updater.rs` (with
//! pure helpers for tests). Update verification matches
//! `tauri-plugin-updater` 2.14.1: the configured pubkey and the `latest.json`
//! signature are outer-base64-wrapped minisign texts, verified with
//! `minisign-verify` 0.3.0 (Ed25519, prehashed Blake2b streaming or legacy),
//! followed by the signed-version check from the trusted comment.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use base64::Engine as _;
use minisign_verify::{PublicKey, Signature};
use serde::{Deserialize, Serialize};

use crate::atomic::{
    atomic_copy_file, atomic_write_with_mode, backup_path, read_bounded, WriteOutcome,
};
use crate::error::PlatformError;
use crate::paths::PlatformKind;

/// Where updates for this installation come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateChannel {
    /// The app updates itself through the built-in updater.
    SelfManaged,
    /// A store delivers updates (Microsoft Store, Mac App Store, Flatpak, Snap).
    Store,
    /// The system package manager delivers updates (.deb, .rpm, Homebrew, distro package).
    PackageManager,
}

/// Explicit channel override env var / marker file next to the executable.
/// Values: `store`, `self-managed`, `package-manager`.
pub const CHANNEL_OVERRIDE: &str = "CHESS_UPDATE_CHANNEL";
pub const CHANNEL_MARKER: &str = "update-channel";

/// v0.3.3 `src-tauri/tauri.conf.json` `plugins.updater.endpoints`.
pub const UPDATE_ENDPOINT: &str =
    "https://github.com/Aditya747S/Chess/releases/latest/download/latest.json";
/// v0.3.3 `plugins.updater.pubkey` (base64 of the minisign public key file).
pub const UPDATE_PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDdGNzM0QTM3MDM5Q0UwMkYKUldRdjRKd0ROMHB6ZitUSnhXemU4T205cGlqTmlycG9zeDgwalozenBCSEJPRStCT2FKV3JBUTQK";

/// Legacy/non-prehashed update signatures are verified by loading the artifact
/// into memory; prehashed signatures stream with a 64 KiB buffer.
pub const MAX_LEGACY_VERIFY_BYTES: usize = 256 * 1024 * 1024;

pub fn parse_channel(value: &str) -> Option<UpdateChannel> {
    match value.trim().to_ascii_lowercase().as_str() {
        "store" => Some(UpdateChannel::Store),
        "self-managed" | "self" => Some(UpdateChannel::SelfManaged),
        "package-manager" | "package" => Some(UpdateChannel::PackageManager),
        _ => None,
    }
}

pub fn linux_channel_from_env(get: impl Fn(&str) -> Option<String>) -> UpdateChannel {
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

pub fn windows_channel_for_exe(exe_path: &str) -> UpdateChannel {
    // MSIX installs live under a WindowsApps directory (on any drive); the
    // Microsoft Store owns their updates. A Store .msi/.exe has no such marker,
    // so it must ship the CHANNEL_MARKER file.
    if exe_path.to_lowercase().contains(r"\windowsapps\") {
        UpdateChannel::Store
    } else {
        UpdateChannel::SelfManaged
    }
}

pub fn macos_channel_for_exe(exe_path: &str, has_mas_receipt: bool) -> UpdateChannel {
    if has_mas_receipt {
        UpdateChannel::Store
    } else if exe_path.contains("/Caskroom/") || exe_path.contains("/Cellar/") {
        UpdateChannel::PackageManager
    } else {
        UpdateChannel::SelfManaged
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
    // Resolve /Applications symlinks so Homebrew casks show their Caskroom path.
    let exe = exe.canonicalize().unwrap_or(exe);
    // Mac App Store builds carry a receipt and must not update themselves.
    let has_receipt = exe
        .parent()
        .and_then(|macos| macos.parent())
        .is_some_and(|contents| contents.join("_MASReceipt/receipt").exists());
    macos_channel_for_exe(&exe.to_string_lossy(), has_receipt)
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

// ---------------------------------------------------------------- manifest

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdatePlatformArtifact {
    pub signature: String,
    pub url: String,
}

/// Tauri updater `latest.json` static manifest (with optional dynamic
/// top-level `url`/`signature` fallback supported by the plugin).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LatestJson {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default, rename = "pub_date")]
    pub pub_date: Option<String>,
    #[serde(default)]
    pub platforms: BTreeMap<String, UpdatePlatformArtifact>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub signature: Option<String>,
}

impl LatestJson {
    pub fn parse(json: &str) -> Result<Self, PlatformError> {
        Ok(serde_json::from_str(json)?)
    }

    pub fn select_artifact(&self, target: &str) -> Option<UpdatePlatformArtifact> {
        if let Some(artifact) = self.platforms.get(target) {
            return Some(artifact.clone());
        }
        match (&self.url, &self.signature) {
            (Some(url), Some(signature)) => Some(UpdatePlatformArtifact {
                signature: signature.clone(),
                url: url.clone(),
            }),
            _ => None,
        }
    }
}

/// Tauri updater target key (e.g. `linux-x86_64`, `darwin-aarch64`,
/// `windows-x86_64`).
pub fn update_target_key(platform: PlatformKind, arch: &str) -> String {
    let os = match platform {
        PlatformKind::Linux => "linux",
        PlatformKind::MacOs => "darwin",
        PlatformKind::Windows => "windows",
    };
    let arch = arch.to_ascii_lowercase();
    let arch = match arch.as_str() {
        "amd64" | "x86_64" | "x64" => "x86_64",
        "aarch64" | "arm64" => "aarch64",
        other => other,
    };
    format!("{os}-{arch}")
}

// ---------------------------------------------------------------- signature

fn decode_outer_base64(encoded: &str) -> Result<String, PlatformError> {
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .map_err(|_| PlatformError::Verification("invalid base64 in update metadata".into()))?;
    String::from_utf8(decoded)
        .map_err(|_| PlatformError::Verification("non-UTF-8 update metadata".into()))
}

fn parse_public_key(pubkey_b64: &str) -> Result<PublicKey, PlatformError> {
    let text = decode_outer_base64(pubkey_b64)?;
    PublicKey::decode(&text)
        .map_err(|error| PlatformError::Verification(format!("invariant public key: {error}")))
}

fn parse_signature(signature_b64: &str) -> Result<Signature, PlatformError> {
    let text = decode_outer_base64(signature_b64)?;
    Signature::decode(&text)
        .map_err(|error| PlatformError::Verification(format!("invalid update signature: {error}")))
}

/// Reads the `version` field out of the trusted comment written by the Tauri
/// CLI (`timestamp:...\tfile:...\tversion:...`).
pub fn signed_version(trusted_comment: &str) -> Option<&str> {
    trusted_comment
        .split('\t')
        .find_map(|field| field.strip_prefix("version:"))
}

/// Verifies the signed version against the manifest's announced version using
/// semver equality (so `v1.2.3` equals `1.2.3`), falling back to literal
/// comparison for non-semver strings.
pub fn verify_signed_version(
    trusted_comment: &str,
    announced_version: &str,
    require_signed_version: bool,
) -> Result<(), PlatformError> {
    let Some(signed) = signed_version(trusted_comment) else {
        return if require_signed_version {
            Err(PlatformError::Verification(
                "update signature has no signed version (requireSignedVersion)".into(),
            ))
        } else {
            Ok(())
        };
    };
    let matches = match (
        semver::Version::parse(signed.trim_start_matches('v')),
        semver::Version::parse(announced_version.trim_start_matches('v')),
    ) {
        (Ok(signed_version), Ok(announced)) => signed_version == announced,
        _ => signed == announced_version,
    };
    if matches {
        Ok(())
    } else {
        Err(PlatformError::Verification(format!(
            "signed version {signed} does not match announced version {announced_version}"
        )))
    }
}

/// Verifies update bytes with the Tauri updater minisign format, then checks
/// the signed version in the trusted comment. Matches
/// `tauri-plugin-updater::verify_signature`.
pub fn verify_update_signature(
    data: &[u8],
    signature_b64: &str,
    pubkey_b64: &str,
    announced_version: &str,
    require_signed_version: bool,
) -> Result<(), PlatformError> {
    let public_key = parse_public_key(pubkey_b64)?;
    let signature = parse_signature(signature_b64)?;
    public_key
        .verify(data, &signature, true)
        .map_err(|error| PlatformError::Verification(format!("minisign: {error}")))?;
    // Only use the trusted comment after verify() validates its global signature.
    verify_signed_version(
        signature.trusted_comment(),
        announced_version,
        require_signed_version,
    )
}

/// Verifies a downloaded update file. Prehashed minisign signatures (the
/// default) stream through a fixed-size buffer without loading the artifact
/// into memory; legacy non-prehashed signatures fall back to a bounded read.
pub fn verify_update_file(
    path: &Path,
    signature_b64: &str,
    pubkey_b64: &str,
    announced_version: &str,
    require_signed_version: bool,
) -> Result<(), PlatformError> {
    let public_key = parse_public_key(pubkey_b64)?;
    let signature = parse_signature(signature_b64)?;
    let verification = match public_key.verify_stream(&signature) {
        Ok(mut verifier) => {
            let mut file = File::open(path).map_err(|error| PlatformError::io(path, error))?;
            let mut buffer = [0u8; 64 * 1024];
            loop {
                let read = file
                    .read(&mut buffer)
                    .map_err(|error| PlatformError::io(path, error))?;
                if read == 0 {
                    break;
                }
                verifier.update(&buffer[..read]);
            }
            verifier.finalize()
        }
        Err(minisign_verify::Error::UnsupportedLegacyMode) => {
            let bytes = read_bounded(path, MAX_LEGACY_VERIFY_BYTES)?;
            public_key.verify(&bytes, &signature, true)
        }
        Err(error) => Err(error),
    };
    verification.map_err(|error| PlatformError::Verification(format!("minisign: {error}")))?;
    verify_signed_version(
        signature.trusted_comment(),
        announced_version,
        require_signed_version,
    )
}

// ------------------------------------------------------- install helpers

/// Default upper bound for extracted update archives.
pub const DEFAULT_MAX_ARCHIVE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateArchiveFormat {
    TarGz,
    Zip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateInstallReport {
    pub target: PathBuf,
    pub backup: Option<PathBuf>,
    pub outcome: WriteOutcome,
}

#[cfg(unix)]
fn install_mode(target: &Path, executable: bool, explicit_mode: Option<u32>) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    if let Some(mode) = explicit_mode {
        return Some(mode & 0o777);
    }
    if !executable {
        return None;
    }
    fs::metadata(target)
        .ok()
        .map(|meta| (meta.permissions().mode() & 0o777) | 0o111)
        .or(Some(0o755))
}

#[cfg(not(unix))]
fn install_mode(_target: &Path, _executable: bool, explicit_mode: Option<u32>) -> Option<u32> {
    let _ = explicit_mode;
    None
}

/// Verifies a downloaded update file with the minisign signature, then
/// atomically installs it at `target` with a `.previous` backup (streaming copy,
/// so large AppImage/portable binaries are never loaded into memory). On Unix
/// executable targets keep existing bits with execute bits set (or default
/// `0755`).
pub fn install_verified_update_file(
    source: &Path,
    signature_b64: &str,
    pubkey_b64: &str,
    announced_version: &str,
    require_signed_version: bool,
    target: &Path,
    executable: bool,
) -> Result<UpdateInstallReport, PlatformError> {
    verify_update_file(
        source,
        signature_b64,
        pubkey_b64,
        announced_version,
        require_signed_version,
    )?;
    let had_target = target.is_file();
    let mode = install_mode(target, executable, None);
    let outcome = atomic_copy_file(source, target, mode)?;
    Ok(UpdateInstallReport {
        target: target.to_path_buf(),
        backup: had_target.then(|| backup_path(target)),
        outcome,
    })
}

/// In-memory variant of [`install_verified_update_file`] for small artifacts.
/// Verifies the minisign signature before writing anything to `target`.
pub fn install_verified_update_bytes(
    data: &[u8],
    signature_b64: &str,
    pubkey_b64: &str,
    announced_version: &str,
    require_signed_version: bool,
    target: &Path,
    executable: bool,
) -> Result<UpdateInstallReport, PlatformError> {
    verify_update_signature(
        data,
        signature_b64,
        pubkey_b64,
        announced_version,
        require_signed_version,
    )?;
    let had_target = target.is_file();
    let mode = install_mode(target, executable, None);
    let outcome = atomic_write_with_mode(target, data, mode)?;
    Ok(UpdateInstallReport {
        target: target.to_path_buf(),
        backup: had_target.then(|| backup_path(target)),
        outcome,
    })
}

/// Restores `<target>.previous` over `target` after a failed/unwanted update.
pub fn rollback_installed_update(target: &Path) -> Result<WriteOutcome, PlatformError> {
    let backup = backup_path(target);
    if !backup.is_file() {
        return Err(PlatformError::NoValidCopy {
            path: target.to_path_buf(),
        });
    }
    atomic_copy_file(&backup, target, None)
}

fn safe_relative_path(path: &Path) -> Option<PathBuf> {
    if path.is_absolute() {
        return None;
    }
    let mut relative = PathBuf::new();
    let mut has_normal = false;
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                relative.push(part);
                has_normal = true;
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    has_normal.then_some(relative)
}

fn archive_too_large(path: &Path, max_total_bytes: u64) -> PlatformError {
    PlatformError::TooLarge {
        path: path.to_path_buf(),
        limit: max_total_bytes.min(usize::MAX as u64) as usize,
    }
}

fn copy_entry_bounded(
    entry: &mut impl Read,
    expected_size: u64,
    out_path: &Path,
) -> Result<(), PlatformError> {
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).map_err(|e| PlatformError::io(parent, e))?;
    }
    let mut output = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(out_path)
        .map_err(|e| PlatformError::io(out_path, e))?;
    let mut limited = entry.take(expected_size.saturating_add(1));
    let copied = io::copy(&mut limited, &mut output).map_err(|e| PlatformError::io(out_path, e))?;
    if copied != expected_size {
        return Err(PlatformError::Archive(format!(
            "truncated archive entry: {}",
            out_path.display()
        )));
    }
    Ok(())
}

/// Safely extracts a `.tar.gz` update archive with bounded entry count/total
/// bytes, rejecting absolute/`..` paths and symlinks/special entries. Used
/// after verifying a Tauri `.app.tar.gz` or compressed AppImage payload.
pub fn extract_tar_gz_bounded(
    archive_path: &Path,
    dest_dir: &Path,
    max_total_bytes: u64,
) -> Result<Vec<PathBuf>, PlatformError> {
    fs::create_dir_all(dest_dir).map_err(|e| PlatformError::io(dest_dir, e))?;
    let file = File::open(archive_path).map_err(|e| PlatformError::io(archive_path, e))?;
    let decoder = flate2::read::GzDecoder::new(file);
    let mut archive = tar::Archive::new(decoder);
    let entries = archive
        .entries()
        .map_err(|e| PlatformError::Archive(format!("tar: {e}")))?;
    let mut count = 0usize;
    let mut total = 0u64;
    let mut extracted = Vec::new();
    for entry in entries {
        let mut entry = entry.map_err(|e| PlatformError::Archive(format!("tar entry: {e}")))?;
        count += 1;
        if count > MAX_ARCHIVE_ENTRIES {
            return Err(PlatformError::Archive(
                "archive contains too many entries".into(),
            ));
        }
        let entry_type = entry.header().entry_type();
        if !entry_type.is_file() && !entry_type.is_dir() {
            continue;
        }
        let raw_path = entry
            .path()
            .map_err(|e| PlatformError::Archive(format!("tar path: {e}")))?
            .into_owned();
        let Some(relative) = safe_relative_path(&raw_path) else {
            return Err(PlatformError::Archive(format!(
                "unsafe archive path: {}",
                raw_path.display()
            )));
        };
        let out_path = dest_dir.join(relative);
        if entry_type.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| PlatformError::io(&out_path, e))?;
            continue;
        }
        let size = entry.size();
        total = total
            .checked_add(size)
            .ok_or_else(|| archive_too_large(archive_path, max_total_bytes))?;
        if total > max_total_bytes {
            return Err(archive_too_large(archive_path, max_total_bytes));
        }
        copy_entry_bounded(&mut entry, size, &out_path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(mode) = entry.header().mode() {
                let mode = mode & 0o777;
                if mode != 0 {
                    fs::set_permissions(&out_path, fs::Permissions::from_mode(mode))
                        .map_err(|e| PlatformError::io(&out_path, e))?;
                }
            }
        }
        extracted.push(out_path);
    }
    Ok(extracted)
}

/// Safely extracts a `.zip` update payload (Windows NSIS/MSI installer archive)
/// with `zip`'s path mangling plus traversal validation and size/count bounds.
pub fn extract_zip_bounded(
    archive_path: &Path,
    dest_dir: &Path,
    max_total_bytes: u64,
) -> Result<Vec<PathBuf>, PlatformError> {
    fs::create_dir_all(dest_dir).map_err(|e| PlatformError::io(dest_dir, e))?;
    let file = File::open(archive_path).map_err(|e| PlatformError::io(archive_path, e))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| PlatformError::Archive(format!("zip: {e}")))?;
    let len = archive.len();
    if len > MAX_ARCHIVE_ENTRIES {
        return Err(PlatformError::Archive(
            "archive contains too many entries".into(),
        ));
    }
    let mut total = 0u64;
    let mut extracted = Vec::new();
    for index in 0..len {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| PlatformError::Archive(format!("zip entry: {e}")))?;
        let raw_path = entry
            .enclosed_name()
            .ok_or_else(|| PlatformError::Archive("unsafe zip archive path".into()))?;
        let Some(relative) = safe_relative_path(&raw_path) else {
            return Err(PlatformError::Archive(format!(
                "unsafe archive path: {}",
                raw_path.display()
            )));
        };
        let out_path = dest_dir.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| PlatformError::io(&out_path, e))?;
            continue;
        }
        if !entry.is_file() {
            continue;
        }
        let size = entry.size();
        total = total
            .checked_add(size)
            .ok_or_else(|| archive_too_large(archive_path, max_total_bytes))?;
        if total > max_total_bytes {
            return Err(archive_too_large(archive_path, max_total_bytes));
        }
        let unix_mode = entry.unix_mode();
        copy_entry_bounded(&mut entry, size, &out_path)?;
        #[cfg(unix)]
        if let Some(mode) = unix_mode {
            use std::os::unix::fs::PermissionsExt;
            let mode = mode & 0o777;
            if mode != 0 {
                fs::set_permissions(&out_path, fs::Permissions::from_mode(mode))
                    .map_err(|e| PlatformError::io(&out_path, e))?;
            }
        }
        #[cfg(not(unix))]
        let _ = unix_mode;
        extracted.push(out_path);
    }
    Ok(extracted)
}

/// Verifies an update archive signature, then extracts it into `dest_dir`.
pub fn install_verified_update_archive(
    archive_path: &Path,
    format: UpdateArchiveFormat,
    signature_b64: &str,
    pubkey_b64: &str,
    announced_version: &str,
    require_signed_version: bool,
    dest_dir: &Path,
    max_total_bytes: u64,
) -> Result<Vec<PathBuf>, PlatformError> {
    verify_update_file(
        archive_path,
        signature_b64,
        pubkey_b64,
        announced_version,
        require_signed_version,
    )?;
    match format {
        UpdateArchiveFormat::TarGz => {
            extract_tar_gz_bounded(archive_path, dest_dir, max_total_bytes)
        }
        UpdateArchiveFormat::Zip => extract_zip_bounded(archive_path, dest_dir, max_total_bytes),
    }
}

/// Spawns a relaunch of `executable` with detached stdio (v0.3.3 calls
/// `relaunch()` from `@tauri-apps/plugin-process` after an update).
pub fn relaunch_executable(executable: &Path, args: &[String]) -> Result<(), PlatformError> {
    Command::new(executable)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| PlatformError::io(executable, error))?;
    Ok(())
}

/// Relaunches the current executable (`plugin-process::relaunch` equivalent).
pub fn relaunch_current_exe() -> Result<(), PlatformError> {
    let executable = std::env::current_exe()
        .map_err(|error| PlatformError::io("current executable", error))?;
    relaunch_executable(&executable, &[])
}

/// Launches a downloaded Windows NSIS/MSI installer detached. The caller should
/// exit after this returns `Ok` (v0.3.3 Windows updater behaviour).
pub fn launch_update_installer(
    installer: &Path,
    args: &[String],
) -> Result<(), PlatformError> {
    Command::new(installer)
        .args(args)
        .spawn()
        .map_err(|error| PlatformError::io(installer, error))?;
    Ok(())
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
    fn windows_and_macos_channel_rules_match_v033() {
        assert_eq!(
            windows_channel_for_exe(r"C:\Program Files\WindowsApps\Chess\chess.exe"),
            UpdateChannel::Store
        );
        assert_eq!(
            windows_channel_for_exe(r"C:\Users\A\Chess\chess.exe"),
            UpdateChannel::SelfManaged
        );
        assert_eq!(
            macos_channel_for_exe("/Applications/Chess.app/Contents/MacOS/chess", true),
            UpdateChannel::Store
        );
        assert_eq!(
            macos_channel_for_exe(
                "/opt/homebrew/Caskroom/chess/0.3.3/Chess.app/Contents/MacOS/chess",
                false
            ),
            UpdateChannel::PackageManager
        );
        assert_eq!(
            macos_channel_for_exe("/Applications/Chess.app/Contents/MacOS/chess", false),
            UpdateChannel::SelfManaged
        );
    }

    #[test]
    fn target_keys_and_manifest_selection() {
        assert_eq!(
            update_target_key(PlatformKind::Linux, "x86_64"),
            "linux-x86_64"
        );
        assert_eq!(
            update_target_key(PlatformKind::MacOs, "arm64"),
            "darwin-aarch64"
        );
        assert_eq!(
            update_target_key(PlatformKind::Windows, "amd64"),
            "windows-x86_64"
        );
        let manifest = LatestJson::parse(
            r#"{
                "version": "0.4.0",
                "notes": "n",
                "pub_date": "2026-01-01T00:00:00Z",
                "platforms": {
                    "linux-x86_64": {"signature": "sig", "url": "https://example.invalid/a"}
                }
            }"#,
        )
        .unwrap();
        assert_eq!(manifest.version, "0.4.0");
        assert_eq!(
            manifest.select_artifact("linux-x86_64").unwrap().signature,
            "sig"
        );
        assert!(manifest.select_artifact("windows-x86_64").is_none());
        let dynamic =
            LatestJson::parse(r#"{"version":"1.0.0","url":"https://e.invalid/b","signature":"s"}"#)
                .unwrap();
        assert_eq!(
            dynamic.select_artifact("darwin-aarch64").unwrap().url,
            "https://e.invalid/b"
        );
    }

    // Genuine vectors from tauri-plugin-updater 2.14.1 offline_tests: a
    // throwaway Tauri key pair signature of payload `test`, signed for 2.0.0.
    const PUBLIC_KEY: &str = "untrusted comment: minisign public key: A49EF4746FA6E6D7\nRWTX5qZvdPSepDGWg2bz8n6ArQnBMwgQK1geVosorcbLzcunD+KJ+cYe";
    const SIGNATURE: &str = "untrusted comment: signature from tauri secret key\nRUTX5qZvdPSepPF2zsjvP/L/TQtBLRnWRvaq+4omK1UEugtQp/USrGiI1v762sDy3id3aor7bRC9ETyeot6lMHHrWoZ5hjUM1Qc=\ntrusted comment: timestamp:1791649051\tfile:payload\tversion:2.0.0\nDDq2CLOEl5cQmC2eJRHlnZPVViOZsu1CjpPKQoei4A/XBfkDqGO0B+QMrcrHgEQ5qV3mne75tdFWhJpqUXh9AA==";
    // Public minisign-verify `test` payload vector, signed without a version.
    const UNVERSIONED_PUBLIC_KEY: &str = "untrusted comment: minisign public key E7620F1842B4E81F\nRWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
    const UNVERSIONED_SIGNATURE: &str = "untrusted comment: signature from minisign secret key\nRUQf6LRCGA9i559r3g7V1qNyJDApGip8MfqcadIgT9CuhV3EMhHoN1mGTkUidF/z7SrlQgXdy8ofjb7bNJJylDOocrCo8KLzZwo=\ntrusted comment: timestamp:1633700835\tfile:test\tprehashed\nwLMDjy9FLAuxZ3q4NlEvkgtyhrr0gtTu6KC4KBJdITbbOeAi1zBIYo0v4iTgt8jJpIidRJnp94ABQkJAgAooBQ==";

    fn outer_base64(text: &str) -> String {
        base64::engine::general_purpose::STANDARD.encode(text.as_bytes())
    }

    #[test]
    fn verifies_genuine_update_signatures_and_rejects_tampering() {
        let pubkey = outer_base64(PUBLIC_KEY);
        let signature = outer_base64(SIGNATURE);
        verify_update_signature(b"test", &signature, &pubkey, "2.0.0", true).unwrap();
        assert!(verify_update_signature(b"tampered", &signature, &pubkey, "2.0.0", true).is_err());
        // Version mismatch and rollback attempt.
        assert!(verify_update_signature(b"test", &signature, &pubkey, "9.9.9", false).is_err());
        assert!(verify_update_signature(b"test", &signature, &pubkey, "v2.0.0", true).is_ok());
        // Tampered trusted comment breaks the global signature.
        let changed = outer_base64(&SIGNATURE.replace("file:payload", "file:other"));
        assert!(verify_update_signature(b"test", &changed, &pubkey, "2.0.0", true).is_err());
        // Wrong key.
        let bad_key = outer_base64(&PUBLIC_KEY.replace("RWTX", "RWTY"));
        assert!(verify_update_signature(b"test", &signature, &bad_key, "2.0.0", true).is_err());
        assert!(verify_update_signature(b"test", "not base64!", &pubkey, "2.0.0", true).is_err());
    }

    #[test]
    fn unversioned_signature_requires_opt_in_flag() {
        let pubkey = outer_base64(UNVERSIONED_PUBLIC_KEY);
        let signature = outer_base64(UNVERSIONED_SIGNATURE);
        verify_update_signature(b"test", &signature, &pubkey, "1.0.0", false).unwrap();
        assert!(verify_update_signature(b"test", &signature, &pubkey, "1.0.0", true).is_err());
        verify_signed_version("timestamp:1\tfile:x", "1.0.0", false).unwrap();
        verify_signed_version("timestamp:1\tfile:x", "1.0.0", true).unwrap_err();
        verify_signed_version("version:1.2.3", "v1.2.3", true).unwrap();
        verify_signed_version("version:1.2.3", "1.2.4", false).unwrap_err();
    }

    #[test]
    fn file_verification_streams_and_rejects_bad_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("update.bin");
        std::fs::write(&good, b"test").unwrap();
        let pubkey = outer_base64(PUBLIC_KEY);
        let signature = outer_base64(SIGNATURE);
        verify_update_file(&good, &signature, &pubkey, "2.0.0", true).unwrap();
        let bad = dir.path().join("bad.bin");
        std::fs::write(&bad, b"tampered").unwrap();
        assert!(verify_update_file(&bad, &signature, &pubkey, "2.0.0", true).is_err());
        let unversioned_pub = outer_base64(UNVERSIONED_PUBLIC_KEY);
        let unversioned_sig = outer_base64(UNVERSIONED_SIGNATURE);
        verify_update_file(&good, &unversioned_sig, &unversioned_pub, "1.0.0", false).unwrap();
    }
    #[test]
    fn safe_archive_paths_reject_traversal_and_absolute_paths() {
        assert_eq!(
            safe_relative_path(Path::new("Chess.app/Contents/MacOS/chess")),
            Some(PathBuf::from("Chess.app/Contents/MacOS/chess"))
        );
        assert_eq!(
            safe_relative_path(Path::new("./a/b")),
            Some(PathBuf::from("a/b"))
        );
        assert_eq!(safe_relative_path(Path::new("../evil")), None);
        assert_eq!(safe_relative_path(Path::new("/etc/passwd")), None);
        assert_eq!(safe_relative_path(Path::new("")), None);
    }

    #[test]
    fn verified_install_streams_replaces_with_backup_and_rolls_back() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("chess.AppImage");
        std::fs::write(&target, b"old-app").unwrap();
        let source = dir.path().join("downloaded.AppImage");
        std::fs::write(&source, b"test").unwrap();
        let pubkey = outer_base64(PUBLIC_KEY);
        let signature = outer_base64(SIGNATURE);

        // Tampered source must not touch the installed target.
        let tampered = dir.path().join("tampered.AppImage");
        std::fs::write(&tampered, b"tampered").unwrap();
        assert!(install_verified_update_file(
            &tampered,
            &signature,
            &pubkey,
            "2.0.0",
            true,
            &target,
            true
        )
        .is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"old-app");

        let report = install_verified_update_file(
            &source,
            &signature,
            &pubkey,
            "2.0.0",
            true,
            &target,
            true,
        )
        .unwrap();
        assert_eq!(report.outcome, WriteOutcome::Written);
        assert_eq!(std::fs::read(&target).unwrap(), b"test");
        assert_eq!(std::fs::read(backup_path(&target)).unwrap(), b"old-app");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&target).unwrap().permissions().mode() & 0o111,
                0o111
            );
        }
        rollback_installed_update(&target).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"old-app");
    }

    #[test]
    fn verified_bytes_install_and_zip_extraction() {
        let dir = tempfile::tempdir().unwrap();
        let pubkey = outer_base64(PUBLIC_KEY);
        let signature = outer_base64(SIGNATURE);
        let target = dir.path().join("installed.bin");
        let report = install_verified_update_bytes(
            b"test",
            &signature,
            &pubkey,
            "2.0.0",
            true,
            &target,
            false,
        )
        .unwrap();
        assert_eq!(report.outcome, WriteOutcome::Written);
        assert_eq!(std::fs::read(&target).unwrap(), b"test");
        assert!(install_verified_update_bytes(
            b"tampered",
            &signature,
            &pubkey,
            "2.0.0",
            true,
            &dir.path().join("bad.bin"),
            false
        )
        .is_err());

        let archive_path = dir.path().join("update.zip");
        {
            let file = std::fs::File::create(&archive_path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            use std::io::Write;
            writer.start_file("installer/setup.exe", options).unwrap();
            writer.write_all(b"installer-bytes").unwrap();
            writer.finish().unwrap();
        }
        assert!(install_verified_update_archive(
            &archive_path,
            UpdateArchiveFormat::Zip,
            &signature,
            &pubkey,
            "2.0.0",
            true,
            &dir.path().join("extracted-bad"),
            DEFAULT_MAX_ARCHIVE_BYTES,
        )
        .is_err());
        let extracted = extract_zip_bounded(
            &archive_path,
            &dir.path().join("extracted"),
            DEFAULT_MAX_ARCHIVE_BYTES,
        )
        .unwrap();
        assert_eq!(extracted.len(), 1);
        assert_eq!(std::fs::read(&extracted[0]).unwrap(), b"installer-bytes");

        // Traversal entry rejected.
        let evil_path = dir.path().join("evil.zip");
        {
            let file = std::fs::File::create(&evil_path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            use std::io::Write;
            writer
                .start_file("../escape.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(b"bad").unwrap();
            writer.finish().unwrap();
        }
        assert!(extract_zip_bounded(&evil_path, &dir.path().join("evil-out"), 1024).is_err());
    }

    #[test]
    fn tar_gz_extraction_is_bounded_and_safe() {
        use flate2::write::GzEncoder;
        let dir = tempfile::tempdir().unwrap();
        let archive_path = dir.path().join("update.tar.gz");
        {
            let file = std::fs::File::create(&archive_path).unwrap();
            let encoder = GzEncoder::new(file, flate2::Compression::default());
            let mut builder = tar::Builder::new(encoder);
            let data = b"hello update";
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder
                .append_data(&mut header, "Chess.app/Contents/MacOS/chess", &data[..])
                .unwrap();
            let encoder = builder.into_inner().unwrap();
            encoder.finish().unwrap();
        }
        let dest = dir.path().join("unpacked");
        let files = extract_tar_gz_bounded(&archive_path, &dest, 1024).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(
            std::fs::read(dest.join("Chess.app/Contents/MacOS/chess")).unwrap(),
            b"hello update"
        );
        assert!(extract_tar_gz_bounded(&archive_path, &dir.path().join("tiny"), 4).is_err());

        // Traversal path in tar archive rejected.
        let evil = dir.path().join("evil.tar.gz");
        {
            let file = std::fs::File::create(&evil).unwrap();
            let encoder = GzEncoder::new(file, flate2::Compression::default());
            let mut builder = tar::Builder::new(encoder);
            let data = b"bad";
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.as_gnu_mut().unwrap().name[..13].copy_from_slice(b"../escape.txt");
            header.set_cksum();
            builder
                .append(&header, &data[..])
                .unwrap();
            let encoder = builder.into_inner().unwrap();
            encoder.finish().unwrap();
        }
        assert!(extract_tar_gz_bounded(&evil, &dir.path().join("evil-out"), 1024).is_err());
    }
}
