use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use serde::Serialize;

use crate::{
    diagnostics,
    model::{DashboardSnapshot, Provider, ProviderSnapshot, ProviderStatus},
    providers::{
        UsageProvider, agy::AgyProvider, claude::ClaudeProvider, codex::CodexProvider,
        cursor::CursorProvider,
    },
    settings::{AppSettings, SettingsStore},
    settings_change::Change,
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPayload {
    pub snapshot: DashboardSnapshot,
    pub settings: AppSettings,
}

pub struct RefreshService {
    cursor: Arc<dyn UsageProvider>,
    codex: Arc<dyn UsageProvider>,
    claude: Arc<dyn UsageProvider>,
    agy: Arc<dyn UsageProvider>,
    pub settings: Mutex<AppSettings>,
    pub snapshot: Mutex<DashboardSnapshot>,
    pub cursor_compat: Arc<AtomicBool>,
    refresh_lock: Mutex<()>,
    pub store: SettingsStore,
}

impl RefreshService {
    pub fn new(store: SettingsStore) -> Self {
        let settings = store.load();
        let cursor_compat = Arc::new(AtomicBool::new(settings.cursor_compat_enabled));
        crate::providers::cursor_token::set_enabled(settings.cursor_compat_enabled);
        let cursor = Arc::new(CursorProvider::new(cursor_compat.clone()));
        let codex = Arc::new(CodexProvider::default());
        let claude = Arc::new(ClaudeProvider::default());
        let pending = |id| ProviderSnapshot::unavailable(id, ProviderStatus::NotInstalled, "");
        let snapshot = DashboardSnapshot {
            cursor: pending(Provider::Cursor),
            codex: pending(Provider::Codex),
            claude: pending(Provider::Claude),
            agy: pending(Provider::Agy),
            refreshing: true,
        };
        Self {
            cursor,
            codex,
            claude,
            agy: Arc::new(AgyProvider::default()),
            settings: Mutex::new(settings),
            snapshot: Mutex::new(snapshot),
            cursor_compat,
            refresh_lock: Mutex::new(()),
            store,
        }
    }

    pub fn payload(&self) -> AppPayload {
        let snapshot = self.snapshot.lock().expect("snapshot lock").clone();
        let mut settings = self.settings.lock().expect("settings lock").clone();
        // Show signed-in tools immediately, even while a first import is still being saved.
        settings.retain_active(&snapshot.active_providers());
        AppPayload { snapshot, settings }
    }

    pub(crate) fn collector(&self, provider: Provider) -> &dyn UsageProvider {
        match provider {
            Provider::Cursor => self.cursor.as_ref(),
            Provider::Codex => self.codex.as_ref(),
            Provider::Claude => self.claude.as_ref(),
            Provider::Agy => self.agy.as_ref(),
        }
    }

    /// Finding an executable only makes the tool a candidate for an account check.
    fn scan(&self, include_cursor: bool) -> Vec<Provider> {
        let mut found = Vec::new();
        for provider in Provider::ALL {
            if !include_cursor && provider == Provider::Cursor {
                continue;
            }
            let Ok(detection) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.collector(provider).detect()
            })) else {
                diagnostics::warn("provider.detection_failed", provider.name());
                continue;
            };
            if detection.status == ProviderStatus::NotInstalled {
                let mut snapshot = self.snapshot.lock().expect("snapshot lock");
                *snapshot.get_mut(provider) = ProviderSnapshot::unavailable(
                    provider,
                    detection.status,
                    detection.detail.unwrap_or_default(),
                );
            } else {
                found.push(provider);
            }
        }
        found
    }

    fn import_active(&self) {
        let active = self
            .snapshot
            .lock()
            .expect("snapshot lock")
            .active_providers();
        let mut settings = self.settings.lock().expect("settings lock");
        if active
            .iter()
            .any(|id| !settings.bubble_provider_order.contains(id))
        {
            match self.store.import_detected(&settings, &active) {
                Ok(saved) => {
                    settings.bubble_provider_order = saved.bubble_provider_order;
                    settings.bubble_visible_providers = saved.bubble_visible_providers;
                }
                Err(error) => diagnostics::warn("provider.import_failed", error),
            }
        }
    }

    pub fn refresh(&self, include_cursor: bool) -> DashboardSnapshot {
        self.refresh_with_progress(include_cursor, |_, _| {})
    }

    /// Reports each provider independently, publishing its merged snapshot before completion.
    pub fn refresh_with_progress(
        &self,
        include_cursor: bool,
        progress: impl Fn(Provider, bool) + Sync,
    ) -> DashboardSnapshot {
        let started = Instant::now();
        diagnostics::info("refresh.start", format!("include_cursor={include_cursor}"));
        let Ok(_guard) = self.refresh_lock.try_lock() else {
            diagnostics::warn("refresh.skipped", "reason=already_running");
            return self.snapshot.lock().expect("snapshot lock").clone();
        };
        {
            let mut snapshot = self.snapshot.lock().expect("snapshot lock");
            snapshot.refreshing = true;
        }
        let found = self.scan(include_cursor);
        let refresh_one = |provider| {
            let collector = self.collector(provider);
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| collector.refresh()))
                    .unwrap_or_else(|_| {
                        diagnostics::warn("provider.refresh_failed", provider.name());
                        let mut failed = ProviderSnapshot::unavailable(
                            provider,
                            ProviderStatus::ProtocolError,
                            "",
                        );
                        failed.message = None;
                        failed
                    });
            {
                let mut snapshot = self.snapshot.lock().expect("snapshot lock");
                let current = snapshot.get_mut(provider);
                *current = merge_snapshot(current.clone(), result);
            }
            progress(provider, false);
        };
        for &provider in &found {
            progress(provider, true);
        }
        std::thread::scope(|scope| {
            for provider in found {
                scope.spawn(move || refresh_one(provider));
            }
        });
        self.import_active();
        let mut current = self.snapshot.lock().expect("snapshot lock");
        current.refreshing = false;
        diagnostics::info(
            "refresh.complete",
            format!(
                "elapsed_ms={} cursor_status={:?} cursor_stale={} cursor_message={} codex_status={:?} codex_stale={} codex_message={} claude_status={:?} claude_stale={} claude_message={} agy_status={:?}",
                started.elapsed().as_millis(),
                current.cursor.status,
                current.cursor.stale,
                current.cursor.message.as_deref().unwrap_or("-"),
                current.codex.status,
                current.codex.stale,
                current.codex.message.as_deref().unwrap_or("-"),
                current.claude.status,
                current.claude.stale,
                current.claude.message.as_deref().unwrap_or("-"),
                current.agy.status,
            ),
        );
        current.clone()
    }

    pub fn refresh_cursor_login_status(&self) -> DashboardSnapshot {
        self.refresh_cursor_login_status_with_progress(|_, _| {})
    }

    pub fn refresh_cursor_login_status_with_progress(
        &self,
        progress: impl Fn(Provider, bool),
    ) -> DashboardSnapshot {
        self.recheck_login(Provider::Cursor, progress)
    }

    pub(crate) fn recheck_login(
        &self,
        provider: Provider,
        progress: impl Fn(Provider, bool),
    ) -> DashboardSnapshot {
        // Wait for any in-flight scan so an older signed-out result cannot race this one.
        let _guard = self.refresh_lock.lock().expect("refresh lock");
        progress(provider, true);
        let collector = self.collector(provider);
        let refreshed =
            if provider == Provider::Cursor && self.cursor_compat.load(Ordering::Acquire) {
                collector.refresh()
            } else {
                collector.account_status()
            };
        let result = {
            let mut snapshot = self.snapshot.lock().expect("snapshot lock");
            let current = snapshot.get_mut(provider);
            *current = merge_snapshot(current.clone(), refreshed);
            snapshot.clone()
        };
        self.import_active();
        progress(provider, false);
        result
    }

    pub fn apply_change(&self, change: &Change) -> Result<AppSettings, String> {
        self.try_update_settings(|settings| {
            if let Change::Visible { provider, .. } = change {
                let active = self
                    .snapshot
                    .lock()
                    .expect("snapshot lock")
                    .active_providers();
                if !active.contains(provider) {
                    return Ok(());
                }
                // A provider can be shown before the full scan has finished importing it.
                settings.import_providers(&active);
                let mut view = settings.clone();
                view.retain_active(&active);
                change.validate(&view)?;
            }
            change.apply(settings);
            Ok(())
        })
    }

    pub fn update_settings(
        &self,
        change: impl FnOnce(&mut AppSettings),
    ) -> Result<AppSettings, String> {
        self.try_update_settings(|settings| {
            change(settings);
            Ok(())
        })
    }

    fn try_update_settings(
        &self,
        change: impl FnOnce(&mut AppSettings) -> Result<(), String>,
    ) -> Result<AppSettings, String> {
        let mut settings = self.settings.lock().map_err(|_| "配置锁异常".to_string())?;
        let mut candidate = settings.clone();
        change(&mut candidate)?;
        let candidate = candidate.normalized();
        self.store.save(&candidate)?;
        crate::providers::cursor_token::set_enabled(candidate.cursor_compat_enabled);
        self.cursor_compat
            .store(candidate.cursor_compat_enabled, Ordering::Relaxed);
        *settings = candidate.clone();
        Ok(candidate)
    }
}

