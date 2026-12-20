use std::{
    fs::create_dir_all,
    io::Cursor,
    path::{Path, PathBuf},
};

use log::info;
use reqwest::{header::HeaderMap, Client};
use specta::Type;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use flate2::read::GzDecoder;
use futures_util::StreamExt;

use crate::error::Error;
use crate::progress::update_progress;
use crate::AppState;

#[tauri::command]
#[specta::specta]
pub async fn download_file(
    id: String,
    url: String,
    path: PathBuf,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    token: Option<String>,
    finalize: Option<bool>,
    total_size: Option<u32>,
) -> Result<(), Error> {
    let progress_id = id.clone();
    let result: Result<(), Error> = async {
        let finalize = finalize.unwrap_or(true);
        info!("Downloading file from {}", url);
        let client = Client::new();

        // Dataset URLs from the catalog can contain raw spaces; percent-encode
        // them so every HTTP client parses the URL the same way.
        let url = url.replace(' ', "%20");
        let mut req = client.get(&url);
        // add Bearer if token is present
        if let Some(token) = token {
            let mut header_map = HeaderMap::new();
            header_map.insert("Authorization", format!("Bearer {token}").parse().unwrap());
            req = req.headers(header_map);
        }
        let res = req.send().await?.error_for_status()?;
        let total_size = if let Some(total_size) = total_size {
            Some(total_size as u64)
        } else {
            res.content_length()
        };

        let mut file: Vec<u8> = Vec::new();
        let mut downloaded: u64 = 0;
        let mut stream = res.bytes_stream();

        while let Some(item) = stream.next().await {
            let chunk = item?;
            file.extend_from_slice(&chunk);
            downloaded += chunk.len() as u64;
            if let Some(total_size) = total_size {
                let progress = ((downloaded as f32 / total_size as f32) * 100.0).min(100.0);
                update_progress(
                    &state.progress_state,
                    &app,
                    progress_id.clone(),
                    progress,
                    false,
                )?;
            }
        }

        let path = path.as_path();
        info!("Downloaded file to {}", path.display());

        save_downloaded_file(&url, path, file)?;

        if finalize {
            update_progress(&state.progress_state, &app, progress_id, 100.0, true)?;
        }
        Ok(())
    }
    .await;

    if result.is_err() {
        state.progress_state.remove(&id);
    }
    result
}

fn create_dir(path: &Path) -> Result<(), Error> {
    create_dir_all(path).map_err(|e| {
        Error::Io(Box::new(std::io::Error::new(
            e.kind(),
            format!("Could not create folder {}: {}", path.display(), e),
        )))
    })
}

fn write_file(path: &Path, file: Vec<u8>) -> Result<(), Error> {
    std::fs::write(path, file).map_err(|e| {
        Error::Io(Box::new(std::io::Error::new(
            e.kind(),
            format!("Could not save file to {}: {}", path.display(), e),
        )))
    })
}

fn save_downloaded_file(url: &str, path: &Path, file: Vec<u8>) -> Result<(), Error> {
    match archive_kind(url) {
        Some(ArchiveKind::Zip) => {
            create_dir(path)?;
            unzip_file(path, file)?;
        }
        Some(ArchiveKind::Tar) => {
            create_dir(path)?;
            let mut archive = tar::Archive::new(Cursor::new(file));
            archive.unpack(path)?;
        }
        Some(ArchiveKind::TarGz) => {
            create_dir(path)?;
            unpack_tar_gz(path, file)?;
        }
        None => {
            if let Some(parent) = path.parent() {
                create_dir(parent)?;
            }
            write_file(path, file)?;
        }
    }
    Ok(())
}

fn unpack_tar_gz(path: &Path, file: Vec<u8>) -> Result<(), Error> {
    let decoder = GzDecoder::new(Cursor::new(file));
    let mut archive = tar::Archive::new(decoder);
    archive.unpack(path)?;
    Ok(())
}

#[derive(Debug, PartialEq)]
enum ArchiveKind {
    Zip,
    Tar,
    TarGz,
}

fn archive_kind(url: &str) -> Option<ArchiveKind> {
    let path = url.split(['?', '#']).next().unwrap_or(url);

    if path.ends_with(".tar.gz") {
        Some(ArchiveKind::TarGz)
    } else if path.ends_with(".zip") {
        Some(ArchiveKind::Zip)
    } else if path.ends_with(".tar") {
        Some(ArchiveKind::Tar)
    } else {
        None
    }
}

fn unzip_file(path: &Path, file: Vec<u8>) -> Result<(), Error> {
    let mut archive = zip::ZipArchive::new(Cursor::new(file))?;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i)?;
        let outpath = path.join(file.mangled_name()?);
        if file.name()?.ends_with('/') {
            info!(
                "File {} extracted to \"{}\"",
                i,
                outpath.as_path().display()
            );
            create_dir_all(&outpath)?;
        } else {
            info!(
                "File {} extracted to \"{}\" ({} bytes)",
                i,
                outpath.as_path().display(),
                file.size()
            );
            if let Some(p) = outpath.parent() {
                if !p.exists() {
                    create_dir_all(p)?;
                }
            }
            let mut outfile = std::fs::File::create(&outpath)?;
            std::io::copy(&mut file, &mut outfile)?;
        }
    }
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn set_file_as_executable(_path: String) -> Result<(), Error> {
    #[cfg(unix)]
    {
        let path = Path::new(&_path);
        let metadata = std::fs::metadata(path)?;
        let mut permissions = metadata.permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(path, permissions)?;
    }
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn file_exists(path: String) -> Result<bool, Error> {
    Ok(Path::new(&path).exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_plain_file_creating_missing_parent_directories() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("engines/nested/file.bin");
        save_downloaded_file("https://example.com/file.bin", &path, b"hello".to_vec()).unwrap();
        assert_eq!(std::fs::read(path).unwrap(), b"hello");
    }

    #[test]
    fn reports_directory_creation_failure_with_the_path() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("blocker");
        std::fs::write(&blocker, b"not a directory").unwrap();
        let path = blocker.join("nested/file.bin");

        let message = save_downloaded_file("https://example.com/file.bin", &path, b"hello".to_vec())
            .unwrap_err()
            .to_string();

        assert!(message.contains("Could not create folder"), "{message}");
        assert!(message.contains("blocker"), "{message}");
    }
}

#[derive(Debug, Type, serde::Serialize)]
pub struct FileMetadata {
    pub last_modified: u32,
}

#[tauri::command]
#[specta::specta]
pub async fn get_file_metadata(path: String) -> Result<FileMetadata, Error> {
    let metadata = std::fs::metadata(path)?;
    let last_modified = metadata
        .modified()?
        .duration_since(std::time::SystemTime::UNIX_EPOCH)?;
    Ok(FileMetadata {
        last_modified: last_modified.as_secs() as u32,
    })
}
