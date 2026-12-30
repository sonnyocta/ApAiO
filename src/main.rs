#![windows_subsystem = "windows"]

mod drivers;
mod metrics;
mod resetter;
mod startup;
mod tools;

use drivers::{DriversState, LinkStatus};
use eframe::egui;
use metrics::{summarize_storage, MemoryUsage};
use startup::StartupState;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use tools::ToolsState;
use winreg::enums::*;
use winreg::RegKey;

const CREATE_NO_WINDOW: u32 = 0x08000000;
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LogAction {
    Reset,
    HeadCleaning,
    SpoolerReset,
    FirmwareUpdate,
    Other,
}

impl LogAction {
    fn label(&self) -> &'static str {
        match self {
            LogAction::Reset => "Reset printer",
            LogAction::HeadCleaning => "Head cleaning",
            LogAction::SpoolerReset => "Reset spooler",
            LogAction::FirmwareUpdate => "Update firmware",
            LogAction::Other => "Lainnya",
        }
    }

    fn from_str(value: &str) -> Self {
        match value {
            "Reset printer" => LogAction::Reset,
            "Head cleaning" => LogAction::HeadCleaning,
            "Reset spooler" => LogAction::SpoolerReset,
            "Update firmware" => LogAction::FirmwareUpdate,
            _ => LogAction::Other,
        }
    }
}

#[derive(Clone, Debug)]
struct LogRecord {
    timestamp: String,
    action: LogAction,
    printer: String,
    result: String,
    note: String,
}

impl LogRecord {
    fn to_row(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}",
            self.timestamp,
            self.action.label(),
            self.printer.replace('|', " "),
            self.result.replace('|', " "),
            self.note.replace('|', " ")
        )
    }

    fn from_row(row: &str) -> Option<Self> {
        let parts: Vec<&str> = row.split('|').collect();
        if parts.len() != 5 {
            return None;
        }
        Some(Self {
            timestamp: parts[0].to_string(),
            action: LogAction::from_str(parts[1]),
            printer: parts[2].to_string(),
            result: parts[3].to_string(),
            note: parts[4].to_string(),
        })
    }
}

fn log_file_path() -> Option<std::path::PathBuf> {
    std::env::var("APPDATA")
        .ok()
        .map(std::path::PathBuf::from)
        .map(|base| base.join("ApAiO"))
        .map(|dir| {
            let _ = fs::create_dir_all(&dir);
            dir.join("maintenance_log.csv")
        })
}

fn load_log() -> Vec<LogRecord> {
    let Some(path) = log_file_path() else {
        return Vec::new();
    };
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(LogRecord::from_row)
        .collect()
}

fn save_log(records: &[LogRecord]) -> Result<(), String> {
    let Some(path) = log_file_path() else {
        return Err("Folder aplikasi tidak ditemukan.".to_string());
    };
    let mut body = String::new();
    for record in records {
        body.push_str(&record.to_row());
        body.push('\n');
    }
    fs::write(path, body).map_err(|e| format!("Gagal menyimpan log: {e}"))
}

#[cfg(test)]
mod tests {
    use super::{LogAction, LogRecord};

    #[test]
    fn log_record_roundtrips_through_csv_row() {
        let record = LogRecord {
            timestamp: "1767000000".to_string(),
            action: LogAction::HeadCleaning,
            printer: "Printer Epson".to_string(),
            result: "Berhasil".to_string(),
            note: "Membersihkan head dengan catatan dasar".to_string(),
        };

        let row = record.to_row();
        let parsed = LogRecord::from_row(&row).expect("log row should parse");

        assert_eq!(parsed.timestamp, record.timestamp);
        assert_eq!(parsed.action, record.action);
        assert_eq!(parsed.printer, record.printer);
        assert_eq!(parsed.result, record.result);
        assert_eq!(parsed.note, record.note);
    }

    #[test]
    fn invalid_log_row_is_ignored() {
        assert!(LogRecord::from_row("not enough|fields").is_none());
    }
}

fn load_app_icon() -> egui::IconData {
    let icon_bytes = include_bytes!("../icon.png");
    eframe::icon_data::from_png_bytes(icon_bytes)
        .expect("Gagal membaca icon.png! Pastikan file benar-benar berformat PNG.")
}

fn apply_modern_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();

    // Palet matte modern minimalis (ala Windows 11 / Fluent Dark)
    let bg_base = egui::Color32::from_rgb(18, 20, 24);
    let bg_surface = egui::Color32::from_rgb(24, 27, 33);
    let bg_card = egui::Color32::from_rgb(30, 34, 42);
    let border_subtle = egui::Color32::from_rgb(44, 49, 60);
    let accent = egui::Color32::from_rgb(59, 130, 246);

    visuals.panel_fill = bg_base;
    visuals.window_fill = bg_surface;
    visuals.faint_bg_color = bg_surface;
    visuals.extreme_bg_color = egui::Color32::from_rgb(14, 16, 20);

    visuals.widgets.noninteractive.bg_fill = bg_card;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, border_subtle);
    visuals.widgets.noninteractive.rounding = egui::Rounding::same(8.0);

    visuals.widgets.inactive.bg_fill = bg_card;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, border_subtle);
    visuals.widgets.inactive.rounding = egui::Rounding::same(8.0);

    visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(40, 46, 58);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, accent);
    visuals.widgets.hovered.rounding = egui::Rounding::same(8.0);

    visuals.widgets.active.bg_fill = accent;
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, accent);
    visuals.widgets.active.rounding = egui::Rounding::same(8.0);

    visuals.selection.bg_fill = accent;
    visuals.selection.stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    visuals.window_rounding = egui::Rounding::same(10.0);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style.spacing.window_margin = egui::Margin::same(14.0);
    ctx.set_style(style);
}

fn main() -> eframe::Result<()> {
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([920.0, 700.0])
        .with_min_inner_size([780.0, 560.0])
        .with_resizable(true)
        .with_title("ApAiO - All-in-One Windows Utility")
        .with_icon(load_app_icon());

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "ApAiO",
        options,
        Box::new(|cc| {
            apply_modern_theme(&cc.egui_ctx);
            Box::new(ApAiOApp::default())
        }),
    )
}

#[derive(PartialEq)]
enum Page {
    Sharing,
    Printers,
    ResetGuide,
    Drivers,
    Tools,
    Startup,
    Hardware,
    Maintenance,
    MaintenanceLog,
    Updates,
}

#[derive(PartialEq, Clone, Copy)]
enum PrinterBrand {
    Epson,
    Canon,
    HpBrother,
}

#[derive(Clone)]
struct PrinterInfo {
    name: String,
    driver: String,
    port: String,
    shared: String,
}

#[derive(Clone)]
struct DiskInfo {
    model: String,
    media_type: String,
    size_gb: u64,
    health: String,
}

#[derive(Clone)]
struct VolumeInfo {
    letter: String,
    total_bytes: u64,
    free_bytes: u64,
}

#[derive(Clone)]
struct RamStick {
    slot: String,
    capacity_gb: u64,
    speed_mhz: String,
    manufacturer: String,
}

#[derive(Clone, Default)]
struct BatteryInfo {
    present: bool,
    design_mwh: u32,
    full_mwh: u32,
    cycle_count: u32,
    health_pct: f32,
}

#[derive(Default)]
struct HardwareReport {
    scanned: bool,
    cpu_name: String,
    mobo_info: String,
    total_ram_gb: u64,
    total_disk_gb: u64,
    memory_usage: Option<MemoryUsage>,
    disks: Vec<DiskInfo>,
    volumes: Vec<VolumeInfo>,
    ram_sticks: Vec<RamStick>,
    driver_issues: Vec<String>,
    battery: BatteryInfo,
    status_msg: String,
}

impl HardwareReport {
    fn scan() -> Self {
        let mut report = Self {
            scanned: true,
            status_msg: "Pemindaian hardware, penggunaan RAM, dan ruang drive selesai.".to_string(),
            ..Default::default()
        };

        let sys_script = r#"
$cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1 -ExpandProperty Name).Trim()
$mb = Get-CimInstance Win32_BaseBoard | Select-Object -First 1
Write-Output "CPU|$cpu"
Write-Output "MB|$($mb.Manufacturer) $($mb.Product)"
"#;
        if let Ok(out) = Command::new("powershell")
            .args(["-NoProfile", "-Command", sys_script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if let Some(val) = line.strip_prefix("CPU|") {
                    report.cpu_name = val.trim().to_string();
                } else if let Some(val) = line.strip_prefix("MB|") {
                    report.mobo_info = val.trim().to_string();
                }
            }
        }

        let disk_script = r#"
Get-PhysicalDisk | ForEach-Object {
    $gb = [math]::Round($_.Size / 1GB, 0)
    "$($_.FriendlyName)|$($_.MediaType)|$gb|$($_.HealthStatus)"
}
"#;
        if let Ok(out) = Command::new("powershell")
            .args(["-NoProfile", "-Command", disk_script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let parts: Vec<&str> = line.trim().split('|').collect();
                if parts.len() >= 4 && !parts[0].is_empty() {
                    let gb: u64 = parts[2].trim().parse().unwrap_or(0);
                    report.total_disk_gb += gb;
                    report.disks.push(DiskInfo {
                        model: parts[0].to_string(),
                        media_type: parts[1].to_string(),
                        size_gb: gb,
                        health: parts[3].to_string(),
                    });
                }
            }
        }

        let vol_script = r#"
Get-CimInstance Win32_LogicalDisk -Filter "DriveType=3" | ForEach-Object {
    $total = [uint64]$_.Size
    $free = [uint64]$_.FreeSpace
    "$($_.DeviceID)|$total|$free"
}
"#;
        if let Ok(out) = Command::new("powershell")
            .args(["-NoProfile", "-Command", vol_script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let parts: Vec<&str> = line.trim().split('|').collect();
                if parts.len() >= 3 && !parts[0].is_empty() {
                    let total_bytes: u64 = parts[1].trim().parse().unwrap_or(0);
                    let free_bytes: u64 = parts[2].trim().parse().unwrap_or(0);
                    if total_bytes == 0 {
                        continue;
                    }
                    report.volumes.push(VolumeInfo {
                        letter: parts[0].trim().to_string(),
                        total_bytes,
                        free_bytes: free_bytes.min(total_bytes),
                    });
                }
            }
        }

