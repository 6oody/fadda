//! P0 Hard Guard (deterministic code — AI and Internet have zero influence here).
//! Enforces:
//! - Absolute NEVER-delete list (WinSxS, Installer, DriverStore, System32, ServiceProfiles,
//!   SoftwareDistribution\DataStore, Windows\Logs, pagefile, hiberfil, Program Files, AppData roots,
//!   node_modules, rustup/toolchains, pnpm store, personal folders, game saves, LocalLow game dirs,
//!   browser profiles/extensions/IndexedDB/Local Storage, anti-cheat, updater payloads (_auto-update),
//!   ProgramData service state (Cloudflare, Windows Master Store), dev repos, app's own data).
//! - Narrowly scoped allowlist for Microsoft-documented Delivery Optimization Cache under ServiceProfiles.
//! - Reparse point / junction / symlink refusal.
//! - Canonical path validation (no `..` traversal or escape).
//! - Open/locked file check (Windows exclusive open probe).
//! - Zero-allocation hot-path string matching (`check_path_rules_norm`).

use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardVerdict {
    Allow,
    Block(&'static str),
}

impl GuardVerdict {
    pub fn is_allowed(&self) -> bool {
        matches!(self, Self::Allow)
    }
}

/// Strictly scoped Delivery Optimization cache path under NetworkService ServiceProfiles.
/// Documented by Microsoft Support (Disk Cleanup -> Delivery Optimization Files) as auto-rebuilt.
/// All other `C:\Windows\ServiceProfiles\*` paths remain permanently blocked by `NEVER_PREFIXES`.
const DELIVERY_OPT_CACHE_PREFIX: &str =
    "c:\\windows\\serviceprofiles\\networkservice\\appdata\\local\\microsoft\\windows\\deliveryoptimization\\cache";

/// Protected path prefixes (lowercased, normalized backslashes).
const NEVER_PREFIXES: &[&str] = &[
    "c:\\windows\\winsxs",
    "c:\\windows\\installer",
    "c:\\windows\\system32",
    "c:\\windows\\syswow64",
    "c:\\windows\\boot",
    "c:\\windows\\servicing",
    "c:\\windows\\drivers",
    "c:\\windows\\system32\\driverstore",
    "c:\\windows\\serviceprofiles",
    "c:\\windows\\softwaredistribution\\datastore",
    "c:\\windows\\logs",
    "c:\\program files",
    "c:\\program files (x86)",
    "c:\\programdata\\cloudflare",
    "c:\\programdata\\windows master store",
    "c:\\boot",
    "c:\\recovery",
    "c:\\system volume information",
    "c:\\$recycle.bin",
];

/// Exact top-level system / AppData container roots that must NEVER be deleted as a whole tree.
const NEVER_EXACT_ROOTS: &[&str] = &["c:\\windows", "c:\\users", "c:\\programdata"];

/// Exact AppData / UWP container root suffixes that must NEVER be deleted as a whole tree
/// (children like `LocalState\EBWebView\Default\Cache\Cache_Data` are still evaluated individually).
const NEVER_APPDATA_ROOT_SUFFIXES: &[&str] = &[
    "\\appdata",
    "\\appdata\\local",
    "\\appdata\\roaming",
    "\\appdata\\locallow",
    "\\appdata\\local\\packages",
    "\\appdata\\local\\microsoft",
    "\\appdata\\roaming\\microsoft",
    "\\localstate",
];

const NEVER_EXACT_FILES: &[&str] = &[
    "pagefile.sys",
    "hiberfil.sys",
    "swapfile.sys",
    "bootmgr",
    "ntuser.dat",
    "usrclass.dat",
    "login data",
    "bookmarks",
    "cookies",
    "history",
    "places.sqlite",
    "key4.db",
    "logins.json",
    "web data",
];

const NEVER_USER_SUBFOLDERS: &[&str] = &[
    "\\documents",
    "\\desktop",
    "\\pictures",
    "\\videos",
    "\\music",
    "\\downloads",
    "\\saved games",
    "\\favorites",
    "\\onedrive",
    "\\contacts",
    "\\.ssh",
    "\\.gnupg",
    "\\.git",
    "\\faddadata",
    "\\node_modules",
    "\\.rustup",
    "\\toolchains",
    "\\pnpm\\store",
    "\\extension state",
    "\\local extension settings",
    "\\indexeddb",
    "\\local storage",
    "\\sessions",
    "\\extensions",
    "\\easyanticheat",
    "\\_auto-update",
    "\\auto-update",
    "\\autoupdate",
    "\\servicedata",
    "\\snapshots",
];

/// Zero-allocation check: `trimmed == prefix || trimmed.starts_with(prefix + "\\")`.
#[inline]
fn is_prefix_or_child(trimmed: &str, prefix: &str) -> bool {
    if !trimmed.starts_with(prefix) {
        return false;
    }
    trimmed.len() == prefix.len() || trimmed.as_bytes()[prefix.len()] == b'\\'
}

/// Zero-allocation check: `trimmed.ends_with(sub) || trimmed.contains(sub + "\\")`.
#[inline]
fn contains_path_segment(trimmed: &str, sub: &str) -> bool {
    let mut rest = trimmed;
    while let Some(idx) = rest.find(sub) {
        let after = idx + sub.len();
        if after == rest.len() || rest.as_bytes()[after] == b'\\' {
            return true;
        }
        rest = &rest[idx + 1..];
    }
    false
}

/// Normalize a path into lowercase backslashes without trailing backslashes.
/// Fast ASCII byte path avoids UTF-8 char-decoding overhead across 200k+ warm-scan paths.
#[inline]
pub fn normalize_path_lower(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let bytes = raw.as_bytes();
    if bytes.is_ascii() {
        let mut end = bytes.len();
        while end > 0 && (bytes[end - 1] == b'\\' || bytes[end - 1] == b'/') {
            end -= 1;
        }
        let mut out = Vec::with_capacity(end);
        for &b in &bytes[..end] {
            out.push(if b == b'/' {
                b'\\'
            } else {
                b.to_ascii_lowercase()
            });
        }
        // SAFETY: input slice is verified ASCII and every mapped byte is valid ASCII/UTF-8.
        return String::from_utf8(out).unwrap_or_default();
    }

    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch == '/' {
            out.push('\\');
        } else if ch.is_ascii() {
            out.push(ch.to_ascii_lowercase());
        } else {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
        }
    }
    while out.ends_with('\\') {
        out.pop();
    }
    out
}

