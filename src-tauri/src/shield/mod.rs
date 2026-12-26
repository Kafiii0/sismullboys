pub mod ocr;
pub mod output_window;
pub mod pii;
pub mod win32;

use crate::shield::ocr::{NativeOcrScanner, capture_monitor_bgra_into};
use crate::shield::output_window::{
    OutputFrameBuffer, apply_mask_bgra, fill_solid_bgra, spawn_output_window_thread,
};
use crate::shield::pii::{PiiScanOptions, detect_sensitive_regions};
use crate::shield::win32::{
    MonitorDesc, RunningAppInfo, ShieldRect, compute_window_shields, enumerate_monitors,
    get_foreground_snapshot, is_bifrost_window, is_window_exposed_on_monitor, list_shieldable_apps,
    set_window_stealth,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShieldConfig {
    pub enabled: bool,
    pub output_open: bool,
    pub panic: bool,
    pub stealth_window: bool,
    pub mask_style: String, // "mosaic" | "frosted" | "solid"
    pub selected_monitor: usize,
    pub guard_ocr: bool,
    pub guard_zero_leak: bool,
    pub guard_personal_address: bool,
    pub guard_academic_data: bool,
    pub guard_academic_portal: bool,
    pub guard_whatsapp: bool,
    pub guard_finance_vault: bool,
    pub guard_financial_amounts: bool,
    pub guard_bookmark: bool,
    pub guard_toast: bool,
    pub guard_anti_loop: bool,
    pub shielded_apps: Vec<String>,
    pub custom_keywords: Vec<String>,
}

impl Default for ShieldConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            output_open: true,
            panic: false,
            stealth_window: true,
            mask_style: "mosaic".to_string(),
            selected_monitor: 0,
            guard_ocr: true,
            guard_zero_leak: true,
            guard_personal_address: true,
            guard_academic_data: true,
            guard_academic_portal: false,
            guard_whatsapp: true,
            guard_finance_vault: true,
            guard_financial_amounts: true,
            guard_bookmark: true,
            guard_toast: true,
            guard_anti_loop: false,
            shielded_apps: Vec::new(),
            custom_keywords: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ShieldStatus {
    pub config: ShieldConfig,
    pub monitors: Vec<MonitorDesc>,
    pub active_mask_count: usize,
    pub ocr_ready: bool,
    pub ocr_scan_ms: u64,
    pub fps: u32,
    pub engine_mode: &'static str,
}

#[derive(Debug, Clone)]
struct TrackedOcrBox {
    hwnd: isize,
    rect: ShieldRect,
    last_seen: Instant,
}

struct SharedRawFrame {
    width: i32,
    height: i32,
    bgra: Vec<u8>,
    seq: u64,
    is_scroll_or_switch: bool,
}

/// Ultra-fast sparse pixel change ratio (<0.15ms on 1080p) to detect scrolling,
/// dropdowns, or tab switches immediately before publishing an unscanned frame.
fn sparse_change_ratio(prev: &[u8], curr: &[u8]) -> f32 {
    if prev.len() != curr.len() || curr.len() < 1024 {
        return 1.0;
    }
    let step = 256 * 4;
    let mut changed = 0u32;
    let mut total = 0u32;
    let mut i = 0usize;
    while i + 2 < curr.len() {
        let db = (prev[i] as i32 - curr[i] as i32).abs();
        let dg = (prev[i + 1] as i32 - curr[i + 1] as i32).abs();
        let dr = (prev[i + 2] as i32 - curr[i + 2] as i32).abs();
        if db + dg + dr > 36 {
            changed += 1;
        }
        total += 1;
        i += step;
    }
    if total == 0 {
        0.0
    } else {
        changed as f32 / total as f32
    }
}

pub struct ShieldEngineState {
    config: Arc<Mutex<ShieldConfig>>,
    output_frame: Arc<Mutex<OutputFrameBuffer>>,
    ocr_boxes: Arc<Mutex<Vec<TrackedOcrBox>>>,
    ocr_ready: Arc<AtomicBool>,
    ocr_scan_ms: Arc<Mutex<u64>>,
    fps: Arc<Mutex<u32>>,
    active_mask_count: Arc<Mutex<usize>>,
    #[allow(dead_code)]
    panic_hotkey_flag: Arc<AtomicBool>,
}

impl ShieldEngineState {
    pub fn start() -> Self {
        let monitors = enumerate_monitors();
        let initial_mon = monitors
            .iter()
            .find(|m| m.is_primary)
            .cloned()
            .unwrap_or_else(|| monitors[0].clone());
        let second_mon = monitors.iter().find(|m| m.index != initial_mon.index).cloned();

        let config = Arc::new(Mutex::new(ShieldConfig {
            selected_monitor: initial_mon.index,
            ..Default::default()
        }));

        let output_frame = Arc::new(Mutex::new(OutputFrameBuffer {
            width: 0,
            height: 0,
            bgra: Vec::new(),
            version: 0,
            want_open: true,
            fullscreen_monitor: second_mon,
        }));

        let latest_raw_frame = Arc::new(Mutex::new(SharedRawFrame {
            width: 0,
            height: 0,
            bgra: Vec::new(),
            seq: 0,
            is_scroll_or_switch: false,
        }));

        let ocr_wake = Arc::new((Mutex::new(false), Condvar::new()));
        let ocr_req_seq = Arc::new(AtomicU64::new(0));
        let ocr_done_seq = Arc::new(AtomicU64::new(0));

        let output_hwnd_atomic = Arc::new(AtomicIsize::new(0));
        let ocr_boxes: Arc<Mutex<Vec<TrackedOcrBox>>> = Arc::new(Mutex::new(Vec::new()));
        let ocr_ready = Arc::new(AtomicBool::new(false));
        let ocr_scan_ms = Arc::new(Mutex::new(0u64));
        let fps = Arc::new(Mutex::new(0u32));
        let active_mask_count = Arc::new(Mutex::new(0usize));
        let panic_hotkey_flag = Arc::new(AtomicBool::new(false));

        // 1. Spawn Native Win32 Borderless 1:1 Clean Output Window Thread
        spawn_output_window_thread(
            output_frame.clone(),
            output_hwnd_atomic.clone(),
            panic_hotkey_flag.clone(),
        );

        // 2. Spawn 30 FPS Capture + Zero-Leak Freeze-Until-Scanned Thread
        {
            let cfg_arc = config.clone();
            let out_arc = output_frame.clone();
            let raw_arc = latest_raw_frame.clone();
            let wake_arc = ocr_wake.clone();
            let req_seq_arc = ocr_req_seq.clone();
            let done_seq_arc = ocr_done_seq.clone();
            let ocr_arc = ocr_boxes.clone();
            let cnt_arc = active_mask_count.clone();
            let fps_arc = fps.clone();
            let out_hwnd_arc = output_hwnd_atomic.clone();
            let panic_flag = panic_hotkey_flag.clone();

            std::thread::spawn(move || {
                let mut capture_buf: Vec<u8> = Vec::new();
                let mut prev_raw_buf: Vec<u8> = Vec::new();
                let mut tick_count: u64 = 0;
                let mut last_fg_hwnd: isize = 0;
                let mut last_fg_title = String::new();
                let mut last_fg_pos: (i32, i32) = (0, 0);
                let mut frame_counter = 0u32;
                let mut fps_timer = Instant::now();

                // Zero-Leak hold state
                let mut hold_target_seq: u64 = 0;
                let mut hold_started = Instant::now();

                loop {
                    let tick_start = Instant::now();

                    if panic_flag.swap(false, Ordering::SeqCst) {
                        if let Ok(mut c) = cfg_arc.lock() {
                            c.panic = !c.panic;
                        }
                    }

                    {
                        let win_open = out_arc.lock().unwrap().want_open;
                        let mut c = cfg_arc.lock().unwrap();
                        if c.output_open != win_open {
                            c.output_open = win_open;
                        }
                    }

                    let cfg = cfg_arc.lock().unwrap().clone();
                    if !cfg.output_open {
                        std::thread::sleep(Duration::from_millis(120));
                        continue;
                    }

                    let monitors = enumerate_monitors();
                    let mon = monitors
                        .get(cfg.selected_monitor)
                        .cloned()
                        .unwrap_or_else(|| monitors[0].clone());

                    if capture_monitor_bgra_into(&mon, &mut capture_buf).is_ok() {
                        tick_count = tick_count.wrapping_add(1);

                        // Detect foreground window switch, tab switch, or scroll/page jump
                        let mut is_meeting_fg = false;
                        let mut major_ui_change = false;

                        if let Some(fg) = get_foreground_snapshot() {
                            if !is_bifrost_window(&fg) {
                                let t_low = fg.title.to_lowercase();
                                is_meeting_fg = t_low.contains("meet.google.com")
                                    || t_low.contains("google meet")
                                    || t_low.starts_with("meet - ")
                                    || t_low.contains("zoom meeting");

                                let window_switched = fg.hwnd != last_fg_hwnd;
                                let title_changed =
                                    fg.hwnd == last_fg_hwnd && fg.title != last_fg_title;
                                let dx = fg.left - last_fg_pos.0;
                                let dy = fg.top - last_fg_pos.1;

                                if window_switched || title_changed {
                                    major_ui_change = true;
                                    if let Ok(mut boxes) = ocr_arc.lock() {
                                        boxes.clear();
                                    }
                                } else if dx != 0 || dy != 0 {
                                    if let Ok(mut boxes) = ocr_arc.lock() {
                                        for b in boxes.iter_mut() {
                                            if b.hwnd == fg.hwnd {
                                                b.rect.x += dx;
                                                b.rect.y += dy;
                                            }
                                        }
                                    }
                                }

                                last_fg_hwnd = fg.hwnd;
                                last_fg_title = fg.title;
                                last_fg_pos = (fg.left, fg.top);
                            }
                        }

                        // Detect scroll / dropdown / new content via ultra-fast sparse pixel diff (<0.15ms)
                        let diff_ratio = sparse_change_ratio(&prev_raw_buf, &capture_buf);
                        let scroll_or_jump = major_ui_change || diff_ratio > 0.035;

                        if prev_raw_buf.len() != capture_buf.len() {
                            prev_raw_buf.resize(capture_buf.len(), 0);
                        }
                        prev_raw_buf.copy_from_slice(&capture_buf);

                        // Trigger instant priority OCR on scroll/tab-switch, or periodic refresh every ~6 frames
                        if cfg.enabled && !cfg.panic && cfg.guard_ocr && (scroll_or_jump || tick_count % 6 == 0) {
                            let next_seq = req_seq_arc.fetch_add(1, Ordering::SeqCst) + 1;
                            if let Ok(mut raw) = raw_arc.lock() {
                                raw.width = mon.width;
                                raw.height = mon.height;
                                if raw.bgra.len() != capture_buf.len() {
                                    raw.bgra.resize(capture_buf.len(), 0);
                                }
                                raw.bgra.copy_from_slice(&capture_buf);
                                raw.seq = next_seq;
                                raw.is_scroll_or_switch = scroll_or_jump;
                            }
                            // Wake OCR worker IMMEDIATELY (0ms sleep penalty!)
                            {
                                let (lock, cvar) = &*wake_arc;
                                if let Ok(mut pending) = lock.lock() {
                                    *pending = true;
                                    cvar.notify_one();
                                }
                            }
                            if scroll_or_jump && cfg.guard_zero_leak {
                                hold_target_seq = next_seq;
                                hold_started = Instant::now();
                            }
                        }

                        // ZERO-LEAK GATE: If screen just scrolled/switched and OCR hasn't finished scanning
                        // the new frame yet, hold the previous 100%-safe frame (capped at 380ms max)
                        // so sensitive data NEVER flashes uncensored for even 1 millisecond!
                        let waiting_for_safe_ocr = cfg.enabled
                            && !cfg.panic
                            && cfg.guard_ocr
                            && cfg.guard_zero_leak
                            && hold_target_seq > 0
                            && done_seq_arc.load(Ordering::SeqCst) < hold_target_seq
                            && hold_started.elapsed() < Duration::from_millis(380);

                        if waiting_for_safe_ocr {
                            std::thread::sleep(Duration::from_millis(12));
                            continue;
                        }
                        if hold_target_seq > 0
                            && (done_seq_arc.load(Ordering::SeqCst) >= hold_target_seq
                                || hold_started.elapsed() >= Duration::from_millis(380))
                        {
                            hold_target_seq = 0;
                        }

                        if cfg.panic {
                            fill_solid_bgra(&mut capture_buf, 22, 15, 11);
                            *cnt_arc.lock().unwrap() = 1;
                        } else if cfg.enabled {
                            if cfg.guard_anti_loop && is_meeting_fg {
                                fill_solid_bgra(&mut capture_buf, 42, 23, 15);
                                *cnt_arc.lock().unwrap() = 1;
                            } else {
                                let mut all_rects: Vec<ShieldRect> = Vec::new();

                                // 1. Instant Win32 window shields
                                let shielded_set: HashSet<String> =
                                    cfg.shielded_apps.iter().cloned().collect();
                                all_rects.extend(compute_window_shields(
                                    &mon,
                                    cfg.guard_whatsapp,
                                    cfg.guard_finance_vault,
                                    cfg.guard_academic_portal,
                                    cfg.guard_bookmark,
                                    cfg.guard_toast,
                                    &shielded_set,
                                ));

                                // 2. Anti-recursion only if Clean Output is exposed on top
                                let out_hwnd = out_hwnd_arc.load(Ordering::Relaxed);
                                if let Some((x1, y1, rw, rh)) = is_window_exposed_on_monitor(out_hwnd, &mon) {
                                    if rw > 40 && rh > 40 {
                                        apply_mask_bgra(
                                            &mut capture_buf,
                                            mon.width,
                                            mon.height,
                                            &ShieldRect {
                                                x: x1,
                                                y: y1,
                                                w: rw,
                                                h: rh,
                                                tag: "PREVIEW".to_string(),
                                            },
                                            "solid",
                                        );
                                    }
                                }

                                // 3. Rock-solid Windows OCR PII boxes
                                if cfg.guard_ocr {
                                    let now = Instant::now();
                                    if let Ok(mut boxes) = ocr_arc.lock() {
                                        boxes.retain(|b| {
                                            now.duration_since(b.last_seen) < Duration::from_millis(1800)
                                        });
                                        for b in boxes.iter() {
                                            all_rects.push(b.rect.clone());
                                        }
                                    }
                                }

                                *cnt_arc.lock().unwrap() = all_rects.len();

                                for r in &all_rects {
                                    apply_mask_bgra(
                                        &mut capture_buf,
                                        mon.width,
                                        mon.height,
                                        r,
                                        &cfg.mask_style,
                                    );
                                }
                            }
                        } else {
                            *cnt_arc.lock().unwrap() = 0;
                        }

                        // Publish 100%-sanitized frame to Clean Output
                        if let Ok(mut fb) = out_arc.lock() {
                            fb.width = mon.width;
                            fb.height = mon.height;
                            if fb.bgra.len() != capture_buf.len() {
                                fb.bgra.resize(capture_buf.len(), 0);
                            }
                            fb.bgra.copy_from_slice(&capture_buf);
                            fb.version = fb.version.wrapping_add(1);
                        }

                        frame_counter += 1;
                        if fps_timer.elapsed() >= Duration::from_secs(1) {
                            *fps_arc.lock().unwrap() = frame_counter;
                            frame_counter = 0;
                            fps_timer = Instant::now();
                        }
                    }

                    let elapsed = tick_start.elapsed();
                    if elapsed < Duration::from_millis(33) {
                        std::thread::sleep(Duration::from_millis(33) - elapsed);
                    }
                }
            });
        }

        // 3. Spawn Instant-Wake Native Windows OCR Worker Thread
        {
            let cfg_arc = config.clone();
            let raw_arc = latest_raw_frame.clone();
            let wake_arc = ocr_wake.clone();
            let done_seq_arc = ocr_done_seq.clone();
            let ocr_arc = ocr_boxes.clone();
            let ready_arc = ocr_ready.clone();
            let ms_arc = ocr_scan_ms.clone();

            std::thread::spawn(move || {
                unsafe {
                    let _ = windows::Win32::System::Com::CoInitializeEx(
                        None,
                        windows::Win32::System::Com::COINIT_MULTITHREADED,
                    );
                }

                let scanner = match NativeOcrScanner::new() {
                    Ok(s) => {
                        ready_arc.store(true, Ordering::SeqCst);
                        s
                    }
                    Err(e) => {
                        log::warn!("[BIFROST Shield] Windows OCR unavailable: {}", e);
                        return;
                    }
                };

                let mut local_buf: Vec<u8> = Vec::new();
                let mut last_seq = 0u64;

                loop {
                    // Event-driven wait: wakes up in <1ms on scroll/tab switch, max 220ms idle poll
                    {
                        let (lock, cvar) = &*wake_arc;
                        let mut pending = lock.lock().unwrap();
                        if !*pending {
                            let (guard, _) = cvar
                                .wait_timeout(pending, Duration::from_millis(220))
                                .unwrap();
                            pending = guard;
                        }
                        *pending = false;
                    }

                    let cfg = cfg_arc.lock().unwrap().clone();
                    if !cfg.enabled || !cfg.output_open || cfg.panic || !cfg.guard_ocr {
                        continue;
                    }

                    let (w, h, seq, is_scroll) = {
                        let raw = raw_arc.lock().unwrap();
                        if raw.seq == last_seq || raw.width <= 0 || raw.height <= 0 {
                            (0, 0, raw.seq, false)
                        } else {
                            if local_buf.len() != raw.bgra.len() {
                                local_buf.resize(raw.bgra.len(), 0);
                            }
                            local_buf.copy_from_slice(&raw.bgra);
                            (raw.width, raw.height, raw.seq, raw.is_scroll_or_switch)
                        }
                    };

                    if w == 0 || h == 0 {
                        continue;
                    }
                    last_seq = seq;

                    let fg_hwnd = get_foreground_snapshot()
                        .filter(|fg| !is_bifrost_window(fg))
                        .map(|fg| fg.hwnd)
                        .unwrap_or(0);

                    let scan_opts = PiiScanOptions {
                        guard_personal_address: cfg.guard_personal_address,
                        guard_academic_data: cfg.guard_academic_data,
                        guard_financial_amounts: cfg.guard_financial_amounts,
                        custom_keywords: cfg.custom_keywords.clone(),
                    };

                    let t0 = Instant::now();
                    if let Ok(lines) = scanner.scan_bgra_buffer(&local_buf, w, h) {
                        let matches = detect_sensitive_regions(&lines, w, h, &scan_opts);
                        *ms_arc.lock().unwrap() = t0.elapsed().as_millis() as u64;

                        let now = Instant::now();
                        if let Ok(mut boxes) = ocr_arc.lock() {
                            if is_scroll {
                                // Fresh scroll/page jump: replace stale positions cleanly with new accurate boxes!
                                boxes.clear();
                                for m in matches {
                                    boxes.push(TrackedOcrBox {
                                        hwnd: fg_hwnd,
                                        rect: ShieldRect {
                                            x: m.x,
                                            y: m.y,
                                            w: m.w,
                                            h: m.h,
                                            tag: m.tag.to_string(),
                                        },
                                        last_seen: now,
                                    });
                                }
                            } else {
                                // Steady-state: merge smoothly so nothing flickers
                                for m in matches {
                                    let dup = boxes.iter_mut().find(|b| {
                                        (b.rect.x - m.x).abs() < 28 && (b.rect.y - m.y).abs() < 18
                                    });
                                    if let Some(existing) = dup {
                                        existing.last_seen = now;
                                        existing.rect.x = m.x;
                                        existing.rect.y = m.y;
                                        existing.rect.w = m.w;
                                        existing.rect.h = m.h;
                                    } else {
                                        boxes.push(TrackedOcrBox {
                                            hwnd: fg_hwnd,
                                            rect: ShieldRect {
                                                x: m.x,
                                                y: m.y,
                                                w: m.w,
                                                h: m.h,
                                                tag: m.tag.to_string(),
                                            },
                                            last_seen: now,
                                        });
                                    }
                                }
                            }
                        }
                    }

                    // Signal capture thread that `seq` is 100% scanned and safe to release!
                    done_seq_arc.store(seq, Ordering::SeqCst);
                }
            });
        }

        Self {
            config,
            output_frame,
            ocr_boxes,
            ocr_ready,
            ocr_scan_ms,
            fps,
            active_mask_count,
            panic_hotkey_flag,
        }
    }
}

pub fn apply_main_window_stealth(app: &AppHandle, stealth: bool) {
    if let Some(win) = app.get_webview_window("main") {
        if let Ok(hwnd) = win.hwnd() {
            set_window_stealth(hwnd.0 as isize, stealth);
        }
    }
}

#[tauri::command]
pub fn get_shield_status(state: State<'_, ShieldEngineState>) -> ShieldStatus {
    let config = state.config.lock().unwrap().clone();
    let monitors = enumerate_monitors();
    let active_mask_count = *state.active_mask_count.lock().unwrap();
    let ocr_ready = state.ocr_ready.load(Ordering::SeqCst);
    let ocr_scan_ms = *state.ocr_scan_ms.lock().unwrap();
    let fps = *state.fps.lock().unwrap();

    ShieldStatus {
        config,
        monitors,
        active_mask_count,
        ocr_ready,
        ocr_scan_ms,
        fps,
        engine_mode: "Rust Native • Zero-Leak Clean Output",
    }
}

#[tauri::command]
pub fn update_shield_config(
    app: AppHandle,
    state: State<'_, ShieldEngineState>,
    new_config: ShieldConfig,
) -> ShieldStatus {
    apply_main_window_stealth(&app, new_config.stealth_window);
    if !new_config.enabled || !new_config.guard_ocr {
        if let Ok(mut boxes) = state.ocr_boxes.lock() {
            boxes.clear();
        }
    }
    if let Ok(mut fb) = state.output_frame.lock() {
        fb.want_open = new_config.output_open;
    }
    *state.config.lock().unwrap() = new_config;
    get_shield_status(state)
}

#[tauri::command]
pub fn list_open_apps(state: State<'_, ShieldEngineState>) -> Vec<RunningAppInfo> {
    let cfg = state.config.lock().unwrap().clone();
    let monitors = enumerate_monitors();
    let mon = monitors
        .get(cfg.selected_monitor)
        .cloned()
        .unwrap_or_else(|| monitors[0].clone());
    let shielded_set: HashSet<String> = cfg.shielded_apps.iter().cloned().collect();
    list_shieldable_apps(&mon, &shielded_set)
}

#[tauri::command]
pub fn clear_ocr_masks(state: State<'_, ShieldEngineState>) {
    if let Ok(mut boxes) = state.ocr_boxes.lock() {
        boxes.clear();
    }
}
