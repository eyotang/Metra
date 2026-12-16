use gpui_kit::{App, Window};
use metra_lib::geometry::WorkArea;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

#[cfg(windows)]
pub(super) fn hwnd(window: &Window) -> Result<windows_sys::Win32::Foundation::HWND, String> {
    match HasWindowHandle::window_handle(window)
        .map_err(|e| e.to_string())?
        .as_raw()
    {
        RawWindowHandle::Win32(handle) => Ok(handle.hwnd.get() as _),
        _ => Err("Expected a Windows overlay".into()),
    }
}

pub(super) fn start_move(window: &Window) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::{
            Input::KeyboardAndMouse::{GetCapture, ReleaseCapture},
            WindowsAndMessaging::{GetMessagePos, HTCAPTION, PostMessageW, SC_MOVE, WM_SYSCOMMAND},
        };
        let hwnd = hwnd(window)?;
        // GPUI captures the mouse on button down. Hand it to the system move
        // loop after the current GPUI input callback has returned.
        // SAFETY: the HWND belongs to this window and the message carries only values.
        unsafe {
            if GetCapture() == hwnd && ReleaseCapture() == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            if PostMessageW(
                hwnd,
                WM_SYSCOMMAND,
                (SC_MOVE | HTCAPTION) as usize,
                GetMessagePos() as isize,
            ) == 0
            {
                return Err(std::io::Error::last_os_error().to_string());
            }
        }
    }
    #[cfg(not(windows))]
    window.start_window_move();
    Ok(())
}

#[cfg(windows)]
pub(super) fn gui_thread_info(
    hwnd: windows_sys::Win32::Foundation::HWND,
) -> Option<windows_sys::Win32::UI::WindowsAndMessaging::GUITHREADINFO> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GUITHREADINFO, GetGUIThreadInfo, GetWindowThreadProcessId,
    };
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: Win32 validates the HWND and writes to a sized, live output structure.
    unsafe {
        let thread = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
        (thread != 0 && GetGUIThreadInfo(thread, &mut info) != 0).then_some(info)
    }
}

#[cfg(windows)]
fn windows_monitor_area(
    monitor: windows_sys::Win32::Graphics::Gdi::HMONITOR,
) -> Option<(WorkArea, f64, bool)> {
    use windows_sys::Win32::{
        Graphics::Gdi::{GetMonitorInfoW, MONITORINFO},
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::MONITORINFOF_PRIMARY,
        },
    };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut xdpi, mut ydpi) = (0, 0);
    // SAFETY: Windows supplied the monitor handle and all outputs are writable.
    let scale = unsafe {
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut xdpi, &mut ydpi) == 0 && xdpi > 0 {
            f64::from(xdpi) / 96.
        } else {
            1.
        }
    };
    let r = info.rcWork;
    Some((
        WorkArea {
            x: r.left as f64,
            y: r.top as f64,
            width: (r.right - r.left) as f64,
            height: (r.bottom - r.top) as f64,
        },
        scale,
        info.dwFlags & MONITORINFOF_PRIMARY != 0,
    ))
}

