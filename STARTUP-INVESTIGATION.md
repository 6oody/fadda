# Desktop startup and native UI verification — 1 December 2026

## User requirement and architecture decision

The user rejected the browser-based desktop executable. Fadda must be a real Windows desktop application with Rust egui/eframe controls. The old React web application is only a visual reference. No browser, WebView, embedded web app, or browser automation may be used as the UI.

## Current source and CI

- Code commit b7eff42; handoff/documentation commit 910540a passed Windows CI. Verify current branch HEAD before edits.
- Green Windows CI: run 46678897097. All formatting, clippy, workspace tests (64 total), and release build passed.
- Artifact ID 15504212868; exe size 4,709,888 bytes; SHA-256 A6779623E27ACCB736718BADFF95434FA548D24AAB317B8BD2C38E5CABD3CC02.
- This newest artifact has not yet been copied to the Desktop machine. G:\FaddaTask\fadda.exe is bd98ced (4,697,600 bytes, SHA-256 960F7711AC8DC4C217CBEDBEE23A021DEF2127DA5FAC3DDCB27E8AE2C084809E). Preserve a unique backup before deploying a newer artifact.

## Root cause of the former non-opening build

The React launcher looked only for browsers at fixed C: paths, did not validate the child process, and could silently enter an indefinite cmd/start fallback. The Desktop ProcessContainer restricts host loopback and unshared application folders. An HTTP 200 from the embedded server did not prove a visible UI. This architecture was abandoned, not repaired. Do not deploy run 46671841830 or the older browser executable.

## Native corrections already implemented

- Default startup launches native egui directly. Browser discovery/launch and hidden infinite fallback were removed. --serve remains optional developer API only.
- Writable application data is placed under non-C: storage; C: fallback is rejected. On the test device FADDA_DATA_DIR is G:\FaddaTask\data.
- Release startup failures have a visible Windows error dialog.
- UI approximates the former web design with native Arabic/RTL controls, compact navigation, native cards, cleaner hero actions, filters, drive strip and settings.
- egui toolbar layout was fixed and has viewport regression coverage. Capture diagnostics render the app's own framebuffer for Cleaner, AppMove, Undelete, Settings, then exit. They do not invoke scan/delete/move/recovery.
- Commit b7eff42 adds scrollable content, centered rows, no-drive permission messaging, and explicit empty-state cards. CI is green, but the exact b7 binary still needs a live capture.

## Live evidence and limitations

- bd98ced launched as a native window. Its four app-owned framebuffer images are committed under evidence/native-bd98ced/. Visual inspection confirmed connected Arabic glyphs, RTL, native top navigation, and Cleaner actions positioned at the top of content rather than vertically centered in the empty viewport.
- In the Desktop ProcessContainer, drive enumeration returned no rows. This is evidence of container visibility limits, not evidence that the host has no drives. The b7 build should render a clear permission/visibility state instead of treating an empty drive list as normal.
- bd98ced --selftest passed and resolved StorageRoot to G:\FaddaTask\data.
- bd98ced HardGuard correctly refused C:\Windows; recovery to the same source drive was refused; Quick Scan clearly required Administrator. These are safety refusals only, not successful AppMove or Undelete operations.
- A prior separate elevated --drives run found C/E/G/H/I. Historical C: MFT dry-run results came from an older build and are not validation of b7.
- Cleaner Delete/Undo, real disposable AppMove junction/restore, and elevated Quick/Deep recovery with SHA have not been completed.

## Remaining acceptance gates

1. Download artifact 15504212868 to G:\FaddaTask\tmp, verify its supplied SHA-256 and PE x64 header, back up existing exe, deploy exact b7 build.
2. Launch b7 with TEMP/TMP, FADDA_DATA_DIR and FADDA_GUI_CAPTURE_DIR all under G:. Inspect the four framebuffer captures; confirm no browser, no blank centered toolbar, clear no-drive message, scroll and empty-state cards.
3. Run --selftest and record actual output. Treat --drives as blocked/not visible if the container returns no rows; do not route around isolation.
4. Exercise Cleaner Analyze/Delete/Undo using only test files created by the agent in G:\FaddaTask\fixtures, with pre/post SHA and complete restore/cleanup.
5. Exercise AppMove only on an agent-created dummy folder/program, never an installed app. Confirm junction, target and restore. If a second permitted non-C: drive or rights are unavailable, record BLOCKED.
6. Exercise Undelete only on an agent-created throwaway payload and separate non-C: source/recovery media. Confirm Quick/Deep and recovered SHA. Raw volume may require Administrator; if Desktop boundary blocks it, record exact error and stop rather than bypassing.
7. Update gate_report.json, checklist, handoff, NEXT_STEPS, CONTINUATION, CHANGES, push, and verify a green CI run packages the final docs/source.

Never test on C: data, installed applications, user files, or real recovery candidates. Never use scheduled tasks, host terminals, browser automation, or other methods to bypass Desktop isolation. The user asked not to do manual GUI review; carry out all tests available to the agent and report only genuine blockers.
