//! Tauri desktop shell. Collectors and persisted settings remain UI-independent.
use crate::settings_change::Change;
use crate::{
    diagnostics,
    geometry::{PANEL_HEIGHT, PANEL_WIDTH, WorkArea, dock_progress, interpolate_position},
    i18n::I18n,
    model::Provider,
    platform,
    service::{AppPayload, RefreshService},
    settings::{BUBBLE_COLOR_PALETTE, DisplayMode, SavedPosition, SettingsStore},
    status_bar, tray,
    updater::{UpdateStatus, Updater},
};
use serde::Serialize;
use std::{
    fs::{File, OpenOptions},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

type Result<T> = std::result::Result<T, String>;

struct Desktop {
    service: Arc<RefreshService>,
    updater: Arc<Updater>,
    panel: Mutex<String>,
    peek: AtomicBool,
    target_peek: AtomicBool,
    dragging: AtomicBool,
    login_running: Mutex<Option<Provider>>,
    refreshing_providers: AtomicU8,
    tray_cycle: AtomicUsize,
    #[cfg(feature = "desktop-smoke")]
    tray_observed_provider: AtomicU8,
    settings_gate: Mutex<()>,
    bubble_gate: Mutex<()>,
    refresh_gate: Mutex<()>,
    last_refresh: Mutex<Instant>,
    _instance_lock: File,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DesktopPayload {
    #[serde(flatten)]
    data: AppPayload,
    entries: Vec<status_bar::StatusEntry>,
    locale: String,
    translations: std::collections::BTreeMap<String, String>,
    palette: &'static [&'static str],
    update: UpdateStatus,
    can_install: bool,
    version: &'static str,
    panel: String,
    peek: bool,
    login_candidates: Vec<Provider>,
    login_running: Option<Provider>,
    refreshing_providers: Vec<Provider>,
}
impl Desktop {
    fn payload(&self) -> DesktopPayload {
        let mut data = self.service.payload();
        let t = I18n::new(data.settings.ui_language);
        for snapshot in [
            &mut data.snapshot.cursor,
            &mut data.snapshot.codex,
            &mut data.snapshot.claude,
            &mut data.snapshot.agy,
        ] {
            snapshot.message = snapshot
                .message
                .as_deref()
                .map(|message| t.message(message));
        }
        DesktopPayload {
            entries: status_bar::entries(&data.snapshot, &data.settings),
            locale: t.locale.into(),
            translations: t.catalog(),
            login_candidates: data.snapshot.login_candidates(),
            data,
            palette: &BUBBLE_COLOR_PALETTE,
            update: self.updater.status(),
            can_install: self.updater.supports_install(),
            version: env!("CARGO_PKG_VERSION"),
            panel: self.panel.lock().expect("panel mode").clone(),
            peek: self.peek.load(Ordering::Acquire),
            login_running: *self.login_running.lock().expect("login lock"),
            refreshing_providers: Provider::ALL
                .into_iter()
                .filter(|provider| {
                    self.refreshing_providers.load(Ordering::Acquire) & provider_mask(*provider)
                        != 0
                })
                .collect(),
        }
    }
}
fn publish(app: &AppHandle) {
    let state = app.state::<Desktop>();
    let _ = app.emit("metra-state", state.payload());
    update_tray(app, state.tray_cycle.load(Ordering::Relaxed));
}
fn update_tray(app: &AppHandle, cycle: usize) {
    let state = app.state::<Desktop>();
    match tray::update(app, &state.service.payload(), cycle) {
        Ok(_provider) => {
            #[cfg(feature = "desktop-smoke")]
            state
                .tray_observed_provider
                .store(_provider.map(provider_mask).unwrap_or(0), Ordering::Relaxed);
        }
        Err(error) => diagnostics::warn("tray.update_failed", error),
    }
}

fn bubble_size(peek: bool) -> LogicalSize<f64> {
    LogicalSize::new(if peek { 32. } else { 56. }, 56.)
}

fn resize_overlay(window: &WebviewWindow, size: impl Into<tauri::Size>) -> Result<()> {
    let size = size.into();
    // Non-resizable GTK windows can revert to the WebView's 200×200 natural
    // size. Let GTK resize, but lock user resizing to each requested frame.
    #[cfg(target_os = "linux")]
    {
        let bounds = size.to_physical::<u32>(window.scale_factor().map_err(|e| e.to_string())?);
        let width = Some(tauri::PhysicalUnit(bounds.width).into());
        let height = Some(tauri::PhysicalUnit(bounds.height).into());
        window
            .set_size_constraints(tauri::WindowSizeConstraints {
                min_width: width,
                max_width: width,
                min_height: height,
                max_height: height,
            })
            .map_err(|e| e.to_string())?;
    }
    window.set_size(size).map_err(|e| e.to_string())
}

fn set_view_visible(window: &WebviewWindow, visible: bool) -> Result<()> {
    if visible {
        window.show()
    } else {
        window.hide()
    }
    .map_err(|e| e.to_string())?;
    #[cfg(windows)]
    if visible && window.label() == "bubble" {
        // Showing a WebView2 host can leave its child at the creation bounds.
        // Synchronize the child explicitly, even when the host size is unchanged.
        let size = bubble_size(window.state::<Desktop>().peek.load(Ordering::Acquire));
        let webview: &tauri::Webview = window.as_ref();
        webview.set_size(size).map_err(|e| e.to_string())?;
    }
    window
        .emit_to(window.label(), "metra-visibility", visible)
        .map_err(|e| e.to_string())
}
#[tauri::command]
fn get_view_visible(window: WebviewWindow) -> Result<bool> {
    window.is_visible().map_err(|e| e.to_string())
}

fn report(app: &AppHandle, result: Result<()>) {
    if let Err(error) = result {
        diagnostics::warn("desktop.operation_failed", &error);
        let _ = app.emit("metra-error", error);
    }
}
#[tauri::command]
fn get_state(state: State<'_, Desktop>) -> DesktopPayload {
    state.payload()
}

fn change_settings(app: &AppHandle, change: Change) -> Result<()> {
    let state = app.state::<Desktop>();
    let _guard = state.settings_gate.lock().map_err(|e| e.to_string())?;
    let previous = state.service.payload().settings;
    if matches!(change, Change::Display(DisplayMode::StatusBar))
        && app.tray_by_id("metra-status").is_none()
    {
        return Err("Status bar is unavailable on this desktop".into());
    }
    if let Change::Autostart(enabled) = change {
        platform::set_autostart(enabled)?;
    }
    let saved = state.service.apply_change(&change);
    if let Err(error) = saved {
        if matches!(change, Change::Autostart(_)) {
            let _ = platform::set_autostart(previous.autostart);
        }
        return Err(error);
    }
    if let Some(bubble) = app.get_webview_window("bubble") {
        match change {
            Change::Display(DisplayMode::Bubble) => {
                set_view_visible(&bubble, true)?;
            }
            Change::Display(DisplayMode::StatusBar) => {
                set_view_visible(&bubble, false)?;
            }
            Change::Snap(enabled) => set_peek(app, enabled, enabled)?,
            _ => {}
        }
    }
    tray::rebuild(app, &state.service.payload()).map_err(|e| e.to_string())?;
    publish(app);
    if matches!(change, Change::Compat(true)) {
        spawn_refresh(app, false);
    }
    Ok(())
}
#[tauri::command]
async fn change_setting(app: AppHandle, change: Change) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || change_settings(&app, change))
        .await
        .map_err(|e| e.to_string())?
}
fn provider_mask(provider: Provider) -> u8 {
    match provider {
        Provider::Cursor => 1,
        Provider::Codex => 2,
        Provider::Claude => 4,
        Provider::Agy => 8,
    }
}
fn run_refresh(app: &AppHandle, recheck: bool) {
    let state = app.state::<Desktop>();
    // Tray clicks and sign-in rechecks share the same provider progress lifecycle.
    let Ok(_guard) = state.refresh_gate.try_lock() else {
        return;
    };
    *state.last_refresh.lock().expect("refresh time") = Instant::now();
    let progress = |provider, running| {
        if running {
            state
                .refreshing_providers
                .fetch_or(provider_mask(provider), Ordering::AcqRel);
        } else {
            state
                .refreshing_providers
                .fetch_and(!provider_mask(provider), Ordering::AcqRel);
        }
        publish(app);
    };
    crate::providers::discovery::invalidate_shell_cache();
    if recheck {
        state
            .service
            .refresh_cursor_login_status_with_progress(progress);
    } else {
        state.service.refresh_with_progress(true, progress);
    }
    publish(app);
}
fn spawn_refresh(app: &AppHandle, recheck: bool) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || run_refresh(&app, recheck));
}
#[tauri::command]
async fn refresh(app: AppHandle, recheck: bool) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || run_refresh(&app, recheck))
        .await
        .map_err(|e| e.to_string())
}
fn monitor_work(monitor: &tauri::Monitor) -> (WorkArea, f64) {
    let work = monitor.work_area();
    (
        WorkArea {
            x: work.position.x as f64,
            y: work.position.y as f64,
            width: work.size.width as f64,
            height: work.size.height as f64,
        },
        monitor.scale_factor(),
    )
}
fn work_area(window: &WebviewWindow) -> Result<(WorkArea, f64)> {
    let monitor = window
        .current_monitor()
        .map_err(|e| e.to_string())?
        .or(window.primary_monitor().map_err(|e| e.to_string())?)
        .ok_or("No display available")?;
    Ok(monitor_work(&monitor))
}
fn save_position(app: &AppHandle) -> Result<()> {
    let window = app
        .get_webview_window("bubble")
        .ok_or("Bubble unavailable")?;
    let state = app.state::<Desktop>();
    let mut p = window.outer_position().map_err(|e| e.to_string())?;
    if state.peek.load(Ordering::Acquire) {
        let (work, scale) = work_area(&window)?;
        let (x, y, _) = work.dock(p.x as f64, p.y as f64, scale, false);
        p = PhysicalPosition::new(x, y);
    }
    state.service.update_settings(|s| {
        s.bubble_position = Some(SavedPosition { x: p.x, y: p.y });
        s.bubble_position_version = 3; // Tauri physical desktop coordinates.
    })?;
    Ok(())
}
fn set_peek(app: &AppHandle, peek: bool, force: bool) -> Result<()> {
    let state = app.state::<Desktop>();
    // A new hover or drag can interrupt the worker before taking the window lock.
    state.target_peek.store(peek, Ordering::Release);
    let _guard = state.bubble_gate.lock().map_err(|e| e.to_string())?;
    if state.dragging.load(Ordering::Acquire) || state.target_peek.load(Ordering::Acquire) != peek {
        return Ok(());
    }
    let window = app
        .get_webview_window("bubble")
        .ok_or("Bubble unavailable")?;
    let (work, scale) = work_area(&window)?;
    let p = window.outer_position().map_err(|e| e.to_string())?;
    if peek {
        if !state.service.payload().settings.bubble_snap_enabled {
            return Ok(());
        }
        let near_edge = (p.x as f64 - work.x).abs() < 12. * scale
            || (p.x as f64 + 56. * scale - work.x - work.width).abs() < 12. * scale;
        if !force && !near_edge {
            return Ok(());
        }
    }
    let was_peek = state.peek.load(Ordering::Acquire);
    if !peek && !was_peek {
        return Ok(());
    }
    if peek && !was_peek && window.is_visible().unwrap_or(false) {
        let (x, y, _) = work.dock(p.x as f64, p.y as f64, scale, true);
        let start = Instant::now();
        // All callers run off the event loop. Persist and publish only the final bounds.
        while state.target_peek.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(16));
            let progress = dock_progress(start.elapsed());
            if progress >= 1. {
                break;
            }
            let (left, top) = interpolate_position((p.x, p.y), (x, y), progress);
            let width = 56. - 24. * progress;
            resize_overlay(&window, LogicalSize::new(width, 56.))?;
            window
                .set_position(PhysicalPosition::new(left, top))
                .map_err(|e| e.to_string())?;
        }
    }
    let peek = peek && state.target_peek.load(Ordering::Acquire);
    let (x, y, _) = work.dock(p.x as f64, p.y as f64, scale, peek);
    let size = bubble_size(peek);
    resize_overlay(&window, size)?;
    window
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        let webview: &tauri::Webview = window.as_ref();
        webview.set_size(size).map_err(|e| e.to_string())?;
    }
    state.peek.store(peek, Ordering::Release);
    save_position(app)?;
    publish(app);
    Ok(())
}
#[tauri::command]
async fn bubble_hover(app: AppHandle, hovered: bool) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || set_peek(&app, !hovered, false))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn drag_bubble(app: AppHandle) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Desktop>();
        set_peek(&app, false, false)?;
        if state.dragging.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        let window = app
            .get_webview_window("bubble")
            .ok_or("Bubble unavailable")?;
        let result: Result<()> = (|| {
            window.start_dragging().map_err(|e| e.to_string())?;
            // Windows returns after its native move loop; macOS/Linux return immediately.
            let deadline = Instant::now() + Duration::from_secs(120);
            while platform::primary_button_pressed()? && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            Ok(())
        })();
        state.dragging.store(false, Ordering::Release);
        result?;
        if state.service.payload().settings.bubble_snap_enabled {
            set_peek(&app, true, true)?;
        } else {
            let (work, scale) = work_area(&window)?;
            let p = window.outer_position().map_err(|e| e.to_string())?;
            let (x, y) = work.clamp(p.x as f64, p.y as f64, 56. * scale, 56. * scale);
            window
                .set_position(PhysicalPosition::new(x, y))
                .map_err(|e| e.to_string())?;
        }
        save_position(&app)
    })
    .await
    .map_err(|e| e.to_string())?
}
fn show_panel(app: &AppHandle, mode: &str, toggle: bool) -> Result<()> {
    if !["details", "settings", "consent"].contains(&mode) {
        return Err("Unknown panel".into());
    }
    let state = app.state::<Desktop>();
    let panel = app.get_webview_window("panel").ok_or("Panel unavailable")?;
    let visible = panel.is_visible().unwrap_or(false);
    let previous = state.panel.lock().expect("panel mode").clone();
    if toggle && visible && previous == mode {
        return set_view_visible(&panel, false);
    }
    *state.panel.lock().expect("panel mode") = mode.into();
    // The bubble may have collapsed, or the tray moved, since the panel opened.
    // Page navigation must leave the visible window in exactly the same place.
    if visible && previous != mode && previous != "consent" && mode != "consent" {
        publish(app);
        return panel.set_focus().map_err(|e| e.to_string());
    }
    let settings = state.service.payload().settings;
    let bubble = app
        .get_webview_window("bubble")
        .ok_or("Bubble unavailable")?;
    let (mut work, mut scale) = work_area(&bubble)?;
    let tray_position = if settings.display_mode == DisplayMode::StatusBar {
        app.tray_by_id("metra-status")
            .and_then(|tray| tray.rect().ok().flatten())
            .map(|rect| rect.position.to_physical::<f64>(scale))
    } else {
        None
    };
    if let Some(p) = tray_position
        && let Some(monitor) = bubble
            .monitor_from_point(p.x, p.y)
            .map_err(|e| e.to_string())?
    {
        (work, scale) = monitor_work(&monitor);
    }
    let (width, height) = work.panel_size(scale, mode == "consent");
    resize_overlay(
        &panel,
        tauri::PhysicalSize::new(
            (width * scale).round() as u32,
            (height * scale).round() as u32,
        ),
    )?;
    let mut x = work.x + work.width - (width + 12.) * scale;
    let mut y = work.y + 12. * scale;
    if settings.display_mode == DisplayMode::Bubble {
        let p = bubble.outer_position().map_err(|e| e.to_string())?;
        let left = if state.peek.load(Ordering::Acquire) {
            work.dock(p.x as f64, p.y as f64, scale, false).0 as f64
        } else {
            p.x as f64
        };
        x = left - (width + 8.) * scale;
        if x < work.x {
            x = left + 64. * scale;
        }
        y = p.y as f64;
    } else if let Some(p) = tray_position {
        x = p.x - width * scale;
        y = p.y + 24. * scale;
    }
    let (x, y) = work.clamp(x, y, width * scale, height * scale);
    panel
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|e| e.to_string())?;
    publish(app);
    set_view_visible(&panel, true)?;
    panel.set_focus().map_err(|e| e.to_string())
}
#[tauri::command]
async fn open_panel(app: AppHandle, mode: String, toggle: bool) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || show_panel(&app, &mode, toggle))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
fn hide_panel(app: AppHandle) -> Result<()> {
    let panel = app.get_webview_window("panel").ok_or("Panel unavailable")?;
    set_view_visible(&panel, false)
}
#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
async fn login_provider(app: AppHandle, provider: Provider) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Desktop>();
        {
            let mut running = state.login_running.lock().expect("login lock");
            if running.is_some() {
                return Ok(());
            }
            *running = Some(provider);
        }
        publish(&app);
        let result = crate::desktop_actions::login_provider(&state.service, provider);
        *state.login_running.lock().expect("login lock") = None;
        publish(&app);
        result
    })
    .await
    .map_err(|e| e.to_string())?
}
async fn start_download(app: AppHandle, check_first: bool) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Desktop>();
        // Progress doesn't need a tray redraw or the complete usage snapshot.
        let progress = || {
            let _ = app.emit_to("panel", "metra-update", state.updater.status());
        };
        let result = if check_first {
            state.updater.check_and_download(progress)
        } else {
            state.updater.download(progress)
        };
        publish(&app);
        result
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn check_update(app: AppHandle) -> Result<()> {
    start_download(app, true).await
}
#[tauri::command]
async fn download_update(app: AppHandle) -> Result<()> {
    start_download(app, false).await
}
#[tauri::command]
async fn install_update(app: AppHandle) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let result = app.state::<Desktop>().updater.apply();
        publish(&app);
        if result? {
            app.exit(0);
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn cancel_update(app: AppHandle) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Desktop>().updater.cancel();
        publish(&app);
    })
    .await
    .map_err(|e| e.to_string())
}
#[tauri::command]
async fn open_update_release(app: AppHandle) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || app.state::<Desktop>().updater.open_release())
        .await
        .map_err(|e| e.to_string())?
}
fn dispatch_tray_action(app: &AppHandle, id: &str) -> Result<()> {
    match id {
        "details" => show_panel(app, "details", true),
        "settings" => show_panel(app, "settings", false),
        "refresh" => {
            spawn_refresh(app, false);
            Ok(())
        }
        "display" => {
            let current = app
                .state::<Desktop>()
                .service
                .payload()
                .settings
                .display_mode;
            change_settings(
                app,
                Change::Display(if current == DisplayMode::Bubble {
                    DisplayMode::StatusBar
                } else {
                    DisplayMode::Bubble
                }),
            )
        }
        "quit" => {
            app.exit(0);
            Ok(())
        }
        _ => Err(format!("Unknown tray action: {id}")),
    }
}
pub(crate) fn tray_action(app: &AppHandle, id: &str) {
    let app = app.clone();
    let id = id.to_owned();
    tauri::async_runtime::spawn_blocking(move || report(&app, dispatch_tray_action(&app, &id)));
}
fn create_windows(app: &AppHandle) -> Result<()> {
    let state = app.state::<Desktop>();
    let settings = state.service.payload().settings;
    // WebView2 can paint the creation bounds before processing a resize of
    // its hidden host. Start both at the requested width, including auto-dock.
    let size = bubble_size(settings.bubble_snap_enabled);
    state
        .peek
        .store(settings.bubble_snap_enabled, Ordering::Release);
    let bubble = WebviewWindowBuilder::new(
        app,
        "bubble",
        WebviewUrl::App("index.html?view=bubble".into()),
    )
    .title("Metra")
    .inner_size(size.width, size.height)
    .min_inner_size(32., 56.)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .resizable(cfg!(target_os = "linux"))
    .always_on_top(true)
    .skip_taskbar(true)
    .focused(false)
    .visible(false)
    .disable_drag_drop_handler()
    .build()
    .map_err(|e| e.to_string())?;
    let panel = WebviewWindowBuilder::new(
        app,
        "panel",
        WebviewUrl::App("index.html?view=panel".into()),
    )
    .title("Metra")
    .inner_size(PANEL_WIDTH, PANEL_HEIGHT)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .resizable(cfg!(target_os = "linux"))
    .always_on_top(true)
    .skip_taskbar(true)
    .visible(false)
    .disable_drag_drop_handler()
    .build()
    .map_err(|e| e.to_string())?;
    bubble.on_window_event(|event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
        }
    });
    let handle = app.clone();
    panel.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let _ = hide_panel(handle.clone());
        }
        if matches!(event, tauri::WindowEvent::Focused(false)) {
            let _ = hide_panel(handle.clone());
        }
    });
    let monitors = bubble.available_monitors().map_err(|e| e.to_string())?;
    let saved = settings.bubble_position;
    let monitor = monitors
        .into_iter()
        .find(|m| {
            saved.is_some_and(|p| {
                let (x, y) = crate::geometry::saved_physical(
                    p,
                    settings.bubble_position_version,
                    m.scale_factor(),
                );
                let w = m.work_area();
                x >= w.position.x as f64
                    && x < w.position.x as f64 + w.size.width as f64
                    && y >= w.position.y as f64
                    && y < w.position.y as f64 + w.size.height as f64
            })
        })
        .or(bubble.primary_monitor().map_err(|e| e.to_string())?)
        .ok_or("No display available")?;
    let w = monitor.work_area();
    let scale = monitor.scale_factor();
    let work = WorkArea {
        x: w.position.x as f64,
        y: w.position.y as f64,
        width: w.size.width as f64,
        height: w.size.height as f64,
    };
    let (x, y) = saved
        .map(|p| crate::geometry::saved_physical(p, settings.bubble_position_version, scale))
        .unwrap_or((
            work.x + work.width - 64. * scale,
            work.y + work.height - 64. * scale,
        ));
    let (x, y) = work.clamp(x, y, 56. * scale, 56. * scale);
    let (x, y) = if settings.bubble_snap_enabled {
        let (x, y, _) = work.dock(x as f64, y as f64, scale, true);
        (x, y)
    } else {
        (x, y)
    };
    bubble
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|e| e.to_string())?;
    // Reapply the logical size after a possible DPI change on the saved display.
    resize_overlay(&bubble, size)?;
    save_position(app)?;
    if settings.display_mode == DisplayMode::Bubble || app.tray_by_id("metra-status").is_none() {
        set_view_visible(&bubble, true)?;
    }
    Ok(())
}

