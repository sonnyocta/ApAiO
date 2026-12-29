use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;

const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Clone, Debug)]
pub struct NetDevice {
    pub ip: String,
    pub port_9100: bool, // RAW Print
    pub port_445: bool,  // SMB Sharing
    pub port_80: bool,   // Web Admin
}

#[derive(Clone, Default)]
pub struct LicenseInfo {
    pub scanned: bool,
    pub edition: String,
    pub status: String,
    pub oem_key: String,
}

pub struct ToolsState {
    pub backup_folder: String,
    pub driver_msg: String,
    pub license: LicenseInfo,
    pub subnet_prefix: String,
    pub devices: Arc<Mutex<Vec<NetDevice>>>,
    pub is_scanning_net: Arc<Mutex<bool>>,
    pub net_msg: String,
}

impl Default for ToolsState {
    fn default() -> Self {
        let default_backup = std::env::var("USERPROFILE")
            .map(|p| {
                PathBuf::from(p)
                    .join("Desktop")
                    .join("Backup_Driver_ApAiO")
                    .to_string_lossy()
                    .to_string()
            })
            .unwrap_or_else(|_| r"C:\Backup_Driver_ApAiO".to_string());

        let subnet = detect_local_subnet().unwrap_or_else(|| "192.168.1".to_string());

        Self {
            backup_folder: default_backup,
            driver_msg: "Siap melakukan backup atau restore driver pihak ketiga.".to_string(),
            license: LicenseInfo::default(),
            subnet_prefix: subnet,
            devices: Arc::new(Mutex::new(Vec::new())),
            is_scanning_net: Arc::new(Mutex::new(false)),
            net_msg: "Klik 'Mulai Scan Jaringan' untuk mencari IP printer & PC sharing."
                .to_string(),
        }
    }
}

impl ToolsState {
    pub fn backup_drivers(&mut self) {
        let folder = self.backup_folder.trim();
        if folder.is_empty() {
            self.driver_msg = "Folder backup tidak boleh kosong.".to_string();
            return;
        }
        let _ = std::fs::create_dir_all(folder);
        let cmd = format!("pnputil /export-driver * \"{}\"", folder);
        let output = Command::new("cmd")
            .args(["/C", &cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        match output {
            Ok(out) if out.status.success() => {
                self.driver_msg = format!(
                    "Backup selesai! Semua driver pihak ketiga disimpan di: {}",
                    folder
                );
            }
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stdout);
                self.driver_msg = format!(
                    "Backup selesai dengan catatan (pastikan Run as Admin): {}",
                    err.lines().last().unwrap_or("Periksa folder tujuan.")
                );
            }
            Err(e) => {
                self.driver_msg = format!("Gagal menjalankan pnputil: {}", e);
            }
        }
    }

