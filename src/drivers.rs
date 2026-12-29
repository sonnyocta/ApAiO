use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;

const CREATE_NO_WINDOW: u32 = 0x08000000;
const DRIVERS_JSON_URL: &str =
    "https://raw.githubusercontent.com/sonnyocta/ApAiO/main/drivers.json";

#[derive(Clone, Debug)]
pub struct DriverEntry {
    pub brand: String,
    pub model: String,
    pub arch: String,
    pub link_type: String, // "direct" atau "page"
    pub url: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LinkStatus {
    Unknown,
    Checking,
    Online,
    Offline(String),
}

pub struct DriversState {
    pub entries: Vec<DriverEntry>,
    pub statuses: Arc<Mutex<HashMap<String, LinkStatus>>>,
    pub search_query: String,
    pub selected_brand: String,
    pub status_msg: String,
    pub is_loading: bool,
    pub is_checking_all: bool,
}

impl Default for DriversState {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            statuses: Arc::new(Mutex::new(HashMap::new())),
            search_query: String::new(),
            selected_brand: "Semua".to_string(),
            status_msg: "Klik 'Muat Daftar Driver' untuk mengambil data terbaru dari GitHub."
                .to_string(),
            is_loading: false,
            is_checking_all: false,
        }
    }
}

impl DriversState {
    /// Ambil daftar driver dari drivers.json di GitHub (format dipisah JSON sederhana via PowerShell)
    pub fn fetch_drivers(&mut self) {
        self.is_loading = true;
        self.status_msg = "Mengambil drivers.json dari GitHub...".to_string();

        let ps_cmd = format!(
            "$data = Invoke-RestMethod -Uri '{}' -UseBasicParsing -TimeoutSec 10; \
             foreach ($d in $data) {{ \
                 Write-Output ($d.brand + '|' + $d.model + '|' + $d.arch + '|' + $d.type + '|' + $d.url) \
             }}",
            DRIVERS_JSON_URL
        );

        let output = Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps_cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        self.entries.clear();
        if let Ok(out) = output {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                for line in text.lines() {
                    let parts: Vec<&str> = line.splitn(5, '|').collect();
                    if parts.len() == 5 {
                        self.entries.push(DriverEntry {
                            brand: parts[0].trim().to_string(),
                            model: parts[1].trim().to_string(),
                            arch: parts[2].trim().to_string(),
                            link_type: parts[3].trim().to_string(),
                            url: parts[4].trim().to_string(),
                        });
                    }
                }
                self.status_msg = format!(
                    "Berhasil memuat {} driver. Klik 'Cek Status Semua Link' untuk deteksi ONLINE/OFFLINE.",
                    self.entries.len()
                );
            } else {
                self.status_msg = "Gagal memuat drivers.json. Pastikan file sudah di-push ke GitHub."
                    .to_string();
            }
        } else {
            self.status_msg = "Gagal menjalankan PowerShell untuk mengambil data.".to_string();
        }
        self.is_loading = false;
    }

    /// Cek semua link secara paralel di background thread
    pub fn check_all_links(&mut self) {
        if self.entries.is_empty() {
            return;
        }
        self.is_checking_all = true;
        self.status_msg = "Mengecek status ONLINE/OFFLINE semua link...".to_string();

        let urls: Vec<String> = self.entries.iter().map(|e| e.url.clone()).collect();
        let statuses_arc = Arc::clone(&self.statuses);

        {
            let mut map = statuses_arc.lock().unwrap();
            for url in &urls {
                map.insert(url.clone(), LinkStatus::Checking);
            }
        }

        thread::spawn(move || {
            for url in urls {
                let status = check_single_url(&url);
                let mut map = statuses_arc.lock().unwrap();
                map.insert(url, status);
            }
        });

        self.is_checking_all = false;
    }

    /// Download & jalankan installer untuk link bertipe "direct"
    pub fn download_and_run(&mut self, model: &str, url: &str) {
        let safe_name = model.replace(' ', "_").replace('/', "_");
        let target_path = std::env::temp_dir().join(format!("{}_installer.exe", safe_name));
        let url_esc = url.replace('\'', "''");
        let path_esc = target_path.to_string_lossy().replace('\'', "''");

        self.status_msg = format!("Mengunduh installer {}...", model);

        let dl_cmd = format!(
            "Invoke-WebRequest -Uri '{}' -OutFile '{}' -UseBasicParsing; Start-Process -FilePath '{}'",
            url_esc, path_esc, path_esc
        );

        let _ = Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &dl_cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }

    /// Buka halaman resmi di browser untuk link bertipe "page"
    pub fn open_in_browser(&self, url: &str) {
        let _ = Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}

fn check_single_url(url: &str) -> LinkStatus {
    let url_esc = url.replace('\'', "''");
    let ps_cmd = format!(
        "try {{ \
            $req = Invoke-WebRequest -Uri '{}' -Method Head -TimeoutSec 5 -UseBasicParsing -ErrorAction Stop; \
            Write-Output $req.StatusCode \
        }} catch {{ \
            if ($_.Exception.Response) {{ \
                Write-Output ([int]$_.Exception.Response.StatusCode) \
            }} else {{ \
                Write-Output 'ERR' \
            }} \
        }}",
        url_esc
    );

    if let Ok(out) = Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps_cmd])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        let code = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if let Ok(num) = code.parse::<u16>() {
            // 200-399 = ONLINE; 403/405 sering berarti server resmi menolak HEAD tapi link tetap aktif
            if (200..400).contains(&num) || num == 403 || num == 405 {
                return LinkStatus::Online;
            }
            return LinkStatus::Offline(format!("HTTP {}", num));
        }
    }
    LinkStatus::Offline("Timeout/Error".to_string())
}