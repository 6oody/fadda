# Choose and prove all-volume scan coverage

- Type: research
- Depends on: —
- State: open

## Question and evidence required

Which fixed, removable, mounted, inaccessible and non-NTFS local volumes belong to the default full scan? Prototype bounded per-volume inventory and cancellation on a disposable multi-volume topology. Verify an explicit status for every requested/excluded drive; no result may be attributed to another mount or used for cleanup after cancellation or unverified completeness. Compare concurrency on the same physical disk and across separate disks. Keep network/cloud scans out of the default pending evidence and owner choice.

## First implementation slice

A testable batch coordinator now orders volume identities, separates progress and immutable completed snapshots, accepts cancellation outside the worker queue, and rejects stale or replayed events. This seam does not yet change the production UI or scan multiple drives. Next wire a read-only transport and add Windows fixtures for different filesystems, remounts and cancellation.

## Metadata-walk baseline

`--analyze-all-local` is an opt-in Windows reference path for fixed drive-letter volumes. It checks mount identity and reports per-volume counts and status using a metadata walk, with Ctrl+C cancellation and no cleanup engine or authorization. It is not the fast MFT/USN path and is not wired into the existing GUI. Future MFT/USN batch integration must be checked against this independent inventory baseline where both paths cover the same scope.

## Bounded MFT census core

A separate read-only NTFS census now validates an authoritative extent map and geometry, limits each read request to 1 MiB, checks cancellation at chunk boundaries and reports partial or interrupted states without emitting cleanup tokens. Synthetic tests cover fragmented and malformed maps, corruption, short reads and cancellation. The verified Windows transport and real per-volume browse results remain separate work; the census count alone is not a file inventory or latency claim.

## Hosted handle outcome and next experiment

The exact hosted [metadata handle probe](https://github.com/6oody/fadda/actions/runs/50295565994/job/155136326038) returned `unavailable` with Windows error 5 at `$MFT` file open, before retrieval or any read. A green probe job is not an available capability. Do not guess extent locations or broaden privileges to turn that into a pass. Evaluate documented [FSCTL_ENUM_USN_DATA](https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-fsctl_enum_usn_data) as a separately labeled, read-only file-identity baseline; it does not prove reclaimable bytes, raw MFT coverage, or cleanup safety. Require explicit terminal status, verified root/volume identity, complete native record parsing and disposable fixture evidence before wiring it into the fast inventory. The existing metadata walk remains the reference fallback.

## Documented enumeration API slice

The [isolated Windows probe](https://github.com/6oody/fadda/actions/runs/50296903712/job/155140817597) reached explicit EOF using the documented USN enumeration API and matched both seeded file IDs, parent IDs and Unicode names. A reusable read-only library adapter now binds requests to the expected NTFS mount, GUID and serial, verifies the mount before and after enumeration, and refuses to return a partial inventory. The probe is wired to test the adapter on the exact build. Performance, bytes/allocations, GUI integration and actionable cleanup remain separate decisions; this is only a filename/identity inventory path.

## Fast metadata CLI slice

The explicit Windows command `--analyze-all-local-fast` requests the verified USN name/identity baseline on fixed NTFS drive-letter roots, in bounded per-volume order. It labels authoritative EOF and elapsed time per completed volume, marks rows and aggregate coverage unknown for any inaccessible/canceled/budget-limited drive, and reports byte/reclaim data as unavailable. It emits no names or paths to telemetry, opens no file contents or cleanup engine, and never silently switches to the independent walk. Native Overview now exposes the name/identity inventory separately; complete all-drive size/recommendation stages and real-device validation remain open.

## Distinguish open failures from errors after opening

[Exact `22c5d75` Windows tests](https://github.com/6oody/fadda/actions/runs/50531365873/job/155918397649) cover a benign synthetic iterator that yields two valid entries around a failure. A WALK report preserves both observed entries, counts the iteration error separately from directory-open failures, and labels coverage partial without presenting a percentage. Older WALK reports with no count are unknown, not zero. A measured zero for both error counts is required for new matched timing receipts but does not itself prove exact complete coverage, verified devices, or safe cleanup. Prior timing receipts are not retrospectively assigned the new field.
