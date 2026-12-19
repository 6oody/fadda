# Decide when estimated reclaim can be shown

- Type: research
- Depends on: Trustworthy cleanup recommendations
- State: open

## Question and evidence required

Is indexed allocation enough, or should verified selected objects get a bounded metadata probe? Compare against ordinary, sparse, compressed, alternate-stream and hardlink fixtures; union ancestor/child selections. Record same-volume vs cross-volume quarantine and signed observed free-space changes. With partial or unsupported data, show logical size and withhold the forecast. Do not add per-file opens to the scan hot path by default.

## Separate capacity from caller headroom

Windows’ [GetDiskFreeSpaceExW](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getdiskfreespaceexw) mixes potentially quota-limited caller totals with actual volume free bytes. Subtracting those does not establish volume used, even if the arithmetic appears balanced. Native Cleaner therefore shows measured volume free, if available, without claiming usage. Keep unknown distinct from known zero. This does not change the raw compatibility fields or write policy.

A future standard-user NTFS fixture can evaluate optional [GetDiskSpaceInformationW](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getdiskspaceinformationw) (Windows 10 build 17763+) without raising the minimum loader version. Keep direct used, actual free and caller headroom from the same sample separate; report unknown on unavailable or invalid results. [The exact `628aeb2` tests](https://github.com/6oody/fadda/actions/runs/50522382841/job/155890394912) verified fabricated conversion, independent counters and missing-symbol/error behavior, not any native quota query. Neither actual-used bytes nor a volume free-space delta establishes per-file reclaim or Storage Spaces pool savings.
