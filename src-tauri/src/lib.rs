mod discovery;
mod file_server;
mod file_client;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let handle = app.handle().clone();
            discovery::start_discovery(handle.clone());
            file_server::start_server(handle);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![file_client::send_file])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}