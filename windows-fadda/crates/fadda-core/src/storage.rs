use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Resolves Fadda's working/staging root.
/// SAFETY RULE: NEVER write index.db, logs, cache, or staging files to C:.
/// Prefers FADDA_DATA_DIR (if not C:), then G:\FaddaData, then any non-C: fixed drive.
#[derive(Debug, Clone)]
pub struct StorageRoot {
    pub root: PathBuf,
}

impl StorageRoot {
    pub fn index_path(&self) -> PathBuf {
        self.root.join("index.db")
    }
    pub fn refpack_path(&self) -> PathBuf {
        self.root.join("refpack.bin")
    }
    pub fn refpack_state_path(&self) -> PathBuf {
        self.root.join("refpack_state.bin")
    }
    pub fn netref_cache_path(&self) -> PathBuf {
        self.root.join("netref_cache.bin")
    }
    pub fn quarantine_dir(&self) -> PathBuf {
        self.root.join("quarantine")
    }
    pub fn audit_log_path(&self) -> PathBuf {
        self.root.join("audit.jsonl")
    }
    pub fn shadow_report_path(&self) -> PathBuf {
        self.root.join("shadow_report.jsonl")
    }
    /// Latest scan completeness state (cold or warm incremental).
    pub fn scan_completeness_path(&self) -> PathBuf {
        self.root.join("last_scan_completeness.json")
    }
    /// Dedicated last FULL (cold MFT or walk) completeness proof — NEVER overwritten by warm runs.
    pub fn cold_completeness_path(&self) -> PathBuf {
        self.root.join("last_cold_completeness.json")
    }
    /// Persisted user settings (theme, RefPack, live query opt-in, quarantine days). Never on C:.
    pub fn settings_path(&self) -> PathBuf {
        self.root.join("settings.json")
    }
    /// Manifest of moved Windows personal shell folders (Desktop/Documents/Downloads/etc.).
    pub fn moved_folders_path(&self) -> PathBuf {
        self.root.join("moved_folders.json")
    }
}

pub struct StorageRootResolver;

impl StorageRootResolver {
    pub fn is_c_drive(path: &Path) -> bool {
        let s = path.to_string_lossy();
        let bytes = s.as_bytes();
        bytes.len() >= 2 && (bytes[0] == b'C' || bytes[0] == b'c') && bytes[1] == b':'
    }

    pub fn resolve() -> io::Result<StorageRoot> {
        if let Ok(env_dir) = std::env::var("FADDA_DATA_DIR") {
            let p = PathBuf::from(&env_dir);
            if Self::is_c_drive(&p) {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Safety violation: FADDA_DATA_DIR cannot reside on C:",
                ));
            }
            fs::create_dir_all(&p)?;
            return Ok(StorageRoot { root: p });
        }

        #[cfg(windows)]
        {
            // Portable installs must not depend on permission to create a drive-root folder.
            // In particular, G:\FaddaTask is shared while G:\FaddaData may not be.
            if let Ok(exe) = std::env::current_exe() {
                if let Some(parent) = exe.parent() {
                    if !Self::is_c_drive(parent) {
                        let target = parent.join("data");
                        fs::create_dir_all(&target)?;
                        return Ok(StorageRoot { root: target });
                    }
                }
            }
            // Prefer G: (user's 1 TB HDD), then D..Z (never C:)
            let mut candidates = vec!['G'];
            for letter in 'D'..='Z' {
                if letter != 'G' {
                    candidates.push(letter);
                }
            }
            for drv in candidates {
                let root_str = format!("{}:\\", drv);
                if Path::new(&root_str).exists() {
                    let target = PathBuf::from(format!("{}:\\FaddaData", drv));
                    if fs::create_dir_all(&target).is_ok() {
                        return Ok(StorageRoot { root: target });
                    }
                }
            }
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "No writable non-C: storage. Place fadda.exe on a writable non-C: drive or set FADDA_DATA_DIR.",
            ))
        }

        #[cfg(not(windows))]
        {
            let p = std::env::temp_dir().join("fadda_data_test");
            fs::create_dir_all(&p)?;
            Ok(StorageRoot { root: p })
        }
    }
}