/// Enumerate physical work areas instead of GPUI's X11 screen (which can span
/// several monitors). Keep the per-monitor scale for legacy logical positions.
pub(super) fn monitor_areas(window: &Window, cx: &App) -> Result<Vec<(WorkArea, f64)>, String> {
    #[cfg(target_os = "linux")]
    {
        use x11rb::{
            connection::Connection,
            protocol::{
                randr::ConnectionExt as _,
                xproto::{AtomEnum, ConnectionExt as _},
            },
        };
        let (connection, screen) = x11rb::connect(None).map_err(|e| e.to_string())?;
        let root = connection.setup().roots[screen].root;
        let scale = f64::from(window.scale_factor());
        let mut areas = Vec::new();
        if let Ok(cookie) = connection.randr_get_monitors(root, true) {
            if let Ok(reply) = cookie.reply() {
                // EWMH reports a desktop work area excluding panels/docks. Some
                // compositors omit it; physical monitor bounds remain usable.
                let work = (|| {
                    let atom = connection
                        .intern_atom(true, b"_NET_WORKAREA")
                        .ok()?
                        .reply()
                        .ok()?
                        .atom;
                    let reply = connection
                        .get_property(false, root, atom, AtomEnum::CARDINAL, 0, 4)
                        .ok()?
                        .reply()
                        .ok()?;
                    let values: Vec<_> = reply.value32()?.collect();
                    (values.len() == 4).then(|| WorkArea {
                        x: values[0] as i32 as f64,
                        y: values[1] as i32 as f64,
                        width: values[2] as f64,
                        height: values[3] as f64,
                    })
                })();
                for monitor in reply.monitors {
                    let mut area = WorkArea {
                        x: monitor.x as f64,
                        y: monitor.y as f64,
                        width: monitor.width as f64,
                        height: monitor.height as f64,
                    };
                    if let Some(work) = work {
                        let x = area.x.max(work.x);
                        let y = area.y.max(work.y);
                        let right = (area.x + area.width).min(work.x + work.width);
                        let bottom = (area.y + area.height).min(work.y + work.height);
                        if right > x && bottom > y {
                            area = WorkArea {
                                x,
                                y,
                                width: right - x,
                                height: bottom - y,
                            };
                        }
                    }
                    if monitor.primary {
                        areas.insert(0, (area, scale));
                    } else {
                        areas.push((area, scale));
                    }
                }
            }
        }
        if !areas.is_empty() {
            return Ok(areas);
        }
    }
    #[cfg(target_os = "macos")]
    {
        use objc2::MainThreadMarker;
        use objc2_app_kit::NSScreen;
        let mtm = MainThreadMarker::new().ok_or("Window access requires main thread")?;
        let screens = NSScreen::screens(mtm);
        let primary = screens.firstObject().ok_or("No display available")?;
        let top = primary.frame().size.height;
        let mut areas = Vec::new();
        for screen in screens.iter() {
            let visible = screen.visibleFrame();
            let scale = screen.backingScaleFactor();
            areas.push((
                WorkArea {
                    x: visible.origin.x * scale,
                    y: (top - visible.origin.y - visible.size.height) * scale,
                    width: visible.size.width * scale,
                    height: visible.size.height * scale,
                },
                scale,
            ));
        }
        return Ok(areas);
    }
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::{
            Foundation::{LPARAM, RECT},
            Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR},
        };
        use windows_sys::core::BOOL;
        unsafe extern "system" fn visit(
            monitor: HMONITOR,
            _: HDC,
            _: *mut RECT,
            context: LPARAM,
        ) -> BOOL {
            if let Some((work, scale, primary)) = windows_monitor_area(monitor) {
                // SAFETY: EnumDisplayMonitors synchronously passes our live vector.
                let areas = unsafe { &mut *(context as *mut Vec<(WorkArea, f64)>) };
                if primary {
                    areas.insert(0, (work, scale));
                } else {
                    areas.push((work, scale));
                }
            }
            1
        }
        let mut areas: Vec<(WorkArea, f64)> = Vec::new();
        // SAFETY: callback and output vector live for this synchronous call.
        unsafe {
            EnumDisplayMonitors(
                std::ptr::null_mut(),
                std::ptr::null(),
                Some(visit),
                &mut areas as *mut _ as isize,
            );
        }
        if !areas.is_empty() {
            return Ok(areas);
        }
    }
    #[allow(unreachable_code)]
    {
        let display = window
            .display(cx)
            .or_else(|| cx.primary_display())
            .ok_or("No display available")?;
        let bounds = display.visible_bounds();
        let scale = f64::from(window.scale_factor());
        Ok(vec![(
            WorkArea {
                x: f64::from(f32::from(bounds.origin.x)) * scale,
                y: f64::from(f32::from(bounds.origin.y)) * scale,
                width: f64::from(f32::from(bounds.size.width)) * scale,
                height: f64::from(f32::from(bounds.size.height)) * scale,
            },
            scale,
        )])
    }
}

pub(super) fn work_area(window: &Window, cx: &App) -> Result<(WorkArea, f64), String> {
    #[cfg(windows)]
    if let Ok(hwnd) = hwnd(window) {
        use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
        // SAFETY: GPUI owns the live HWND. At a seam, choose the monitor
        // containing the largest part of the window.
        let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        if let Some((area, scale, _)) = windows_monitor_area(monitor) {
            return Ok((area, scale));
        }
    }
    let areas = monitor_areas(window, cx)?;
    position(window)
        .ok()
        .and_then(|(x, y)| metra_lib::geometry::nearby_work_area(&areas, x as f64, y as f64))
        .or_else(|| areas.first().copied())
        .ok_or("No display available".into())
}

pub(super) fn work_area_at(
    window: &Window,
    cx: &App,
    x: f64,
    y: f64,
) -> Result<(WorkArea, f64), String> {
    metra_lib::geometry::nearby_work_area(&monitor_areas(window, cx)?, x, y)
        .ok_or_else(|| "No display available".into())
}

