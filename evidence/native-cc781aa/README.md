# Latest live verification — cc781aa build

This directory supersedes the earlier deployment snapshot in `../native-b7eff42/`. Application Rust source is unchanged (`b7eff42`); the release executable was rebuilt by [Actions 46692669876](https://github.com/6oody/fadda/actions/runs/46692669876) from `cc781aab38f22ec0ed612cb26d1f64be77ef767b`, artifact `15513860230`.

`deployment.json` records the checked official artifact ZIP digest, executable SHA-256, size, PE32+ x64 header and unique verified backup. The exact latest exe was deployed on G:, not merely downloaded or assumed equivalent to the prior build.

Four PNGs were freshly captured from the executable's own framebuffer, transferred through permitted shared-file reads, decoded and visually inspected by the agent. They show connected Arabic, RTL, empty states and an explicit no-drive message with Analyze disabled. No actions were executed by capture mode; these are not host desktop screenshots or GUI click tests.

`selftest.stdout.log` reports PASS and G: storage. `drives.stdout.log` is empty, which is BLOCKED, not host-enumeration success.

`cleaner-result.json` and `cleaner-audit.jsonl` record a fresh operational test using only an agent-created random `.tmp` file (4096 bytes) under `G:\FaddaTask\fixtures\native-cc781aa-20261201`, with isolated storage. Dry-run selected exactly the test Temp folder as SAFE/`user_temp`. `--delete` quarantined it, the slot origin and payload hash were checked, and `POST /api/quarantine/restore-last` in the opt-in developer API restored it within containment without a browser. All three SHA-256 values match. Quarantine was empty after Undo and the owned fixture was removed after final hash validation. No reclaimed-space claim or C: measurement.

`environment-gates.json` records Administrator=false and the rejected Desktop request for `E:\FaddaApps\FaddaFixture-20261201`: the target folder does not exist. AppMove is BLOCKED, no move performed. Undelete is BLOCKED without dedicated disposable raw test media/rights and a distinct permitted recovery destination. No recovery payload was deleted and no user raw volume was scanned.

Logs are explicitly included despite the repository's default `*.log` ignore. Documentation-only synchronization after this CI uses `[skip ci]`; an independently delivered source ZIP covers final HEAD, while the Actions artifact's own source ZIP covers exactly `cc781aa`.
