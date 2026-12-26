//! Test-only synthetic string corpus and classifier hypothesis. No path is opened.
use fadda_core::SmartFileCategory;
use fadda_index::smart::{
    classify_file_candidate, is_system_protected_path_lower,
    MIN_SMART_CANDIDATE_BYTES, MIN_TRACKED_FILE_BYTES,
};
use std::hint::black_box;
use std::path::Path;

pub fn candidate_classify(
    name: &str,
    full_path: &Path,
    size_bytes: u64,
) -> Option<SmartFileCategory> {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let path_l = full_path.to_string_lossy().to_ascii_lowercase();

    // Never flag protected OS / system core paths as useless files.
    if candidate_guard(&path_l) {
        return None;
    }

    if ext.eq_ignore_ascii_case("dmp")
        || ext.eq_ignore_ascii_case("mdmp")
        || ext.eq_ignore_ascii_case("hdmp")
        || ext.eq_ignore_ascii_case("etl")
        || ext.eq_ignore_ascii_case("log")
        || ext.eq_ignore_ascii_case("tmp")
        || name.starts_with("~$")
    {
        if size_bytes >= MIN_SMART_CANDIDATE_BYTES {
            return Some(SmartFileCategory::LogOrDump);
        }
        return None;
    }

    let is_installer = ext.eq_ignore_ascii_case("msi")
        || ext.eq_ignore_ascii_case("msix")
        || ext.eq_ignore_ascii_case("msixbundle")
        || ext.eq_ignore_ascii_case("iso")
        || ext.eq_ignore_ascii_case("img")
        || ext.eq_ignore_ascii_case("cab")
        || (ext.eq_ignore_ascii_case("exe")
            && (path_l.contains("\\downloads\\")
                || path_l.contains("/downloads/")
                || path_l.contains("\\desktop\\")
                || path_l.contains("/desktop/")
                || path_l.contains("\\temp\\")
                || path_l.contains("/temp/")
                || name.to_ascii_lowercase().contains("setup")
                || name.to_ascii_lowercase().contains("install")
                || name.to_ascii_lowercase().contains("update")));
    if is_installer && size_bytes >= 2 * 1024 * 1024 {
        return Some(SmartFileCategory::OldInstaller);
    }

    let is_archive = ext.eq_ignore_ascii_case("zip")
        || ext.eq_ignore_ascii_case("rar")
        || ext.eq_ignore_ascii_case("7z")
        || ext.eq_ignore_ascii_case("tar")
        || ext.eq_ignore_ascii_case("gz")
        || ext.eq_ignore_ascii_case("bak")
        || ext.eq_ignore_ascii_case("old")
        || ext.eq_ignore_ascii_case("vhd")
        || ext.eq_ignore_ascii_case("vhdx")
        || ext.eq_ignore_ascii_case("vmdk");
    if is_archive && size_bytes >= 5 * 1024 * 1024 {
        return Some(SmartFileCategory::ArchiveOrBackup);
    }

    if size_bytes >= MIN_TRACKED_FILE_BYTES {
        return Some(SmartFileCategory::LargeForgotten);
    }

    None
}

pub fn candidate_guard(path_l: &str) -> bool {
    let normalized;
    let norm = if path_l.contains('/') {
        normalized = path_l.replace('/', "\\");
        normalized.as_str()
    } else {
        path_l
    };
    norm.contains("\\windows\\system32\\")
        || norm.contains("\\windows\\syswow64\\")
        || norm.contains("\\windows\\winsxs\\")
        || norm.contains("\\windows\\servicing\\")
        || norm.contains("\\windows\\boot\\")
        || norm.contains("\\windows\\inf\\")
        || norm.contains("\\windows\\drivers\\")
        || norm.contains("\\windows\\assembly\\")
        || norm.contains("\\windows\\microsoft.net\\")
        || norm.contains("\\system volume information\\")
        || norm.contains("\\program files\\windowsapps\\")
        || norm.contains("\\$extend\\")
        || norm.ends_with("\\pagefile.sys")
        || norm.ends_with("\\hiberfil.sys")
        || norm.ends_with("\\swapfile.sys")
        || norm.ends_with("\\bootmgr")
        || norm.ends_with("\\ntuser.dat")
}


