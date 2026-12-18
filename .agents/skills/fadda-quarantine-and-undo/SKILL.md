---
name: fadda-quarantine-and-undo
description: Develop, test or review Fadda mutations, quarantine, retention, successful-path accounting, explicit selection, or Undo.
---

A scan result is never permission to mutate. GUI actions require explicit selection tied to the verified volume and current complete scan. Revalidate the selected object before mutating; default to quarantine, do not fall back to permanent deletion when storage is scarce.

- Retain existing guarded G: write policy until the owner explicitly changes it. Separate browse-only and mutation capability. No tests against real user files or system roots.
- Keep candidate paths separate from the exact proven payload/transaction manifest. Abort stale, remounted, reparse, protected, or unexpected entries; don't broaden a selection when revalidating. Directory copy/rename races need a verified policy, not a claim of atomicity.
- Undo must not overwrite a recreated destination. Keep payload on conflict. For partial success expose only proven successes and re-scan stale inventory. Distinguish irreversible retention purge, quarantine and restore.
- Run hash round-trip and conflict tests on disposable Windows NTFS, including locked files, late directory changes, insufficient space, partial copies, failed destination and canceled operations.
