# Exact local crate and named test compile using only preinstalled toolchain.
$ErrorActionPreference = 'Stop'
# Do not use Rustup proxies: selecting an absent pinned alias previously
# caused a Rustup auto-install. Use only the already installed stable
# toolchain's direct exe, after checking exact version and target.
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_OS -ne 'Windows' -or $env:FADDA_PROFILE_RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:GITHUB_REF -ne 'refs/heads/dot/fadda-jq-settings-two-job-review-20261225') { throw 'BLOCKED: expected standard hosted runner only' }
$rustupRoot = $env:RUSTUP_HOME
if (-not $rustupRoot) {
  if (-not $env:USERPROFILE) { throw 'BLOCKED: hosted default Rust toolchain root absent' }
  # Rustup documents this default. Only the explicit compiler toolchain
  # executable paths are read from the disposable hosted account.
  $rustupRoot = Join-Path $env:USERPROFILE '.rustup'
}
$bin = Join-Path $rustupRoot 'toolchains\stable-x86_64-pc-windows-msvc\bin'
$rustc = Join-Path $bin 'rustc.exe'
$cargo = Join-Path $bin 'cargo.exe'
$rustdoc = Join-Path $bin 'rustdoc.exe'
foreach ($exe in @($rustc,$cargo,$rustdoc)) { if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'BLOCKED: direct preinstalled toolchain executable missing' } }
$v = & $rustc -Vv
if ($LASTEXITCODE -ne 0 -or -not ($v -contains 'release: 1.100.1') -or -not ($v -contains 'host: x86_64-pc-windows-msvc')) { throw 'BLOCKED: preinstalled Rust version or host differs; no installation' }
$cv = & $cargo --version
if ($LASTEXITCODE -ne 0 -or $cv -notmatch '^cargo 1\.100\.1\s') { throw 'BLOCKED: preinstalled Cargo version differs' }
Write-Host 'DIRECT_PREINSTALLED_RUST=1.100.1-x86_64-pc-windows-msvc'
$rg = Get-Command rg.exe -CommandType Application -ErrorAction SilentlyContinue
Write-Host "RIPGREP_EXECUTABLE_ON_PATH=$([bool]$rg)"
Write-Host 'No ripgrep or jq download, install, arbitrary replacement or public binary artifact.'
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_OS -ne 'Windows' -or $env:FADDA_PROFILE_RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:GITHUB_REF -ne 'refs/heads/dot/fadda-jq-settings-two-job-review-20261225') { throw 'BLOCKED: expected standard hosted runner only' }
$temp = [IO.Path]::GetFullPath($env:RUNNER_TEMP)
$drive = [IO.Path]::GetPathRoot($temp)
if ($drive -notmatch '^[A-Za-z]:\\$' -or $drive.TrimEnd('\') -eq $env:SystemDrive -or $drive -eq 'C:\' -or $temp.TrimEnd('\') -eq $drive.TrimEnd('\')) { throw 'BLOCKED: non-system normal runner temp required' }
if (-not [string]::Equals($temp.TrimEnd('\'), $env:RUNNER_TEMP.TrimEnd('\'), [StringComparison]::OrdinalIgnoreCase)) { throw 'BLOCKED: runner temp is not normalized' }
$p = Get-Item -LiteralPath $temp
while ($p) {
  # Requery the same ancestor; Parent is a .NET DirectoryInfo and
  # does not reliably retain PowerShell provider-added metadata.
  $p = Get-Item -LiteralPath $p.FullName
  if (-not $p.PSIsContainer -or $p -isnot [IO.DirectoryInfo] -or -not $p.Exists -or -not ($p.Attributes -band [IO.FileAttributes]::Directory) -or ($p.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'BLOCKED: runner temp ancestor type/attributes not ordinary' }
  $p = $p.Parent
}
Write-Host 'DIRECT_BUILD_ANCESTOR_GATE_PASS directory=true nonreparse=true requery=true'
$build = Join-Path $temp ('fadda-jq-direct-compile-' + [Guid]::NewGuid().ToString('N'))
if (Test-Path -LiteralPath $build) { throw 'BLOCKED: build root must be absent' }
$created = New-Item -ItemType Directory -Path $build -ErrorAction Stop
if (-not $created.PSIsContainer -or $created -isnot [IO.DirectoryInfo] -or -not $created.Exists -or -not ($created.Attributes -band [IO.FileAttributes]::Directory) -or ($created.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $created.Parent.FullName -ne $temp.TrimEnd('\')) { throw 'BLOCKED: build root not fresh owned ordinary child' }
$core = Join-Path $build 'libfadda_core.rlib'
$guard = Join-Path $build 'libfadda_guard.rlib'
$mover = Join-Path $build 'libfadda_mover.rlib'
$fixture = Join-Path $build 'portable_profile_archive_handoff.exe'
# All three exact package manifests have only these local path deps,
# no build.rs or optional features. No crate source is copied/modified.
$target = 'x86_64-pc-windows-msvc'
& $rustc --edition=2021 -C opt-level=0 -C debuginfo=2 -C debug-assertions=yes -C overflow-checks=yes --crate-name fadda_core --crate-type rlib --target $target -o $core 'crates/fadda-core/src/lib.rs'
if ($LASTEXITCODE -ne 0) { throw 'Direct fadda-core compile failed' }
& $rustc --edition=2021 -C opt-level=0 -C debuginfo=2 -C debug-assertions=yes -C overflow-checks=yes --crate-name fadda_guard --crate-type rlib --target $target --extern "fadda_core=$core" -L "dependency=$build" -o $guard 'crates/fadda-guard/src/lib.rs'
if ($LASTEXITCODE -ne 0) { throw 'Direct fadda-guard compile failed' }
& $rustc --edition=2021 -C opt-level=0 -C debuginfo=2 -C debug-assertions=yes -C overflow-checks=yes --crate-name fadda_mover --crate-type rlib --target $target --extern "fadda_core=$core" --extern "fadda_guard=$guard" -L "dependency=$build" -o $mover 'crates/fadda-mover/src/lib.rs'
if ($LASTEXITCODE -ne 0) { throw 'Direct fadda-mover compile failed' }
& $rustc --edition=2021 -C opt-level=0 -C debuginfo=2 -C debug-assertions=yes -C overflow-checks=yes --crate-name portable_profile_archive_handoff --test --target $target --extern "fadda_core=$core" --extern "fadda_mover=$mover" -L "dependency=$build" -o $fixture 'crates/fadda-mover/tests/portable_profile_archive_handoff.rs'
if ($LASTEXITCODE -ne 0) { throw 'Direct named fixture compile failed' }
if (-not (Test-Path -LiteralPath $fixture -PathType Leaf)) { throw 'Direct test executable missing' }
"FADDA_REAL_JQ_TEST_EXE=$fixture" | Out-File -FilePath $env:GITHUB_ENV -Append -Encoding utf8
Write-Host 'DIRECT_RUSTC_LOCAL_ARCHIVE_TEST_COMPILE_OK crates=3 full_workspace_cargo=false no_registry=true'
