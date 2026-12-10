use std::net::{IpAddr, UdpSocket};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

pub const DISCOVERY_PORT: u16 = 8888;
pub const BROADCAST_ADDR: &str = "255.255.255.255:8888";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DeviceInfo {
    pub name: String,
    pub ip: String,
    pub os: String,
    pub port: u16,
}

/// Запускает UDP Broadcast discovery в отдельном потоке.
/// Периодически (каждые 2 секунды) отправляет широковещательный пакет
/// с информацией об этом устройстве и принимает пакеты от других устройств,
/// эмитируя событие "device-discovered" в React.
pub fn start_discovery(app_handle: AppHandle) {
    thread::spawn(move || {
        // 1. Получаем реальный IP этого компьютера
        let local_ip = match local_ip_address::local_ip() {
            Ok(ip) => ip,
            Err(e) => {
                eprintln!("[discovery] Не удалось определить локальный IP: {}", e);
                return;
            }
        };

        let device = DeviceInfo {
            name: hostname(),
            ip: local_ip.to_string(),
            os: current_os().to_string(),
            port: DISCOVERY_PORT,
        };

        // 2. Создаем UDP сокет и биндим на 0.0.0.0:8888
        let socket = match UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("[discovery] Не удалось забиндить сокет: {}", e);
                return;
            }
        };

        // 3. Разрешаем broadcast
        if let Err(e) = socket.set_broadcast(true) {
            eprintln!("[discovery] Не удалось включить broadcast: {}", e);
            return;
        }

        // Небольшой таймаут на чтение, чтобы цикл не блокировался навсегда
        let _ = socket.set_read_timeout(Some(Duration::from_millis(500)));

        let payload = match serde_json::to_vec(&device) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("[discovery] Не удалось сериализовать DeviceInfo: {}", e);
                return;
            }
        };

        // 4. Цикл: отправляем свой JSON на 255.255.255.255:8888 и читаем входящие
        let mut buf = [0u8; 1024];
        loop {
            // Отправляем broadcast-пакет о себе
            if let Err(e) = socket.send_to(&payload, BROADCAST_ADDR) {
                eprintln!("[discovery] Ошибка отправки broadcast: {}", e);
            }

            // Пытаемся прочитать входящий пакет
            match socket.recv_from(&mut buf) {
                Ok((size, src)) => {
                    // Игнорируем собственные пакеты (по IP)
                    if let IpAddr::V4(src_v4) = src.ip() {
                        if src_v4 == local_ip_to_ipv4(&local_ip) {
                            continue;
                        }
                    }

                    // Безопасный парсинг JSON: при ошибке просто пропускаем пакет
                    let received: DeviceInfo = match serde_json::from_slice(&buf[..size]) {
                        Ok(d) => d,
                        Err(_) => continue,
                    };

                    // Отправляем данные в React
                    let _ = app_handle.emit("device-discovered", received);
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    // Таймаут чтения — просто продолжаем цикл (отправим снова через 2 сек)
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) => {
                    eprintln!("[discovery] Ошибка чтения: {}", e);
                }
            }

            thread::sleep(Duration::from_secs(2));
        }
    });
}

/// Имя компьютера для отображения в списке устройств.
fn hostname() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "Unknown".to_string())
}

/// Определяем ОС по целевой платформе (компилируется под каждую ОС).
fn current_os() -> &'static str {
    if cfg!(target_os = "windows") {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else if cfg!(target_os = "linux") {
        "Linux"
    } else {
        "Unknown"
    }
}

/// Вспомогательная функция для сравнения с собственным IP (v4).
fn local_ip_to_ipv4(ip: &IpAddr) -> std::net::Ipv4Addr {
    match ip {
        IpAddr::V4(v4) => *v4,
        IpAddr::V6(v6) => {
            // Fallback: если IP оказался v6, используем loopback для сравнения,
            // чтобы сравнение никогда не паниковало.
            let _ = v6;
            std::net::Ipv4Addr::UNSPECIFIED
        }
    }
}