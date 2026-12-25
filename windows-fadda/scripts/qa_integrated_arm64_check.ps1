# Exact integrated ARM64 Windows source/check readiness; hosted Windows x64 only.
# No user device, SDK/tool install, target binary link/package/launch, installer architecture change or release.
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
$candidate='7f528b1f7a804b47fdabebfacb7e50d1cf7a4026'
$branch='refs/heads/dot/fadda-integrated-arm64-check-20261225'
$target='aarch64-pc-windows-msvc'
$toolchain='1.101.0-x86_64-pc-windows-msvc'
$lockBlob='f3fb8c045820e8485ea12449016668944ee365ef'
$installerBlob='3da9a357a5b00485731eb3498f574a81ad4988dc'
if ($env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_OS -cne 'Windows' -or $env:RUNNER_ARCH -cne 'X64' -or
    $env:QA_RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:GITHUB_REF -cne $branch -or $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or
    $env:GITHUB_SHA -notmatch '\A[0-9a-f]{40}\z') { throw 'Invalid exact hosted gate identity.' }
function Hash([string]$Path) { (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() }
function Stop-Blocker([string]$Reason) {
    Write-Output ('ARM64_READINESS_BLOCKER=' + $Reason)
    throw 'ARM64 readiness admission failed; no installer or ARM app launched.'
}
$head=(& git rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $head -cne $candidate) { throw 'Exact candidate checkout mismatch.' }
$gateHead=(& git -C $PSScriptRoot rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $gateHead -cne $env:GITHUB_SHA -or $gateHead -ceq $head) { throw 'Separate QA checkout mismatch.' }
foreach ($pin in @(
    [ordered]@{path='windows-fadda/Cargo.lock';sha=$lockBlob},
    [ordered]@{path='windows-fadda/installer/fadda.iss';sha=$installerBlob}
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
foreach ($choice in $vcChoices) {
    $link=Join-Path $choice.FullName 'bin\Hostx64\arm64\link.exe'
    $crt1=Join-Path $choice.FullName 'lib\arm64\libcmt.lib'
    $crt2=Join-Path $choice.FullName 'lib\arm64\msvcrt.lib'
    if (-not (PlainNonzero $link) -or -not (PlainNonzero $crt1) -or -not (PlainNonzero $crt2)) { continue }
    $sig=Get-AuthenticodeSignature -LiteralPath $link
    $name=if ($sig.SignerCertificate) {$sig.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName,$false)} else {$null}
    if ($sig.Status -ne 'Valid' -or $name -cne 'Microsoft Corporation') { continue }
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
$required=@('um\arm64\kernel32.lib','um\arm64\user32.lib','um\arm64\d2d1.lib','um\arm64\dwrite.lib','um\arm64\windowscodecs.lib','um\arm64\advapi32.lib','um\arm64\ole32.lib','um\arm64\shell32.lib','ucrt\arm64\ucrt.lib')
foreach ($choice in $kitChoices) {
    $missing=@($required | Where-Object {-not (PlainNonzero (Join-Path $choice.FullName $_))})
    $headers=Join-Path $kitRoot ('Include\'+$choice.Name)
    if ($missing.Count -or -not (PlainNonzero (Join-Path $headers 'um\Windows.h')) -or -not (PlainNonzero (Join-Path $headers 'shared\sdkddkver.h'))) { continue }
    $files=@($required | ForEach-Object { $p=Join-Path $choice.FullName $_; [ordered]@{name=$_.Replace('\','/');bytes=(Get-Item -LiteralPath $p).Length;sha256=(Hash $p)} })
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
foreach ($name in @('RUSTFLAGS','CARGO_ENCODED_RUSTFLAGS','CARGO_BUILD_TARGET','RUSTC_WRAPPER','RUSTC_WORKSPACE_WRAPPER','CARGO_TARGET_AARCH64_PC_WINDOWS_MSVC_LINKER')) {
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
if ($std.Count -ne 1 -or -not (PlainNonzero $std[0].FullName)) { Stop-Blocker 'ARM64_std_rlib_not_verified' }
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
$checkPath=Join-Path $fixture 'cargo-check.jsonl'
# Actual native application and every dependency checked for ARM64; no test/build/package/link/launch command.
& cargo check -p fadda --bin fadda --target $target --frozen --message-format=json |
    Set-Content -LiteralPath $checkPath -Encoding utf8NoBOM
$exit=$LASTEXITCODE
$messages=@(Get-Content -LiteralPath $checkPath | Where-Object {$_.StartsWith('{')} | ForEach-Object {$_ | ConvertFrom-Json})
$errors=@($messages | Where-Object {$_.reason -eq 'compiler-message' -and $_.message.level -eq 'error'})
if ($exit -ne 0) {
    $errors | ForEach-Object {$_.message.rendered} | Write-Output
    Write-Output ('ARM64_CARGO_CHECK_EXIT=' + $exit)
    Stop-Blocker 'actual_ARM64_cargo_check_failed'
}
$finish=@($messages | Where-Object {$_.reason -ceq 'build-finished'})
if ($finish.Count -ne 1 -or -not $finish[0].success -or $errors.Count) { throw 'Cargo check completion receipt inconsistent.' }
$arts=@($messages | Where-Object {$_.reason -ceq 'compiler-artifact'})
$packages=@{}; foreach ($p in $metadata.packages) {$packages[[string]$p.id]=$p}
$prefix=(Join-Path $targetDir "$target\debug")+'\'
$localExpected=@('fadda','fadda-core','fadda-guard','fadda-proof','fadda-index','fadda-usn','fadda-ai','fadda-netref','fadda-exec','fadda-mover','fadda-undelete','fadda-server','fadda-ui')
$localChecked=[Collections.Generic.List[string]]::new()
$armCrateChecked=$false
$targetArtifacts=[Collections.Generic.List[object]]::new()
foreach ($a in $arts) {
    $id=[string]$a.package_id
    if (-not $packages.ContainsKey($id)) { throw 'Unknown actual artifact identity.' }
    $p=$packages[$id]
    $names=@($a.filenames)
    if ($a.target.kind -contains 'lib' -or $a.target.kind -contains 'bin') {
        $inTarget=($names.Count -gt 0 -and @($names | Where-Object {-not ([string]$_).StartsWith($prefix,[StringComparison]::OrdinalIgnoreCase)}).Count -eq 0)
        if ($inTarget) {
            if ($p.name -ceq 'windows_x86_64_msvc') { throw 'Unexpected x64 import crate checked as ARM64 target.' }
            if ($p.name -ceq 'windows_aarch64_msvc' -and $p.version -ceq '0.52.6' -and $p.source -ceq 'registry+https://github.com/rust-lang/crates.io-index') {$armCrateChecked=$true}
            if ($null -eq $p.source -and $p.name -cin $localExpected) {$localChecked.Add([string]$p.name)}
            if ($p.name -ceq 'fadda' -and $null -ne $a.executable) { throw 'Cargo check unexpectedly produced a native app executable.' }
            $targetArtifacts.Add([ordered]@{name=$p.name;version=$p.version;kind=$a.target.kind;source=$p.source})
        }
    }
}
$local=@($localChecked | Sort-Object -Unique)
if (-not $armCrateChecked -or $local.Count -ne $localExpected.Count -or @($localExpected | Where-Object {$_ -cnotin $local}).Count -or
    @(Get-ChildItem -LiteralPath (Join-Path $targetDir $target) -File -Recurse -Filter 'fadda.exe').Count -or
    (Hash (Join-Path $PWD.Path 'Cargo.lock')) -cne $lockHash -or (& git status --porcelain --untracked-files=all | Out-String).Trim()) {
    throw 'ARM64 check actual local/target artifact set incomplete, unexpected app or changed checkout.'
}
[ordered]@{
    schema_version=1;product_commit=$head;gate_commit=$gateHead;run_id=$env:GITHUB_RUN_ID;run_attempt=$env:GITHUB_RUN_ATTEMPT
    rustc_verbose=$rust;host='x86_64-pc-windows-msvc';target=$target;toolchain=$toolchain
    lock_blob=$lockBlob;lock_sha256=$lockHash;installer_blob=$installerBlob;installer_architecture_unchanged='x64os'
    architecture_source_match_count=$archLines.Count; sdk=$sdkReceipt; msvc=$vcReceipt;std=$stdReceipt
    arm64_locked_target_package='windows_aarch64_msvc 0.52.6';arm64_locked_package_sha256=(Hash $archives[0])
    x64_host_locked_metadata_package='windows_x86_64_msvc 0.52.6';x64_host_locked_package_sha256=(Hash $hostArchives[0])
    metadata_sha256=(Hash $metaPath);cargo_check_ledger_sha256=(Hash $checkPath);cargo_check_exit=$exit
    actual_checked_local_packages=$local;actual_target_artifacts=$targetArtifacts.ToArray();arm64_target_import_crate_checked=$armCrateChecked
    target_app_linked=$false;target_app_launched=$false;installer_built=$false;x64_or_arm_packaging_changed=$false
    exclusions=@('final ARM64 link or PE architecture','native ARM64 runtime or emulation','Windows client or Windows 10/11 compatibility','installer and signing','release or publication')
} | ConvertTo-Json -Depth 10 -Compress | Write-Output
Write-Output 'ARM64_EXACT_FROZEN_NATIVE_APP_CARGO_CHECK_PASS_NO_LINK_OR_RUNTIME'