pub fn merge_snapshot(
    old: ProviderSnapshot,
    mut failed_or_new: ProviderSnapshot,
) -> ProviderSnapshot {
    // Cursor can confirm the CLI sign-in even when precise usage fails.
    let keep_cursor_usage = failed_or_new.provider == Provider::Cursor
        && failed_or_new.stale
        && old.status == ProviderStatus::Available
        && (!old.quotas.is_empty() || old.tokens.is_some() || old.cost.is_some());
    if failed_or_new.status == ProviderStatus::Available && !keep_cursor_usage {
        preserve_nonzero_lifetime_tokens(&old, &mut failed_or_new);
        return failed_or_new;
    }
    if matches!(
        failed_or_new.status,
        ProviderStatus::NotLoggedIn
            | ProviderStatus::NotInstalled
            | ProviderStatus::DesktopInstalled
    ) {
        return failed_or_new;
    }
    if old.status != ProviderStatus::Available {
        return failed_or_new;
    }
    let mut stale = old;
    stale.stale = true;
    stale.message = failed_or_new.message;
    stale
}

fn preserve_nonzero_lifetime_tokens(old: &ProviderSnapshot, new: &mut ProviderSnapshot) {
    let Some(old_lifetime) = old
        .tokens
        .as_ref()
        .and_then(|tokens| tokens.lifetime)
        .filter(|tokens| *tokens > 0)
    else {
        return;
    };
    let new_lifetime = new
        .tokens
        .as_ref()
        .and_then(|tokens| tokens.lifetime)
        .unwrap_or(0);
    if new_lifetime > 0 {
        return;
    }
    diagnostics::warn(
        "snapshot.tokens.preserved",
        format!(
            "provider={:?} previous_lifetime={} refreshed_lifetime={}",
            new.provider, old_lifetime, new_lifetime
        ),
    );
    new.tokens.get_or_insert_default().lifetime = Some(old_lifetime);
}
#[cfg(test)]
mod refresh_selection_tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    use chrono::Utc;

    use crate::providers::Detection;

    struct Stub(Provider, ProviderStatus);

    impl UsageProvider for Stub {
        fn detect(&self) -> Detection {
            Detection {
                executable: None,
                status: self.1,
                detail: None,
            }
        }

        fn account_status(&self) -> ProviderSnapshot {
            self.refresh()
        }

        fn refresh(&self) -> ProviderSnapshot {
            assert_ne!(self.1, ProviderStatus::NotInstalled);
            ProviderSnapshot::unavailable(self.0, self.1, "")
        }
    }

    fn isolated_service(store: &SettingsStore, present: &[Provider]) -> RefreshService {
        let stub = |id| {
            let status = if !present.contains(&id) {
                ProviderStatus::NotInstalled
            } else {
                ProviderStatus::Available
            };
            Arc::new(Stub(id, status))
        };
        RefreshService {
            cursor: stub(Provider::Cursor),
            codex: stub(Provider::Codex),
            claude: stub(Provider::Claude),
            agy: stub(Provider::Agy),
            ..RefreshService::new(store.clone())
        }
    }

    #[test]
    fn startup_imports_once_and_rescans_without_losing_absent_profiles() {
        use Provider::*;
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::new(dir.path().join("settings.db"));
        let first = isolated_service(&store, &[Cursor, Codex, Agy]);
        assert!(first.payload().settings.bubble_provider_order.is_empty());
        first.refresh(true);
        assert_eq!(
            first.payload().settings.bubble_provider_order,
            [Cursor, Codex, Agy]
        );
        assert_eq!(
            first.payload().settings.bubble_visible_providers,
            [Cursor, Codex, Agy]
        );
        assert_eq!(
            first.payload().snapshot.cursor.status,
            ProviderStatus::Available
        );
        assert!(!first.payload().settings.cursor_compat_enabled);
        first
            .update_settings(|s| {
                s.bubble_provider_order = vec![Agy, Cursor, Codex];
                s.bubble_visible_providers = vec![Cursor];
                s.agy_bubble_label = "AG".into();
                s.codex_bubble_color = "#ff6b6b".into();
                s.refresh_minutes = 15;
            })
            .unwrap();
        drop(first);
        let db = rusqlite::Connection::open(store.path()).unwrap();
        db.execute_batch(
            "CREATE TABLE writes (n INTEGER);
            CREATE TRIGGER count_writes AFTER UPDATE ON app_settings
            BEGIN INSERT INTO writes VALUES (1); END;",
        )
        .unwrap();
        let writes = || {
            db.query_row("SELECT count(*) FROM writes", [], |r| r.get::<_, i32>(0))
                .unwrap()
        };
        let mut restarted = isolated_service(&store, &[Agy, Codex]);
        restarted.refresh(true);
        restarted.refresh(true);
        assert_eq!(
            restarted.payload().settings.bubble_provider_order,
            [Agy, Codex]
        );
        assert_eq!(store.load().bubble_provider_order, [Agy, Cursor, Codex]);
        assert!(
            restarted
                .payload()
                .settings
                .bubble_visible_providers
                .is_empty()
        );
        assert_eq!(
            serde_json::to_value(restarted.payload()).unwrap()["settings"]["bubbleVisibleProviders"],
            serde_json::json!([])
        );
        assert_eq!(writes(), 0);
        restarted.claude = Arc::new(Stub(Claude, ProviderStatus::Available));
        restarted.refresh(true);
        assert_eq!(writes(), 1);
        assert_eq!(
            restarted.payload().settings.bubble_provider_order,
            [Agy, Codex, Claude]
        );
        let saved = store.load();
        assert_eq!(saved.bubble_provider_order, [Agy, Cursor, Codex, Claude]);
        assert_eq!(saved.bubble_visible_providers, [Cursor, Claude]);
        assert_eq!(
            restarted.payload().settings.bubble_visible_providers,
            [Claude]
        );
        assert_eq!(saved.agy_bubble_label, "AG");
        assert_eq!(saved.codex_bubble_color, "#ff6b6b");
        assert_eq!(saved.refresh_minutes, 15);
        let empty = isolated_service(&store, &[]);
        empty.refresh_with_progress(true, |_, _| panic!("missing tools must not run"));
        assert!(empty.payload().settings.bubble_provider_order.is_empty());
        let restored = isolated_service(&store, &Provider::ALL);
        restored.refresh(true);
        assert_eq!(
            restored.payload().settings.bubble_provider_order,
            saved.bubble_provider_order
        );
        assert_eq!(
            restored.payload().settings.bubble_visible_providers,
            [Cursor, Claude]
        );
        assert_eq!(writes(), 1);
    }

    #[test]
    fn visibility_does_not_disable_collection_or_forget_signed_out_tools() {
        use Provider::*;
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::new(dir.path().join("settings.db"));
        let mut service = isolated_service(&store, &[Cursor, Agy]);
        let set = |provider, visible| Change::Visible { provider, visible };
        service.refresh(true);
        service.apply_change(&set(Agy, false)).unwrap();
        service.refresh(true);
        let data = service.payload();
        assert_eq!(data.snapshot.active_providers(), [Cursor, Agy]);
        assert_eq!(data.settings.bubble_provider_order, [Cursor, Agy]);
        assert_eq!(data.settings.bubble_visible_providers, [Cursor]);
        assert!(service.apply_change(&set(Cursor, false)).is_err());
        service.agy = Arc::new(Stub(Agy, ProviderStatus::NotLoggedIn));
        service.refresh(true);
        assert_eq!(service.payload().snapshot.login_candidates(), [Agy]);
        let service = isolated_service(&store, &[Agy]);
        service.refresh(true);
        assert!(
            service
                .payload()
                .settings
                .bubble_visible_providers
                .is_empty()
        );
        service.apply_change(&set(Agy, true)).unwrap();
        // The offline Cursor choice must survive, but cannot count as an active item.
        assert!(service.apply_change(&set(Agy, false)).is_err());
        assert_eq!(store.load().bubble_visible_providers, [Cursor, Agy]);
        let restarted = isolated_service(&store, &[Cursor, Agy]);
        restarted.refresh(true);
        assert_eq!(
            restarted.payload().settings.bubble_visible_providers,
            [Cursor, Agy]
        );
    }

    #[test]
    fn only_signed_in_tools_are_imported_and_signing_out_hides_cached_usage() {
        use Provider::*;
        use ProviderStatus::*;
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::new(dir.path().join("settings.db"));
        let mut service = isolated_service(&store, &[]);
        service.cursor = Arc::new(Stub(Cursor, DesktopInstalled));
        service.codex = Arc::new(Stub(Codex, NotLoggedIn));
        service.agy = Arc::new(Stub(Agy, ProtocolError));
        service.refresh(true);
        assert_eq!(
            service.payload().snapshot.login_candidates(),
            [Cursor, Codex]
        );
        assert!(service.payload().settings.bubble_provider_order.is_empty());
        assert!(store.load().bubble_provider_order.is_empty());

        service.cursor = Arc::new(Stub(Cursor, Available));
        service.refresh_cursor_login_status();
        assert_eq!(service.payload().snapshot.login_candidates(), [Codex]);
        assert_eq!(store.load().bubble_provider_order, [Cursor]);
        service.agy = Arc::new(Stub(Agy, Available));
        service.refresh(true);
        assert_eq!(store.load().bubble_provider_order, [Cursor, Agy]);
        service.cursor = Arc::new(Stub(Cursor, DesktopInstalled));
        service.agy = Arc::new(Stub(Agy, NetworkError));
        service.refresh(true);
        assert!(service.payload().snapshot.agy.stale);
        assert_eq!(service.payload().settings.bubble_provider_order, [Agy]);
        service.agy = Arc::new(Stub(Agy, NotLoggedIn));
        service.refresh(true);
        assert_eq!(
            service.payload().snapshot.login_candidates(),
            [Cursor, Codex, Agy]
        );
        assert!(service.payload().settings.bubble_provider_order.is_empty());
        assert_eq!(store.load().bubble_provider_order, [Cursor, Agy]);
        service.agy = Arc::new(Stub(Agy, Available));
        service.refresh(true);
        assert_eq!(service.payload().settings.bubble_provider_order, [Agy]);
        assert_eq!(store.load().bubble_provider_order, [Cursor, Agy]);
    }

    #[test]
    fn failed_import_retries_without_overwriting_existing_settings() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::new(dir.path().join("settings.db"));
        let service = isolated_service(&store, &[Provider::Agy]);
        let db = rusqlite::Connection::open(store.path()).unwrap();
        db.execute("INSERT INTO app_settings VALUES (1, 'invalid')", [])
            .unwrap();
        let read = || {
            db.query_row("SELECT settings_json FROM app_settings", [], |row| {
                row.get::<_, String>(0)
            })
            .unwrap()
        };
        service.refresh(true);
        assert_eq!(
            service.payload().settings.bubble_provider_order,
            [Provider::Agy]
        );
        assert_eq!(read(), "invalid");

        let mut previous = serde_json::json!({
            "bubbleProviderOrder": ["codex"], "bubbleSnapEnabled": false, "unknownField": 123
        });
        db.execute(
            "UPDATE app_settings SET settings_json=?1",
            [previous.to_string()],
        )
        .unwrap();
        service.refresh(true);
        previous["bubbleProviderOrder"] = serde_json::json!(["codex", "agy"]);
        previous["bubbleVisibleProviders"] = serde_json::json!(["codex", "agy"]);
        previous["bubbleVisibilityVersion"] = serde_json::json!(1);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&read()).unwrap(),
            previous
        );
        assert!(!store.load().bubble_snap_enabled);
    }

    struct CountingProvider {
        provider: Provider,
        refresh_calls: Arc<AtomicUsize>,
        account_calls: Arc<AtomicUsize>,
    }

    impl UsageProvider for CountingProvider {
        fn detect(&self) -> Detection {
            Detection {
                executable: None,
                status: ProviderStatus::Available,
                detail: None,
            }
        }

        fn account_status(&self) -> ProviderSnapshot {
            self.account_calls.fetch_add(1, Ordering::Relaxed);
            provider_snapshot(self.provider, "account")
        }

        fn refresh(&self) -> ProviderSnapshot {
            self.refresh_calls.fetch_add(1, Ordering::Relaxed);
            provider_snapshot(self.provider, "refreshed")
        }
    }

    fn provider_snapshot(provider: Provider, plan: &str) -> ProviderSnapshot {
        ProviderSnapshot {
            provider,
            status: ProviderStatus::Available,
            plan: Some(plan.into()),
            captured_at: Utc::now(),
            quotas: Vec::new(),
            tokens: None,
            cost: None,
            stale: false,
            message: None,
        }
    }

    #[test]
    fn refresh_without_cursor_preserves_cursor_and_refreshes_codex_and_claude() {
        let cursor_calls = Arc::new(AtomicUsize::new(0));
        let codex_calls = Arc::new(AtomicUsize::new(0));
        let claude_calls = Arc::new(AtomicUsize::new(0));
        let temp = tempfile::tempdir().unwrap();
        let service = RefreshService {
            cursor: Arc::new(CountingProvider {
                provider: Provider::Cursor,
                refresh_calls: cursor_calls.clone(),
                account_calls: Arc::new(AtomicUsize::new(0)),
            }),
            codex: Arc::new(CountingProvider {
                provider: Provider::Codex,
                refresh_calls: codex_calls.clone(),
                account_calls: Arc::new(AtomicUsize::new(0)),
            }),
            claude: Arc::new(CountingProvider {
                provider: Provider::Claude,
                refresh_calls: claude_calls.clone(),
                account_calls: Arc::new(AtomicUsize::new(0)),
            }),
            agy: Arc::new(Stub(Provider::Agy, ProviderStatus::NotInstalled)),
            settings: Mutex::new(AppSettings::default()),
            snapshot: Mutex::new(DashboardSnapshot {
                cursor: provider_snapshot(Provider::Cursor, "preserved"),
                codex: provider_snapshot(Provider::Codex, "old"),
                claude: provider_snapshot(Provider::Claude, "old"),
                agy: ProviderSnapshot::unavailable(Provider::Agy, ProviderStatus::NotInstalled, ""),
                refreshing: false,
            }),
            cursor_compat: Arc::new(AtomicBool::new(false)),
            refresh_lock: Mutex::new(()),
            store: SettingsStore::new(temp.path().join("settings.db")),
        };

        let refreshed = service.refresh(false);

        assert_eq!(cursor_calls.load(Ordering::Relaxed), 0);
        assert_eq!(codex_calls.load(Ordering::Relaxed), 1);
        assert_eq!(claude_calls.load(Ordering::Relaxed), 1);
        assert_eq!(refreshed.cursor.plan.as_deref(), Some("preserved"));
        assert_eq!(refreshed.codex.plan.as_deref(), Some("refreshed"));
        assert_eq!(refreshed.claude.plan.as_deref(), Some("refreshed"));

        let refreshed = service.refresh(true);

        assert_eq!(cursor_calls.load(Ordering::Relaxed), 1);
        assert_eq!(codex_calls.load(Ordering::Relaxed), 2);
        assert_eq!(claude_calls.load(Ordering::Relaxed), 2);
        assert_eq!(refreshed.cursor.plan.as_deref(), Some("refreshed"));
    }

    #[test]
    fn cursor_login_recheck_uses_account_status_until_compat_is_authorized() {
        let cursor_refresh_calls = Arc::new(AtomicUsize::new(0));
        let cursor_account_calls = Arc::new(AtomicUsize::new(0));
        let temp = tempfile::tempdir().unwrap();
        let service = RefreshService {
            cursor: Arc::new(CountingProvider {
                provider: Provider::Cursor,
                refresh_calls: cursor_refresh_calls.clone(),
                account_calls: cursor_account_calls.clone(),
            }),
            codex: Arc::new(CountingProvider {
                provider: Provider::Codex,
                refresh_calls: Arc::new(AtomicUsize::new(0)),
                account_calls: Arc::new(AtomicUsize::new(0)),
            }),
            claude: Arc::new(CountingProvider {
                provider: Provider::Claude,
                refresh_calls: Arc::new(AtomicUsize::new(0)),
                account_calls: Arc::new(AtomicUsize::new(0)),
            }),
            agy: Arc::new(Stub(Provider::Agy, ProviderStatus::NotInstalled)),
            settings: Mutex::new(AppSettings::default()),
            snapshot: Mutex::new(DashboardSnapshot {
                cursor: ProviderSnapshot::unavailable(
                    Provider::Cursor,
                    ProviderStatus::NotLoggedIn,
                    "尚未登录",
                ),
                codex: provider_snapshot(Provider::Codex, "old"),
                claude: provider_snapshot(Provider::Claude, "old"),
                agy: ProviderSnapshot::unavailable(Provider::Agy, ProviderStatus::NotInstalled, ""),
                refreshing: false,
            }),
            cursor_compat: Arc::new(AtomicBool::new(false)),
            refresh_lock: Mutex::new(()),
            store: SettingsStore::new(temp.path().join("settings.db")),
        };

        let account = service.refresh_cursor_login_status();
        assert_eq!(account.cursor.plan.as_deref(), Some("account"));
        assert_eq!(cursor_account_calls.load(Ordering::Relaxed), 1);
        assert_eq!(cursor_refresh_calls.load(Ordering::Relaxed), 0);

        service.cursor_compat.store(true, Ordering::Relaxed);
        let precise = service.refresh_cursor_login_status();
        assert_eq!(precise.cursor.plan.as_deref(), Some("refreshed"));
        assert_eq!(cursor_account_calls.load(Ordering::Relaxed), 1);
        assert_eq!(cursor_refresh_calls.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn failed_settings_save_does_not_publish_candidate() {
        let temp = tempfile::tempdir().unwrap();
        let service = RefreshService::new(SettingsStore::new(temp.path().to_path_buf()));
        let before = service.payload().settings;

        let result = service.update_settings(|settings| {
            settings.display_mode = crate::settings::DisplayMode::StatusBar;
            settings.bubble_visible_providers = vec![Provider::Claude];
            settings.cursor_compat_enabled = true;
        });

        assert!(result.is_err());
        assert_eq!(service.payload().settings, before);
        assert!(!service.cursor_compat.load(Ordering::Relaxed));
    }
    #[test]
    fn provider_progress_publishes_fast_results_before_a_slow_provider_finishes() {
        use std::sync::mpsc;
        use std::time::Duration;
        struct BlockingProvider(Mutex<mpsc::Receiver<()>>);
        impl UsageProvider for BlockingProvider {
            fn account_status(&self) -> ProviderSnapshot {
                provider_snapshot(Provider::Cursor, "account")
            }
            fn detect(&self) -> Detection {
                Detection {
                    executable: None,
                    status: ProviderStatus::Available,
                    detail: None,
                }
            }
            fn refresh(&self) -> ProviderSnapshot {
                self.0
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap();
                provider_snapshot(Provider::Cursor, "completed")
            }
        }
        let temp = tempfile::tempdir().unwrap();
        let (release, wait) = mpsc::channel();
        let make_provider = |provider| {
            Arc::new(CountingProvider {
                provider,
                refresh_calls: Arc::new(AtomicUsize::new(0)),
                account_calls: Arc::new(AtomicUsize::new(0)),
            })
        };
        let service = Arc::new(RefreshService {
            cursor: Arc::new(BlockingProvider(Mutex::new(wait))),
            codex: make_provider(Provider::Codex),
            claude: make_provider(Provider::Claude),
            agy: make_provider(Provider::Agy),
            settings: Mutex::new(AppSettings::default()),
            snapshot: Mutex::new(DashboardSnapshot {
                cursor: provider_snapshot(Provider::Cursor, "old"),
                codex: provider_snapshot(Provider::Codex, "old"),
                claude: provider_snapshot(Provider::Claude, "old"),
                agy: ProviderSnapshot::unavailable(Provider::Agy, ProviderStatus::NotInstalled, ""),
                refreshing: false,
            }),
            cursor_compat: Arc::new(AtomicBool::new(false)),
            refresh_lock: Mutex::new(()),
            store: SettingsStore::new(temp.path().join("settings.db")),
        });
        let (events, received) = mpsc::channel();
        let worker_service = service.clone();
        let worker = std::thread::spawn(move || {
            worker_service.refresh_with_progress(true, |provider, running| {
                // Reading the payload here also verifies callbacks run without holding its lock.
                events
                    .send((provider, running, worker_service.payload()))
                    .unwrap();
            })
        });
        loop {
            let (provider, running, payload) =
                received.recv_timeout(Duration::from_secs(3)).unwrap();
            if provider == Provider::Codex && !running {
                assert_eq!(payload.snapshot.codex.plan.as_deref(), Some("refreshed"));
                assert_eq!(payload.snapshot.cursor.plan.as_deref(), Some("old"));
                assert!(payload.snapshot.refreshing);
                break;
            }
        }
        release.send(()).unwrap();
        let result = worker.join().unwrap();
        assert_eq!(result.cursor.plan.as_deref(), Some("completed"));
        assert!(!result.refreshing);
        let remaining = received.try_iter().collect::<Vec<_>>();
        assert!(
            remaining
                .iter()
                .any(|(provider, running, _)| *provider == Provider::Cursor && !running)
        );
    }
}
