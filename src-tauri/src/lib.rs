mod discovery;

use serde_json::Value;

#[tauri::command]
fn parse_network_packet(payload: String) -> Result<Value, String> {
    match serde_json::from_str::<Value>(&payload) {
        Ok(parsed) => Ok(parsed),
        Err(e) => {
            eprintln!("[ОШИБКА] JSON Parse Error from network: {}", e);
            Err(format!("Ошибка формата данных: {}", e))
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle().clone();
            discovery::start_discovery(handle);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![parse_network_packet])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}