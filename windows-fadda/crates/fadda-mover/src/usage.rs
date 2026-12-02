//! Windows Installed Apps Registry Discovery, Multi-Source Usage Tracking
//! (Prefetch + BAM/DAM + UserAssist + InstallDate), and Safe Uninstall / Repair Launcher.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Classification of how actively the user uses an installed program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppUsageStatus {
    /// Opened within the last 30 days.
    Active,
    /// Last opened 31–89 days ago.
    RarelyUsed,
    /// Unused for 90+ days (or installed 60+ days ago with zero usage evidence) — recommended to uninstall or move.
    UnusedRecommendRemove,
    /// Not enough telemetry to determine usage confidently.
    Unknown,
}

impl AppUsageStatus {
    pub fn label_ar(self) -> &'static str {
        match self {
            Self::Active => "مستخدم حديثاً",
            Self::RarelyUsed => "قليل الاستخدام",
            Self::UnusedRecommendRemove => "مهجور — يُنصح بحذفه",
            Self::Unknown => "غير محدد",
        }
    }

    pub fn is_unused_candidate(self) -> bool {
        matches!(self, Self::UnusedRecommendRemove | Self::RarelyUsed)
    }
}

/// Complete record read from Windows Uninstall registry hives.
#[derive(Debug, Clone)]
pub struct RegistryAppEntry {
    pub display_name: String,
    pub publisher: String,
    pub version: String,
    pub install_location: Option<PathBuf>,
    pub install_date_unix: Option<u64>,
    pub estimated_size_bytes: u64,
    pub uninstall_cmd: Option<String>,
    pub repair_cmd: Option<String>,
}

/// Usage evidence gathered read-only from Windows Prefetch, BAM/DAM, and UserAssist.
#[derive(Debug, Clone, Default)]
pub struct UsageSnapshot {
    /// Lowercase executable stem (e.g. "vlc.exe") -> (unix_secs, source_label_ar)
    pub by_exe_name: HashMap<String, (u64, String)>,
    /// Lowercase normalized path fragment -> (unix_secs, source_label_ar)
    pub by_path_hint: HashMap<String, (u64, String)>,
}

impl UsageSnapshot {
    pub fn record(&mut self, exe_or_path: &str, unix_secs: u64, source: &str) {
        if unix_secs == 0 {
            return;
        }
        let norm = exe_or_path.replace('/', "\\").to_ascii_lowercase();
        let entry = self
            .by_path_hint
            .entry(norm.clone())
            .or_insert_with(|| (0, String::new()));
        if unix_secs > entry.0 {
            *entry = (unix_secs, source.to_string());
        }
        if let Some(fname) = norm.rsplit('\\').next() {
            if !fname.is_empty() {
                let e2 = self
                    .by_exe_name
                    .entry(fname.to_string())
                    .or_insert_with(|| (0, String::new()));
                if unix_secs > e2.0 {
                    *e2 = (unix_secs, source.to_string());
                }
            }
        }
    }

    /// Looks up the most recent execution timestamp for an app by checking its executables
    /// in `install_dir` plus app name matching against collected Prefetch/BAM/UserAssist signals.
    pub fn lookup_app(&self, install_dir: &Path, app_name: &str) -> Option<(u64, String)> {
        let mut best: Option<(u64, String)> = None;
        let dir_l = install_dir
            .to_string_lossy()
            .replace('/', "\\")
            .to_ascii_lowercase();

        // 1. Direct path prefix match (BAM / UserAssist full paths)
        if !dir_l.is_empty() {
            for (hint, (ts, src)) in &self.by_path_hint {
                if hint.contains(&dir_l) && best.as_ref().map(|b| *ts > b.0).unwrap_or(true) {
                    best = Some((*ts, src.clone()));
                }
            }
        }

        // 2. Executable filename match inside install_dir (depth 0 and depth 1)
        if install_dir.is_dir() {
            for exe_name in collect_dir_exes(install_dir, 1) {
                if let Some((ts, src)) = self.by_exe_name.get(&exe_name) {
                    if best.as_ref().map(|b| *ts > b.0).unwrap_or(true) {
                        best = Some((*ts, src.clone()));
                    }
                }
            }
        }

        // 3. Normalized app-name heuristic against exe stem (e.g. "Discord" -> "discord.exe")
        if best.is_none() {
            let slug: String = app_name
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_ascii_lowercase();
            if slug.len() >= 4 {
                let candidate = format!("{slug}.exe");
                if let Some((ts, src)) = self.by_exe_name.get(&candidate) {
                    best = Some((*ts, src.clone()));
                }
            }
        }

        best
    }
}