pub fn run() {
    let _ = diagnostics::init();
    if let Err(error) = run_desktop() {
        diagnostics::warn("desktop.start_failed", &error);
        eprintln!("{error}");
    }
}
fn run_desktop() -> Result<()> {
    #[cfg(target_os = "linux")]
    if std::env::var_os("GDK_BACKEND").is_none() {
        // SAFETY: the desktop entry point has not initialized GTK or spawned any threads.
        unsafe { std::env::set_var("GDK_BACKEND", "x11") };
    }
    let config = crate::settings::config_dir()?;
    std::fs::create_dir_all(&config).map_err(|e| e.to_string())?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(config.join("instance.lock"))
        .map_err(|e| e.to_string())?;
    if lock.try_lock().is_err() {
        std::fs::write(config.join("activate"), b"show").map_err(|e| e.to_string())?;
        return Ok(());
    }
    let service = Arc::new(RefreshService::new(SettingsStore::new(
        config.join("settings.db"),
    )));
    let app = tauri::Builder::default()
        .manage(Desktop {
            service,
            updater: Arc::new(Updater::default()),
            panel: Mutex::new("details".into()),
            peek: AtomicBool::new(false),
            target_peek: AtomicBool::new(false),
            dragging: AtomicBool::new(false),
            login_running: Mutex::new(None),
            refreshing_providers: AtomicU8::new(0),
            tray_cycle: AtomicUsize::new(0),
            #[cfg(feature = "desktop-smoke")]
            tray_observed_provider: AtomicU8::new(0),
            settings_gate: Mutex::new(()),
            bubble_gate: Mutex::new(()),
            refresh_gate: Mutex::new(()),
            last_refresh: Mutex::new(Instant::now()),
            _instance_lock: lock,
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            get_view_visible,
            change_setting,
            refresh,
            bubble_hover,
            drag_bubble,
            open_panel,
            hide_panel,
            quit,
            login_provider,
            check_update,
            download_update,
            install_update,
            cancel_update,
            open_update_release
        ])
        .setup(move |app| {
            // System menus must follow the OS; only overlay windows use a dark appearance.
            app.set_theme(None);
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            if let Err(error) = tray::setup(app.handle(), &app.state::<Desktop>().service.payload())
            {
                diagnostics::warn("tray.setup_failed", error.to_string());
            }
            create_windows(app.handle())?;
            if std::env::args().any(|arg| arg == "--settings") {
                show_panel(app.handle(), "settings", false)?;
            }
            let smoke_enabled = cfg!(feature = "desktop-smoke")
                && std::env::args().any(|arg| arg == "--desktop-smoke-test");
            if !smoke_enabled {
                spawn_refresh(app.handle(), false);
            }
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let started = Instant::now();
                let mut last_update = None;
                let mut tray_tick = 0u8;
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                    let state = handle.state::<Desktop>();
                    if config.join("activate").is_file() {
                        let _ = std::fs::remove_file(config.join("activate"));
                        report(&handle, show_panel(&handle, "details", false));
                    }
                    let settings = state.service.payload().settings;
                    if !smoke_enabled
                        && state.last_refresh.lock().expect("refresh time").elapsed()
                            >= Duration::from_secs(settings.refresh_minutes * 60)
                    {
                        spawn_refresh(&handle, false);
                    }
                    tray_tick = (tray_tick + 1) % 5;
                    if tray_tick == 0 {
                        let cycle = state
                            .tray_cycle
                            .fetch_add(1, Ordering::Relaxed)
                            .wrapping_add(1);
                        update_tray(&handle, cycle);
                    }
                    if !smoke_enabled
                        && !cfg!(debug_assertions)
                        && started.elapsed() >= Duration::from_secs(20)
                        && last_update
                            .is_none_or(|at: Instant| at.elapsed() >= Duration::from_secs(86400))
                    {
                        last_update = Some(Instant::now());
                        let app = handle.clone();
                        tauri::async_runtime::spawn_blocking(move || {
                            // Scheduled checks only notify, never download or open a browser.
                            app.state::<Desktop>().updater.check();
                            publish(&app);
                        });
                    }
                }
            });
            #[cfg(feature = "desktop-smoke")]
            if smoke_enabled {
                smoke::start(app.handle().clone());
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .map_err(|e| e.to_string())?;
    app.run(|app, event| match event {
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen { .. } => {
            let _ = show_panel(app, "details", false);
        }
        _ => {
            let _ = app;
        }
    });
    Ok(())
}

#[cfg(feature = "desktop-smoke")]
mod smoke;