#[derive(Clone, Copy, Debug)]
pub enum Mix {
    Native,
    Forward,
    Half,
    NativeHeavy,
    Balanced,
    SlashLate,
}

#[derive(Clone, Copy)]
pub struct Scenario {
    pub label: &'static str,
    pub n: usize,
    pub mix: Mix,
}

pub const SCENARIOS: [Scenario; 6] = [
    Scenario { label: "native_100k", n: 100_000, mix: Mix::Native },
    Scenario { label: "forward_100k", n: 100_000, mix: Mix::Forward },
    Scenario { label: "half_100k", n: 100_000, mix: Mix::Half },
    Scenario { label: "native_heavy_1m", n: 1_000_000, mix: Mix::NativeHeavy },
    Scenario { label: "balanced_1m", n: 1_000_000, mix: Mix::Balanced },
    Scenario { label: "slash_late_1m", n: 1_000_000, mix: Mix::SlashLate },
];

const DIRS: &[&str] = &[
    "Windows/System32", "Windows/SysWOW64", "Windows/WinSxS", "Windows/Servicing",
    "Windows/Boot", "Windows/INF", "Windows/Drivers", "Windows/Assembly",
    "Windows/Microsoft.NET", "System Volume Information", "Program Files/WindowsApps",
    "$Extend", "Windows/System32x", "Windows/System 32", "Windows/SysWOW64-old",
    "Windows/WinSxSBackup", "Windows/Drivers-archive", "System Volume InformationX",
    "Program Files/WindowsAppsCopy", "$Extend_backup", "Downloads", "Desktop",
    "Temp", "Pictures/مجلد", "مستندات/ملفات", "Users/é/متنوع", "資料/😀/é",
    "Development/dir.with.dots", "Office", "Archive",
];

const NAMES: &[&str] = &[
    "a.dmp", "a.mdmp", "a.hdmp", "a.etl", "a.log", "a.tmp", "~$document.docx",
    "a.msi", "a.msix", "a.msixbundle", "a.iso", "a.img", "a.cab",
    "setup.exe", "INSTALL.EXE", "update.exe", "ordinary.exe", "a.zip",
    "a.rar", "a.7z", "a.tar", "a.gz", "a.bak", "a.old", "a.vhd", "a.vhdx", "a.vmdk",
    "photo.jpeg", "note.txt", "ملف.tar", "😀.LOG", "été.ZIP", ".gitignore", "name.",
    "pagefile.sys", "hiberfil.sys", "swapfile.sys", "bootmgr", "ntuser.dat",
    "pagefile.sys.old", "hiberfil.sysx", "swapfile.sys.bak", "bootmgrx", "ntuser.dat.tmp",
    "setup-ish.exex", "a", "a.b.c", "İnstall.exe", "insTall.exe", "مرحبا",
];

const SIZES: &[u64] = &[
    0, 1, MIN_SMART_CANDIDATE_BYTES - 1, MIN_SMART_CANDIDATE_BYTES,
    MIN_SMART_CANDIDATE_BYTES + 1, MIN_TRACKED_FILE_BYTES - 1,
    MIN_TRACKED_FILE_BYTES, MIN_TRACKED_FILE_BYTES + 1,
    2 * 1024 * 1024 - 1, 2 * 1024 * 1024, 2 * 1024 * 1024 + 1,
    5 * 1024 * 1024 - 1, 5 * 1024 * 1024, 5 * 1024 * 1024 + 1,
    25 * 1024 * 1024, 100 * 1024 * 1024, u64::MAX,
];

