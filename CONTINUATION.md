# Fadda (فضّي) v1.7 — continuation notes for the next agent

Smart Disk Cleaner for Windows, pure Rust, zero-dependency workspace.
This repo is the v1.7 source tree as of 29 Nov 2026, published so other agents can continue it.

## Layout

- `crates/` — fadda-cli, fadda-core, fadda-guard, fadda-ai, fadda-exec, fadda-index, fadda-netref, fadda-proof, fadda-ui, fadda-usn
- `assets/` — fadda_model.bin (~80 KB, Ed25519-verified at startup), refpack.bin, gate_report.json
- `ml/train_and_verify.py` — training/verification for the on-device judge
- `scripts/build_windows.sh` — Linux → Windows cross-build; `scripts/sign_and_release.ps1` — sign on Windows
- `installer/fadda.iss` — installer script

## What it is

- **fadda-guard** — deterministic NEVER list (WinSxS, Installer, DriverStore, System32, pagefile, Program Files, personal folders…). StorageRootResolver NEVER writes to C:, defaults to G:\FaddaData.
- **fadda-ai** — on-device int8 neural judge (shadow mode).
- **fadda-exec** — safe executor requiring ProvenSafeToken, 30-day non-C: quarantine with Undo.
- **fadda-ui** — native Win32 Arabic-first RTL GUI with two big buttons («حلّل» & «امسح»).
- **fadda-cli** — main binary (fadda.exe): GUI, --analyze, --delete, --dry, --bench, --selftest.

## Build & deploy (verified route)

Devbox cross-compile (mingw-w64 installed, Rust target x86_64-pc-windows-gnu installed):

```
export RUSTUP_HOME=/tmp/mlai-empty/.rust/rustup
export CARGO_HOME=/tmp/mlai-empty/.rust/cargo
export PATH="/tmp/mlai-empty/.rust/cargo/bin:$PATH"
cargo build --release --target x86_64-pc-windows-gnu
```

Deploy ONLY the compiled .exe to the PC on **G:** (NEVER C:) via `pc-fs put` → `G:\FaddaTask\bin\fadda.exe`.
Temp → `G:\FaddaTask\tmp`; gate outputs → `G:\FaddaTask\gates\`.

## Gate state — fresh 6-gate run, 27 Nov 2026 21:24

- G1 cold scan: PASS, 18,840 ms
- G2 warm scan: PASS, 738/707 ms
- G3 bench: PASS, median 407 ms
- G5 false positives: PASS, 0/0 over 53 shadow lines
- G4 SAFE: 473.8 MB residual, 13 items
- **G6 GUI: FAIL** — process exits ~4 s, "window has no area", no screenshot.

Cause (per agent): `crates/fadda-cli/src/main.rs` falls through unknown args to `run_native_rtl_window(...)`; no `--help`.

## What remains (in order)

1. Real arg parsing + `--help`; unknown args exit 2.
2. Diagnose the GUI exit on AgentDesktop (launch via pc-ui-agent on the hidden desktop, verify live window handle + screenshot).
3. Re-run all 6 gates on the PC and update `assets/gate_report.json`.

Reference build from the 27 Nov run: fadda.exe 839,168 B, sha256 `5D637894F1A02DA5923DA0CEBCEB3442804E3B880B5FE4B0AF200D2640ACC988`.

## Standing rules

- **NEVER write anything to C:** — builds, index, test saves all go to G: or any drive except C:.
- GUI work only via pc-ui-agent launch/screenshot on the hidden AgentDesktop; never run fadda.exe or any GUI from a shell.
- An earlier "all 6 gates PASS" claim (25 Nov) was an unverified session claim — superseded by the 27 Nov run above. Never repeat it as fact.
