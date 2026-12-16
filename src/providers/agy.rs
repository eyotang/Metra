//! Google Antigravity CLI exposes quota windows via agy usage --json (1.5.22+).
#[cfg(any(windows, target_os = "macos"))]
use std::path::PathBuf;
use std::{
    io::{self, Read},
    process::Stdio,
    sync::{Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::{
    Detection, UsageProvider,
    discovery::{ResolvedExecutable, command_for, find_executable_with_override},
};
use crate::model::{Provider, ProviderSnapshot, ProviderStatus, QuotaWindow};

#[derive(Default)]
pub struct AgyProvider {
    cached: Mutex<Option<ResolvedExecutable>>,
}

impl AgyProvider {
    fn executable(&self) -> Option<ResolvedExecutable> {
        let mut cached = self.cached.lock().ok()?;
        if let Some(executable) = cached.as_ref().filter(|exe| exe.path().is_file()) {
            return Some(executable.clone());
        }
        let mut paths = Vec::new();
        if let Some(home) = dirs::home_dir() {
            paths.push(home.join(".local/bin/agy"));
        }
        #[cfg(windows)]
        if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            paths.push(local.join("agy/bin/agy.exe"));
        }
        #[cfg(target_os = "macos")]
        paths.extend([
            PathBuf::from("/opt/homebrew/bin/agy"),
            PathBuf::from("/usr/local/bin/agy"),
        ]);
        *cached = find_executable_with_override("METRA_AGY_PATH", &["agy"], &paths);
        cached.clone()
    }
}

impl UsageProvider for AgyProvider {
    fn login_executable(&self) -> Option<ResolvedExecutable> {
        self.executable()
    }

    fn detect(&self) -> Detection {
        let executable = self.executable().map(|exe| exe.path().to_owned());
        Detection {
            status: if executable.is_some() {
                ProviderStatus::Available
            } else {
                ProviderStatus::NotInstalled
            },
            executable,
            detail: None,
        }
    }

    fn account_status(&self) -> ProviderSnapshot {
        self.refresh()
    }

    fn refresh(&self) -> ProviderSnapshot {
        let result = self
            .executable()
            .ok_or(ProviderStatus::NotInstalled)
            .and_then(|exe| read_usage(&exe, Duration::from_secs(15)));
        let (status, quotas) = match result {
            Ok(quotas) => (ProviderStatus::Available, quotas),
            Err(status) => (status, Vec::new()),
        };
        ProviderSnapshot {
            provider: Provider::Agy,
            status,
            plan: None,
            captured_at: Utc::now(),
            quotas,
            tokens: None,
            cost: None,
            stale: false,
            message: None,
        }
    }
}

// Drain both pipes while the CLI runs so a large response cannot block its exit.
fn read_pipe(pipe: impl Read + Send + 'static) -> mpsc::Receiver<io::Result<Vec<u8>>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = pipe.take(256 * 1024).read_to_end(&mut bytes).map(|_| bytes);
        let _ = sender.send(result);
    });
    receiver
}

fn read_usage(
    exe: &ResolvedExecutable,
    timeout: Duration,
) -> Result<Vec<QuotaWindow>, ProviderStatus> {
    // Avoid prompt mode: an older CLI could submit "/usage" as a model prompt.
    let mut command = command_for(exe, &["usage", "--json"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| ProviderStatus::ProtocolError)?;
    let deadline = Instant::now() + timeout;
    let stdout = read_pipe(child.stdout.take().expect("piped stdout"));
    let stderr = read_pipe(child.stderr.take().expect("piped stderr"));
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ProviderStatus::ProtocolError);
            }
        }
    };
    let receive = |rx: mpsc::Receiver<io::Result<Vec<u8>>>| {
        rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .ok()
            .and_then(Result::ok)
            .ok_or(ProviderStatus::ProtocolError)
    };
    parse_usage(status.success(), &receive(stdout)?, &receive(stderr)?)
}

fn failure_status(bytes: &[u8]) -> Option<ProviderStatus> {
    let message = String::from_utf8_lossy(bytes).to_ascii_lowercase();
    let mentions = |markers: &[&str]| markers.iter().any(|s| message.contains(s));
    if mentions(&[
        "api key",
        "api_key",
        "unknown command",
        "unrecognized command",
        "unexpected argument",
        "unknown flag",
        "unknown option",
    ]) {
        Some(ProviderStatus::Unsupported)
    } else if mentions(&[
        "sign in",
        "not signed in",
        "please log in",
        "not logged in",
        "not authenticated",
        "authentication required",
        "not currently logged in",
        "not logged-in",
        "no credentials found",
        "unauthenticated",
        "login required",
        "agy login",
    ]) {
        Some(ProviderStatus::NotLoggedIn)
    } else if mentions(&["not supported", "not available", "unsupported"]) {
        Some(ProviderStatus::Unsupported)
    } else if mentions(&[
        "network",
        "connection refused",
        "timed out",
        "deadline exceeded",
    ]) {
        Some(ProviderStatus::NetworkError)
    } else {
        None
    }
}

