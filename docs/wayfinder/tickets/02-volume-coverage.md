# Choose and prove all-volume scan coverage

- Type: research
- Depends on: —
- State: open

## Question and evidence required

Which fixed, removable, mounted, inaccessible and non-NTFS local volumes belong to the default full scan? Prototype bounded per-volume inventory and cancellation on a disposable multi-volume topology. Verify an explicit status for every requested/excluded drive; no result may be attributed to another mount or used for cleanup after cancellation or unverified completeness. Compare concurrency on the same physical disk and across separate disks. Keep network/cloud scans out of the default pending evidence and owner choice.

## First implementation slice

A testable batch coordinator now orders volume identities, separates progress and immutable completed snapshots, accepts cancellation outside the worker queue, and rejects stale or replayed events. This seam does not yet change the production UI or scan multiple drives. Next wire a read-only transport and add Windows fixtures for different filesystems, remounts and cancellation.
