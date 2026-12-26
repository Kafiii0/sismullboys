use serde::Serialize;
use std::collections::HashSet;
use windows::Win32::Foundation::{BOOL, CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    GW_HWNDNEXT, GetForegroundWindow, GetTopWindow, GetWindow, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
};
use windows::core::PWSTR;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MonitorDesc {
    pub index: usize,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub is_primary: bool,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunningAppInfo {
    pub hwnd: isize,
    pub process_name: String,
    pub title: String,
    pub is_shielded: bool,
}

#[derive(Debug, Clone)]
pub struct WindowSnapshot {
    pub hwnd: isize,
    pub process_name: String,
    pub title: String,
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub dpi: u32,
}

#[derive(Debug, Clone)]
pub struct ShieldRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    #[allow(dead_code)]
    pub tag: String,
}

const BROWSER_EXES: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "brave.exe",
    "firefox.exe",
    "opera.exe",
    "vivaldi.exe",
    "arc.exe",
    "chromium.exe",
];

const CHAT_EXES: &[&str] = &[
    "whatsapp.exe",
    "whatsapp.root.exe",
    "telegram.exe",
    "discord.exe",
    "slack.exe",
    "line.exe",
];

const VAULT_FINANCE_EXES: &[&str] = &[
    "bitwarden.exe",
    "1password.exe",
    "keepass.exe",
    "keepassxc.exe",
    "dashlane.exe",
];

const VAULT_FINANCE_TITLE_HINTS: &[&str] = &[
    "klikbca",
    "livin",
    "brimo",
    "ibank.bni",
    "internet banking",
    "bitwarden",
    "1password",
    "lastpass",
    "inbox -",
    "- gmail",
    "mail - outlook",
    "stripe dashboard",
];

const ACADEMIC_PORTAL_HINTS: &[&str] = &[
    "igracias",
    "siakad",
    "kunci jawaban",
    "answer key",
    "soal uas",
    "soal uts",
    "rekap nilai",
    "daftar nilai",
    "rubrik penilaian",
    "input nilai",
];

const SHELL_PSEUDO_EXES: &[&str] = &[
    "textinputhost.exe",
    "shellexperiencehost.exe",
    "searchhost.exe",
    "searchapp.exe",
    "startmenuexperiencehost.exe",
    "lockapp.exe",
];

const SHELL_PSEUDO_TITLES: &[&str] = &[
    "program manager",
    "windows input experience",
    "microsoft text input application",
    "windows shell experience host",
    "search",
    "start",
];

pub fn set_window_stealth(hwnd_raw: isize, stealth: bool) -> bool {
    unsafe {
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        let affinity = if stealth {
            WDA_EXCLUDEFROMCAPTURE
        } else {
            WDA_NONE
        };
        SetWindowDisplayAffinity(hwnd, affinity).is_ok()
    }
}

pub fn enumerate_monitors() -> Vec<MonitorDesc> {
    unsafe extern "system" fn enum_cb(
        hmon: HMONITOR,
        _hdc: HDC,
        _lprect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let list = unsafe { &mut *(lparam.0 as *mut Vec<MonitorDesc>) };
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(hmon, &mut info) }.as_bool() {
            let r = info.rcMonitor;
            let idx = list.len();
            let is_primary = (info.dwFlags & 1) != 0;
            let w = r.right - r.left;
            let h = r.bottom - r.top;
            let suffix = if is_primary { " • Utama" } else { "" };
            list.push(MonitorDesc {
                index: idx,
                left: r.left,
                top: r.top,
                width: w,
                height: h,
                is_primary,
                label: format!("Layar {} ({}×{}{})", idx + 1, w, h, suffix),
            });
        }
        BOOL(1)
    }

    let mut monitors: Vec<MonitorDesc> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(enum_cb),
            LPARAM(&mut monitors as *mut Vec<MonitorDesc> as isize),
        );
    }
    if monitors.is_empty() {
        monitors.push(MonitorDesc {
            index: 0,
            left: 0,
            top: 0,
            width: 1920,
            height: 1080,
            is_primary: true,
            label: "Layar 1 (1920×1080 • Utama)".to_string(),
        });
    }
    monitors
}