fn parse_usage(
    success: bool,
    stdout: &[u8],
    stderr: &[u8],
) -> Result<Vec<QuotaWindow>, ProviderStatus> {
    let response = serde_json::from_slice::<Value>(stdout).ok();
    let Some(response) = response.filter(|r| success && r["status"] == "SUCCESS") else {
        // Only surface a known status. Diagnostics can contain private account details.
        return Err(failure_status(stderr)
            .or_else(|| failure_status(stdout))
            .unwrap_or(ProviderStatus::ProtocolError));
    };
    let command = &response["command"];
    if command["name"] != "usage" {
        return Err(ProviderStatus::ProtocolError);
    }
    let groups = command["data"]["groups"]
        .as_array()
        .ok_or(ProviderStatus::ProtocolError)?;
    let mut buckets = groups
        .iter()
        .filter_map(|g| g["buckets"].as_array())
        .flatten();
    let quotas: Vec<_> = buckets.clone().filter_map(quota_window).collect();
    // Count-only limits confirm sign-in even when no percentage can be displayed.
    if quotas.is_empty() && !buckets.any(|b| b["id"].is_string() && b["remaining_count"].is_u64()) {
        return Err(ProviderStatus::Unsupported);
    }
    Ok(quotas)
}

fn quota_window(bucket: &Value) -> Option<QuotaWindow> {
    // Some limits are counts without a capacity. Never invent a percentage for them.
    let remaining = bucket["remaining_fraction"]
        .as_f64()
        .filter(|v| (0.0..=1.0).contains(v))?;
    let id = bucket["id"].as_str()?;
    let family = if id.starts_with("gemini-") {
        "Gemini"
    } else if id.starts_with("3p-") {
        "Claude/GPT"
    } else {
        "Antigravity"
    };
    let window = bucket["window"]
        .as_str()
        .or_else(|| id.rsplit_once('-').map(|(_, window)| window));
    let (label, minutes) = match window {
        Some("5h") => (format!("{family} · 5h"), Some(300)),
        Some("weekly") => (format!("{family} · 7d"), Some(7 * 24 * 60)),
        _ => (family.to_owned(), None),
    };
    let reset = bucket["reset_time"]
        .as_str()
        .and_then(|time| DateTime::parse_from_rfc3339(time).ok())
        // A full quota whose window has not started uses the Unix epoch.
        .filter(|time| time.timestamp() > 0)
        .map(|time| time.with_timezone(&Utc));
    Some(QuotaWindow::from_used_percent(
        label,
        100.0 - remaining * 100.0,
        minutes,
        reset,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn usage(groups: Value) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "status": "SUCCESS",
            "command": {"name":"usage", "data":{"groups":groups}},
            "response": "private account summary"
        }))
        .unwrap()
    }

    #[test]
    fn separates_quota_groups_and_reads_fractions_and_reset_times() {
        let output = usage(json!([
            {"name":"Gemini Models","buckets":[
                {"id":"gemini-5h","window":"5h","remaining_fraction":0.7345,"reset_time":"2027-01-02T08:12:00+08:00"},
                {"id":"gemini-weekly","window":"weekly","remaining_fraction":0}
            ]},
            {"name":"Claude and GPT models","buckets":[
                {"id":"3p-5h","remaining_fraction":1,"reset_time":"1970-01-01T00:00:00Z"},
                {"id":"3p-weekly","remaining_fraction":0.5,"reset_time":"invalid"}
            ]}
        ]));
        let windows = parse_usage(true, &output, b"").unwrap();
        assert_eq!(windows.len(), 4);
        assert_eq!(windows[0].label, "Gemini · 5h");
        assert!((windows[0].remaining_percent - 73.45).abs() < 1e-6);
        assert!((windows[0].used_percent - 26.55).abs() < 1e-6);
        assert_eq!(windows[0].window_duration_mins, Some(300));
        assert_eq!(
            windows[0].resets_at.unwrap(),
            "2027-01-02T00:12:00Z".parse::<DateTime<Utc>>().unwrap()
        );
        assert_eq!(windows[1].remaining_percent, 0.);
        assert_eq!(windows[1].window_duration_mins, Some(10080));
        assert_eq!(windows[2].remaining_percent, 100.);
        assert_eq!(windows[3].label, "Claude/GPT · 7d");
        assert!(windows[1..].iter().all(|q| q.resets_at.is_none()));
    }

    #[test]
    fn never_fabricates_percentages_or_exposes_cli_diagnostics() {
        let counts = usage(json!([{"buckets":[{"id":"gemini-weekly","remaining_count":8}]}]));
        assert_eq!(parse_usage(true, &counts, b"").unwrap(), Vec::new());
        let output = usage(json!([{"buckets":[
            {"id":"gemini-5h","remaining_fraction":1.5},
            {"id":"3p-5h","remaining_fraction":null}
        ]}]));
        assert_eq!(
            parse_usage(true, &output, b""),
            Err(ProviderStatus::Unsupported)
        );
        assert_eq!(
            parse_usage(true, b"malformed", b""),
            Err(ProviderStatus::ProtocolError)
        );
        for (diagnostic, expected) in [
            (
                "Please sign in to view account usage.",
                ProviderStatus::NotLoggedIn,
            ),
            ("unexpected argument \"usage\"", ProviderStatus::Unsupported),
            (
                "Usage is not available with a Gemini API key",
                ProviderStatus::Unsupported,
            ),
            ("Network connection refused", ProviderStatus::NetworkError),
        ] {
            assert_eq!(
                parse_usage(false, b"", diagnostic.as_bytes()),
                Err(expected)
            );
        }
        assert_eq!(
            parse_usage(
                true,
                br#"{"status":"ERROR","response":"Run agy login"}"#,
                b""
            ),
            Err(ProviderStatus::NotLoggedIn)
        );
    }

    #[test]
    fn discovers_only_agy_and_respects_override() {
        // Run isolated children to avoid changing other tests' PATH and CLI overrides.
        if let Some(expected) = std::env::var_os("METRA_TEST_AGY_EXPECTED") {
            let provider = AgyProvider::default();
            let detection = provider.detect();
            if expected == "missing" {
                assert_eq!(detection.status, ProviderStatus::NotInstalled);
                assert_eq!(provider.refresh().status, ProviderStatus::NotInstalled);
            } else {
                assert_eq!(detection.status, ProviderStatus::Available);
                assert_eq!(
                    detection.executable.unwrap(),
                    std::path::PathBuf::from(expected)
                );
            }
            return;
        }
        let profile = tempfile::tempdir().unwrap();
        let bin = profile.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let agy = bin.join(if cfg!(windows) { "agy.exe" } else { "agy" });
        let custom = bin.join("explicit-agy");
        let installed = profile.path().join(if cfg!(windows) {
            "agy/bin/agy.exe"
        } else {
            ".local/bin/agy"
        });
        std::fs::create_dir_all(installed.parent().unwrap()).unwrap();
        for file in [
            bin.join("agent"),
            bin.join("antigravity"),
            agy.clone(),
            custom.clone(),
            installed.clone(),
        ] {
            std::fs::write(file, []).unwrap();
        }
        let check = |override_path: Option<&std::path::Path>, expected: &std::path::Path| {
            let mut command = std::process::Command::new(std::env::current_exe().unwrap());
            command
                .args([
                    "--exact",
                    "providers::agy::tests::discovers_only_agy_and_respects_override",
                ])
                .env("PATH", &bin)
                .env("HOME", profile.path())
                .env("LOCALAPPDATA", profile.path())
                .env("METRA_TEST_AGY_EXPECTED", expected)
                .env_remove("METRA_AGY_PATH");
            if let Some(path) = override_path {
                command.env("METRA_AGY_PATH", path);
            }
            assert!(command.status().unwrap().success());
        };
        check(None, &agy);
        check(Some(&custom), &custom);
        check(Some(&bin.join("missing")), std::path::Path::new("missing"));
        std::fs::remove_file(agy).unwrap();
        check(None, &installed);
    }

    #[cfg(unix)]
    #[test]
    fn only_calls_the_usage_subcommand_and_bounds_slow_probes() {
        use std::os::unix::fs::PermissionsExt;
        let profile = tempfile::tempdir().unwrap();
        let path = profile.path().join("agy");
        let fixture = usage(json!([{"buckets":[{"id":"gemini-5h","remaining_fraction":0.9}]}]));
        std::fs::write(&path, format!(
            "#!/bin/sh\n[ \"$*\" = 'usage --json' ] || exit 4\necho 'private note' >&2\necho '{}'\n",
            String::from_utf8(fixture).unwrap()
        )).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        let exe = ResolvedExecutable::from_path(path.clone());
        let provider = AgyProvider {
            cached: Mutex::new(Some(exe.clone())),
        };
        let snapshot = provider.refresh();
        assert_eq!(snapshot.quotas[0].remaining_percent, 90.);
        assert!(snapshot.message.is_none());
        assert!(
            !serde_json::to_string(&snapshot)
                .unwrap()
                .contains("private")
        );
        std::fs::write(&path, "#!/bin/sh\nwhile :; do :; done\n").unwrap();
        assert_eq!(
            read_usage(&exe, Duration::from_millis(50)),
            Err(ProviderStatus::ProtocolError)
        );
    }
}
