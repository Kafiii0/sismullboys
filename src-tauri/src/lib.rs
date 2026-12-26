#[cfg(windows)]
mod shield;

use std::net::TcpStream;
use std::path::PathBuf;
use std::process::Command;
use tauri::Manager;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

fn find_engine_path(app: &tauri::App, engine_name: &str) -> Option<PathBuf> {
    let exe_filename = format!("{}.exe", engine_name);

    if let Ok(mut exe_dir) = std::env::current_exe() {
        exe_dir.pop();
        let candidates = [
            exe_dir.join(engine_name).join(&exe_filename),
            exe_dir.join("resources").join(engine_name).join(&exe_filename),
            exe_dir.join(&exe_filename),
        ];
        for c in &candidates {
            if c.exists() {
                return Some(c.clone());
            }
        }
    }

    if let Ok(res_dir) = app.path().resource_dir() {
        let candidates = [
            res_dir.join("resources").join(engine_name).join(&exe_filename),
            res_dir.join(engine_name).join(&exe_filename),
            res_dir.join(&exe_filename),
        ];
        for c in &candidates {
            if c.exists() {
                return Some(c.clone());
            }
        }
    }

    let local_candidates = [
        PathBuf::from("resources").join(engine_name).join(&exe_filename),
        PathBuf::from("dist").join(engine_name).join(&exe_filename),
        PathBuf::from("..").join("dist").join(engine_name).join(&exe_filename),
        PathBuf::from("..")
            .join("src-tauri")
            .join("resources")
            .join(engine_name)
            .join(&exe_filename),
    ];
    for c in &local_candidates {
        if c.exists() {
            return Some(c.clone());
        }
    }

    None
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().setup(|app| {
        let identifier = app.config().identifier.to_lowercase();
        let product_name = app
            .config()
            .product_name
            .as_deref()
            .unwrap_or("")
            .to_lowercase();
        let current_exe_name = std::env::current_exe()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()))
            .unwrap_or_default();

        let is_hdmi = identifier.contains("hdmi")
            || product_name.contains("hdmi")
            || current_exe_name.contains("hdmi")
            || identifier.contains("screen")
            || product_name.contains("screen");

        if is_hdmi {
            // 100% Native Rust Screen Shield Engine — ZERO Python sidecar!
            #[cfg(windows)]
            {
                let engine_state = shield::ShieldEngineState::start();
                app.manage(engine_state);
                // Make BIFROST control window stealth-invisible to Entire Screen share (Invisiwind-style)
                shield::apply_main_window_stealth(app.handle(), true);
            }
            return Ok(());
        }

        // Witness Cam mode keeps its DirectShow engine
        let target_port = "127.0.0.1:8765";
        let engine_name = "witness_engine";
        let py_fallback = "../desktop/witness_engine.py";

        if TcpStream::connect(target_port).is_err() {
            let current_pid = std::process::id().to_string();
            if let Some(engine_path) = find_engine_path(app, engine_name) {
                #[cfg(windows)]
                {
                    const CREATE_NO_WINDOW: u32 = 0x08000000;
                    let _ = Command::new(&engine_path)
                        .args(["--parent-pid", &current_pid])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .creation_flags(CREATE_NO_WINDOW)
                        .spawn();
                }
                #[cfg(not(windows))]
                {
                    let _ = Command::new(&engine_path)
                        .args(["--parent-pid", &current_pid])
                        .spawn();
                }
            } else {
                #[cfg(windows)]
                {
                    let _ = Command::new("cmd")
                        .args([
                            "/c",
                            "start",
                            "/b",
                            "python",
                            py_fallback,
                            "--parent-pid",
                            &current_pid,
                        ])
                        .spawn();
                }
                #[cfg(not(windows))]
                {
                    let _ = Command::new("python3")
                        .args([py_fallback, "--parent-pid", &current_pid])
                        .spawn();
                }
            }
        }
        Ok(())
    });

    #[cfg(windows)]
    let builder = builder.invoke_handler(tauri::generate_handler![
        shield::get_shield_status,
        shield::update_shield_config,
        shield::list_open_apps,
        shield::clear_ocr_masks,
    ]);

    builder
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
}