fn get_process_name_by_pid(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok || len == 0 {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        full.rsplit(['\\', '/'])
            .next()
            .unwrap_or("")
            .to_lowercase()
    }
}

fn get_window_snapshot(hwnd: HWND) -> Option<WindowSnapshot> {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return None;
        }
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return None;
        }
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        if w <= 24 || h <= 24 {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let process_name = get_process_name_by_pid(pid);

        let text_len = GetWindowTextLengthW(hwnd);
        let title = if text_len > 0 {
            let mut buf = vec![0u16; (text_len + 1) as usize];
            let copied = GetWindowTextW(hwnd, &mut buf);
            String::from_utf16_lossy(&buf[..copied as usize])
                .trim()
                .to_string()
        } else {
            String::new()
        };

        let dpi = {
            let d = GetDpiForWindow(hwnd);
            if d == 0 { 96 } else { d }
        };

        Some(WindowSnapshot {
            hwnd: hwnd.0 as isize,
            process_name,
            title,
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
            dpi,
        })
    }
}

pub fn is_bifrost_window(w: &WindowSnapshot) -> bool {
    let t = w.title.to_lowercase();
    let p = w.process_name.as_str();
    t.contains("bifrost")
        || p.contains("bifrost")
        || p == "app.exe"
        || p == "hdmi_engine.exe"
        || p == "witness_engine.exe"
}

pub fn is_shell_pseudo(w: &WindowSnapshot) -> bool {
    let t = w.title.to_lowercase();
    let p = w.process_name.as_str();
    SHELL_PSEUDO_EXES.contains(&p)
        || SHELL_PSEUDO_TITLES.contains(&t.as_str())
        || (p == "explorer.exe" && (t.is_empty() || t == "program manager"))
}

pub fn is_browser(w: &WindowSnapshot) -> bool {
    BROWSER_EXES.contains(&w.process_name.as_str())
}

pub fn get_foreground_snapshot() -> Option<WindowSnapshot> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return None;
        }
        get_window_snapshot(fg)
    }
}

pub fn list_visible_windows_z_order(mon: &MonitorDesc) -> Vec<WindowSnapshot> {
    let mut out = Vec::new();
    let mut seen: HashSet<isize> = HashSet::new();
    let mon_right = mon.left + mon.width;
    let mon_bottom = mon.top + mon.height;

    unsafe {
        let Ok(mut hwnd) = GetTopWindow(HWND::default()) else {
            return out;
        };
        let mut steps = 0;
        while !hwnd.0.is_null() && steps < 300 {
            steps += 1;
            let key = hwnd.0 as isize;
            if !seen.insert(key) {
                break;
            }
            if let Some(snap) = get_window_snapshot(hwnd) {
                if snap.right > mon.left
                    && snap.bottom > mon.top
                    && snap.left < mon_right
                    && snap.top < mon_bottom
                {
                    out.push(snap);
                }
            }
            match GetWindow(hwnd, GW_HWNDNEXT) {
                Ok(next) => hwnd = next,
                Err(_) => break,
            }
        }
    }
    out
}

pub fn list_shieldable_apps(mon: &MonitorDesc, shielded_exes: &HashSet<String>) -> Vec<RunningAppInfo> {
    let windows = list_visible_windows_z_order(mon);
    let mut seen_exe = HashSet::new();
    let mut apps = Vec::new();
    for w in windows {
        if is_bifrost_window(&w) || is_shell_pseudo(&w) || w.title.is_empty() || w.process_name.is_empty() {
            continue;
        }
        if (w.right - w.left) < 120 || (w.bottom - w.top) < 80 {
            continue;
        }
        if seen_exe.insert(w.process_name.clone()) {
            let is_shielded = shielded_exes.contains(&w.process_name);
            apps.push(RunningAppInfo {
                hwnd: w.hwnd,
                process_name: w.process_name,
                title: w.title,
                is_shielded,
            });
        }
    }
    apps
}

fn clip_to_monitor(left: i32, top: i32, right: i32, bottom: i32, mon: &MonitorDesc) -> Option<(i32, i32, i32, i32)> {
    let x1 = left.max(mon.left) - mon.left;
    let y1 = top.max(mon.top) - mon.top;
    let x2 = right.min(mon.left + mon.width) - mon.left;
    let y2 = bottom.min(mon.top + mon.height) - mon.top;
    let w = x2 - x1;
    let h = y2 - y1;
    if w > 8 && h > 8 {
        Some((x1, y1, w, h))
    } else {
        None
    }
}