        let memory_script = r#"
$os = Get-CimInstance Win32_OperatingSystem
"MEM|$($os.TotalVisibleMemorySize)|$($os.FreePhysicalMemory)"
"#;
        if let Ok(out) = Command::new("powershell")
            .args(["-NoProfile", "-Command", memory_script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if let Some(values) = line.trim().strip_prefix("MEM|") {
                    let mut values = values.split('|');
                    if let (Some(total), Some(available)) = (values.next(), values.next()) {
                        if let (Ok(total), Ok(available)) =
                            (total.trim().parse::<u64>(), available.trim().parse::<u64>())
                        {
                            report.memory_usage = MemoryUsage::from_kib(total, available);
                        }
                    }
                }
            }
        }

        let ram_script = r#"
Get-CimInstance Win32_PhysicalMemory | ForEach-Object {
    $gb = [math]::Round($_.Capacity / 1GB, 0)
    "$($_.DeviceLocator)|$gb|$($_.Speed)|$($_.Manufacturer)"
}
"#;
        if let Ok(out) = Command::new("powershell")
            .args(["-NoProfile", "-Command", ram_script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let parts: Vec<&str> = line.trim().split('|').collect();
                if parts.len() >= 4 && !parts[1].is_empty() {
                    let gb: u64 = parts[1].trim().parse().unwrap_or(0);
                    report.total_ram_gb += gb;
                    report.ram_sticks.push(RamStick {
                        slot: parts[0].trim().to_string(),
                        capacity_gb: gb,
                        speed_mhz: format!("{} MHz", parts[2].trim()),
                        manufacturer: parts[3].trim().to_string(),
                    });
                }
            }
        }

        let drv_script = r#"
Get-PnpDevice | Where-Object { $_.Status -eq 'Error' } | ForEach-Object { "$($_.FriendlyName) ($($_.Class))" }
"#;
        if let Ok(out) = Command::new("powershell")
            .args(["-NoProfile", "-Command", drv_script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    report.driver_issues.push(trimmed.to_string());
                }
            }
        }

        let bat_script = r#"
$bat = Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $bat) {
    Write-Output "NO_BATTERY"
} else {
    $static = Get-CimInstance -Namespace root\wmi -ClassName BatteryStaticData -ErrorAction SilentlyContinue | Select-Object -First 1
    $full = Get-CimInstance -Namespace root\wmi -ClassName BatteryFullChargedCapacity -ErrorAction SilentlyContinue | Select-Object -First 1
    $cycle = Get-CimInstance -Namespace root\wmi -ClassName BatteryCycleCount -ErrorAction SilentlyContinue | Select-Object -First 1
    $d = if ($static -and $static.DesignedCapacity) { $static.DesignedCapacity } else { 0 }
    $f = if ($full -and $full.FullChargedCapacity) { $full.FullChargedCapacity } else { 0 }
    $c = if ($cycle -and $cycle.CycleCount) { $cycle.CycleCount } else { 0 }
    Write-Output "BAT|$d|$f|$c"
}
"#;
        if let Ok(out) = Command::new("powershell")
            .args(["-NoProfile", "-Command", bat_script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if let Some(rest) = line.trim().strip_prefix("BAT|") {
                    let parts: Vec<&str> = rest.split('|').collect();
                    if parts.len() >= 3 {
                        let design: u32 = parts[0].trim().parse().unwrap_or(0);
                        let full: u32 = parts[1].trim().parse().unwrap_or(0);
                        let cycle: u32 = parts[2].trim().parse().unwrap_or(0);
                        let pct = if design > 0 && full > 0 {
                            (full as f32 / design as f32) * 100.0
                        } else {
                            0.0
                        };
                        report.battery = BatteryInfo {
                            present: true,
                            design_mwh: design,
                            full_mwh: full,
                            cycle_count: cycle,
                            health_pct: pct,
                        };
                    }
                }
            }
        }

        report
    }
}

struct StatusCheck {
    fix_11b_ok: bool,
    fix_709_ok: bool,
    fix_rpc_pipe_ok: bool,
    fix_guest_auth_ok: bool,
    fix_smb_signing_ok: bool,
    fix_discovery_ok: bool,
}

impl StatusCheck {
    fn scan() -> Self {
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);

        let fix_11b_ok = hklm
            .open_subkey(r"System\CurrentControlSet\Control\Print")
            .and_then(|k| k.get_value::<u32, _>("RpcAuthnLevelPrivacyEnabled"))
            .map(|v| v == 0)
            .unwrap_or(false);

        let fix_709_ok = hklm
            .open_subkey(r"Software\Policies\Microsoft\Windows NT\Printers\PointAndPrint")
            .and_then(|k| k.get_value::<u32, _>("RestrictDriverInstallationToAdministrators"))
            .map(|v| v == 0)
            .unwrap_or(false);

        let fix_rpc_pipe_ok = hklm
            .open_subkey(r"Software\Policies\Microsoft\Windows NT\Printers\RPC")
            .and_then(|k| k.get_value::<u32, _>("RpcUseNamedPipeProtocol"))
            .map(|v| v == 1)
            .unwrap_or(false);

        let fix_guest_auth_ok = hklm
            .open_subkey(r"SYSTEM\CurrentControlSet\Services\LanmanWorkstation\Parameters")
            .and_then(|k| k.get_value::<u32, _>("AllowInsecureGuestAuth"))
            .map(|v| v == 1)
            .unwrap_or(false);

        let fix_smb_signing_ok = hklm
            .open_subkey(r"SYSTEM\CurrentControlSet\Services\LanmanWorkstation\Parameters")
            .and_then(|k| k.get_value::<u32, _>("RequireSecuritySignature"))
            .map(|v| v == 0)
            .unwrap_or(false);

        let fix_discovery_ok = Command::new("sc")
            .args(["query", "FDResPub"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).contains("RUNNING"))
            .unwrap_or(false);

        Self {
            fix_11b_ok,
            fix_709_ok,
            fix_rpc_pipe_ok,
            fix_guest_auth_ok,
            fix_smb_signing_ok,
            fix_discovery_ok,
        }
    }

    fn all_ok(&self) -> bool {
        self.fix_11b_ok
            && self.fix_709_ok
            && self.fix_rpc_pipe_ok
            && self.fix_guest_auth_ok
            && self.fix_smb_signing_ok
            && self.fix_discovery_ok
    }
}

struct ApAiOApp {
    page: Page,
    selected_brand: PrinterBrand,
    startup_state: StartupState,
    selected_printer_idx: usize,
    status: StatusCheck,
    logs: Vec<(String, bool)>,
    printers: Vec<PrinterInfo>,
    printer_status_msg: String,
    reset_guide_msg: String,
    drivers_state: DriversState,
    tools_state: ToolsState,
    hardware: HardwareReport,
    maint_msg: String,
    show_restore_confirm: bool,
    show_restart_confirm: bool,
    update_msg: String,
    update_url: Option<String>,
    update_exe_url: Option<String>,
    update_available: bool,
    maintenance_log: Vec<LogRecord>,
    log_action: LogAction,
    log_printer: String,
    log_note: String,
    log_result: String,
    show_clear_log_confirm: bool,
}

impl Default for ApAiOApp {
    fn default() -> Self {
        let mut app = Self {
            page: Page::Sharing,
            selected_brand: PrinterBrand::Epson,
            startup_state: StartupState::default(),
            selected_printer_idx: 0,
            status: StatusCheck::scan(),
            logs: vec![(
                format!("ApAiO v{} siap. Engine Native USB RAW aktif.", APP_VERSION),
                false,
            )],
            printers: Vec::new(),
            printer_status_msg: String::new(),
            reset_guide_msg: "Siap mengirim perintah langsung ke printer (Pure ApAiO Engine)."
                .to_string(),
            drivers_state: DriversState::default(),
            tools_state: ToolsState::default(),
            hardware: HardwareReport::default(),
            maint_msg: "Pilih tindakan perawatan sistem di bawah ini.".to_string(),
            show_restore_confirm: false,
            show_restart_confirm: false,
            update_msg: "Klik tombol di bawah untuk mengecek rilis terbaru di GitHub.".to_string(),
            update_url: None,
            update_exe_url: None,
            update_available: false,
            maintenance_log: load_log(),
            log_action: LogAction::Reset,
            log_printer: String::new(),
            log_note: String::new(),
            log_result: "Berhasil".to_string(),
            show_clear_log_confirm: false,
        };
        app.refresh_printers();
        app
    }
}

impl ApAiOApp {
    fn add_log(&mut self, msg: impl Into<String>, is_err: bool) {
        self.logs.push((msg.into(), is_err));
    }

    fn clear_logs(&mut self) {
        self.logs.clear();
    }

    fn rescan_status(&mut self) {
        self.status = StatusCheck::scan();
    }

    fn open_battery_report_html() {
        let report_path = r"C:\Windows\Temp\apaio_battery_report.html";
        let _ = Command::new("powercfg")
            .args(["/batteryreport", "/output", report_path])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let _ = Command::new("cmd")
            .args(["/C", "start", "", report_path])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }

    fn test_print(printer_name: &str) -> bool {
        Command::new("rundll32")
            .args(["printui.dll,PrintUIEntry", "/k", "/n", printer_name])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .is_ok()
    }

