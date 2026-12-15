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
const CLOUDFLARE_FEED_URL: Option<&str> = option_env!("METRA_UPDATE_FEED_URL");
const GITHUB_FEED_URL: &str =
    "https://github.com/eyotang/Metra/releases/latest/download/latest.json";
const RELEASES_URL: &str = "https://github.com/eyotang/Metra/releases";
const MAX_RELEASE_BYTES: u64 = 256 * 1024;
const MAX_RELEASE_NOTES_CHARS: usize = 8192;
#[cfg(any(windows, test))]
const MAX_SIGNATURE_BYTES: usize = 4096;
const MAX_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Clone, Debug, Default, Serialize)]
pub struct UpdateStatus {
    pub version: Option<String>,
    pub notes: Option<String>,
    pub error: Option<String>,
    pub downloading: bool,
    #[cfg(any(windows, test))]
    #[serde(skip)]
    windows_signature: Option<String>,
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
struct WindowsUpdate {
    url: String,
    signature: String,
}
#[cfg(any(windows, test))]
#[derive(Deserialize)]
struct Platforms {
    #[serde(rename = "windows-x86_64")]
    windows: Option<WindowsUpdate>,
}
#[derive(Deserialize)]
struct UpdateManifest {
    version: String,
    notes: Option<String>,
    #[cfg(any(windows, test))]
    platforms: Platforms,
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
fn parse_manifest(bytes: &[u8], current: &str) -> Result<UpdateStatus, String> {
    let manifest: UpdateManifest =
        serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    let available = version(&manifest.version).ok_or("Invalid release version")?;
    let current = version(current).ok_or("Invalid current version")?;
    if available <= current {
        return Ok(UpdateStatus::default());
    }
    #[cfg(any(windows, test))]
    let windows_signature = if let Some(installer) = manifest.platforms.windows {
        let signature = installer.signature.trim();
        if installer.url != windows_installer_url(&manifest.version)
            || signature.is_empty()
            || signature.len() > MAX_SIGNATURE_BYTES
        {
            return Err("Invalid Windows installer in update manifest".into());
        }
        decode_signature(signature)?;
        Some(signature.to_owned())
    } else {
        None
    };
    Ok(UpdateStatus {
        version: Some(manifest.version),
        notes: manifest
            .notes
            .as_deref()
            .map(str::trim)
            .filter(|notes| !notes.is_empty())
            .map(|notes| notes.chars().take(MAX_RELEASE_NOTES_CHARS).collect()),
        #[cfg(any(windows, test))]
        windows_signature,
        ..UpdateStatus::default()
    })
}
pub fn release_page(version: &str) -> Option<String> {
    self::version(version)?;
    Some(format!("{RELEASES_URL}/tag/v{version}"))
}
#[cfg(any(windows, test))]
fn windows_installer_url(version: &str) -> String {
    format!("{RELEASES_URL}/download/v{version}/Metra-{version}-windows-x64-setup.exe")
}
fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .https_only(true)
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

fn rate_limit_wait(status: StatusCode, headers: &HeaderMap, now: SystemTime) -> Option<Duration> {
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

fn fetch_manifest(url: &str, current: &str) -> Result<UpdateStatus, CheckError> {
    let response = client()?
        .get(url)
        .send()
        .map_err(|error| error.to_string())?;
    if let Err(error) = response.error_for_status_ref() {
        let wait = rate_limit_wait(response.status(), response.headers(), SystemTime::now());
        return Err(CheckError {
            message: error.to_string(),
            retry_not_before: wait.and_then(|delay| Instant::now().checked_add(delay)),
        });
    }
    let bytes = read_body(response, MAX_RELEASE_BYTES)?;
    parse_manifest(&bytes, current).map_err(CheckError::from)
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
        self.check_with(CLOUDFLARE_FEED_URL, |url| {
            fetch_manifest(url, env!("CARGO_PKG_VERSION"))
        });
    }
    fn check_with(
        &self,
        primary: Option<&str>,
        mut fetch: impl FnMut(&str) -> Result<UpdateStatus, CheckError>,
    ) {
        let Ok(mut retry_not_before) = self.retry_not_before.try_lock() else {
            return;
        };
        if retry_not_before.is_some_and(|deadline| deadline > Instant::now()) {
            return;
        }
        *retry_not_before = None;
        let mut request = |url: &str| {
            fetch(url).map_err(|error| {
                *retry_not_before = (*retry_not_before).max(error.retry_not_before);
                error.message
            })
        };
        let result = match primary.filter(|url| !url.is_empty() && *url != GITHUB_FEED_URL) {
            Some(url) => request(url).or_else(|error| {
                crate::diagnostics::warn("updater.primary_feed_unavailable", &error);
                request(GITHUB_FEED_URL)
            }),
            None => request(GITHUB_FEED_URL),
        };
        match result {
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
                crate::diagnostics::warn("updater.check_failed", &error);
                self.status.lock().expect("update status").error = Some(error);
            }
        }
    }
    pub fn supports_install(&self) -> bool {
        #[cfg(windows)]
        {
            self.status
                .lock()
                .expect("update status")
                .windows_signature
                .is_some()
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
            let (version, signature) = {
                let mut status = self.status.lock().map_err(|_| "Update state unavailable")?;
                if status.downloading {
                    return Err("Update already in progress".into());
                }
                let version = status.version.clone().ok_or("No update available")?;
                let signature = status
                    .windows_signature
                    .clone()
                    .ok_or("No signed installer for this release")?;
                status.downloading = true;
                (version, signature)
            };
            let result = (|| {
                let bytes = download(
                    client()?
                        .get(windows_installer_url(&version))
                        .timeout(Duration::from_secs(300)),
                    MAX_DOWNLOAD_BYTES,
                )?;
                verify_artifact(&bytes, &signature)?;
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
fn decode_signature(encoded: &str) -> Result<minisign_verify::Signature, String> {
    let raw = STANDARD
        .decode(encoded.trim())
        .map_err(|_| "Invalid update signature")?;
    minisign_verify::Signature::decode(
        std::str::from_utf8(&raw).map_err(|_| "Invalid update signature")?,
    )
    .map_err(|error| error.to_string())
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
    let signature = decode_signature(encoded_signature)?;
    public_key
        .verify(bytes, &signature, true)
        .map_err(|error| error.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn manifest(version: &str) -> serde_json::Value {
        json!({"version": version, "notes": "Changes", "platforms": {}})
    }

    #[test]
    fn rate_limit_headers_set_a_minimum_wait() {
        let now = UNIX_EPOCH + Duration::from_secs(1000);
        let mut headers = HeaderMap::new();
        headers.insert("retry-after", "600".parse().unwrap());
        let wait = |status, headers: &HeaderMap| rate_limit_wait(status, headers, now);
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
    fn a_check_during_the_servers_wait_reuses_the_error_without_a_request() {
        let updater = Updater::default();
        updater.check_with(None, |url| {
            assert_eq!(url, GITHUB_FEED_URL);
            Err(CheckError {
                message: "rate limited".into(),
                retry_not_before: Some(Instant::now() + Duration::from_secs(3600)),
            })
        });
        updater.check_with(None, |_| panic!("request sent before the reset"));
        assert_eq!(updater.status().error.as_deref(), Some("rate limited"));

        *updater.retry_not_before.lock().unwrap() = Some(Instant::now());
        updater.check_with(None, |_| Ok(UpdateStatus::default()));
        assert!(updater.status().error.is_none());
        assert!(updater.rate_limit_wait().is_none());
    }

    #[test]
    fn one_request_on_success_and_one_backup_on_failure() {
        let primary = "https://updates.example.org/latest.json";
        let updater = Updater::default();
        let mut requests = Vec::new();
        updater.check_with(Some(primary), |url| {
            requests.push(url.to_owned());
            Ok(UpdateStatus::default())
        });
        assert_eq!(requests, [primary]);

        requests.clear();
        updater.check_with(Some(primary), |url| {
            requests.push(url.to_owned());
            if url == primary {
                return Err(CheckError {
                    message: "primary rate limited".into(),
                    retry_not_before: Some(Instant::now() + Duration::from_secs(300)),
                });
            }
            parse_manifest(br#"{"version":"1.0.0","platforms":{}}"#, "0.6.8").map_err(Into::into)
        });
        assert_eq!(requests, [primary, GITHUB_FEED_URL]);
        assert_eq!(updater.available_version().as_deref(), Some("1.0.0"));
        assert!(updater.status().error.is_none());
        updater.check_with(Some(primary), |_| panic!("ignored the primary cooldown"));
    }

    #[test]
    #[ignore = "requires access to the official release endpoint using the host network configuration"]
    fn official_update_endpoint_is_reachable() {
        let status = fetch_manifest(GITHUB_FEED_URL, "0.0.0").unwrap();
        assert!(status.version.is_some());
        assert!(status.windows_signature.is_some());
    }

    #[test]
    fn only_new_stable_versions_are_offered() {
        let mut stable = manifest("0.5.10");
        let parse =
            |value: &serde_json::Value| parse_manifest(value.to_string().as_bytes(), "0.5.9");
        let status = parse(&stable).unwrap();
        assert_eq!(status.version.as_deref(), Some("0.5.10"));
        assert_eq!(status.notes.as_deref(), Some("Changes"));
        for tag in ["0.5.8", "0.5.9"] {
            assert!(parse(&manifest(tag)).unwrap().version.is_none());
        }
        stable.as_object_mut().unwrap().remove("notes");
        assert!(parse(&stable).unwrap().notes.is_none());
        for tag in ["../bad", "0.6.0-beta", "v0.6.0", "1.0", "01.0.0", "1.0.0.1"] {
            assert!(parse(&manifest(tag)).is_err());
        }
    }

    #[test]
    fn in_app_install_requires_a_signature_and_the_expected_tagged_installer() {
        let mut feed = manifest("0.6.1");
        let parse =
            |value: &serde_json::Value| parse_manifest(value.to_string().as_bytes(), "0.6.0");
        assert!(parse(&feed).unwrap().windows_signature.is_none());
        // A syntactically valid Minisign envelope. Installation independently verifies the binary.
        let mut packet = [0u8; 74];
        packet[..2].copy_from_slice(b"ED");
        let signature = STANDARD.encode(format!(
            "untrusted comment: test\n{}\ntrusted comment: test\n{}\n",
            STANDARD.encode(packet),
            STANDARD.encode([0u8; 64])
        ));
        feed["platforms"]["windows-x86_64"] =
            json!({"url": windows_installer_url("0.6.1"), "signature": signature});
        assert_eq!(
            parse(&feed).unwrap().windows_signature.as_deref(),
            Some(signature.as_str())
        );
        feed["platforms"]["windows-x86_64"]["url"] = json!(windows_installer_url("0.6.2"));
        assert!(parse(&feed).is_err());
        feed["platforms"]["windows-x86_64"]["url"] = json!(windows_installer_url("0.6.1"));
        feed["platforms"]["windows-x86_64"]["signature"] = json!("invalid");
        assert!(parse(&feed).is_err());
    }

    #[test]
    fn rejects_invalid_signatures_and_release_links() {
        assert!(verify_artifact(b"untrusted executable", "invalid").is_err());
        assert!(release_page("../../bad").is_none());
    }
}
