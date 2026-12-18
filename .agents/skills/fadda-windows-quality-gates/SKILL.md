---
name: fadda-windows-quality-gates
description: Validate Fadda changes on the exact Windows release candidate and reconcile unit, fixture, interaction, install and performance evidence.
---

Read [the validation decision](../../../docs/wayfinder/tickets/06-windows-validation.md). Run formatting, Clippy, workspace tests, release build and relevant disposable NTFS fixtures. Cross-target checking from Linux is not Windows execution.

- Pin commit, executable SHA, Windows version, Rust version, corpus, scan mode and capabilities. Keep package SHA separate from executable SHA. Preserve failure/skipped states instead of inheriting green from previous binaries.
- Test read-only allowlisted versus protected fixtures, file hashes across dry run/quarantine/Undo, refusal to overwrite, C: guard rejection, no-G behavior, and signed/unsigned install/update/uninstall separately.
- Use exact executable version when comparing performance, test both expected and unexpected permission paths, and add a regression fixture for each real failure exposed by the decision tickets.
- Hosted validation is necessary, not a substitute for real-device beta or interactive Arabic usability evidence.
