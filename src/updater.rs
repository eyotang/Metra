//! Release discovery and signed Windows installation, independent of the UI framework.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use reqwest::{StatusCode, blocking::Response, header::HeaderMap};
use serde::{Deserialize, Serialize};
use std::{
    io::Read,
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const UPDATE_PUBLIC_KEY: &str = include_str!("../assets/update-public-key.txt");
const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/eyotang/Metra/releases/latest";
const RELEASES_URL: &str = "https://github.com/eyotang/Metra/releases";
const MAX_RELEASE_BYTES: u64 = 256 * 1024;
const MAX_RELEASE_NOTES_CHARS: usize = 8192;
#[cfg(windows)]
const MAX_SIGNATURE_BYTES: u64 = 4096;
const MAX_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Clone, Debug, Default, Serialize)]
pub struct UpdateStatus {
    pub version: Option<String>,
    pub notes: Option<String>,
    pub error: Option<String>,
    pub downloading: bool,
    #[cfg(any(windows, test))]
    #[serde(skip)]
    windows_installer: bool,
}

#[derive(Debug)]
struct CheckError {
    message: String,
    retry_not_before: Option<Instant>,
}

impl From<String> for CheckError {
    fn from(message: String) -> Self {
        Self {
            message,
            retry_not_before: None,
        }
    }
}

#[cfg(any(windows, test))]
#[derive(Deserialize)]
struct ReleaseAsset {
    name: String,
    state: String,
    size: u64,
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    body: Option<String>,
    #[cfg(any(windows, test))]
    assets: Vec<ReleaseAsset>,
}
#[derive(Default)]
pub struct Updater {
    status: Mutex<UpdateStatus>,
    // Held during the request so concurrent checks share one attempt and its cooldown.
    retry_not_before: Mutex<Option<Instant>>,
}

