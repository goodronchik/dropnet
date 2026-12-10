mod discovery;
mod file_server;
mod file_client;

use std::sync::atomic::{AtomicBool, Ordering};

pub struct VisibilityState(pub AtomicBool);

#[tauri::command]
fn set_visibility(is_visible: bool, state: tauri::State<VisibilityState>) {
    state.0.store(is_visible, Ordering::Relaxed);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(VisibilityState(AtomicBool::new(true)))
        .setup(|app| {
            let handle = app.handle().clone();
            discovery::start_discovery(handle.clone());
            file_server::start_server(handle);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![file_client::send_file, file_client::get_files_info, set_visibility, discovery::get_my_device_info])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}