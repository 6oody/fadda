---
name: fadda-disk-space-truth
description: Review Fadda scan totals, estimated reclaim, allocation, duplicate accounting, quarantine receipts, or observed free-space change.
---

Read [the accounting decision](../../../docs/wayfinder/tickets/04-space-accounting.md). Keep logical length, allocated size, estimated reclaim and observed volume change distinct. Unknown is not zero.

- Union selected roots before summing. Where verified, account for hardlink aliases by volume identity and file ID and count a payload as reclaimable only if all relevant links are removed. Treat unknown coverage as partial.
- Preserve fast discovery. Probe metadata on demand in a bounded worker; do not add per-file opens to the hot path. Model sparse/compressed files, streams and shared extents only when supported and verified.
- Same-volume quarantine does not free the payload. Cross-volume quarantine may free source space and cost destination space. Report separately; never use moved logical bytes as reclaimed bytes.
- Read the same Windows counter before/after per affected volume and preserve signed observations. Background activity prevents exact attribution. Regression cases include failed reads, zero/reduced/increased free space, hardlinks, overlap, sparse/compression, denied access, and unsupported filesystems.
