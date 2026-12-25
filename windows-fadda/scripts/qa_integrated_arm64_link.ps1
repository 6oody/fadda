# Exact integrated ARM64 Windows locked release cross-link; hosted Windows x64 only.
# No user device, SDK install, target app package/launch, artifact upload, installer architecture change, signing or release.
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
$candidate='7f528b1f7a804b47fdabebfacb7e50d1cf7a4026'
$branch='refs/heads/dot/fadda-integrated-arm64-link-20261225'
$target='aarch64-pc-windows-msvc'
$toolchain='1.101.0-x86_64-pc-windows-msvc'
$lockBlob='f3fb8c045820e8485ea12449016668944ee365ef'
$installerBlob='3da9a357a5b00485731eb3498f574a81ad4988dc'
if ($env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_OS -cne 'Windows' -or $env:RUNNER_ARCH -cne 'X64' -or
    $env:QA_RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:GITHUB_REF -cne $branch -or $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or
    $env:GITHUB_SHA -notmatch '\A[0-9a-f]{40}\z') { throw 'Invalid exact hosted gate identity.' }
function Hash([string]$Path) { (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() }
function Stop-Blocker([string]$Reason) {
    Write-Output ('ARM64_CROSS_LINK_BLOCKER=' + $Reason)
    throw 'ARM64 release cross-link gate failed; no installer or ARM app launched.'
}
$head=(& git rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $head -cne $candidate) { throw 'Exact candidate checkout mismatch.' }
$gateHead=(& git -C $PSScriptRoot rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $gateHead -cne $env:GITHUB_SHA -or $gateHead -ceq $head) { throw 'Separate QA checkout mismatch.' }
foreach ($pin in @(
    [ordered]@{path='windows-fadda/Cargo.lock';sha=$lockBlob},
    [ordered]@{path='windows-fadda/installer/fadda.iss';sha=$installerBlob},
    [ordered]@{path='windows-fadda/.cargo/config.toml';sha='9b6fe723f1415d966533f894a1061481f8010fcd'}
)) {
    $actual=(& git rev-parse "HEAD:$($pin.path)" | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $actual -cne $pin.sha) { throw 'Exact lock or installer source mismatch.' }
}
if ((& git status --porcelain --untracked-files=all | Out-String).Trim()) { throw 'Expected clean product checkout.' }
$iss=Get-Content -LiteralPath 'installer/fadda.iss' -Raw
if ($iss -notmatch '(?m)^\s*#define FaddaArchitecture "x64os"\r?$' -or
    $iss -notmatch '(?m)^ArchitecturesAllowed=\{#FaddaArchitecture\}\r?$' -or
    $iss -notmatch '(?m)^ArchitecturesInstallIn64BitMode=\{#FaddaArchitecture\}\r?$') { throw 'Pinned x64 installer gate differs.' }
Write-Output 'CURRENT_INSTALLER_ARCHITECTURE_X64OS_EXCLUDES_ARM64_UNCHANGED'
if (Test-Path -LiteralPath (Join-Path (Resolve-Path '..').Path 'artifacts\fadda\dist\public')) { throw 'Unexpected developer asset tree.' }
$lockHash=Hash (Join-Path $PWD.Path 'Cargo.lock')
$lockText=Get-Content -LiteralPath 'Cargo.lock' -Raw
if ($lockText -notmatch '(?s)\[\[package\]\]\r?\nname = "windows_aarch64_msvc"\r?\nversion = "0\.52\.6"\r?\nsource = "registry\+https://github\.com/rust-lang/crates\.io-index"\r?\nchecksum = "09ec2a7bb152e2252b53fa7803150007879548bc709c039df7627cabbd05d469"') {
    throw 'Locked Windows ARM64 target package provenance changed.'
}
# Bounded architecture-specific source inventory, not a full ABI proof.
$repoRoot=(Resolve-Path '..').Path
$archLines=@(& git -C $repoRoot grep -n -E 'target_arch|target_feature|std::arch::|core::arch::|asm!|global_asm!|aarch64|arm64|x86_64' HEAD -- windows-fadda/crates)
$grepExit=$LASTEXITCODE
if ($grepExit -notin @(0,1)) { throw 'Architecture source inventory failed.' }
Write-Output ("ARCH_SOURCE_MATCH_COUNT=" + $archLines.Count)
$archLines | Select-Object -First 100 | ForEach-Object { $fields=$_ -split ':',4; if ($fields.Count -ge 3) { $fields[0..2] -join ':' } } | Write-Output
# Only official preinstalled VS setup component evidence and SDK named ARM64 libraries. Do not install VS/SDK.
$programFilesX86=[Environment]::GetFolderPath([Environment+SpecialFolder]::ProgramFilesX86)
if ([string]::IsNullOrEmpty($programFilesX86)) { Stop-Blocker 'ProgramFilesX86_unavailable' }
$vswhere=Join-Path $programFilesX86 'Microsoft Visual Studio\Installer\vswhere.exe'
if (-not (Test-Path -LiteralPath $vswhere -PathType Leaf)) { Stop-Blocker 'preinstalled_vswhere_unavailable' }
$v=Get-Item -LiteralPath $vswhere -Force
$vSig=Get-AuthenticodeSignature -LiteralPath $vswhere
$vName=if ($vSig.SignerCertificate) {$vSig.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName,$false)} else {$null}
if ($v.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or $vSig.Status -ne 'Valid' -or $vName -cne 'Microsoft Corporation') {
    Stop-Blocker ('preinstalled_vswhere_publisher_not_verified:' + $vSig.Status.ToString())
}
# Microsoft component ID for installed ARM64/ARM64EC MSVC build tools; no installer operation.
$vsPathLines=@(& $vswhere -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.ARM64 -latest -property installationPath)
if ($LASTEXITCODE -ne 0 -or $vsPathLines.Count -ne 1 -or [string]::IsNullOrWhiteSpace($vsPathLines[0])) {
    Stop-Blocker 'preinstalled_MSVC_ARM64_component_not_found'
}
$vsRoot=Get-Item -LiteralPath $vsPathLines[0] -Force
$allowedVsRoots=@([Environment]::GetFolderPath([Environment+SpecialFolder]::ProgramFiles),$programFilesX86)
if (-not $vsRoot.PSIsContainer -or $vsRoot.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or
    @($allowedVsRoots | Where-Object {$vsRoot.FullName.StartsWith((Join-Path $_ 'Microsoft Visual Studio')+'\',[StringComparison]::OrdinalIgnoreCase)}).Count -eq 0) {
    Stop-Blocker 'preinstalled_VS_location_not_verified'
}
function PlainNonzero([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $false }
    $item=Get-Item -LiteralPath $Path -Force
    return (-not $item.PSIsContainer -and -not $item.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -and $item.Length -gt 0)
}
$vcRoot=Join-Path $vsRoot.FullName 'VC\Tools\MSVC'
if (-not (Test-Path -LiteralPath $vcRoot -PathType Container)) { Stop-Blocker 'preinstalled_MSVC_toolset_folder_missing' }
$vcChoices=@(Get-ChildItem -LiteralPath $vcRoot -Directory | Where-Object {$_.Name -match '\A[0-9]+\.[0-9]+\.[0-9]+(?:\.[0-9]+)?\z' -and -not $_.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)} |
    Sort-Object { [Version]$_.Name } -Descending)
$vcReceipt=$null
$armLinkPath=$null; $vcArmLib=$null
foreach ($choice in $vcChoices) {
    $link=Join-Path $choice.FullName 'bin\Hostx64\arm64\link.exe'
    $crt1=Join-Path $choice.FullName 'lib\arm64\libcmt.lib'
    $crt2=Join-Path $choice.FullName 'lib\arm64\msvcrt.lib'
    if (-not (PlainNonzero $link) -or -not (PlainNonzero $crt1) -or -not (PlainNonzero $crt2)) { continue }
    $sig=Get-AuthenticodeSignature -LiteralPath $link
    $name=if ($sig.SignerCertificate) {$sig.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName,$false)} else {$null}
    if ($sig.Status -ne 'Valid' -or $name -cne 'Microsoft Corporation') { continue }
    # Only admit exact preflight-proven toolset/linker/CRT from prior green.
    if ($choice.Name -cne '14.52.37025' -or (Hash $link) -cne 'bafc50a8089ea7c2062957fc4788bbb208769f91299bb982675496a9b0a9c174' -or
        (Hash $crt1) -cne 'cd42e962e7ea4481386b21d239f4363132f5d532a40d5fb4fca7a474a10c0210' -or
        (Hash $crt2) -cne 'c48ccdbf21808b056da270ac7c2d3ab46b48462f016b1d18a2dc07f3cf12e9a5') { continue }
    $armLinkPath=$link; $vcArmLib=Join-Path $choice.FullName 'lib\arm64'
    $vcReceipt=[ordered]@{component='Microsoft.VisualStudio.Component.VC.Tools.ARM64';toolset_version=$choice.Name;linker='Hostx64/arm64/link.exe'
        linker_sha256=(Hash $link);linker_signature=$sig.Status.ToString();linker_publisher=$name;linker_executed=$false
        libcmt_sha256=(Hash $crt1);msvcrt_sha256=(Hash $crt2)}
    break
}
if ($null -eq $vcReceipt) { Stop-Blocker 'preinstalled_signed_x64_host_ARM64_linker_and_CRT_not_verified' }
$kitRoot=Join-Path $programFilesX86 'Windows Kits\10'
$sdkLib=Join-Path $kitRoot 'Lib'
if (-not (Test-Path -LiteralPath $sdkLib -PathType Container)) { Stop-Blocker 'preinstalled_Windows_SDK_Lib_missing' }
$kitChoices=@(Get-ChildItem -LiteralPath $sdkLib -Directory | Where-Object {$_.Name -match '\A[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+\z' -and -not $_.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)} |
    Sort-Object {[Version]$_.Name} -Descending)
