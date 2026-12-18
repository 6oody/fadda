# Define the two-second performance contract

- Type: research
- Depends on: —
- State: open

## Question and evidence required

For which specified hardware, file counts and attached local volumes can inventory **and** defensible recommendations complete within two seconds? Compare read-only raw NTFS MFT + USN, indexed updates, and safe walking. Record first result separately so it cannot substitute for completed analysis. The current synthetic baseline used ~8k files, not a whole-PC or competitor comparison. Define a reproducible matrix of 100k/1M/larger entries, SSD/HDD and shared-versus-independent volumes; measure cold Fadda/controlled OS cold, warm unchanged and warm changed. Attach expected/actual coverage, p50/p95, RAM, and final recommendation latency. If the target fails on a configuration, report the actual boundary and choose a staged UI, not a blanket speed claim.

Acceptance detail: compare time from Analyze click to scope/progress, first fresh observed result, terminal inventory, and recommendations ready. A stale snapshot or capacity-only row is not a result. First useful result at p95 ≤2 s is an interim target, **not a substitute** for the user’s full-scan-and-recommendations target. Measure shared-disk and independent-drive workloads separately. Reference behavior, not implementations: [WizTree’s direct NTFS overview](https://diskanalyzer.com/about).

## Measured 100k-name inventory

One [Windows hosted run](https://github.com/6oody/fadda/actions/runs/50298828626/job/155147362218) enumerated 100,000 synthetic file names/identities on one disposable NTFS image in 453 ms, reached explicit end-of-enumeration and cross-checked its inventory. The timed call excluded fixture setup and independent verification, read no file payloads, and did not control OS cache. This does **not** measure logical-size aggregation, recommendation generation, desktop interaction, or multiple real drives. The independent two-source recommendation fixture is a separate acceptance lane.
