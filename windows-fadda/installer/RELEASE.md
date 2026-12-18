# Windows installer and signing handoff

This recipe packages the native Windows build. It does not publish a release,
configure a signing identity, or change the application's non-`C:` data policy.

## Choose the exact build

Use a green Windows x64 MSVC run from `.github/workflows/build-windows.yml`.
Take its `fadda.exe` and `fadda.exe.sha256` together, keep the commit and run ID,
and reject a mismatch before packaging. The checks below assume PowerShell
on Windows, Inno Setup 6.3 or later, and a non-`C:` working folder.

~~~powershell
$exe = 'G:\FaddaRelease\input\fadda.exe'
$expected = ((Get-Content -LiteralPath "$exe.sha256" -Raw).Trim() -split '\s+')[0]
if ((Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash -ne $expected) {
    throw 'The EXE does not match the Windows CI artifact hash.'
}
~~~

Use the version in `windows-fadda/Cargo.toml` for `FaddaVersion`.
The default architecture is `x64os` (native x64 Windows). Only override
`FaddaArchitecture` for a separately built and tested payload that matches
the architecture expression. It does not cross-compile the Rust binary.

## Unsigned setup for internal QA

Run from `windows-fadda` on the approved non-`C:` workspace. The script also
accepts the CI build path `target\release\fadda.exe` by default.

~~~powershell
iscc '-dFaddaVersion=2.0.0' "-dFaddaSourceExe=$exe" 'installer\fadda.iss'
if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed.' }
~~~

The default installer output is under `installer\Output`, named
`Fadda-Setup-2.0.0-x64os-UNSIGNED.exe`. CI compiles the unsigned package to check the recipe, but does not upload
it. Do not distribute this as a signed release or represent its hash as
publisher verification.

## Signed release candidate (operator only)

1. Verify the CI hash first. Stage a copy of the payload and sign that copy
   using the approved publisher signing process with an SHA-256 timestamp.
   Do not edit the original CI artifact. Authenticode changes the file hash;
   keep both hashes and prove the final package installs the signed copy.
2. Configure the named Inno compiler signing tool `FaddaReleaseSign` in the
   trusted release environment. Use the same approved publisher and
   timestamp policy for setup and its uninstaller. Keep any credentials
   outside this repository. Compile with `-dFaddaRelease=1` and point
   `FaddaSourceExe` to the signed copy. Do not disable compiler signing.
   Release mode asks the compiler to verify the payload signature and sign
   setup and the uninstaller; a missing signer is a build error.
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
