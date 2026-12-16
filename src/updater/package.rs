//! Only the fixed, tagged artifact for this distribution may be downloaded.
use super::{DownloadProgress, MAX_DOWNLOAD_BYTES, RELEASES_URL, client, verify_artifact};
use std::{
    fs::File,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Windows,
    Portable,
    Mac,
    Linux,
}

impl Target {
    pub(super) fn current() -> Option<Self> {
        if cfg!(all(windows, target_arch = "x86_64")) {
            let local = std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Metra"));
            if local.is_some_and(|dir| {
                std::env::current_exe().is_ok_and(|exe| exe.parent() == Some(&dir))
            }) {
                Some(Self::Windows)
            } else {
                Some(Self::Portable)
            }
        } else if cfg!(target_os = "macos") {
            Some(Self::Mac)
        } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            Some(Self::Linux)
        } else {
            None
        }
    }

    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Windows => "windows-x86_64",
            Self::Portable => "windows-x86_64-portable",
            Self::Mac => "darwin-universal",
            Self::Linux => "linux-x86_64",
        }
    }

    fn filename(self, version: &str) -> String {
        let suffix = match self {
            Self::Windows => "windows-x64-setup.exe",
            Self::Portable => "windows-x64-portable.exe",
            Self::Mac => "macos-universal.dmg",
            Self::Linux => "linux-x64.deb",
        };
        format!("Metra-{version}-{suffix}")
    }

    pub(super) fn url(self, version: &str) -> String {
        format!(
            "{RELEASES_URL}/download/v{version}/{}",
            self.filename(version)
        )
    }
}

pub(super) fn download(
    url: &str,
    progress: &mut dyn FnMut(DownloadProgress),
) -> Result<Vec<u8>, String> {
    let response = client()?
        .get(url)
        .timeout(Duration::from_secs(300))
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|e| e.to_string())?;
    let total = response.content_length();
    read_download(response, total, progress)
}

fn read_download(
    mut reader: impl Read,
    total: Option<u64>,
    progress: &mut dyn FnMut(DownloadProgress),
) -> Result<Vec<u8>, String> {
    if total.is_some_and(|size| size == 0 || size > MAX_DOWNLOAD_BYTES) {
        return Err("Invalid update download size".into());
    }
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 64 * 1024];
    let mut last = Instant::now();
    let mut last_bytes = 0;
    progress(DownloadProgress {
        downloaded: 0,
        total,
        speed: 0,
    });
    loop {
        let count = reader.read(&mut chunk).map_err(|e| e.to_string())?;
        if count == 0 && total.is_some() {
            break;
        }
        let downloaded = (bytes.len() + count) as u64;
        if downloaded > total.unwrap_or(MAX_DOWNLOAD_BYTES) {
            return Err("Update response exceeds the size limit".into());
        }
        bytes.extend_from_slice(&chunk[..count]);
        let elapsed = last.elapsed();
        if elapsed >= Duration::from_millis(250)
            || total == Some(downloaded)
            || (count == 0 && downloaded != last_bytes)
        {
            let speed =
                ((downloaded - last_bytes) as f64 / elapsed.as_secs_f64().max(0.001)) as u64;
            last = Instant::now();
            last_bytes = downloaded;
            progress(DownloadProgress {
                downloaded,
                total,
                speed,
            });
        }
        if count == 0 {
            break;
        }
    }
    if bytes.is_empty() || total.is_some_and(|size| bytes.len() as u64 != size) {
        return Err("Incomplete update download".into());
    }
    Ok(bytes)
}

// An anonymous file keeps the verified bytes private while the user decides.
// Dropping it on cancellation or exit removes the download.
pub(super) struct Staged {
    file: File,
    target: Target,
    version: String,
}

impl Staged {
    pub(super) fn new(
        bytes: &[u8],
        signature: &str,
        target: Target,
        version: String,
    ) -> Result<Self, String> {
        verify_artifact(bytes, signature)?;
        let mut file = tempfile::tempfile().map_err(|e| e.to_string())?;
        file.write_all(bytes).map_err(|e| e.to_string())?;
        Ok(Self {
            file,
            target,
            version,
        })
    }

