use std::sync::{Arc, Mutex};
use std::collections::HashMap;

mod discovery;
mod file_server;
mod file_client;

use tauri::Manager;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct VisibilityState(pub AtomicBool);

#[tauri::command]
fn set_visibility(is_visible: bool, state: tauri::State<VisibilityState>) {
    state.0.store(is_visible, Ordering::Relaxed);
}

pub struct TransferState {
    // filename -> (is_cancelled, is_paused)
    pub transfers: Mutex<HashMap<String, (bool, bool)>>,
}

#[tauri::command]
fn cancel_transfer(filename: String, state: tauri::State<Arc<TransferState>>) {
    let mut transfers = state.transfers.lock().unwrap();
    if let Some(t) = transfers.get_mut(&filename) {
        t.0 = true; // Флаг отмены
    }
}

#[tauri::command]
fn toggle_pause_transfer(filename: String, state: tauri::State<Arc<TransferState>>) {
    let mut transfers = state.transfers.lock().unwrap();
    if let Some(t) = transfers.get_mut(&filename) {
        t.1 = !t.1; // Инвертируем флаг паузы
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(VisibilityState(AtomicBool::new(true)))
        .manage(std::sync::Arc::new(TransferState { transfers: Mutex::new(HashMap::new()) }))
        .setup(|app| {
            let handle = app.handle().clone();
            discovery::start_discovery(handle.clone());
            let state_arc = app.state::<Arc<TransferState>>().inner().clone();
            file_server::start_server(handle.clone(), state_arc);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![file_client::send_file, file_client::get_files_info, set_visibility, discovery::get_my_device_info, cancel_transfer, toggle_pause_transfer])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}