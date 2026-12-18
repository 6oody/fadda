# Specify the Windows evidence required for each build

- Type: research
- Depends on: Performance contract; volume coverage; recommendation proof
- State: open

## Question and evidence required

Extend the exact-commit fixture evidence from 97 hosted tests to multiple volumes, large data, mutated USN, non-NTFS/permission fallback and interruption. Cover protected file hashes, races, restore conflicts, disk-full/failed moves and Unicode/RTL interaction. Name what is verified by Linux, Windows CI, and genuine interactive Windows validation separately. Produce a minimal owner-independent first acceptance slice.

First large correctness profile: 100,000 seeded files on disposable NTFS; compare warm USN output after create/resize/delete/rename/move against an independent manifest and a fresh MFT result. Require expected actual mode and positive applied records; compare both directory totals and per-file/top-file views because the persisted index may not carry the full file catalog. Only then compare timings.

## Offline read qualification (separate from performance and cleanup)

Passing a synthetic test qualifies Fadda's routing, requested access, or fail-closed decision. It does not demonstrate how a cloud filter, remote store, or provider would behave. Do not simulate a real placeholder by changing attributes on a user's files. Keep these cases separate from performance A/B runs.

| Route | Allowed source activity | Qualification and boundary |
|---|---|---|
| Profile advisory CLI and native Overview | Scoped GUID-rooted directory enumeration, read-attributes handles, embedded model/reference data | Zero file-data opens/reads, magic-header peeks, tag reads, index/storage writes, or cleanup tokens. An unavailable item omits its observation; cancellation or invalid scope discards the report. |
| Standalone all-local inventory | Fixed local GUID metadata; experimental fast mode returns names/identities | No content read or cleanup authority. Reject/skip blocked attributes where available; no provider guarantee from an ordinary directory enumeration. The fast mode does not establish file-byte coverage. |
| Explicit duplicate verification | Bounded content reads from the caller's named, verified local-file handles | This route is not metadata-only. No inferred paths, write/delete sharing, cleanup grants, or reported matches for an unverified pair. No blanket no-hydration claim. |
| Legacy Engine and Cleaner analysis | Scoped inventory, local index/report persistence, optional adaptive AI header peeks, and bounded cache-tag evidence reads | Does not qualify as metadata-only or no-hydration. Do not reuse a benchmark of only the walker as evidence about the Engine. No changes to the existing cleanup-policy boundary. |
| Cache-tag proof and recheck | At most 4 KiB accepted tag bytes, plus one extra byte to detect oversize | Request native no-follow/no-recall, then reject unavailable attributes and non-single-link handles before reading. A failed or changed tag does not grant or preserve that proof, and may not switch to another proof. |
| Quarantine, purge and Undo | Explicitly chosen mutation under existing G:-only and proof rules | Separate test and permission lane. Read-only route qualification establishes nothing about mutation. |

Acceptance fixtures, without providers, network or user data:

1. Unit-test synthetic reparse, offline, recall-on-open, and recall-on-data-access attribute masks separately and combined with ordinary attributes. Distinguish directory-enumeration flags from what a finalized handle reports. Use an I/O spy to assert no child traversal or identity/content open after a walker rejection; missing or unknown metadata must not be counted as confirmed inventory. Preserve the existing ordinary disposable fixture as a positive control.
2. Assert exact Win32 advisory open flags and read-attributes-only access. The advisory's embedded inference must use no-peek features. Run the existing disposable X/Y cases as positive scoped metadata controls, including cancellation, cross-binding rejection, unchanged fixture manifests, and no storage or action tokens. Unchanged manifests alone do not establish zero file-data reads.
3. For the tag, add pure cases for every blocked flag, zero/one/multiple links, valid versus changed digest, and overlength rejection. In future hosted coverage use only an ordinary single-link tag on the owned G: fixture. Assert no content read after the synthetic gate rejects a handle. Do not create a provider placeholder.
4. For legacy adaptive headers, instrument an injected synthetic reader rather than opening unavailable files. Cover a required protected header, an unavailable/denied sample, a no-probe branch, and a cached verdict produced under a different policy. Until the end-to-end read contract is proven, do not replace a protecting header read with a skipped sample or missing AI and call the same candidate SAFE. Any future restricted action lane should abstain on missing required evidence and must not reuse weaker cached evidence.

Microsoft documents [native no-recall open options](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntifs/nf-ntifs-ntcreatefile) separately from [Win32 flags](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew). In particular, [recall-on-open metadata can be enumeration-only](https://learn.microsoft.com/en-us/windows/win32/fileio/file-attribute-constants); an attribute check after open cannot prove zero recall.