    fn remove_printer(&mut self, printer_name: &str) {
        let escaped = printer_name.replace('\'', "''");
        let cmd = format!("Remove-Printer -Name '{}'", escaped);
        let status = Command::new("powershell")
            .args(["-NoProfile", "-Command", &cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        match status {
            Ok(out) if out.status.success() => {
                self.printer_status_msg = format!("Printer '{}' berhasil dihapus.", printer_name);
                self.refresh_printers();
            }
            _ => {
                self.printer_status_msg = format!(
                    "Gagal menghapus '{}'. Pastikan dijalankan sebagai Administrator.",
                    printer_name
                );
            }
        }
    }

    fn full_reset_printer_spooler(&mut self) {
        let _ = Command::new("net")
            .args(["stop", "spooler", "/y"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let mut count = 0;
        if let Ok(entries) = fs::read_dir(Path::new(r"C:\Windows\System32\spool\PRINTERS")) {
            for entry in entries.flatten() {
                if fs::remove_file(entry.path()).is_ok() {
                    count += 1;
                }
            }
        }
        let _ = Command::new("net")
            .args(["start", "spooler"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let msg = format!(
            "Reset Spooler & antrean selesai! {} file antrean macet dihapus.",
            count
        );
        self.printer_status_msg = msg.clone();
        self.reset_guide_msg = msg;
    }

    fn clean_temp_files(&mut self) {
        let mut removed = 0u32;
        if let Ok(temp_dir) = std::env::var("TEMP") {
            if let Ok(entries) = fs::read_dir(temp_dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_file() {
                        if fs::remove_file(&path).is_ok() {
                            removed += 1;
                        }
                    } else if path.is_dir() && fs::remove_dir_all(&path).is_ok() {
                        removed += 1;
                    }
                }
            }
        }
        if let Ok(entries) = fs::read_dir(r"C:\Windows\Temp") {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    if fs::remove_file(&path).is_ok() {
                        removed += 1;
                    }
                } else if path.is_dir() && fs::remove_dir_all(&path).is_ok() {
                    removed += 1;
                }
            }
        }
        let _ = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "Clear-RecycleBin -Force -ErrorAction SilentlyContinue",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        self.maint_msg = format!(
            "Selesai! {} file/folder sampah (Temp) dihapus & Recycle Bin dikosongkan.",
            removed
        );
    }

    fn flush_dns_reset_net(&mut self) {
        let _ = Command::new("ipconfig")
            .args(["/flushdns"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let _ = Command::new("netsh")
            .args(["winsock", "reset"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        self.maint_msg =
            "Flush DNS & Reset Winsock selesai. Disarankan restart PC jika jaringan masih bermasalah."
                .to_string();
    }

    fn reset_windows_update(&mut self) {
        let _ = Command::new("net")
            .args(["stop", "wuauserv", "/y"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let _ = Command::new("net")
            .args(["stop", "bits", "/y"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let _ = Command::new("cmd")
            .args(["/C", r"rd /s /q C:\Windows\SoftwareDistribution"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let _ = Command::new("net")
            .args(["start", "bits"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let _ = Command::new("net")
            .args(["start", "wuauserv"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        self.maint_msg =
            "Cache Windows Update berhasil direset & layanan dijalankan ulang.".to_string();
    }

    fn reset_dhcp_ip(&mut self) {
        let ps = "Get-NetAdapter | Where-Object { $_.Status -eq 'Up' } | ForEach-Object { Set-NetIPInterface -InterfaceIndex $_.ifIndex -Dhcp Enabled -ErrorAction SilentlyContinue; Set-DnsClientServerAddress -InterfaceIndex $_.ifIndex -ResetServerAddresses -ErrorAction SilentlyContinue }";
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        self.maint_msg =
            "Semua adapter aktif (LAN/WiFi) berhasil dikembalikan ke IP & DNS Otomatis (DHCP)."
                .to_string();
    }

    fn check_github_update(&mut self) {
        self.update_available = false;
        self.update_url = None;
        self.update_exe_url = None;

        let script = r#"
try {
    $res = Invoke-RestMethod -Uri 'https://api.github.com/repos/sonnyocta/ApAiO/releases/latest' -Headers @{'User-Agent'='ApAiO-Updater'} -TimeoutSec 10
    $exe = ($res.assets | Where-Object { $_.name -like '*.exe' } | Select-Object -First 1 -ExpandProperty browser_download_url)
    "$($res.tag_name)|$($res.html_url)|$exe"
} catch {
    "ERROR|$($_.Exception.Message)"
}
"#;
        let output = Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        match output {
            Ok(out) => {
                let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let parts: Vec<&str> = text.split('|').collect();
                if parts.len() >= 2 && parts[0] != "ERROR" && !parts[0].is_empty() {
                    let latest_tag = parts[0].trim();
                    let latest_clean = latest_tag.trim_start_matches(['v', 'V']);
                    let url = parts[1].trim().to_string();
                    let exe_url = parts
                        .get(2)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());

                    if latest_clean != APP_VERSION {
                        self.update_available = true;
                        self.update_url = Some(url);
                        self.update_exe_url = exe_url;
                        self.update_msg = format!(
                            "Versi baru tersedia: {} (kamu memakai v{}).",
                            latest_tag, APP_VERSION
                        );
                    } else {
                        self.update_msg =
                            format!("Kamu sudah menggunakan versi terbaru ({}).", latest_tag);
                    }
                } else {
                    self.update_msg =
                        "Gagal mengecek update. Pastikan internet terhubung.".to_string();
                }
            }
            Err(_) => {
                self.update_msg = "Gagal menjalankan pengecekan update.".to_string();
            }
        }
    }

    fn download_and_install_update(&mut self, exe_url: &str) {
        if let Ok(current_exe) = std::env::current_exe() {
            let new_exe = current_exe.with_file_name("ApAiO_new.exe");
            let current_str = current_exe.to_string_lossy().replace('\'', "''");
            let new_str = new_exe.to_string_lossy().replace('\'', "''");
            let url_str = exe_url.replace('\'', "''");

            let dl_cmd = format!(
                "Invoke-WebRequest -Uri '{}' -OutFile '{}' -UseBasicParsing",
                url_str, new_str
            );
            let res = Command::new("powershell")
                .args(["-NoProfile", "-Command", &dl_cmd])
                .creation_flags(CREATE_NO_WINDOW)
                .output();

            if let Ok(out) = res {
                if out.status.success() && new_exe.exists() {
                    let swap_cmd = format!(
                        "Start-Sleep -Seconds 2; Move-Item -Force -Path '{}' -Destination '{}'; Start-Process -FilePath '{}'",
                        new_str, current_str, current_str
                    );
                    let _ = Command::new("powershell")
                        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &swap_cmd])
                        .creation_flags(CREATE_NO_WINDOW)
                        .spawn();
                    std::process::exit(0);
                }
            }
        }
        self.update_msg =
            "Gagal mengunduh update otomatis. Coba gunakan tombol 'Buka Halaman Rilis'."
                .to_string();
    }

    fn delete_reg_value(hklm: &RegKey, path: &str, name: &str) {
        if let Ok(key) = hklm.open_subkey_with_flags(path, KEY_SET_VALUE) {
            let _ = key.delete_value(name);
        }
    }

    fn restore_defaults(&mut self) {
        self.add_log("[*] Mengembalikan Registry ke bawaan Windows...", false);
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        Self::delete_reg_value(&hklm, r"System\CurrentControlSet\Control\Print", "RpcAuthnLevelPrivacyEnabled");
        Self::delete_reg_value(&hklm, r"Software\Policies\Microsoft\Windows NT\Printers\PointAndPrint", "RestrictDriverInstallationToAdministrators");
        Self::delete_reg_value(&hklm, r"Software\Policies\Microsoft\Windows NT\Printers\RPC", "RpcUseNamedPipeProtocol");
        Self::delete_reg_value(&hklm, r"Software\Policies\Microsoft\Windows NT\Printers\RPC", "RpcAuthentication");
        Self::delete_reg_value(&hklm, r"SYSTEM\CurrentControlSet\Services\LanmanWorkstation\Parameters", "AllowInsecureGuestAuth");
        Self::delete_reg_value(&hklm, r"SYSTEM\CurrentControlSet\Services\LanmanWorkstation\Parameters", "RequireSecuritySignature");
        self.add_log("    -> OK: Nilai Registry perbaikan berhasil dihapus", false);
        self.restart_spooler_saja();
        self.rescan_status();
        self.add_log("[SELESAI] Pengaturan kembali ke bawaan Windows. Silakan restart PC.", false);
    }

    fn refresh_printers(&mut self) {
        self.printers.clear();
        let script = r#"Get-Printer | ForEach-Object { "$($_.Name)|$($_.DriverName)|$($_.PortName)|$($_.Shared)" }"#;
        let output = Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        match output {
            Ok(out) => {
                let text = String::from_utf8_lossy(&out.stdout);
                for line in text.lines() {
                    let parts: Vec<&str> = line.trim().split('|').collect();
                    if parts.len() >= 4 && !parts[0].is_empty() {
                        self.printers.push(PrinterInfo {
                            name: parts[0].to_string(),
                            driver: parts[1].to_string(),
                            port: parts[2].to_string(),
                            shared: if parts[3].eq_ignore_ascii_case("true") {
                                "Ya (Shared)".to_string()
                            } else {
                                "Tidak".to_string()
                            },
                        });
                    }
                }
                self.printer_status_msg = if self.printers.is_empty() {
                    "Tidak ada printer yang terdeteksi.".to_string()
                } else {
                    format!("{} printer ditemukan.", self.printers.len())
                };
            }
            Err(e) => {
                self.printer_status_msg = format!("Gagal membaca daftar printer: {}", e);
            }
        }
    }

    fn fix_0x11b(&mut self) {
        self.add_log("[*] Memperbaiki Error 0x0000011b (RPC Privacy)...", false);
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        match hklm.create_subkey(r"System\CurrentControlSet\Control\Print") {
            Ok((key, _)) => match key.set_value("RpcAuthnLevelPrivacyEnabled", &0u32) {
                Ok(_) => self.add_log("    -> OK: RpcAuthnLevelPrivacyEnabled = 0", false),
                Err(e) => self.add_log(format!("    -> GAGAL: {}", e), true),
            },
            Err(e) => self.add_log(format!("    -> GAGAL: {}", e), true),
        }
    }

    fn fix_0x709_dan_0x7c(&mut self) {
        self.add_log("[*] Memperbaiki Error 0x00000709 & 0x0000007c...", false);
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        if let Ok((key, _)) = hklm.create_subkey(r"Software\Policies\Microsoft\Windows NT\Printers\PointAndPrint") {
            match key.set_value("RestrictDriverInstallationToAdministrators", &0u32) {
                Ok(_) => self.add_log("    -> OK: RestrictDriverInstallationToAdministrators = 0", false),
                Err(e) => self.add_log(format!("    -> GAGAL PointAndPrint: {}", e), true),
            }
        }
        if let Ok((key, _)) = hklm.create_subkey(r"Software\Policies\Microsoft\Windows NT\Printers\RPC") {
            let _ = key.set_value("RpcUseNamedPipeProtocol", &1u32);
            let _ = key.set_value("RpcAuthentication", &0u32);
            self.add_log("    -> OK: RpcUseNamedPipeProtocol = 1 & RpcAuthentication = 0", false);
        }
    }

    fn fix_0xbcb_dan_firewall(&mut self) {
        self.add_log("[*] Mengaktifkan Guest Auth & Firewall Printer...", false);
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        if let Ok((key, _)) = hklm.create_subkey(r"SYSTEM\CurrentControlSet\Services\LanmanWorkstation\Parameters") {
            match key.set_value("AllowInsecureGuestAuth", &1u32) {
                Ok(_) => self.add_log("    -> OK: AllowInsecureGuestAuth = 1", false),
                Err(e) => self.add_log(format!("    -> GAGAL Guest Auth: {}", e), true),
            }
        }
        let _ = Command::new("netsh")
            .args(["advfirewall", "firewall", "set", "rule", "group=File and Printer Sharing", "new", "enable=Yes"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        self.add_log("    -> OK: Firewall 'File and Printer Sharing' aktif", false);
    }

    fn fix_sharing_folder(&mut self) {
        self.add_log("[*] Memperbaiki Sharing Folder (SMB & Network Discovery)...", false);
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        if let Ok((key, _)) = hklm.create_subkey(r"SYSTEM\CurrentControlSet\Services\LanmanWorkstation\Parameters") {
            let _ = key.set_value("AllowInsecureGuestAuth", &1u32);
            match key.set_value("RequireSecuritySignature", &0u32) {
                Ok(_) => self.add_log("    -> OK: RequireSecuritySignature = 0", false),
                Err(e) => self.add_log(format!("    -> GAGAL SMB Signing: {}", e), true),
            }
        }
        for group in ["File and Printer Sharing", "Network Discovery"] {
            let _ = Command::new("netsh")
                .args(["advfirewall", "firewall", "set", "rule", &format!("group={}", group), "new", "enable=Yes"])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        }
        for svc in ["FDResPub", "fdPHost", "LanmanServer", "LanmanWorkstation"] {
            let _ = Command::new("sc").args(["config", svc, "start=", "auto"]).creation_flags(CREATE_NO_WINDOW).output();
            let _ = Command::new("net").args(["start", svc]).creation_flags(CREATE_NO_WINDOW).output();
        }
        self.add_log("    -> OK: Firewall & layanan Network Discovery aktif", false);
    }

    fn reset_spooler(&mut self) {
        self.add_log("[*] Menghentikan Print Spooler & menghapus antrean macet...", false);
        let _ = Command::new("net").args(["stop", "spooler", "/y"]).creation_flags(CREATE_NO_WINDOW).output();
        if let Ok(entries) = fs::read_dir(Path::new(r"C:\Windows\System32\spool\PRINTERS")) {
            let mut count = 0;
            for entry in entries.flatten() {
                if fs::remove_file(entry.path()).is_ok() {
                    count += 1;
                }
            }
            self.add_log(format!("    -> OK: {} file antrean dihapus", count), false);
        }
        let _ = Command::new("net").args(["start", "spooler"]).creation_flags(CREATE_NO_WINDOW).output();
        self.add_log("    -> OK: Print Spooler berjalan kembali", false);
    }

    fn restart_spooler_saja(&mut self) {
        self.add_log("[*] Merestart Print Spooler...", false);
        let _ = Command::new("net").args(["stop", "spooler", "/y"]).creation_flags(CREATE_NO_WINDOW).output();
        let _ = Command::new("net").args(["start", "spooler"]).creation_flags(CREATE_NO_WINDOW).output();
        self.add_log("    -> OK: Print Spooler direstart", false);
    }
}

impl eframe::App for ApAiOApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.page == Page::Drivers {
            let is_checking = self
                .drivers_state
                .statuses
                .lock()
                .map(|m| m.values().any(|s| *s == LinkStatus::Checking))
                .unwrap_or(false);
            if is_checking {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
            if self.drivers_state.download_status.lock().unwrap().is_some() {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        }

        if self.page == Page::Tools {
            let scanning = *self.tools_state.is_scanning_net.lock().unwrap();
            if scanning {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        }

        egui::SidePanel::left("sidebar")
            .exact_width(220.0)
            .resizable(false)
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .fill(egui::Color32::from_rgb(24, 27, 33))
                    .inner_margin(egui::Margin::symmetric(14.0, 16.0)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("ApAiO")
                        .size(24.0)
                        .strong()
                        .color(egui::Color32::from_rgb(96, 165, 250)),
                );
                ui.label(
                    egui::RichText::new("Windows Utility Suite")
                        .size(11.5)
                        .color(egui::Color32::from_rgb(148, 163, 184)),
                );
                ui.add_space(14.0);
                ui.separator();
                ui.add_space(10.0);

                ui.label(
                    egui::RichText::new("MENU")
                        .size(10.0)
                        .color(egui::Color32::from_rgb(100, 116, 139)),
                );
                ui.add_space(4.0);

                let nav_btn = |ui: &mut egui::Ui, label: &str, active: bool| {
                    let text = if active {
                        egui::RichText::new(label).strong().color(egui::Color32::WHITE)
                    } else {
                        egui::RichText::new(label).color(egui::Color32::from_rgb(203, 213, 225))
                    };
                    let fill = if active {
                        egui::Color32::from_rgb(59, 130, 246)
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    ui.add_sized(
                        [ui.available_width(), 34.0],
                        egui::Button::new(text).fill(fill).stroke(egui::Stroke::NONE).rounding(8.0),
                    )
                };

                if nav_btn(ui, "Sharing & Jaringan", self.page == Page::Sharing).clicked() {
                    self.page = Page::Sharing;
                }
                if nav_btn(ui, &format!("Daftar Printer ({})", self.printers.len()), self.page == Page::Printers).clicked() {
                    self.page = Page::Printers;
                }
                if nav_btn(ui, "Reset Printer & Panduan", self.page == Page::ResetGuide).clicked() {
                    self.page = Page::ResetGuide;
                }
                if nav_btn(ui, "Download Driver", self.page == Page::Drivers).clicked() {
                    self.page = Page::Drivers;
                    if self.drivers_state.entries.is_empty() {
                        self.drivers_state.fetch_drivers();
                    }
                }
                if nav_btn(ui, "Alat Teknisi", self.page == Page::Tools).clicked() {
                    self.page = Page::Tools;
                    if !self.tools_state.license.scanned {
                        self.tools_state.check_windows_license();
                    }
                }
                if nav_btn(ui, "Startup Apps", self.page == Page::Startup).clicked() {
                    self.page = Page::Startup;
                    if self.startup_state.items.is_empty() {
                        self.startup_state.refresh();
                    }
                }
                if nav_btn(ui, "Diagnostik Hardware", self.page == Page::Hardware).clicked() {
                    self.page = Page::Hardware;
                    if !self.hardware.scanned {
                        self.hardware = HardwareReport::scan();
                    }
                }
                if nav_btn(ui, "Perawatan & Sistem", self.page == Page::Maintenance).clicked() {
                    self.page = Page::Maintenance;
                }
                if nav_btn(ui, "Log Perawatan", self.page == Page::MaintenanceLog).clicked() {
                    self.page = Page::MaintenanceLog;
                }
                if nav_btn(ui, "Update Aplikasi", self.page == Page::Updates).clicked() {
                    self.page = Page::Updates;
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.label(
                        egui::RichText::new(format!("v{}", APP_VERSION))
                            .size(11.0)
                            .color(egui::Color32::from_rgb(100, 116, 139)),
                    );
                    ui.separator();
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.style())
                    .fill(egui::Color32::from_rgb(18, 20, 24))
                    .inner_margin(egui::Margin::symmetric(22.0, 18.0)),
            )
            .show(ctx, |ui| match self.page {
                Page::Sharing => self.ui_sharing(ui),
                Page::Printers => self.ui_printers(ui),
                Page::ResetGuide => self.ui_reset_guide(ui),
                Page::Drivers => self.ui_drivers(ui),
                Page::Tools => self.ui_tools(ui),
                Page::Startup => self.ui_startup(ui),
                Page::Hardware => self.ui_hardware(ui),
                Page::Maintenance => self.ui_maintenance(ui),
                Page::MaintenanceLog => self.ui_maintenance_log(ui, ctx),
                Page::Updates => self.ui_updates(ui),
            });

        if self.show_restore_confirm {
            egui::Window::new("Konfirmasi Restore Default")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label("Hapus semua pengaturan Registry perbaikan dan kembalikan ke bawaan Windows?");
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("Ya, Kembalikan").color(egui::Color32::WHITE))
                                    .fill(egui::Color32::from_rgb(220, 38, 38)),
                            )
                            .clicked()
                        {
                            self.show_restore_confirm = false;
                            self.clear_logs();
                            self.restore_defaults();
                        }
                        if ui.button("Batal").clicked() {
                            self.show_restore_confirm = false;
                        }
                    });
                });
        }

        if self.show_restart_confirm {
            egui::Window::new("Konfirmasi Restart PC")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label("Pastikan semua pekerjaan sudah disimpan. Restart komputer sekarang?");
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("Ya, Restart Sekarang").color(egui::Color32::WHITE))
                                    .fill(egui::Color32::from_rgb(220, 38, 38)),
                            )
                            .clicked()
                        {
                            self.show_restart_confirm = false;
                            let _ = Command::new("shutdown")
                                .args(["/r", "/t", "3"])
                                .creation_flags(CREATE_NO_WINDOW)
                                .spawn();
                        }
                        if ui.button("Batal").clicked() {
                            self.show_restart_confirm = false;
                        }
                    });
                });
        }
    }
}

impl ApAiOApp {
    fn status_row(ui: &mut egui::Ui, label: &str, ok: bool) {
        ui.horizontal(|ui| {
            let (badge, color) = if ok {
                ("AMAN", egui::Color32::from_rgb(16, 185, 129))
            } else {
                ("PERLU FIX", egui::Color32::from_rgb(239, 68, 68))
            };
            ui.label(egui::RichText::new(badge).strong().color(color).size(11.0));
            ui.label(egui::RichText::new(label).size(12.5).color(egui::Color32::from_rgb(226, 232, 240)));
        });
    }

    fn card_frame(ui: &egui::Ui) -> egui::Frame {
        egui::Frame::group(ui.style())
            .fill(egui::Color32::from_rgb(30, 34, 42))
            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(44, 49, 60)))
            .rounding(10.0)
            .inner_margin(12.0)
    }

    fn ui_startup(&mut self, ui: &mut egui::Ui) {
        ui.heading("Manajemen Startup Apps");
        ui.label(
            egui::RichText::new("Nonaktifkan atau hapus aplikasi yang otomatis berjalan saat Windows menyala.")
                .color(egui::Color32::from_rgb(148, 163, 184)),
        );

        Self::card_frame(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                if ui.button("Muat Ulang Daftar").clicked() {
                    self.startup_state.refresh();
                }
                if ui.button("Buka Task Manager Startup").clicked() {
                    self.startup_state.open_taskmgr_startup();
                }
            });
            ui.label(
                egui::RichText::new(&self.startup_state.msg)
                    .size(12.0)
                    .color(egui::Color32::from_rgb(16, 185, 129)),
            );
        });

        let items = self.startup_state.items.clone();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for item in &items {
                Self::card_frame(ui).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(&item.name).strong().size(13.5));
                            ui.label(
                                egui::RichText::new(format!("[{}]  {}", item.scope, item.command))
                                    .size(11.0)
                                    .color(egui::Color32::from_rgb(148, 163, 184)),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("Hapus").color(egui::Color32::from_rgb(254, 202, 202)),
                                    )
                                    .fill(egui::Color32::from_rgb(80, 28, 32)),
                                )
                                .clicked()
                            {
                                self.startup_state.remove_item(item);
                            }
                        });
                    });
                });
            }
        });
    }

    fn ui_tools(&mut self, ui: &mut egui::Ui) {
        ui.heading("Alat Teknisi (Network, Backup & Lisensi)");
        ui.label(
            egui::RichText::new("Utilitas mandiri tanpa aplikasi pihak ketiga.")
                .color(egui::Color32::from_rgb(148, 163, 184)),
        );

        egui::ScrollArea::vertical().show(ui, |ui| {
            Self::card_frame(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Info Lisensi & Aktivasi Windows").strong().size(14.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Activation Settings").clicked() {
                            let _ = Command::new("cmd")
                                .args(["/C", "start", "ms-settings:activation"])
                                .creation_flags(CREATE_NO_WINDOW)
                                .spawn();
                        }
                        if ui.small_button("Cek Ulang").clicked() {
                            self.tools_state.check_windows_license();
                        }
                    });
                });
                let lic = &self.tools_state.license;
                ui.label(format!("Edisi: {}", lic.edition));
                ui.label(
                    egui::RichText::new(format!("Status: {}", lic.status)).color(
                        if lic.status.contains("AKTIF") {
                            egui::Color32::from_rgb(16, 185, 129)
                        } else {
                            egui::Color32::from_rgb(245, 158, 11)
                        },
                    ),
                );
                ui.label(format!("OEM Key BIOS: {}", lic.oem_key));
            });

            Self::card_frame(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(egui::RichText::new("Backup & Restore Driver Printer").strong().size(14.0));
                ui.horizontal(|ui| {
                    ui.label("Folder:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.tools_state.backup_folder)
                            .desired_width(380.0),
                    );
                    if ui.button("Buka").clicked() {
                        self.tools_state.open_backup_folder();
                    }
                });
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("Backup Semua Driver").color(egui::Color32::WHITE))
                                .fill(egui::Color32::from_rgb(59, 130, 246)),
                        )
                        .clicked()
                    {
                        self.tools_state.backup_drivers();
                    }
                    if ui.button("Restore Driver dari Folder").clicked() {
                        self.tools_state.restore_drivers();
                    }
                });
                ui.label(
                    egui::RichText::new(&self.tools_state.driver_msg)
                        .size(12.0)
                        .color(egui::Color32::from_rgb(16, 185, 129)),
                );
            });

            Self::card_frame(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(egui::RichText::new("Scanner IP Printer & Sharing (LAN)").strong().size(14.0));
                let is_scanning = *self.tools_state.is_scanning_net.lock().unwrap();
                ui.horizontal(|ui| {
                    ui.label("Subnet:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.tools_state.subnet_prefix)
                            .desired_width(120.0),
                    );
                    ui.label(".1 - .254");
                    if ui
                        .add_enabled(
                            !is_scanning,
                            egui::Button::new(if is_scanning {
                                "Sedang Memindai..."
                            } else {
                                "Mulai Scan Jaringan"
                            }),
                        )
                        .clicked()
                    {
                        self.tools_state.start_network_scan();
                    }
                });
                ui.label(
                    egui::RichText::new(&self.tools_state.net_msg)
                        .size(12.0)
                        .color(egui::Color32::from_rgb(148, 163, 184)),
                );

                let devices = self.tools_state.devices.lock().unwrap().clone();
                if !devices.is_empty() {
                    ui.add_space(4.0);
                    for d in devices {
                        ui.horizontal(|ui| {
                            ui.strong(&d.ip);
                            if d.port_9100 {
                                ui.colored_label(egui::Color32::from_rgb(16, 185, 129), "[9100 Printer]");
                            }
                            if d.port_445 {
                                ui.colored_label(egui::Color32::from_rgb(96, 165, 250), "[445 Sharing]");
                            }
                            if d.port_80 {
                                if ui.small_button("Web Admin").clicked() {
                                    let url = format!("http://{}", d.ip);
                                    let _ = Command::new("cmd")
                                        .args(["/C", "start", "", &url])
                                        .creation_flags(CREATE_NO_WINDOW)
                                        .spawn();
                                }
                            }
                            if d.port_445 {
                                if ui.small_button("Buka Sharing").clicked() {
                                    let path = format!(r"\\{}", d.ip);
                                    let _ = Command::new("explorer").arg(path).spawn();
                                }
                            }
                        });
                    }
                }
            });
        });
    }

    fn ui_drivers(&mut self, ui: &mut egui::Ui) {
        ui.heading("Download Driver Printer Official");
        ui.label(
            egui::RichText::new("Daftar diambil langsung dari drivers.json di GitHub dengan deteksi status ONLINE / OFFLINE.")
                .color(egui::Color32::from_rgb(148, 163, 184)),
        );
        ui.add_space(6.0);

        Self::card_frame(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                if ui.button("Muat Ulang Daftar").clicked() {
                    self.drivers_state.fetch_drivers();
                }
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new("Cek Status Semua Link").color(egui::Color32::WHITE))
                            .fill(egui::Color32::from_rgb(59, 130, 246)),
                    )
                    .clicked()
                {
                    self.drivers_state.check_all_links();
                }
                ui.add_space(8.0);
                ui.label("Cari:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.drivers_state.search_query)
                        .hint_text("Contoh: L3210, G2010...")
                        .desired_width(180.0),
                );
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                for brand in ["Semua", "Epson", "Canon", "HP", "Brother"] {
                    if ui
                        .selectable_label(self.drivers_state.selected_brand == brand, brand)
                        .clicked()
                    {
                        self.drivers_state.selected_brand = brand.to_string();
                    }
                }
            });

            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(&self.drivers_state.status_msg)
                    .size(12.0)
                    .color(egui::Color32::from_rgb(16, 185, 129)),
            );
            ui.label(
                egui::RichText::new(format!("OS Terdeteksi: Windows {}", self.drivers_state.os_arch))
                    .size(11.5)
                    .color(egui::Color32::from_rgb(96, 165, 250)),
            );
            if let Some(dl_msg) = self.drivers_state.download_status.lock().unwrap().clone() {
                ui.label(
                    egui::RichText::new(dl_msg)
                        .size(12.0)
                        .strong()
                        .color(egui::Color32::from_rgb(245, 158, 11)),
                );
            }
        });

        let query = self.drivers_state.search_query.to_lowercase();
        let brand_filter = self.drivers_state.selected_brand.clone();
        let statuses = self.drivers_state.statuses.lock().unwrap().clone();
        let entries = self.drivers_state.entries.clone();

        egui::ScrollArea::vertical().show(ui, |ui| {
            if entries.is_empty() {
                ui.label(
                    egui::RichText::new("Daftar driver kosong. Pastikan file drivers.json sudah ada di repository GitHub lalu klik 'Muat Ulang Daftar'.")
                        .color(egui::Color32::from_rgb(148, 163, 184)),
                );
                return;
            }

            let mut shown = 0usize;
            for entry in &entries {
                if brand_filter != "Semua" && !entry.brand.eq_ignore_ascii_case(&brand_filter) {
                    continue;
                }
                if !query.is_empty() && !entry.model.to_lowercase().contains(&query) {
                    continue;
                }
                shown += 1;

                Self::card_frame(ui).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                match statuses.get(&entry.url).unwrap_or(&LinkStatus::Unknown) {
                                    LinkStatus::Online => {
                                        ui.label(
                                            egui::RichText::new("● ONLINE")
                                                .strong()
                                                .size(11.0)
                                                .color(egui::Color32::from_rgb(16, 185, 129)),
                                        );
                                    }
                                    LinkStatus::Offline(reason) => {
                                        ui.label(
                                            egui::RichText::new(format!("● OFFLINE ({})", reason))
                                                .strong()
                                                .size(11.0)
                                                .color(egui::Color32::from_rgb(239, 68, 68)),
                                        );
                                    }
                                    LinkStatus::Checking => {
                                        ui.label(
                                            egui::RichText::new("● CEK...")
                                                .strong()
                                                .size(11.0)
                                                .color(egui::Color32::from_rgb(245, 158, 11)),
                                        );
                                    }
                                    LinkStatus::Unknown => {
                                        ui.label(
                                            egui::RichText::new("● BELUM DICEK")
                                                .strong()
                                                .size(11.0)
                                                .color(egui::Color32::from_rgb(100, 116, 139)),
                                        );
                                    }
                                }
                                ui.label(egui::RichText::new(&entry.model).strong().size(14.0));
                            });
                            ui.label(
                                egui::RichText::new(format!(
                                    "Merek: {}  |  Arsitektur: {}  |  Tipe: {}",
                                    entry.brand,
                                    entry.arch,
                                    if entry.link_type == "direct" {
                                        "Direct Installer (.exe)"
                                    } else {
                                        "Halaman Resmi"
                                    }
                                ))
                                .size(11.5)
                                .color(egui::Color32::from_rgb(148, 163, 184)),
                            );
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if entry.link_type == "direct" {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("Download & Install")
                                                .color(egui::Color32::WHITE),
                                        )
                                        .fill(egui::Color32::from_rgb(59, 130, 246)),
                                    )
                                    .clicked()
                                {
                                    self.drivers_state.download_and_run(&entry.model, &entry.url);
                                }
                            } else if ui.button("Buka Halaman Resmi").clicked() {
                                self.drivers_state.open_in_browser(&entry.url);
                            }
                        });
                    });
                });
            }

            if shown == 0 {
                ui.label(
                    egui::RichText::new("Tidak ada driver yang cocok dengan pencarian / filter merek.")
                        .color(egui::Color32::from_rgb(148, 163, 184)),
                );
            }
        });
    }

    fn ui_sharing(&mut self, ui: &mut egui::Ui) {
        ui.heading("Sharing Printer & Folder");
        ui.label(
            egui::RichText::new("Deteksi otomatis dan perbaikan error Windows 10 <-> Windows 11")
                .color(egui::Color32::from_rgb(148, 163, 184)),
        );
        ui.add_space(6.0);

        Self::card_frame(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (title, color) = if self.status.all_ok() {
                    ("Status Sistem: Semua Aman", egui::Color32::from_rgb(16, 185, 129))
                } else {
                    ("Status Sistem: Ada Pengaturan Belum Diperbaiki", egui::Color32::from_rgb(245, 158, 11))
                };
                ui.label(egui::RichText::new(title).strong().color(color));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Cek Ulang Status").clicked() {
                        self.rescan_status();
                        self.add_log("[*] Status sistem dipindai ulang.", false);
                    }
                });
            });
            ui.add_space(4.0);
            Self::status_row(ui, "Printer: Error 0x0000011b (RPC Privacy Level = 0)", self.status.fix_11b_ok);
            Self::status_row(ui, "Printer: Error 0x00000709 (Point & Print Non-Admin)", self.status.fix_709_ok);
            Self::status_row(ui, "Printer: Error 0x0000007c (RPC over Named Pipes)", self.status.fix_rpc_pipe_ok);
            Self::status_row(ui, "Printer & Folder: Error 0x00000bcb (Guest Auth)", self.status.fix_guest_auth_ok);
            Self::status_row(ui, "Folder: SMB Client Signing Opsional (Win 11 24H2+)", self.status.fix_smb_signing_ok);
            Self::status_row(ui, "Folder: Layanan Network Discovery (FDResPub)", self.status.fix_discovery_ok);
        });

        let btn_all = egui::Button::new(
            egui::RichText::new("FIX SEMUA (PRINTER + FOLDER SHARING)")
                .size(14.0)
                .strong()
                .color(egui::Color32::WHITE),
        )
        .fill(egui::Color32::from_rgb(59, 130, 246))
        .rounding(8.0)
        .min_size(egui::vec2(ui.available_width(), 42.0));

        if ui.add(btn_all).clicked() {
            self.clear_logs();
            self.fix_0x11b();
            self.fix_0x709_dan_0x7c();
            self.fix_0xbcb_dan_firewall();
            self.fix_sharing_folder();
            self.reset_spooler();
            self.rescan_status();
            self.add_log("[SELESAI] Semua perbaikan diterapkan! Restart PC jika perlu.", false);
        }

        ui.columns(2, |cols| {
            if cols[0].add_sized([cols[0].available_width(), 34.0], egui::Button::new("Fix 0x0000011b (RPC)")).clicked() {
                self.clear_logs();
                self.fix_0x11b();
                self.restart_spooler_saja();
                self.rescan_status();
            }
            if cols[1].add_sized([cols[1].available_width(), 34.0], egui::Button::new("Fix 0x00000709 / 0x07c")).clicked() {
                self.clear_logs();
                self.fix_0x709_dan_0x7c();
                self.restart_spooler_saja();
                self.rescan_status();
            }
        });
        ui.columns(2, |cols| {
            if cols[0].add_sized([cols[0].available_width(), 34.0], egui::Button::new("Fix 0x00000bcb (Guest Auth)")).clicked() {
                self.clear_logs();
                self.fix_0xbcb_dan_firewall();
                self.restart_spooler_saja();
                self.rescan_status();
            }
            if cols[1].add_sized([cols[1].available_width(), 34.0], egui::Button::new("Reset Print Spooler")).clicked() {
                self.clear_logs();
                self.reset_spooler();
            }
        });
        ui.columns(2, |cols| {
            if cols[0].add_sized([cols[0].available_width(), 34.0], egui::Button::new("Fix Sharing Folder (SMB)")).clicked() {
                self.clear_logs();
                self.fix_sharing_folder();
                self.rescan_status();
            }
            if cols[1]
                .add_sized(
                    [cols[1].available_width(), 34.0],
                    egui::Button::new(egui::RichText::new("Restore Default").color(egui::Color32::from_rgb(254, 202, 202)))
                        .fill(egui::Color32::from_rgb(80, 28, 32)),
                )
                .clicked()
            {
                self.show_restore_confirm = true;
            }
        });

        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Log Status").strong().color(egui::Color32::from_rgb(148, 163, 184)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Bersihkan").clicked() {
                    self.clear_logs();
                }
            });
        });

        egui::Frame::group(ui.style())
            .fill(egui::Color32::from_rgb(14, 16, 20))
            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(44, 49, 60)))
            .rounding(8.0)
            .inner_margin(10.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(150.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        for (line, is_err) in &self.logs {
                            let color = if *is_err {
                                egui::Color32::from_rgb(239, 68, 68)
                            } else if line.contains("-> OK") || line.contains("[SELESAI]") {
                                egui::Color32::from_rgb(16, 185, 129)
                            } else {
                                egui::Color32::from_rgb(203, 213, 225)
                            };
                            ui.label(egui::RichText::new(line).monospace().size(12.0).color(color));
                        }
                    });
            });
    }

    fn ui_printers(&mut self, ui: &mut egui::Ui) {
        ui.heading("Daftar Printer Terpasang");
        ui.horizontal(|ui| {
            if ui.button("Segarkan Daftar").clicked() {
                self.refresh_printers();
            }
            if ui.button("Reset Antrean & Spooler").clicked() {
                self.full_reset_printer_spooler();
            }
            if ui.button("Buka Devices & Printers").clicked() {
                let _ = Command::new("control").arg("printers").spawn();
            }
        });
        ui.label(
            egui::RichText::new(&self.printer_status_msg)
                .color(egui::Color32::from_rgb(16, 185, 129))
                .size(12.0),
        );

        egui::ScrollArea::vertical().show(ui, |ui| {
            if self.printers.is_empty() {
                ui.label(egui::RichText::new("Belum ada printer yang terdeteksi.").color(egui::Color32::from_rgb(148, 163, 184)));
            } else {
                for p in self.printers.clone() {
                    Self::card_frame(ui).show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new(&p.name).strong().size(14.0));
                                ui.label(
                                    egui::RichText::new(format!("Driver: {}  |  Port: {}  |  Shared: {}", p.driver, p.port, p.shared))
                                        .size(12.0)
                                        .color(egui::Color32::from_rgb(148, 163, 184)),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(egui::RichText::new("Hapus").color(egui::Color32::from_rgb(254, 202, 202)))
                                            .fill(egui::Color32::from_rgb(80, 28, 32)),
                                    )
                                    .clicked()
                                {
                                    self.remove_printer(&p.name);
                                }
                                if ui.button("Test Print").clicked() {
                                    if Self::test_print(&p.name) {
                                        self.printer_status_msg = format!("Perintah Test Print dikirim ke '{}'.", p.name);
                                    } else {
                                        self.printer_status_msg = format!("Gagal mengirim Test Print ke '{}'.", p.name);
                                    }
                                }
                            });
                        });
                    });
                }
            }
        });
    }

    fn ui_reset_guide(&mut self, ui: &mut egui::Ui) {
        ui.heading("ApAiO Native Printer Resetter");
        ui.label(
            egui::RichText::new("Engine bawaan ApAiO (Win32 RAW USB API) — 100% tanpa aplikasi luar.")
                .color(egui::Color32::from_rgb(148, 163, 184)),
        );

        Self::card_frame(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(egui::RichText::new("1. Pilih Target Printer").strong());
            if self.printers.is_empty() {
                ui.label(
                    egui::RichText::new("Tidak ada printer terdeteksi. Hubungkan USB & klik Segarkan.")
                        .color(egui::Color32::from_rgb(245, 158, 11)),
                );
                if ui.button("Segarkan Daftar Printer").clicked() {
                    self.refresh_printers();
                }
            } else {
                if self.selected_printer_idx >= self.printers.len() {
                    self.selected_printer_idx = 0;
                }
                let current_name = self.printers[self.selected_printer_idx].name.clone();
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_source("resetter_printer_pick")
                        .width(360.0)
                        .selected_text(&current_name)
                        .show_ui(ui, |ui| {
                            for (idx, p) in self.printers.iter().enumerate() {
                                ui.selectable_value(
                                    &mut self.selected_printer_idx,
                                    idx,
                                    format!("{} ({})", p.name, p.port),
                                );
                            }
                        });
                    if ui.button("Segarkan").clicked() {
                        self.refresh_printers();
                    }
                });
            }
        });

        ui.label(egui::RichText::new("2. Eksekusi Perintah Langsung").strong());

        let selected_name = self
            .printers
            .get(self.selected_printer_idx)
            .map(|p| p.name.clone());

        ui.columns(2, |cols| {
            if cols[0]
                .add_sized([cols[0].available_width(), 38.0], egui::Button::new("Tes Koneksi USB RAW"))
                .clicked()
            {
                if let Some(ref name) = selected_name {
                    match resetter::cmd_test_usb_raw(name) {
                        Ok(msg) => self.reset_guide_msg = msg,
                        Err(e) => self.reset_guide_msg = format!("ERROR: {}", e),
                    }
                } else {
                    self.reset_guide_msg = "Pilih printer terlebih dahulu.".to_string();
                }
            }
            if cols[1]
                .add_sized([cols[1].available_width(), 38.0], egui::Button::new("Reset Total Antrean & Spooler"))
                .clicked()
            {
                self.full_reset_printer_spooler();
            }
        });

        ui.columns(3, |cols| {
            if cols[0]
                .add_sized([cols[0].available_width(), 40.0], egui::Button::new("Epson: Soft Reset\n(ESC/P Initialize)"))
                .clicked()
            {
                if let Some(ref name) = selected_name {
                    match resetter::cmd_epson_soft_reset(name) {
                        Ok(msg) => self.reset_guide_msg = msg,
                        Err(e) => self.reset_guide_msg = format!("ERROR: {}", e),
                    }
                }
            }
            if cols[1]
                .add_sized([cols[1].available_width(), 40.0], egui::Button::new("Epson: Head Cleaning\n(Via USB RAW)"))
                .clicked()
            {
                if let Some(ref name) = selected_name {
                    match resetter::cmd_epson_head_clean(name) {
                        Ok(msg) => self.reset_guide_msg = msg,
                        Err(e) => self.reset_guide_msg = format!("ERROR: {}", e),
                    }
                }
            }
            if cols[2]
                .add_sized([cols[2].available_width(), 40.0], egui::Button::new("Universal Reset\n(Canon/HP/Brother)"))
                .clicked()
            {
                if let Some(ref name) = selected_name {
                    match resetter::cmd_universal_pjl_reset(name) {
                        Ok(msg) => self.reset_guide_msg = msg,
                        Err(e) => self.reset_guide_msg = format!("ERROR: {}", e),
                    }
                }
            }
        });

        egui::Frame::group(ui.style())
            .fill(egui::Color32::from_rgb(14, 16, 20))
            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(44, 49, 60)))
            .rounding(8.0)
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let color = if self.reset_guide_msg.starts_with("ERROR") {
                    egui::Color32::from_rgb(239, 68, 68)
                } else {
                    egui::Color32::from_rgb(16, 185, 129)
                };
                ui.label(egui::RichText::new(&self.reset_guide_msg).monospace().size(12.0).color(color));
            });

        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.selected_brand, PrinterBrand::Epson, "Epson (L-Series)");
            ui.selectable_value(&mut self.selected_brand, PrinterBrand::Canon, "Canon (G / IP / MP)");
            ui.selectable_value(&mut self.selected_brand, PrinterBrand::HpBrother, "HP & Brother");
        });
        ui.separator();

        egui::ScrollArea::vertical().show(ui, |ui| {
            Self::card_frame(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                match self.selected_brand {
                    PrinterBrand::Epson => {
                        ui.label(egui::RichText::new("Catatan Epson L110 / L120 / L310 / L3110 / L3210:").strong());
                        ui.label("• Gunakan tombol 'Epson: Soft Reset' atau 'Head Cleaning' di atas untuk perintah langsung.");
                        ui.label("• Untuk reset penuh Waste Ink Pad Counter (EEPROM), tiap seri butuh kode alamat & key autentikasi khusus saat printer terhubung USB.");
                    }
                    PrinterBrand::Canon => {
                        ui.label(egui::RichText::new("Masuk Service Mode Canon (IP2770 / MP237 / G1010 / G2010 / G3010):").strong());
                        ui.label("1. Matikan printer (kabel listrik tetap tercolok).");
                        ui.label("2. Tahan tombol STOP/RESET, lalu tekan & tahan tombol POWER.");
                        ui.label("3. Lepas STOP/RESET (POWER tetap ditahan), lalu tekan STOP/RESET 5x.");
                        ui.label("4. Lepas POWER — lampu hijau akan menyala diam (Service Mode aktif).");
                    }
                    PrinterBrand::HpBrother => {
                        ui.label(egui::RichText::new("HP Cold Reset & Brother Maintenance Mode:").strong());
                        ui.label("• HP: Cabut kabel power saat menyala -> tunggu 60 detik -> tahan POWER 15 detik -> colok kembali.");
                        ui.label("• Brother DCP-T/MFC-T: Masuk Maintenance Mode -> ketik '80' -> cari 'PURGE' -> ketik '2783' -> ketik '99' untuk restart.");
                    }
                }
            });
        });
    }

    fn ui_hardware(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Diagnostik Hardware");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Pindai Ulang").clicked() {
                    self.hardware = HardwareReport::scan();
                }
                if ui.button("Device Manager").clicked() {
                    let _ = Command::new("cmd")
                        .args(["/C", "start", "devmgmt.msc"])
                        .creation_flags(CREATE_NO_WINDOW)
                        .spawn();
                }
            });
        });
        ui.label(egui::RichText::new(&self.hardware.status_msg).color(egui::Color32::from_rgb(148, 163, 184)).size(12.0));

        egui::ScrollArea::vertical().show(ui, |ui| {
            Self::card_frame(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(egui::RichText::new("Ringkasan Total Kapasitas").strong().size(14.0));
                let total_tb = self.hardware.total_disk_gb as f32 / 1000.0;
                let storage = summarize_storage(
                    self.hardware
                        .volumes
                        .iter()
                        .map(|volume| (volume.total_bytes, volume.free_bytes)),
                );
                let gib = |bytes: u64| bytes as f64 / (1024.0 * 1024.0 * 1024.0);

                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("Total RAM terpasang: {} GB", self.hardware.total_ram_gb))
                            .strong()
                            .color(egui::Color32::from_rgb(96, 165, 250)),
                    );
                    ui.label("   •   ");
                    ui.label(
                        egui::RichText::new(format!(
                            "Total disk fisik: {} GB (~{:.2} TB)",
                            self.hardware.total_disk_gb, total_tb
                        ))
                        .strong()
                        .color(egui::Color32::from_rgb(96, 165, 250)),
                    );
                });

                ui.separator();
                ui.label(egui::RichText::new("Penggunaan RAM saat ini").strong());
                if let Some(memory) = self.hardware.memory_usage {
                    ui.add(
                        egui::ProgressBar::new(memory.used_fraction().clamp(0.0, 1.0))
                            .desired_width(ui.available_width())
                            .text(format!("{:.0}% terpakai", memory.used_fraction() * 100.0)),
                    );
                    ui.label(format!(
                        "Terpakai {:.1} / {:.1} GB  |  Tersedia {:.1} GB",
                        gib(memory.used_bytes),
                        gib(memory.total_bytes),
                        gib(memory.available_bytes)
                    ));
                } else {
                    ui.label("Data penggunaan RAM tidak tersedia.");
                }

                ui.add_space(6.0);
                ui.label(egui::RichText::new("Ruang seluruh partisi lokal").strong());
                if storage.total_bytes > 0 {
                    ui.add(
                        egui::ProgressBar::new(storage.used_fraction().clamp(0.0, 1.0))
                            .desired_width(ui.available_width())
                            .text(format!("{:.0}% terpakai", storage.used_fraction() * 100.0)),
                    );
                    ui.label(format!(
                        "Terpakai {:.1} / {:.1} GB  |  Tersisa {:.1} GB",
                        gib(storage.used_bytes),
                        gib(storage.total_bytes),
                        gib(storage.free_bytes)
                    ));
                } else {
                    ui.label("Data ruang partisi tidak tersedia.");
                }
            });

            Self::card_frame(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(egui::RichText::new("Prosesor & Motherboard").strong().size(14.0));
                ui.label(format!("CPU: {}", if self.hardware.cpu_name.is_empty() { "-" } else { &self.hardware.cpu_name }));
                ui.label(format!("Motherboard: {}", if self.hardware.mobo_info.is_empty() { "-" } else { &self.hardware.mobo_info }));
            });

            Self::card_frame(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(egui::RichText::new("Ruang Drive / Partisi").strong().size(14.0));
                if self.hardware.volumes.is_empty() {
                    ui.label(egui::RichText::new("Data partisi tidak tersedia.").color(egui::Color32::from_rgb(148, 163, 184)));
                } else {
                    for v in &self.hardware.volumes {
                        let total_gb = v.total_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
                        let free_gb = v.free_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
                        let used_gb = total_gb - free_gb;
                        let pct = if total_gb > 0.0 {
                            (used_gb / total_gb) * 100.0
                        } else {
                            0.0
                        };
                        ui.label(format!(
                            "• Drive {} — Terpakai {:.1} GB / Total {:.1} GB ({:.0}%)  |  Kosong: {:.1} GB",
                            v.letter, used_gb, total_gb, pct, free_gb
                        ));
                    }
                }
            });

            Self::card_frame(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(egui::RichText::new("Kesehatan Penyimpanan (SSD / HDD)").strong().size(14.0));
                if self.hardware.disks.is_empty() {
                    ui.label(egui::RichText::new("Tidak ada disk terdeteksi.").color(egui::Color32::from_rgb(148, 163, 184)));
                } else {
                    for d in &self.hardware.disks {
                        ui.horizontal(|ui| {
                            let (badge, color) = if d.health.eq_ignore_ascii_case("Healthy") {
                                ("HEALTHY", egui::Color32::from_rgb(16, 185, 129))
                            } else {
                                ("PERINGATAN", egui::Color32::from_rgb(239, 68, 68))
                            };
                            ui.label(egui::RichText::new(badge).strong().color(color).size(11.0));
                            ui.label(format!("{}  |  {}  |  {} GB", d.model, d.media_type, d.size_gb));
                        });
                    }
                }
            });

            Self::card_frame(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    egui::RichText::new(format!(
                        "Memori RAM ({} keping, Total {} GB)",
                        self.hardware.ram_sticks.len(),
                        self.hardware.total_ram_gb
                    ))
                    .strong()
                    .size(14.0),
                );
                if self.hardware.ram_sticks.is_empty() {
                    ui.label(egui::RichText::new("Data RAM tidak tersedia.").color(egui::Color32::from_rgb(148, 163, 184)));
                } else {
                    for r in &self.hardware.ram_sticks {
                        ui.label(format!("• {} — {} GB @ {} ({})", r.slot, r.capacity_gb, r.speed_mhz, r.manufacturer));
                    }
                }
            });

            Self::card_frame(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(egui::RichText::new("Deteksi Driver Bermasalah").strong().size(14.0));
                if self.hardware.driver_issues.is_empty() {
                    ui.label(
                        egui::RichText::new("AMAN — Tidak ada driver dengan status Error di Device Manager.")
                            .color(egui::Color32::from_rgb(16, 185, 129)),
                    );
                } else {
                    for issue in &self.hardware.driver_issues {
                        ui.label(egui::RichText::new(format!("ERROR: {}", issue)).color(egui::Color32::from_rgb(239, 68, 68)));
                    }
                }
            });

            Self::card_frame(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Kesehatan Baterai (Laptop)").strong().size(14.0));
                    if self.hardware.battery.present {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Buka Laporan HTML").clicked() {
                                Self::open_battery_report_html();
                            }
                        });
                    }
                });

                if !self.hardware.battery.present {
                    ui.label(egui::RichText::new("Tidak ada baterai terdeteksi (PC Desktop).").color(egui::Color32::from_rgb(148, 163, 184)));
                } else {
                    let b = &self.hardware.battery;
                    if b.health_pct > 0.0 {
                        let (badge, color) = if b.health_pct >= 80.0 {
                            ("SEHAT", egui::Color32::from_rgb(16, 185, 129))
                        } else if b.health_pct >= 60.0 {
                            ("MULAI MENURUN", egui::Color32::from_rgb(245, 158, 11))
                        } else {
                            ("PERLU GANTI", egui::Color32::from_rgb(239, 68, 68))
                        };
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(badge).strong().color(color));
                            ui.label(egui::RichText::new(format!("Battery Health: {:.1}%", b.health_pct)).strong());
                        });
                        ui.label(format!("Kapasitas Penuh: {} mWh  |  Kapasitas Pabrik: {} mWh", b.full_mwh, b.design_mwh));
                        ui.label(format!("Cycle Count: {} siklus", b.cycle_count));
                    } else {
                        ui.label(
                            egui::RichText::new("Baterai terdeteksi, namun data kapasitas WMI tidak tersedia. Klik 'Buka Laporan HTML' untuk detail.")
                                .color(egui::Color32::from_rgb(148, 163, 184)),
                        );
                    }
                }
            });
        });
    }

    fn chrono_like_timestamp() -> String {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("{now}")
    }

    fn save_maintenance_log(&mut self) -> Result<(), String> {
        let record = LogRecord {
            timestamp: Self::chrono_like_timestamp(),
            action: self.log_action.clone(),
            printer: self.log_printer.trim().to_string(),
            result: self.log_result.trim().to_string(),
            note: self.log_note.trim().to_string(),
        };
        self.maintenance_log.push(record);
        save_log(&self.maintenance_log)
    }

    fn ui_maintenance(&mut self, ui: &mut egui::Ui) {
        ui.heading("Perawatan & Sistem");
        ui.label(egui::RichText::new("Pembersih cepat, perbaikan jaringan, dan pintasan Windows.").color(egui::Color32::from_rgb(148, 163, 184)));

        Self::card_frame(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(egui::RichText::new("Status").strong().color(egui::Color32::from_rgb(148, 163, 184)));
            ui.label(egui::RichText::new(&self.maint_msg).color(egui::Color32::from_rgb(16, 185, 129)));
        });

        ui.columns(2, |cols| {
            if cols[0].add_sized([cols[0].available_width(), 42.0], egui::Button::new("Bersihkan Sampah\n(Temp & Recycle Bin)")).clicked() {
                self.clean_temp_files();
            }
            if cols[1].add_sized([cols[1].available_width(), 42.0], egui::Button::new("Flush DNS &\nReset Winsock Jaringan")).clicked() {
                self.flush_dns_reset_net();
            }
        });

        ui.columns(2, |cols| {
            if cols[0].add_sized([cols[0].available_width(), 42.0], egui::Button::new("Cek Sistem Windows\n(SFC /scannow)")).clicked() {
                let _ = Command::new("cmd").args(["/C", "start", "cmd", "/k", "sfc /scannow"]).spawn();
                self.maint_msg = "Jendela SFC /scannow dibuka. Tunggu hingga 100% selesai.".to_string();
            }
            if cols[1].add_sized([cols[1].available_width(), 42.0], egui::Button::new("Perbaiki Image Windows\n(DISM RestoreHealth)")).clicked() {
                let _ = Command::new("cmd").args(["/C", "start", "cmd", "/k", "DISM /Online /Cleanup-Image /RestoreHealth"]).spawn();
                self.maint_msg = "Jendela DISM RestoreHealth dibuka.".to_string();
            }
        });

        ui.columns(2, |cols| {
            if cols[0].add_sized([cols[0].available_width(), 42.0], egui::Button::new("Reset Cache\nWindows Update")).clicked() {
                self.reset_windows_update();
            }
            if cols[1].add_sized([cols[1].available_width(), 42.0], egui::Button::new("Kembalikan IP & DNS\nke Otomatis (DHCP)")).clicked() {
                self.reset_dhcp_ip();
            }
        });

        ui.add_space(6.0);
        ui.label(egui::RichText::new("Pintasan Cepat Windows").strong());

        ui.columns(4, |cols| {
            if cols[0].add_sized([cols[0].available_width(), 34.0], egui::Button::new("Task Manager")).clicked() {
                let _ = Command::new("taskmgr").spawn();
            }
            if cols[1].add_sized([cols[1].available_width(), 34.0], egui::Button::new("Services")).clicked() {
                let _ = Command::new("cmd").args(["/C", "start", "services.msc"]).creation_flags(CREATE_NO_WINDOW).spawn();
            }
            if cols[2].add_sized([cols[2].available_width(), 34.0], egui::Button::new("Control Panel")).clicked() {
                let _ = Command::new("control").spawn();
            }
            if cols[3].add_sized([cols[3].available_width(), 34.0], egui::Button::new("System Info")).clicked() {
                let _ = Command::new("msinfo32").spawn();
            }
        });

        ui.add_space(6.0);
        let btn_restart = egui::Button::new(
            egui::RichText::new("Restart Komputer Sekarang").color(egui::Color32::from_rgb(254, 202, 202)).strong(),
        )
        .fill(egui::Color32::from_rgb(80, 28, 32))
        .min_size(egui::vec2(ui.available_width(), 38.0));

        if ui.add(btn_restart).clicked() {
            self.show_restart_confirm = true;
        }
    }

    fn ui_maintenance_log(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.heading("Log Perawatan");
        ui.label(
            egui::RichText::new("Catat aksi perawatan tanpa perlu printer aktif, supaya riwayatnya tetap ada.")
                .color(egui::Color32::from_rgb(148, 163, 184)),
        );

        egui::ScrollArea::vertical().show(ui, |ui| {
            Self::card_frame(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(egui::RichText::new("Catat Aksi Baru").strong().size(14.0));

                ui.horizontal(|ui| {
                    ui.label("Aksi:");
                    egui::ComboBox::from_id_source("log_action_combo")
                        .width(220.0)
                        .selected_text(self.log_action.label())
                        .show_ui(ui, |ui| {
                            for action in [
                                LogAction::Reset,
                                LogAction::HeadCleaning,
                                LogAction::SpoolerReset,
                                LogAction::FirmwareUpdate,
                                LogAction::Other,
                            ] {
                                ui.selectable_value(&mut self.log_action, action, action.label());
                            }
                        });
                    ui.label("Hasil:");
                    egui::ComboBox::from_id_source("log_result_combo")
                        .width(160.0)
                        .selected_text(&self.log_result)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.log_result, "Berhasil".to_string(), "Berhasil");
                            ui.selectable_value(&mut self.log_result, "Perlu Tindakan".to_string(), "Perlu Tindakan");
                            ui.selectable_value(&mut self.log_result, "Gagal".to_string(), "Gagal");
                        });
                });

                ui.add_space(6.0);
                ui.label("Printer (opsional):");
                ui.text_edit_singleline(&mut self.log_printer);
                ui.add_space(4.0);
                ui.label("Catatan:");
                ui.text_edit_multiline(&mut self.log_note);
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("Simpan Log").strong())
                                .fill(egui::Color32::from_rgb(37, 99, 235)),
                        )
                        .clicked()
                    {
                        match self.save_maintenance_log() {
                            Ok(()) => self.add_log("Log perawatan disimpan.", false),
                            Err(err) => self.add_log(err, true),
                        }
                        self.log_printer.clear();
                        self.log_note.clear();
                    }
                    if ui.button("Export ke Notepad").clicked() {
                        if let Some(path) = log_file_path() {
                            let _ = Command::new("cmd")
                                .args(["/C", "start", "", path.to_str().unwrap_or_default()])
                                .spawn();
                        } else {
                            self.add_log("Lokasi log tidak tersedia.", true);
                        }
                    }
                    if ui.button("Hapus Semua Log").clicked() {
                        self.show_clear_log_confirm = true;
                    }
                });
            });

            ui.add_space(8.0);
            ui.label(egui::RichText::new("Riwayat Terbaru").strong().size(14.0));
            egui::ScrollArea::vertical()
                .max_height(420.0)
                .show(ui, |ui| {
                    if self.maintenance_log.is_empty() {
                        ui.label(
                            egui::RichText::new("Belum ada catatan. Klik 'Simpan Log' untuk mulai.")
                                .color(egui::Color32::from_rgb(148, 163, 184)),
                        );
                    }
                    for (index, record) in self.maintenance_log.iter().enumerate() {
                        Self::card_frame(ui).show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(&record.timestamp).monospace().color(egui::Color32::from_rgb(148, 163, 184)));
                                ui.label(egui::RichText::new(record.action.label()).strong());
                                ui.label(
                                    egui::RichText::new(if record.printer.is_empty() {
                                        "Tanpa printer".to_string()
                                    } else {
                                        format!("Printer: {}", record.printer)
                                    })
                                    .color(egui::Color32::from_rgb(203, 213, 225)),
                                );
                                ui.label(
                                    egui::RichText::new(&record.result)
                                        .color(if record.result == "Berhasil" {
                                            egui::Color32::from_rgb(16, 185, 129)
                                        } else {
                                            egui::Color32::from_rgb(239, 68, 68)
                                        }),
                                );
                            });
                            if !record.note.is_empty() {
                                ui.label(record.note.clone());
                            }
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(format!("Entri #{}", self.maintenance_log.len() - index)).size(11.0).color(egui::Color32::from_rgb(100, 116, 139)));
                        });
                    }
                });
        });

        if self.show_clear_log_confirm {
            egui::Window::new("Konfirmasi Hapus Log")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label("Hapus semua catatan perawatan? Tindakan ini tidak bisa dibatalkan.");
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(egui::Button::new("Ya, Hapus").fill(egui::Color32::from_rgb(220, 38, 38)))
                            .clicked()
                        {
                            self.maintenance_log.clear();
                            let _ = save_log(&self.maintenance_log);
                            self.show_clear_log_confirm = false;
                        }
                        if ui.button("Batal").clicked() {
                            self.show_clear_log_confirm = false;
                        }
                    });
                });
        }
    }

    fn ui_updates(&mut self, ui: &mut egui::Ui) {
        ui.heading("Update Aplikasi");
        Self::card_frame(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(egui::RichText::new(format!("ApAiO Versi v{}", APP_VERSION)).strong().size(16.0));
            let msg_color = if self.update_available {
                egui::Color32::from_rgb(245, 158, 11)
            } else {
                egui::Color32::from_rgb(16, 185, 129)
            };
            ui.label(egui::RichText::new(&self.update_msg).color(msg_color));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Cek Update Sekarang").clicked() {
                    self.check_github_update();
                }
                if let Some(exe_url) = self.update_exe_url.clone() {
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("Download & Install Update").color(egui::Color32::WHITE).strong())
                                .fill(egui::Color32::from_rgb(59, 130, 246)),
                        )
                        .clicked()
                    {
                        self.update_msg = "Mengunduh update, aplikasi akan restart otomatis...".to_string();
                        self.download_and_install_update(&exe_url);
                    }
                }
                if let Some(url) = self.update_url.clone() {
                    if ui.button("Buka Halaman Rilis").clicked() {
                        let _ = Command::new("cmd")
                            .args(["/C", "start", "", &url])
                            .creation_flags(CREATE_NO_WINDOW)
                            .spawn();
                    }
                }
            });
        });

        ui.add_space(6.0);
        ui.label(egui::RichText::new("Catatan Pembaruan (Changelog)").strong());
        Self::card_frame(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label("• v1.1.0 — Ringkasan penggunaan RAM & ruang seluruh partisi lokal, plus tombol pindai ulang.");
            ui.label("• v1.0.9 — Manajemen Startup Apps, Reset Cache Windows Update, DHCP Otomatis, Deteksi OS 64/32-bit & Indikator Download Driver.");
            ui.label("• v1.0.8 — Menu Alat Teknisi: Info Lisensi Windows, Backup/Restore Driver, & Scanner IP LAN.");
            ui.label("• v1.0.7 — Menu Download Driver Printer Official + deteksi status ONLINE/OFFLINE otomatis.");
            ui.label("• v1.0.0 — Tema Modern Minimalis (Fluent Dark), Engine Native USB RAW (src/resetter.rs), & Auto-Release GitHub Actions.");
            ui.label("• v0.9.0 — Menu Reset Printer & Panduan + Auto-Update langsung dari aplikasi.");
            ui.label("• v0.8.0 — Ringkasan Total Kapasitas (RAM, Penyimpanan, & Drive C/D).");
            ui.label("• v0.7.0 — Menu Perawatan & Sistem (Temp Cleaner, Flush DNS/Winsock, SFC, DISM, Restart PC).");
        });
    }
}