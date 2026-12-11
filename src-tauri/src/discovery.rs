use std::fs;
use std::net::{Ipv4Addr, UdpSocket};
use std::path::PathBuf;
use std::thread;
use std::time::Duration;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

pub const DISCOVERY_PORT: u16 = 8888;
const MULTICAST_ADDR: Ipv4Addr = Ipv4Addr::new(239, 255, 42, 99);

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DeviceInfo {
    pub id: String, // Уникальный ID для фильтрации себя
    pub name: String,
    pub ip: String,
    pub os: String,
}

pub fn start_discovery(app_handle: AppHandle) {
    thread::spawn(move || {
        let visibility = app_handle.state::<crate::VisibilityState>();
        let socket = match UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)) {
            Ok(s) => s,
            Err(e) => { eprintln!("[discovery] Ошибка bind: {}", e); return; }
        };

        // Определяем локальный IP, чтобы Windows знал, через какой адаптер слушать multicast
        let local_ipv4 = get_real_ip().unwrap_or(Ipv4Addr::UNSPECIFIED);

        // Присоединяемся к Multicast группе
        if let Err(e) = socket.join_multicast_v4(&MULTICAST_ADDR, &local_ipv4) {
            eprintln!("[discovery] Ошибка multicast: {}", e);
            return;
        }

        let my_id = get_or_create_device_id(&app_handle);
        let my_ip = local_ipv4.to_string();

        let my_info = DeviceInfo {
            id: my_id.clone(),
            name: hostname(),
            ip: my_ip,
            os: current_os().to_string(),
        };

        let payload = serde_json::to_vec(&my_info).unwrap();
        let _ = socket.set_read_timeout(Some(Duration::from_millis(500)));

        let mut buf = [0u8; 1024];
        loop {
            // Шлем в multicast
            if visibility.0.load(std::sync::atomic::Ordering::Relaxed) {
                let _ = socket.send_to(&payload, (MULTICAST_ADDR, DISCOVERY_PORT));
            }

            // Слушаем
            match socket.recv_from(&mut buf) {
                Ok((size, _)) => {
                    if let Ok(received) = serde_json::from_slice::<DeviceInfo>(&buf[..size]) {
                        // Игнорируем СВОИ пакеты по UUID
                        if received.id != my_id {
                            let _ = app_handle.emit("device-discovered", received);
                        }
                    }
                }
                Err(_) => {}
            }
            thread::sleep(Duration::from_secs(1));
        }
    });
}

fn get_real_ip() -> Option<std::net::Ipv4Addr> {
    if let Ok(interfaces) = local_ip_address::list_afinet_netifas() {
        for (_name, ip) in interfaces {
            if let std::net::IpAddr::V4(ipv4) = ip {
                if !ipv4.is_loopback() && !ipv4.is_link_local() {
                    let octets = ipv4.octets();
                    // Игнорируем Docker/WSL (172.16.x.x - 172.31.x.x)
                    if !(octets[0] == 172 && octets[1] >= 16 && octets[1] <= 31) {
                        return Some(ipv4);
                    }
                }
            }
        }
    }
    None
}

fn get_or_create_device_id(app_handle: &AppHandle) -> String {
    let mut path = app_handle.path().app_config_dir().unwrap_or_else(|_| PathBuf::from("."));
    let _ = fs::create_dir_all(&path);
    path.push("device_id.txt");

    if let Ok(id) = fs::read_to_string(&path) {
        let trimmed = id.trim().to_string();
        if !trimmed.is_empty() {
            return trimmed;
        }
    }

    // Если файла нет или он пустой, генерируем новый
    let new_id = uuid::Uuid::new_v4().to_string();
    let _ = fs::write(&path, &new_id);
    new_id
}

fn hostname() -> String {
    hostname::get()
        .map(|h| h.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "Unknown Device".to_string())
}

fn current_os() -> &'static str {
    if cfg!(target_os = "windows") { "Windows" }
    else if cfg!(target_os = "macos") { "macOS" }
    else if cfg!(target_os = "linux") { "Linux" }
    else { "Unknown" }
}

#[derive(serde::Serialize)]
pub struct MyDeviceInfo {
    pub name: String,
    pub os: String,
    pub ip: String,
    pub ssid: String,
}

#[tauri::command]
pub fn get_my_device_info() -> MyDeviceInfo {
    let ip = get_real_ip()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| "127.0.0.1".to_string());

    MyDeviceInfo {
        name: hostname(),
        os: current_os().to_string(),
        ip,
        ssid: get_wifi_ssid(),
    }
}

fn get_wifi_ssid() -> String {
    #[cfg(target_os = "windows")]
    {
        if let Ok(output) = std::process::Command::new("netsh").args(["wlan", "show", "interfaces"]).output() {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                let line = line.trim();
                if line.starts_with("SSID") && !line.starts_with("BSSID") {
                    if let Some(idx) = line.find(':') {
                        return line[idx + 1..].trim().to_string();
                    }
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(output) = std::process::Command::new("sh").args(["-c", "/System/Library/PrivateFrameworks/Apple80211.framework/Versions/Current/Resources/airport -I | awk '/ SSID/ {print substr($0, index($0, $2))}'"]).output() {
            let ssid = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !ssid.is_empty() { return ssid; }
        }
    }
    "Неизвестная сеть".to_string()
}