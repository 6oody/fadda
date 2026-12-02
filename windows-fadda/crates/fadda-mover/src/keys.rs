//! Product Key Finder (EaseUS PCTrans "Product Key" replacement).
//!
//! Pure-Rust, zero-PowerShell reader for:
//! - Windows OEM BIOS/UEFI ACPI `MSDM` firmware key (`GetSystemFirmwareTable`)
//! - Windows Registry `BackupProductKeyDefault` (SoftwareProtectionPlatform)
//! - Windows & Microsoft Office `DigitalProductId` (classic & Win8/10/11 `N`-flag Base-24 decode)
//!
//! Security: never prints keys to stdout/stderr or logs; provides masked display by default
//! and optional export strictly to a non-`C:` path chosen by the user.

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct DiscoveredProductKey {
    pub id: String,
    pub product_name: String,
    pub source_ar: String,
    pub key_value: String,
    pub masked_key: String,
}

impl DiscoveredProductKey {
    pub fn new(id: &str, product_name: &str, source_ar: &str, key_value: &str) -> Self {
        Self {
            id: id.to_string(),
            product_name: product_name.to_string(),
            source_ar: source_ar.to_string(),
            masked_key: mask_product_key(key_value),
            key_value: key_value.to_string(),
        }
    }
}

/// Masks all groups except the last 5 characters (`XXXXX-XXXXX-XXXXX-XXXXX-ABCDE`).
pub fn mask_product_key(raw: &str) -> String {
    let trimmed = raw.trim();
    let parts: Vec<&str> = trimmed.split('-').collect();
    if parts.len() == 5 {
        format!("XXXXX-XXXXX-XXXXX-XXXXX-{}", parts[4])
    } else if trimmed.len() > 5 {
        let keep = &trimmed[trimmed.len() - 5..];
        format!("•••••-{keep}")
    } else {
        "•••••".into()
    }
}

