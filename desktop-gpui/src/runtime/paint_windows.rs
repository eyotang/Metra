//! Composited native pixels, sampled only over a synthetic test backdrop.
use super::*;
use std::{path::Path, time::Duration};
use windows_sys::Win32::{
    Foundation::POINT,
    Graphics::{
        Dwm::DwmFlush,
        Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
            CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits,
            ReleaseDC, SRCCOPY, SelectObject,
        },
    },
    UI::WindowsAndMessaging::{GetCursorPos, SetCursorPos},
};
type Result<T> = std::result::Result<T, String>;
fn require(value: bool, message: &str) -> Result<()> {
    if value { Ok(()) } else { Err(message.into()) }
}
struct Backdrop(u32);
impl Render for Backdrop {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(rgb(self.0))
    }
}
pub(super) fn start(cx: &mut App) {
    assert!(std::env::var_os("METRA_GPUI_DEMO").is_some());
    let config = std::env::var_os("METRA_CONFIG_DIR").expect("Isolated configuration");
    let directory = std::path::PathBuf::from(&config).join("native-screens");
    std::fs::create_dir_all(&directory).unwrap();
    let bubble = cx.global::<Runtime>().bubble.unwrap();
    let (work, scale) = bubble
        .update(cx, |_, window, cx| {
            native_window::work_area(window, cx).unwrap()
        })
        .unwrap();
    let view = cx.new(|_| Backdrop(0x28a058));
    let backdrop_view = view.clone();
    let (backdrop, _) = gpui_kit::open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(
                    px((work.width / scale) as f32),
                    px((work.height / scale) as f32),
                ),
                cx,
            ))),
            titlebar: None,
            focus: false,
            kind: WindowKind::PopUp,
            ..Default::default()
        },
        cx,
        move |window, cx| {
            native_window::move_to(window, work.x as i32, work.y as i32).unwrap();
            window.resize(size(
                px((work.width / scale) as f32),
                px((work.height / scale) as f32),
            ));
            let _ = cx;
            backdrop_view
        },
    )
    .unwrap();
    cx.spawn(async move |cx| {
        for name in ["bubble","capsule","panel"] {
            cx.update(|cx| {
                let dashboard = cx.global::<Runtime>().dashboard.clone();
                dashboard.update(cx, |dashboard,cx| dashboard.save(metra_lib::settings_change::Change::Snap(name=="capsule"),cx));
            });
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let surface = cx.update(|cx| {
                let surface = if name=="panel" { open_panel(Page::Details,cx); cx.global::<Runtime>().panel.unwrap() } else { cx.global::<Runtime>().bubble.unwrap() };
                surface.update(cx, |_,window,_| native_window::move_to(window,(work.x+100.) as i32,(work.y+100.) as i32).unwrap()).unwrap();
                surface
            });
            let original_pointer = (name == "bubble").then(|| {
                // SAFETY: the output POINT is initialized, writable and lives through the call.
                let mut original_pointer = POINT::default();
                assert_ne!(unsafe { GetCursorPos(&mut original_pointer) }, 0);
                set_pointer_position(work.x as i32 + 10, work.y as i32 + 10);
                original_pointer
            });
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let green_surface = cx.update(|cx| sample(surface,cx));
            save(&directory.join(format!("{name}-green_surface.png")),&green_surface);
            let corner_pixels = corners(&green_surface);
            assert!(corner_pixels.iter().all(|pixel| pixel.iter().zip([40u8,160,88]).all(|(a,b)| a.abs_diff(b)<=2)), "{name}: opaque corner pixels {corner_pixels:?}");
            if name != "panel" {
                cx.update(|cx| assert_clear_below(surface, [40, 160, 88], cx));
            }
            if let Some(original_pointer) = original_pointer {
                cx.update(|cx| move_mouse_in_bubble(surface, cx));
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let hovered = cx.update(|cx| sample(surface,cx));
                set_pointer_position(original_pointer.x, original_pointer.y);
                save(&directory.join("bubble-hovered.png"), &hovered);
                assert_same_bubble_content(&green_surface, &hovered);
            }
            assert!(green_surface.2.chunks_exact(4).any(|pixel| pixel[..3].iter().map(|p| *p as u32).sum::<u32>()<150), "Missing painted opaque content");
            cx.update(|cx| view.update(cx, |view,cx| { view.0=0xb43282; cx.notify(); }));
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let purple_surface = cx.update(|cx| sample(surface,cx));
            save(&directory.join(format!("{name}-purple_surface.png")),&purple_surface);
            assert!(corners(&purple_surface).iter().all(|pixel| pixel.iter().zip([180u8,50,130]).all(|(a,b)| a.abs_diff(b)<=2)), "{name}: backdrop did not update through corners");
            if name != "panel" {
                cx.update(|cx| assert_clear_below(surface, [180, 50, 130], cx));
            }
            let center = ((green_surface.1/2*green_surface.0+green_surface.0/2)*4) as usize;
            assert!(green_surface.2[center..center+3].iter().zip(&purple_surface.2[center..center+3]).all(|(a,b)| a.abs_diff(*b)<=1), "{name}: center is translucent");
            if let Some(original_pointer) = original_pointer {
                check_bubble_drag(surface, original_pointer, cx).await;
            }
            cx.update(|cx| view.update(cx, |view,cx| { view.0=0x28a058; cx.notify(); }));
        }
        cx.update(|cx| {
            backdrop.update(cx, |_,window,_| window.remove_window()).unwrap();
            std::fs::write(Path::new(&config).join("native-smoke.result"), "PASS: native bubble drag and saved drop position, composited bubble/capsule/panel have transparent corners, opaque content, no frame below the bubble, and unobstructed hover content").unwrap();
            cx.quit();
        });
    }).detach();
}
fn sample(surface: AnyWindowHandle, cx: &mut App) -> (u32, u32, Vec<u8>) {
    surface
        .update(cx, |_, window, _| {
            let (x, y) = native_window::position(window).unwrap();
            let scale = window.scale_factor();
            let width = (f32::from(window.bounds().size.width) * scale).round() as u32;
            let height = (f32::from(window.bounds().size.height) * scale).round() as u32;
            (width, height, capture(x, y, width, height).unwrap())
        })
        .unwrap()
}

