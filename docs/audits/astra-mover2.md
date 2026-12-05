**AppMove stays. The supplied implementation does not yet enforce the corrected boundary.** In particular, adding `validate_write_path(dst)?` to `copy_dir_recursive` alone would be unsafe: its **caller** responds to *any* copy error by executing `fs::remove_dir_all(dest_path)`. A destination rejected for writing would still be used for deletion.

I can give the independent command-denial patch below. I cannot give a complete, source-supported patch for items 1–4 and 6 from this file alone. The three `write_guard` function names do not establish their signatures, what handles they return or retain, or whether a subsequent mutation by pathname is protected. Those distinctions matter for this transaction.

### Findings in `windows-fadda/crates/fadda-mover/src/lib.rs`

| Site | Finding and required change |
|---|---|
| `move_path_to_drive` / `move_dir_to_dest_with_verifier` | The outer entry checks for a one-character destination, not verified G:. `subfolder` is joined as a path, and `sanitize_name` permits `..`. The public inner entry bypasses even the outer checks, accepts caller-supplied drive labels, and allows a caller to substitute successful verification. Construct the transaction in one place from actual source and destination identities. Keep the verifier injection private to testing; do not let it replace mandatory junction-target verification. |
| `copy_dir_recursive` / its error handlers | `create_dir_all` and `fs::copy` resolve names independently. Checking G: once does not bind child writes to the chosen destination tree. Exclusively create the destination, create children relative to owned directory handles without following reparses, and copy into newly created files, not pre-existing files. On failure, clean up **only objects acquired by this transaction**. Denial before destination acquisition must perform no cleanup there. |
| `create_ntfs_junction` / `remove_ntfs_junction` | These are public arbitrary-path mutators. `create_dir_all(junction_path)` can create missing ancestors; `CreateFileW` subsequently reopens the leaf. `FILE_FLAG_OPEN_REPARSE_POINT` does not protect the ancestors. Create only the vacant source leaf under the bound source parent and issue the FSCTL on that created directory’s handle. Verify the mount-point tag **and its target identity** before backup deletion. `verify_junction_post_move` currently checks a reparse bit, readability and sizes, not target identity. The non-Windows symlink and success fallbacks do not implement the Windows guard. |
| Source rename, rollback and backup deletion | Derive the backup as a sibling from the actual source leaf without `display()` conversion; require a non-replacing rename. Bind rollback and deletion to the acquired objects. The current rollback ignores junction-removal and backup-rename failures and can delete G: data even if the original path was not restored. A failed rollback must preserve the recoverable copy and report which step failed. |
| `restore_moved_app` | It takes both paths from TSV, removes the alleged junction without verifying it, then calls the same copy routine with a **C:** destination. Making that routine G:-only would make restore fail *after removing the junction*. Restore needs a separate inverse operation: validate the record and live junction against the verified G: object, reconstruct and verify the original tree in its exact backup sibling, remove only the verified junction, then rename that sibling back to the source. That sibling is the inverse of backup deletion, not a general C: staging directory. Do not delete the G: copy on incomplete restoration. |
| `AppMover::new`, `save_moved_records`, audit calls | `AppMover::new` passes a path to `AuditLog::new`; this file contains no audit writer implementation. The actual manifest is `moved_apps.tsv`, despite the JSON comment at line 16. It is rewritten with raw `fs::write`, and save failures are discarded after destructive steps. Audit append needs the guarded append handle; manifest replacement needs guarded create/write/replace on G:, including any temporary file. Persist recoverable transaction state before deleting the backup. TSV fields also need unambiguous encoding or rejection of record delimiters before restore can trust the field boundaries. |
| Four on-disk fixtures in `mod tests` | All four use `temp_dir()` and raw path-based writes and cleanup. Use an exclusively acquired fixture directory on verified G:, guarded fixture writers and owned cleanup. Do not fall back to `%TEMP%`. The two transaction fixtures pass `"C"` for a directory named `drive_c`; relocating that directory to G: does **not** test a cross-volume C: exception. Keep G:-only fixture coverage separate from a real cross-volume test using an explicitly provisioned source tree. |

### Independent patch: deny registry-derived launches

**`uninstall_app` and `repair_app` must be denied.** Guarding the executable path, working directory or audit log cannot constrain writes made by the launched process or the installer service it invokes. These methods should return before launching anything. This hunk does not disable AppMove.

```diff
--- a/windows-fadda/crates/fadda-mover/src/lib.rs
+++ b/windows-fadda/crates/fadda-mover/src/lib.rs
@@ -1616,31 +1616,9 @@
-    /// Launch the official Windows uninstaller for an installed program.
-    pub fn uninstall_app(&self, app: &DetectedApp) -> Result<String, String> {
-        let cmd = app
-            .uninstall_cmd
-            .as_deref()
-            .filter(|s| !s.trim().is_empty())
-            .ok_or_else(|| {
-                format!(
-                    "لا يوجد أمر إزالة مسجل لـ «{}» — يمكنك نقله لقرص آخر بدلاً من ذلك",
-                    app.name
-                )
-            })?;
-        let res = usage::launch_app_command(cmd, "إزالة التثبيت")?;
-        let _ = self
-            .audit
-            .record("uninstall_app", &app.name, "LAUNCHED", cmd);
-        Ok(res)
+    /// Registry-derived uninstallers do not run under the Fadda write guard.
+    pub fn uninstall_app(&self, _app: &DetectedApp) -> Result<String, String> {
+        Err("إزالة التثبيت غير مسموحة: لا يمكن تقييد كتابة برنامج الإزالة.".into())
     }
 
-    /// Launch the official Windows repair / modify wizard for an installed program.
-    pub fn repair_app(&self, app: &DetectedApp) -> Result<String, String> {
-        let cmd = app
-            .repair_cmd
-            .as_deref()
-            .or(app.uninstall_cmd.as_deref())
-            .filter(|s| !s.trim().is_empty())
-            .ok_or_else(|| format!("لا يوجد خيار إصلاح مسجل للبرنامج «{}»", app.name))?;
-        let res = usage::launch_app_command(cmd, "إصلاح البرنامج")?;
-        let _ = self.audit.record("repair_app", &app.name, "LAUNCHED", cmd);
-        Ok(res)
+    /// Registry-derived repair commands have the same unrestricted side effects.
+    pub fn repair_app(&self, _app: &DetectedApp) -> Result<String, String> {
+        Err("الإصلاح غير مسموح: لا يمكن تقييد كتابة برنامج الإصلاح.".into())
     }
```

**Still needed for the complete diff:** the definitions of `fadda_core::storage::write_guard`, `StorageRoot::audit_log_path` and `AuditLog::{new,record}`, plus callers of the public junction helpers, verifier entry and `launch_app_command`. In particular, `lib.rs:24` exposes `usage` and `lib.rs:41` re-exports `launch_app_command`; denying the two methods does not establish that no UI route launches the same registry commands directly. Guard handle lifetime, safe G: replacement/deletion, those alternate callers and full move/restore confinement remain unverified.