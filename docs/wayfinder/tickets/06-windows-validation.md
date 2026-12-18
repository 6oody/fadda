# Specify the Windows evidence required for each build

- Type: research
- Depends on: Performance contract; volume coverage; recommendation proof
- State: open

## Question and evidence required

Extend the exact-commit fixture evidence from 97 hosted tests to multiple volumes, large data, mutated USN, non-NTFS/permission fallback and interruption. Cover protected file hashes, races, restore conflicts, disk-full/failed moves and Unicode/RTL interaction. Name what is verified by Linux, Windows CI, and genuine interactive Windows validation separately. Produce a minimal owner-independent first acceptance slice.

First large correctness profile: 100,000 seeded files on disposable NTFS; compare warm USN output after create/resize/delete/rename/move against an independent manifest and a fresh MFT result. Require expected actual mode and positive applied records; compare both directory totals and per-file/top-file views because the persisted index may not carry the full file catalog. Only then compare timings.
