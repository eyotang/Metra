//! Native acceptance checks, compiled only for CI with `desktop-smoke`.
use super::*;
use crate::model::{ProviderStatus, QuotaWindow};
use crate::settings::BubblePercentMode;
use serde_json::json;
use tauri::Listener;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

pub(super) fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let result = if std::env::var_os("METRA_CONFIG_DIR").is_some() {
            exercise(&app)
        } else {
            Err("Native smoke checks require an isolated METRA_CONFIG_DIR".into())
        };
        let directory = app
            .state::<Desktop>()
            .service
            .store
            .path()
            .parent()
            .map(std::path::Path::to_path_buf);
        let report = match &result {
            Ok(report) => report.clone(),
            Err(error) => json!({ "ok": false, "error": error }),
        };
        if let Some(directory) = directory {
            let _ = std::fs::write(directory.join("desktop-smoke.json"), report.to_string());
        }
        if let Err(error) = &result {
            eprintln!("Native desktop smoke failed: {error}");
        }
        if result.is_ok() {
            let _ = dispatch_tray_action(&app, "quit");
        } else {
            app.exit(1);
        }
    });
}
fn require(condition: bool, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}
fn settle() {
    std::thread::sleep(Duration::from_millis(200));
}
fn await_native(condition: impl Fn() -> bool, message: &str) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(7);
    while !condition() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    require(condition(), message)
}
fn exercise(app: &AppHandle) -> Result<serde_json::Value> {
    publish(app);
    #[cfg(target_os = "macos")]
    macos::check_tray_template(app)?;
    let state = app.state::<Desktop>();
    let bubble = app.get_webview_window("bubble").ok_or("Missing bubble")?;
    let panel = app.get_webview_window("panel").ok_or("Missing panel")?;
    // Check the first visible window before any mode switch or hover can
    // repair an incorrect native creation size.
    let startup_width = if state.peek.load(Ordering::Acquire) {
        32.
    } else {
        56.
    };
    await_native(
        || {
            let Ok(size) = bubble.inner_size() else {
                return false;
            };
            let Ok(scale) = bubble.scale_factor() else {
                return false;
            };
            (size.width as f64 / scale - startup_width).abs() <= 1.
                && (size.height as f64 / scale - 56.).abs() <= 1.
        },
        "Initial bubble client size is incorrect before hover",
    )?;
    check_startup_viewport(app, &bubble, startup_width)?;
    require(
        app.tray_by_id("metra-status").is_some(),
        "Native tray was not created",
    )?;
    {
        let mut snapshot = state.service.snapshot.lock().map_err(|e| e.to_string())?;
        let snapshot = &mut *snapshot;
        for data in [&mut snapshot.cursor, &mut snapshot.codex] {
            data.status = ProviderStatus::Available;
            data.quotas = vec![QuotaWindow::from_used_percent("Smoke", 37., None, None)];
        }
        snapshot.refreshing = false;
    }
    state.service.update_settings(|settings| {
        settings.bubble_provider_order = vec![Provider::Codex, Provider::Cursor];
        settings.bubble_percent_mode = BubblePercentMode::Used;
        settings.cursor_bubble_label = "CU".into();
    })?;
    dispatch_tray_action(app, "display")?;
    await_native(
        || state.service.payload().settings.display_mode == DisplayMode::StatusBar,
        "Tray display action did not run",
    )?;
    settle();
    require(
        !bubble.is_visible().map_err(|e| e.to_string())?,
        "Status-bar mode did not hide the bubble",
    )?;
    let payload = state.service.payload();
    let mut rotation = Vec::new();
    for cycle in 0..3 {
        rotation.push(tray::update(app, &payload, cycle)?);
        settle();
    }
    require(
        rotation
            == vec![
                Some(Provider::Codex),
                Some(Provider::Cursor),
                Some(Provider::Codex),
            ],
        "Tray rotation lost visibility/order",
    )?;
    state.tray_cycle.store(1, Ordering::Relaxed);
    publish(app);
    require(
        state.tray_observed_provider.load(Ordering::Relaxed) == provider_mask(Provider::Cursor),
        "State publishing reset the displayed provider",
    )?;
    await_native(
        || {
            state.tray_cycle.load(Ordering::Relaxed) != 1
                && state.tray_observed_provider.load(Ordering::Relaxed)
                    == provider_mask(Provider::Codex)
        },
        "Production five-second tray timer did not advance",
    )?;
    require(
        state.tray_observed_provider.load(Ordering::Relaxed) == provider_mask(Provider::Codex),
        "Tray timer did not present the next provider",
    )?;
    dispatch_tray_action(app, "display")?;
    await_native(
        || state.service.payload().settings.display_mode == DisplayMode::Bubble,
        "Tray display action did not restore bubble mode",
    )?;
    settle();
    require(
        bubble.is_visible().map_err(|e| e.to_string())?,
        "Bubble mode did not restore the bubble",
    )?;
    dispatch_tray_action(app, "details")?;
    await_native(
        || panel.is_visible().unwrap_or(false),
        "Tray details action did not open panel",
    )?;
    settle();
    require(
        panel.is_visible().map_err(|e| e.to_string())?,
        "Details panel did not open",
    )?;
    let panel_bounds = || -> Result<_> {
        Ok((
            panel.outer_position().map_err(|e| e.to_string())?,
            panel.outer_size().map_err(|e| e.to_string())?,
        ))
    };
    let details_bounds = panel_bounds()?;
    dispatch_tray_action(app, "settings")?;
    await_native(
        || *state.panel.lock().unwrap() == "settings",
        "Tray settings action did not run",
    )?;
    settle();
    require(
        *state.panel.lock().map_err(|e| e.to_string())? == "settings",
        "Settings menu action was lost",
    )?;
    require(
        panel_bounds()? == details_bounds,
        "Switching to settings moved or resized the panel",
    )?;
    dispatch_tray_action(app, "details")?;
    await_native(
        || *state.panel.lock().unwrap() == "details",
        "Tray details reopen action did not run",
    )?;
    settle();
    require(
        panel_bounds()? == details_bounds,
        "Returning to details moved or resized the panel",
    )?;
    dispatch_tray_action(app, "details")?;
    await_native(
        || !panel.is_visible().unwrap_or(true),
        "Tray click did not toggle details closed",
    )?;
    settle();
    require(
        !panel.is_visible().map_err(|e| e.to_string())?,
        "Panel did not hide",
    )?;
    resize_overlay(&bubble, LogicalSize::new(80., 80.))?;
    settle();
    check_unclipped_surface(&bubble)?;
    resize_overlay(&bubble, LogicalSize::new(56., 56.))?;
    settle();
    set_peek(app, false, false)?;
    change_settings(app, Change::Snap(true))?;
    settle();
    let scale = bubble.scale_factor().map_err(|e| e.to_string())?;
    require(
        (bubble.outer_size().map_err(|e| e.to_string())?.width as f64 / scale - 32.).abs() <= 1.,
        "Docked capsule width is incorrect",
    )?;
    check_unclipped_surface(&bubble)?;
    check_idle_usage(app, &bubble)?;
    set_peek(app, false, false)?;
    settle();
    require(
        (bubble.outer_size().map_err(|e| e.to_string())?.width as f64 / scale - 56.).abs() <= 1.,
        "Hover expansion width is incorrect",
    )?;
    check_unclipped_surface(&bubble)?;
    #[cfg(target_os = "macos")]
    macos::check_tray_template(app)?;
    #[cfg(windows)]
    windows::check_solid_surfaces(app, &bubble, &panel)?;
    Ok(
        json!({ "ok": true, "os": std::env::consts::OS, "version": env!("CARGO_PKG_VERSION"),
        "nativeTray": true, "rotation": rotation, "modeSwitch": true, "panels": true, "menuDispatcher": true, "productionTimer": true,
        "capsule": true, "idleUsage": true, "smoothOutline": cfg!(windows), "transparentEdges": cfg!(windows), "solidSurfaces": cfg!(windows),
        "nativeTemplate": cfg!(target_os = "macos"), "isolated": true }),
    )
}
fn check_startup_viewport(app: &AppHandle, bubble: &WebviewWindow, width: f64) -> Result<()> {
    let (send, receive) = std::sync::mpsc::channel();
    let listener = app.listen("metra-smoke-startup", move |event| {
        let _ = send.send(event.payload().to_owned());
    });
    let result = (|| {
        bubble
            .eval(
                r#"(() => {
            const report = () => {
                const ball = document.querySelector('#bubble');
                if (!ball) { setTimeout(report, 50); return; }
                const bounds = ball.getBoundingClientRect();
                window.__TAURI_INTERNALS__.invoke('plugin:event|emit', {
                    event: 'metra-smoke-startup',
                    payload: [innerWidth, innerHeight, bounds.width, bounds.height]
                });
            };
            requestAnimationFrame(report);
        })()"#,
            )
            .map_err(|e| e.to_string())?;
        let payload = receive
            .recv_timeout(Duration::from_secs(7))
            .map_err(|e| format!("Startup WebView did not report geometry: {e}"))?;
        let sizes: Vec<f64> = serde_json::from_str(&payload).map_err(|e| e.to_string())?;
        require(
            sizes.len() == 4
                && sizes
                    .iter()
                    .zip([width, 56., width, 56.])
                    .all(|(actual, expected)| (actual - expected).abs() <= 1.),
            &format!("Startup WebView/bubble geometry mismatch: {sizes:?}"),
        )
    })();
    app.unlisten(listener);
    result
}
fn check_idle_usage(app: &AppHandle, bubble: &WebviewWindow) -> Result<()> {
    let (send, receive) = std::sync::mpsc::channel();
    let listener = app.listen("metra-smoke-usage", move |event| {
        let _ = send.send(event.payload().to_owned());
    });
    let result = (|| {
        bubble
            .eval(
                r#"(() => {
                    const report = () => window.__TAURI_INTERNALS__.invoke('plugin:event|emit', {
                        event: 'metra-smoke-usage',
                        payload: document.querySelector('#bubble')?.textContent ?? ''
                    });
                    window.metraSmokeObserver = new MutationObserver(report);
                    window.metraSmokeObserver.observe(document.querySelector('#app'), {
                        subtree: true, childList: true, characterData: true
                    });
                    report();
                })()"#,
            )
            .map_err(|error| error.to_string())?;
        let initial = receive
            .recv_timeout(Duration::from_secs(7))
            .map_err(|error| format!("Capsule observer did not start: {error}"))?;
        require(
            initial.contains("37%"),
            "Capsule did not show initial usage",
        )?;
        #[cfg(target_os = "macos")]
        macos::deactivate(app)?;
        let seconds = std::env::var("METRA_IDLE_SMOKE_SECONDS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(2);
        std::thread::sleep(Duration::from_secs(seconds));
        {
            let state = app.state::<Desktop>();
            let mut snapshot = state.service.snapshot.lock().map_err(|e| e.to_string())?;
            let snapshot = &mut *snapshot;
            for data in [&mut snapshot.cursor, &mut snapshot.codex] {
                data.quotas = vec![QuotaWindow::from_used_percent("Smoke", 61., None, None)];
            }
        }
        publish(app);
        let deadline = Instant::now() + Duration::from_secs(7);
        loop {
            let text = receive
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .map_err(|error| format!("Idle capsule did not render updated usage: {error}"))?;
            if text.matches("61%").count() == 2 {
                break;
            }
        }
        require(
            app.state::<Desktop>().peek.load(Ordering::Acquire),
            "Usage update unexpectedly expanded the capsule",
        )
    })();
    app.unlisten(listener);
    let _ = bubble.eval("window.metraSmokeObserver?.disconnect()");
    result
}
fn check_unclipped_surface(window: &WebviewWindow) -> Result<()> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, GetWindowRgn};
        let handle = window.hwnd().map_err(|e| e.to_string())?.0;
        // SAFETY: inspect the live HWND with a temporary region owned by this function.
        unsafe {
            let region = CreateRectRgn(0, 0, 0, 0);
            require(
                !region.is_null(),
                "Could not allocate region for inspection",
            )?;
            let result = GetWindowRgn(handle, region);
            DeleteObject(region);
            require(
                result == 0,
                "A native hard clip is cutting off antialiased window edges",
            )?;
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window;
    }
    Ok(())
}
