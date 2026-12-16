//! Shared native desktop operations; caller owns async scheduling and progress.
use std::{
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use crate::{
    i18n::I18n,
    model::{Provider, ProviderStatus},
    providers::discovery::command_for,
    service::RefreshService,
};

pub fn open_url(url: &str) -> Result<(), String> {
    let mut command = std::process::Command::new(if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    });
    command.arg(url);
    crate::providers::scrub_sensitive_child_environment(&mut command);
    command.spawn().map(|_| ()).map_err(|e| e.to_string())
}

fn login_command(provider: Provider) -> (&'static str, &'static [&'static str]) {
    match provider {
        Provider::Cursor => ("cursor-agent", &["login"]),
        Provider::Codex => ("codex", &["login"]),
        Provider::Claude => ("claude", &["auth", "login"]),
        Provider::Agy => ("agy", &["login"]),
    }
}

/// Only a click on an installed tool can launch its own authentication flow.
/// Command paths, arguments and URLs are never supplied by the webview.
pub fn login_provider(service: &RefreshService, provider: Provider) -> Result<(), String> {
    let payload = service.payload();
    if !payload.snapshot.login_candidates().contains(&provider) {
        return Ok(());
    }
    let t = I18n::new(payload.settings.ui_language);
    let failed = || {
        t.format(
            "provider.loginFailed",
            &[("provider", provider.name().into())],
        )
    };
    let Some(executable) = service.collector(provider).login_executable() else {
        if provider == Provider::Cursor {
            open_url("cursor://anysphere.cursor-deeplink/settings/plan-usage")
                .map_err(|_| failed())?;
            // The desktop protocol provides no completion callback. Never enable
            // credential access on behalf of a user who has not granted consent.
            return Ok(());
        }
        return Err(failed());
    };
    let (name, args) = login_command(provider);
    let command = command_for(&executable, args);
    if !wait_for_login(command, Duration::from_secs(300)) {
        return Err(t.format(
            "provider.loginManual",
            &[("command", format!("{name} {}", args.join(" ")))],
        ));
    }
    let snapshot = service.recheck_login(provider, |_, _| {});
    if snapshot.get(provider).status == ProviderStatus::Available {
        Ok(())
    } else {
        Err(failed())
    }
}

fn wait_for_login(mut command: Command, timeout: Duration) -> bool {
    // The CLI handles the browser exchange. Never capture URLs, tokens or codes.
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let Ok(mut child) = command.spawn() else {
        return false;
    };
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}