/// Classify usage status from last-used timestamp (or install date fallback) against `now_secs`.
pub fn classify_usage(
    last_used_secs: Option<u64>,
    install_date_unix: Option<u64>,
    now_secs: u64,
) -> (AppUsageStatus, Option<u32>) {
    if let Some(ts) = last_used_secs {
        let days = if now_secs > ts {
            ((now_secs - ts) / 86_400) as u32
        } else {
            0
        };
        let status = if days <= 30 {
            AppUsageStatus::Active
        } else if days < 90 {
            AppUsageStatus::RarelyUsed
        } else {
            AppUsageStatus::UnusedRecommendRemove
        };
        return (status, Some(days));
    }

    if let Some(inst) = install_date_unix {
        let age_days = if now_secs > inst {
            ((now_secs - inst) / 86_400) as u32
        } else {
            0
        };
        if age_days >= 60 {
            return (AppUsageStatus::UnusedRecommendRemove, Some(age_days));
        }
        return (AppUsageStatus::Unknown, Some(age_days));
    }

    (AppUsageStatus::Unknown, None)
}

/// Parses a Windows Prefetch filename like `CHROME.EXE-D992CC01.pf` -> `Some("chrome.exe")`.
pub fn parse_prefetch_filename(filename: &str) -> Option<String> {
    let lower = filename.to_ascii_lowercase();
    let stem = lower.strip_suffix(".pf")?;
    let (exe_part, hash_part) = stem.rsplit_once('-')?;
    if hash_part.len() == 8
        && hash_part.chars().all(|c| c.is_ascii_hexdigit())
        && exe_part.ends_with(".exe")
    {
        Some(exe_part.to_string())
    } else {
        None
    }
}

/// ROT-13 decoder used by Windows Explorer `UserAssist` registry entries.
pub fn rot13_decode(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            'a'..='m' | 'A'..='M' => ((c as u8) + 13) as char,
            'n'..='z' | 'N'..='Z' => ((c as u8) - 13) as char,
            _ => c,
        })
        .collect()
}

/// Converts a 64-bit Windows FILETIME (100ns ticks since 1601-01-01) to Unix seconds.
pub fn filetime_u64_to_unix_secs(ft: u64) -> Option<u64> {
    const EPOCH_DIFF_SECS: u64 = 11_644_473_600;
    let secs = ft / 10_000_000;
    if secs > EPOCH_DIFF_SECS && secs < EPOCH_DIFF_SECS + 4_102_444_800 {
        Some(secs - EPOCH_DIFF_SECS)
    } else {
        None
    }
}

/// Parses Windows Uninstall `InstallDate` in `YYYYMMDD` format into approximate Unix seconds.
pub fn parse_yyyymmdd_to_unix(raw: &str) -> Option<u64> {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() < 8 {
        return None;
    }
    let y: i64 = digits[0..4].parse().ok()?;
    let m: i64 = digits[4..6].parse().ok()?;
    let d: i64 = digits[6..8].parse().ok()?;
    if !(1995..=2100).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Civil date to days since 1970-01-01 (Howard Hinnant algorithm)
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = y_adj.div_euclid(400);
    let yoe = (y_adj - era * 400) as u64;
    let m_adj = if m > 2 {
        (m - 3) as u64
    } else {
        (m + 9) as u64
    };
    let doy = (153 * m_adj + 2) / 5 + (d as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + (doe as i64) - 719_468;
    if days <= 0 {
        None
    } else {
        Some((days as u64) * 86_400)
    }
}

/// Extract directory from a `DisplayIcon` or `UninstallString` path when `InstallLocation` is missing.
pub fn infer_install_dir_from_exe_string(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next().unwrap_or("")
    } else {
        trimmed.split(',').next().unwrap_or(trimmed)
    };
    let clean = candidate.trim();
    let lower = clean.to_ascii_lowercase();
    if lower.contains("msiexec")
        || lower.contains("\\windows\\system32\\")
        || lower.contains("\\windows\\installer\\")
    {
        return None;
    }
    let p = PathBuf::from(clean);
    let parent = if p.is_dir() {
        p
    } else {
        p.parent()?.to_path_buf()
    };
    // Never treat bare drive root or Program Files root as an app folder
    let depth = parent.components().count();
    if depth < 3 {
        return None;
    }
    Some(parent)
}

