**Source audit result: four directory-creation sites, one log-create/append site, and one write-capable Win32 open probe. None enforces “G: only, and G: must not resolve to C:.”** There is no copy, rename, move, or deletion syscall in these three files. In particular, `HardGuard::check` returns a verdict; it does not perform the deletion mentioned in its comment.

### 1. Mutation inventory

Line counts below are the supplied tree’s counts, not counts from a checkout. Locations are identified by function and expression against the pasted text.

| File | Function and destination | Existing protection | Finding |
|---|---|---|---|
| `fadda-core/src/storage.rs` (117 lines) | `StorageRootResolver::resolve`: `create_dir_all(&p)` where `p = FADDA_DATA_DIR` | Rejects a string beginning with `C:` or `c:` | **Unsafe.** Accepts other drives, relative paths, network/device paths, and ancestors that redirect the create. |
| Same | `create_dir_all(&target)` where `target = exe.parent().join("data")` | Same two-byte check on the parent | **Unsafe.** Neither the parent nor an existing `data` child is established to be on the permitted volume. |
| Same | `create_dir_all(&target)` where `target = <candidate>:\FaddaData` | Tries G, then D–Z; checks whether the drive root exists | **Unsafe.** Other drives are deliberately accepted. Existence proves neither identity nor safety. |
| Same | Non-Windows `create_dir_all(&p)` where `p = temp_dir().join("fadda_data_test")` | None | **Unsafe fallback.** This is `cfg(not(windows))`, **not** `cfg(test)`. |
| `fadda-core/src/audit.rs` (51 lines) | `AuditLog::record`: `.create(true).append(true).open(&self.path)`, followed by `f.write_all(...)` | None; `AuditLog::new` accepts any `PathBuf` | **Unsafe.** The open itself can create the file. Checking after opening is too late. The `target` argument is JSON data, **not** another output path. |
| `fadda-guard/src/lib.rs` (456 lines) | `is_file_locked`: `CreateFileW(path, GENERIC_WRITE, 0, …, OPEN_EXISTING, …)` | Runs after string rules and *leaf* metadata inspection | **Write-capable handle, not an observed write.** `OPEN_EXISTING` does not create or truncate, and this code never calls `WriteFile`. A lock probe nevertheless has no reason to acquire write access on C:. |
| Same | `HardGuard::check` verdict for a prospective destructive source | Protected-name rules; reparse check on leaf; `NotFound` falls through to `Allow` | **Not a write-volume guard.** Explicit tests expect four C: paths to pass. An ordinary file beneath a junction need not itself have the reparse attribute. An absent item should not receive a positive full destructive-candidate verdict. |

`StorageRoot`’s eleven accessors construct paths only: `index.db`, `refpack.bin`, `refpack_state.bin`, `netref_cache.bin`, `quarantine`, `audit.jsonl`, `shadow_report.jsonl`, `last_scan_completeness.json`, `last_cold_completeness.json`, `settings.json`, and `moved_folders.json`. None opens anything. **None confers write authorization on a caller.** `StorageRoot.root` is public, and even a privately constructed valid root would not make a later path-based open safe.

### 2. What the proposed search misses

- In **these files**, it finds the four directory creates, the temp fallback, and the audit I/O. It misses `CreateFileW` and its desired-access, share-mode, and creation-disposition arguments. It also misses unsafe **authorization decisions**: the C: cache exception, the `NotFound` fallthrough, and the fact that `symlink_metadata(path)` examines only the final component.
- **No copy destination or rename/delete operand is present here to patch.** In the rest of the workspace, a copy mutates its **destination**; a rename mutates **both source and destination namespaces** and may replace an existing destination; deletion mutates the **source namespace**. Quarantine and undo need both-operand review in both directions. A copy-then-delete “move” needs two separate enforcement points.
- For the remaining audit, include Rust `copy`, `rename`, `remove_*`, `set_len`, permissions/attribute changes, links, writable mappings, and `File::options`; Win32 `CreateFile*`, `CopyFile*`, `MoveFile*`, `ReplaceFile*`, `DeleteFile*`, `RemoveDirectory*`, `SetFileInformationByHandle`, and native `Nt*` wrappers; and indirect outputs such as database opens, image encoders, redirected subprocess output, and shell operations. Search the **workspace**, then follow wrappers and aliases. A hit count is not evidence of coverage.

### 3. Proposed patch

