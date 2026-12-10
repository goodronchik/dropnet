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

#[tauri::command]
fn start_discovery() -> String {
    "Сканирование сети запущено".to_string()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![parse_network_packet, start_discovery])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}