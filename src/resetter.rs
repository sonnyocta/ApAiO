use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr;

#[repr(C)]
struct DocInfo1W {
    p_doc_name: *const u16,
    p_output_file: *const u16,
    p_datatype: *const u16,
}

#[link(name = "winspool")]
extern "system" {
    fn OpenPrinterW(
        p_printer_name: *const u16,
        ph_printer: *mut *mut std::ffi::c_void,
        p_default: *const std::ffi::c_void,
    ) -> i32;
    fn StartDocPrinterW(
        h_printer: *mut std::ffi::c_void,
        level: u32,
        p_doc_info: *const DocInfo1W,
    ) -> u32;
    fn StartPagePrinter(h_printer: *mut std::ffi::c_void) -> i32;
    fn WritePrinter(
        h_printer: *mut std::ffi::c_void,
        p_buf: *const u8,
        cb_buf: u32,
        pc_written: *mut u32,
    ) -> i32;
    fn EndPagePrinter(h_printer: *mut std::ffi::c_void) -> i32;
    fn EndDocPrinter(h_printer: *mut std::ffi::c_void) -> i32;
    fn ClosePrinter(h_printer: *mut std::ffi::c_void) -> i32;
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Mengirim byte RAW langsung ke printer lewat Windows Print Spooler API (tanpa aplikasi luar).
pub fn send_raw_bytes(printer_name: &str, data: &[u8], job_name: &str) -> Result<u32, String> {
    let w_name = to_wide(printer_name);
    let w_doc = to_wide(job_name);
    let w_raw = to_wide("RAW");

    let mut handle: *mut std::ffi::c_void = ptr::null_mut();

    unsafe {
        if OpenPrinterW(w_name.as_ptr(), &mut handle, ptr::null()) == 0 || handle.is_null() {
            return Err(format!(
                "Gagal membuka koneksi ke printer '{}'. Pastikan printer menyala & terhubung.",
                printer_name
            ));
        }

        let doc_info = DocInfo1W {
            p_doc_name: w_doc.as_ptr(),
            p_output_file: ptr::null(),
            p_datatype: w_raw.as_ptr(),
        };

        let job_id = StartDocPrinterW(handle, 1, &doc_info);
        if job_id == 0 {
            ClosePrinter(handle);
            return Err("Gagal memulai sesi RAW ke printer.".to_string());
        }

        if StartPagePrinter(handle) == 0 {
            EndDocPrinter(handle);
            ClosePrinter(handle);
            return Err("Gagal memulai halaman perintah RAW.".to_string());
        }

        let mut written: u32 = 0;
        let ok = WritePrinter(handle, data.as_ptr(), data.len() as u32, &mut written);

        EndPagePrinter(handle);
        EndDocPrinter(handle);
        ClosePrinter(handle);

        if ok == 0 {
            return Err("Gagal mengirim paket data ke printer.".to_string());
        }

        Ok(written)
    }
}

/// Reset / Inisialisasi ulang printer berbasis ESC/P (Epson & kompatibel).
pub fn cmd_epson_soft_reset(printer_name: &str) -> Result<String, String> {
    // ESC @ (Initialize printer) + remote command exit/reset
    let payload: &[u8] = &[0x1B, 0x40, 0x1B, 0x28, 0x52, 0x08, 0x00, 0x00, b'R', b'E', b'M', b'O', b'T', b'E', b'1', 0x1B, 0x00, 0x00, 0x00];
    let n = send_raw_bytes(printer_name, payload, "ApAiO-Epson-Reset")?;
    Ok(format!("Perintah Soft Reset ESC/P terkirim ({} bytes) ke '{}'.", n, printer_name))
}

/// Kirim perintah pembersihan/reset head & inisialisasi ulang ESC/P (Epson L-Series).
pub fn cmd_epson_head_clean(printer_name: &str) -> Result<String, String> {
    let payload: &[u8] = &[
        0x1B, 0x40, // ESC @
        0x1B, 0x28, 0x52, 0x08, 0x00, 0x00, b'R', b'E', b'M', b'O', b'T', b'E', b'1',
        b'C', b'L', 0x01, 0x00, 0x00, // Head Cleaning command
        0x1B, 0x00, 0x00, 0x00,
    ];
    let n = send_raw_bytes(printer_name, payload, "ApAiO-Head-Clean")?;
    Ok(format!("Perintah Head Cleaning terkirim ({} bytes) ke '{}'. Tunggu suara motor printer.", n, printer_name))
}

/// Kirim test ping teks langsung ke printer (cek jalur USB RAW hidup atau tidak).
pub fn cmd_test_usb_raw(printer_name: &str) -> Result<String, String> {
    let payload = b"\x1B@=== ApAiO v1.0.0 USB RAW TEST ===\r\nKoneksi langsung berhasil.\r\n\x0C";
    let n = send_raw_bytes(printer_name, payload, "ApAiO-USB-Test")?;
    Ok(format!("Tes koneksi USB RAW berhasil ({} bytes terkirim ke '{}').", n, printer_name))
}

/// Reset universal PJL / ESC @ untuk HP, Canon, Brother & printer laser/inkjet standar.
pub fn cmd_universal_pjl_reset(printer_name: &str) -> Result<String, String> {
    let payload: &[u8] = b"\x1B%-12345X@PJL\r\n@PJL RESET\r\n\x1B%-12345X\x1B@";
    let n = send_raw_bytes(printer_name, payload, "ApAiO-Universal-Reset")?;
    Ok(format!("Perintah Universal PJL/ESC Reset terkirim ({} bytes) ke '{}'.", n, printer_name))
}