A `validate_write_path(path)?; fs::create_dir_all(path)?` substitution is **not** the exact fix: another process can replace a checked directory before the second call. The patch below instead uses the local NT volume device identified by G:, rejects C: if it names that same device, and requests `OBJ_DONT_REPARSE` **on the actual native open/create**. It deliberately fails closed for `SUBST`, network mappings, ambiguous path syntax, unrecognized device names, and non-Windows hosts. The audit write uses the handle returned by that open; it does not reopen the DOS path. This is a restrictive implementation for the requested G:-only policy, not a general Windows path resolver.

The preflight in `HardGuard` remains a **candidate check only**. No change to these three files can make a later, uninspected `remove_file(path)` or `rename(src, dst)` race-safe.

```diff
--- a/windows-fadda/crates/fadda-core/src/storage.rs
+++ b/windows-fadda/crates/fadda-core/src/storage.rs
@@ -1,10 +1,11 @@
-use std::fs;
 use std::io;
 use std::path::{Path, PathBuf};
 
+#[path = "write_guard.rs"]
+pub mod write_guard;
+
 /// Resolves Fadda's working/staging root.
-/// SAFETY RULE: NEVER write index.db, logs, cache, or staging files to C:.
-/// Prefers FADDA_DATA_DIR (if not C:), then G:\FaddaData, then any non-C: fixed drive.
+/// G: only. Failure means no persistent root; never substitute a temp directory.
 #[derive(Debug, Clone)]
 pub struct StorageRoot {
     pub root: PathBuf,
@@ -61,49 +62,22 @@
     pub fn resolve() -> io::Result<StorageRoot> {
-        if let Ok(env_dir) = std::env::var("FADDA_DATA_DIR") {
-            let p = PathBuf::from(&env_dir);
-            if Self::is_c_drive(&p) {
-                return Err(io::Error::new(
-                    io::ErrorKind::PermissionDenied,
-                    "Safety violation: FADDA_DATA_DIR cannot reside on C:",
-                ));
-            }
-            fs::create_dir_all(&p)?;
-            return Ok(StorageRoot { root: p });
+        fn prepare(root: PathBuf) -> io::Result<StorageRoot> {
+            write_guard::create_dirs(&root)?;
+            Ok(StorageRoot { root })
         }
 
-        #[cfg(windows)]
-        {
-            // Portable installs must not depend on permission to create a drive-root folder.
-            // In particular, G:\FaddaTask is shared while G:\FaddaData may not be.
-            if let Ok(exe) = std::env::current_exe() {
-                if let Some(parent) = exe.parent() {
-                    if !Self::is_c_drive(parent) {
-                        let target = parent.join("data");
-                        fs::create_dir_all(&target)?;
-                        return Ok(StorageRoot { root: target });
-                    }
-                }
-            }
-            // Prefer G: (user's 1 TB HDD), then D..Z (never C:)
-            let mut candidates = vec!['G'];
-            for letter in 'D'..='Z' {
-                if letter != 'G' {
-                    candidates.push(letter);
-                }
-            }
-            for drv in candidates {
-                let root_str = format!("{}:\\", drv);
-                if Path::new(&root_str).exists() {
-                    let target = PathBuf::from(format!("{}:\\FaddaData", drv));
-                    if fs::create_dir_all(&target).is_ok() {
-                        return Ok(StorageRoot { root: target });
-                    }
-                }
-            }
-            Err(io::Error::new(
-                io::ErrorKind::PermissionDenied,
-                "No writable non-C: storage. Place fadda.exe on a writable non-C: drive or set FADDA_DATA_DIR.",
-            ))
+        if let Some(dir) = std::env::var_os("FADDA_DATA_DIR") {
+            // An explicitly invalid selection is an error, not a fallback request.
+            return prepare(PathBuf::from(dir));
         }
 
-        #[cfg(not(windows))]
-        {
-            let p = std::env::temp_dir().join("fadda_data_test");
-            fs::create_dir_all(&p)?;
-            Ok(StorageRoot { root: p })
+        if let Ok(exe) = std::env::current_exe() {
+            if let Some(parent) = exe.parent() {
+                if let Ok(root) = prepare(parent.join("FaddaData")) {
+                    return Ok(root);
+                }
+            }
         }
+        prepare(PathBuf::from(r"G:\FaddaData"))
     }
 }
```

