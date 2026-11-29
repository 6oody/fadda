# Fadda (فضّي) — Smart Disk Cleaner (Windows, Pure Rust)

> **اضغط «حلّل»، اضغط «امسح» — المساحة ترجع، وولا برنامج بيتأثر.**

## Architecture (Zero-Dependency Rust Workspace)
- `fadda-core`: Shared types, `StorageRootResolver` (**NEVER writes to C:**; defaults to `G:\FaddaData`), pure-Rust SHA-256, CRC32C, RFC 8032 Ed25519 verifier, JSONL `AuditLog`.
- `fadda-guard` (**P0**): Deterministic Hard Guard (NEVER list for WinSxS, Installer, DriverStore, System32, pagefile, Program Files, personal folders, game saves, browser profiles, reparse points/junctions, and open/locked files).
- `fadda-proof` (**P1**): 28+ Rebuild Proof rules, `CACHEDIR.TAG`, v3 §4.2 Merge Table, and private `ProvenSafeToken` capability type.
- `fadda-index` (**P2**): FRN-keyed persistent `index.db` with CRC32C checksum, schema version, atomic writes, and walk/MFT builder.
- `fadda-usn` (**P3**): NTFS USN Journal watcher (`FSCTL_QUERY_USN_JOURNAL`, `FSCTL_READ_USN_JOURNAL`), dirty-folder propagation, explicit wrap/reset fallbacks, and 100-trial exact-match gate test.
- `fadda-ai` (**P4**): Isolated on-device int8 neural judge (`fadda_model.bin`, ~80 KB < 2 MB, SHA-256 + Ed25519 verified at startup, 180 features, 10 classes + abstain, Arabic templates, shadow mode). **Cannot depend on `fadda-exec`.**
- `fadda-netref` (**P5**): Isolated signed reference pack client + anti-rollback counter + atomic swap + permanent local cache + opt-in salted-SHA-256 basename-only live query. **Cannot depend on `fadda-exec`.**
- `fadda-exec`: Safe executor requiring `ProvenSafeToken`, re-running Guard + Rebuild Proof before every delete, 30-day non-C: quarantine with Undo, critical-free-space SAFE bypass, and volume-measured freed bytes.
- `fadda-ui`: Native Win32 Arabic-first RTL GUI (`WS_EX_LAYOUTRTL`) with two big buttons («حلّل» & «امسح»).
- `fadda-cli`: Main binary (`fadda.exe`) with GUI, `--analyze`, `--delete`, `--dry`, `--bench`, and `--selftest`.

## Build & Verify (Linux -> Windows x86_64-pc-windows-gnu)
```bash
bash scripts/build_windows.sh
```
On Windows (`DESKTOP-SHT4V9P`):
```powershell
.\scripts\sign_and_release.ps1
```
