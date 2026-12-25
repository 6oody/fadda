# Windows installer and signing handoff

This recipe packages the native Windows build. It does not publish a release,
configure a signing identity, or change the application's non-`C:` data policy.

## Choose the exact build

Use the exact source checkout and ordinary x64 MSVC native build with the
locked dependency/notice recipe. The legacy workflow's standalone EXE and
SHA-256 artifact alone is **not** a release-ready notice stage: the exact build
receipt, compiler receipt and all 27 staged payload files are required. No
arbitrary license downloads or use of unrelated build artifacts are supported.
The staging script requires an existing authorized hydrated Cargo cache and
runs frozen offline Cargo resolution/build. If the lock, observed registry
packages/roles/features or original license hashes change, obtain an
independent notice review rather than bypassing the stage.

On the approved release builder, from windows-fadda, create an empty ordinary
local work root in the approved build workspace. Do not reuse a prior stage:

~~~powershell
$work = 'G:\FaddaRelease\fresh-build-work'
[void](New-Item -ItemType Directory -Path $work)
$stage = & .\scripts\native_notice_stage.ps1 -Mode Build -WorkRoot $work
$stage = & .\scripts\native_notice_stage.ps1 -Mode Verify -WorkRoot $work
~~~

The stage binds the actual native artifact from a fresh locked Cargo build to
its metadata/build ledger, source commit and lock SHA-256. It contains the
exact native executable, 25 original registry license texts and one index,
with host/target roles distinguished. The generated registry index does not
certify legal compliance or complete Microsoft/OS/installer licensing.
Retain the stage/payload and stage/audit receipts together; use this same
verified stage when compiling setup. A separately transferred stage requires
trusted build custody and verification on the exact source checkout. The
existing EXE-only artifact handoff is not sufficient and is not expanded here.

Use the version in windows-fadda/Cargo.toml for FaddaVersion. The default
architecture remains x64os (native x64 Windows). This notice inventory is
pinned only to x64 MSVC; another architecture needs a separately reviewed
build and registry notice stage rather than an architecture-only override.

## Unsigned setup for internal QA

Use the verified official Inno Setup 6.7.1 compiler (or separately reviewed compatible newer compiler).
The exact verified stage and compiler receipt are required before setup
compilation. Inno verifies each pinned source file SHA-256 while packaging,
including the actual native and generated notice index, not a wildcard or
optional notice copy.

~~~powershell
$stage = & .\scripts\native_notice_stage.ps1 -Mode Verify -WorkRoot $work
iscc '/DFaddaVersion=2.0.0' "/DFaddaNoticeRoot=$($stage.payload_root)" "/DFaddaBuildReceipt=$($stage.compiler_receipt)" "/DFaddaBuildReceiptSHA256=$($stage.compiler_receipt_sha256)" "/DFaddaSourceExe=$($stage.native_path)" 'installer\fadda.iss'
if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed.' }
~~~

The default installer output is under `installer\Output`, named
`Fadda-Setup-2.0.0-x64os-UNSIGNED.exe`. Windows CI compiles the unsigned package and checks its install, native launch,
and uninstall on a disposable hosted fixture. It does not upload the installer. Do not distribute this as a signed release or represent its hash as
publisher verification.

## Signed release candidate (operator only)

1. Verify the exact bound native notice stage first, including source, lock,
   all 25 original license files and generated notice index. Stage a separately
   approved copy of its native payload and sign that copy
   using the approved publisher signing process with an SHA-256 timestamp.
   Do not edit the original CI artifact. Authenticode changes the file hash;
   keep both hashes and prove the final package installs the signed copy.
2. Configure the named Inno compiler signing tool `FaddaReleaseSign` in the
   trusted release environment. Use the same approved publisher and
   timestamp policy for setup and its uninstaller. Keep any credentials
   outside this repository. Compile with `-dFaddaRelease=1` and point
   `FaddaSourceExe` to the signed copy. Do not disable compiler signing.
   Also pass the same verified FaddaNoticeRoot, FaddaBuildReceipt and
   FaddaBuildReceiptSHA256 plus FaddaSignedPayloadSHA256 for the actual final
   signed EXE. Native build and final signed copy hashes must be recorded and
   linked by the approved signing process. Release mode preserves payload
   signcheck and verifies the explicit final signed payload hash; setup and
   its uninstaller are signed only by the approved signing tool. A missing
   signer or required notice/build receipt is a build error.
3. On clean Windows, verify both the installer and the installed EXE and
   uninstaller with `signtool verify /pa /tw /v <path>`. Treat a nonzero
   exit or timestamp warning as failure; confirm the intended publisher.
   Record final hashes and rerun smoke checks against the exact deliverables.
   A signed candidate is not a release authorization.

For operator reference: [Inno signing](https://jrsoftware.org/inno-setup/documentation/topic_setup_signtool.htm)
and [Microsoft SignTool](https://learn.microsoft.com/en-us/windows/win32/seccrypto/signtool).

## Required installer checks

- On clean Windows 10/11 x64, install as a standard user to a writable
  non-`C:` directory, start the app, and confirm the stored data stays off
  `C:`. Then upgrade and uninstall. Verify operation data and quarantine
  needed for Undo are not removed by the uninstaller.
- With `G:` absent, select an available non-`C:` destination manually.
  Without one, setup must stop; no fallback to `C:`. Check interactive
  setup and silent `/DIR="C:\Fadda"` rejection before any payload is installed.
  Test with ordinary physical-volume paths, not drive aliases or junctions.
  This destination check does not change Inno Setup's own temporary files,
  Windows shortcuts/metadata, or Fadda's runtime write guard.

- Before claiming offline operation or making a network-behavior claim, test the
  exact candidate with network access disabled. Record first launch, scoped
  read-only analysis, settings behavior and unavailable services separately.
  The current fixture and benchmark runs are not offline evidence.
