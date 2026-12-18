---
name: fadda-release-readiness
description: Decide whether a Fadda build is an internal QA artifact, beta candidate, or commercial release candidate; audit packaging, signing, licensing and support.
---

Read [the commercial-readiness decision](../../../docs/wayfinder/tickets/07-release-gates.md) and [the installer handoff](../../../windows-fadda/installer/RELEASE.md). An unsigned QA build is not a release. Do not distribute, purchase signing, make external claims or set price without separately authorized scope.

- Require one exact reproducible version, signed and timestamped payload/installer/uninstaller, verified hashes, clean install/upgrade/rollback/uninstall, and a reproducible smaller support bundle that redacts private paths by default.
- Preserve explicit owner constraints around protected volumes, local data and online lookup. Document rights/notices for the application, dependencies and bundled models/assets; do not invent license terms.
- Validate real Windows hardware and supported filesystem/privilege combinations with user-authorized test data. Beta feedback and demand are different from CI evidence. Paid readiness and price remain separate decisions.
