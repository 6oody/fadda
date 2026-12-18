---
name: fadda-performance-evidence
description: Design, run or interpret Fadda Windows performance benchmarks, including first useful results, complete scans, recommendation latency, and peak memory.
---

Read [the latency decision](../../../docs/wayfinder/tickets/01-performance-contract.md). The seconds target is a hypothesis on defined hardware and workloads, not a current claim.

- Measure process wall time and instrument first useful result, verified inventory complete, and recommendations complete. Log corpus manifest, counts, volumes/storage arrangement, privileges, hardware, executable SHA, run mode and RAM peaks.
- Keep first Fadda launch with OS cache uncontrolled, reboot/VM snapshot cold, unchanged USN warm, and mutated USN warm separate. Report latency distributions (median, p95), number of runs and peak working set/private commit.
- Start with fixed 100k/1M corpora plus larger cases when feasible. Compare exact same corpus, hardware and scope. Never compare a tiny warm scan with a competitor's full cold scan.
- A run without expected MFT/USN path, known coverage or oracle agreement is not comparable, regardless of speed. Use only disposable synthetic Windows volumes and report any fallback.
- The existing ~8k-file baseline is a harness check, not a shipping target. Use [the validated run](https://github.com/6oody/fadda/actions/runs/50286676074) to reproduce, not to claim real-drive performance.
