use std::os::windows::process::CommandExt;
use std::process::Command;
use winreg::enums::*;
use winreg::RegKey;

const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Clone, Debug)]
pub struct StartupItem {
    pub name: String,
    pub command: String,
    pub scope: String, // "User (HKCU)" atau "System (HKLM)"
    pub is_hklm: bool,
}

pub struct StartupState {
    pub items: Vec<StartupItem>,
    pub msg: String,
}

impl Default for StartupState {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            msg: "Klik 'Muat Ulang Daftar' untuk melihat aplikasi startup Windows.".to_string(),
        }
    }
}

impl StartupState {
    pub fn refresh(&mut self) {
        self.items.clear();
        let subkey_path = r"Software\Microsoft\Windows\CurrentVersion\Run";

        // 1. User (HKCU)
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(key) = hkcu.open_subkey(subkey_path) {
            for (name, val) in key.enum_values().flatten() {
                self.items.push(StartupItem {
                    name,
                    command: val.to_string(),
                    scope: "User (HKCU)".to_string(),
                    is_hklm: false,
                });
            }
        }

        // 2. System (HKLM)
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        if let Ok(key) = hklm.open_subkey(subkey_path) {
            for (name, val) in key.enum_values().flatten() {
                self.items.push(StartupItem {
                    name,
                    command: val.to_string(),
                    scope: "System (HKLM)".to_string(),
                    is_hklm: true,
                });
            }
        }

        self.msg = if self.items.is_empty() {
            "Tidak ada aplikasi startup terdaftar di Registry Run.".to_string()
        } else {
            format!("{} aplikasi startup ditemukan.", self.items.len())
        };
    }

    pub fn remove_item(&mut self, item: &StartupItem) {
        let subkey_path = r"Software\Microsoft\Windows\CurrentVersion\Run";
        let root = if item.is_hklm {
            RegKey::predef(HKEY_LOCAL_MACHINE)
        } else {
            RegKey::predef(HKEY_CURRENT_USER)
        };

        match root.open_subkey_with_flags(subkey_path, KEY_SET_VALUE) {
            Ok(key) => match key.delete_value(&item.name) {
                Ok(_) => {
                    self.msg = format!("Berhasil menghapus '{}' dari Startup.", item.name);
                    self.refresh();
                }
                Err(e) => {
                    self.msg = format!(
                        "Gagal menghapus '{}' (pastikan Run as Admin untuk HKLM): {}",
                        item.name, e
                    );
                }
            },
            Err(e) => {
                self.msg = format!("Tidak bisa membuka Registry Startup: {}", e);
            }
        }
    }

    pub fn open_taskmgr_startup(&self) {
        let _ = Command::new("cmd")
            .args(["/C", "start", "taskmgr", "/0", "/startup"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}