$sdkReceipt=$null
$sdkUm=$null; $sdkUcrt=$null
$expectedSdkHashes=@{
    'um/arm64/kernel32.lib'='1110e8f9bf593d2bc051a4be0660cf1d9af123975a0508f9cb2a9e83ad58adcf'
    'um/arm64/user32.lib'='24f7f1657d77ba404218dc23b475902c4df179f0b3b1d7b9eef99af0de2830e9'
    'um/arm64/d2d1.lib'='d0ae486f44e5a1a99da7cb23c49156681fbb6f6cc8f0b5fd9178227a3cfeede4'
    'um/arm64/dwrite.lib'='95e866a292a1b65ce01cc77509438d122078c47a3ab3d21bd941da05cff4d628'
    'um/arm64/windowscodecs.lib'='e176cadcf47910a1bb5693685e1d43f092a4fe2e0fa0f6862414fe5e0d712a98'
    'um/arm64/advapi32.lib'='e791ca5b5757b2da9de50f1eb5d795e5b3f455302932bb92894d9a15aa6bb689'
    'um/arm64/ole32.lib'='375b0bfaafbec4928f8b3b25631eecc2e69b44989e6febf099e4f0a04cee878e'
    'um/arm64/shell32.lib'='408e72c16a9b26d7102d201097be75ea6a4269581c3bec262d9b5f7b11aa44b2'
    'ucrt/arm64/ucrt.lib'='c2c1328647f4454f71a68e8e194f89eef7d3fdf2661192ab8d87fba395ee13fa'
}
$required=@('um\arm64\kernel32.lib','um\arm64\user32.lib','um\arm64\d2d1.lib','um\arm64\dwrite.lib','um\arm64\windowscodecs.lib','um\arm64\advapi32.lib','um\arm64\ole32.lib','um\arm64\shell32.lib','ucrt\arm64\ucrt.lib')
foreach ($choice in $kitChoices) {
    $missing=@($required | Where-Object {-not (PlainNonzero (Join-Path $choice.FullName $_))})
    $headers=Join-Path $kitRoot ('Include\'+$choice.Name)
    if ($missing.Count -or -not (PlainNonzero (Join-Path $headers 'um\Windows.h')) -or -not (PlainNonzero (Join-Path $headers 'shared\sdkddkver.h'))) { continue }
    $files=@($required | ForEach-Object { $p=Join-Path $choice.FullName $_; [ordered]@{name=$_.Replace('\','/');bytes=(Get-Item -LiteralPath $p).Length;sha256=(Hash $p)} })
    if ($choice.Name -cne '10.0.26100.0' -or @($files | Where-Object {$_.sha256 -cne $expectedSdkHashes[$_.name]}).Count) { continue }
    $sdkUm=Join-Path $choice.FullName 'um\arm64'; $sdkUcrt=Join-Path $choice.FullName 'ucrt\arm64'
    $sdkReceipt=[ordered]@{version=$choice.Name;architecture='arm64';required_named_import_libraries=$files;headers_present=$true}
    break
}
if ($null -eq $sdkReceipt) { Stop-Blocker 'preinstalled_ARM64_SDK_import_libraries_or_headers_not_verified' }
Write-Output ('ARM64_PREINSTALLED_SDK_EVIDENCE=' + (ConvertTo-Json -InputObject ([ordered]@{vc=$vcReceipt;sdk=$sdkReceipt;vswhere_sha256=(Hash $vswhere)}) -Depth 6 -Compress))
# Official Rustup distribution only; refuse any mirror or compiler flags/wrapper overrides.
foreach ($name in @('RUSTUP_DIST_SERVER','RUSTUP_UPDATE_ROOT')) {
    $value=[Environment]::GetEnvironmentVariable($name)
    if (-not [string]::IsNullOrEmpty($value) -and $value -cnotin @('https://static.rust-lang.org','https://static.rust-lang.org/rustup')) {
        Stop-Blocker ('nonofficial_rustup_distribution_override:'+$name)
    }
}
foreach ($name in @('RUSTFLAGS','CARGO_ENCODED_RUSTFLAGS','CARGO_BUILD_TARGET','RUSTC_WRAPPER','RUSTC_WORKSPACE_WRAPPER','CARGO_TARGET_AARCH64_PC_WINDOWS_MSVC_LINKER','CARGO_TARGET_AARCH64_PC_WINDOWS_MSVC_RUSTFLAGS')) {
    if (-not [string]::IsNullOrEmpty([Environment]::GetEnvironmentVariable($name))) { Stop-Blocker ('unexpected_build_override:'+$name) }
}
& rustup toolchain install $toolchain --profile minimal
if ($LASTEXITCODE -ne 0) { Stop-Blocker 'official_pinned_host_toolchain_unavailable' }
$env:RUSTUP_TOOLCHAIN=$toolchain
$rust=(& rustc -vV | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or ($rust -split '\r?\n') -cnotcontains 'host: x86_64-pc-windows-msvc' -or
    $rust -notmatch '(?m)^rustc 1\.101\.0 \(4fe83d837 2026-12-22\)\r?$') { Stop-Blocker 'pinned_host_toolchain_identity_mismatch' }
$targets=@(& rustup target list --toolchain $toolchain)
if ($LASTEXITCODE -ne 0 -or @($targets | Where-Object {$_ -match '\Aaarch64-pc-windows-msvc(?: \(installed\))?\z'}).Count -ne 1) {
    Stop-Blocker 'official_pinned_ARM64_std_target_not_listed'
}
& rustup target add --toolchain $toolchain $target
if ($LASTEXITCODE -ne 0) { Stop-Blocker 'official_pinned_ARM64_std_component_unavailable' }
$installed=@(& rustup target list --installed --toolchain $toolchain)
if ($LASTEXITCODE -ne 0 -or $installed -cnotcontains $target) { Stop-Blocker 'ARM64_std_component_install_not_verified' }
$cfg=@(& rustc --print cfg --target $target)
if ($LASTEXITCODE -ne 0 -or @(@('target_arch="aarch64"','target_os="windows"','target_env="msvc"','target_pointer_width="64"','target_endian="little"') | Where-Object {$_ -cnotin $cfg}).Count) {
    Stop-Blocker 'official_ARM64_target_cfg_mismatch'
}
$sysroot=(& rustc --print sysroot | Out-String).Trim()
$libDir=(& rustc --print target-libdir --target $target | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or -not $libDir.StartsWith((Join-Path $sysroot "lib\rustlib\$target")+'\',[StringComparison]::OrdinalIgnoreCase)) {
    Stop-Blocker 'ARM64_std_target_library_location_mismatch'
}
$std=@(Get-ChildItem -LiteralPath $libDir -File -Filter 'libstd-*.rlib')
if ($std.Count -ne 1 -or -not (PlainNonzero $std[0].FullName) -or (Hash $std[0].FullName) -cne 'fce5bf5e6d8b8f2412ffa4620b6d57e87b8c907ed0d24fd354bbba93697b48ad') { Stop-Blocker 'ARM64_std_rlib_not_verified' }
$stdReceipt=[ordered]@{toolchain=$toolchain;target=$target;official_rustup_component_installed=$true;std_file=$std[0].Name;std_bytes=$std[0].Length;std_sha256=(Hash $std[0].FullName);cfg=$cfg}
Write-Output ('ARM64_TARGET_STD_EVIDENCE=' + (ConvertTo-Json -InputObject $stdReceipt -Depth 4 -Compress))
# Fresh owned cache and target directory, hydrate only existing Cargo.lock using official cargo.
$temp=Get-Item -LiteralPath $env:RUNNER_TEMP
if (-not $temp.PSIsContainer -or $temp.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or $temp.FullName -notmatch '^[A-Za-z]:\\') { throw 'Expected ordinary hosted temp folder.' }
$fixture=Join-Path $temp.FullName ('fadda-arm64-check-' + [guid]::NewGuid().ToString('N'))
if (Test-Path -LiteralPath $fixture) { throw 'Fixture path collision.' }
[void](New-Item -ItemType Directory -Path $fixture)
$cargoHome=Join-Path $fixture 'cargo-home'; $targetDir=Join-Path $fixture 'target'
[void](New-Item -ItemType Directory -Path $cargoHome,$targetDir)
$env:CARGO_HOME=$cargoHome; $env:CARGO_TARGET_DIR=$targetDir
& cargo fetch --locked --target $target
if ($LASTEXITCODE -ne 0) { Stop-Blocker 'locked_ARM64_dependency_hydration_failed' }
# Cargo's cross-target metadata also resolves the x64 host build/proc-macro dependency graph.
# V1 reported windows_x86_64_msvc missing while frozen; hydrate only that existing locked host target as well.
& cargo fetch --locked --target x86_64-pc-windows-msvc
if ($LASTEXITCODE -ne 0) { Stop-Blocker 'locked_x64_host_dependency_hydration_failed' }
$archives=@(Get-ChildItem -LiteralPath (Join-Path $cargoHome 'registry\cache') -Directory | ForEach-Object {Join-Path $_.FullName 'windows_aarch64_msvc-0.52.6.crate'} |
    Where-Object {Test-Path -LiteralPath $_ -PathType Leaf})
if ($archives.Count -ne 1 -or (Hash $archives[0]) -cne '09ec2a7bb152e2252b53fa7803150007879548bc709c039df7627cabbd05d469') {
    Stop-Blocker 'locked_windows_ARM64_crate_checksum_mismatch'
}
$hostArchives=@(Get-ChildItem -LiteralPath (Join-Path $cargoHome 'registry\cache') -Directory | ForEach-Object {Join-Path $_.FullName 'windows_x86_64_msvc-0.52.6.crate'} |
    Where-Object {Test-Path -LiteralPath $_ -PathType Leaf})
if ($hostArchives.Count -ne 1 -or (Hash $hostArchives[0]) -cne '589f6da84c646204747d1270a2a5661ea66ed1cced2631d546fdfb155959f9ec') {
    Stop-Blocker 'locked_windows_x64_host_crate_checksum_mismatch'
}
$env:CARGO_NET_OFFLINE='true'
$metaPath=Join-Path $fixture 'metadata.json'
& cargo metadata --manifest-path crates/fadda-cli/Cargo.toml --format-version 1 --filter-platform $target --frozen |
    Set-Content -LiteralPath $metaPath -Encoding utf8NoBOM
if ($LASTEXITCODE -ne 0) { Stop-Blocker 'frozen_ARM64_metadata_failed' }
$metadata=Get-Content -LiteralPath $metaPath -Raw | ConvertFrom-Json

# Target-only Cargo config points at the exact already verified cross linker and native ARM64 SDK/CRT paths.
# Host build scripts/proc macros retain host default flags; explicit --target limits these rustflags to ARM64.
foreach ($path in @($armLinkPath,$vcArmLib,$sdkUm,$sdkUcrt)) {
    if ([string]::IsNullOrWhiteSpace($path) -or $path.Contains("'") -or $path -notmatch '\A[A-Za-z]:\\') { Stop-Blocker 'verified_ARM64_link_path_not_admissible' }
}
$configPath=Join-Path $cargoHome 'config.toml'
if (Test-Path -LiteralPath $configPath) { Stop-Blocker 'unexpected_fresh_Cargo_home_config' }
@"
[target.aarch64-pc-windows-msvc]
linker = '$armLinkPath'
rustflags = [
  '-Lnative=$vcArmLib',
  '-Lnative=$sdkUm',
  '-Lnative=$sdkUcrt'
]
"@ | Set-Content -LiteralPath $configPath -Encoding utf8NoBOM
$configHash=Hash $configPath
$buildPath=Join-Path $fixture 'cargo-arm64-release.jsonl'
$stderrPath=Join-Path $fixture 'cargo-arm64-release-stderr.txt'
& cargo build -p fadda --bin fadda --release --target $target --frozen -vv --message-format=json 2> $stderrPath |
    Set-Content -LiteralPath $buildPath -Encoding utf8NoBOM
$exit=$LASTEXITCODE
$messages=@(Get-Content -LiteralPath $buildPath | Where-Object {$_.StartsWith('{')} | ForEach-Object {$_ | ConvertFrom-Json})
$errors=@($messages | Where-Object {$_.reason -eq 'compiler-message' -and $_.message.level -eq 'error'})
if ($exit -ne 0) {
    $errors | ForEach-Object {$_.message.rendered} | Write-Output
    Write-Output ('ARM64_RELEASE_LINK_EXIT=' + $exit)
    Write-Output ('ARM64_RELEASE_FAILED_BUILD_LEDGER_SHA256=' + (Hash $buildPath))
    Stop-Blocker 'actual_ARM64_locked_release_link_failed_no_tool_or_dependency_changes'
}
$finish=@($messages | Where-Object {$_.reason -ceq 'build-finished'})
if ($finish.Count -ne 1 -or -not $finish[0].success -or $errors.Count) { throw 'Cargo release link completion receipt inconsistent.' }
# Validate Cargo's actual final Rust invocation names target and verified exact target linker.
$running=@(Get-Content -LiteralPath $stderrPath | Where-Object {
    $_ -match '--crate-name fadda(?:\s|")' -and $_ -match '--crate-type bin' -and $_.Contains($target)
})
if ($running.Count -ne 1) { throw 'Final native ARM64 compiler command receipt not unique.' }
# Cargo may quote/escape Windows paths; compare the exact admitted path spelling after only slash/escape representation normalization.
$cmd=$running[0].Replace('\\','\').Replace('/','\')
if (-not $cmd.Contains($armLinkPath) -or -not $cmd.Contains($vcArmLib) -or -not $cmd.Contains($sdkUm) -or -not $cmd.Contains($sdkUcrt)) {
    throw 'Final native ARM64 compiler command does not prove the exact preverified linker and target library paths.'
}
$vcReceipt.linker_executed=$true
$arts=@($messages | Where-Object {$_.reason -ceq 'compiler-artifact'})
$packages=@{};foreach ($p in $metadata.packages) {$packages[[string]$p.id]=$p}
$prefix=(Join-Path $targetDir "$target\release")+'\'
$localExpected=@('fadda','fadda-core','fadda-guard','fadda-proof','fadda-index','fadda-usn','fadda-ai','fadda-netref','fadda-exec','fadda-mover','fadda-undelete','fadda-server','fadda-ui')
$localBuilt=[Collections.Generic.List[string]]::new()
$armCrateBuilt=$false
$targetArtifacts=[Collections.Generic.List[object]]::new()
foreach ($a in $arts) {
    $id=[string]$a.package_id
    if (-not $packages.ContainsKey($id)) { throw 'Unknown actual release artifact identity.' }
    $p=$packages[$id]; $names=@($a.filenames)
    if ($a.target.kind -contains 'lib' -or $a.target.kind -contains 'bin') {
        $inTarget=($names.Count -gt 0 -and @($names | Where-Object {-not ([string]$_).StartsWith($prefix,[StringComparison]::OrdinalIgnoreCase)}).Count -eq 0)
        if ($inTarget) {
            if ($p.name -ceq 'windows_x86_64_msvc') { throw 'Unexpected x64 import crate built as ARM64 target.' }
            if ($p.name -ceq 'windows_aarch64_msvc' -and $p.version -ceq '0.52.6' -and $p.source -ceq 'registry+https://github.com/rust-lang/crates.io-index') {$armCrateBuilt=$true}
            if ($null -eq $p.source -and $p.name -cin $localExpected) {$localBuilt.Add([string]$p.name)}
            $targetArtifacts.Add([ordered]@{name=$p.name;version=$p.version;kind=$a.target.kind;source=$p.source})
        }
    }
}
$local=@($localBuilt | Sort-Object -Unique)
$native=@($arts | Where-Object {$_.target.name -ceq 'fadda' -and $_.target.kind -contains 'bin' -and $null -ne $_.executable})
$expectedExe=Join-Path $prefix 'fadda.exe'
if (-not $armCrateBuilt -or $local.Count -ne $localExpected.Count -or @($localExpected | Where-Object {$_ -cnotin $local}).Count -or
    $native.Count -ne 1 -or $native[0].executable -ine $expectedExe -or -not (PlainNonzero $expectedExe) -or
    (Hash (Join-Path $PWD.Path 'Cargo.lock')) -cne $lockHash -or (Hash $configPath) -cne $configHash -or
    (& git status --porcelain --untracked-files=all | Out-String).Trim()) {
    throw 'ARM64 release actual artifact set incomplete, wrong artifact path or changed checkout/config.'
}
$assets=@(Get-ChildItem -LiteralPath $targetDir -File -Recurse -Filter 'embedded_assets.rs')
if ($assets.Count -ne 1) { throw 'Generated developer asset source not unique.' }
$assetText=Get-Content -LiteralPath $assets[0].FullName -Raw
if ($assetText -match 'include_bytes!' -or $assetText -notmatch 'let _ = path;' -or $assetText -notmatch 'None') {
    throw 'Unexpected embedded developer web assets.'
}
# Bounded, read-only static PE/COFF parser of the exact locally linked file. Never LoadLibrary, execute, or install it.
# Microsoft PE Format: https://learn.microsoft.com/en-us/windows/win32/debug/pe-format
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;
public sealed class FaddaArmPeReceipt
{
    public string machine; public string magic; public int subsystem;
    public int section_count; public uint size_of_image; public uint entrypoint_rva;
    public bool executable_not_dll; public bool certificate_directory_absent;
    public int import_symbol_count; public int regular_dll_count; public int delay_dll_count;
    public List<ImportRow> imports=new List<ImportRow>();
    public sealed class ImportRow {
        public string kind; public string dll; public List<string> symbols=new List<string>();
    }
}
public sealed class FaddaArmStaticPe
{
    private readonly byte[] b;
    private uint sizeOfHeaders;
    private readonly List<Section> sections=new List<Section>();
    private int countSymbols;
    private sealed class Section {public uint va,virtualSize,rawSize,rawStart;}
    private FaddaArmStaticPe(byte[] input) {b=input;}
    private void Bounds(long off,long size) {
        if(off<0 || size<0 || off>b.LongLength || size>b.LongLength-off) throw new InvalidDataException("PE range outside owned file");
    }
    private ushort U16(long off) {Bounds(off,2);return BitConverter.ToUInt16(b,(int)off);}
    private uint U32(long off) {Bounds(off,4);return BitConverter.ToUInt32(b,(int)off);}
    private ulong U64(long off) {Bounds(off,8);return BitConverter.ToUInt64(b,(int)off);}
    private uint Add(uint a,uint offset) {ulong v=(ulong)a+offset;if(v>uint.MaxValue)throw new InvalidDataException("RVA overflow");return (uint)v;}
    private long Map(uint rva,uint size) {
        if(size==0)throw new InvalidDataException("zero mapped length");
        ulong end=(ulong)rva+size;
        if(end>uint.MaxValue+1UL)throw new InvalidDataException("RVA range overflow");
        long found=-1;
        if(rva<sizeOfHeaders && end<=sizeOfHeaders) {Bounds(rva,size);found=rva;}
        foreach(var s in sections) {
            if(rva<s.va)continue;
            ulong delta=(ulong)rva-s.va;
            if(delta+size>s.rawSize)continue;
            if(delta+size>Math.Max(s.virtualSize,s.rawSize))continue;
            long off=(long)s.rawStart+(long)delta;Bounds(off,size);
            if(found>=0)throw new InvalidDataException("ambiguous RVA mapping");
            found=off;
        }
        if(found<0)throw new InvalidDataException("unmapped RVA");
        return found;
    }
    private string Text(uint rva,int max) {
        StringBuilder s=new StringBuilder();
        for(uint i=0;i<(uint)max;i++){
            byte c=b[(int)Map(Add(rva,i),1)];
            if(c==0) {
                if(s.Length==0)throw new InvalidDataException("empty import name");
                return s.ToString();
            }
            if(c<32 || c>126)throw new InvalidDataException("nonprintable static import name");
            s.Append((char)c);
        }
        throw new InvalidDataException("static import string exceeds bound");
    }
    private List<string> Thunks(uint rva) {
        var result=new List<string>();
        if(rva==0)throw new InvalidDataException("missing import thunk");
        for(uint idx=0;idx<=2048;idx++){
            ulong x=U64(Map(Add(rva,checked(idx*8)),8));
            if(x==0)return result;
            if(++countSymbols>2048)throw new InvalidDataException("import symbol budget exceeded");
            if((x&0x8000000000000000UL)!=0){
                if((x&0x7FFFFFFFFFFF0000UL)!=0)throw new InvalidDataException("invalid ordinal thunk");
                result.Add("ordinal:"+((ushort)x).ToString());
            }else{
                if(x>uint.MaxValue-2)throw new InvalidDataException("invalid import name RVA");
                uint nameRva=(uint)x; Map(nameRva,2);result.Add(Text(Add(nameRva,2),512));
            }
        }
        throw new InvalidDataException("unterminated thunk table");
    }
    private void ReadDirectory(FaddaArmPeReceipt r,uint rva,uint size,bool delay) {
        if(rva==0 && size==0)return;
        uint stride=delay?32u:20u;
        if(rva==0 || size<stride || size>262144)throw new InvalidDataException("invalid import directory size");
        for(uint i=0;i<128;i++){
            uint offset=checked(i*stride);
            if((ulong)offset+stride>size)throw new InvalidDataException("import directory terminator not within declared range");
            long d=Map(Add(rva,offset),stride);
            bool zero=true;for(uint k=0;k<stride;k+=4)if(U32(d+k)!=0)zero=false;
            if(zero)return;
            uint name,thunk;
            if(delay) {
                if(U32(d)!=1)throw new InvalidDataException("unsupported non-RVA delay import descriptor");
                name=U32(d+4);thunk=U32(d+16);
            }else{
                name=U32(d+12);thunk=U32(d);
                if(U32(d+16)==0)throw new InvalidDataException("regular import missing IAT");
                if(thunk==0)thunk=U32(d+16);
            }
            if(name==0)throw new InvalidDataException("missing import DLL name");
            string dll=Text(name,260);
            if(!Regex.IsMatch(dll,@"\A[A-Za-z0-9_.-]+\.dll\z",RegexOptions.IgnoreCase|RegexOptions.CultureInvariant))throw new InvalidDataException("invalid static DLL leaf");
            r.imports.Add(new FaddaArmPeReceipt.ImportRow{kind=delay?"delay":"regular",dll=dll,symbols=Thunks(thunk)});
            if(delay)r.delay_dll_count++;else r.regular_dll_count++;
        }
        throw new InvalidDataException("import descriptor budget exceeded");
    }
    public static FaddaArmPeReceipt Inspect(string path) {
        FileInfo file=new FileInfo(path);
        if(file.Length<512 || file.Length>64L*1024*1024)throw new InvalidDataException("owned PE file size outside bound");
        byte[] raw=File.ReadAllBytes(path);
        if(raw.LongLength!=file.Length)throw new InvalidDataException("owned PE changed length");
        return new FaddaArmStaticPe(raw).Parse();
    }
    private FaddaArmPeReceipt Parse(){
        if(!BitConverter.IsLittleEndian || U16(0)!=0x5A4D)throw new InvalidDataException("MZ invalid");
        uint pe=U32(0x3c);if(pe<64 || U32(pe)!=0x00004550)throw new InvalidDataException("PE signature invalid");
        long coff=(long)pe+4;
        ushort machine=U16(coff), num=U16(coff+2), optSize=U16(coff+16), characteristics=U16(coff+18);
        if(machine!=0xAA64 || num<1 || num>96 || (characteristics&2)==0 || (characteristics&0x2000)!=0)throw new InvalidDataException("not a native ARM64 executable image");
        long opt=coff+20; Bounds(opt,optSize);
        if(optSize<112 || U16(opt)!=0x20B)throw new InvalidDataException("not PE32+");
        uint dirs=U32(opt+108);
        if(dirs<14 || dirs>16 || 112L+8L*dirs>optSize)throw new InvalidDataException("PE data directory bound");
        sizeOfHeaders=U32(opt+60);Bounds(0,sizeOfHeaders);
        long sectionBase=opt+optSize;Bounds(sectionBase,40L*num);
        if(sectionBase+40L*num>sizeOfHeaders)throw new InvalidDataException("section headers beyond SizeOfHeaders");
        for(int i=0;i<num;i++){
            long h=sectionBase+40L*i;
            var s=new Section{virtualSize=U32(h+8),va=U32(h+12),rawSize=U32(h+16),rawStart=U32(h+20)};
            if(s.rawSize>0){Bounds(s.rawStart,s.rawSize);if(s.rawStart<sizeOfHeaders)throw new InvalidDataException("section raw data overlaps headers");}
            sections.Add(s);
        }
        var r=new FaddaArmPeReceipt{machine="0xAA64",magic="0x020B",subsystem=U16(opt+68),section_count=num,
            size_of_image=U32(opt+56),entrypoint_rva=U32(opt+16),executable_not_dll=true,
            certificate_directory_absent=(U32(opt+112+4*8)==0 && U32(opt+116+4*8)==0)};
        if(r.subsystem!=2 || r.size_of_image==0 || r.entrypoint_rva==0 || !r.certificate_directory_absent)throw new InvalidDataException("unexpected GUI/subsystem/image/signing metadata");
        Map(r.entrypoint_rva,1);
        ReadDirectory(r,U32(opt+112+1*8),U32(opt+116+1*8),false);
        ReadDirectory(r,U32(opt+112+13*8),U32(opt+116+13*8),true);
        if(r.regular_dll_count==0 || countSymbols==0)throw new InvalidDataException("static import evidence absent");
        r.import_symbol_count=countSymbols;
        return r;
    }
}
'@
$nativeFile=Get-Item -LiteralPath $expectedExe -Force
$nativeHash=Hash $nativeFile.FullName
$pe=[FaddaArmStaticPe]::Inspect($nativeFile.FullName)
if ((Hash $nativeFile.FullName) -cne $nativeHash -or (Get-AuthenticodeSignature -LiteralPath $nativeFile.FullName).Status -ne 'NotSigned') {
    throw 'Owned native ARM64 file changed or unexpectedly signed.'
}
[ordered]@{
    schema_version=1;product_commit=$head;gate_commit=$gateHead;run_id=$env:GITHUB_RUN_ID;run_attempt=$env:GITHUB_RUN_ATTEMPT
    rustc_verbose=$rust;host='x86_64-pc-windows-msvc';target=$target;toolchain=$toolchain
    lock_blob=$lockBlob;lock_sha256=$lockHash;installer_blob=$installerBlob;installer_architecture_unchanged='x64os'
    architecture_source_match_count=$archLines.Count;sdk=$sdkReceipt;msvc=$vcReceipt;std=$stdReceipt
    arm64_locked_target_package='windows_aarch64_msvc 0.52.6';arm64_locked_package_sha256=(Hash $archives[0])
    x64_host_locked_metadata_package='windows_x86_64_msvc 0.52.6';x64_host_locked_package_sha256=(Hash $hostArchives[0])
    metadata_sha256=(Hash $metaPath);target_only_config_sha256=$configHash;release_build_ledger_sha256=(Hash $buildPath)
    release_build_stderr_sha256=(Hash $stderrPath);final_target_rustc_invocation_verified=$true;release_build_exit=$exit
    actual_built_local_packages=$local;actual_target_artifacts=$targetArtifacts.ToArray();arm64_target_import_crate_built=$armCrateBuilt
    embedded_assets='generated_none';generated_assets_sha256=(Hash $assets[0].FullName)
    native_arm64_exe_bytes=$nativeFile.Length;native_arm64_exe_sha256=$nativeHash;pe_static=$pe
    target_app_linked=$true;target_app_launched=$false;installer_built=$false;x64_or_arm_packaging_changed=$false
    artifact_upload_attempted=$false;signing_attempted=$false;release_publication_attempted=$false
    exclusions=@('runtime dynamic library resolution and function availability','native ARM64 runtime or emulation','Windows client or Windows 10/11 compatibility','installer and signing','release or publication')
} | ConvertTo-Json -Depth 12 -Compress | Write-Output
Write-Output 'ARM64_EXACT_FROZEN_RELEASE_LINK_PE32PLUS_STATIC_IMPORTS_PASS_NO_RUNTIME_OR_PUBLICATION'
