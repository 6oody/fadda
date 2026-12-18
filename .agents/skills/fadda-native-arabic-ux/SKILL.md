---
name: fadda-native-arabic-ux
description: Design and verify Fadda’s Arabic-first native Windows scan, search, recommendation and cleanup interface.
---

Read [the UX decision](../../../docs/wayfinder/tickets/05-ux-flow.md). Preserve native Rust Windows interaction; no WebView unless explicitly requested. Use the simplest flow that exposes what was scanned, what was skipped and what you can safely do.

- Separate drive selection, live progress/cancel, complete inventory, explanations and final quarantine preview. Do not hide uncertainty behind a single percent/full badge. Show the full Windows path in LTR inside the RTL UI.
- Keyboard/focus order needs separately tested behavior, selection and scrolling. No destructive default focus, held-key confirmation or selecting hidden rows. Test no mouse, mixed Arabic/Latin, long paths, and 100/150/200% DPI.
- Never swap “moved to quarantine” for “reclaimed space.” Populate all results progressively without implying recommendation completion. Record which flows were verified interactively versus merely rendered.
