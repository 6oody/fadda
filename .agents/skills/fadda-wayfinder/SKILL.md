---
name: fadda-wayfinder
description: Chart or advance multi-session Fadda product decisions using the repo-local Wayfinder map and decision tickets.
---

Read [the map](../../../docs/wayfinder/MAP.md), then only the unblocked ticket you are handling. A decision ticket answers an architectural or product question; it is not a list of coding chores. Keep implementation slices out of the map until the decision is recorded.

- Claim one open, unblocked ticket per working session. Assign independent research to distinct workers; do not run competing changes against the same subsystem.
- Research tickets can close on evidence. A ticket marked owner decision cannot close based on an agent guessing the owner's answer. Ask only the next question that changes a decision; use repo evidence first.
- Close a ticket with a decision, evidence (commit, fixture, Windows run or primary source), what remains unverified, and the next smallest implementation slice. Link from the map; don't repeat the same decision in several places.
- Keep GitHub issue publication separate. The repo-local Markdown tracker is the current source of truth. Do not open issues, merge, release or contact anyone just because a ticket exists.
- Iterate: choose the next unblocked decision, build one reversible slice on a development branch, verify it, update the map, and repeat. Pause a lane for an owner decision or unavailable evidence; do not fill the map with speculative work or claim completion on passing unit tests alone.

Method reference: [Matt Pocock’s Wayfinder](https://github.com/mattpocock/skills/blob/main/skills/engineering/wayfinder/SKILL.md). This project adaptation does not require globally installing the upstream skill.
