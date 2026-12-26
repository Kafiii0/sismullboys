use crate::shield::pii::{OcrLineBox, OcrWordBox};
use crate::shield::win32::MonitorDesc;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
};

pub struct NativeOcrScanner {
    engine: OcrEngine,
}

impl NativeOcrScanner {
    pub fn new() -> Result<Self, String> {
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()
            .map_err(|e| format!("Windows OCR init failed: {e}"))?;
        Ok(Self { engine })
    }

    /// Runs Windows 10/11 built-in OCR directly on a full-resolution BGRA8 buffer.
    /// Automatically applies fast dark-mode inversion + contrast boost so tiny grey text
    /// on dark UIs (Google Dark Mode, VS Code, Discord) becomes crisp black-on-white for OCR!
    pub fn scan_bgra_buffer(
        &self,
        bgra: &[u8],
        width: i32,
        height: i32,
    ) -> Result<Vec<OcrLineBox>, String> {
        if width <= 0 || height <= 0 || bgra.len() < (width as usize * height as usize * 4) {
            return Ok(Vec::new());
        }

        // Fast sample-based dark-mode check (every 64th pixel -> <0.1ms)
        let mut lum_sum: u64 = 0;
        let mut samples: u64 = 0;
        let step = 64 * 4;
        let mut idx = 0usize;
        while idx + 3 < bgra.len() {
            let b = bgra[idx] as u64;
            let g = bgra[idx + 1] as u64;
            let r = bgra[idx + 2] as u64;
            lum_sum += (r * 3 + g * 6 + b) / 10;
            samples += 1;
            idx += step;
        }
        let is_dark_ui = samples > 0 && (lum_sum / samples) < 115;

        // If dark mode, invert & boost contrast into a temporary buffer so Windows OCR reads tiny grey text crisply
        let ocr_bytes: std::borrow::Cow<'_, [u8]> = if is_dark_ui {
            let mut enhanced = vec![255u8; bgra.len()];
            for (src, dst) in bgra.chunks_exact(4).zip(enhanced.chunks_exact_mut(4)) {
                // Compute grayscale luminance, invert (dark bg -> white, light grey text -> dark)
                let lum = ((src[2] as u32 * 77 + src[1] as u32 * 150 + src[0] as u32 * 29) >> 8) as i32;
                let inv = 255 - lum;
                // Mild S-curve contrast stretch around dark text to sharpen 10-12px fonts
                let boosted = if inv > 210 {
                    255u8
                } else {
                    ((inv * 230) / 210).clamp(0, 255) as u8
                };
                dst[0] = boosted;
                dst[1] = boosted;
                dst[2] = boosted;
                dst[3] = 255;
            }
            std::borrow::Cow::Owned(enhanced)
        } else {
            std::borrow::Cow::Borrowed(bgra)
        };

        let ibuf = CryptographicBuffer::CreateFromByteArray(&ocr_bytes)
            .map_err(|e| format!("CreateFromByteArray failed: {e}"))?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &ibuf,
            BitmapPixelFormat::Bgra8,
            width,
            height,
        )
        .map_err(|e| format!("SoftwareBitmap failed: {e}"))?;

        let async_op = self
            .engine
            .RecognizeAsync(&bitmap)
            .map_err(|e| format!("RecognizeAsync start failed: {e}"))?;
        let result = async_op
            .get()
            .map_err(|e| format!("RecognizeAsync get failed: {e}"))?;

        let lines = result.Lines().map_err(|e| format!("Lines failed: {e}"))?;
        let line_count = lines.Size().unwrap_or(0);
        let mut out = Vec::with_capacity(line_count as usize);

        for i in 0..line_count {
            let Ok(line) = lines.GetAt(i) else { continue };
            let line_text = line.Text().map(|s| s.to_string()).unwrap_or_default();
            let Ok(words) = line.Words() else { continue };
            let word_count = words.Size().unwrap_or(0);
            let mut word_boxes = Vec::with_capacity(word_count as usize);

            for j in 0..word_count {
                let Ok(w) = words.GetAt(j) else { continue };
                let text = w.Text().map(|s| s.to_string()).unwrap_or_default();
                let Ok(rect) = w.BoundingRect() else { continue };
                word_boxes.push(OcrWordBox {
                    text,
                    x: rect.X.round() as i32,
                    y: rect.Y.round() as i32,
                    w: rect.Width.round() as i32,
                    h: rect.Height.round() as i32,
                });
            }

            if !word_boxes.is_empty() {
                out.push(OcrLineBox {
                    text: line_text,
                    words: word_boxes,
                });
            }
        }

        Ok(out)
    }
}

/// Captures the target monitor at full native resolution into a reusable BGRA8 buffer.
pub fn capture_monitor_bgra_into(mon: &MonitorDesc, out_buf: &mut Vec<u8>) -> Result<(), String> {
    let w = mon.width;
    let h = mon.height;
    if w <= 0 || h <= 0 {
        return Err("Invalid monitor dimensions".to_string());
    }
    let needed = (w as usize) * (h as usize) * 4;
    if out_buf.len() != needed {
        out_buf.resize(needed, 0);
    }

    unsafe {
        let screen_dc = GetDC(HWND::default());
        if screen_dc.is_invalid() {
            return Err("GetDC failed".to_string());
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_invalid() {
            ReleaseDC(HWND::default(), screen_dc);
            return Err("CreateCompatibleDC failed".to_string());
        }
        let hbm = CreateCompatibleBitmap(screen_dc, w, h);
        if hbm.is_invalid() {
            let _ = DeleteDC(mem_dc);
            ReleaseDC(HWND::default(), screen_dc);
            return Err("CreateCompatibleBitmap failed".to_string());
        }

        let old = SelectObject(mem_dc, hbm);
        let blt_ok = BitBlt(mem_dc, 0, 0, w, h, screen_dc, mon.left, mon.top, SRCCOPY).is_ok();

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let lines_copied = if blt_ok {
            GetDIBits(
                mem_dc,
                hbm,
                0,
                h as u32,
                Some(out_buf.as_mut_ptr() as *mut std::ffi::c_void),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };

        SelectObject(mem_dc, old);
        let _ = DeleteObject(hbm);
        let _ = DeleteDC(mem_dc);
        ReleaseDC(HWND::default(), screen_dc);

        if !blt_ok || lines_copied == 0 {
            return Err("BitBlt/GetDIBits failed".to_string());
        }

        for px in out_buf.chunks_exact_mut(4) {
            px[3] = 255;
        }
        Ok(())
    }
}
