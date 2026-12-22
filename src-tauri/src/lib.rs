// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
mod deps;
mod export;
pub mod filename;
mod job;
mod local;
mod preview;
mod proc;
mod settings;
pub mod source;
pub mod youtube;
mod ytdlp;

use deps::check_deps;
use export::export_clip;
use settings::{default_save_dir, load_settings, reveal_in_folder, save_settings};
use tauri::Manager;
use ytdlp::{fetch_metadata, resolve_preview};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    deps::ensure_tool_path();

    tauri::Builder::default()
        .manage(preview::ActivePreview::default())
        .manage(local::LocalSource::default())
        .manage(job::Exports::default())
        .setup(|app| {
            #[cfg(target_os = "macos")]
            {
                use tauri::menu::{MenuItem, MenuItemKind};
                use tauri::Emitter;
                if let Some(menu) = app.menu() {
                    for item in menu.items()? {
                        if let MenuItemKind::Submenu(submenu) = item {
                            if submenu.text()? == "File" {
                                submenu.prepend(&MenuItem::with_id(
                                    app,
                                    "open-video",
                                    "Open Video…",
                                    true,
                                    Some("CmdOrCtrl+O"),
                                )?)?;
                            }
                        }
                    }
                }
                app.on_menu_event(|handle, event| {
                    if event.id().as_ref() == "open-video" {
                        let _ = handle.emit("open-video", ());
                    }
                });
            }
            if let Some(window) = app.get_webview_window("main") {
                if let Ok(dir) = app.path().app_config_dir() {
                    if let Ok(data) = std::fs::read(dir.join("window.json")) {
                        if let Ok([w, h]) = serde_json::from_slice::<[u32; 2]>(&data) {
                            if w >= 720 && h >= 700 {
                                let _ = window.set_size(tauri::LogicalSize::new(w, h));
                            }
                        }
                    }
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { .. } = event {
                if !window.is_maximized().unwrap_or(false)
                    && !window.is_fullscreen().unwrap_or(false)
                {
                    if let (Ok(dir), Ok(size), Ok(scale)) = (
                        window.path().app_config_dir(),
                        window.inner_size(),
                        window.scale_factor(),
                    ) {
                        let size = size.to_logical::<u32>(scale);
                        if size.width >= 720 && size.height >= 700 {
                            let _ = std::fs::create_dir_all(&dir);
                            let _ = std::fs::write(
                                dir.join("window.json"),
                                format!("[{},{}]", size.width, size.height),
                            );
                        }
                    }
                }
            }
            if let tauri::WindowEvent::Destroyed = event {
                window.state::<preview::ActivePreview>().clear();
            }
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            local::open_local,
            local::local_proxy,
            check_deps,
            fetch_metadata,
            resolve_preview,
            preview::preview_peaks,
            export_clip,
            job::cancel_export,
            load_settings,
            save_settings,
            default_save_dir,
            reveal_in_folder
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
