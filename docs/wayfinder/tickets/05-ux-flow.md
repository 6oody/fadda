# Prototype Arabic-first inventory and review

- Type: prototype / owner feedback later
- Depends on: All-volume coverage; recommendation proof
- State: open

## Question and evidence required

Compare a focused flow (choose drives → see live analysis → review recommendations) with the existing navigation. Preserve deep inventory access without making a beginner sort the entire disk. Define per-drive completion, exclusions, first result versus final result, visible keyboard focus, reason and side-effect messaging, and full LTR paths in RTL reading order. Verify the workflow using 100/150/200% scaling and keyboard-only interaction. Do not require the owner to install the current QA build just to make this decision.

A cancel command queued behind the scan is not cancellation: use an out-of-band token and epoch-scoped delivery. Completed volumes can remain browsable after cancellation; incomplete or stale results cannot authorize cleanup. Only ask the owner questions after showing a prototype with concrete tradeoffs.

Cancellation leaves completed volume results available for read-only browsing. Mutation stays disabled for the canceled epoch; a new verified complete scope is required.
