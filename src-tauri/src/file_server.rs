use std::net::TcpListener;
use std::thread;
use std::io::{Read, Write};
use std::fs::File;
use tauri::AppHandle;

pub fn start_server(_app_handle: AppHandle) {
    thread::spawn(move || {
        let listener = match TcpListener::bind("0.0.0.0:8889") {
            Ok(l) => l,
            Err(e) => { eprintln!("[server] Ошибка bind: {}", e); return; }
        };

        for stream in listener.incoming() {
            if let Ok(mut stream) = stream {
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

                    // 5. Читаем данные и пишем в файл
                    let mut buf = [0u8; 65536];
                    loop {
                        match stream.read(&mut buf) {
                            Ok(0) => break, // Конец файла
                            Ok(n) => { let _ = file.write_all(&buf[..n]); }
                            Err(_) => break,
                        }
                    }
                    println!("[server] Файл сохранен: {:?}", save_path);
                });
            }
        }
    });
}