    pub(super) fn apply(&mut self) -> Result<bool, String> {
        self.file.rewind().map_err(|e| e.to_string())?;
        if self.target == Target::Windows {
            let directory = tempfile::Builder::new()
                .prefix("metra-update-")
                .tempdir()
                .map_err(|e| e.to_string())?;
            let installer = directory.path().join("Metra-setup.exe");
            let mut output = File::create_new(&installer).map_err(|e| e.to_string())?;
            std::io::copy(&mut self.file, &mut output).map_err(|e| e.to_string())?;
            drop(output);
            let mut command = Command::new(&installer);
            crate::providers::scrub_sensitive_child_environment(&mut command);
            command
                .args(["/S", "/NS"])
                .spawn()
                .map_err(|e| e.to_string())?;
            // NSIS runs after Metra exits and restarts it via the installation hook.
            let _ = directory.keep();
            return Ok(true);
        }
        let directory = dirs::download_dir()
            .or_else(|| dirs::home_dir().map(|home| home.join("Downloads")))
            .ok_or("Downloads folder is unavailable")?;
        let path = save_download(
            &mut self.file,
            &directory,
            &self.target.filename(&self.version),
        )
        .map_err(|e| e.to_string())?;
        let mut command = match self.target {
            Target::Mac => Command::new("/usr/bin/open"),
            Target::Linux => Command::new("xdg-open"),
            Target::Portable => {
                let mut command = Command::new("explorer.exe");
                command.arg("/select,");
                command
            }
            Target::Windows => unreachable!(),
        };
        crate::providers::scrub_sensitive_child_environment(&mut command);
        command.arg(path).spawn().map_err(|e| e.to_string())?;
        Ok(false)
    }
}

fn save_download(file: &mut File, directory: &Path, filename: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(directory)?;
    let mut temp = tempfile::NamedTempFile::new_in(directory)?;
    std::io::copy(file, &mut temp)?;
    // Publish the complete file atomically, without overwriting a previous download.
    for index in 0..100 {
        let path = if index == 0 {
            directory.join(filename)
        } else {
            directory.join(format!("{index}-{filename}"))
        };
        match temp.persist_noclobber(&path) {
            Ok(_) => return Ok(path),
            Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
                temp = error.file
            }
            Err(error) => return Err(error.error),
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_reports_bytes_with_and_without_content_length() {
        for total in [Some(6), None] {
            let mut samples = Vec::new();
            let bytes = read_download(&b"sample"[..], total, &mut |p| samples.push(p)).unwrap();
            assert_eq!(bytes, b"sample");
            assert_eq!(samples[0].downloaded, 0);
            let last = samples.last().unwrap();
            assert_eq!(last.downloaded, 6);
            assert_eq!(last.total, total);
            assert!(last.speed > 0);
        }
    }

    #[test]
    fn invalid_sizes_and_incomplete_downloads_are_rejected() {
        for size in [0, 2, 7, MAX_DOWNLOAD_BYTES + 1] {
            assert!(read_download(&b"sample"[..], Some(size), &mut |_| {}).is_err());
        }
        assert!(read_download(std::io::empty(), None, &mut |_| {}).is_err());
    }

    #[test]
    fn saving_to_downloads_preserves_previous_files_and_package_extension() {
        let directory = tempfile::tempdir().unwrap();
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(b"new").unwrap();
        file.rewind().unwrap();
        let name = Target::Mac.filename("1.0.0");
        let existing = directory.path().join(&name);
        std::fs::write(&existing, b"old").unwrap();
        let path = save_download(&mut file, directory.path(), &name).unwrap();
        assert_eq!(path.extension().unwrap(), "dmg");
        assert_eq!(std::fs::read(path).unwrap(), b"new");
        assert_eq!(std::fs::read(existing).unwrap(), b"old");
    }
}
