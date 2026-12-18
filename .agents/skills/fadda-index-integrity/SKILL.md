---
name: fadda-index-integrity
description: Review or implement Fadda MFT/USN cache identity, completeness, recovery, or volume switching.
---

Use the verified volume identity and normalized full-root scope, not just the drive letter or journal ID. Reuse only a complete, matching index. Do not promote directory-walk data, a partial scan or an interrupted write to a valid USN base.

- Test fresh cache, unchanged warm scan, representative mutations, journal reset/wrap, move/rename/delete, and drive-letter reuse. Cross-check warm output against an independently built cold oracle.
- Persist verified scan scope and status with the index. Keep offline/expired data visibly stale and out of cleanup authorization. Invalidate before treating a different mount as the same scan.
- Close failed I/O cleanly, report explicit fallback and keep fallback out of MFT/USN comparison. Test ordering-independent path resolution before changing maps that affect iteration order.
- Independently test deep paths, corrupt records, hardlinks, volume identity changes mid-scan and partial data. Do not measure speed by dropping coverage.