    pub fn restore_drivers(&mut self) {
        let folder = self.backup_folder.trim();
        if folder.is_empty() || !PathBuf::from(folder).exists() {
            self.driver_msg = format!("Folder backup tidak ditemukan: {}", folder);
            return;
        }
        let cmd = format!("pnputil /add-driver \"{}\\*.inf\" /subdirs /install", folder);
        let output = Command::new("cmd")
            .args(["/C", &cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        match output {
            Ok(out) if out.status.success() => {
                self.driver_msg = "Restore & instalasi driver selesai!".to_string();
            }
            _ => {
                self.driver_msg =
                    "Restore selesai dengan catatan. Pastikan aplikasi dijalankan sebagai Administrator."
                        .to_string();
            }
        }
    }

    pub fn open_backup_folder(&self) {
        let _ = std::fs::create_dir_all(&self.backup_folder);
        let _ = Command::new("explorer")
            .arg(&self.backup_folder)
            .spawn();
    }

    pub fn check_windows_license(&mut self) {
        let script = r#"
$os = (Get-CimInstance Win32_OperatingSystem).Caption
$lic = Get-CimInstance SoftwareLicensingProduct -Filter "ApplicationID = '55c92734-d682-4d71-983e-d6ec3f16059f' AND PartialProductKey IS NOT NULL" | Select-Object -First 1
$status = if ($lic -and $lic.LicenseStatus -eq 1) { "AKTIF (Licensed)" } else { "BELUM AKTIF / PERLU CEK" }
$oem = (Get-CimInstance SoftwareLicensingService).OA3xOriginalProductKey
if (-not $oem) { $oem = "Tidak tertanam di BIOS / Digital License" }
Write-Output "OS|$os"
Write-Output "STATUS|$status"
Write-Output "OEM|$oem"
"#;
        let output = Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        let mut info = LicenseInfo {
            scanned: true,
            edition: "-".to_string(),
            status: "-".to_string(),
            oem_key: "-".to_string(),
        };

        if let Ok(out) = output {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if let Some(v) = line.trim().strip_prefix("OS|") {
                    info.edition = v.trim().to_string();
                } else if let Some(v) = line.trim().strip_prefix("STATUS|") {
                    info.status = v.trim().to_string();
                } else if let Some(v) = line.trim().strip_prefix("OEM|") {
                    info.oem_key = v.trim().to_string();
                }
            }
        }
        self.license = info;
    }

    pub fn start_network_scan(&mut self) {
        if *self.is_scanning_net.lock().unwrap() {
            return;
        }
        let prefix = self.subnet_prefix.trim().trim_end_matches('.').to_string();
        if prefix.split('.').count() != 3 {
            self.net_msg = "Format subnet salah. Contoh yang benar: 192.168.1".to_string();
            return;
        }

        self.devices.lock().unwrap().clear();
        *self.is_scanning_net.lock().unwrap() = true;
        self.net_msg = format!(
            "Memindai {}.1 - {}.254 (port 9100 Printer, 445 Sharing, 80 Web)...",
            prefix, prefix
        );

        let devices_arc = Arc::clone(&self.devices);
        let scanning_arc = Arc::clone(&self.is_scanning_net);

        thread::spawn(move || {
            let ps_script = format!(
                r#"
$prefix = '{}'
1..254 | ForEach-Object {{
    $ip = "$prefix.$_"
    $p9100 = $false; $p445 = $false; $p80 = $false
    foreach ($port in 9100, 445, 80) {{
        $tcp = New-Object System.Net.Sockets.TcpClient
        try {{
            $iar = $tcp.BeginConnect($ip, $port, $null, $null)
            if ($iar.AsyncWaitHandle.WaitOne(70, $false)) {{
                $tcp.EndConnect($iar)
                if ($port -eq 9100) {{ $p9100 = $true }}
                if ($port -eq 445) {{ $p445 = $true }}
                if ($port -eq 80) {{ $p80 = $true }}
            }}
        }} catch {{}} finally {{
            $tcp.Close()
        }}
    }}
    if ($p9100 -or $p445 -or $p80) {{
        Write-Output "$ip|$p9100|$p445|$p80"
    }}
}}
"#,
                prefix
            );

            if let Ok(out) = Command::new("powershell")
                .args(["-NoProfile", "-Command", &ps_script])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                let text = String::from_utf8_lossy(&out.stdout);
                let mut list = devices_arc.lock().unwrap();
                for line in text.lines() {
                    let parts: Vec<&str> = line.trim().split('|').collect();
                    if parts.len() == 4 {
                        list.push(NetDevice {
                            ip: parts[0].to_string(),
                            port_9100: parts[1].eq_ignore_ascii_case("true"),
                            port_445: parts[2].eq_ignore_ascii_case("true"),
                            port_80: parts[3].eq_ignore_ascii_case("true"),
                        });
                    }
                }
            }

            *scanning_arc.lock().unwrap() = false;
        });
    }
}

fn detect_local_subnet() -> Option<String> {
    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "(Get-NetIPAddress -AddressFamily IPv4 | Where-Object { $_.InterfaceAlias -notlike '*Loopback*' -and $_.IPAddress -notlike '169.254*' } | Select-Object -First 1 -ExpandProperty IPAddress)",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let ip = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let parts: Vec<&str> = ip.split('.').collect();
    if parts.len() == 4 {
        Some(format!("{}.{}.{}", parts[0], parts[1], parts[2]))
    } else {
        None
    }
}