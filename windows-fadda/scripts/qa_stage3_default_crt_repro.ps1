# Stage3 default dynamic-CRT x64 same-source two fresh locked builds; read-only static comparison.
# No product flags/source changes, no application/package/installer launch, signing, upload, release or client.
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
$target='x86_64-pc-windows-msvc'
$branch='refs/heads/dot/fadda-stage3-default-crt-reproducibility-20261225'
$candidate='53d683f185eb03739a7ef2df80ceccc194eb2818'
$previousBuildSha256='30dd347346b1384863195ecaa525f098d934f98730670c1c1b14a9f79d43e7be'
$lockBlob='f3fb8c045820e8485ea12449016668944ee365ef'
if ($env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_OS -cne 'Windows' -or $env:RUNNER_ARCH -cne 'X64' -or
    $env:QA_RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:GITHUB_REF -cne $branch -or
    $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or $env:GITHUB_SHA -notmatch '\A[0-9a-f]{40}\z' -or
    $env:GITHUB_RUN_ID -notmatch '\A[1-9][0-9]*\z' -or $env:GITHUB_RUN_ATTEMPT -cne '1') { throw 'Invalid exact hosted QA identity.' }
$head=(& git rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $head -cne $candidate) { throw 'Pinned product mismatch.' }
$gateHead=(& git -C $PSScriptRoot rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $gateHead -cne $env:GITHUB_SHA -or $gateHead -ceq $head) { throw 'Separate QA gate identity mismatch.' }
function Hash([string]$Path) { (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() }
function AssertClean {
    $status=(& git status --porcelain --untracked-files=all | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $status.Length -ne 0) { throw 'Expected unchanged clean product checkout.' }
}
AssertClean
foreach ($pin in @(
    [ordered]@{path='windows-fadda/Cargo.lock';blob=$lockBlob},
    [ordered]@{path='windows-fadda/.cargo/config.toml';blob='9b6fe723f1415d966533f894a1061481f8010fcd'},
    [ordered]@{path='windows-fadda/Cargo.toml';blob='1af92a2bbffc3813c2d5ef1ecd8e770234261f8e'},
    [ordered]@{path='windows-fadda/installer/fadda.iss';blob='3da9a357a5b00485731eb3498f574a81ad4988dc'}
)) {
    $actual=(& git rev-parse ("HEAD:"+$pin.path) | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $actual -cne $pin.blob) { throw ('Pinned product config mismatch: '+$pin.path) }
}
$productPins=@'
[
  {
    "path": "windows-fadda/crates/fadda-cli/src/analyze_all_local.rs",
    "blob": "8aff45cba8066fd9dfe47d721722e8ac420614a6",
    "baseline_blob": "10f57d233a55efa2181b888fdd293dfcb2f75011"
  },
  {
    "path": "windows-fadda/crates/fadda-cli/src/main.rs",
    "blob": "49f52c2126cf3d360d1fdd069af19b007798c966",
    "baseline_blob": "cdd3a22ab1944c8db8efbe5e6eec4d414270fb4f"
  },
  {
    "path": "windows-fadda/crates/fadda-cli/src/verify_duplicates.rs",
    "blob": "8e122d056c848caf52ec46b62e6daeac761478ce",
    "baseline_blob": "508ff75dad1cad177885e57a30c31ae8f996eaf8"
  },
  {
    "path": "windows-fadda/crates/fadda-core/src/completeness_share.rs",
    "blob": "4404bef153c802281ed2beadd9c7e3969cbac4d5",
    "baseline_blob": "d668992c2260a64b7bba0965f9f7506de3bbb018"
  },
  {
    "path": "windows-fadda/crates/fadda-core/src/types.rs",
    "blob": "876ecc5173f35acfd51fff3c24eb0804c5d5cd26",
    "baseline_blob": "64057f5cbd4a14f65ccdfeb5a99e9fa321854e8c"
  },
  {
    "path": "windows-fadda/crates/fadda-index/src/lib.rs",
    "blob": "e25ae97c78bce71a2dfd2043e86246378a7385b2",
    "baseline_blob": "9719b92c50032483976e9aec083d4d081c782d19"
  },
  {
    "path": "windows-fadda/crates/fadda-index/src/mft.rs",
    "blob": "b9f388e75abfce727bc6753228b0638b6bcf4649",
    "baseline_blob": "c0b48c8dfed62091bcff3df180da057acb29ac26"
  },
  {
    "path": "windows-fadda/crates/fadda-index/src/smart.rs",
    "blob": "af790777564f8637819ef2a152d19cbb5322154a",
    "baseline_blob": "b6cf44e11e4536b3c7bc9f3457be31e951d7d597"
  },
  {
    "path": "windows-fadda/crates/fadda-mover/src/appmove_stream_admission.rs",
    "blob": "403606db208c2340a39bc0513d336f6cc8ca1768",
    "baseline_blob": null
  },
  {
    "path": "windows-fadda/crates/fadda-mover/src/backup.rs",
    "blob": "53c994b26055d09aa967fe724395546b8e5b767f",
    "baseline_blob": "6aee905989698983c852368c531b79c93bc4a363"
  },
  {
    "path": "windows-fadda/crates/fadda-mover/src/lib.rs",
    "blob": "e37abf373c58e633ff28a06941f30f5e54532397",
    "baseline_blob": "19970c72e511157ed3fb687f336f43e3e6bc9df8"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/inventory_progress.rs",
    "blob": "9c5c195ccfc531109f44ad11a5fca75e3e2971d7",
    "baseline_blob": null
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/layout.rs",
    "blob": "2262ede44d72bcec3c65cabc57b608211cd5425f",
    "baseline_blob": "1004c20043f7d16444f73aacdbbda8b30c94d045"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/lib.rs",
    "blob": "661aa94cd8366a696cb26c02fcaae09b38e02490",
    "baseline_blob": "34793c8ab1bc365c0cc5f68918ab8b0a02832b60"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/state.rs",
    "blob": "152d73d5f1567697d6cb25fcdeb1f89daf78dcbd",
    "baseline_blob": "22463559cc49df85d18158d605f93d528ef6690a"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/win_d2d.rs",
    "blob": "d2879c70d7e1dd930f9f916ae6fef398127db5d5",
    "baseline_blob": "99a668c4863d5449777a80dceeaef63c081efc0d"
  },
  {
    "path": "windows-fadda/crates/fadda-undelete/src/fat.rs",
    "blob": "8977233db6d845ee94151dd1fd1e4d133b23b4fb",
    "baseline_blob": "3a088087a3fac3cf3d9d90142812f8237c0f7d8f"
  },
  {
    "path": "windows-fadda/crates/fadda-undelete/src/lib.rs",
    "blob": "98620accc37cb6da524bb0f22824bde1e2b11592",
    "baseline_blob": "540b6f552d696d93cb112582deaf5996496abd54"
  },
  {
    "path": "windows-fadda/crates/fadda-undelete/src/mft_stream.rs",
    "blob": "1763fce3981e8fa32d1f207ef4807af6fe323e62",
    "baseline_blob": null
  },
  {
    "path": "windows-fadda/crates/fadda-undelete/tests/fixtures/name_consumer_fixture.rs",
    "blob": "536f0f088022b36bd2158a62ee74384d1b07ab0a",
    "baseline_blob": null
  }
]
'@ | ConvertFrom-Json
if ($productPins.Count -ne 20) { throw 'Expected 20 changed product source pins vs 7f528b1.' }
foreach ($pin in $productPins) {
    $actual=(& git rev-parse ("HEAD:"+$pin.path) | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $actual -cne $pin.blob) { throw ('Pinned product source mismatch: '+$pin.path) }
}
$lockPath=Join-Path $PWD.Path 'Cargo.lock'
$lockHash=Hash $lockPath
if ($lockHash -cne 'bfc0a214ce87156b8ed62822be1bb2c0140c389a9e68f39f3e4e1e083f9ca7e7') { throw 'Exact lock bytes differ.' }
$dist=Join-Path (Resolve-Path '..').Path 'artifacts\fadda\dist\public'
if (Test-Path -LiteralPath $dist) { throw 'Unexpected developer web assets.' }
$rust=(& rustc -vV | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or ($rust -split '\r?\n') -cnotcontains 'host: x86_64-pc-windows-msvc' -or
    ($rust -split '\r?\n') -cnotcontains 'release: 1.100.1' -or $rust -notmatch '(?m)^rustc 1\.100\.1 \(20ddd0171 2026-11-25\)\r?$') { throw 'Pinned official Rust 1.100.1 required.' }
$cargo=(& cargo --version | Out-String).Trim()
if ($LASTEXITCODE -ne 0) { throw 'Cargo version unavailable.' }
$defaultCfg=@(& rustc --print cfg --target $target)
if ($LASTEXITCODE -ne 0 -or $defaultCfg -cnotcontains 'target_arch="x86_64"' -or $defaultCfg -cnotcontains 'target_env="msvc"' -or
    $defaultCfg -ccontains 'target_feature="crt-static"') { throw 'Expected ordinary dynamic CRT target.' }
if (@(@($env:RUSTFLAGS,$env:CARGO_ENCODED_RUSTFLAGS,$env:CARGO_BUILD_TARGET,$env:RUSTC,$env:RUSTC_WRAPPER,$env:RUSTC_WORKSPACE_WRAPPER,
    $env:CARGO_BUILD_RUSTC_WRAPPER,$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS,$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER,
    $env:LINK,$env:_LINK_,$env:SOURCE_DATE_EPOCH,$env:CARGO_INCREMENTAL,$env:CARGO_PROFILE_RELEASE_INCREMENTAL) |
    Where-Object {-not [string]::IsNullOrEmpty($_)}).Count) { throw 'Unexpected build flag, timestamp or cache override.' }
$tempRoot=Get-Item -LiteralPath $env:RUNNER_TEMP
if (-not $tempRoot.PSIsContainer -or $tempRoot.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or $tempRoot.FullName -notmatch '^[A-Za-z]:\\') { throw 'Expected ordinary hosted temporary directory.' }
$fixture=Join-Path $tempRoot.FullName ('fadda-stage3-repro-'+[Guid]::NewGuid().ToString('N'))
if (Test-Path -LiteralPath $fixture) { throw 'Fresh fixture already exists.' }
$cargoHome=Join-Path $fixture 'cargo-home'
$targetA=Join-Path $fixture 'target-a'
$targetB=Join-Path $fixture 'target-b'
[void](New-Item -ItemType Directory -Path $fixture)
[void](New-Item -ItemType Directory -Path $cargoHome,$targetA,$targetB)
# Exact official preinstalled MSVC/SDK selection, not an image-version inference.
# Rust 1.100.1 compiler/rustc_codegen_ssa/src/back/linker.rs blob 2b9ed32...:
# explicit -C linker selects this executable; find-msvc-tools 0.1.11
# find_tools.rs blob f274b1... uses current PATH with matching VCINSTALLDIR/
# VSCMD_ARG_TGT_ARCH and returns no overriding tool environment for x64.
# Cargo target linker config passes -C linker, and MSVC LINK uses LIB.
function PlainNonzero([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $false }
    $i=Get-Item -LiteralPath $Path -Force
    return (-not $i.PSIsContainer -and -not $i.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -and $i.Length -gt 0)
}
function OrdinaryDirectory([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path -PathType Container)) { return $false }
    $i=Get-Item -LiteralPath $Path -Force
    return ($i.PSIsContainer -and -not $i.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint))
}
function Tool-Provenance([string]$Path,[string]$Publisher) {
    if (-not (PlainNonzero $Path)) { throw ('Missing ordinary tool: '+$Path) }
    $f=Get-Item -LiteralPath $Path -Force
    $sig=Get-AuthenticodeSignature -LiteralPath $f.FullName
    $name=if ($sig.SignerCertificate) { $sig.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName,$false) } else {$null}
    if ($Publisher.Length -gt 0 -and ($sig.Status -ne 'Valid' -or $name -cne $Publisher)) { throw ('Unverified tool publisher: '+$f.FullName) }
    $ver=[Diagnostics.FileVersionInfo]::GetVersionInfo($f.FullName)
    return [ordered]@{path=$f.FullName; bytes=$f.Length; sha256=(Hash $f.FullName);
        signature_status=$sig.Status.ToString(); publisher=$name;
        file_version=$ver.FileVersion; product_version=$ver.ProductVersion; file_major=$ver.FileMajorPart; file_minor=$ver.FileMinorPart; file_build=$ver.FileBuildPart; file_private=$ver.FilePrivatePart}
}
$programFilesX86=[Environment]::GetFolderPath([Environment+SpecialFolder]::ProgramFilesX86)
$vswhere=Join-Path $programFilesX86 'Microsoft Visual Studio\Installer\vswhere.exe'
$vswhereEvidence=Tool-Provenance $vswhere 'Microsoft Corporation'
$vsPath=@(& $vswhere -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -latest -property installationPath)
if ($LASTEXITCODE -ne 0 -or $vsPath.Count -ne 1 -or -not (OrdinaryDirectory $vsPath[0])) { throw 'Preinstalled MSVC x64 component missing.' }
$vsRoot=Get-Item -LiteralPath $vsPath[0] -Force
$allowed=@([Environment]::GetFolderPath([Environment+SpecialFolder]::ProgramFiles),$programFilesX86)
if (@($allowed | Where-Object {$vsRoot.FullName.StartsWith((Join-Path $_ 'Microsoft Visual Studio')+'\',[StringComparison]::OrdinalIgnoreCase)}).Count -ne 1) {
    throw 'Preinstalled VS root not under official Program Files location.'
}
$vcVersion='14.52.37025'
$vcRoot=Join-Path $vsRoot.FullName ('VC\Tools\MSVC\'+$vcVersion)
$vcBin=Join-Path $vcRoot 'bin\Hostx64\x64'
$vcLib=Join-Path $vcRoot 'lib\x64'
$x64Link=Join-Path $vcBin 'link.exe'
$x64Cl=Join-Path $vcBin 'cl.exe'
$linkEvidence=Tool-Provenance $x64Link 'Microsoft Corporation'
$clEvidence=Tool-Provenance $x64Cl 'Microsoft Corporation'
if ($linkEvidence.file_major -ne 14 -or $linkEvidence.file_minor -ne 52 -or $clEvidence.file_major -ne 19 -or $clEvidence.file_minor -ne 52) {
    throw 'Actual MSVC compiler/linker version families not expected.'
}
$sdkVersion='10.0.26100.0'
$kitRoot=Join-Path $programFilesX86 'Windows Kits\10'
$sdkRoot=Join-Path $kitRoot ('Lib\'+$sdkVersion)
$ucrtLib=Join-Path $sdkRoot 'ucrt\x64'
$umLib=Join-Path $sdkRoot 'um\x64'
$libDirs=@($vcLib,$ucrtLib,$umLib)
foreach ($dir in @((Join-Path $vsRoot.FullName 'VC'),$vcRoot,$vcBin,$kitRoot,$sdkRoot)+$libDirs) {
    if (-not (OrdinaryDirectory $dir)) { throw 'Pinned MSVC/SDK location is missing or reparse.' }
}
$boundLibraryPaths=@(
    (Join-Path $vcLib 'msvcrt.lib'),(Join-Path $vcLib 'vcruntime.lib'),
    (Join-Path $vcLib 'libcmt.lib'),(Join-Path $vcLib 'libvcruntime.lib'),
    (Join-Path $ucrtLib 'ucrt.lib'),(Join-Path $ucrtLib 'libucrt.lib'),
    (Join-Path $umLib 'kernel32.lib'),(Join-Path $umLib 'user32.lib'),
    (Join-Path $umLib 'd2d1.lib'),(Join-Path $umLib 'dwrite.lib'),
    (Join-Path $umLib 'windowscodecs.lib'),(Join-Path $umLib 'advapi32.lib'),
    (Join-Path $umLib 'ole32.lib'),(Join-Path $umLib 'shell32.lib')
)
$toolLibraries=@(foreach ($p in $boundLibraryPaths) {
    if (-not (PlainNonzero $p)) { throw ('Missing ordinary preinstalled library: '+$p) }
    [ordered]@{path=$p; bytes=(Get-Item -LiteralPath $p).Length; sha256=(Hash $p)}
})
if ($toolLibraries.Count -ne 14) { throw 'Unexpected selected library count.' }
# Rust comes from official rustup 1.100.1 hydration. Capture its actual bytes
# and signature status, not a claim that the Rust distribution uses Microsoft signing.
$rustupRoot=@(& rustup show home)
if ($LASTEXITCODE -ne 0 -or $rustupRoot.Count -ne 1 -or -not (OrdinaryDirectory $rustupRoot[0])) { throw 'Official rustup home not resolved.' }
$rustcPaths=@(& rustup which --toolchain 1.100.1 rustc)
if ($LASTEXITCODE -ne 0 -or $rustcPaths.Count -ne 1) { throw 'Pinned Rust compiler path unavailable.' }
$rustcPath=Join-Path $rustupRoot[0] 'toolchains\1.100.1-x86_64-pc-windows-msvc\bin\rustc.exe'
if (-not [string]::Equals($rustcPaths[0].Trim(),$rustcPath,[StringComparison]::OrdinalIgnoreCase)) { throw 'Unexpected pinned Rust compiler path.' }
$rustEvidence=Tool-Provenance $rustcPath ''
$rustExact=(& $rustcPath -vV | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $rustExact -cne $rust) { throw 'Explicit Rust executable does not match prior exact rustup version.' }
# Set *only this hosted process* compiler/linker and selected x64 library search
# paths. Product config/flags stay unchanged, target dynamic CRT is unchanged.
$env:RUSTC=$rustcPath
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=$x64Link
$env:VCINSTALLDIR=(Join-Path $vsRoot.FullName 'VC')+'\'
$env:VSINSTALLDIR=$vsRoot.FullName+'\'
$env:VSCMD_ARG_TGT_ARCH='x64'
$env:VSCMD_ARG_HOST_ARCH='x64'
$env:VCToolsVersion=$vcVersion
$env:VCToolsInstallDir=$vcRoot+'\'
$env:WindowsSdkDir=$kitRoot+'\'
$env:WindowsSDKVersion=$sdkVersion+'\'
$env:UniversalCRTSdkDir=$kitRoot+'\'
$env:UCRTVersion=$sdkVersion
$env:LIB=($libDirs -join ';')
$env:PATH=$vcBin+';'+$env:PATH
$resolvedLink=Get-Command link.exe -CommandType Application | Select-Object -First 1
if ($null -eq $resolvedLink -or -not [string]::Equals($resolvedLink.Source,$x64Link,[StringComparison]::OrdinalIgnoreCase)) { throw 'Current x64 linker path does not match binding.' }
$toolchainReceipt=[ordered]@{
    scope='explicit_target_linker_and_MSVC_SDK_search_environment_not_exhaustive_loaded_library_trace'
    rustup_pinned_version='1.100.1'; rustc=$rustEvidence; rustc_verbose=$rustExact
    vswhere=$vswhereEvidence; vs_root=$vsRoot.FullName; vc_toolset_version=$vcVersion; vc_root=$vcRoot
    cl_inventory_only=$clEvidence; native_cl_compilation_claimed=$false
    linker=$linkEvidence; target_linker=$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER; path_resolved_linker=$resolvedLink.Source
    sdk_version=$sdkVersion; sdk_root=$sdkRoot; selected_lib_dirs=$libDirs; selected_library_inventory=$toolLibraries
    rustc_explicit_linker_command_verified=$false; final_rustc_command_sha256=$null; verbose_build_stderr_sha256=$null
    pe_linker_major=$null; pe_linker_minor=$null; pe_linker_version_matches=$false; selected_inputs_stable_postbuild=$false
    runtime_package_version_exact_minimum_certified=$false; all_linked_libraries_independently_traced=$false
}
Write-Output ('STAGE2_ACTUAL_PREBUILD_TOOLCHAIN='+($toolchainReceipt | ConvertTo-Json -Depth 8 -Compress))


# Bind actual tool files and selected library bytes to the already accepted ordinary MSVC gate.
$expectedTools=@'
[
  {
    "name": "vswhere.exe",
    "bytes": 469456,
    "sha256": "c54f3b7c9164ea9a0db8641e81ecdda80c2664ef5a47c4191406f848cc07c662"
  },
  {
    "name": "link.exe",
    "bytes": 3592544,
    "sha256": "5aaf9365fabd86eb2a7f3fccd85c835e1453c462a93d44270058ba583414c276"
  },
  {
    "name": "cl.exe",
    "bytes": 784232,
    "sha256": "d8c46a127d398eba987caecda686ec54f8563774535d364a784aaffac7daadee"
  },
  {
    "name": "rustc.exe",
    "bytes": 111104,
    "sha256": "f541bdcfb8aa8d620aaefd9d61ef2766261e8aac163f63e210935093d72f92d2"
  },
  {
    "name": "msvcrt.lib",
    "bytes": 8163522,
    "sha256": "e61d5927b64d5448675b403b3cb43c33ae737237408cc18a8944da3d27b8acdb"
  },
  {
    "name": "vcruntime.lib",
    "bytes": 269956,
    "sha256": "54707f836c459a6bab635ca0f91f46f25bab88559b40c6d69ed36c7a1563481b"
  },
  {
    "name": "libcmt.lib",
    "bytes": 6516864,
    "sha256": "3e31fc7708c00abdc5f3af055e09b56c846f703754ca85666a4d3493ed2434e8"
  },
  {
    "name": "libvcruntime.lib",
    "bytes": 2350150,
    "sha256": "4af4da72047bd579ef45a3c75fda7c16ee6e2f441c72e32770b3c113c2595a1f"
  },
  {
    "name": "ucrt.lib",
    "bytes": 285588,
    "sha256": "7ef4eac926bf597d2f243f16cdfed7e0db22cb3ca34a1d7e088a84c994a03d66"
  },
  {
    "name": "libucrt.lib",
    "bytes": 43370172,
    "sha256": "c3a20426b5142bfd0848468a3b95c47440759f0391ef2764e5020672811803cb"
  },
  {
    "name": "kernel32.lib",
    "bytes": 311908,
    "sha256": "842f5ce7ad8cf5aab7491b791e7968d2be510ae93f4019d3311797289399d221"
  },
  {
    "name": "user32.lib",
    "bytes": 170460,
    "sha256": "e86009160c44b11e57565e2eefa78d1e878dc12e50f760ef25bbea143b74a773"
  },
  {
    "name": "d2d1.lib",
    "bytes": 4396,
    "sha256": "f85ef040051beaf65cdf71d20d1991721f6f2be1f7d4857851000c752795d3b2"
  },
  {
    "name": "dwrite.lib",
    "bytes": 1746,
    "sha256": "168a644673176f873ff228e4050e48057838d685dd9a60ec24c7238b2be4161b"
  },
  {
    "name": "windowscodecs.lib",
    "bytes": 391528,
    "sha256": "8d58ff6f6e2ef15f2e1e43eb2094359639c67978db457d391bbe0fd25a441806"
  },
  {
    "name": "advapi32.lib",
    "bytes": 178306,
    "sha256": "ecafe89a632a35b183c2129d2d8612b31a4d43a9cda78c4b2e3bc6b130ae3c6f"
  },
  {
    "name": "ole32.lib",
    "bytes": 118864,
    "sha256": "f7b6d1e4a2f2a16c6a78ed821c8aa7f0b488112bb4da778285086e4588ca197a"
  },
  {
    "name": "shell32.lib",
    "bytes": 272252,
    "sha256": "c6a7ee4c2f67832d9d73700ff778cddd818c57f5b5355195e0dea00b79d2fe8e"
  }
]
'@ | ConvertFrom-Json
$actualTools=@($vswhereEvidence,$linkEvidence,$clEvidence,$rustEvidence)+$toolLibraries
if ($expectedTools.Count -ne 18 -or $actualTools.Count -ne 18) { throw 'Unexpected build tool/library inventory count.' }
foreach ($expected in $expectedTools) {
    $match=@($actualTools | Where-Object {[IO.Path]::GetFileName($_.path) -ceq $expected.name})
    if ($match.Count -ne 1 -or $match[0].bytes -ne $expected.bytes -or $match[0].sha256 -cne $expected.sha256) { throw ('Exact prior trusted tool/library bytes unavailable: '+$expected.name) }
}
if ($linkEvidence.file_version -cne '14.52.37032.0' -or $clEvidence.file_version -cne '19.52.37032.0') { throw 'Actual signed MSVC file versions differed.' }
Write-Output 'STAGE3_PRIOR_BOUND_TOOL_AND_LIBRARY_BYTES_18_OF_18_EXACT'
function AssertToolInputsStable {
    foreach ($row in $actualTools) {
        if (-not (PlainNonzero $row.path) -or (Get-Item -LiteralPath $row.path).Length -ne $row.bytes -or (Hash $row.path) -cne $row.sha256) { throw 'Build input changed.' }
    }
    if ((Hash $lockPath) -cne $lockHash) { throw 'Lock hash changed.' }
    AssertClean
}
$env:CARGO_HOME=$cargoHome
# One official existing lock hydration, then frozen offline Cargo resolution/builds.
& cargo fetch --locked --target $target
if ($LASTEXITCODE -ne 0) { throw 'Locked dependency hydration failed.' }
$env:CARGO_NET_OFFLINE='true'
$metaPath=Join-Path $fixture 'metadata.json'
& cargo metadata --manifest-path crates/fadda-cli/Cargo.toml --format-version 1 --filter-platform $target --frozen | Set-Content -LiteralPath $metaPath -Encoding utf8NoBOM
if ($LASTEXITCODE -ne 0) { throw 'Frozen metadata unavailable.' }
$treePath=Join-Path $fixture 'tree.txt'
& cargo tree -p fadda --target $target --edges normal,build --no-dedupe --frozen | Set-Content -LiteralPath $treePath -Encoding utf8NoBOM
if ($LASTEXITCODE -ne 0) { throw 'Frozen tree unavailable.' }
$metadata=Get-Content -LiteralPath $metaPath -Raw | ConvertFrom-Json
$packages=@{}
foreach ($p in $metadata.packages) { $packages[[string]$p.id]=$p }
$expectedRegistry=@'
[
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#proc-macro2@1.0.107",
    "name": "proc-macro2",
    "version": "1.0.107",
    "archive_sha256": "985e7ec9bb745e6ce6535b544d84d6cd6f7ad8bd711c398938ae983b91a766d9",
    "observed_features": [
      "default",
      "proc-macro"
    ]
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#quote@1.0.47",
    "name": "quote",
    "version": "1.0.47",
    "archive_sha256": "1fbf4db142a473a8d80c26bbf18454ed458bf8d26c8219c331daecfdbd079001",
    "observed_features": [
      "default",
      "proc-macro"
    ]
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#syn@2.0.119",
    "name": "syn",
    "version": "2.0.119",
    "archive_sha256": "872831b642d1a07999a962a351ed35b955ea2cfc8f3862091e2a240a84f17297",
    "observed_features": [
      "clone-impls",
      "derive",
      "full",
      "parsing",
      "printing",
      "proc-macro"
    ]
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#unicode-ident@1.0.27",
    "name": "unicode-ident",
    "version": "1.0.27",
    "archive_sha256": "a2c754d6c33795a1c324727428e5a7dedb5b06195f9890bdbcba760d3e246563",
    "observed_features": []
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#windows@0.58.0",
    "name": "windows",
    "version": "0.58.0",
    "archive_sha256": "dd04d41d93c4992d421894c18c8b43496aa748dd4c081bac0dc93eb0489272b6",
    "observed_features": [
      "default",
      "Foundation",
      "Foundation_Numerics",
      "std",
      "Win32",
      "Win32_Foundation",
      "Win32_Graphics",
      "Win32_Graphics_Direct2D",
      "Win32_Graphics_Direct2D_Common",
      "Win32_Graphics_DirectWrite",
      "Win32_Graphics_Dwm",
      "Win32_Graphics_Dxgi",
      "Win32_Graphics_Dxgi_Common",
      "Win32_Graphics_Gdi",
      "Win32_Graphics_Imaging",
      "Win32_Security",
      "Win32_Storage",
      "Win32_Storage_FileSystem",
      "Win32_System",
      "Win32_System_Com",
      "Win32_System_Com_StructuredStorage",
      "Win32_System_LibraryLoader",
      "Win32_System_Threading",
      "Win32_UI",
      "Win32_UI_HiDpi",
      "Win32_UI_Input",
      "Win32_UI_Input_KeyboardAndMouse",
      "Win32_UI_Shell",
      "Win32_UI_Shell_Common",
      "Win32_UI_WindowsAndMessaging"
    ]
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#windows-core@0.58.0",
    "name": "windows-core",
    "version": "0.58.0",
    "archive_sha256": "6ba6d44ec8c2591c134257ce647b7ea6b20335bf6379a27dac5f1641fcf59f99",
    "observed_features": [
      "default",
      "std"
    ]
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#windows-implement@0.58.0",
    "name": "windows-implement",
    "version": "0.58.0",
    "archive_sha256": "2bbd5b46c938e506ecbce286b6628a02171d56153ba733b6c741fc627ec9579b",
    "observed_features": []
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#windows-interface@0.58.0",
    "name": "windows-interface",
    "version": "0.58.0",
    "archive_sha256": "053c4c462dc91d3b1504c6fe5a726dd15e216ba718e84a0e46a88fbe5ded3515",
    "observed_features": []
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#windows-result@0.2.0",
    "name": "windows-result",
    "version": "0.2.0",
    "archive_sha256": "1d1043d8214f791817bab27572aaa8af63732e11bf84aa21a45a78d6c317ae0e",
    "observed_features": [
      "default",
      "std"
    ]
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#windows-strings@0.1.0",
    "name": "windows-strings",
    "version": "0.1.0",
    "archive_sha256": "4cd9b125c486025df0eabcb585e62173c6c9eddcec5d117d3b6e8c30e2ee4d10",
    "observed_features": [
      "default",
      "std"
    ]
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#windows-targets@0.52.6",
    "name": "windows-targets",
    "version": "0.52.6",
    "archive_sha256": "9b724f72796e036ab90c1021d4780d4d3d648aca59e491e6b98e725b84e99973",
    "observed_features": []
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#windows_x86_64_msvc@0.52.6",
    "name": "windows_x86_64_msvc",
    "version": "0.52.6",
    "archive_sha256": "589f6da84c646204747d1270a2a5661ea66ed1cced2631d546fdfb155959f9ec",
    "observed_features": []
  }
]
'@ | ConvertFrom-Json
if ($expectedRegistry.Count -ne 12) { throw 'Expected 12 exact registry dependencies.' }
foreach ($r in $expectedRegistry) {
    $name=$r.name+'-'+$r.version+'.crate'
    $archives=@(Get-ChildItem -LiteralPath (Join-Path $cargoHome 'registry\cache') -File -Recurse -Filter $name | Where-Object {$_.Name -ceq $name})
    if ($archives.Count -ne 1 -or (Hash $archives[0].FullName) -cne $r.archive_sha256) { throw ('Locked registry archive not exact: '+$name) }
}
# Reuse the exact bounded PE-only parser from the verified x64 CRT comparison.
# Only bytes of the current owned build are read; no executable is launched.
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;
public sealed class FaddaX64PeReceipt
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
public sealed class FaddaX64StaticPe
{
    private readonly byte[] b;
    private uint sizeOfHeaders;
    private readonly List<Section> sections=new List<Section>();
    private int countSymbols;
    private sealed class Section {public uint va,virtualSize,rawSize,rawStart;}
    private FaddaX64StaticPe(byte[] input) {b=input;}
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
    private void ReadDirectory(FaddaX64PeReceipt r,uint rva,uint size,bool delay) {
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
            r.imports.Add(new FaddaX64PeReceipt.ImportRow{kind=delay?"delay":"regular",dll=dll,symbols=Thunks(thunk)});
            if(delay)r.delay_dll_count++;else r.regular_dll_count++;
        }
        throw new InvalidDataException("import descriptor budget exceeded");
    }
    public static FaddaX64PeReceipt Inspect(string path) {
        FileInfo file=new FileInfo(path);
        if(file.Length<512 || file.Length>64L*1024*1024)throw new InvalidDataException("owned PE file size outside bound");
        byte[] raw=File.ReadAllBytes(path);
        if(raw.LongLength!=file.Length)throw new InvalidDataException("owned PE changed length");
        return new FaddaX64StaticPe(raw).Parse();
    }
    private FaddaX64PeReceipt Parse(){
        if(!BitConverter.IsLittleEndian || U16(0)!=0x5A4D)throw new InvalidDataException("MZ invalid");
        uint pe=U32(0x3c);if(pe<64 || U32(pe)!=0x00004550)throw new InvalidDataException("PE signature invalid");
        long coff=(long)pe+4;
        ushort machine=U16(coff), num=U16(coff+2), optSize=U16(coff+16), characteristics=U16(coff+18);
        if(machine!=0x8664 || num<1 || num>96 || (characteristics&2)==0 || (characteristics&0x2000)!=0)throw new InvalidDataException("not a native x64 executable image");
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
        var r=new FaddaX64PeReceipt{machine="0x8664",magic="0x020B",subsystem=U16(opt+68),section_count=num,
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

function BuildFresh([string]$Output,[string]$Id) {
    if (-not (OrdinaryDirectory $Output) -or @(Get-ChildItem -LiteralPath $Output -Force).Count) { throw 'Build output must be fresh and empty.' }
    $env:CARGO_TARGET_DIR=$Output
    $buildPath=Join-Path $fixture ($Id+'-build.jsonl')
    $verbosePath=Join-Path $fixture ($Id+'-cargo-verbose.txt')
    $started=[DateTimeOffset]::UtcNow
    & cargo build -p fadda --release --bin fadda --target $target --frozen -vv --message-format=json 2> $verbosePath |
       Set-Content -LiteralPath $buildPath -Encoding utf8NoBOM
    $buildExit=$LASTEXITCODE
    $finished=[DateTimeOffset]::UtcNow
    if ($buildExit -ne 0) {
        Get-Content -LiteralPath $buildPath | Where-Object {$_.StartsWith('{')} | ForEach-Object {$_ | ConvertFrom-Json} |
            Where-Object {$_.reason -eq 'compiler-message' -and $_.message.level -eq 'error'} | ForEach-Object {$_.message.rendered} | Write-Output
        throw ('Frozen build failed: '+$Id)
    }
    $finalRust=@(Get-Content -LiteralPath $verbosePath | Where-Object {
        $_ -match 'Running ' -and $_ -match '(?:^|\s)--crate-name fadda(?:\s|$)' -and $_ -match '(?:^|\s)--crate-type bin(?:\s|$)'
    })
    if ($finalRust.Count -ne 1 -or -not $finalRust[0].Contains($rustcPath,[StringComparison]::OrdinalIgnoreCase) -or
        -not $finalRust[0].Contains(('linker='+$x64Link),[StringComparison]::OrdinalIgnoreCase) -or
        -not $finalRust[0].Contains(('--target '+$target),[StringComparison]::Ordinal) -or
        $finalRust[0] -match '(?i)(?:crt-static|/brepro|--remap-path-prefix|/PDBALTPATH:)') {
        throw 'Final Rust command does not prove exact unchanged default target/compiler/linker.'
    }
    $finalPath=Join-Path $fixture ($Id+'-final-compile-command.txt')
    [IO.File]::WriteAllText($finalPath,$finalRust[0],[Text.UTF8Encoding]::new($false))
    $messages=@(Get-Content -LiteralPath $buildPath | Where-Object {$_.StartsWith('{')} | ForEach-Object {$_ | ConvertFrom-Json})
    $finish=@($messages | Where-Object {$_.reason -ceq 'build-finished'})
    $artifacts=@($messages | Where-Object {$_.reason -ceq 'compiler-artifact'})
    $native=@($artifacts | Where-Object {$_.target.name -ceq 'fadda' -and $_.target.kind -contains 'bin' -and $null -ne $_.executable})
    $exePath=Join-Path $Output ($target+'\release\fadda.exe')
    if ($finish.Count -ne 1 -or -not $finish[0].success -or $native.Count -ne 1 -or $native[0].fresh -or
        $native[0].executable -ine $exePath -or -not (PlainNonzero $exePath)) { throw 'Expected exact freshly compiled release artifact.' }
    $exe=Get-Item -LiteralPath $exePath
    if ($exe.Length -gt 16777216) { throw 'Owned PE exceeds static comparison bound.' }
    $regIds=@($artifacts | Where-Object {$null -ne $packages[[string]$_.package_id].source} | ForEach-Object {$_.package_id} | Sort-Object -Unique)
    if ($regIds.Count -ne 12 -or @($expectedRegistry | Where-Object {$regIds -cnotcontains $_.package_id}).Count) { throw 'Unexpected built registry package identities.' }
    $rows=@(foreach ($entry in $artifacts) {
        $idKey=[string]$entry.package_id
        if (-not $packages.ContainsKey($idKey)) { throw 'Unexpected artifact package identity.' }
        $roles=@(foreach ($file in $entry.filenames) {
            if (-not $file.StartsWith($Output+'\',[StringComparison]::OrdinalIgnoreCase)) { throw 'Artifact escaped exact fresh output directory.' }
            $relative=$file.Substring($Output.Length+1)
            if ($relative.StartsWith($target+'\',[StringComparison]::OrdinalIgnoreCase)) {'target'} else {'host'}
        })
        [ordered]@{package_id=$idKey;target=$entry.target.name;kind=@($entry.target.kind|Sort-Object);types=@($entry.target.crate_types|Sort-Object);
            features=@($entry.features|Sort-Object);roles=@($roles|Sort-Object -Unique);fresh=$entry.fresh}
    })
    $rows=@($rows|Sort-Object {($_|ConvertTo-Json -Compress -Depth 6)})
    $assets=@(Get-ChildItem -LiteralPath $Output -File -Recurse -Filter 'embedded_assets.rs')
    if ($assets.Count -ne 1) { throw 'Expected a single generated asset source.' }
    $assetText=Get-Content -LiteralPath $assets[0].FullName -Raw
    if ($assetText -match 'include_bytes!' -or $assetText -notmatch 'let _ = path;' -or $assetText -notmatch 'None') { throw 'Unexpected developer asset generation.' }
    AssertToolInputsStable
    Write-Output "BUILD_FRESH_PASS=$Id" | Out-Host
    return [ordered]@{
        id=$Id;target_root=$Output;path=$exePath;sha256=(Hash $exePath);bytes=$exe.Length;fresh_final_artifact=$true
        started_utc=$started.ToString('o');finished_utc=$finished.ToString('o');started_unix=$started.ToUnixTimeSeconds();finished_unix=$finished.ToUnixTimeSeconds()
        exact_final_rustc_linker_command=$true;final_command_sha256=(Hash $finalPath);verbose_sha256=(Hash $verbosePath);build_ledger_sha256=(Hash $buildPath)
        generated_assets_sha256=(Hash $assets[0].FullName);embedded_assets='generated_none';artifact_count=$artifacts.Count;registry_id_count=$regIds.Count;artifact_projection=$rows
        tool_input_hashes_stable_after_build=$true;product_checkout_unchanged=$true;matches_prior_stage3_test_binary=((Hash $exePath) -ceq $previousBuildSha256)
    }
}
$first=BuildFresh $targetA 'first'
$second=BuildFresh $targetB 'second'
if ($first.path -ceq $second.path -or $first.target_root -ceq $second.target_root -or
    (ConvertTo-Json -InputObject $first.artifact_projection -Depth 8 -Compress) -cne (ConvertTo-Json -InputObject $second.artifact_projection -Depth 8 -Compress) -or
    $first.generated_assets_sha256 -cne $second.generated_assets_sha256) { throw 'Fresh build dependency/feature/asset projection differs.' }
AssertToolInputsStable
$peA=[FaddaX64StaticPe]::Inspect($first.path)
$peB=[FaddaX64StaticPe]::Inspect($second.path)
$runtimeA=@($peA.imports | Where-Object {$_.kind -ceq 'regular' -and $_.dll -match '(?i)^(?:vcruntime[^\\]*|api-ms-win-crt-[^\\]*|ucrtbase)\.dll$'} | ForEach-Object {$_.dll.ToLowerInvariant()} | Sort-Object -Unique)
$runtimeB=@($peB.imports | Where-Object {$_.kind -ceq 'regular' -and $_.dll -match '(?i)^(?:vcruntime[^\\]*|api-ms-win-crt-[^\\]*|ucrtbase)\.dll$'} | ForEach-Object {$_.dll.ToLowerInvariant()} | Sort-Object -Unique)
if ($runtimeA -cnotcontains 'vcruntime140.dll' -or $runtimeB -cnotcontains 'vcruntime140.dll' -or
    @($runtimeA | Where-Object {$_ -match '^api-ms-win-crt-'}).Count -eq 0 -or @($runtimeB | Where-Object {$_ -match '^api-ms-win-crt-'}).Count -eq 0) { throw 'Actual dynamic CRT imports absent.' }

# Additional bounded static PE layout/metadata/byte comparison; no file rewriting.
# Microsoft PE specification and IMAGE_DEBUG_DIRECTORY; raw COFF stamp is not
# presumed a wall-clock time if IMAGE_DEBUG_TYPE_REPRO is present.
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using System.Security.Cryptography;

public sealed class FaddaReproStatic {
    public sealed class SectionRow {
        public string name,sha256;
        public uint va,virtual_size,raw_offset,raw_size,characteristics;
        public bool executable;
    }
    public sealed class Region {
        public string kind; public int offset,length;
    }
    public sealed class DebugRow {
        public uint type,stamp,major,minor,size,rva,raw_offset;
        public string data_sha256,codeview_kind,codeview_guid,codeview_path_sha256,codeview_path_leaf;
        public uint? codeview_age;
        public int codeview_path_bytes;
        public bool codeview_path_has_own_target_root,codeview_path_has_directory;
    }
    public sealed class Snapshot {
        public string sha256,headers_sha256; public int bytes,pe_offset,coff_stamp_offset,checksum_offset;
        public uint coff_timestamp,checksum,size_of_headers,size_of_image,entrypoint,linker_major,linker_minor;
        public bool repro_debug_marker,coff_stamp_in_own_build_interval,coff_stamp_time_interpretation_allowed;
        public int raw_target_path_utf8_hits,raw_target_path_utf16_hits;
        public List<SectionRow> sections=new List<SectionRow>();
        public List<DebugRow> debug_entries=new List<DebugRow>();
        public List<Region> known_metadata=new List<Region>();
        public List<Region> known_target_paths=new List<Region>();
    }
    public sealed class DiffRow {
        public string category,section; public int differing_bytes,first_offset,last_offset;
    }
    public sealed class PairReceipt {
        public Snapshot first,second;
        public bool exact_bytes_equal,exact_size_equal,section_layout_equal,section_hashes_all_equal,all_executable_section_hashes_equal;
        public int? positional_diff_bytes,metadata_diff_bytes,observed_target_path_diff_bytes,unclassified_diff_bytes;
        public bool difference_exhausted_by_known_metadata,layout_differing;
        public List<DiffRow> positional_categories=new List<DiffRow>();
    }
    private readonly byte[] bytes;
    private readonly Snapshot r;
    private FaddaReproStatic(byte[] b) {bytes=b;r=new Snapshot();}
    private void Bounds(long offset,long length) {
        if(offset<0 || length<0 || offset>bytes.LongLength || length>bytes.LongLength-offset) throw new InvalidDataException("Repro PE range outside owned file.");
    }
    private ushort U16(long offset){Bounds(offset,2);return BitConverter.ToUInt16(bytes,(int)offset);}
    private uint U32(long offset){Bounds(offset,4);return BitConverter.ToUInt32(bytes,(int)offset);}
    private string Hash(long offset,long length) {
        Bounds(offset,length);
        using(SHA256 h=SHA256.Create()) return BitConverter.ToString(h.ComputeHash(bytes,(int)offset,(int)length)).Replace("-","").ToLowerInvariant();
    }
    private void Meta(string kind,long start,long len) {
        Bounds(start,len); if(len>0)r.known_metadata.Add(new Region{kind=kind,offset=(int)start,length=(int)len});
    }
    private long Map(uint va,uint size) {
        long address=va;
        if(address<r.size_of_headers) {
            if(address+(long)size>r.size_of_headers)throw new InvalidDataException("PE header RVA straddles.");
            Bounds(address,size);return address;
        }
        long chosen=-1;
        foreach(SectionRow row in r.sections) {
            long delta=address-row.va;
            if(delta<0 || delta+(long)size>row.raw_size)continue;
            if(chosen>=0)throw new InvalidDataException("Ambiguous PE RVA.");
            chosen=(long)row.raw_offset+delta;
        }
        if(chosen<0)throw new InvalidDataException("Unmapped PE data RVA.");
        Bounds(chosen,size);return chosen;
    }
    private void TargetPathHits(string target) {
        var variants=new HashSet<string>(StringComparer.Ordinal){target,target.Replace('\\','/')};
        var seen=new HashSet<string>(StringComparer.Ordinal);
        foreach(string candidate in variants) {
            if(candidate.Length<8 || candidate.Length>2048)throw new InvalidDataException("Unexpected owned target path length.");
            foreach(bool wide in new[]{false,true}) {
                byte[] needle=wide?Encoding.Unicode.GetBytes(candidate):Encoding.UTF8.GetBytes(candidate);
                for(int i=0;i<=bytes.Length-needle.Length;i++){
                    if(bytes[i]!=needle[0])continue;
                    bool yes=true;
                    for(int k=1;k<needle.Length;k++) if(bytes[i+k]!=needle[k]) {yes=false;break;}
                    if(!yes)continue;
                    string key=i.ToString()+":"+needle.Length.ToString();
                    if(!seen.Add(key))continue;
                    if(r.known_target_paths.Count>=100)throw new InvalidDataException("Too many known owned target path occurrences.");
                    r.known_target_paths.Add(new Region{kind=wide?"exact_owned_target_path_utf16":"exact_owned_target_path_utf8",offset=i,length=needle.Length});
                    if(wide)r.raw_target_path_utf16_hits++;else r.raw_target_path_utf8_hits++;
                }
            }
        }
    }
    private Snapshot Parse(string ownTarget,long started,long finished) {
        if(bytes.Length<512 || bytes.Length>16777216 || U16(0)!=0x5a4d)throw new InvalidDataException("Unexpected bounded executable.");
        uint pe=U32(0x3c);if(pe<64||U32(pe)!=0x4550||U16(pe+4)!=0x8664)throw new InvalidDataException("Wrong PE header.");
        ushort n=U16(pe+6),optSize=U16(pe+20);
        if(n<1||n>96||optSize<240)throw new InvalidDataException("PE section/optional header bound.");
        long opt=(long)pe+24;Bounds(opt,optSize);
        if(U16(opt)!=0x20b || U32(opt+108)<16)throw new InvalidDataException("Expected PE32+ directory table.");
        r.bytes=bytes.Length;r.sha256=Hash(0,bytes.Length);r.pe_offset=(int)pe;
        r.coff_stamp_offset=(int)pe+8;r.coff_timestamp=U32(pe+8);
        r.checksum_offset=(int)opt+64;r.checksum=U32(opt+64);
        r.linker_major=bytes[opt+2];r.linker_minor=bytes[opt+3];r.entrypoint=U32(opt+16);
        r.size_of_image=U32(opt+56);r.size_of_headers=U32(opt+60);
        Bounds(0,r.size_of_headers);r.headers_sha256=Hash(0,r.size_of_headers);
        long sectionBase=opt+optSize;Bounds(sectionBase,40L*n);
        if(sectionBase+40L*n>r.size_of_headers)throw new InvalidDataException("Section table exceeds headers.");
        if(U32(opt+112+4*8)!=0||U32(opt+116+4*8)!=0)throw new InvalidDataException("Unexpected PE certificate directory.");
        Meta("coff_header_timestamp",r.coff_stamp_offset,4);
        Meta("optional_header_checksum",r.checksum_offset,4);
        var names=new HashSet<string>(StringComparer.Ordinal);
        for(int i=0;i<n;i++) {
            long h=sectionBase+40L*i;
            string name=Encoding.ASCII.GetString(bytes,(int)h,8).TrimEnd('\0');
            if(String.IsNullOrEmpty(name)||!names.Add(name))throw new InvalidDataException("Invalid/duplicate section name.");
            var row=new SectionRow{name=name,virtual_size=U32(h+8),va=U32(h+12),raw_size=U32(h+16),raw_offset=U32(h+20),characteristics=U32(h+36)};
            if(row.raw_size>0) {
                Bounds(row.raw_offset,row.raw_size);
                if(row.raw_offset<r.size_of_headers)throw new InvalidDataException("Overlapping section/header.");
                foreach(SectionRow old in r.sections) if(old.raw_size>0 && (long)row.raw_offset<(long)old.raw_offset+old.raw_size && (long)old.raw_offset<(long)row.raw_offset+row.raw_size)throw new InvalidDataException("Overlapping section raw data.");
            }
            row.executable=(row.characteristics&0x20000000u)!=0;
            row.sha256=row.raw_size>0?Hash(row.raw_offset,row.raw_size):Hash(0,0);
            r.sections.Add(row);
        }
        uint dr=U32(opt+112+6*8),ds=U32(opt+116+6*8);
        if((dr==0)!=(ds==0))throw new InvalidDataException("Invalid debug directory pair.");
        if(ds>0) {
            if(ds%28!=0 || ds>28*64)throw new InvalidDataException("Debug directory bound.");
            long table=Map(dr,ds);
            for(int i=0;i<ds/28;i++) {
                long h=table+28L*i;
                var entry=new DebugRow{stamp=U32(h+4),major=U16(h+8),minor=U16(h+10),type=U32(h+12),size=U32(h+16),rva=U32(h+20),raw_offset=U32(h+24)};
                Meta("debug_directory_timestamp",h+4,4);
                if(entry.type==16)r.repro_debug_marker=true;
                if(entry.size>0){
                    if(entry.size>1048576||entry.raw_offset==0)throw new InvalidDataException("Debug payload bound.");
                    Bounds(entry.raw_offset,entry.size);
                    if(entry.rva!=0&&Map(entry.rva,entry.size)!=entry.raw_offset)throw new InvalidDataException("Debug payload mapping differs.");
                    entry.data_sha256=Hash(entry.raw_offset,entry.size);
                    if(entry.type==2 && entry.size>=25 && U32(entry.raw_offset)==0x53445352) {
                        entry.codeview_kind="RSDS";
                        byte[] guid=new byte[16];Array.Copy(bytes,(int)entry.raw_offset+4,guid,0,16);
                        entry.codeview_guid=new Guid(guid).ToString("D");
                        entry.codeview_age=U32(entry.raw_offset+20);
                        int start=(int)entry.raw_offset+24,end=(int)entry.raw_offset+(int)entry.size,stop=start;
                        while(stop<end&&bytes[stop]!=0)stop++;
                        if(stop==end)throw new InvalidDataException("Unterminated CodeView path.");
                        entry.codeview_path_bytes=stop-start;entry.codeview_path_sha256=Hash(start,stop-start);
                        string path;
                        try{path=new UTF8Encoding(false,true).GetString(bytes,start,stop-start);}catch(DecoderFallbackException){path=null;}
                        if(path!=null) {
                            entry.codeview_path_has_directory=path.IndexOf('\\')>=0||path.IndexOf('/')>=0;
                            int split=Math.Max(path.LastIndexOf('\\'),path.LastIndexOf('/'));
                            string leaf=path.Substring(split+1);
                            entry.codeview_path_leaf=leaf.Length<=260?leaf:null;
                            entry.codeview_path_has_own_target_root=path.IndexOf(ownTarget,StringComparison.OrdinalIgnoreCase)>=0||path.IndexOf(ownTarget.Replace('\\','/'),StringComparison.OrdinalIgnoreCase)>=0;
                        }
                        Meta("codeview_RSDS_guid",entry.raw_offset+4,16);Meta("codeview_RSDS_age",entry.raw_offset+20,4);
                        Meta("codeview_RSDS_path",start,stop-start+1);
                        // Signature + padding/unknown bytes remain unclassified, not silently normalized.
                    }else{
                        Meta("debug_payload_type_"+entry.type.ToString(),entry.raw_offset,entry.size);
                    }
                }
                r.debug_entries.Add(entry);
            }
        }
        r.coff_stamp_time_interpretation_allowed=!r.repro_debug_marker&&r.coff_timestamp!=0&&r.coff_timestamp!=0xffffffff;
        r.coff_stamp_in_own_build_interval=r.coff_stamp_time_interpretation_allowed&&(long)r.coff_timestamp>=started-1&&(long)r.coff_timestamp<=finished+1;
        TargetPathHits(ownTarget);return r;
    }
    private static byte[] Read(string p) {
        long size=new FileInfo(p).Length;
        if(size<512||size>16777216)throw new InvalidDataException("Owned PE byte bound.");
        byte[] b=File.ReadAllBytes(p);if(b.LongLength!=size)throw new InvalidDataException("File changed while reading.");
        return b;
    }
    private static bool Layout(Snapshot a,Snapshot b) {
        if(a.bytes!=b.bytes||a.pe_offset!=b.pe_offset||a.size_of_headers!=b.size_of_headers||a.size_of_image!=b.size_of_image||a.sections.Count!=b.sections.Count)return false;
        for(int i=0;i<a.sections.Count;i++){SectionRow x=a.sections[i],y=b.sections[i];
            if(x.name!=y.name||x.va!=y.va||x.virtual_size!=y.virtual_size||x.raw_offset!=y.raw_offset||x.raw_size!=y.raw_size||x.characteristics!=y.characteristics)return false;
        }
        return true;
    }
    private static string AtCommon(List<Region> a,List<Region> b,int index) {
        foreach(Region x in a) if(index>=x.offset&&index-x.offset<x.length)
            foreach(Region y in b) if(x.kind==y.kind&&x.offset==y.offset&&x.length==y.length)return x.kind;
        return null;
    }
    private static string SectionAt(Snapshot snap,int index) {
        if(index<snap.size_of_headers)return "PE_headers";
        foreach(SectionRow s in snap.sections) if(index>=s.raw_offset&&(long)index-s.raw_offset<s.raw_size)return s.name;
        return "outside_raw_sections";
    }
    public static PairReceipt Compare(string pA,string pB,string rootA,string rootB,long startA,long finishA,long startB,long finishB) {
        byte[] a=Read(pA),b=Read(pB);
        Snapshot sa=new FaddaReproStatic(a).Parse(rootA,startA,finishA),sb=new FaddaReproStatic(b).Parse(rootB,startB,finishB);
        var pair=new PairReceipt{first=sa,second=sb,exact_bytes_equal=sa.sha256==sb.sha256&&a.Length==b.Length,exact_size_equal=a.Length==b.Length,section_layout_equal=Layout(sa,sb)};
        pair.layout_differing=!pair.section_layout_equal;
        pair.section_hashes_all_equal=pair.section_layout_equal;pair.all_executable_section_hashes_equal=pair.section_layout_equal;
        if(pair.section_layout_equal){
            for(int i=0;i<sa.sections.Count;i++) {
                if(sa.sections[i].sha256!=sb.sections[i].sha256) {
                    pair.section_hashes_all_equal=false;
                    if(sa.sections[i].executable||sb.sections[i].executable)pair.all_executable_section_hashes_equal=false;
                }
            }
            int diffs=0,meta=0,paths=0,unclassified=0;
            var groups=new Dictionary<string,DiffRow>(StringComparer.Ordinal);
            for(int i=0;i<a.Length;i++){
                if(a[i]==b[i])continue;diffs++;
                string category=AtCommon(sa.known_metadata,sb.known_metadata,i);
                if(category!=null)meta++;
                else {
                    category=AtCommon(sa.known_target_paths,sb.known_target_paths,i);
                    if(category!=null)paths++;else{category="unclassified";unclassified++;}
                }
                string section=SectionAt(sa,i),key=category+"|"+section;
                DiffRow row;
                if(!groups.TryGetValue(key,out row)){row=new DiffRow{category=category,section=section,first_offset=i};groups.Add(key,row);}
                row.differing_bytes++;row.last_offset=i;
            }
            pair.positional_diff_bytes=diffs;pair.metadata_diff_bytes=meta;pair.observed_target_path_diff_bytes=paths;pair.unclassified_diff_bytes=unclassified;
            pair.difference_exhausted_by_known_metadata=diffs>0&&paths==0&&unclassified==0;
            foreach(DiffRow row in groups.Values)pair.positional_categories.Add(row);
            if(pair.exact_bytes_equal!=(diffs==0))throw new InvalidDataException("Hash/byte equality inconsistency.");
        }
        return pair;
    }
}
'@
$pair=[FaddaReproStatic]::Compare($first.path,$second.path,$first.target_root,$second.target_root,
    $first.started_unix,$first.finished_unix,$second.started_unix,$second.finished_unix)
if ($pair.first.sha256 -cne $first.sha256 -or $pair.second.sha256 -cne $second.sha256 -or
    $pair.first.bytes -ne $first.bytes -or $pair.second.bytes -ne $second.bytes -or
    $pair.first.linker_major -ne $linkEvidence.file_major -or $pair.first.linker_minor -ne $linkEvidence.file_minor -or
    $pair.second.linker_major -ne $linkEvidence.file_major -or $pair.second.linker_minor -ne $linkEvidence.file_minor) {
    throw 'Static receipt does not match exact owned builds and signed linker family.'
}
if ((Hash $first.path) -cne $first.sha256 -or (Hash $second.path) -cne $second.sha256) { throw 'Static comparison modified an owned executable.' }
$toolchainReceipt.rustc_explicit_linker_command_verified=$true
$toolchainReceipt.selected_inputs_stable_postbuild=$true
$toolchainReceipt.pe_linker_version_matches=$true
$toolchainReceipt.pe_linker_major=$pair.first.linker_major
$toolchainReceipt.pe_linker_minor=$pair.first.linker_minor
$importEquality=((ConvertTo-Json -InputObject $peA.imports -Depth 8 -Compress) -ceq (ConvertTo-Json -InputObject $peB.imports -Depth 8 -Compress))
# A nonmatching hash is a measured result, not a harness failure or byte-reproducibility pass.
$status=if ($pair.exact_bytes_equal) {'bounded_two_build_same_host_exact_bytes_match'} else {'bounded_two_build_same_host_exact_bytes_differ'}
AssertToolInputsStable
$firstProjection=$first.artifact_projection
[void]$first.Remove('artifact_projection');[void]$second.Remove('artifact_projection')
[ordered]@{
    schema_version=1;status=$status;scope='two_fresh_owned_locked_default_x64_dynamic_builds_static_compare_only'
    product_commit=$head;gate_commit=$gateHead;run_id=$env:GITHUB_RUN_ID;run_attempt=$env:GITHUB_RUN_ATTEMPT
    baseline_source_commit='7f528b1f7a804b47fdabebfacb7e50d1cf7a4026';source_pins=$productPins
    previous_stage3_test_run='51844173176';previous_stage3_test_job='160281636966';previous_stage3_test_binary_sha256=$previousBuildSha256
    prior_bound_toolchain_run='51843108723';prior_tool_file_and_library_hashes_all_exact=$true
    rustc_verbose=$rust;cargo_version=$cargo;target=$target;lock_sha256=$lockHash;metadata_sha256=(Hash $metaPath);tree_sha256=(Hash $treePath)
    flags=@('-p','fadda','--release','--bin','fadda','--target',$target,'--frozen','-vv');default_target_cfg=$defaultCfg;explicit_crt_static=$false;new_repro_flags=$false
    source_path_shared=$true;cargo_home_shared=$true;fresh_distinct_output_dirs=$true;different_host_build_not_tested=$true
    toolchain=$toolchainReceipt;actual_registry_archives_exact=$expectedRegistry;both_artifact_projections_equal=$true;artifact_projection=$firstProjection
    first=$first;second=$second;pe_first=$peA;pe_second=$peB;actual_direct_runtime_first=$runtimeA;actual_direct_runtime_second=$runtimeB
    exact_import_rows_equal=$importEquality;static_pair=$pair
    claims_excluded=@('whole-project or cross-machine reproducibility guarantee','runtime behavior or equivalent machine instructions solely from raw section comparison','installer/signature/release comparison','runtime package compatibility','legal compliance')
} | ConvertTo-Json -Depth 12 -Compress | Write-Output
Write-Output ('STAGE3_REPRO_EVIDENCE_COMPLETE='+$status)