```diff
--- a/windows-fadda/crates/fadda-core/src/audit.rs
+++ b/windows-fadda/crates/fadda-core/src/audit.rs
@@ -1,4 +1,4 @@
-use std::fs::{File, OpenOptions};
+use crate::storage::write_guard;
 use std::io::{self, Write};
 use std::path::PathBuf;
 use std::time::{SystemTime, UNIX_EPOCH};
@@ -18,10 +18,7 @@
             .duration_since(UNIX_EPOCH)
             .map(|d| d.as_secs())
             .unwrap_or(0);
-        let mut f: File = OpenOptions::new()
-            .create(true)
-            .append(true)
-            .open(&self.path)?;
+        let mut f = write_guard::open_append(&self.path)?;
         let line = format!(
             "{{\"ts\":{},\"event\":\"{}\",\"target\":\"{}\",\"verdict\":\"{}\",\"detail\":\"{}\"}}\n",
             ts,
```

```diff
--- /dev/null
+++ b/windows-fadda/crates/fadda-core/src/write_guard.rs
@@ -0,0 +1,223 @@
+//! Restrictive G:-only persistence primitives. Never reopen a validated DOS path to write.
+use std::{fs::File, io, path::Path};
+
+fn denied() -> io::Error {
+    io::Error::new(io::ErrorKind::PermissionDenied, "G: write policy denied path")
+}
+
+// Parse before normalization: do not silently discard traversal, stream or device syntax.
+fn parts(path: &Path) -> io::Result<Vec<&str>> {
+    let s = path.to_str().ok_or_else(denied)?;
+    let b = s.as_bytes();
+    if b.len() < 4 || !b[0].eq_ignore_ascii_case(&b'G') || b[1] != b':' ||
+        !matches!(b[2], b'\\' | b'/') {
+        return Err(denied());
+    }
+    s[3..].split(['\\', '/']).map(|part| {
+        if part.is_empty() || part.ends_with([' ', '.']) ||
+            part.chars().any(|c| c.is_control() || "<>:\"|?*".contains(c)) {
+            Err(denied())
+        } else {
+            Ok(part)
+        }
+    }).collect()
+}
+
+#[cfg(not(windows))]
+fn unavailable(path: &Path) -> io::Error {
+    let _ = parts(path);
+    denied()
+}
+
+#[cfg(not(windows))]
+pub fn validate_write_path(path: &Path) -> io::Result<()> {
+    Err(unavailable(path))
+}
+
+#[cfg(not(windows))]
+pub(super) fn open_append(path: &Path) -> io::Result<File> {
+    Err(unavailable(path))
+}
+
+#[cfg(not(windows))]
+pub(super) fn create_dirs(path: &Path) -> io::Result<()> {
+    Err(unavailable(path))
+}
+
+#[cfg(windows)]
+pub use win::validate_write_path;
+#[cfg(windows)]
+pub(super) use win::{create_dirs, open_append};
+
+#[cfg(windows)]
+mod win {
+    use super::*;
+    use std::{ffi::c_void, mem::size_of, os::windows::io::FromRawHandle, ptr};
+
+    type Handle = *mut c_void;
+
+    #[repr(C)]
+    struct UnicodeString {
+        length: u16,
+        maximum_length: u16,
+        buffer: *mut u16,
+    }
+
+    #[repr(C)]
+    struct ObjectAttributes {
+        length: u32,
+        root: Handle,
+        name: *mut UnicodeString,
+        attributes: u32,
+        security: Handle,
+        qos: Handle,
+    }
+
+    #[repr(C)]
+    struct IoStatus {
+        status_or_pointer: usize,
+        information: usize,
+    }
+
+    #[link(name = "kernel32")]
+    extern "system" {
+        fn QueryDosDeviceW(name: *const u16, target: *mut u16, size: u32) -> u32;
+    }
+
+    #[link(name = "ntdll")]
+    extern "system" {
+        fn NtCreateFile(
+            handle: *mut Handle, access: u32, attrs: *mut ObjectAttributes,
+            status: *mut IoStatus, allocation: *const i64, file_attrs: u32,
+            share: u32, disposition: u32, options: u32, ea: Handle, ea_len: u32,
+        ) -> i32;
+        fn RtlNtStatusToDosError(status: i32) -> u32;
+    }
+
+    fn device(letter: u8) -> io::Result<String> {
+        let name = [u16::from(letter), u16::from(b':'), 0];
+        let mut buf = [0u16; 4096];
+        let n = unsafe { QueryDosDeviceW(name.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
+        if n == 0 {
+            return Err(io::Error::last_os_error());
+        }
+        let end = buf[..n as usize].iter().position(|&x| x == 0).ok_or_else(denied)?;
+        let name = String::from_utf16(&buf[..end]).map_err(|_| denied())?;
+        let id = name.strip_prefix(r"\Device\HarddiskVolume").ok_or_else(denied)?;
+        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
+            return Err(denied());
+        }
+        Ok(name)
+    }
+
+    fn volume() -> io::Result<String> {
+        let g = device(b'G')?;
+        if g == device(b'C')? { Err(denied()) } else { Ok(g) }
+    }
+
+    const OPEN: u32 = 1;
+    const OPEN_IF: u32 = 3;
+    const DIR: u32 = 1;
+    const NON_DIR: u32 = 0x40;
+    const READ_ATTR: u32 = 0x80;
+    const APPEND: u32 = 4;
+
+    fn open(name: &str, access: u32, disposition: u32, options: u32) -> io::Result<File> {
+        let mut wide: Vec<u16> = name.encode_utf16().collect();
+        let length = u16::try_from(wide.len() * 2).map_err(|_| denied())?;
+        let mut string = UnicodeString { length, maximum_length: length, buffer: wide.as_mut_ptr() };
+        let mut attrs = ObjectAttributes {
+            length: size_of::<ObjectAttributes>() as u32,
+            root: ptr::null_mut(),
+            name: &mut string,
+            attributes: 0x40 | 0x1000, // OBJ_CASE_INSENSITIVE | OBJ_DONT_REPARSE
+            security: ptr::null_mut(),
+            qos: ptr::null_mut(),
+        };
+        let mut handle = ptr::null_mut();
+        let mut ios = IoStatus { status_or_pointer: 0, information: 0 };
+        let status = unsafe {
+            NtCreateFile(
+                &mut handle, access | 0x0010_0000, // SYNCHRONIZE
+                &mut attrs, &mut ios, ptr::null(), 0,
+                3, // FILE_SHARE_READ | FILE_SHARE_WRITE; no delete sharing
+                disposition, options | 0x20, // FILE_SYNCHRONOUS_IO_NONALERT
+                ptr::null_mut(), 0,
+            )
+        };
+        if status != 0 {
+            let err = unsafe { RtlNtStatusToDosError(status) };
+            return Err(io::Error::from_raw_os_error(err as i32));
+        }
+        // SAFETY: synchronous successful NtCreateFile transferred one owned handle.
+        Ok(unsafe { File::from_raw_handle(handle) })
+    }
+
+    fn push(name: &mut String, part: &str) {
+        name.push('\\');
+        name.push_str(part);
+    }
+
+    /// Check an EXISTING candidate without obtaining a writable handle.
+    /// Not an ACL guarantee or a capability for a subsequent path-based mutation.
+    pub fn validate_write_path(path: &Path) -> io::Result<()> {
+        let parts = parts(path)?;
+        let mut name = volume()?;
+        for p in parts { push(&mut name, p); }
+        open(&name, READ_ATTR, OPEN, 0).map(drop)
+    }
+
+    pub(crate) fn open_append(path: &Path) -> io::Result<File> {
+        let parts = parts(path)?;
+        let mut name = volume()?;
+        for p in parts { push(&mut name, p); }
+        open(&name, APPEND, OPEN_IF, NON_DIR)
+    }
+
+    pub(crate) fn create_dirs(path: &Path) -> io::Result<()> {
+        let parts = parts(path)?;
+        let mut name = volume()?;
+        let last = parts.len() - 1;
+        for (i, p) in parts.into_iter().enumerate() {
+            push(&mut name, p);
+            // Require add-file and add-subdirectory rights on the selected root.
+            let access = if i == last { READ_ATTR | 2 | 4 } else { READ_ATTR };
+            drop(open(&name, access, OPEN_IF, DIR)?);
+        }
+        Ok(())
+    }
+}
+
+#[cfg(test)]
+mod tests {
+    use super::*;
+
+    #[test]
+    fn rejects_other_volumes_and_ambiguous_names() {
+        for p in [
+            r"C:\a", r"D:\a", r"G:a", r"\a", r"a", r"\\server\share\a",
+            r"\\?\G:\a", r"G:\", r"G:\..\a", r"G:\a:b", r"G:\x. \y",
+        ] {
+            assert!(parts(Path::new(p)).is_err(), "{p}");
+        }
+        assert!(parts(Path::new(r"g:\FaddaData\audit.jsonl")).is_ok());
+    }
+
+    #[cfg(not(windows))]
+    #[test]
+    fn no_host_temp_fallback() {
+        assert!(create_dirs(Path::new(r"G:\FaddaData")).is_err());
+    }
+
+    #[cfg(windows)]
+    #[test]
+    fn explicit_c_is_denied_without_creating_a_probe() {
+        assert!(open_append(Path::new(r"C:\fadda-must-not-create")).is_err());
+    }
+}
```