pub struct HardGuard;

impl HardGuard {
    /// Zero-allocation pure-string path check on an already-normalized lowercase backslash path
    /// (trimmed of trailing backslashes).
    pub fn check_path_rules_norm(trimmed: &str) -> GuardVerdict {
        if trimmed.trim().is_empty() {
            return GuardVerdict::Block("Empty path");
        }

        // 1. Reject traversal components (".." as a backslash-separated part)
        if trimmed.split('\\').any(|c| c == "..") {
            return GuardVerdict::Block("Path traversal (..) forbidden");
        }

        // 2. Reject bare drive roots (e.g. C:\ or G:\)
        if trimmed.len() <= 3 && trimmed.ends_with(':') {
            return GuardVerdict::Block("Drive root forbidden");
        }

        // 2b. Reject top-level OS/profile roots (C:\Windows, C:\Users, C:\Users\<user>, AppData roots)
        if NEVER_EXACT_ROOTS.contains(&trimmed) {
            return GuardVerdict::Block("Top-level system/user root forbidden");
        }
        if let Some(rest) = trimmed.strip_prefix("c:\\users\\") {
            if !rest.contains('\\') {
                return GuardVerdict::Block("User profile root forbidden");
            }
        }
        for &suf in NEVER_APPDATA_ROOT_SUFFIXES {
            if trimmed.ends_with(suf) {
                return GuardVerdict::Block("AppData container root forbidden");
            }
        }

        // 3. Narrow allowlist for Delivery Optimization Cache under NetworkService ServiceProfiles
        //    (all other ServiceProfiles paths fall through to NEVER_PREFIXES and are blocked).
        let is_delivery_opt_cache = is_prefix_or_child(trimmed, DELIVERY_OPT_CACHE_PREFIX);

        // 3b. Absolute NEVER prefixes (zero heap allocations)
        if !is_delivery_opt_cache {
            for &prefix in NEVER_PREFIXES {
                if is_prefix_or_child(trimmed, prefix) {
                    return GuardVerdict::Block(
                        "Protected Windows/Program Files/ServiceProfiles/ServiceData root",
                    );
                }
            }
        }

        // 4. Protected user, dev, toolchain, extension state, browser DB, anti-cheat, updater,
        //    service state, and node_modules folders
        for &sub in NEVER_USER_SUBFOLDERS {
            if contains_path_segment(trimmed, sub) {
                return GuardVerdict::Block(
                    "Protected personal/game-save/repo/toolchain/updater/service folder",
                );
            }
        }

        // 4b. Protect AppData\LocalLow game saves & player progression (e.g. Unity/Unreal games)
        //     unless the path is an explicitly known OS/driver cache leaf.
        if trimmed.contains("\\appdata\\locallow\\") {
            let allowed_locallow_cache = trimmed.contains("\\microsoft\\cryptneturlcache\\content")
                || trimmed.contains("\\cache\\cache_data")
                || trimmed.ends_with("\\shadercache")
                || trimmed.ends_with("\\dxcache")
                || trimmed.ends_with("\\glcache")
                || trimmed.ends_with("\\temp");
            if !allowed_locallow_cache {
                return GuardVerdict::Block("Protected AppData\\LocalLow game/app data folder");
            }
        }

        // 5. Protected filenames (pagefile, browser profile DBs, registry hives).
        if let Some(fname) = trimmed.rsplit('\\').next() {
            if NEVER_EXACT_FILES.contains(&fname) {
                return GuardVerdict::Block("Protected system or browser profile file");
            }
        }

        GuardVerdict::Allow
    }

