# Define what counts as a trustworthy cleanup recommendation

- Type: research
- Depends on: —
- State: open

## Question and evidence required

Set an evidence model for versioned rebuildable categories, protected lookalikes, review/abstention, and independent hard protection. Build a labeled held-out corpus on disposable fixtures. Measure precision, false-safe cases and coverage separately; any protected false-safe fails the test. Compare deterministic proof ranking to a local model in shadow mode. Local AI can improve order and explanations, never loosen action safety. Keep proposal latency measured alongside corpus quality.

## Firefox cache proof slice

Restrict Firefox `cache2` proof to the canonical local-profile folder shape, rather than finding independent substrings anywhere in a path. Synthetic regressions preserve the expected cache directory and reject cache-like backups, nested lookalikes, roaming profiles and ambiguous suffixes. See [Mozilla's cache implementation](https://searchfox.org/firefox-main/source/netwerk/cache2/CacheFileIOManager.cpp#3495-3522). A matching path shape is not by itself live ownership, complete scan evidence or blanket authorization for every descendant. Other app rules still need independent review and fixtures.

## Revalidation slice

The executor's rebuild proof must match the evidence that originally authorized the candidate: the same exact rule or unchanged bounded cache-tag evidence, with no fallback between the two. Age-dependent findings stay review-only when a live subtree-age check is unavailable. Regression coverage includes rule/tag substitution. This does not prove stable directory contents or file identity through the entire mutation; those remain separate release gates.

## Developer API consent slice

The opt-in developer API's SAFE route no longer falls through to generic quarantine without a valid same-item token. Batch input must declare its scope, and rejected items are not marked as removed. REVIEW quarantine uses a distinct explicit route. The older developer web REVIEW control is expected to fail closed until migrated. Native Cleaner and Smart interaction are unchanged. Loopback authentication and object identity across mutation remain independent release gates.

## Reading observations outside the cleanup drive

The first [two-drive fixture](https://github.com/6oody/fadda/actions/runs/50300468044/job/155152922119) made a distinction visible: the inventory of the first non-G: source was complete, but both actionable and review rows were filtered by the G:-only write guard before display. That guard stays in force. The separate `--recommend-read-only <DRIVE:\Users\PROFILE>` path explicitly labels its findings as observations, with no mutation token or cleanup control. It only inspects bounded, known local Temp and Firefox cache candidates and can abstain. Logical bytes describe the observed files; they are not a promise of reclaimable space. This is not the complete classifier or native desktop integration.

The [ordinary Windows build passed the two-volume advisory fixture](https://github.com/6oody/fadda/actions/runs/50312849765/job/155195269131): Temp on both profiles, indexed Firefox cache on one, and no observations for protected lookalikes or the indexless Firefox fixture. No cache was written and both source manifests were unchanged. These are a handful of hand-labeled synthetic folders, not a measured precision rate on actual computers. The native Overview reuses this collector with explicit profile selection, verified mount/directory binding, read-only display, and cancellation; native acquisition needs its own hosted and interactive acceptance.

## Retire broad npm and Chromium code-cache proofs

[npm's config definitions](https://github.com/npm/cli/blob/v11.6.2/workspaces/config/lib/definitions/definitions.js) distinguish the content cache from sibling data; a folder name or generic cache marker does not prove that all former npm-rule paths contain recoverable data. Fadda removes the broad npm rule and withholds automatic proof within its former scope. Existing tokens from that rule do not revalidate.

[Chromium resolves cache placement](https://chromium.googlesource.com/chromium/src/+/main/chrome/browser/chrome_content_browser_client.cc#4084) from profile settings, and [the code-cache backend](https://chromium.googlesource.com/chromium/src/+/97907b02cc4bc48d1b9c922987a56f945cb6241a/content/browser/code_cache/generated_code_cache_context.cc#131) distinguishes cache types. Retire the two generic and five product-specific proofs for code-cache names, with no replacement rule. Independent tag proof outside the retired npm scope and existing HTTP/GPU rules are unchanged. Broad candidate prefiltering is not authorization. Controlled fixtures verify abstention and unrelated positives; protected-drive policy and explicit review routes are unchanged.
