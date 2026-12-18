---
name: fadda-all-volume-scan
description: Design or change Fadda drive discovery, NTFS MFT scanning, non-NTFS fallback, cancellation, or RAM-bounded concurrent inventory.
---

Inventory and recommendations are separate phases; independent per-volume results merge without confusing the volumes. Read the [coverage decision](../../../docs/wayfinder/tickets/02-volume-coverage.md) before changing defaults.

- Distinguish enumerated, scanning, complete, partial, inaccessible, canceled and excluded volumes. Unknown filesystem or capacity is not zero and is not an excuse to silently hide a drive.
- Use the existing native Rust MFT path on supported NTFS, not proprietary WizTree code. Preserve an explicit read-only traversal fallback. Do not make admin access a silent assumption.
- Keep heavy I/O away from the UI. Bound concurrency and peak memory, especially across volumes sharing one disk. Compare sequential and bounded parallel scans on shared storage and independent devices.
- Report first result, complete inventory, and complete recommendations separately. A partial result may be browsable but must not mint a cleanup selection.
- Test protected roots, subfolders versus full volumes, non-NTFS, unplug/remount, cancellation, denied access, deep trees and invalid records on isolated fixtures. Never do destructive tests on a real user's drive.