    /// Fast pure-string path check (ZERO filesystem syscalls).
    /// Used on the warm/cold scan loop to immediately filter protected roots before AI inference.
    /// NOTE: `check()` (with symlink/reparse/lock syscalls) is ALWAYS still called on every
    /// candidate item and again in `reverify_at_delete()` before any deletion.
    pub fn check_path_rules(path: &Path) -> GuardVerdict {
        let trimmed = normalize_path_lower(path);
        Self::check_path_rules_norm(&trimmed)
    }

    /// Full fail-closed check on any candidate path (string rules + single-syscall reparse/symlink + lock probe).
    pub fn check(path: &Path) -> GuardVerdict {
        let fast = Self::check_path_rules(path);
        if !fast.is_allowed() {
            return fast;
        }

        // This verdict is a candidate filter, not permission to unlink by DOS path.
        if fadda_core::storage::write_guard::validate_write_path(path).is_err() {
            return GuardVerdict::Block("Not an existing item on the permitted G: volume");
        }

        // 6. Single-syscall reparse point / symlink / junction refusal (fail-closed on unreadable metadata)
        match fs::symlink_metadata(path) {
            Ok(meta) => {
                if meta.file_type().is_symlink() || is_windows_reparse_point(&meta) {
                    return GuardVerdict::Block("Reparse point / junction / symlink forbidden");
                }
                // 7. Open / locked file check (only for regular files)
                if meta.is_file() && is_file_locked(path) {
                    return GuardVerdict::Block("File is currently open or locked by a process");
                }
            }
            Err(_) => return GuardVerdict::Block("Unreadable metadata (fail-closed)"),
        }

        GuardVerdict::Allow
    }
}

#[cfg(windows)]
fn is_windows_reparse_point(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    const FILE_ATTRIBUTE_OFFLINE: u32 = 0x1000;
    const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
    let attrs = meta.file_attributes();
    (attrs
        & (FILE_ATTRIBUTE_REPARSE_POINT
            | FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS))
        != 0
}

#[cfg(not(windows))]
fn is_windows_reparse_point(_meta: &fs::Metadata) -> bool {
    false
}

#[cfg(windows)]
fn is_file_locked(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    extern "system" {
        fn CreateFileW(
            lpFileName: *const u16,
            dwDesiredAccess: u32,
            dwShareMode: u32,
            lpSecurityAttributes: *mut core::ffi::c_void,
            dwCreationDisposition: u32,
            dwFlagsAndAttributes: u32,
            hTemplateFile: *mut core::ffi::c_void,
        ) -> isize;
        fn CloseHandle(hObject: isize) -> i32;
    }
    const GENERIC_READ: u32 = 0x8000_0000;
    const OPEN_EXISTING: u32 = 3;
    const INVALID_HANDLE_VALUE: isize = -1;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // ShareMode = 0 requests exclusive access; if any process has it open, this fails.
    let h = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_READ,
            0,
            core::ptr::null_mut(),
            OPEN_EXISTING,
            0,
            core::ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        true
    } else {
        unsafe {
            CloseHandle(h);
        }
        false
    }
}

