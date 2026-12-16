#![cfg(unix)]

use metra_lib::{
    desktop_actions::login_provider,
    model::Provider::{self, *},
    service::RefreshService,
    settings::SettingsStore,
};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

// The helper process sees only the fixture CLIs and a fresh home. Each CLI
// accepts exactly its own login command and exposes a separate status check.
const CLI: &str = r#"#!/bin/sh
set -eu
tool=$(basename "$0")
printf '%s %s\n' "$tool" "$*" >> "$HOME/calls"
signed=false
if [ -f "$HOME/$tool.ready" ]; then signed=true; fi
case "$tool $*" in
    "cursor-agent login"|"codex login"|"claude auth login"|"agy login")
        if [ -e "$HOME/cancel" ]; then echo 'private diagnostic' >&2; exit 1; fi
        if [ ! -e "$HOME/incomplete" ]; then : > "$HOME/$tool.ready"; fi
        ;;
    "cursor-agent status"|"claude auth status --json")
        printf '{"loggedIn":%s}\n' "$signed"
        ;;
    "agy usage --json")
        if [ "$signed" = false ]; then echo 'Please sign in' >&2; exit 1; fi
        echo '{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"buckets":[{"id":"gemini-5h","remaining_fraction":0.7}]}]}}}'
        ;;
    "codex app-server")
        read -r initialize
        echo '{"id":0,"result":{}}'
        read -r initialized
        read -r account
        if [ "$signed" = false ]; then echo '{"id":1,"result":{"account":null}}'; exit 0; fi
        echo '{"id":1,"result":{"account":{"type":"chatgpt"}}}'
        read -r limits
        read -r usage
        echo '{"id":2,"result":{"rateLimits":{"primary":{"usedPercent":12}}}}'
        echo '{"id":3,"result":{}}'
        ;;
    *) exit 2 ;;
esac
"#;

#[test]
fn sign_in_rechecks_only_the_chosen_tool_and_imports_once() {
    let tools = [
        ("CURSOR", "cursor-agent"),
        ("CLAUDE", "claude"),
        ("CODEX", "codex"),
        ("AGY", "agy"),
    ];
    if std::env::var_os("METRA_LOGIN_FIXTURE").is_none() {
        let dir = tempfile::Builder::new()
            .prefix("metra login ")
            .tempdir()
            .unwrap();
        let home = dir.path();
        let mut child = Command::new(std::env::current_exe().unwrap());
        child
            .env_clear()
            .current_dir(home)
            .env("HOME", home)
            .env("METRA_CONFIG_DIR", home)
            .env("PATH", "/usr/bin:/bin")
            .env("SHELL", "/bin/false")
            .env("METRA_LOGIN_FIXTURE", "1");
        for (id, name) in tools {
            let path = home.join(name);
            fs::write(&path, CLI).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            child.env(format!("METRA_{id}_PATH"), path);
        }
        let result = child
            .args([
                "--exact",
                "sign_in_rechecks_only_the_chosen_tool_and_imports_once",
            ])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stdout)
        );
        assert!(home.join("agy.ready").is_file());
        return;
    }

    // Fail closed if the fixture marker was already set by the surrounding shell.
    let home = std::env::var_os("HOME").unwrap();
    assert_eq!(
        fs::canonicalize(&home).unwrap(),
        std::env::current_dir().unwrap()
    );
    for (id, name) in tools {
        let path = Path::new(&home).join(name);
        assert_eq!(
            std::env::var_os(format!("METRA_{id}_PATH")).as_deref(),
            Some(path.as_os_str())
        );
        assert!(fs::read_to_string(path).unwrap() == CLI);
    }
    let service = RefreshService::new(SettingsStore::new(Path::new(&home).join("settings.db")));
    assert!(service.refresh(true).active_providers().is_empty());
    assert_eq!(service.payload().snapshot.login_candidates(), Provider::ALL);
    assert!(!fs::read_to_string("calls").unwrap().contains(" login"));

    for marker in ["cancel", "incomplete"] {
        fs::write(marker, "").unwrap();
        let error = login_provider(&service, Claude).unwrap_err();
        assert!(!error.contains("private diagnostic"));
        assert!(service.store.load().bubble_provider_order.is_empty());
        assert_eq!(service.payload().snapshot.login_candidates(), Provider::ALL);
        fs::remove_file(marker).unwrap();
    }

    let mut imported = vec![];
    for (id, command) in [
        (Agy, "agy"),
        (Claude, "claude"),
        (Codex, "codex"),
        (Cursor, "cursor-agent"),
    ] {
        fs::write("calls", "").unwrap();
        login_provider(&service, id).unwrap();
        imported.push(id);
        assert_eq!(service.store.load().bubble_provider_order, imported);
        assert_eq!(service.payload().settings.bubble_provider_order, imported);
        assert!(!service.payload().snapshot.login_candidates().contains(&id));
        // A duplicate click after sign-in must not open another authorization.
        login_provider(&service, id).unwrap();
        let calls = fs::read_to_string("calls").unwrap();
        assert_eq!(calls.lines().count(), 2);
        assert!(calls.lines().all(|line| line.starts_with(command)));
    }
}
