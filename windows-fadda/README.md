# Fadda (فضّي) — Smart Disk Cleaner (Windows, Pure Rust)

> For the active Windows x64 MSVC build identity and CI evidence, see the [repository overview](../README.md#هوية-البناء-وأدلة-التحقق). This branch is not a release download page.

## Historical architecture notes

This section describes the earlier workspace layout, not current capabilities or policy.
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

## Current cleanup compatibility

The historical direct cleanup CLI mode described above is intentionally refused with exit status 2 before engine initialization. The refusal does not scan, move, purge, or delete files and does not launch another mode. Automation that previously relied on that mode must treat this nonzero result as a failure, not successful cleanup. Use the modern graphical rule-candidate review to review and select items before quarantine.

Analysis, dry-run, and existing Undo remain separate. Dry-run may read or persist analysis and audit information; it is not a zero-I/O promise. The configured quarantine retention duration is still stored, but the current bundled routes do not execute expiry-based automatic deletion. Undo depends on retained data. The historical public executor APIs remain separate from the current bundled quarantine-only reviewed cleanup paths.

## Build on Windows (x64 MSVC)

From `windows-fadda` on a Windows x64 MSVC toolchain:

```powershell
cargo test --workspace
cargo build --release --bin fadda
```

Output: `target\release\fadda.exe`. For exact CI artifacts, unsigned QA packaging, and operator signing gates, see [the installer handoff](installer/RELEASE.md).