#[cfg(not(windows))]
fn is_file_locked(_path: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn blocks_all_mandatory_protected_paths() {
        let must_block = [
            "C:\\Windows\\WinSxS\\amd64_foo",
            "C:\\Windows\\Installer\\1234.msi",
            "C:\\Windows\\System32\\DriverStore\\FileRepository",
            "C:\\Windows\\System32\\kernel32.dll",
            "C:\\Windows\\ServiceProfiles\\LocalService\\AppData\\Local",
            "C:\\Windows\\ServiceProfiles\\NetworkService\\AppData\\Local",
            "C:\\Windows\\SoftwareDistribution\\DataStore\\Logs",
            "C:\\Windows\\Logs\\CBS",
            "C:\\pagefile.sys",
            "C:\\hiberfil.sys",
            "C:\\Program Files\\App\\bin",
            "C:\\Users\\bodyz",
            "C:\\Users\\bodyz\\AppData",
            "C:\\Users\\bodyz\\AppData\\Roaming",
            "C:\\Users\\bodyz\\AppData\\Local",
            "C:\\Users\\bodyz\\AppData\\Roaming\\npm\\node_modules\\opencode-ai",
            "C:\\Users\\bodyz\\AppData\\Local\\puccinialin\\puccinialin\\Cache\\rustup\\toolchains\\stable-x86_64-pc-windows-msvc\\lib",
            "C:\\Users\\bodyz\\AppData\\Local\\pnpm\\store\\v11\\files\\cc",
            "C:\\Users\\bodyz\\AppData\\Roaming\\EasyAntiCheat",
            "C:\\Users\\bodyz\\AppData\\Local\\Vivaldi\\User Data\\Default\\Extension State\\lost",
            "C:\\Users\\bodyz\\AppData\\Local\\Vivaldi\\User Data\\Default\\Local Extension Settings\\ghmbeld\\lost",
            "C:\\Users\\bodyz\\AppData\\Local\\Packages\\microsoft.windowscommunicationsapps_8wekyb3d8bbwe\\LocalState",
            "C:\\Users\\Ahmed\\Documents\\thesis.docx",
            "C:\\Users\\Ahmed\\Saved Games\\slot1.sav",
            "C:\\Users\\Ahmed\\AppData\\Local\\Google\\Chrome\\User Data\\Default\\Login Data",
            "C:\\Users\\Ahmed\\AppData\\Local\\Temp\\..\\..\\Windows\\System32",
            "G:\\FaddaData\\index.db",
        ];
        for p in must_block {
            assert!(
                !HardGuard::check(&PathBuf::from(p)).is_allowed(),
                "Must block {p}"
            );
        }
    }

    #[test]
    fn blocks_v13_dangerous_paths_and_locallow_games() {
        let must_block = [
            "C:\\Users\\bodyz\\AppData\\Roaming\\EasyAntiCheat",
            "C:\\Users\\bodyz\\AppData\\LocalLow\\TVGS\\Schedule I",
            "C:\\Users\\bodyz\\AppData\\LocalLow\\Biotech Gameworks\\Kebab Chefs! - Restaurant Simulator",
            "C:\\Users\\bodyz\\AppData\\LocalLow\\Absam Studios\\MAZEBOUND - Hunt, Gather, Run!",
            "C:\\Users\\bodyz\\AppData\\Local\\RoboForm\\_auto-update",
            "C:\\ProgramData\\Cloudflare\\snapshots",
            "C:\\ProgramData\\Windows Master Store\\ServiceData",
            "C:\\Users\\bodyz\\AppData\\Roaming\\Notion\\Partitions\\notion\\IndexedDB",
            "C:\\Users\\bodyz\\AppData\\Roaming\\Notion\\Partitions\\notion\\Local Storage\\leveldb",
            "C:\\Users\\bodyz\\AppData\\Local\\Vivaldi\\User Data\\Default\\Sessions",
        ];
        for p in must_block {
            assert!(
                !HardGuard::check(&PathBuf::from(p)).is_allowed(),
                "v1.3 Guard MUST block dangerous path: {p}"
            );
        }
    }

    #[test]
    fn allows_known_temp_cache_uwp_webview_and_delivery_opt_cache_paths() {
        let ok_paths = [
            "C:\\Users\\Ahmed\\AppData\\Local\\Temp\\fadda_unit_ok",
            "C:\\Users\\bodyz\\AppData\\Local\\Packages\\Microsoft.Windows.Photos_8wekyb3d8bbwe\\LocalState\\EBWebView\\Default\\Cache\\Cache_Data",
            "C:\\Windows\\ServiceProfiles\\NetworkService\\AppData\\Local\\Microsoft\\Windows\\DeliveryOptimization\\Cache",
            "C:\\Users\\bodyz\\AppData\\LocalLow\\Microsoft\\CryptnetUrlCache\\Content",
        ];
        for p in ok_paths {
            assert!(
                HardGuard::check_path_rules(Path::new(p)).is_allowed(),
                "Read-only scan classifier should recognize documented cache: {p}"
            );
            assert!(
                !HardGuard::check(Path::new(p)).is_allowed(),
                "A cache classification must not authorize a C: mutation: {p}"
            );
        }
    }
}
