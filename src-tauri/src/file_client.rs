use std::fs::File;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

const SERVER_PORT: u16 = 8889;
const CHUNK_SIZE: usize = 65536; // 64 КБ
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

#[tauri::command]
pub fn send_file(ip: String, path: String) -> Result<(), String> {
    // 1. Открываем файл и читаем его метаданные
    let mut file = File::open(&path)
        .map_err(|e| format!("Не удалось открыть файл: {}", e))?;

    let metadata = file.metadata()
        .map_err(|e| format!("Не удалось прочитать метаданные: {}", e))?;
    let file_size = metadata.len();

    let file_name = std::path::Path::new(&path)
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Некорректное имя файла")?
        .to_string();

    // 2. Подключаемся к серверу
    let addr = format!("{}:{}", ip, SERVER_PORT);
    let mut stream = TcpStream::connect(&addr)
        .map_err(|e| format!("Не удалось подключиться к {}: {}", addr, e))?;
    stream.set_read_timeout(Some(CONNECT_TIMEOUT))
        .map_err(|e| format!("Ошибка настройки таймаута: {}", e))?;

    // 3. Отправляем длину имени файла (4 байта, u32 big-endian)
    let name_len = file_name.len() as u32;
    stream.write_all(&name_len.to_be_bytes())
        .map_err(|e| format!("Ошибка отправки длины имени: {}", e))?;

    // 4. Отправляем имя файла
    stream.write_all(file_name.as_bytes())
        .map_err(|e| format!("Ошибка отправки имени файла: {}", e))?;

    // 5. Отправляем размер файла (8 байт, u64 big-endian)
    stream.write_all(&file_size.to_be_bytes())
        .map_err(|e| format!("Ошибка отправки размера файла: {}", e))?;

    // 6. Отправляем данные порциями по 64 КБ
    let mut buf = vec![0u8; CHUNK_SIZE];
    loop {
        let n = file.read(&mut buf)
            .map_err(|e| format!("Ошибка чтения файла: {}", e))?;
        if n == 0 {
            break; // Конец файла
        }
        stream.write_all(&buf[..n])
            .map_err(|e| format!("Ошибка отправки данных: {}", e))?;
    }

    // Flush и закрытие соединения — сервер завершает запись по EOF
    stream.flush()
        .map_err(|e| format!("Ошибка flush: {}", e))?;
    drop(stream);

    println!("[client] Отправлен файл '{}' ({} байт) на {}", file_name, file_size, addr);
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