pub(super) fn clamp_to_work_area(window: &Window, cx: &App) -> Result<(), String> {
    let (work, scale) = work_area(window, cx)?;
    let (x, y) = position(window)?;
    let bounds = window.bounds();
    let (x, y) = work.clamp(
        x as f64,
        y as f64,
        f64::from(f32::from(bounds.size.width)) * scale,
        f64::from(f32::from(bounds.size.height)) * scale,
    );
    move_to(window, x, y)
}

pub(super) fn initial_work_area(
    window: &Window,
    cx: &App,
    settings: &metra_lib::settings::AppSettings,
) -> Result<(WorkArea, f64), String> {
    let areas = monitor_areas(window, cx)?;
    metra_lib::geometry::saved_work_area(
        &areas,
        settings.bubble_position,
        settings.bubble_position_version,
    )
    .ok_or("No display available".into())
}

pub(super) fn position(window: &Window) -> Result<(i32, i32), String> {
    let handle = HasWindowHandle::window_handle(window)
        .map_err(|e| e.to_string())?
        .as_raw();
    #[cfg(target_os = "linux")]
    if let RawWindowHandle::Xcb(handle) = handle {
        use x11rb::{connection::Connection, protocol::xproto::ConnectionExt};
        let (connection, screen) = x11rb::connect(None).map_err(|e| e.to_string())?;
        let result = connection
            .translate_coordinates(
                handle.window.get(),
                connection.setup().roots[screen].root,
                0,
                0,
            )
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| e.to_string())?;
        return Ok((i32::from(result.dst_x), i32::from(result.dst_y)));
    }
    #[cfg(windows)]
    if let RawWindowHandle::Win32(handle) = handle {
        let mut origin = windows_sys::Win32::Foundation::POINT::default();
        // Geometry uses GPUI's content size, so its origin must also be the
        // client origin. Popup HWNDs can retain invisible non-client margins.
        // SAFETY: live HWND and writable POINT initialized to client (0,0).
        if unsafe {
            windows_sys::Win32::Graphics::Gdi::ClientToScreen(handle.hwnd.get() as _, &mut origin)
        } == 0
        {
            return Err(std::io::Error::last_os_error().to_string());
        }
        return Ok((origin.x, origin.y));
    }
    #[cfg(target_os = "macos")]
    if let RawWindowHandle::AppKit(handle) = handle {
        use objc2::{MainThreadMarker, msg_send};
        use objc2_app_kit::{NSScreen, NSView};
        use objc2_foundation::NSRect;
        let mtm = MainThreadMarker::new().ok_or("Window access requires main thread")?;
        // SAFETY: the raw view belongs to the live GPUI window and is accessed on the main thread.
        unsafe {
            let view = &*(handle.ns_view.as_ptr() as *const NSView);
            let native = view.window().ok_or("Native window unavailable")?;
            let frame: NSRect = msg_send![&*native, frame];
            let screens = NSScreen::screens(mtm);
            let primary = screens.firstObject().ok_or("No display available")?;
            let top = primary.frame().size.height;
            let scale = f64::from(window.scale_factor());
            return Ok((
                (frame.origin.x * scale).round() as i32,
                ((top - frame.origin.y - frame.size.height) * scale).round() as i32,
            ));
        }
    }
    Err("Positioned overlays require a supported native window (X11/XWayland on Linux)".into())
}
pub(super) fn set_bubble_bounds(
    window: &mut Window,
    x: i32,
    y: i32,
    size: gpui_kit::Size<gpui_kit::Pixels>,
) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        // Separate resize and move requests can briefly expose a gap on the right.
        let size = size.to_device_pixels(window.scale_factor());
        configure_x11(
            window,
            x,
            y,
            Some((size.width.0 as u32, size.height.0 as u32)),
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        window.resize(size);
        move_to(window, x, y)
    }
}