fn collect_dir_exes(dir: &Path, depth: usize) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else {
        return out;
    };
    for ent in rd.flatten().take(80) {
        let p = ent.path();
        if p.is_file() {
            if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                let low = name.to_ascii_lowercase();
                if low.ends_with(".exe")
                    && !low.starts_with("unins")
                    && !low.contains("uninstall")
                    && !low.contains("crash")
                {
                    out.push(low);
                }
            }
        } else if depth > 0 && p.is_dir() {
            out.extend(collect_dir_exes(&p, depth - 1));
        }
    }
    out
}

/// Collect real Windows usage signals from Prefetch, BAM/DAM, and UserAssist (read-only).
pub fn collect_windows_usage_snapshot() -> UsageSnapshot {
    let mut snap = UsageSnapshot::default();
    collect_prefetch_dir(Path::new(r"C:\Windows\Prefetch"), &mut snap);
    #[cfg(windows)]
    {
        win_usage::collect_bam_and_userassist(&mut snap);
    }
    snap
}

/// Scan a Windows Prefetch directory (`*.pf` mtime = exact last run time of that executable).
pub fn collect_prefetch_dir(prefetch_dir: &Path, snap: &mut UsageSnapshot) {
    let Ok(rd) = fs::read_dir(prefetch_dir) else {
        return;
    };
    for ent in rd.flatten() {
        let fname = ent.file_name().to_string_lossy().into_owned();
        if let Some(exe) = parse_prefetch_filename(&fname) {
            if let Ok(meta) = ent.metadata() {
                if let Ok(mt) = meta.modified() {
                    if let Ok(dur) = mt.duration_since(UNIX_EPOCH) {
                        snap.record(&exe, dur.as_secs(), "Prefetch");
                    }
                }
            }
        }
    }
}

/// Discover all installed apps from Windows Uninstall Registry hives (read-only).
#[cfg(windows)]
pub fn discover_registry_apps() -> Vec<RegistryAppEntry> {
    win_usage::read_uninstall_hives()
}

#[cfg(not(windows))]
pub fn discover_registry_apps() -> Vec<RegistryAppEntry> {
    Vec::new()
}

/// Current Unix timestamp in seconds.
pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Parse a Windows uninstall/modify command line into `(program, args)` safely without cmd injection.
pub fn split_windows_command_line(cmd: &str) -> Option<(String, Vec<String>)> {
    let s = cmd.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(rest) = s.strip_prefix('"') {
        let end = rest.find('"')?;
        let prog = rest[..end].trim().to_string();
        let tail = rest[end + 1..].trim();
        let args = split_args(tail);
        if prog.is_empty() {
            None
        } else {
            Some((prog, args))
        }
    } else {
        // Handle unquoted paths containing spaces up to `.exe`
        let lower = s.to_ascii_lowercase();
        if let Some(idx) = lower.find(".exe") {
            let split_at = idx + 4;
            let prog = s[..split_at].trim().to_string();
            let tail = s[split_at..].trim();
            return Some((prog, split_args(tail)));
        }
        let mut parts = split_args(s);
        if parts.is_empty() {
            None
        } else {
            let prog = parts.remove(0);
            Some((prog, parts))
        }
    }
}

fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in s.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ' ' | '\t' if !in_quotes => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Safely launches an app's official Windows uninstaller or modifier/repair wizard.
pub fn launch_app_command(cmd: &str, action_label_ar: &str) -> Result<String, String> {
    let (prog, args) = split_windows_command_line(cmd)
        .ok_or_else(|| "أمر التشغيل غير صالح أو فارغ".to_string())?;
    std::process::Command::new(&prog)
        .args(&args)
        .spawn()
        .map_err(|e| format!("تعذر تشغيل {action_label_ar} ({prog}): {e}"))?;
    Ok(format!(
        "تم فتح معالج {action_label_ar} الرسمي بنجاح — أكمل الخطوات في نافذة البرنامج"
    ))
}

