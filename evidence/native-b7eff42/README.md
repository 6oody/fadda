# Live verification of native Fadda, 1 December 2026

Historical first-deployment snapshot. The later build was deployed and independently retested; current evidence is in `../native-cc781aa/` and `../../VERIFIED-STATE.md`. The binary details below are not the current installed binary.

These observations apply to application code `b7eff42` built from source commit `910540a`, Actions run [46678897097](https://github.com/6oody/fadda/actions/runs/46678897097), artifact `15504212868`.

Deployed executable: `G:\FaddaTask\fadda.exe`, 4,709,888 bytes, SHA-256 `A6779623E27ACCB736718BADFF95434FA548D24AAB317B8BD2C38E5CABD3CC02`. The official ZIP digest, supplied executable checksum and PE32+ x64 header were checked before deployment. Previous exe backup: `G:\FaddaTask\bin\backups\fadda-before-ci46678897097-20261201-182343.exe`, hash `960F7711AC8DC4C217CBEDBEE23A021DEF2127DA5FAC3DDCB27E8AE2C084809E`.

## Native GUI — PASS

`cleaner.png`, `appmove.png`, `undelete.png`, `settings.png` are app-owned framebuffer captures converted losslessly from the emitted BMP files, not host desktop screenshots. `capture-complete.txt` records completion; `capture-hashes.json` records PNG hashes. The agent visually inspected all four images: connected Arabic text, RTL navigation, native cards and clear no-drive error. Cleaner Analyze is disabled when no drives are available. Capture executed no operations.

The Desktop image-reading procedure was unavailable. The agent read base64-encoded image files through the permitted shared folder, transferred them to the conversation environment and inspected the decoded PNGs there. No permission boundary was bypassed.

## Cleaner operational test — PASS

Fixture: `G:\FaddaTask\fixtures\native-b7eff42-20261201-1828`, separate storage beneath that fixture, no existing user data. A single agent-generated random 4096-byte file was first tried as `.bin`; dry-run selected zero SAFE items and made no deletions. Renamed to `.tmp`, it produced one SAFE candidate, rule `user_temp`, whose documented reason is "User temporary files, rebuilt as needed".

The dry-run audit target was checked to be exactly the fixture Temp folder and the scan contained exactly one owned file before actual deletion. `--delete <fixture-scan-root>` moved it into one quarantine slot. The origin and quarantined payload hash were verified. Undo via `POST /api/quarantine/restore-last` in the opt-in developer API restored one item; all three payload SHA-256 values match in `cleaner-result.json`. This was engine/Undo verification, not GUI button interaction.

`cleaner-audit.jsonl` records dry-run and deletion; stdout/stderr logs are included. The subdirectory scan used WALK_FALLBACK, not a volume-wide MFT scan. Source inspection confirmed raw MFT applies only to volume roots. The app's completeness log reports volume G: statistics during the directory scan; these are not a reclaimed-space measurement or a claim of full-volume reconciliation. No C: free-space measurement was performed.

After byte-identical restoration and an empty quarantine were verified, all agent-created fixture files/storage were removed. Evidence was retained separately under `G:\FaddaTask\tmp\verification-b7eff42`. No Fadda processes remained at that point.

## Environment gates

`selftest.stdout.log`: PASS for model/refpack and G: storage.
`drives.stdout.log`: zero bytes — BLOCKED, not PASS.
`environment-gates.json`: non-administrator token and lack of a second shared test-drive destination/dedicated raw test medium. AppMove and Undelete are BLOCKED; no junction move or raw recovery scan was attempted. GetLogicalDrives lists host letters despite Fadda enumeration being empty; the exact cause is not established.

Later builds, even from identical Rust source, need their own binary hash/deployment provenance. These images and payload hashes do not automatically verify a rebuilt executable.
