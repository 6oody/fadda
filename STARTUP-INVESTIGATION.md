# Desktop startup investigation — 1 December 2026

The user reported that the React-UI executable from run 46667304596 did
not open. Previous successful CI and hash checks did not verify launch.

## Reproduced on the desktop

- The default process remained alive with no visible application window.
- A separately launched `--serve 17845` process returned HTTP 200 for
  `/api/healthz` and the embedded `/` document (1,602 bytes).
- This proves the server and embedded HTML work inside the Desktop
  container, not that React rendered or that a host browser can connect.
- The launcher checked only fixed C: Edge/Chrome paths, ignored
  non-system-drive browser installs, ignored child exit status, and
  silently slept forever after an unchecked default-browser fallback.
- A shared desktop shortcut referenced Brave under
  `G:\Program Files\BraveSoftware\Brave-Browser\Application`.
- Desktop policy restricts application-folder access and host loopback.
  Do not bypass that boundary using scheduled tasks, a host terminal,
  browser automation, or another process.

## Superseded browser approach

The user explicitly clarified that only the old web UI's visual design
should be recreated, using native desktop controls. A browser, embedded
WebView, or local website is not acceptable as the application UI.
Do not deploy run 46671841830.

The browser launcher was removed. Default startup now calls the Rust
egui desktop directly; the HTTP server is opt-in developer tooling only.
The Windows workflow no longer builds or packages React to provide the UI.

## Native corrections awaiting verification

- Portable `data` directory next to a non-C: executable before drive-root
  fallbacks; no automatic C: data-directory fallback.
- Remove browser discovery, browser profiles and external browser launches.
- Return a real error rather than an invisible infinite wait.
- Show default-launch errors in a Windows message box because release
  executables have no console.
- Recreate the former design using native cards, a drive strip, large
  recoverable-space figure, blue actions, segmented filters and RTL layout.
- Correct the toolbar's accidental full-height allocation and add a
  headless native layout regression test at two viewport sizes.
- Retain a packaged engine smoke test; it is not proof of UI rendering.
- Add opt-in `FADDA_GUI_CAPTURE_DIR` diagnostics to save this app's own
  framebuffer for each of its four tabs, then exit without invoking any
  cleanup/move/recovery action. This does not capture the user's desktop.

## Remaining acceptance checks

1. Pass the new CI checks and deploy the exact hashed executable.
2. Verify actual desktop window creation, rendering, Arabic and navigation.
3. Exercise Cleaner Analyze and Delete/Undo only on disposable fixtures.
4. Exercise cross-drive AppMove/Restore only on a disposable program.
5. Preserve Undelete's existing native controls and engine guards.
6. Exercise elevated Quick/Deep recovery using disposable test media and
   compare recovered SHA-256 to the original on a different non-C: volume.
7. Update the final report and deliverables with observed results.

None of checks 2–6 is established by CI success or by the API response.
No real user files, installed applications or system settings may be
modified for these checks. Record access blockers, not invented passes.
