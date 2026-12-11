use std::sync::Arc;
use std::time::Duration;
use std::net::TcpStream;
use std::fs::File;
use std::io::{Read, Write};
use tauri::{AppHandle, Emitter, State};
use serde::Serialize;

use crate::TransferState;

#[derive(Serialize, Clone)]
pub struct TransferProgress {
    pub filename: String,
    pub percent: u8,
    pub bytes_transferred: u64,
    pub total_bytes: u64,
    pub direction: String, // "out" или "in"
}

#[derive(Serialize, Clone)]
pub struct TransferFinished {
    pub filename: String,
    pub direction: String, // "out" или "in"
    pub success: bool,
    pub path: Option<String>, // Где сохранен файл (для входящих)
}

#[tauri::command]
pub fn send_file(app: AppHandle, ip: String, path: String, state: State<Arc<TransferState>>) -> Result<(), String> {
    let mut file = File::open(&path).map_err(|e| e.to_string())?;
    let file_size = file.metadata().map_err(|e| e.to_string())?.len();
    let file_name = std::path::Path::new(&path).file_name().unwrap().to_string_lossy().to_string();

    state.transfers.lock().unwrap().insert(file_name.clone(), (false, false));

    let addr = format!("{}:8889", ip);
    let mut stream = TcpStream::connect_timeout(&addr.parse().map_err(|_| "Неверный IP".to_string())?, Duration::from_secs(5))
        .map_err(|e| format!("Не удалось подключиться: {}", e))?;
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));

    let name_bytes = file_name.as_bytes();
    stream.write_all(&(name_bytes.len() as u32).to_be_bytes()).map_err(|e| e.to_string())?;
    stream.write_all(name_bytes).map_err(|e| e.to_string())?;
    stream.write_all(&file_size.to_be_bytes()).map_err(|e| e.to_string())?;

    let mut buf = [0u8; 65536];
    let mut bytes_sent = 0;
    let mut last_percent = 0;

    loop {
        // Проверяем статус
        let (is_cancelled, is_paused) = {
            let transfers = state.transfers.lock().unwrap();
            *transfers.get(&file_name).unwrap_or(&(false, false))
        };

        if is_cancelled {
            println!("Передача отменена пользователем: {}", file_name);
            let _ = app.emit("transfer-finished", TransferFinished {
                filename: file_name.clone(),
                direction: "out".to_string(),
                success: false,
                path: None,
            });
            return Err("Отменено".to_string()); // Прерываем передачу
        }

        while is_paused {
            std::thread::sleep(std::time::Duration::from_millis(200));
            // Перепроверяем отмену во время паузы
            let t = state.transfers.lock().unwrap();
            if let Some(&(c, _)) = t.get(&file_name) { if c { return Err("Отменено".to_string()); } }
        }

        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 { break; }
        stream.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        bytes_sent += n as u64;

        let percent = ((bytes_sent as f64 / file_size as f64) * 100.0) as u8;
        if percent > last_percent {
            last_percent = percent;
            let _ = app.emit("transfer-progress", TransferProgress {
                filename: file_name.clone(),
                percent,
                bytes_transferred: bytes_sent,
                total_bytes: file_size,
                direction: "out".to_string(),
            });
        }
    }

    state.transfers.lock().unwrap().remove(&file_name);
    let _ = app.emit("transfer-finished", TransferFinished {
        filename: file_name.clone(),
        direction: "out".to_string(),
        success: true,
        path: None,
    });
    Ok(())
}

#[derive(serde::Serialize)]
pub struct FileInfo {
    pub name: String,
    pub size: u64,
    pub path: String,
}

#[tauri::command]
pub fn get_files_info(paths: Vec<String>) -> Vec<FileInfo> {
    paths.into_iter().filter_map(|path| {
        let p = std::path::Path::new(&path);
        let name = p.file_name()?.to_string_lossy().to_string();
        let size = std::fs::metadata(&path).ok()?.len();
        Some(FileInfo { name, size, path })
    }).collect()
}