/// Decodes a Windows `DigitalProductId` registry binary blob (supports both classic Windows 7
/// and Windows 8/10/11 `is_win8` bit encoding at byte 66).
pub fn decode_digital_product_id(raw: &[u8]) -> Option<String> {
    if raw.len() < 67 {
        return None;
    }
    const CHARS: &[u8; 24] = b"BCDFGHJKMPQRTVWXY2346789";
    let mut buf = [0u8; 15];
    buf.copy_from_slice(&raw[52..67]);

    let is_win8 = (buf[14] / 6) & 1;
    buf[14] = (buf[14] & 0xF7) | ((is_win8 & 2) * 4);

    let mut decoded = [0u8; 25];
    let mut last = 0usize;
    for i in (0..25).rev() {
        let mut cur: u32 = 0;
        for j in (0..15).rev() {
            cur = (cur << 8) | (buf[j] as u32);
            buf[j] = (cur / 24) as u8;
            cur %= 24;
        }
        last = cur as usize;
        decoded[i] = CHARS[last];
    }

    let mut chars: Vec<char> = decoded.iter().map(|&b| b as char).collect();
    if is_win8 == 1 {
        let insert_pos = last.min(chars.len().saturating_sub(1));
        if !chars.is_empty() {
            chars.remove(0);
            chars.insert(insert_pos.min(chars.len()), 'N');
        }
    }

    let key: String = chars
        .chunks(5)
        .map(|chunk| chunk.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("-");

    if is_plausible_product_key(&key) {
        Some(key)
    } else {
        None
    }
}

pub fn is_plausible_product_key(s: &str) -> bool {
    let t = s.trim();
    if t.len() != 29 {
        return false;
    }
    let parts: Vec<&str> = t.split('-').collect();
    if parts.len() != 5 {
        return false;
    }
    parts
        .iter()
        .all(|p| p.len() == 5 && p.bytes().all(|b| b.is_ascii_alphanumeric()))
        && t != "BBBBB-BBBBB-BBBBB-BBBBB-BBBBB"
}

/// Discovers local Windows & Microsoft Office product keys (pure Win32 Registry + ACPI MSDM).
pub fn discover_product_keys() -> Vec<DiscoveredProductKey> {
    #[cfg(windows)]
    {
        discover_product_keys_windows()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Exports discovered keys to a user-chosen text file strictly outside `C:`.
pub fn export_product_keys_to_file(
    keys: &[DiscoveredProductKey],
    dest_path: &Path,
) -> Result<PathBuf, String> {
    let path_str = dest_path.to_string_lossy();
    if path_str
        .chars()
        .next()
        .is_some_and(|c| c.eq_ignore_ascii_case(&'c'))
        && path_str.as_bytes().get(1) == Some(&b':')
    {
        return Err("ممنوع حفظ ملف المفاتيح على القرص C: — اختر قرصاً آخر".into());
    }
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("تعذّر إنشاء مجلد الحفظ: {e}"))?;
    }
    let mut content = String::from("# Fadda Product Keys Export\r\n");
    for k in keys {
        content.push_str(&format!(
            "{} | {} | {}\r\n",
            k.product_name, k.source_ar, k.key_value
        ));
    }
    fs::write(dest_path, content).map_err(|e| format!("تعذّر حفظ ملف المفاتيح: {e}"))?;
    Ok(dest_path.to_path_buf())
}

#[cfg(windows)]
fn discover_product_keys_windows() -> Vec<DiscoveredProductKey> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    type Hkey = isize;
    const HKEY_LOCAL_MACHINE: Hkey = -2147483646isize;
    const KEY_READ: u32 = 0x20019;
    const KEY_WOW64_64KEY: u32 = 0x0100;
    const KEY_WOW64_32KEY: u32 = 0x0200;
    const REG_SZ: u32 = 1;
    const REG_BINARY: u32 = 3;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            hkey: Hkey,
            subkey: *const u16,
            options: u32,
            sam: u32,
            result: *mut Hkey,
        ) -> i32;
        fn RegQueryValueExW(
            hkey: Hkey,
            val_name: *const u16,
            reserved: *mut u32,
            typ: *mut u32,
            data: *mut u8,
            len: *mut u32,
        ) -> i32;
        fn RegEnumKeyExW(
            hkey: Hkey,
            index: u32,
            name: *mut u16,
            name_len: *mut u32,
            reserved: *mut u32,
            class: *mut u16,
            class_len: *mut u32,
            last_write: *mut core::ffi::c_void,
        ) -> i32;
        fn RegCloseKey(hkey: Hkey) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetSystemFirmwareTable(
            provider: u32,
            table_id: u32,
            buffer: *mut u8,
            buffer_size: u32,
        ) -> u32;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn read_reg_string(root: Hkey, subkey: &str, value: &str, sam: u32) -> Option<String> {
        let mut hkey: Hkey = 0;
        let sub_w = to_wide(subkey);
        if unsafe { RegOpenKeyExW(root, sub_w.as_ptr(), 0, sam, &mut hkey) } != 0 {
            return None;
        }
        let val_w = to_wide(value);
        let mut typ: u32 = 0;
        let mut len: u32 = 0;
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                val_w.as_ptr(),
                std::ptr::null_mut(),
                &mut typ,
                std::ptr::null_mut(),
                &mut len,
            )
        };
        if rc != 0 || typ != REG_SZ || !(2..=1024).contains(&len) {
            unsafe { RegCloseKey(hkey) };
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        let rc2 = unsafe {
            RegQueryValueExW(
                hkey,
                val_w.as_ptr(),
                std::ptr::null_mut(),
                &mut typ,
                buf.as_mut_ptr(),
                &mut len,
            )
        };
        unsafe { RegCloseKey(hkey) };
        if rc2 != 0 {
            return None;
        }
        let n = buf.len() / 2;
        let mut u16s = Vec::with_capacity(n);
        for i in 0..n {
            let w = u16::from_le_bytes([buf[i * 2], buf[i * 2 + 1]]);
            if w == 0 {
                break;
            }
            u16s.push(w);
        }
        let s = String::from_utf16_lossy(&u16s).trim().to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }

    fn read_reg_binary(root: Hkey, subkey: &str, value: &str, sam: u32) -> Option<Vec<u8>> {
        let mut hkey: Hkey = 0;
        let sub_w = to_wide(subkey);
        if unsafe { RegOpenKeyExW(root, sub_w.as_ptr(), 0, sam, &mut hkey) } != 0 {
            return None;
        }
        let val_w = to_wide(value);
        let mut typ: u32 = 0;
        let mut len: u32 = 0;
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                val_w.as_ptr(),
                std::ptr::null_mut(),
                &mut typ,
                std::ptr::null_mut(),
                &mut len,
            )
        };
        if rc != 0 || typ != REG_BINARY || !(67..=4096).contains(&len) {
            unsafe { RegCloseKey(hkey) };
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        let rc2 = unsafe {
            RegQueryValueExW(
                hkey,
                val_w.as_ptr(),
                std::ptr::null_mut(),
                &mut typ,
                buf.as_mut_ptr(),
                &mut len,
            )
        };
        unsafe { RegCloseKey(hkey) };
        if rc2 == 0 {
            Some(buf)
        } else {
            None
        }
    }

    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let win_name = read_reg_string(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "ProductName",
        KEY_READ | KEY_WOW64_64KEY,
    )
    .unwrap_or_else(|| "Windows".into());

    // 1. Firmware ACPI MSDM OEM key
    let acpi_sig = u32::from_be_bytes(*b"ACPI");
    let msdm_sig = u32::from_le_bytes(*b"MSDM");
    let needed = unsafe { GetSystemFirmwareTable(acpi_sig, msdm_sig, std::ptr::null_mut(), 0) };
    if (56..=1024).contains(&needed) {
        let mut table = vec![0u8; needed as usize];
        let got = unsafe { GetSystemFirmwareTable(acpi_sig, msdm_sig, table.as_mut_ptr(), needed) };
        if got >= 56 {
            let key_len = u32::from_le_bytes([table[52], table[53], table[54], table[55]]) as usize;
            if 56 + key_len <= got as usize && key_len <= 64 {
                if let Ok(k) = std::str::from_utf8(&table[56..56 + key_len]) {
                    let k = k.trim_matches('\0').trim();
                    if is_plausible_product_key(k) && seen.insert(k.to_string()) {
                        out.push(DiscoveredProductKey::new(
                            "win-oem",
                            &format!("{win_name} (OEM BIOS/UEFI)"),
                            "مفتاح اللوحة الأم (ACPI MSDM)",
                            k,
                        ));
                    }
                }
            }
        }
    }

    // 2. SoftwareProtectionPlatform BackupProductKeyDefault
    if let Some(k) = read_reg_string(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\SoftwareProtectionPlatform",
        "BackupProductKeyDefault",
        KEY_READ | KEY_WOW64_64KEY,
    ) {
        if is_plausible_product_key(&k) && seen.insert(k.clone()) {
            out.push(DiscoveredProductKey::new(
                "win-spp",
                &win_name,
                "سجل ويندوز (SoftwareProtectionPlatform)",
                &k,
            ));
        }
    }

    // 3. Windows DigitalProductId
    if let Some(bin) = read_reg_binary(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "DigitalProductId",
        KEY_READ | KEY_WOW64_64KEY,
    ) {
        if let Some(k) = decode_digital_product_id(&bin) {
            if seen.insert(k.clone()) {
                out.push(DiscoveredProductKey::new(
                    "win-dpid",
                    &win_name,
                    "سجل ويندوز (DigitalProductId)",
                    &k,
                ));
            }
        }
    }

    // 4. Microsoft Office Registration DigitalProductId (64-bit & 32-bit hives)
    for sam in [KEY_READ | KEY_WOW64_64KEY, KEY_READ | KEY_WOW64_32KEY] {
        for ver in ["16.0", "15.0", "14.0"] {
            let base = format!(r"SOFTWARE\Microsoft\Office\{ver}\Registration");
            let mut hbase: Hkey = 0;
            let base_w = to_wide(&base);
            if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, base_w.as_ptr(), 0, sam, &mut hbase) }
                != 0
            {
                continue;
            }
            let mut idx = 0u32;
            loop {
                let mut name_buf = [0u16; 256];
                let mut name_len = name_buf.len() as u32;
                let rc = unsafe {
                    RegEnumKeyExW(
                        hbase,
                        idx,
                        name_buf.as_mut_ptr(),
                        &mut name_len,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    )
                };
                if rc != 0 {
                    break;
                }
                idx += 1;
                let sub = String::from_utf16_lossy(&name_buf[..name_len as usize]);
                let full_sub = format!(r"{base}\{sub}");
                if let Some(bin) =
                    read_reg_binary(HKEY_LOCAL_MACHINE, &full_sub, "DigitalProductId", sam)
                {
                    if let Some(k) = decode_digital_product_id(&bin) {
                        if seen.insert(k.clone()) {
                            let pname =
                                read_reg_string(HKEY_LOCAL_MACHINE, &full_sub, "ProductName", sam)
                                    .unwrap_or_else(|| format!("Microsoft Office {ver}"));
                            out.push(DiscoveredProductKey::new(
                                &format!("office-{ver}-{idx}"),
                                &pname,
                                "سجل Microsoft Office",
                                &k,
                            ));
                        }
                    }
                }
            }
            unsafe { RegCloseKey(hbase) };
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_and_validates_product_keys_and_blocks_c_export() {
        assert_eq!(
            mask_product_key("VK7JG-NPHTM-C97JM-9MPGT-3V66T"),
            "XXXXX-XXXXX-XXXXX-XXXXX-3V66T"
        );
        assert!(is_plausible_product_key("VK7JG-NPHTM-C97JM-9MPGT-3V66T"));
        assert!(!is_plausible_product_key("BBBBB-BBBBB-BBBBB-BBBBB-BBBBB"));

        // Ensure decode_digital_product_id produces a valid 29-char key on a non-zero synthetic blob
        let mut blob = vec![0u8; 164];
        for (i, b) in blob[52..67].iter_mut().enumerate() {
            *b = (i as u8).wrapping_mul(37).wrapping_add(11);
        }
        let decoded = decode_digital_product_id(&blob).expect("must decode valid key");
        assert!(is_plausible_product_key(&decoded));

        // C: export must be refused
        let err = export_product_keys_to_file(&[], Path::new(r"C:\keys.txt")).unwrap_err();
        assert!(err.contains("C:"));
    }
}
