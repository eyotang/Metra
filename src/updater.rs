//! Release discovery and signed package downloads, independent of the UI framework.
mod package;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use package::{Staged, Target};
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
const MAX_SIGNATURE_BYTES: usize = 4096;
const MAX_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct DownloadProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
    pub speed: u64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub version: Option<String>,
    pub notes: Option<String>,
    pub error: Option<String>,
    pub downloading: bool,
    pub progress: Option<DownloadProgress>,
    pub ready: bool,
    pub can_download: bool,
    pub portable: bool,
    #[serde(skip)]
    package: Option<(Target, String)>,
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

#[derive(Deserialize)]
struct Asset {
    url: String,
    signature: String,
}

#[derive(Deserialize)]
struct UpdateManifest {
    version: String,
    notes: Option<String>,
    #[serde(default)]
    platforms: std::collections::BTreeMap<String, serde_json::Value>,
}

#[derive(Default)]
struct Operation {
    retry_not_before: Option<Instant>,
    staged: Option<Staged>,
}

#[derive(Default)]
pub struct Updater {
    status: Mutex<UpdateStatus>,
    // Serialize checking, downloading and applying without blocking status reads.
    operation: Mutex<Operation>,
}

#[derive(Clone, Copy, PartialEq)]
enum Request {
    Background,
    Manual,
    Download,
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
fn parse_manifest(
    bytes: &[u8],
    current: &str,
    target: Option<Target>,
) -> Result<UpdateStatus, String> {
    let mut manifest: UpdateManifest =
        serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    let available = version(&manifest.version).ok_or("Invalid release version")?;
    let current = version(current).ok_or("Invalid current version")?;
    if available <= current {
        return Ok(UpdateStatus::default());
    }
    let package = if let Some(target) = target
        && let Some(value) = manifest.platforms.remove(target.key())
    {
        let asset: Asset = serde_json::from_value(value).map_err(|e| e.to_string())?;
        let signature = asset.signature.trim();
        if asset.url != target.url(&manifest.version)
            || signature.is_empty()
            || signature.len() > MAX_SIGNATURE_BYTES
        {
            return Err("Invalid package in update manifest".into());
        }
        decode_signature(signature)?;
        Some((target, signature.to_owned()))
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
        can_download: package.is_some(),
        portable: target == Some(Target::Portable),
        package,
        ..UpdateStatus::default()
    })
}
pub fn release_page(version: &str) -> Option<String> {
    self::version(version)?;
    Some(format!("{RELEASES_URL}/tag/v{version}"))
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

fn fetch_manifest(
    url: &str,
    current: &str,
    target: Option<Target>,
) -> Result<UpdateStatus, CheckError> {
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
    parse_manifest(&bytes, current, target).map_err(CheckError::from)
}

impl Updater {
    pub fn available_version(&self) -> Option<String> {
        self.status.lock().expect("update status").version.clone()
    }
    pub fn status(&self) -> UpdateStatus {
        self.status.lock().expect("update status").clone()
    }
    pub fn rate_limit_wait(&self) -> Option<Duration> {
        let deadline = self.operation.try_lock().ok()?.retry_not_before?;
        deadline
            .checked_duration_since(Instant::now())
            .filter(|wait| !wait.is_zero())
    }
    pub fn check(&self) {
        let _ = self.request(Request::Background, || {});
    }
    pub fn check_and_download(&self, changed: impl FnMut()) -> Result<(), String> {
        self.request(Request::Manual, changed)
    }
    pub fn download(&self, changed: impl FnMut()) -> Result<(), String> {
        self.request(Request::Download, changed)
    }
    fn request(&self, request: Request, changed: impl FnMut()) -> Result<(), String> {
        self.request_with(
            request,
            CLOUDFLARE_FEED_URL,
            |url| fetch_manifest(url, env!("CARGO_PKG_VERSION"), Target::current()),
            package::download,
            changed,
        )
    }
    fn request_with(
        &self,
        request: Request,
        primary: Option<&str>,
        fetch: impl FnMut(&str) -> Result<UpdateStatus, CheckError>,
        download: impl FnOnce(&str, &mut dyn FnMut(DownloadProgress)) -> Result<Vec<u8>, String>,
        mut changed: impl FnMut(),
    ) -> Result<(), String> {
        let mut op = self
            .operation
            .try_lock()
            .map_err(|_| "Update already in progress")?;
        if op.staged.is_some() {
            return Ok(());
        }
        if request != Request::Download {
            self.check_with(&mut op.retry_not_before, primary, fetch);
        }
        let status = self.status();
        if request == Request::Background {
            return Ok(());
        }
        // A failed check may leave a previous offer visible. Never auto-download it.
        if request == Request::Manual
            && let Some(error) = status.error
        {
            return Err(error);
        }
        let Some(version) = status.version else {
            return Ok(());
        };
        let Some((target, signature)) = status.package else {
            return self.open_release();
        };
        {
            let mut status = self.status.lock().expect("update status");
            status.downloading = true;
            status.error = None;
        }
        changed();
        let result = download(&target.url(&version), &mut |progress| {
            self.status.lock().expect("update status").progress = Some(progress);
            changed();
        })
        .and_then(|bytes| Staged::new(&bytes, &signature, target, version));
        let mut status = self.status.lock().expect("update status");
        status.downloading = false;
        status.progress = None;
        status.error = result.as_ref().err().cloned();
        op.staged = Some(result?);
        status.ready = true;
        Ok(())
    }
    fn check_with(
        &self,
        retry_not_before: &mut Option<Instant>,
        primary: Option<&str>,
        mut fetch: impl FnMut(&str) -> Result<UpdateStatus, CheckError>,
    ) {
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
            Ok(release) => {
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
                *self.status.lock().expect("update status") = release;
            }
            Err(error) => {
                crate::diagnostics::warn("updater.check_failed", &error);
                self.status.lock().expect("update status").error = Some(error);
            }
        }
    }
    pub fn supports_install(&self) -> bool {
        matches!(
            self.status.lock().expect("update status").package,
            Some((Target::Windows, _))
        )
    }
    pub fn open_release(&self) -> Result<(), String> {
        let version = self.available_version().ok_or("No update available")?;
        crate::desktop_actions::open_url(&release_page(&version).ok_or("Invalid version")?)
    }
    pub fn cancel(&self) {
        if let Ok(mut op) = self.operation.try_lock()
            && op.staged.take().is_some()
        {
            *self.status.lock().expect("update status") = UpdateStatus::default();
        }
    }
    /// Returns true only when the signed installer has taken over and Metra must exit.
    pub fn apply(&self) -> Result<bool, String> {
        let mut op = self
            .operation
            .try_lock()
            .map_err(|_| "Update already in progress")?;
        let staged = op.staged.as_mut().ok_or("No verified update ready")?;
        let result = staged.apply();
        let mut status = self.status.lock().expect("update status");
        match &result {
            Ok(_) => {
                op.staged = None;
                *status = UpdateStatus::default();
            }
            Err(error) => status.error = Some(error.clone()),
        }
        result
    }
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
        updater.check_with(
            &mut updater.operation.lock().unwrap().retry_not_before,
            None,
            |url| {
                assert_eq!(url, GITHUB_FEED_URL);
                Err(CheckError {
                    message: "rate limited".into(),
                    retry_not_before: Some(Instant::now() + Duration::from_secs(3600)),
                })
            },
        );
        updater.check_with(
            &mut updater.operation.lock().unwrap().retry_not_before,
            None,
            |_| panic!("request sent before the reset"),
        );
        assert_eq!(updater.status().error.as_deref(), Some("rate limited"));

        updater.operation.lock().unwrap().retry_not_before = Some(Instant::now());
        updater.check_with(
            &mut updater.operation.lock().unwrap().retry_not_before,
            None,
            |_| Ok(UpdateStatus::default()),
        );
        assert!(updater.status().error.is_none());
        assert!(updater.rate_limit_wait().is_none());
    }

    #[test]
    fn one_request_on_success_and_one_backup_on_failure() {
        let primary = "https://updates.example.org/latest.json";
        let updater = Updater::default();
        let mut requests = Vec::new();
        updater.check_with(
            &mut updater.operation.lock().unwrap().retry_not_before,
            Some(primary),
            |url| {
                requests.push(url.to_owned());
                Ok(UpdateStatus::default())
            },
        );
        assert_eq!(requests, [primary]);

        requests.clear();
        updater.check_with(
            &mut updater.operation.lock().unwrap().retry_not_before,
            Some(primary),
            |url| {
                requests.push(url.to_owned());
                if url == primary {
                    return Err(CheckError {
                        message: "primary rate limited".into(),
                        retry_not_before: Some(Instant::now() + Duration::from_secs(300)),
                    });
                }
                parse_manifest(
                    br#"{"version":"1.0.0","platforms":{}}"#,
                    "0.6.8",
                    Target::current(),
                )
                .map_err(Into::into)
            },
        );
        assert_eq!(requests, [primary, GITHUB_FEED_URL]);
        assert_eq!(updater.available_version().as_deref(), Some("1.0.0"));
        assert!(updater.status().error.is_none());
        updater.check_with(
            &mut updater.operation.lock().unwrap().retry_not_before,
            Some(primary),
            |_| panic!("ignored the primary cooldown"),
        );
    }

    #[test]
    #[ignore = "requires access to the official release endpoint using the host network configuration"]
    fn official_update_endpoint_is_reachable() {
        let status = fetch_manifest(GITHUB_FEED_URL, "0.0.0", Some(Target::Windows)).unwrap();
        assert!(status.version.is_some());
        assert!(status.can_download);
    }

    #[test]
    fn only_new_stable_versions_are_offered() {
        let mut stable = manifest("0.5.10");
        let parse = |value: &serde_json::Value| {
            parse_manifest(value.to_string().as_bytes(), "0.5.9", Target::current())
        };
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

    fn test_feed(target: Target) -> serde_json::Value {
        // Valid envelope, but not a valid signature for any real package.
        let mut feed = manifest("0.6.1");
        let mut packet = [0u8; 74];
        packet[..2].copy_from_slice(b"ED");
        let signature = STANDARD.encode(format!(
            "untrusted comment: test\n{}\ntrusted comment: test\n{}\n",
            STANDARD.encode(packet),
            STANDARD.encode([0u8; 64])
        ));
        feed["platforms"][target.key()] =
            json!({"url": target.url("0.6.1"), "signature": signature});
        feed
    }

    #[test]
    fn only_a_signed_package_for_this_target_and_exact_tag_is_accepted() {
        for target in [
            Target::Windows,
            Target::Portable,
            Target::Mac,
            Target::Linux,
        ] {
            let parse = |value: &serde_json::Value| {
                parse_manifest(value.to_string().as_bytes(), "0.6.0", Some(target))
            };
            assert!(!parse(&manifest("0.6.1")).unwrap().can_download);
            let mut feed = test_feed(target);
            let status = parse(&feed).unwrap();
            assert!(status.can_download);
            assert_eq!(status.portable, target == Target::Portable);
            let payload = serde_json::to_value(&status).unwrap();
            assert_eq!(payload["canDownload"], true);
            assert!(payload.get("package").is_none());
            feed["platforms"][target.key()]["url"] = json!(target.url("0.6.2"));
            assert!(parse(&feed).is_err());
            feed["platforms"][target.key()]["url"] = json!(target.url("0.6.1"));
            feed["platforms"][target.key()]["signature"] = json!("invalid");
            assert!(parse(&feed).is_err());
        }
        let legacy = test_feed(Target::Windows).to_string();
        for target in [
            Some(Target::Portable),
            Some(Target::Linux),
            Some(Target::Mac),
            None,
        ] {
            let status = parse_manifest(legacy.as_bytes(), "0.6.0", target).unwrap();
            assert_eq!(status.version.as_deref(), Some("0.6.1"));
            assert!(!status.can_download);
        }
    }

    #[test]
    fn manual_check_downloads_immediately_and_rejects_unverified_bytes() {
        let updater = Updater::default();
        let target = Target::Mac;
        let mut requests = Vec::new();
        let mut samples = Vec::new();
        let result = updater.request_with(
            Request::Manual,
            None,
            |url| {
                requests.push(url.to_owned());
                parse_manifest(
                    test_feed(target).to_string().as_bytes(),
                    "0.6.0",
                    Some(target),
                )
                .map_err(Into::into)
            },
            |url, progress| {
                assert_eq!(url, target.url("0.6.1"));
                assert!(updater.status().downloading);
                assert!(
                    updater
                        .download(|| panic!("a second transfer started"))
                        .is_err()
                );
                progress(DownloadProgress {
                    downloaded: 50,
                    total: Some(100),
                    speed: 10,
                });
                Ok(b"invalid".to_vec())
            },
            || samples.push(updater.status().progress),
        );
        assert!(result.is_err());
        assert_eq!(requests, [GITHUB_FEED_URL]);
        assert_eq!(samples.len(), 2);
        assert_eq!(samples[1].unwrap().downloaded, 50);
        let status = updater.status();
        assert!(!status.ready && !status.downloading && status.progress.is_none());
        assert!(status.error.is_some());
        assert!(updater.apply().is_err());
    }

    #[test]
    fn background_checks_current_versions_and_failed_rechecks_never_download() {
        let updater = Updater::default();
        let target = Target::Windows;
        let no_download =
            |_: &str, _: &mut dyn FnMut(DownloadProgress)| panic!("unexpected download");
        updater
            .request_with(
                Request::Background,
                None,
                |_| {
                    parse_manifest(
                        test_feed(target).to_string().as_bytes(),
                        "0.6.0",
                        Some(target),
                    )
                    .map_err(Into::into)
                },
                no_download,
                || panic!("background check emitted progress"),
            )
            .unwrap();
        assert!(updater.supports_install());
        assert!(
            updater
                .request_with(
                    Request::Manual,
                    None,
                    |_| Err(String::from("offline").into()),
                    no_download,
                    || {},
                )
                .is_err()
        );
        updater
            .request_with(
                Request::Manual,
                None,
                |_| Ok(UpdateStatus::default()),
                no_download,
                || {},
            )
            .unwrap();
        assert!(updater.available_version().is_none());
    }

    #[test]
    fn rejects_invalid_signatures_and_release_links() {
        assert!(verify_artifact(b"untrusted executable", "invalid").is_err());
        assert!(release_page("../../bad").is_none());
    }
}