#[cfg(windows)]
mod win_usage {
    use super::*;
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    type HKEY = isize;
    const HKEY_CURRENT_USER: HKEY = 0x8000_0001u32 as isize;
    const HKEY_LOCAL_MACHINE: HKEY = 0x8000_0002u32 as isize;
    const KEY_READ: u32 = 0x0002_0019;
    const ERROR_SUCCESS: i32 = 0;
    const ERROR_NO_MORE_ITEMS: i32 = 259;
    const REG_SZ: u32 = 1;
    const REG_EXPAND_SZ: u32 = 2;
    const REG_BINARY: u32 = 3;
    const REG_DWORD: u32 = 4;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            hkey: HKEY,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut HKEY,
        ) -> i32;
        fn RegEnumKeyExW(
            hkey: HKEY,
            dw_index: u32,
            lp_name: *mut u16,
            lpcch_name: *mut u32,
            lp_reserved: *mut u32,
            lp_class: *mut u16,
            lpcch_class: *mut u32,
            lpft_last_write_time: *mut u64,
        ) -> i32;
        fn RegEnumValueW(
            hkey: HKEY,
            dw_index: u32,
            lp_value_name: *mut u16,
            lpcch_value_name: *mut u32,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegQueryValueExW(
            hkey: HKEY,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegCloseKey(hkey: HKEY) -> i32;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsString::from(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn read_str(hkey: HKEY, name: &str) -> Option<String> {
        let wname = to_wide(name);
        let mut reg_type = 0u32;
        let mut cb = 0u32;
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                wname.as_ptr(),
                core::ptr::null_mut(),
                &mut reg_type,
                core::ptr::null_mut(),
                &mut cb,
            )
        };
        if rc != ERROR_SUCCESS || (reg_type != REG_SZ && reg_type != REG_EXPAND_SZ) || cb < 2 {
            return None;
        }
        let mut buf = vec![0u8; cb as usize];
        let rc2 = unsafe {
            RegQueryValueExW(
                hkey,
                wname.as_ptr(),
                core::ptr::null_mut(),
                &mut reg_type,
                buf.as_mut_ptr(),
                &mut cb,
            )
        };
        if rc2 != ERROR_SUCCESS {
            return None;
        }
        let n = (cb as usize) / 2;
        let mut wide = Vec::with_capacity(n);
        for chunk in buf[..n * 2].chunks_exact(2) {
            wide.push(u16::from_le_bytes([chunk[0], chunk[1]]));
        }
        while wide.last() == Some(&0) {
            wide.pop();
        }
        if wide.is_empty() {
            None
        } else {
            Some(OsString::from_wide(&wide).to_string_lossy().into_owned())
        }
    }

    fn read_dword(hkey: HKEY, name: &str) -> Option<u32> {
        let wname = to_wide(name);
        let mut reg_type = 0u32;
        let mut val = 0u32;
        let mut cb = 4u32;
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                wname.as_ptr(),
                core::ptr::null_mut(),
                &mut reg_type,
                (&mut val as *mut u32).cast::<u8>(),
                &mut cb,
            )
        };
        if rc == ERROR_SUCCESS && reg_type == REG_DWORD && cb == 4 {
            Some(val)
        } else {
            None
        }
    }

    fn enum_subkeys(root: HKEY, path: &str) -> Vec<String> {
        let wpath = to_wide(path);
        let mut h: HKEY = 0;
        if unsafe { RegOpenKeyExW(root, wpath.as_ptr(), 0, KEY_READ, &mut h) } != ERROR_SUCCESS
            || h == 0
        {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut idx = 0u32;
        let mut buf = [0u16; 512];
        loop {
            let mut len = buf.len() as u32;
            let rc = unsafe {
                RegEnumKeyExW(
                    h,
                    idx,
                    buf.as_mut_ptr(),
                    &mut len,
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                )
            };
            if rc == ERROR_NO_MORE_ITEMS {
                break;
            }
            idx = idx.saturating_add(1);
            if rc == ERROR_SUCCESS && len > 0 {
                out.push(
                    OsString::from_wide(&buf[..len as usize])
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
        unsafe {
            RegCloseKey(h);
        }
        out
    }

    pub fn read_uninstall_hives() -> Vec<RegistryAppEntry> {
        let hives = [
            (
                HKEY_LOCAL_MACHINE,
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            ),
            (
                HKEY_LOCAL_MACHINE,
                r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
            ),
            (
                HKEY_CURRENT_USER,
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            ),
        ];
        let mut apps = Vec::new();
        for (root, base_path) in hives {
            for sub in enum_subkeys(root, base_path) {
                let full_sub = format!("{base_path}\\{sub}");
                let wsub = to_wide(&full_sub);
                let mut hk: HKEY = 0;
                if unsafe { RegOpenKeyExW(root, wsub.as_ptr(), 0, KEY_READ, &mut hk) }
                    != ERROR_SUCCESS
                    || hk == 0
                {
                    continue;
                }
                let sys_comp = read_dword(hk, "SystemComponent").unwrap_or(0);
                let parent_key = read_str(hk, "ParentKeyName");
                let display_name = read_str(hk, "DisplayName");
                let publisher = read_str(hk, "Publisher").unwrap_or_else(|| "Windows".into());
                let version = read_str(hk, "DisplayVersion").unwrap_or_default();
                let install_loc = read_str(hk, "InstallLocation");
                let install_date = read_str(hk, "InstallDate");
                let est_kb = read_dword(hk, "EstimatedSize").unwrap_or(0) as u64;
                let uninstall_cmd = read_str(hk, "UninstallString");
                let repair_cmd = read_str(hk, "ModifyPath");
                let display_icon = read_str(hk, "DisplayIcon");
                unsafe {
                    RegCloseKey(hk);
                }

                if sys_comp == 1 || parent_key.is_some() {
                    continue;
                }
                let Some(name) = display_name else {
                    continue;
                };
                if name.trim().is_empty() {
                    continue;
                }

                let inferred_dir = install_loc
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .filter(|p| p.is_dir())
                    .or_else(|| {
                        display_icon
                            .as_deref()
                            .and_then(infer_install_dir_from_exe_string)
                    })
                    .or_else(|| {
                        uninstall_cmd
                            .as_deref()
                            .and_then(infer_install_dir_from_exe_string)
                    });

                apps.push(RegistryAppEntry {
                    display_name: name,
                    publisher,
                    version,
                    install_location: inferred_dir,
                    install_date_unix: install_date.as_deref().and_then(parse_yyyymmdd_to_unix),
                    estimated_size_bytes: est_kb.saturating_mul(1024),
                    uninstall_cmd,
                    repair_cmd,
                });
            }
        }
        apps
    }

    pub fn collect_bam_and_userassist(snap: &mut UsageSnapshot) {
        // 1. BAM / DAM (Background Activity Moderator — exact last-run FILETIME per exe)
        for base in [
            r"SYSTEM\CurrentControlSet\Services\bam\State\UserSettings",
            r"SYSTEM\CurrentControlSet\Services\dam\State\UserSettings",
        ] {
            for sid in enum_subkeys(HKEY_LOCAL_MACHINE, base) {
                let path = format!("{base}\\{sid}");
                let wpath = to_wide(&path);
                let mut hk: HKEY = 0;
                if unsafe {
                    RegOpenKeyExW(HKEY_LOCAL_MACHINE, wpath.as_ptr(), 0, KEY_READ, &mut hk)
                } != ERROR_SUCCESS
                    || hk == 0
                {
                    continue;
                }
                let mut idx = 0u32;
                let mut name_buf = [0u16; 512];
                let mut data_buf = [0u8; 64];
                loop {
                    let mut name_len = name_buf.len() as u32;
                    let mut data_len = data_buf.len() as u32;
                    let mut reg_type = 0u32;
                    let rc = unsafe {
                        RegEnumValueW(
                            hk,
                            idx,
                            name_buf.as_mut_ptr(),
                            &mut name_len,
                            core::ptr::null_mut(),
                            &mut reg_type,
                            data_buf.as_mut_ptr(),
                            &mut data_len,
                        )
                    };
                    if rc == ERROR_NO_MORE_ITEMS {
                        break;
                    }
                    idx = idx.saturating_add(1);
                    if rc == ERROR_SUCCESS && reg_type == REG_BINARY && data_len >= 8 {
                        let ft = u64::from_le_bytes([
                            data_buf[0],
                            data_buf[1],
                            data_buf[2],
                            data_buf[3],
                            data_buf[4],
                            data_buf[5],
                            data_buf[6],
                            data_buf[7],
                        ]);
                        if let Some(ts) = filetime_u64_to_unix_secs(ft) {
                            let val_name = OsString::from_wide(&name_buf[..name_len as usize])
                                .to_string_lossy()
                                .into_owned();
                            snap.record(&val_name, ts, "BAM");
                        }
                    }
                }
                unsafe {
                    RegCloseKey(hk);
                }
            }
        }

        // 2. Explorer UserAssist (ROT-13 encoded paths + FILETIME at byte offset 60..68)
        let ua_base = r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist";
        for guid in enum_subkeys(HKEY_CURRENT_USER, ua_base) {
            let path = format!("{ua_base}\\{guid}\\Count");
            let wpath = to_wide(&path);
            let mut hk: HKEY = 0;
            if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, wpath.as_ptr(), 0, KEY_READ, &mut hk) }
                != ERROR_SUCCESS
                || hk == 0
            {
                continue;
            }
            let mut idx = 0u32;
            let mut name_buf = [0u16; 512];
            let mut data_buf = [0u8; 128];
            loop {
                let mut name_len = name_buf.len() as u32;
                let mut data_len = data_buf.len() as u32;
                let mut reg_type = 0u32;
                let rc = unsafe {
                    RegEnumValueW(
                        hk,
                        idx,
                        name_buf.as_mut_ptr(),
                        &mut name_len,
                        core::ptr::null_mut(),
                        &mut reg_type,
                        data_buf.as_mut_ptr(),
                        &mut data_len,
                    )
                };
                if rc == ERROR_NO_MORE_ITEMS {
                    break;
                }
                idx = idx.saturating_add(1);
                if rc == ERROR_SUCCESS && reg_type == REG_BINARY && data_len >= 68 {
                    let ft = u64::from_le_bytes([
                        data_buf[60],
                        data_buf[61],
                        data_buf[62],
                        data_buf[63],
                        data_buf[64],
                        data_buf[65],
                        data_buf[66],
                        data_buf[67],
                    ]);
                    if let Some(ts) = filetime_u64_to_unix_secs(ft) {
                        let raw_name = OsString::from_wide(&name_buf[..name_len as usize])
                            .to_string_lossy()
                            .into_owned();
                        let decoded = rot13_decode(&raw_name);
                        snap.record(&decoded, ts, "UserAssist");
                    }
                }
            }
            unsafe {
                RegCloseKey(hk);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefetch_rot13_filetime_and_usage_classification_work() {
        assert_eq!(
            parse_prefetch_filename("VLC.EXE-A1B2C3D4.pf").as_deref(),
            Some("vlc.exe")
        );
        assert_eq!(parse_prefetch_filename("not_a_prefetch.txt"), None);
        assert_eq!(
            rot13_decode(r"P:\Cebtenz Svyrf\IYP\iyp.rkr"),
            r"C:\Program Files\VLC\vlc.exe"
        );
        // 2026-01-01T00:00:00Z = 1767225600
        let ft = (1_767_225_600u64 + 11_644_473_600u64) * 10_000_000;
        assert_eq!(filetime_u64_to_unix_secs(ft), Some(1_767_225_600));
        assert!(parse_yyyymmdd_to_unix("20250115").is_some());

        let now = 1_800_000_000u64;
        assert_eq!(
            classify_usage(Some(now - 5 * 86_400), None, now),
            (AppUsageStatus::Active, Some(5))
        );
        assert_eq!(
            classify_usage(Some(now - 45 * 86_400), None, now),
            (AppUsageStatus::RarelyUsed, Some(45))
        );
        assert_eq!(
            classify_usage(Some(now - 120 * 86_400), None, now),
            (AppUsageStatus::UnusedRecommendRemove, Some(120))
        );
        assert_eq!(
            classify_usage(None, Some(now - 95 * 86_400), now),
            (AppUsageStatus::UnusedRecommendRemove, Some(95))
        );
    }

    #[test]
    fn splits_quoted_and_unquoted_uninstall_commands_safely() {
        let (p1, a1) =
            split_windows_command_line(r#""C:\Program Files\App\unins000.exe" /SILENT"#).unwrap();
        assert_eq!(p1, r"C:\Program Files\App\unins000.exe");
        assert_eq!(a1, vec!["/SILENT"]);

        let (p2, a2) = split_windows_command_line(r"MsiExec.exe /X{1234-5678}").unwrap();
        assert_eq!(p2, "MsiExec.exe");
        assert_eq!(a2, vec!["/X{1234-5678}"]);
    }
}