fn hash(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[derive(Clone)]
pub struct Row {
    pub path: String,
    pub name: String,
    pub size: u64,
}

fn separators(canonical: &str, mode: Mix, id: usize) -> String {
    let bucket = hash(id as u64 + 21) % 100;
    let style = match mode {
        Mix::Native => 0,
        Mix::Forward => 1,
        Mix::Half => if bucket < 50 { 0 } else { 2 },
        Mix::NativeHeavy => if bucket < 90 { 0 } else if bucket < 95 { 1 } else { 2 },
        Mix::Balanced => if bucket < 50 { 0 } else if bucket < 75 { 1 } else { 2 },
        Mix::SlashLate => 3,
    };
    match style {
        0 => canonical.replace('/', "\\"),
        1 => canonical.to_owned(),
        2 => {
            let mut n = id;
            canonical.chars().map(|c| {
                if c != '/' { return c; }
                n += 1;
                if n % 2 == 0 { '/' } else { '\\' }
            }).collect()
        }
        _ => {
            let last = canonical.rfind('/').unwrap();
            let mut prefix = canonical[..last].replace('/', "\\");
            prefix.push_str(&canonical[last..]);
            prefix
        }
    }
}

pub fn corpus(scenario: Scenario) -> Vec<Row> {
    (0..scenario.n).map(|id| {
        let h = hash(id as u64 + 1);
        let dir = DIRS[(h % DIRS.len() as u64) as usize];
        let mut name = NAMES[((h >> 18) % NAMES.len() as u64) as usize].to_owned();
        if id % 3 == 0 { name.make_ascii_uppercase(); }
        let size = SIZES[((h >> 32) % SIZES.len() as u64) as usize];
        // Synthetic path-like string. No access to a drive, directory, file or provider.
        let canonical = if id % 5 == 0 {
            format!("Q:/sample_{id}/{}//long_مجلد_😀_é_{}_abcdefghijklmnop/{name}", dir, id % 53)
        } else if id % 11 == 0 {
            format!("Q:/{dir}/{name}")
        } else {
            format!("Q:/sample_{id}/{dir}/{name}")
        };
        let path = separators(&canonical, scenario.mix, id);
        Row { path, name, size }
    }).collect()
}

pub fn slash_free(rows: &[Row]) -> usize {
    rows.iter().filter(|r| !r.path.contains('/')).count()
}

pub fn check_guard_text(path: &str) {
    assert_eq!(is_system_protected_path_lower(path), candidate_guard(path), "raw guard input={path:?}");
    let lower = path.to_ascii_lowercase();
    assert_eq!(is_system_protected_path_lower(&lower), candidate_guard(&lower), "lower guard input={lower:?}");
}

pub fn verify_all(rows: &[Row]) {
    for (id, r) in rows.iter().enumerate() {
        let path = Path::new(&r.path);
        let lower = path.to_string_lossy().to_ascii_lowercase();
        assert_eq!(is_system_protected_path_lower(&lower), candidate_guard(&lower), "guard row={id}");
        assert_eq!(
            classify_file_candidate(&r.name, path, r.size),
            candidate_classify(&r.name, path, r.size),
            "category row={id}"
        );
    }
}

pub fn run_classifier(rows: &[Row], candidate: bool) -> u64 {
    // The dispatch is outside the item loop, so both lanes do the same work
    // except for the copied classification function's one guard normalization.
    if candidate {
        run_with(rows, candidate_classify)
    } else {
        run_with(rows, classify_file_candidate)
    }
}

fn run_with<F>(rows: &[Row], f: F) -> u64
where
    F: Fn(&str, &Path, u64) -> Option<SmartFileCategory>,
{
    let mut checksum = 0u64;
    for r in black_box(rows) {
        let result = f(
            black_box(r.name.as_str()),
            black_box(Path::new(&r.path)),
            black_box(r.size),
        );
        let v = result.map_or(0, |c| c as u64 + 1);
        checksum = checksum.wrapping_mul(33).wrapping_add(v);
    }
    black_box(checksum)
}
