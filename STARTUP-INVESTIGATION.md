# Native startup verification — 1 December 2026

## Architecture

The required desktop UI is native Rust egui/eframe, not React, a browser, a WebView, or a localhost website. The old web design is a visual reference only. `--serve` is an explicit developer API, not the desktop UI.

The former browser launcher was abandoned after silent browser-discovery/fallback failures. Historical HTTP 200 results did not prove a desktop window. Do not deploy browser runs 46671841830 or 46667304596.

## Latest completed verification

The final live-tested deployment is from source `cc781aa`, green [Actions 46692669876](https://github.com/6oody/fadda/actions/runs/46692669876), artifact `15513860230`. Its executable checksum is `788BB813942D790BF5697506921F05D479A805A84CAB5DFAF35CC6BBBD9343E9` (4,709,888 bytes). It was backed up/deployed and all four native captures, selftest and Cleaner quarantine/Undo were repeated successfully on this exact executable. New payload SHA-256: `74C4697933E78D1C9B75C7FB7CA937F983F5A50575807703E135C874D4EFB809`. See `VERIFIED-STATE.md`, `gate_report.json` and `evidence/native-cc781aa/`.

Desktop rejected the specific AppMove folder-share request because the folder does not exist. The user must create/share it; no unshared folder was created. Undelete remains blocked by the stated raw-media/privilege limitations. Final evidence synchronization is documentation-only `[skip ci]`; no Rust changes or untested binary rebuild.

## First live-tested build (historical, superseded above)

- Application code: `b7eff42`; build source `910540a`.
- Windows Actions [46678897097](https://github.com/6oody/fadda/actions/runs/46678897097): fmt, Clippy, 64 workspace tests, release build and upload passed. Artifact `15504212868`.
- Artifact ZIP SHA-256: `DD1028CEC433BF85E59621B2257F11B261546BD423E4CACF0F90260FAA309AF9`, independently obtained from GitHub API and matched on Windows. Windows download used nightly.link as transport; the official digest was verified before extraction.
- Deployed `G:\FaddaTask\fadda.exe`: 4,709,888 bytes; SHA-256 `A6779623E27ACCB736718BADFF95434FA548D24AAB317B8BD2C38E5CABD3CC02`; supplied checksum and MZ/PE/x64/PE32+ checked.
- Previous bd98ced binary was copied to a unique backup and its checksum matched before replacement. See `gate_report.json`.

## Observed live results

The deployed executable completed native framebuffer capture of Cleaner, AppMove, Undelete and Settings. The agent inspected all four images under `evidence/native-b7eff42/`. Arabic glyphs are connected, RTL navigation is visible, the no-drive error card is explicit and Analyze is disabled with an empty drive list. Capture mode performed no Analyze/Delete/Move/Recover actions. These are application framebuffer captures, not host desktop screenshots or evidence of button interaction.

`--selftest` passed with data on G:. TEMP/TMP and the capture output were on G:.

Cleaner was then exercised separately on an agent-created fixture under `G:\FaddaTask\fixtures`, with its own storage. A single random 4096-byte `.tmp` payload produced SAFE / `user_temp` in dry-run. Actual deletion produced one quarantine slot with the expected origin. The opt-in developer API restored it using `POST /api/quarantine/restore-last`, entirely within ProcessContainer and without a browser. Payload hashes before deletion, in quarantine and after Undo matched. The quarantine was empty, the test fixture was cleaned, and no Fadda process remained. No reclaimed-space claim or C: measurement was made.

## Environment limitations, not successful operations

- `--drives` returned empty stdout. `[Environment]::GetLogicalDrives()` nevertheless returned C/E/G/H/I/J. This is a discrepancy between APIs inside containment, not proof the host has no disks; its precise cause is unconfirmed.
- Only `G:\FaddaTask` is shared as a writable user test root. AppMove requires a second non-C: target. No dummy move or junction/restore operation has been attempted. A specifically shared target folder can unblock that test.
- The process token is not Administrator. No dedicated disposable raw test volume or separately permitted recovery destination is available. Undelete Quick/Deep and real recovery are BLOCKED; no payload was deleted and no raw user volume was scanned.
- Earlier bd98ced safety refusals and older elevated MFT/drives results are historical only, not validation of these operational gates.

No Rust changes were needed for the verified native layout. Later documentation/CI packaging revisions must not silently inherit exact-binary runtime evidence if the binary checksum changes. Follow `NEXT_STEPS.md`; do not ask the user to inspect the GUI or route around Desktop containment.
