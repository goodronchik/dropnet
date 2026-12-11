use std::net::TcpListener;
use std::thread;
use std::io::{Read, Write};
use std::fs::File;
use tauri::{AppHandle, Emitter};
use crate::file_client::{TransferProgress, TransferFinished};
use crate::TransferState;

pub fn start_server(app_handle: AppHandle, state: std::sync::Arc<TransferState>) {
    thread::spawn(move || {
        let listener = match TcpListener::bind("0.0.0.0:8889") {
            Ok(l) => l,
            Err(e) => { eprintln!("[server] Ошибка bind: {}", e); return; }
        };

        for stream in listener.incoming() {
            if let Ok(mut stream) = stream {
                let app_clone = app_handle.clone();
                let state_clone = state.clone();
                thread::spawn(move || {
                    // 1. Читаем длину имени файла (4 байта)
                    let mut len_buf = [0u8; 4];
                    if stream.read_exact(&mut len_buf).is_err() { return; }
                    let name_len = u32::from_be_bytes(len_buf) as usize;

                    // 2. Читаем имя файла
                    let mut name_buf = vec![0u8; name_len];
                    if stream.read_exact(&mut name_buf).is_err() { return; }
                    let file_name = String::from_utf8_lossy(&name_buf).to_string();

                    // 3. Читаем размер файла (8 байт)
                    let mut size_buf = [0u8; 8];
                    if stream.read_exact(&mut size_buf).is_err() { return; }
                    let _file_size = u64::from_be_bytes(size_buf);

                    // 4. Создаем файл в папке Downloads
                    let download_dir = dirs::download_dir().unwrap_or_else(|| std::env::temp_dir());
                    let dropnet_dir = download_dir.join("DropNet");
                    let _ = std::fs::create_dir_all(&dropnet_dir); // Создаем папку, если ее нет
                    let save_path = dropnet_dir.join(&file_name); // Сохраняем с оригинальным именем
                    let mut file = match File::create(&save_path) {
                        Ok(f) => f,
                        Err(e) => { eprintln!("[server] Ошибка создания: {}", e); return; }
                    };

                    // 5. Читаем данные и пишем в файл, отправляя прогресс
                    state_clone.transfers.lock().unwrap().insert(file_name.clone(), (false, false));
                    let mut buf = [0u8; 65536];
                    let mut bytes_received = 0;
                    let mut last_percent = 0;
                    loop {
                        let (is_cancelled, is_paused) = {
                            let transfers = state_clone.transfers.lock().unwrap();
                            *transfers.get(&file_name).unwrap_or(&(false, false))
                        };
                        if is_cancelled { break; }
                        while is_paused {
                            std::thread::sleep(std::time::Duration::from_millis(200));
                        }
                        match stream.read(&mut buf) {
                            Ok(0) => break, // Конец файла
                            Ok(n) => {
                                let _ = file.write_all(&buf[..n]);
                                bytes_received += n as u64;
                                let percent = ((bytes_received as f64 / _file_size as f64) * 100.0) as u8;
                                if percent > last_percent {
                                    last_percent = percent;
                                    let _ = app_clone.emit("transfer-progress", TransferProgress {
                                        filename: file_name.clone(),
                                        percent,
                                        bytes_transferred: bytes_received,
                                        total_bytes: _file_size,
                                        direction: "in".to_string(),
                                    });
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    state_clone.transfers.lock().unwrap().remove(&file_name);
                    let _ = app_clone.emit("transfer-finished", TransferFinished {
                        filename: file_name.clone(),
                        direction: "in".to_string(),
                        success: true,
                        path: Some(save_path.to_string_lossy().to_string()),
                    });
                    println!("[server] Файл сохранен: {:?}", save_path);
                });
            }
        }
    });
}