fn is_rect_occluded(
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    occluders: &[(i32, i32, i32, i32)],
) -> bool {
    occluders.iter().any(|&(ol, ot, or, ob)| {
        ol <= left + 24 && or >= right - 24 && ot <= top + 8 && ob >= bottom - 8
    })
}

pub fn is_window_exposed_on_monitor(target_hwnd: isize, mon: &MonitorDesc) -> Option<(i32, i32, i32, i32)> {
    if target_hwnd == 0 {
        return None;
    }
    let windows = list_visible_windows_z_order(mon);
    let mut above: Vec<(i32, i32, i32, i32)> = Vec::new();
    for w in &windows {
        if w.hwnd == target_hwnd {
            // If any window above target_hwnd covers it (e.g. user switched to Chrome/Meet/VS Code),
            // target_hwnd is NOT exposed -> do NOT mask it!
            if is_rect_occluded(w.left, w.top, w.right, w.bottom, &above) {
                return None;
            }
            // Also skip if any single window above overlaps > 35% of target_hwnd's area
            let target_area = ((w.right - w.left).max(1) as i64) * ((w.bottom - w.top).max(1) as i64);
            for &(al, at, ar, ab) in &above {
                let ix = (w.right.min(ar) - w.left.max(al)).max(0) as i64;
                let iy = (w.bottom.min(ab) - w.top.max(at)).max(0) as i64;
                if ix * iy * 100 > target_area * 35 {
                    return None;
                }
            }
            return clip_to_monitor(w.left, w.top, w.right, w.bottom, mon);
        }
        if !is_shell_pseudo(w) && (w.right - w.left) > 100 && (w.bottom - w.top) > 80 {
            above.push((w.left, w.top, w.right, w.bottom));
        }
    }
    None
}

