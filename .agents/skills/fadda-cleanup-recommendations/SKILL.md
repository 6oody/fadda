---
name: fadda-cleanup-recommendations
description: Develop or evaluate Fadda cleanup classification, ranking, explanations, abstention, and safe recommendation precision.
---

Read [the recommendation decision](../../../docs/wayfinder/tickets/03-recommendation-proof.md). Size, age, a path substring or a model score are not deletion evidence.

- Separate protected/unknown, review and evidence-backed candidates. Start with positive allowlisted rebuildable categories plus versioned deterministic proof and independent hard protection. AI may rank/propose explanations or abstain, never grant deletion authorization or overrule a guard.
- Give every recommendation a plain Arabic reason, the evidence that supports it, likely side effects, and whether it goes to quarantine. Do not auto-select anything based on classifier flags.
- Measure candidate usefulness independently from safety: category precision, false-safe rate, abstention/coverage, and latency on a labeled held-out corpus. Any protected false-safe blocks release; report sample size/coverage rather than claiming zero risk.
- Use isolated app-cache fixtures with versioned evidence, protected lookalikes, locked files, evolving extensions and userdata. Do not read file contents by default or send local paths/cloud data without an explicit authorized mode.

- For interrupted or canceled scan epochs, use [volume coverage](../fadda-all-volume-scan/SKILL.md) and [space accounting](../fadda-disk-space-truth/SKILL.md). Completed volume results from a canceled batch may be browsed read-only. Do not allow cleanup from that epoch until an active complete scope is independently established and revalidated.