#[cfg(target_os = "linux")]
fn configure_x11(window: &Window, x: i32, y: i32, size: Option<(u32, u32)>) -> Result<(), String> {
    use x11rb::{
        connection::Connection,
        protocol::xproto::{ConfigureWindowAux, ConnectionExt},
    };
    let RawWindowHandle::Xcb(handle) = HasWindowHandle::window_handle(window)
        .map_err(|e| e.to_string())?
        .as_raw()
    else {
        return Err("Positioned overlays require X11/XWayland on Linux".into());
    };
    let mut bounds = ConfigureWindowAux::new().x(x).y(y);
    if let Some((width, height)) = size {
        bounds = bounds.width(width).height(height);
    }
    let (connection, _) = x11rb::connect(None).map_err(|e| e.to_string())?;
    connection
        .configure_window(handle.window.get(), &bounds)
        .map_err(|e| e.to_string())?
        .check()
        .map_err(|e| e.to_string())?;
    connection.flush().map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
pub(super) fn move_to(window: &Window, x: i32, y: i32) -> Result<(), String> {
    configure_x11(window, x, y, None)
}

#[cfg(not(target_os = "linux"))]
pub(super) fn move_to(window: &Window, x: i32, y: i32) -> Result<(), String> {
    let handle = HasWindowHandle::window_handle(window)
        .map_err(|e| e.to_string())?
        .as_raw();
    #[cfg(windows)]
    if let RawWindowHandle::Win32(handle) = handle {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        use windows_sys::Win32::{
            Foundation::{POINT, RECT},
            Graphics::Gdi::ClientToScreen,
        };
        for _ in 0..2 {
            let mut outer = RECT::default();
            let mut client = POINT::default();
            // SAFETY: GPUI owns the live HWND; output structures are writable.
            unsafe {
                if GetWindowRect(handle.hwnd.get() as _, &mut outer) == 0
                    || ClientToScreen(handle.hwnd.get() as _, &mut client) == 0
                {
                    return Err(std::io::Error::last_os_error().to_string());
                }
                if SetWindowPos(
                    handle.hwnd.get() as _,
                    HWND_TOPMOST,
                    x - (client.x - outer.left),
                    y - (client.y - outer.top),
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE,
                ) == 0
                {
                    return Err(std::io::Error::last_os_error().to_string());
                }
            }
            // Re-read once after a possible per-monitor DPI transition.
            if position(window)? == (x, y) {
                break;
            }
        }
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    if let RawWindowHandle::AppKit(handle) = handle {
        use objc2::{MainThreadMarker, msg_send};
        use objc2_app_kit::{NSScreen, NSView};
        use objc2_foundation::NSPoint;
        let mtm = MainThreadMarker::new().ok_or("Window access requires main thread")?;
        // SAFETY: live AppKit objects; position change occurs on the main thread.
        unsafe {
            let view = &*(handle.ns_view.as_ptr() as *const NSView);
            let native = view.window().ok_or("Native window unavailable")?;
            let screens = NSScreen::screens(mtm);
            let primary = screens.firstObject().ok_or("No display available")?;
            let scale = f64::from(window.scale_factor());
            let _: () = msg_send![&*native,setFrameTopLeftPoint:NSPoint::new(x as f64/scale,primary.frame().size.height-y as f64/scale)];
        }
        return Ok(());
    }
    Err("Positioned overlays require a supported native window (X11/XWayland on Linux)".into())
}

/// Transparent overlays draw their own outlines. Remove the system chrome that
/// would be visible through the window's transparent margins.
pub(super) fn configure_overlay(window: &Window) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Graphics::Dwm::{
            DWMNCRP_DISABLED, DWMWA_NCRENDERING_POLICY, DwmSetWindowAttribute,
        };
        let hwnd = hwnd(window)?;
        let policy = DWMNCRP_DISABLED;
        // SAFETY: GPUI owns this live HWND; the policy pointer and size agree.
        let result = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_NCRENDERING_POLICY as u32,
                (&policy as *const i32).cast(),
                std::mem::size_of_val(&policy) as u32,
            )
        };
        if result < 0 {
            return Err(format!("Could not disable overlay frame: {result:#x}"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{NSColor, NSView};
        let RawWindowHandle::AppKit(handle) = HasWindowHandle::window_handle(window)
            .map_err(|e| e.to_string())?
            .as_raw()
        else {
            return Err("Expected an AppKit overlay".into());
        };
        // SAFETY: GPUI supplies a live NSView on the AppKit main thread.
        let view = unsafe { &*handle.ns_view.as_ptr().cast::<NSView>() };
        let native = view.window().ok_or("Native overlay is unavailable")?;
        native.setHasShadow(false);
        native.setBackgroundColor(Some(&NSColor::clearColor()));
        #[cfg(feature = "native-smoke")]
        assert!(
            !native.hasShadow(),
            "Transparent overlay must not have a system shadow"
        );
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let _ = window;
    Ok(())
}
