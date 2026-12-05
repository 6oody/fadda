use std::io;
use std::path::{Path, PathBuf};

#[path = "write_guard.rs"]
pub mod write_guard;

/// Resolves Fadda's working/staging root.
/// G: only. Failure means no persistent root; never substitute a temp directory.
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
        fn prepare(root: PathBuf) -> io::Result<StorageRoot> {
            write_guard::create_dirs(&root)?;
            Ok(StorageRoot { root })
        }

        if let Some(dir) = std::env::var_os("FADDA_DATA_DIR") {
            // An explicitly invalid selection is an error, not a fallback request.
            return prepare(PathBuf::from(dir));
        }

        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                if let Ok(root) = prepare(parent.join("FaddaData")) {
                    return Ok(root);
                }
            }
        }
        prepare(PathBuf::from(r"G:\FaddaData"))
    }
}