fn set_pointer_position(x: i32, y: i32) {
    // SAFETY: SetCursorPos takes physical coordinates by value.
    assert_ne!(unsafe { SetCursorPos(x, y) }, 0);
}

fn move_mouse_in_bubble(surface: AnyWindowHandle, cx: &mut App) {
    surface
        .update(cx, |_, window, _| {
            let (x, y) = native_window::position(window).unwrap();
            let scale = window.scale_factor();
            let size = window.bounds().size;
            set_pointer_position(
                x + (f32::from(size.width) * scale / 2.).round() as i32,
                y + (f32::from(size.height) * scale / 2.).round() as i32,
            );
        })
        .unwrap();
}

async fn check_bubble_drag(bubble: AnyWindowHandle, original_pointer: POINT, cx: &AsyncApp) {
    use windows_sys::Win32::UI::WindowsAndMessaging::WindowFromPoint;
    let (hwnd, step, target) = cx.update(|cx| {
        move_mouse_in_bubble(bubble, cx);
        bubble
            .update(cx, |_, window, cx| {
                let areas = native_window::monitor_areas(window, cx).unwrap();
                // The fixture starts on the primary. Also exercise a real move on single-display CI.
                let (area, _) = areas.get(1).unwrap_or(&areas[0]);
                let target = POINT {
                    x: (area.x + area.width / 2.) as i32,
                    y: (area.y + area.height / 2.) as i32,
                };
                (
                    native_window::hwnd(window).unwrap() as isize,
                    (8. * window.scale_factor()).ceil() as i32,
                    target,
                )
            })
            .unwrap()
    });
    cx.background_executor()
        .spawn(async move { drag_cursor(hwnd, step, target) })
        .await;
    let mut saved_drop = false;
    for _ in 0..40 {
        cx.background_executor()
            .timer(Duration::from_millis(50))
            .await;
        saved_drop = cx.update(|cx| {
            let (x, y) = bubble
                .update(cx, |_, window, _| native_window::position(window).unwrap())
                .unwrap();
            let saved = cx
                .global::<Runtime>()
                .dashboard
                .read(cx)
                .service
                .store
                .load()
                .bubble_position;
            // SAFETY: hit-test the drop point in physical screen coordinates.
            let at_target = unsafe { WindowFromPoint(target) } as isize == hwnd;
            at_target && saved == Some(metra_lib::settings::SavedPosition { x, y })
        });
        if saved_drop {
            break;
        }
    }
    set_pointer_position(original_pointer.x, original_pointer.y);
    if !saved_drop {
        cx.update(|cx| {
            let origin = bubble.update(cx, |_, window, _| native_window::position(window).unwrap()).unwrap();
            let saved = cx.global::<Runtime>().dashboard.read(cx).service.store.load().bubble_position;
            panic!("Bubble missed the drop ({}, {}) or did not save it: window={origin:?}, saved={saved:?}", target.x, target.y);
        });
    }
    cx.update(|cx| {
        assert!(
            cx.global::<Runtime>().panel.is_none(),
            "Dragging must not open details"
        )
    });
}

