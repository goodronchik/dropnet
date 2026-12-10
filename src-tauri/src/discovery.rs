use std::net::{Ipv4Addr, UdpSocket};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

pub const DISCOVERY_PORT: u16 = 8888;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DeviceInfo {
    pub name: String,
    pub ip: String,
    pub os: String,
    pub port: u16,
}

/// Вычисляет broadcast-адрес для подсети локального IP.
/// Например: 192.168.1.34 -> 192.168.1.255
fn compute_broadcast(ip: Ipv4Addr) -> Ipv4Addr {
    Ipv4Addr::new(
        ip.octets()[0],
        ip.octets()[1],
        ip.octets()[2],
        255,
    )
}

/// Запускает UDP Broadcast discovery в отдельном потоке.
/// Периодически (каждые 2 секунды) отправляет широковещательный пакет
/// с информацией об этом устройстве на ЛОКАЛЬНЫЙ broadcast-адрес подсети
/// (не на глобальный 255.255.255.255 — тот вызывал "широковещательный шторм")
/// и принимает пакеты от других устройств, эмитируя событие "device-discovered".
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

        // Broadcast вычисляем только для IPv4; для IPv6 discovery отключаем.
        let local_ipv4 = match local_ip {
            std::net::IpAddr::V4(v4) => v4,
            std::net::IpAddr::V6(_) => {
                eprintln!("[discovery] Локальный IP не является IPv4, discovery отключен.");
                return;
            }
        };

        let broadcast_addr = compute_broadcast(local_ipv4);
        println!("[discovery] Broadcast адрес: {}:{}", broadcast_addr, DISCOVERY_PORT);

        let device = DeviceInfo {
            name: hostname(),
            ip: local_ipv4.to_string(),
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

        // Таймаут чтения, чтобы цикл не блокировался навсегда
        let _ = socket.set_read_timeout(Some(Duration::from_millis(500)));

        let payload = match serde_json::to_vec(&device) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("[discovery] Не удалось сериализовать DeviceInfo: {}", e);
                return;
            }
        };

        // 4. Цикл: отправляем свой JSON на локальный broadcast подсети и читаем входящие
        let mut buf = [0u8; 1024];
        loop {
            // Отправляем broadcast-пакет о себе только в локальную подсеть
            if let Err(e) = socket.send_to(&payload, (broadcast_addr, DISCOVERY_PORT)) {
                eprintln!("[discovery] Ошибка отправки broadcast: {}", e);
            }

            // Пытаемся прочитать входящий пакет
            match socket.recv_from(&mut buf) {
                Ok((size, src)) => {
                    // Игнорируем собственные пакеты (по IP)
                    if src.ip() == std::net::IpAddr::V4(local_ipv4) {
                        continue;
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
                    // Таймаут чтения — просто продолжаем цикл
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) => {
                    eprintln!("[discovery] Ошибка чтения: {}", e);
                }
            }

            // Обязательная пауза между циклами — цикл не работает вхолостую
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