```diff
--- a/windows-fadda/crates/fadda-guard/src/lib.rs
+++ b/windows-fadda/crates/fadda-guard/src/lib.rs
@@ -273,6 +273,11 @@
         if !fast.is_allowed() {
             return fast;
         }
+
+        // This verdict is a candidate filter, not permission to unlink by DOS path.
+        if fadda_core::storage::write_guard::validate_write_path(path).is_err() {
+            return GuardVerdict::Block("Not an existing item on the permitted G: volume");
+        }
 
         // 6. Single-syscall reparse point / symlink / junction refusal (fail-closed on unreadable metadata)
         match fs::symlink_metadata(path) {
@@ -285,9 +290,6 @@
                     return GuardVerdict::Block("File is currently open or locked by a process");
                 }
             }
-            Err(e) if e.kind() == io::ErrorKind::NotFound => {
-                // Path does not exist yet (e.g. unit tests or already removed)
-            }
             Err(_) => return GuardVerdict::Block("Unreadable metadata (fail-closed)"),
         }
 
@@ -13,7 +13,6 @@
 
 use std::fs;
-use std::io;
 use std::path::Path;
 
 #[derive(Debug, Clone, PartialEq, Eq)]
 pub enum GuardVerdict {
@@ -327,7 +327,7 @@
         ) -> isize;
         fn CloseHandle(hObject: isize) -> i32;
     }
-    const GENERIC_WRITE: u32 = 0x4000_0000;
+    const GENERIC_READ: u32 = 0x8000_0000;
     const OPEN_EXISTING: u32 = 3;
     const INVALID_HANDLE_VALUE: isize = -1;
     let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
@@ -335,7 +335,7 @@
     let h = unsafe {
         CreateFileW(
             wide.as_ptr(),
-            GENERIC_WRITE,
+            GENERIC_READ,
             0,
             core::ptr::null_mut(),
             OPEN_EXISTING,
@@ -443,5 +443,9 @@
-                HardGuard::check(&PathBuf::from(p)).is_allowed(),
-                "Must allow documented cache path: {p}"
+                HardGuard::check_path_rules(Path::new(p)).is_allowed(),
+                "Read-only scan classifier should recognize documented cache: {p}"
+            );
+            assert!(
+                !HardGuard::check(Path::new(p)).is_allowed(),
+                "A cache classification must not authorize a C: mutation: {p}"
             );
         }
     }
```