fn drag_cursor(hwnd: isize, step: i32, target: POINT) {
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::{
            INPUT, INPUT_MOUSE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, SendInput,
        },
        WindowsAndMessaging::WindowFromPoint,
    };
    let button = |flags| {
        let mut input = INPUT {
            r#type: INPUT_MOUSE,
            ..Default::default()
        };
        input.Anonymous.mi.dwFlags = flags;
        // SAFETY: input is one initialized mouse event.
        unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) }
    };
    let mut start = POINT::default();
    // SAFETY: Win32 receives writable output structures or screen coordinates by value.
    unsafe {
        assert_ne!(GetCursorPos(&mut start), 0);
        assert_eq!(WindowFromPoint(start) as isize, hwnd);
        assert_eq!(button(MOUSEEVENTF_LEFTDOWN), 1);
        let mut captured = false;
        let mut move_loop = false;
        let threshold = start.x + 2 * step;
        for tick in 0..=16 {
            std::thread::sleep(Duration::from_millis(20));
            if let Some(info) = native_window::gui_thread_info(hwnd as _) {
                captured |= info.hwndCapture as isize == hwnd;
                move_loop |= info.hwndMoveSize as isize == hwnd;
            }
            // Cross the threshold inside the bubble, then trace the rest of the
            // gesture even on desktops that move only the outline until release.
            let (x, y) = if tick < 2 {
                (start.x + (tick + 1) * step, start.y)
            } else {
                (
                    threshold + (target.x - threshold) * (tick - 2) / 14,
                    start.y + (target.y - start.y) * (tick - 2) / 14,
                )
            };
            set_pointer_position(x, y);
        }
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(button(MOUSEEVENTF_LEFTUP), 1);
        eprintln!(
            "Drag ({}, {}) to ({}, {}): captured={captured}, system move loop={move_loop}",
            start.x, start.y, target.x, target.y
        );
    }
}

fn assert_same_bubble_content(rest: &(u32, u32, Vec<u8>), hovered: &(u32, u32, Vec<u8>)) {
    let (width, height, rest_pixels) = rest;
    assert_eq!((*width, *height), (hovered.0, hovered.1));
    let hovered_pixels = &hovered.2;
    let ring_offset = ((height / 32 * width + width / 2) * 4) as usize;
    assert!(
        rest_pixels[ring_offset..ring_offset + 3]
            .iter()
            .zip(&hovered_pixels[ring_offset..ring_offset + 3])
            .any(|(before, after)| before.abs_diff(*after) > 2),
        "The pointer did not trigger the bubble's hover gradient"
    );
    for row in height / 4..height * 3 / 4 {
        // The hover gradient belongs to the outer ring. The usage content is inside it.
        let columns =
            (row * width + width / 4) as usize * 4..(row * width + width * 3 / 4) as usize * 4;
        assert!(
            rest_pixels[columns.clone()]
                .iter()
                .zip(&hovered_pixels[columns])
                .all(|(before, after)| before.abs_diff(*after) <= 2),
            "Hover obscured the bubble content on row {row}"
        );
    }
}

fn assert_clear_below(surface: AnyWindowHandle, backdrop: [u8; 3], cx: &mut App) {
    surface
        .update(cx, |_, window, _| {
            let (x, y) = native_window::position(window).unwrap();
            let scale = window.scale_factor();
            let width = (f32::from(window.bounds().size.width) * scale).round() as u32;
            let height = (f32::from(window.bounds().size.height) * scale).round() as i32;
            let pixels = capture(x, y + height, width, 12).unwrap();
            assert!(
                pixels.chunks_exact(4).all(|pixel| pixel
                    .iter()
                    .zip(backdrop)
                    .all(|(channel, bg)| channel.abs_diff(bg) <= 2)),
                "Found a frame or shadow below the bubble"
            );
        })
        .unwrap();
}
fn corners(surface: &(u32, u32, Vec<u8>)) -> Vec<Vec<u8>> {
    let (width, height, pixels) = surface;
    [
        (1, 1),
        (width - 2, 1),
        (1, height - 2),
        (width - 2, height - 2),
    ]
    .iter()
    .map(|(x, y)| {
        let offset = ((y * width + x) * 4) as usize;
        pixels[offset..offset + 3].to_vec()
    })
    .collect()
}
fn save(path: &Path, surface: &(u32, u32, Vec<u8>)) {
    image::save_buffer(
        path,
        &surface.2,
        surface.0,
        surface.1,
        image::ColorType::Rgba8,
    )
    .unwrap();
}

fn capture(x: i32, y: i32, width: u32, height: u32) -> Result<Vec<u8>> {
    // SAFETY: all GDI objects belong to this short-lived capture. The bitmap is
    // deselected before reading/deletion, and every acquired DC is released.
    unsafe {
        let _ = DwmFlush();
        let screen = GetDC(std::ptr::null_mut());
        require(!screen.is_null(), "Could not acquire desktop capture DC")?;
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, width as i32, height as i32);
        if memory.is_null() || bitmap.is_null() {
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            if !memory.is_null() {
                DeleteDC(memory);
            }
            ReleaseDC(std::ptr::null_mut(), screen);
            return Err("Could not allocate native capture bitmap".into());
        }
        let previous = SelectObject(memory, bitmap);
        let copied = BitBlt(
            memory,
            0,
            0,
            width as i32,
            height as i32,
            screen,
            x,
            y,
            SRCCOPY | CAPTUREBLT,
        );
        SelectObject(memory, previous);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        let lines = GetDIBits(
            memory,
            bitmap,
            0,
            height,
            pixels.as_mut_ptr().cast(),
            &mut info,
            DIB_RGB_COLORS,
        );
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
        require(
            copied != 0 && lines == height as i32,
            "Could not read native desktop pixels",
        )?;
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        Ok(pixels)
    }
}
