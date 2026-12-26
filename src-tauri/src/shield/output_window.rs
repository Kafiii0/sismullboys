use crate::shield::win32::{MonitorDesc, ShieldRect};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, DIB_RGB_COLORS, EndPaint, HALFTONE,
    InvalidateRect, PAINTSTRUCT, SRCCOPY, SetBrushOrgEx, SetStretchBltMode, StretchDIBits,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetWindowRect, HWND_BOTTOM,
    LoadIconW, MSG, PM_REMOVE, PeekMessageW, RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos, ShowWindow, TranslateMessage, WM_CLOSE,
    WM_ERASEBKGND, WM_HOTKEY, WM_PAINT, WNDCLASSW, WS_EX_APPWINDOW, WS_POPUP,
};
use windows::core::{PCWSTR, w};

pub struct OutputFrameBuffer {
    pub width: i32,
    pub height: i32,
    pub bgra: Vec<u8>,
    pub version: u64,
    pub want_open: bool,
    pub fullscreen_monitor: Option<MonitorDesc>,
}

const HOTKEY_PANIC_ID: i32 = 1;

static SHARED_FRAME_PTR: Mutex<Option<Arc<Mutex<OutputFrameBuffer>>>> = Mutex::new(None);

unsafe extern "system" fn output_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_ERASEBKGND => LRESULT(1), // Prevent flicker
            WM_CLOSE => {
                // Hide instead of destroying so user can reopen anytime cleanly
                if let Ok(guard) = SHARED_FRAME_PTR.lock() {
                    if let Some(arc) = guard.as_ref() {
                        if let Ok(mut fb) = arc.lock() {
                            fb.want_open = false;
                        }
                    }
                }
                let _ = ShowWindow(hwnd, SW_HIDE);
                LRESULT(0)
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut client = RECT::default();
                let _ = GetClientRect(hwnd, &mut client);
                let dst_w = (client.right - client.left).max(1);
                let dst_h = (client.bottom - client.top).max(1);

                if let Ok(guard) = SHARED_FRAME_PTR.lock() {
                    if let Some(arc) = guard.as_ref() {
                        if let Ok(fb) = arc.lock() {
                            if fb.width > 0 && fb.height > 0 && fb.bgra.len() >= (fb.width as usize * fb.height as usize * 4) {
                                let bmi = BITMAPINFO {
                                    bmiHeader: BITMAPINFOHEADER {
                                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                                        biWidth: fb.width,
                                        biHeight: -fb.height, // top-down BGRA
                                        biPlanes: 1,
                                        biBitCount: 32,
                                        biCompression: BI_RGB.0,
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                };
                                SetStretchBltMode(hdc, HALFTONE);
                                let _ = SetBrushOrgEx(hdc, 0, 0, None);
                                let _ = StretchDIBits(
                                    hdc,
                                    0,
                                    0,
                                    dst_w,
                                    dst_h,
                                    0,
                                    0,
                                    fb.width,
                                    fb.height,
                                    Some(fb.bgra.as_ptr() as *const std::ffi::c_void),
                                    &bmi,
                                    DIB_RGB_COLORS,
                                    SRCCOPY,
                                );
                            }
                        }
                    }
                }

                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Spawns the native Win32 Clean Output window ("BIFROST Clean Output").
/// IMPORTANT: Your own laptop screen is NEVER covered by any overlay!
/// Only this window (shared to Google Meet/Zoom or placed on HDMI Projector) shows the censored output.
pub fn spawn_output_window_thread(
    frame_buf: Arc<Mutex<OutputFrameBuffer>>,
    output_hwnd_atomic: Arc<AtomicIsize>,
    panic_toggle_flag: Arc<AtomicBool>,
) {
    if let Ok(mut g) = SHARED_FRAME_PTR.lock() {
        *g = Some(frame_buf.clone());
    }

    std::thread::spawn(move || unsafe {
        let class_name = w!("BifrostCleanOutputClass");
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        // Tauri embeds icons/icon.ico at Win32 resource ID 32512
        let app_icon = LoadIconW(hinst, PCWSTR(32512 as *const u16)).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(output_wnd_proc),
            hInstance: hinst.into(),
            hIcon: app_icon,
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let initial_mon = crate::shield::win32::enumerate_monitors()
            .into_iter()
            .next()
            .unwrap_or(MonitorDesc {
                index: 0,
                left: 0,
                top: 0,
                width: 1920,
                height: 1080,
                is_primary: true,
                label: String::new(),
            });

        // Borderless 1:1 native resolution window (ZERO title bar, ZERO borders, crisp Full HD!)
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_APPWINDOW,
            class_name,
            w!("BIFROST Clean Output"),
            WS_POPUP,
            initial_mon.left,
            initial_mon.top,
            initial_mon.width,
            initial_mon.height,
            HWND::default(),
            None,
            None,
            None,
        ) else {
            return;
        };

        output_hwnd_atomic.store(hwnd.0 as isize, Ordering::SeqCst);

        // Global Ctrl+Shift+B hotkey for Panic Blackout
        let _ = RegisterHotKey(
            hwnd,
            HOTKEY_PANIC_ID,
            MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
            0x42, // 'B'
        );

        let mut last_version = u64::MAX;
        let mut is_currently_shown = false;
        let mut last_fullscreen_mon: Option<MonitorDesc> = None;
        let mut msg = MSG::default();

        loop {
            while PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_HOTKEY && msg.wParam.0 as i32 == HOTKEY_PANIC_ID {
                    panic_toggle_flag.store(true, Ordering::SeqCst);
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let (want_open, version, fs_mon) = {
                let fb = frame_buf.lock().unwrap();
                (fb.want_open, fb.version, fb.fullscreen_monitor.clone())
            };

            if want_open != is_currently_shown {
                if want_open {
                    if let Some(ref m) = fs_mon {
                        let _ = SetWindowPos(
                            hwnd,
                            HWND::default(),
                            m.left,
                            m.top,
                            m.width,
                            m.height,
                            SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                    } else {
                        // Place full-resolution borderless output cleanly at bottom of Z-order
                        // so it NEVER blocks your desktop, while Google Meet captures crisp 1:1 1080p!
                        let _ = SetWindowPos(
                            hwnd,
                            HWND_BOTTOM,
                            initial_mon.left,
                            initial_mon.top,
                            initial_mon.width,
                            initial_mon.height,
                            SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                    }
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                } else {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                is_currently_shown = want_open;
            }

            if want_open && fs_mon != last_fullscreen_mon {
                if let Some(ref m) = fs_mon {
                    let _ = SetWindowPos(
                        hwnd,
                        HWND::default(),
                        m.left,
                        m.top,
                        m.width,
                        m.height,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
                last_fullscreen_mon = fs_mon;
            }

            if is_currently_shown && version != last_version {
                last_version = version;
                let _ = InvalidateRect(hwnd, None, false);
            }

            std::thread::sleep(std::time::Duration::from_millis(12));
        }

        #[allow(unreachable_code)]
        {
            let _ = UnregisterHotKey(hwnd, HOTKEY_PANIC_ID);
        }
    });
}

#[allow(dead_code)]
pub fn get_output_window_rect(hwnd_raw: isize) -> Option<(i32, i32, i32, i32)> {
    if hwnd_raw == 0 {
        return None;
    }
    unsafe {
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        if !windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd).as_bool() {
            return None;
        }
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_ok() {
            Some((r.left, r.top, r.right, r.bottom))
        } else {
            None
        }
    }
}

/// Applies real-time in-memory masking (Mosaic / Frosted / Solid) directly on the BGRA output buffer.
/// Your physical screen is NEVER touched!
pub fn apply_mask_bgra(bgra: &mut [u8], buf_w: i32, buf_h: i32, r: &ShieldRect, style: &str) {
    let x1 = r.x.max(0).min(buf_w);
    let y1 = r.y.max(0).min(buf_h);
    let x2 = (r.x + r.w).max(0).min(buf_w);
    let y2 = (r.y + r.h).max(0).min(buf_h);
    if x2 <= x1 || y2 <= y1 {
        return;
    }

    let stride = (buf_w as usize) * 4;

    match style {
        "solid" => {
            for y in y1..y2 {
                let row = (y as usize) * stride;
                for x in x1..x2 {
                    let i = row + (x as usize) * 4;
                    let is_border = x == x1 || x == x2 - 1 || y == y1 || y == y2 - 1;
                    if is_border {
                        bgra[i] = 72;      // B
                        bgra[i + 1] = 29;  // G
                        bgra[i + 2] = 225; // R (Rose)
                        bgra[i + 3] = 255;
                    } else {
                        bgra[i] = 22;      // B
                        bgra[i + 1] = 15;  // G
                        bgra[i + 2] = 11;  // R (Obsidian)
                        bgra[i + 3] = 255;
                    }
                }
            }
        }
        "frosted" => {
            // Fast 18x18 pixelation + dark slate tint for sleek frosted glass look
            let block = 18i32;
            let mut by = y1;
            while by < y2 {
                let by_end = (by + block).min(y2);
                let mut bx = x1;
                while bx < x2 {
                    let bx_end = (bx + block).min(x2);
                    // Sample center pixel of block for ultra-fast O(1) mosaic
                    let sy = ((by + by_end) / 2) as usize;
                    let sx = ((bx + bx_end) / 2) as usize;
                    let si = sy * stride + sx * 4;
                    let b = ((bgra[si] as u32 * 55 + 42 * 45) / 100) as u8;
                    let g = ((bgra[si + 1] as u32 * 55 + 23 * 45) / 100) as u8;
                    let r_col = ((bgra[si + 2] as u32 * 55 + 15 * 45) / 100) as u8;

                    for y in by..by_end {
                        let row = (y as usize) * stride;
                        for x in bx..bx_end {
                            let i = row + (x as usize) * 4;
                            bgra[i] = b;
                            bgra[i + 1] = g;
                            bgra[i + 2] = r_col;
                            bgra[i + 3] = 255;
                        }
                    }
                    bx = bx_end;
                }
                by = by_end;
            }
            // Crisp 1px cyan border
            for x in x1..x2 {
                for y in [y1, y2 - 1] {
                    let i = (y as usize) * stride + (x as usize) * 4;
                    bgra[i] = 248;
                    bgra[i + 1] = 189;
                    bgra[i + 2] = 56;
                    bgra[i + 3] = 255;
                }
            }
            for y in y1..y2 {
                for x in [x1, x2 - 1] {
                    let i = (y as usize) * stride + (x as usize) * 4;
                    bgra[i] = 248;
                    bgra[i + 1] = 189;
                    bgra[i + 2] = 56;
                    bgra[i + 3] = 255;
                }
            }
        }
        _ => {
            // "mosaic" (default): crisp 16x16 classic privacy mosaic pixelation
            let block = 16i32;
            let mut by = y1;
            while by < y2 {
                let by_end = (by + block).min(y2);
                let mut bx = x1;
                while bx < x2 {
                    let bx_end = (bx + block).min(x2);
                    let sy = ((by + by_end) / 2) as usize;
                    let sx = ((bx + bx_end) / 2) as usize;
                    let si = sy * stride + sx * 4;
                    let b = bgra[si];
                    let g = bgra[si + 1];
                    let r_col = bgra[si + 2];

                    for y in by..by_end {
                        let row = (y as usize) * stride;
                        for x in bx..bx_end {
                            let i = row + (x as usize) * 4;
                            bgra[i] = b;
                            bgra[i + 1] = g;
                            bgra[i + 2] = r_col;
                            bgra[i + 3] = 255;
                        }
                    }
                    bx = bx_end;
                }
                by = by_end;
            }
            // Subtle 1px rose border
            for x in x1..x2 {
                for y in [y1, y2 - 1] {
                    let i = (y as usize) * stride + (x as usize) * 4;
                    bgra[i] = 94;
                    bgra[i + 1] = 63;
                    bgra[i + 2] = 244;
                    bgra[i + 3] = 255;
                }
            }
            for y in y1..y2 {
                for x in [x1, x2 - 1] {
                    let i = (y as usize) * stride + (x as usize) * 4;
                    bgra[i] = 94;
                    bgra[i + 1] = 63;
                    bgra[i + 2] = 244;
                    bgra[i + 3] = 255;
                }
            }
        }
    }
}

pub fn fill_solid_bgra(bgra: &mut [u8], b: u8, g: u8, r: u8) {
    for px in bgra.chunks_exact_mut(4) {
        px[0] = b;
        px[1] = g;
        px[2] = r;
        px[3] = 255;
    }
}