### 4. Verification boundary

**This is a proposed source patch, not a completed Step 2.** I have not applied it or run `git apply --check`, rustfmt, Cargo, a Windows test, CI, or an executable. In particular:

- The patch assumes `fadda-core` exports `storage` and `fadda-guard` already depends on `fadda-core` under its normal crate name. The relevant manifest and `fadda-core/src/lib.rs` bodies were not supplied here.
- The native FFI declarations, append behavior, `OBJ_DONT_REPARSE` behavior on the supported Windows build/filesystem, and rejection of mounted volumes, junction ancestors, and reparse leaves require Windows verification. The lexical tests are **not** substitutes for those tests. The device comparison assumes stable, ordinary local drive assignments, not administrative drive remapping during an operation.
- A successful `validate_write_path` in this patch means **existing candidate on the permitted namespace**, not “this caller has every required write/delete right.” The actual create/append requests enforce the rights for those operations. There is not yet a guarded rename, unlink, copy, or quarantine primitive for other crates.
- Existing callers that expect a usable host temp root, synthetic nonexistent paths to pass `HardGuard::check`, or CI output under an arbitrary checkout drive may need changes. CI must not solve that by weakening production policy. Returning `Err` from the resolver is fail-closed **in this file**; whether the application enters usable read-only mode, exits, or attempts another fallback is determined by callers not supplied here.
- The historical Step 1 Cargo checks, remote-head verification, baseline commit/push confirmation, CI query, and artifact size/hash verification remain pending. No PC action or screenshot is needed.