fn version(value: &str) -> Option<[u64; 3]> {
    let parts = value
        .split('.')
        .map(|part| {
            if part.is_empty()
                || !part.bytes().all(|byte| byte.is_ascii_digit())
                || (part.len() > 1 && part.starts_with('0'))
            {
                None
            } else {
                part.parse().ok()
            }
        })
        .collect::<Option<Vec<_>>>()?;
    parts.try_into().ok()
}
fn parse_release(bytes: &[u8], current: &str) -> Result<UpdateStatus, String> {
    let release: Release = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    if release.draft || release.prerelease {
        return Ok(UpdateStatus::default());
    }
    let tag = release
        .tag_name
        .strip_prefix('v')
        .ok_or("Invalid release tag")?;
    let available = version(tag).ok_or("Invalid release version")?;
    let current = version(current).ok_or("Invalid current version")?;
    if available <= current {
        return Ok(UpdateStatus::default());
    }
    #[cfg(any(windows, test))]
    let windows_installer = {
        let installer = windows_installer_name(tag);
        let signature = format!("{installer}.sig");
        [installer, signature].iter().all(|name| {
            release
                .assets
                .iter()
                .any(|asset| asset.name == *name && asset.state == "uploaded" && asset.size > 0)
        })
    };
    Ok(UpdateStatus {
        version: Some(tag.into()),
        notes: release
            .body
            .as_deref()
            .map(str::trim)
            .filter(|notes| !notes.is_empty())
            .map(|notes| notes.chars().take(MAX_RELEASE_NOTES_CHARS).collect()),
        #[cfg(any(windows, test))]
        windows_installer,
        ..UpdateStatus::default()
    })
}
pub fn release_page(version: &str) -> Option<String> {
    self::version(version)?;
    Some(format!("{RELEASES_URL}/tag/v{version}"))
}
#[cfg(any(windows, test))]
fn windows_installer_name(version: &str) -> String {
    format!("Metra-{version}-windows-x64-setup.exe")
}
fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(concat!("Metra/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 || attempt.url().scheme() != "https" {
                attempt.error("Invalid update redirect")
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(|error| error.to_string())
}
fn read_body(response: Response, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    response
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > limit {
        return Err("Update response exceeds the size limit".into());
    }
    Ok(bytes)
}

#[cfg(windows)]
fn download(request: reqwest::blocking::RequestBuilder, limit: u64) -> Result<Vec<u8>, String> {
    let response = request
        .send()
        .and_then(Response::error_for_status)
        .map_err(|e| e.to_string())?;
    read_body(response, limit)
}

fn github_rate_limit_wait(
    status: StatusCode,
    headers: &HeaderMap,
    now: SystemTime,
) -> Option<Duration> {
    if !matches!(
        status,
        StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS
    ) {
        return None;
    }
    let seconds = |name: &str| headers.get(name)?.to_str().ok()?.parse::<u64>().ok();
    let retry_after = seconds("retry-after").map(Duration::from_secs);
    let reset_wait = if seconds("x-ratelimit-remaining") == Some(0) {
        seconds("x-ratelimit-reset").and_then(|stamp| {
            UNIX_EPOCH
                .checked_add(Duration::from_secs(stamp))?
                .duration_since(now)
                .ok()
        })
    } else {
        None
    };
    retry_after.max(reset_wait)
}

fn fetch_latest_release(current: &str) -> Result<UpdateStatus, CheckError> {
    let response = client()?
        .get(LATEST_RELEASE_URL)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .map_err(|error| error.to_string())?;
    if let Err(error) = response.error_for_status_ref() {
        let wait = github_rate_limit_wait(response.status(), response.headers(), SystemTime::now());
        return Err(CheckError {
            message: error.to_string(),
            retry_not_before: wait.and_then(|delay| Instant::now().checked_add(delay)),
        });
    }
    let bytes = read_body(response, MAX_RELEASE_BYTES)?;
    parse_release(&bytes, current).map_err(CheckError::from)
}

impl Updater {
    pub fn available_version(&self) -> Option<String> {
        self.status.lock().expect("update status").version.clone()
    }
    pub fn status(&self) -> UpdateStatus {
        self.status.lock().expect("update status").clone()
    }
    pub fn rate_limit_wait(&self) -> Option<Duration> {
        let deadline = *self.retry_not_before.try_lock().ok()?;
        deadline?
            .checked_duration_since(Instant::now())
            .filter(|wait| !wait.is_zero())
    }
    pub fn check(&self) {
        self.check_with(|| fetch_latest_release(env!("CARGO_PKG_VERSION")));
    }
    fn check_with(&self, fetch: impl FnOnce() -> Result<UpdateStatus, CheckError>) {
        let Ok(mut retry_not_before) = self.retry_not_before.try_lock() else {
            return;
        };
        if retry_not_before.is_some_and(|deadline| deadline > Instant::now()) {
            return;
        }
        *retry_not_before = None;
        match fetch() {
            Ok(mut release) => {
                crate::diagnostics::info(
                    if release.version.is_some() {
                        "updater.available"
                    } else {
                        "updater.current"
                    },
                    format!(
                        "current={} available={}",
                        env!("CARGO_PKG_VERSION"),
                        release.version.as_deref().unwrap_or("none")
                    ),
                );
                let mut status = self.status.lock().expect("update status");
                release.downloading = status.downloading;
                *status = release;
            }
            Err(error) => {
                crate::diagnostics::warn("updater.check_failed", &error.message);
                *retry_not_before = error.retry_not_before;
                self.status.lock().expect("update status").error = Some(error.message);
            }
        }
    }
    pub fn supports_install(&self) -> bool {
        #[cfg(windows)]
        {
            self.status.lock().expect("update status").windows_installer
                && is_installed_windows_x64()
        }
        #[cfg(not(windows))]
        false
    }
    pub fn install_windows(&self) -> Result<(), String> {
        #[cfg(not(windows))]
        return Err("This distribution uses manual updates".into());
        #[cfg(windows)]
        {
            if !is_installed_windows_x64() {
                return Err("Portable installations use manual updates".into());
            }
            let version = {
                let mut status = self.status.lock().map_err(|_| "Update state unavailable")?;
                if status.downloading {
                    return Err("Update already in progress".into());
                }
                let version = status.version.clone().ok_or("No update available")?;
                if !status.windows_installer {
                    return Err("No signed installer for this release".into());
                }
                status.downloading = true;
                version
            };
            let result = (|| {
                let installer_name = windows_installer_name(&version);
                let url = format!("{RELEASES_URL}/download/v{version}/{installer_name}");
                let client = client()?;
                let signature = download(client.get(format!("{url}.sig")), MAX_SIGNATURE_BYTES)?;
                let signature =
                    std::str::from_utf8(&signature).map_err(|_| "Invalid update signature")?;
                let bytes = download(
                    client.get(url).timeout(Duration::from_secs(300)),
                    MAX_DOWNLOAD_BYTES,
                )?;
                verify_artifact(&bytes, signature)?;
                let directory = tempfile::Builder::new()
                    .prefix("metra-update-")
                    .tempdir()
                    .map_err(|error| error.to_string())?;
                let installer = directory.path().join("Metra-setup.exe");
                std::fs::write(&installer, bytes).map_err(|error| error.to_string())?;
                let mut command = std::process::Command::new(&installer);
                crate::providers::scrub_sensitive_child_environment(&mut command);
                command
                    .args(["/S", "/NS"])
                    .spawn()
                    .map_err(|error| error.to_string())?;
                // The installer owns its staged files until it finishes after this process exits.
                let _ = directory.keep();
                Ok(())
            })();
            let mut status = self.status.lock().map_err(|_| "Update state unavailable")?;
            status.downloading = false;
            status.error = result.as_ref().err().cloned();
            result
        }
    }
}
#[cfg(windows)]
fn is_installed_windows_x64() -> bool {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return false;
    };
    let expected = std::path::PathBuf::from(local).join("Metra");
    cfg!(target_arch = "x86_64")
        && std::env::current_exe().is_ok_and(|path| path.parent() == Some(expected.as_path()))
}
pub fn verify_artifact(bytes: &[u8], encoded_signature: &str) -> Result<(), String> {
    if bytes.is_empty() || bytes.len() as u64 > MAX_DOWNLOAD_BYTES {
        return Err("Invalid update download size".into());
    }
    let public_key = STANDARD
        .decode(UPDATE_PUBLIC_KEY.trim())
        .map_err(|_| "Invalid update public key")?;
    let public_key = minisign_verify::PublicKey::decode(
        std::str::from_utf8(&public_key).map_err(|_| "Invalid update public key")?,
    )
    .map_err(|error| error.to_string())?;
    let signature = STANDARD
        .decode(encoded_signature.trim())
        .map_err(|_| "Invalid update signature")?;
    let signature = minisign_verify::Signature::decode(
        std::str::from_utf8(&signature).map_err(|_| "Invalid update signature")?,
    )
    .map_err(|error| error.to_string())?;
    public_key
        .verify(bytes, &signature, true)
        .map_err(|error| error.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release(tag: &str) -> serde_json::Value {
        json!({
            "tag_name": tag, "draft": false, "prerelease": false,
            "body": "Changes", "assets": []
        })
    }

    #[test]
    fn rate_limit_headers_set_a_minimum_wait() {
        let now = UNIX_EPOCH + Duration::from_secs(1000);
        let mut headers = HeaderMap::new();
        headers.insert("retry-after", "600".parse().unwrap());
        let wait = |status, headers: &HeaderMap| github_rate_limit_wait(status, headers, now);
        assert_eq!(
            wait(StatusCode::TOO_MANY_REQUESTS, &headers),
            Some(Duration::from_secs(600))
        );
        headers.insert("x-ratelimit-remaining", "0".parse().unwrap());
        headers.insert("x-ratelimit-reset", "1900".parse().unwrap());
        assert_eq!(
            wait(StatusCode::FORBIDDEN, &headers),
            Some(Duration::from_secs(900))
        );
        assert_eq!(wait(StatusCode::NOT_FOUND, &headers), None);
        headers.remove("retry-after");
        assert_eq!(
            wait(StatusCode::FORBIDDEN, &headers),
            Some(Duration::from_secs(900))
        );
        headers.insert("x-ratelimit-remaining", "12".parse().unwrap());
        assert_eq!(wait(StatusCode::FORBIDDEN, &headers), None);
        headers.insert("x-ratelimit-remaining", "0".parse().unwrap());
        headers.insert("x-ratelimit-reset", "900".parse().unwrap());
        headers.insert("retry-after", "invalid".parse().unwrap());
        assert_eq!(wait(StatusCode::TOO_MANY_REQUESTS, &headers), None);
    }

    #[test]
    fn a_check_during_githubs_wait_reuses_the_error_without_a_request() {
        let updater = Updater::default();
        updater.check_with(|| {
            Err(CheckError {
                message: "rate limited".into(),
                retry_not_before: Some(Instant::now() + Duration::from_secs(3600)),
            })
        });
        updater.check_with(|| panic!("request sent before GitHub's reset"));
        assert_eq!(updater.status().error.as_deref(), Some("rate limited"));

        *updater.retry_not_before.lock().unwrap() = Some(Instant::now());
        updater.check_with(|| Ok(UpdateStatus::default()));
        assert!(updater.status().error.is_none());
        assert!(updater.rate_limit_wait().is_none());
    }

    #[test]
    #[ignore = "requires access to the official release endpoint using the host network configuration"]
    fn official_update_endpoint_is_reachable() {
        let status = fetch_latest_release("0.0.0").unwrap();
        assert!(status.version.is_some());
        assert!(status.windows_installer);
    }

    #[test]
    fn only_new_stable_versions_are_offered() {
        let mut stable = release("v0.5.10");
        let parse =
            |value: &serde_json::Value| parse_release(value.to_string().as_bytes(), "0.5.9");
        let status = parse(&stable).unwrap();
        assert_eq!(status.version.as_deref(), Some("0.5.10"));
        assert_eq!(status.notes.as_deref(), Some("Changes"));
        for tag in ["v0.5.8", "v0.5.9"] {
            assert!(parse(&release(tag)).unwrap().version.is_none());
        }
        stable["draft"] = json!(true);
        assert!(parse(&stable).unwrap().version.is_none());
        let mut preview = release("v0.6.0-beta");
        preview["prerelease"] = json!(true);
        assert!(parse(&preview).unwrap().version.is_none());
        for tag in ["../bad", "0.6.0", "v1.0", "v01.0.0", "v1.0.0.1"] {
            assert!(parse(&release(tag)).is_err());
        }
    }

    #[test]
    fn in_app_install_requires_both_assets_from_the_selected_release() {
        let mut release = release("v0.6.1");
        release["assets"] = json!([
            {"name": "Metra-0.6.1-windows-x64-setup.exe", "state": "uploaded", "size": 30},
            {"name": "Metra-0.6.0-windows-x64-setup.exe.sig", "state": "uploaded", "size": 10}
        ]);
        let parse = |value: &serde_json::Value| {
            parse_release(value.to_string().as_bytes(), "0.6.0").unwrap()
        };
        assert!(!parse(&release).windows_installer);
        release["assets"][1]["name"] = json!("Metra-0.6.1-windows-x64-setup.exe.sig");
        release["assets"][1]["state"] = json!("starter");
        assert!(!parse(&release).windows_installer);
        release["assets"][1]["state"] = json!("uploaded");
        assert!(parse(&release).windows_installer);
        release["assets"][1]["size"] = json!(0);
        let status = parse(&release);
        assert!(!status.windows_installer);
        assert_eq!(status.version.as_deref(), Some("0.6.1"));
    }

    #[test]
    fn rejects_invalid_signatures_and_release_links() {
        assert!(verify_artifact(b"untrusted executable", "invalid").is_err());
        assert!(release_page("../../bad").is_none());
    }
}