/// Computes all instant Win32-level privacy masks (WhatsApp/Chat, Banking/Vault/Mail, Academic Portals, Bookmarks, Toast, Custom Shielded Apps).
pub fn compute_window_shields(
    mon: &MonitorDesc,
    enable_whatsapp: bool,
    enable_finance_vault: bool,
    enable_academic_portal: bool,
    enable_bookmark: bool,
    enable_toast: bool,
    shielded_exes: &HashSet<String>,
) -> Vec<ShieldRect> {
    let windows = list_visible_windows_z_order(mon);
    let mut shields: Vec<ShieldRect> = Vec::new();
    let mut occluders: Vec<(i32, i32, i32, i32)> = Vec::new();

    for w in &windows {
        if is_bifrost_window(w) {
            continue;
        }
        let t_lower = w.title.to_lowercase();
        let p = w.process_name.as_str();
        let win_w = w.right - w.left;
        let win_h = w.bottom - w.top;

        // 1. Windows Toast / Pop-up Notifications (bottom-right area)
        if enable_toast {
            let is_toast_zone = w.left >= mon.left + (mon.width as f32 * 0.58) as i32
                && w.top >= mon.top + (mon.height as f32 * 0.50) as i32
                && (180..=560).contains(&win_w)
                && (48..=340).contains(&win_h);
            let is_taskbar = p == "explorer.exe" && win_h <= 64 && w.bottom >= mon.top + mon.height - 6;
            if is_toast_zone && !is_taskbar && (p == "shellexperiencehost.exe" || p == "applicationframehost.exe" || t_lower.contains("notification") || t_lower.contains("whatsapp")) {
                if let Some((x, y, rw, rh)) = clip_to_monitor(w.left, w.top, w.right, w.bottom, mon) {
                    shields.push(ShieldRect {
                        x,
                        y,
                        w: rw,
                        h: rh,
                        tag: "NOTIFIKASI".to_string(),
                    });
                }
                continue;
            }
        }

        if is_shell_pseudo(w) {
            continue;
        }

        let is_occluded = is_rect_occluded(w.left, w.top, w.right, w.bottom, &occluders);

        // 2. Custom User-Shielded Apps (Invisiwind-style 1-click app shielding)
        if shielded_exes.contains(p) && !is_occluded {
            if let Some((x, y, rw, rh)) = clip_to_monitor(w.left, w.top, w.right, w.bottom, mon) {
                shields.push(ShieldRect {
                    x,
                    y,
                    w: rw,
                    h: rh,
                    tag: format!("APP: {}", p.trim_end_matches(".exe").to_uppercase()),
                });
            }
            occluders.push((w.left, w.top, w.right, w.bottom));
            continue;
        }

        // 3. Private Chat Apps (WhatsApp Desktop, WhatsApp Web tab, Telegram, Discord, Slack)
        if enable_whatsapp && !is_occluded {
            let is_native_chat = CHAT_EXES.contains(&p);
            let is_web_chat = is_browser(w)
                && (t_lower.contains("whatsapp")
                    || t_lower.contains("telegram web")
                    || t_lower.contains("discord |"));

            if is_native_chat || is_web_chat {
                let scale = w.dpi as f32 / 96.0;
                let top_pad = if is_web_chat { (112.0 * scale) as i32 } else { (34.0 * scale) as i32 };
                if let Some((x, y, rw, rh)) =
                    clip_to_monitor(w.left, w.top + top_pad, w.right, w.bottom, mon)
                {
                    shields.push(ShieldRect {
                        x,
                        y,
                        w: rw,
                        h: rh,
                        tag: "OBROLAN PRIVAT".to_string(),
                    });
                }
            }
        }

        // 3b. Banking, Password Manager & Webmail Tabs Auto-Shield
        if enable_finance_vault && !is_occluded {
            let is_vault_app = VAULT_FINANCE_EXES.contains(&p);
            let is_sensitive_tab = is_browser(w)
                && VAULT_FINANCE_TITLE_HINTS
                    .iter()
                    .any(|hint| t_lower.contains(hint));
            if is_vault_app || is_sensitive_tab {
                let scale = w.dpi as f32 / 96.0;
                let top_pad = if is_sensitive_tab { (112.0 * scale) as i32 } else { (34.0 * scale) as i32 };
                if let Some((x, y, rw, rh)) =
                    clip_to_monitor(w.left, w.top + top_pad, w.right, w.bottom, mon)
                {
                    shields.push(ShieldRect {
                        x,
                        y,
                        w: rw,
                        h: rh,
                        tag: "BANK / VAULT / MAIL".to_string(),
                    });
                }
            }
        }

        // 3c. Academic Portal, Exam Answer Keys & Gradebook Auto-Shield (Lecturer Mode)
        if enable_academic_portal && !is_occluded {
            let is_academic_sensitive = ACADEMIC_PORTAL_HINTS
                .iter()
                .any(|hint| t_lower.contains(hint));
            if is_academic_sensitive {
                let scale = w.dpi as f32 / 96.0;
                let top_pad = if is_browser(w) { (112.0 * scale) as i32 } else { (34.0 * scale) as i32 };
                if let Some((x, y, rw, rh)) =
                    clip_to_monitor(w.left, w.top + top_pad, w.right, w.bottom, mon)
                {
                    shields.push(ShieldRect {
                        x,
                        y,
                        w: rw,
                        h: rh,
                        tag: "PORTAL AKADEMIK / SOAL".to_string(),
                    });
                }
            }
        }

        // 4. DPI-Aware Browser Bookmark Bar Shield
        if enable_bookmark && is_browser(w) && win_w > 300 && win_h > 200 {
            let scale = w.dpi as f32 / 96.0;
            // Chrome/Edge/Brave toolbar: ~74-78 DIPs from window top, bookmark strip height ~34-38 DIPs
            let bm_top = w.top + (76.0 * scale) as i32;
            let bm_bottom = bm_top + (38.0 * scale) as i32;
            if !is_rect_occluded(w.left, bm_top, w.right, bm_bottom, &occluders) {
                if let Some((x, y, rw, rh)) =
                    clip_to_monitor(w.left + 4, bm_top, w.right - 4, bm_bottom, mon)
                {
                    shields.push(ShieldRect {
                        x,
                        y,
                        w: rw,
                        h: rh,
                        tag: "BOOKMARK".to_string(),
                    });
                }
            }
        }

        if win_w > 120 && win_h > 80 {
            occluders.push((w.left, w.top, w.right, w.bottom));
        }
    }

    shields
}
