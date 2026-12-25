# Internal hosted QA for one exact integrated candidate; Arabic/English installer resource compile only.
# Separate QA checkout and frozen product checkout. Build unsigned setup only with already installed trusted compiler.
# No install, launch, signing, publication, actual user drive/file scan, or artifact upload.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$target = 'x86_64-pc-windows-msvc'
$branch = 'refs/heads/dot/fadda-stage3-bilingual-production-installer-20261225'
$candidate = '6e12a321b1b7a1ff3ef298b090f14562635aa4d9'
$previousBuildSha256 = '30dd347346b1384863195ecaa525f098d934f98730670c1c1b14a9f79d43e7be'
$installerBlob = 'ecf4a2c70059ffb490699714ea37c46b5e208010'
$lockBlob = 'f3fb8c045820e8485ea12449016668944ee365ef'
if ($env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_OS -cne 'Windows' -or
    $env:QA_RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:RUNNER_ARCH -cne 'X64' -or $env:GITHUB_REF -cne $branch -or
    $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or
    $env:GITHUB_SHA -notmatch '\A[0-9a-f]{40}\z' -or
    $env:GITHUB_RUN_ID -notmatch '\A[1-9][0-9]*\z' -or
    $env:GITHUB_RUN_ATTEMPT -notmatch '\A[1-9][0-9]*\z') { throw 'Invalid hosted branch QA identity.' }
$head = (& git rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $head -cne $candidate) { throw 'Pinned product checkout mismatch.' }
$gateHead = (& git -C $PSScriptRoot rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $gateHead -cne $env:GITHUB_SHA -or $gateHead -ceq $candidate) { throw 'Separate gate checkout mismatch.' }
$actualInstaller = (& git rev-parse HEAD:windows-fadda/installer/fadda.iss | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $actualInstaller -cne $installerBlob) { throw 'Pinned installer source changed.' }
$installerTemplate = Join-Path $PWD.Path 'installer\fadda.iss'
# Twenty exact current Rust source blobs changed vs prior 7f528b1 integrated baseline.
$baseline = '7f528b1f7a804b47fdabebfacb7e50d1cf7a4026'
$productPins = @'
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
if ($productPins.Count -ne 20) { throw 'Expected twenty reviewed stage3 source pins.' }
foreach ($pin in $productPins) {
    $actualPin = (& git rev-parse ("HEAD:" + $pin.path) | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $actualPin -cne $pin.blob) { throw ('Unexpected integrated product source: ' + $pin.path) }
}
Write-Output 'STAGE3_TWENTY_PRODUCT_SOURCE_PINS_MATCH'
$actualConfig=(& git rev-parse HEAD:windows-fadda/.cargo/config.toml | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $actualConfig -cne '9b6fe723f1415d966533f894a1061481f8010fcd') { throw 'Expected exact Cargo config (GNU-only static CRT, no MSVC override).' }
# Clean product checkout below proves working tree matches the pinned template.
$actualLock = (& git rev-parse HEAD:windows-fadda/Cargo.lock | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $actualLock -cne $lockBlob) { throw 'Pinned lock blob changed.' }
$lockPath = Join-Path $PWD.Path 'Cargo.lock'
function Hash([string]$Path) { (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() }
$lockHash = Hash $lockPath
if ($lockHash -cne 'bfc0a214ce87156b8ed62822be1bb2c0140c389a9e68f39f3e4e1e083f9ca7e7') { throw 'Exact reviewed lockfile bytes changed.' }
$status = (& git status --porcelain --untracked-files=all | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $status.Length -ne 0) { throw 'Expected clean checkout.' }
$dist = Join-Path (Resolve-Path '..').Path 'artifacts\fadda\dist\public'
if (Test-Path -LiteralPath $dist) { throw 'Unexpected developer web asset directory.' }
$rust = (& rustc -vV | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or ($rust -split '\r?\n') -cnotcontains 'host: x86_64-pc-windows-msvc' -or
    ($rust -split '\r?\n') -cnotcontains 'release: 1.100.1' -or
    $rust -notmatch '(?m)^rustc 1\.100\.1 \(20ddd0171 2026-11-25\)\r?$') { throw 'Expected pinned x64 MSVC Rust.' }
$cargo = (& cargo --version | Out-String).Trim()
if ($LASTEXITCODE -ne 0) { throw 'Cargo version failed.' }
$defaultCfg = @(& rustc --print cfg --target $target)
if ($LASTEXITCODE -ne 0 -or $defaultCfg -cnotcontains 'target_arch="x86_64"' -or
    $defaultCfg -cnotcontains 'target_env="msvc"' -or
    $defaultCfg -ccontains 'target_feature="crt-static"') { throw 'Default target must use dynamic CRT.' }
Write-Output 'DEFAULT_X64_MSVC_DYNAMIC_CRT_CFG'
if (@(@($env:RUSTFLAGS,$env:CARGO_ENCODED_RUSTFLAGS,$env:CARGO_BUILD_TARGET,$env:RUSTC_WRAPPER,$env:RUSTC_WORKSPACE_WRAPPER,$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS,$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER,$env:RUSTC,$env:LINK,$env:_LINK_) |
    Where-Object { -not [string]::IsNullOrEmpty($_) }).Count) { throw 'Unexpected Rust flag/config environment.' }
$tempRoot = Get-Item -LiteralPath $env:RUNNER_TEMP
if (-not $tempRoot.PSIsContainer -or $tempRoot.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or $tempRoot.FullName -notmatch '^[A-Za-z]:\\') { throw 'Expected ordinary hosted temporary directory.' }
$fixture = Join-Path $tempRoot.FullName ('fadda-stage3-production-bilingual-' + [Guid]::NewGuid().ToString('N'))
if (Test-Path -LiteralPath $fixture) { throw 'Fixture already exists.' }
$cargoHome = Join-Path $fixture 'cargo-home'
$targetDir = Join-Path $fixture 'target'
$stage = Join-Path $fixture 'stage'
[void](New-Item -ItemType Directory -Path $fixture)
[void](New-Item -ItemType Directory -Path $cargoHome,$targetDir,$stage)
[void](New-Item -ItemType Directory -Path (Join-Path $stage 'licenses'))

# Exact public, verified is-6_7_1 source tag cfdf48923178df4b4f040e038b423aa555a61ffc.
# Public raw Git blob/size/SHA-256 were independently verified; no translation
# files are downloaded, installed or copied into the product payload.
$officialLocaleInputs = @(
    [ordered]@{ relative='Languages\Arabic.isl'; bytes=29275; sha256='d621121eba68640cc9cb3e1e63593d9b5905c15ab6d1dcfa168df603f52e0cad'; git_blob='18c2178bffed4b13b2f058d284e692588627ea61' },
    [ordered]@{ relative='Default.isl'; bytes=21993; sha256='42a5f6f7dbbddf26cc278f67db5d894235ce1d126a6856702e31bd02023a1316'; git_blob='925f95f594dac5e5cc4eaa238d6007840bc3bd61' },
    [ordered]@{ relative='license.txt'; bytes=1521; sha256='2e5346868c2a18434489824e11d65c3031620f792fefc415d05f19cd441abf5c'; git_blob='ac4dfe9e6543a360c5422b6f1fb88075e8b6073d' }
)
function Assert-OfficialLocaleInputs([string]$CompilerRoot) {
    $dir = Get-Item -LiteralPath $CompilerRoot
    $languages = Get-Item -LiteralPath (Join-Path $CompilerRoot 'Languages')
    if (-not $dir.PSIsContainer -or -not $languages.PSIsContainer -or
        $dir.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or
        $languages.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { throw 'Language provenance directory is not ordinary.' }
    foreach ($inputFile in $officialLocaleInputs) {
        $path = Join-Path $CompilerRoot $inputFile.relative
        $file = Get-Item -LiteralPath $path
        if ($file.PSIsContainer -or $file.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or
            $file.Length -ne $inputFile.bytes -or (Hash $path) -cne $inputFile.sha256) {
            throw ('Preinstalled language/license input does not match exact official tag: ' + $inputFile.relative)
        }
    }
    $arabic = [IO.File]::ReadAllText((Join-Path $CompilerRoot 'Languages\Arabic.isl'), [Text.UTF8Encoding]::new($false,$true))
    $langOptions = [regex]::Matches($arabic,'(?ms)^\[LangOptions\]\r?\n(.*?)(?=^\[[^\]\r\n]+\])')
    if ($langOptions.Count -ne 1 -or
        [regex]::Matches($langOptions[0].Groups[1].Value,'(?m)^RightToLeft=yes\r?$').Count -ne 1 -or
        [regex]::Matches($langOptions[0].Groups[1].Value,'(?m)^LanguageID=\$0401\r?$').Count -ne 1 -or
        [regex]::Matches($langOptions[0].Groups[1].Value,'(?m)^LanguageCodePage=0\r?$').Count -ne 1 -or
        [regex]::Matches($langOptions[0].Groups[1].Value,'(?m)^LanguageName=العربية\r?$').Count -ne 1) {
        throw 'Official Arabic language metadata is not exact UTF-8 RTL.'
    }
}
$localeCompilerRoot = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Inno Setup 6'
Assert-OfficialLocaleInputs $localeCompilerRoot
$localeReceipt = [ordered]@{
    source_tag='is-6_7_1'; source_tag_object='484a38a681f41ced5f8f0eb9890f7932ca6a244c'
    source_commit='cfdf48923178df4b4f040e038b423aa555a61ffc'
    source_repository='jrsoftware/issrc'; public_tag_signature_verified=$true
    preinstalled_inputs=$officialLocaleInputs; language_id='0401'; language_code_page=0; right_to_left=$true
    source_default_messages_count=281; source_custom_messages_count=12; source_numbered_placeholder_mismatch_count=0
    source_translation_maintainer='Nacer Baaziz'; source_language_file_copied_to_product=$false
    license_text_verified_exact=$true; legal_compliance_verified=$false
    candidate_languages=@('ar','default'); actual_product_recipe_declares_locales=$true; baseline_english_id_preserved=$true; language_selection='standard_os_language_detection_and_previous_language_rules_with_select_language_dialog'
    localized_destination_messages=2; operational_guard_changed=$false
    localized_template_reversal_exact=$false; source_language_id_check=$false; post_compile_inputs_unchanged=$false; compiler_warnings=$null
    compiler_read_arabic=$false; compiler_read_english=$false
}
Write-Output 'OFFICIAL_PREINSTALLED_ARABIC_ENGLISH_AND_LICENSE_EXACT'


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
Write-Output 'PRODUCTION_BILINGUAL_PRIOR_TOOLS_AND_LIBRARIES_18_OF_18_EXACT'

$env:CARGO_HOME = $cargoHome
$env:CARGO_TARGET_DIR = $targetDir
# Hydrate only the existing lockfile on this hosted runner; no new package/provider.
& cargo fetch --locked --target $target
if ($LASTEXITCODE -ne 0) { throw 'Locked dependency hydration failed.' }
$env:CARGO_NET_OFFLINE = 'true'
$metaPath = Join-Path $fixture 'metadata.json'
& cargo metadata --manifest-path crates/fadda-cli/Cargo.toml --format-version 1 --filter-platform $target --frozen |
    Set-Content -LiteralPath $metaPath -Encoding utf8NoBOM
if ($LASTEXITCODE -ne 0) { throw 'Frozen metadata failed.' }
$treePath = Join-Path $fixture 'tree.txt'
& cargo tree -p fadda --target $target --edges normal,build --no-dedupe --frozen |
    Set-Content -LiteralPath $treePath -Encoding utf8NoBOM
if ($LASTEXITCODE -ne 0) { throw 'Frozen tree failed.' }
$buildPath = Join-Path $fixture 'build.jsonl'
$verbosePath=Join-Path $fixture 'cargo-build-verbose.txt'
& cargo build -p fadda --release --bin fadda --target $target --frozen -vv --message-format=json 2> $verbosePath |
    Set-Content -LiteralPath $buildPath -Encoding utf8NoBOM
$buildExit=$LASTEXITCODE
if ($buildExit -ne 0) {
    Get-Content -LiteralPath $buildPath | Where-Object {$_.StartsWith('{')} | ForEach-Object {$_ | ConvertFrom-Json} |
        Where-Object {$_.reason -eq 'compiler-message' -and $_.message.level -eq 'error'} | ForEach-Object {$_.message.rendered} | Write-Output
    throw 'Frozen native build failed.'
}
$finalRust=@(Get-Content -LiteralPath $verbosePath | Where-Object {
    $_ -match 'Running ' -and $_ -match '(?:^|\s)--crate-name fadda(?:\s|$)' -and $_ -match '(?:^|\s)--crate-type bin(?:\s|$)'
})
if ($finalRust.Count -ne 1 -or -not $finalRust[0].Contains($rustcPath,[StringComparison]::OrdinalIgnoreCase) -or
    -not $finalRust[0].Contains(('linker='+$x64Link),[StringComparison]::OrdinalIgnoreCase) -or
    -not $finalRust[0].Contains(('--target '+$target),[StringComparison]::Ordinal)) {
    throw 'Final native Rust command did not prove exact compiler, target and explicit target linker.'
}
$finalRustPath=Join-Path $fixture 'final-compile-command.txt'
# Record only hash of verbose selected compiler row; do not print ambient env.
[IO.File]::WriteAllText($finalRustPath,$finalRust[0],[Text.UTF8Encoding]::new($false))
$toolchainReceipt.rustc_explicit_linker_command_verified=$true
$toolchainReceipt.final_rustc_command_sha256=Hash $finalRustPath
$toolchainReceipt.verbose_build_stderr_sha256=Hash $verbosePath
foreach ($row in @($vswhereEvidence,$linkEvidence,$clEvidence,$rustEvidence)+$toolLibraries) {
    if (-not (PlainNonzero $row.path) -or (Get-Item -LiteralPath $row.path).Length -ne $row.bytes -or (Hash $row.path) -cne $row.sha256) {
        throw 'Selected build tool or library changed during frozen compile.'
    }
}
$toolchainReceipt.selected_inputs_stable_postbuild=$true
Write-Output 'STAGE2_EXACT_RUSTC_TARGET_LINKER_BOUND_AND_SELECTED_INPUTS_STABLE'
if ((Hash $lockPath) -cne $lockHash) { throw 'Lock hash changed during QA.' }
$metadata = Get-Content -LiteralPath $metaPath -Raw | ConvertFrom-Json
$msgs = @(Get-Content -LiteralPath $buildPath | Where-Object { $_.StartsWith('{') } | ForEach-Object { $_ | ConvertFrom-Json })
$finish = @($msgs | Where-Object { $_.reason -ceq 'build-finished' })
if ($finish.Count -ne 1 -or -not $finish[0].success) { throw 'Missing successful build-finished record.' }
$arts = @($msgs | Where-Object { $_.reason -ceq 'compiler-artifact' })
$packages = @{}
foreach ($p in $metadata.packages) { $packages[[string]$p.id] = $p }
$built = @{}
foreach ($a in $arts) {
    $id = [string]$a.package_id
    if (-not $packages.ContainsKey($id)) { throw 'Unknown artifact package identity.' }
    if ($null -ne $packages[$id].source) {
        if (-not $built.ContainsKey($id)) { $built[$id] = @() }
        $built[$id] += $a
    }
}
$expected = @'
[
  {
    "name": "proc-macro2",
    "version": "1.0.107",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "985e7ec9bb745e6ce6535b544d84d6cd6f7ad8bd711c398938ae983b91a766d9",
    "role": "host-transitive",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "LICENSE-MIT",
      "LICENSE-APACHE"
    ]
  },
  {
    "name": "quote",
    "version": "1.0.47",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "1fbf4db142a473a8d80c26bbf18454ed458bf8d26c8219c331daecfdbd079001",
    "role": "host-transitive",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "LICENSE-MIT",
      "LICENSE-APACHE"
    ]
  },
  {
    "name": "syn",
    "version": "2.0.119",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "872831b642d1a07999a962a351ed35b955ea2cfc8f3862091e2a240a84f17297",
    "role": "host-transitive",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "LICENSE-MIT",
      "LICENSE-APACHE"
    ]
  },
  {
    "name": "unicode-ident",
    "version": "1.0.27",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "a2c754d6c33795a1c324727428e5a7dedb5b06195f9890bdbcba760d3e246563",
    "role": "host-transitive",
    "license": "(MIT OR Apache-2.0) AND Unicode-3.0",
    "license_names": [
      "LICENSE-MIT",
      "LICENSE-APACHE",
      "LICENSE-UNICODE"
    ]
  },
  {
    "name": "windows",
    "version": "0.58.0",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "dd04d41d93c4992d421894c18c8b43496aa748dd4c081bac0dc93eb0489272b6",
    "role": "target-link-input",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "license-mit",
      "license-apache-2.0"
    ]
  },
  {
    "name": "windows-core",
    "version": "0.58.0",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "6ba6d44ec8c2591c134257ce647b7ea6b20335bf6379a27dac5f1641fcf59f99",
    "role": "target-link-input",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "license-mit",
      "license-apache-2.0"
    ]
  },
  {
    "name": "windows-implement",
    "version": "0.58.0",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "2bbd5b46c938e506ecbce286b6628a02171d56153ba733b6c741fc627ec9579b",
    "role": "host-proc-macro",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "license-mit",
      "license-apache-2.0"
    ]
  },
  {
    "name": "windows-interface",
    "version": "0.58.0",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "053c4c462dc91d3b1504c6fe5a726dd15e216ba718e84a0e46a88fbe5ded3515",
    "role": "host-proc-macro",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "license-mit",
      "license-apache-2.0"
    ]
  },
  {
    "name": "windows-result",
    "version": "0.2.0",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "1d1043d8214f791817bab27572aaa8af63732e11bf84aa21a45a78d6c317ae0e",
    "role": "target-link-input",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "license-mit",
      "license-apache-2.0"
    ]
  },
  {
    "name": "windows-strings",
    "version": "0.1.0",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "4cd9b125c486025df0eabcb585e62173c6c9eddcec5d117d3b6e8c30e2ee4d10",
    "role": "target-link-input",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "license-mit",
      "license-apache-2.0"
    ]
  },
  {
    "name": "windows-targets",
    "version": "0.52.6",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "9b724f72796e036ab90c1021d4780d4d3d648aca59e491e6b98e725b84e99973",
    "role": "target-link-input",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "license-mit",
      "license-apache-2.0"
    ]
  },
  {
    "name": "windows_x86_64_msvc",
    "version": "0.52.6",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "589f6da84c646204747d1270a2a5661ea66ed1cced2631d546fdfb155959f9ec",
    "role": "target-link-input",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "license-mit",
      "license-apache-2.0"
    ]
  }
]
'@ | ConvertFrom-Json
if ($expected.Count -ne 12 -or $built.Count -ne 12) { throw "Expected 12 actual registry identities; observed $($built.Count)." }
$targetPrefix = (Join-Path $targetDir "$target\release") + '\'
$hostPrefix = (Join-Path $targetDir 'release') + '\'
$cache = Join-Path $cargoHome 'registry\cache'
Add-Type -AssemblyName System.Formats.Tar
function Read-Licenses([string]$Archive,[string]$ArchiveRoot,[string[]]$Names,[string]$Dest) {
    $found = @{}
    $prefix = $ArchiveRoot + '/'
    $file = [IO.File]::OpenRead($Archive)
    try {
        $gzip = [IO.Compression.GZipStream]::new($file,[IO.Compression.CompressionMode]::Decompress)
        try {
            $tar = [System.Formats.Tar.TarReader]::new($gzip,$true)
            try {
                while ($null -ne ($entry = $tar.GetNextEntry($false))) {
                    $name = [string]$entry.Name
                    if (-not $name.StartsWith($prefix,[StringComparison]::Ordinal)) { continue }
                    $rel = $name.Substring($prefix.Length)
                    if ($rel.Contains('/') -or $rel.Contains('\')) { continue }
                    if ($rel -cnotin $Names) {
                        if ($rel -match '\A(?:LICENSE|LICENCE|NOTICE|COPYRIGHT)(?:[-_.].*)?\z') {
                            throw 'Unexpected root notice requires review.'
                        }
                        continue
                    }
                    if ($found.ContainsKey($rel) -or $entry.EntryType.ToString() -notin @('RegularFile','V7RegularFile') -or
                        $null -eq $entry.DataStream -or $entry.Length -le 0 -or $entry.Length -gt 131072) {
                        throw 'Invalid/duplicate expected license entry.'
                    }
                    $destFile = Join-Path $Dest $rel
                    $out = [IO.File]::Open($destFile,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write)
                    try { $entry.DataStream.CopyTo($out) } finally { $out.Dispose() }
                    if ((Get-Item -LiteralPath $destFile).Length -ne $entry.Length) { throw 'License entry length mismatch.' }
                    $found[$rel] = [ordered]@{ name=$rel; bytes=$entry.Length; sha256=(Hash $destFile) }
                }
            } finally { $tar.Dispose() }
        } finally { $gzip.Dispose() }
    } finally { $file.Dispose() }
    if ($found.Count -ne $Names.Count -or @($Names | Where-Object { -not $found.ContainsKey($_) }).Count) {
        throw 'Required locked license text missing.'
    }
    foreach ($name in $Names) { $found[$name] }
}
$rows = [Collections.Generic.List[object]]::new()
$entries = [Collections.Generic.List[object]]::new()
$notices = [Collections.Generic.List[string]]::new()
$notices.Add('Fadda native package — internal QA source and notice provenance, not a legal-compliance certification.')
$notices.Add('Host build inputs and target-link inputs are separate; listing is not a claim about literal redistributed machine code.')
$names = [Collections.Generic.List[string]]::new()
$expectedByName = [Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
foreach ($row in $expected) { $names.Add([string]$row.name); $expectedByName.Add([string]$row.name,$row) }
$names.Sort([StringComparer]::Ordinal)
foreach ($name in $names) {
    $r = $expectedByName[$name]
    $ids = @($built.Keys | Where-Object {
        $p = $packages[$_]
        $p.name -ceq $r.name -and $p.version -ceq $r.version -and $p.source -ceq $r.source
    })
    if ($ids.Count -ne 1) { throw "Registry identity mismatch: $($r.name)." }
    $id = [string]$ids[0]
    $pkg = $packages[$id]
    if ($pkg.license -cne $r.license -or $null -ne $pkg.license_file) { throw "License metadata mismatch: $($r.name)." }
    $libs = @($built[$id] | Where-Object { $_.target.kind -contains 'lib' -or $_.target.kind -contains 'proc-macro' })
    if ($libs.Count -eq 0) { throw "Missing compiled library artifact: $($r.name)." }
    $prefix = if ($r.role -ceq 'target-link-input') { $targetPrefix } else { $hostPrefix }
    $files = @($libs | ForEach-Object { $_.filenames })
    if ($files.Count -eq 0 -or @($files | Where-Object { -not ([string]$_).StartsWith($prefix,[StringComparison]::OrdinalIgnoreCase) }).Count) {
        throw "Unexpected host/target artifact location: $($r.name)."
    }
    if ($r.role -ceq 'host-proc-macro' -and @($libs | Where-Object { $_.target.kind -contains 'proc-macro' }).Count -eq 0) {
        throw "No observed proc-macro for $($r.name)."
    }
    $rootName = "{0}-{1}" -f $r.name,$r.version
    $archives = @(Get-ChildItem -LiteralPath $cache -Directory | ForEach-Object { Join-Path $_.FullName ($rootName+'.crate') } |
        Where-Object { Test-Path -LiteralPath $_ -PathType Leaf })
    if ($archives.Count -ne 1 -or (Hash $archives[0]) -cne $r.checksum) { throw "Locked archive checksum mismatch: $($r.name)." }
    $relDir = 'licenses/' + $rootName
    $dest = Join-Path $stage ($relDir.Replace('/','\'))
    [void](New-Item -ItemType Directory -Path $dest)
    $texts = @(Read-Licenses $archives[0] $rootName $r.license_names $dest)
    $sourceDir = Split-Path -Parent $pkg.manifest_path
    foreach ($t in $texts) {
        $cached = Join-Path $sourceDir $t.name
        if (-not (Test-Path -LiteralPath $cached -PathType Leaf) -or (Hash $cached) -cne $t.sha256) {
            throw "Unpacked license differs from checked archive: $($r.name)."
        }
        $entries.Add([ordered]@{ path=($relDir+'/'+$t.name); bytes=$t.bytes; sha256=$t.sha256 })
    }
    $notices.Add('')
    $notices.Add("$rootName — $($r.role) — $($r.license)")
    foreach ($t in $texts) { $notices.Add($relDir+'/'+$t.name) }
    $rows.Add([ordered]@{
        package_id=$id; name=$r.name; version=$r.version; role=$r.role; source=$r.source
        archive_sha256=$r.checksum; license_expression=$r.license
        observed_features=@($libs | ForEach-Object { $_.features } | Sort-Object -Unique)
        notice_files=$texts
    })
}
$assets = @(Get-ChildItem -LiteralPath $targetDir -File -Recurse -Filter 'embedded_assets.rs')
if ($assets.Count -ne 1) { throw 'Missing or ambiguous generated web asset source.' }
$assetText = Get-Content -LiteralPath $assets[0].FullName -Raw
if ($assetText -match 'include_bytes!' -or $assetText -notmatch 'let _ = path;' -or $assetText -notmatch 'None') {
    throw 'Unexpected native embedded web assets require independent inventory.'
}
$native = @($arts | Where-Object { $_.target.name -ceq 'fadda' -and $_.target.kind -contains 'bin' -and $null -ne $_.executable })
if ($native.Count -ne 1) { throw 'Expected exact native executable artifact.' }
$exe = [string]$native[0].executable
if ($exe -ine (Join-Path $targetPrefix 'fadda.exe') -or -not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'Unexpected native executable.' }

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
$nativeHashBeforePe = Hash $exe
if ((Get-Item -LiteralPath $exe).Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or
    (Get-AuthenticodeSignature -LiteralPath $exe).Status -ne 'NotSigned') { throw 'Expected owned ordinary unsigned native build.' }
$nativePe = [FaddaX64StaticPe]::Inspect($exe)
# Bounded static PE optional-header corroboration of actual linker family.
$peBytes=[IO.File]::ReadAllBytes($exe)
if ($peBytes.Length -lt 64) { throw 'Short PE after bounded parser.' }
$peOffset=[BitConverter]::ToUInt32($peBytes,0x3c)
if ($peOffset -gt ($peBytes.Length-28)) { throw 'Invalid PE optional header offset.' }
$toolchainReceipt.pe_linker_major=[int]$peBytes[$peOffset+26]
$toolchainReceipt.pe_linker_minor=[int]$peBytes[$peOffset+27]
$toolchainReceipt.pe_linker_version_matches=($toolchainReceipt.pe_linker_major -eq $linkEvidence.file_major -and $toolchainReceipt.pe_linker_minor -eq $linkEvidence.file_minor)
if (-not $toolchainReceipt.pe_linker_version_matches) { throw 'Linked PE header family does not corroborate selected signed linker.' }
Write-Output ('STAGE2_BOUND_NATIVE_TOOLCHAIN='+($toolchainReceipt | ConvertTo-Json -Depth 8 -Compress))
$nativeRuntime = @($nativePe.imports | Where-Object { $_.kind -ceq 'regular' -and $_.dll -match '(?i)^(?:vcruntime[^\\]*|api-ms-win-crt-[^\\]*|ucrtbase)\.dll$' } | ForEach-Object { $_.dll.ToLowerInvariant() } | Sort-Object -Unique)
if ($nativeRuntime -cnotcontains 'vcruntime140.dll' -or @($nativeRuntime | Where-Object { $_ -match '^api-ms-win-crt-' }).Count -eq 0 -or
    (Hash $exe) -cne $nativeHashBeforePe) { throw 'Expected actual VCRUNTIME/UCRT dynamic imports and stable native hash.' }
Write-Output ('ACTUAL_NATIVE_DYNAMIC_CRT_IMPORTS=' + ($nativeRuntime -join ','))

Copy-Item -LiteralPath $exe -Destination (Join-Path $stage 'fadda.exe')
$entries.Add([ordered]@{ path='fadda.exe'; bytes=(Get-Item -LiteralPath $exe).Length; sha256=(Hash $exe) })
$notice = Join-Path $stage 'THIRD_PARTY_NOTICES.txt'
$notices | Set-Content -LiteralPath $notice -Encoding utf8NoBOM
$entries.Add([ordered]@{ path='THIRD_PARTY_NOTICES.txt'; bytes=(Get-Item -LiteralPath $notice).Length; sha256=(Hash $notice) })
function Test-Stage([string]$Root,[object[]]$Expected) {
    if (@(Get-ChildItem -LiteralPath $Root -File -Recurse).Count -ne $Expected.Count) { return $false }
    $known = @{}
    foreach ($e in $Expected) {
        if ($known.ContainsKey($e.path)) { return $false }
        $known[$e.path] = $true
        $file = Join-Path $Root (([string]$e.path).Replace('/','\'))
        if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or (Get-Item -LiteralPath $file).Length -ne $e.bytes -or
            (Hash $file) -cne $e.sha256) { return $false }
    }
    return $true
}
function Sort-StageManifest([object[]]$Items) {
    $paths = [Collections.Generic.List[string]]::new()
    $byPath = [Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
    foreach ($item in $Items) {
        $path = [string]$item.path
        $byPath.Add($path,$item)
        $paths.Add($path)
    }
    $paths.Sort([StringComparer]::Ordinal)
    foreach ($path in $paths) { $byPath[$path] }
}
$manifest = @(Sort-StageManifest ($entries.ToArray()))
# Bind the complete observed dependency roles/features and original licenses to the accepted V2 receipt.
$priorRegistryRows = @'
[
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#proc-macro2@1.0.107",
    "name": "proc-macro2",
    "version": "1.0.107",
    "role": "host-transitive",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "archive_sha256": "985e7ec9bb745e6ce6535b544d84d6cd6f7ad8bd711c398938ae983b91a766d9",
    "license_expression": "MIT OR Apache-2.0",
    "observed_features": [
      "default",
      "proc-macro"
    ],
    "notice_files": [
      {
        "name": "LICENSE-MIT",
        "bytes": 1023,
        "sha256": "23f18e03dc49df91622fe2a76176497404e46ced8a715d9d2b67a7446571cca3"
      },
      {
        "name": "LICENSE-APACHE",
        "bytes": 9723,
        "sha256": "62c7a1e35f56406896d7aa7ca52d0cc0d272ac022b5d2796e7d6905db8a3636a"
      }
    ]
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#quote@1.0.47",
    "name": "quote",
    "version": "1.0.47",
    "role": "host-transitive",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "archive_sha256": "1fbf4db142a473a8d80c26bbf18454ed458bf8d26c8219c331daecfdbd079001",
    "license_expression": "MIT OR Apache-2.0",
    "observed_features": [
      "default",
      "proc-macro"
    ],
    "notice_files": [
      {
        "name": "LICENSE-MIT",
        "bytes": 1023,
        "sha256": "23f18e03dc49df91622fe2a76176497404e46ced8a715d9d2b67a7446571cca3"
      },
      {
        "name": "LICENSE-APACHE",
        "bytes": 9723,
        "sha256": "62c7a1e35f56406896d7aa7ca52d0cc0d272ac022b5d2796e7d6905db8a3636a"
      }
    ]
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#syn@2.0.119",
    "name": "syn",
    "version": "2.0.119",
    "role": "host-transitive",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "archive_sha256": "872831b642d1a07999a962a351ed35b955ea2cfc8f3862091e2a240a84f17297",
    "license_expression": "MIT OR Apache-2.0",
    "observed_features": [
      "clone-impls",
      "derive",
      "full",
      "parsing",
      "printing",
      "proc-macro"
    ],
    "notice_files": [
      {
        "name": "LICENSE-MIT",
        "bytes": 1023,
        "sha256": "23f18e03dc49df91622fe2a76176497404e46ced8a715d9d2b67a7446571cca3"
      },
      {
        "name": "LICENSE-APACHE",
        "bytes": 9723,
        "sha256": "62c7a1e35f56406896d7aa7ca52d0cc0d272ac022b5d2796e7d6905db8a3636a"
      }
    ]
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#unicode-ident@1.0.27",
    "name": "unicode-ident",
    "version": "1.0.27",
    "role": "host-transitive",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "archive_sha256": "a2c754d6c33795a1c324727428e5a7dedb5b06195f9890bdbcba760d3e246563",
    "license_expression": "(MIT OR Apache-2.0) AND Unicode-3.0",
    "observed_features": [],
    "notice_files": [
      {
        "name": "LICENSE-MIT",
        "bytes": 1023,
        "sha256": "23f18e03dc49df91622fe2a76176497404e46ced8a715d9d2b67a7446571cca3"
      },
      {
        "name": "LICENSE-APACHE",
        "bytes": 9723,
        "sha256": "62c7a1e35f56406896d7aa7ca52d0cc0d272ac022b5d2796e7d6905db8a3636a"
      },
      {
        "name": "LICENSE-UNICODE",
        "bytes": 1995,
        "sha256": "f7db81051789b729fea528a63ec4c938fdcb93d9d61d97dc8cc2e9df6d47f2a1"
      }
    ]
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#windows@0.58.0",
    "name": "windows",
    "version": "0.58.0",
    "role": "target-link-input",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "archive_sha256": "dd04d41d93c4992d421894c18c8b43496aa748dd4c081bac0dc93eb0489272b6",
    "license_expression": "MIT OR Apache-2.0",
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
    ],
    "notice_files": [
      {
        "name": "license-mit",
        "bytes": 1141,
        "sha256": "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
      },
      {
        "name": "license-apache-2.0",
        "bytes": 11351,
        "sha256": "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
      }
    ]
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#windows-core@0.58.0",
    "name": "windows-core",
    "version": "0.58.0",
    "role": "target-link-input",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "archive_sha256": "6ba6d44ec8c2591c134257ce647b7ea6b20335bf6379a27dac5f1641fcf59f99",
    "license_expression": "MIT OR Apache-2.0",
    "observed_features": [
      "default",
      "std"
    ],
    "notice_files": [
      {
        "name": "license-mit",
        "bytes": 1141,
        "sha256": "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
      },
      {
        "name": "license-apache-2.0",
        "bytes": 11351,
        "sha256": "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
      }
    ]
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#windows-implement@0.58.0",
    "name": "windows-implement",
    "version": "0.58.0",
    "role": "host-proc-macro",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "archive_sha256": "2bbd5b46c938e506ecbce286b6628a02171d56153ba733b6c741fc627ec9579b",
    "license_expression": "MIT OR Apache-2.0",
    "observed_features": [],
    "notice_files": [
      {
        "name": "license-mit",
        "bytes": 1141,
        "sha256": "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
      },
      {
        "name": "license-apache-2.0",
        "bytes": 11351,
        "sha256": "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
      }
    ]
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#windows-interface@0.58.0",
    "name": "windows-interface",
    "version": "0.58.0",
    "role": "host-proc-macro",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "archive_sha256": "053c4c462dc91d3b1504c6fe5a726dd15e216ba718e84a0e46a88fbe5ded3515",
    "license_expression": "MIT OR Apache-2.0",
    "observed_features": [],
    "notice_files": [
      {
        "name": "license-mit",
        "bytes": 1141,
        "sha256": "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
      },
      {
        "name": "license-apache-2.0",
        "bytes": 11351,
        "sha256": "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
      }
    ]
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#windows-result@0.2.0",
    "name": "windows-result",
    "version": "0.2.0",
    "role": "target-link-input",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "archive_sha256": "1d1043d8214f791817bab27572aaa8af63732e11bf84aa21a45a78d6c317ae0e",
    "license_expression": "MIT OR Apache-2.0",
    "observed_features": [
      "default",
      "std"
    ],
    "notice_files": [
      {
        "name": "license-mit",
        "bytes": 1141,
        "sha256": "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
      },
      {
        "name": "license-apache-2.0",
        "bytes": 11351,
        "sha256": "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
      }
    ]
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#windows-strings@0.1.0",
    "name": "windows-strings",
    "version": "0.1.0",
    "role": "target-link-input",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "archive_sha256": "4cd9b125c486025df0eabcb585e62173c6c9eddcec5d117d3b6e8c30e2ee4d10",
    "license_expression": "MIT OR Apache-2.0",
    "observed_features": [
      "default",
      "std"
    ],
    "notice_files": [
      {
        "name": "license-mit",
        "bytes": 1141,
        "sha256": "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
      },
      {
        "name": "license-apache-2.0",
        "bytes": 11351,
        "sha256": "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
      }
    ]
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#windows-targets@0.52.6",
    "name": "windows-targets",
    "version": "0.52.6",
    "role": "target-link-input",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "archive_sha256": "9b724f72796e036ab90c1021d4780d4d3d648aca59e491e6b98e725b84e99973",
    "license_expression": "MIT OR Apache-2.0",
    "observed_features": [],
    "notice_files": [
      {
        "name": "license-mit",
        "bytes": 1141,
        "sha256": "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
      },
      {
        "name": "license-apache-2.0",
        "bytes": 11351,
        "sha256": "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
      }
    ]
  },
  {
    "package_id": "registry+https://github.com/rust-lang/crates.io-index#windows_x86_64_msvc@0.52.6",
    "name": "windows_x86_64_msvc",
    "version": "0.52.6",
    "role": "target-link-input",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "archive_sha256": "589f6da84c646204747d1270a2a5661ea66ed1cced2631d546fdfb155959f9ec",
    "license_expression": "MIT OR Apache-2.0",
    "observed_features": [],
    "notice_files": [
      {
        "name": "license-mit",
        "bytes": 1141,
        "sha256": "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
      },
      {
        "name": "license-apache-2.0",
        "bytes": 11351,
        "sha256": "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
      }
    ]
  }
]
'@ | ConvertFrom-Json
if ($priorRegistryRows.Count -ne 12 -or $rows.Count -ne 12) { throw 'Unexpected registry ledger count.' }
foreach ($expectedRow in $priorRegistryRows) {
    $matchingRows = @($rows.ToArray() | Where-Object { $_.package_id -ceq $expectedRow.package_id })
    if ($matchingRows.Count -ne 1) { throw 'Unexpected registry package identity in updated source.' }
    $actualRow = $matchingRows[0]
    foreach ($field in @('name','version','role','source','archive_sha256','license_expression')) {
        if ($actualRow[$field] -cne $expectedRow.$field) { throw ('Registry role/provenance differs: ' + $expectedRow.name + ':' + $field) }
    }
    if ((@($actualRow.observed_features) -join '|') -cne (@($expectedRow.observed_features) -join '|') -or
        $actualRow.notice_files.Count -ne $expectedRow.notice_files.Count) { throw 'Registry features or license file count differs.' }
    foreach ($licenseFile in $expectedRow.notice_files) {
        $actualFiles = @($actualRow.notice_files | Where-Object { $_.name -ceq $licenseFile.name })
        if ($actualFiles.Count -ne 1 -or $actualFiles[0].bytes -ne $licenseFile.bytes -or $actualFiles[0].sha256 -cne $licenseFile.sha256) {
            throw ('Original registry license mismatch: ' + $expectedRow.name + '/' + $licenseFile.name)
        }
    }
}
$priorNoticeManifest = @'
[
  {
    "path": "THIRD_PARTY_NOTICES.txt",
    "bytes": 2172,
    "sha256": "19cd9cb371e6f8caae2bfb7648f2412e027b5ee9eaa3734edef338898512b409"
  },
  {
    "path": "licenses/proc-macro2-1.0.107/LICENSE-APACHE",
    "bytes": 9723,
    "sha256": "62c7a1e35f56406896d7aa7ca52d0cc0d272ac022b5d2796e7d6905db8a3636a"
  },
  {
    "path": "licenses/proc-macro2-1.0.107/LICENSE-MIT",
    "bytes": 1023,
    "sha256": "23f18e03dc49df91622fe2a76176497404e46ced8a715d9d2b67a7446571cca3"
  },
  {
    "path": "licenses/quote-1.0.47/LICENSE-APACHE",
    "bytes": 9723,
    "sha256": "62c7a1e35f56406896d7aa7ca52d0cc0d272ac022b5d2796e7d6905db8a3636a"
  },
  {
    "path": "licenses/quote-1.0.47/LICENSE-MIT",
    "bytes": 1023,
    "sha256": "23f18e03dc49df91622fe2a76176497404e46ced8a715d9d2b67a7446571cca3"
  },
  {
    "path": "licenses/syn-2.0.119/LICENSE-APACHE",
    "bytes": 9723,
    "sha256": "62c7a1e35f56406896d7aa7ca52d0cc0d272ac022b5d2796e7d6905db8a3636a"
  },
  {
    "path": "licenses/syn-2.0.119/LICENSE-MIT",
    "bytes": 1023,
    "sha256": "23f18e03dc49df91622fe2a76176497404e46ced8a715d9d2b67a7446571cca3"
  },
  {
    "path": "licenses/unicode-ident-1.0.27/LICENSE-APACHE",
    "bytes": 9723,
    "sha256": "62c7a1e35f56406896d7aa7ca52d0cc0d272ac022b5d2796e7d6905db8a3636a"
  },
  {
    "path": "licenses/unicode-ident-1.0.27/LICENSE-MIT",
    "bytes": 1023,
    "sha256": "23f18e03dc49df91622fe2a76176497404e46ced8a715d9d2b67a7446571cca3"
  },
  {
    "path": "licenses/unicode-ident-1.0.27/LICENSE-UNICODE",
    "bytes": 1995,
    "sha256": "f7db81051789b729fea528a63ec4c938fdcb93d9d61d97dc8cc2e9df6d47f2a1"
  },
  {
    "path": "licenses/windows-0.58.0/license-apache-2.0",
    "bytes": 11351,
    "sha256": "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
  },
  {
    "path": "licenses/windows-0.58.0/license-mit",
    "bytes": 1141,
    "sha256": "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
  },
  {
    "path": "licenses/windows-core-0.58.0/license-apache-2.0",
    "bytes": 11351,
    "sha256": "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
  },
  {
    "path": "licenses/windows-core-0.58.0/license-mit",
    "bytes": 1141,
    "sha256": "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
  },
  {
    "path": "licenses/windows-implement-0.58.0/license-apache-2.0",
    "bytes": 11351,
    "sha256": "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
  },
  {
    "path": "licenses/windows-implement-0.58.0/license-mit",
    "bytes": 1141,
    "sha256": "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
  },
  {
    "path": "licenses/windows-interface-0.58.0/license-apache-2.0",
    "bytes": 11351,
    "sha256": "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
  },
  {
    "path": "licenses/windows-interface-0.58.0/license-mit",
    "bytes": 1141,
    "sha256": "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
  },
  {
    "path": "licenses/windows-result-0.2.0/license-apache-2.0",
    "bytes": 11351,
    "sha256": "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
  },
  {
    "path": "licenses/windows-result-0.2.0/license-mit",
    "bytes": 1141,
    "sha256": "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
  },
  {
    "path": "licenses/windows-strings-0.1.0/license-apache-2.0",
    "bytes": 11351,
    "sha256": "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
  },
  {
    "path": "licenses/windows-strings-0.1.0/license-mit",
    "bytes": 1141,
    "sha256": "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
  },
  {
    "path": "licenses/windows-targets-0.52.6/license-apache-2.0",
    "bytes": 11351,
    "sha256": "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
  },
  {
    "path": "licenses/windows-targets-0.52.6/license-mit",
    "bytes": 1141,
    "sha256": "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
  },
  {
    "path": "licenses/windows_x86_64_msvc-0.52.6/license-apache-2.0",
    "bytes": 11351,
    "sha256": "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
  },
  {
    "path": "licenses/windows_x86_64_msvc-0.52.6/license-mit",
    "bytes": 1141,
    "sha256": "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
  }
]
'@ | ConvertFrom-Json
if ($priorNoticeManifest.Count -ne 26 -or $manifest.Count -ne 27) { throw 'Unexpected exact payload manifest count.' }
foreach ($prior in $priorNoticeManifest) {
    $current = @($manifest | Where-Object { $_.path -ceq $prior.path })
    if ($current.Count -ne 1 -or $current[0].bytes -ne $prior.bytes -or $current[0].sha256 -cne $prior.sha256) {
        throw ('Prior exact installer notice payload does not match: ' + $prior.path)
    }
}
Write-Output 'EXACT_12_REGISTRY_ROLES_FEATURES_25_LICENSES_AND_NOTICE_INDEX_MATCH_V2'
if (-not (Test-Stage $stage $manifest)) { throw 'Local staged byte inventory mismatch.' }
$reversed = $entries.ToArray()
[Array]::Reverse($reversed)
$reordered = @(Sort-StageManifest $reversed)
$manifestText = ConvertTo-Json -InputObject $manifest -Depth 4 -Compress
if ($manifestText -cne (ConvertTo-Json -InputObject $reordered -Depth 4 -Compress)) {
    throw 'Canonical manifest changes when its input order is reversed.'
}
$manifestPath = Join-Path $fixture 'stage_manifest.json'
Set-Content -LiteralPath $manifestPath -Value $manifestText -Encoding utf8NoBOM -NoNewline
Write-Output 'NOTICE_MANIFEST_ORDINAL_ORDER_STABILITY_PASS'
$unicode = 'licenses/unicode-ident-1.0.27/LICENSE-UNICODE'
if (@($manifest | Where-Object { $_.path -ceq $unicode }).Count -ne 1) { throw 'Missing conjunctive Unicode notice.' }
$missing = @($manifest | Where-Object { $_.path -cne $unicode })
if (Test-Stage $stage $missing) { throw 'Missing notice manifest negative control did not fail.' }
$wrong = @($manifest | ForEach-Object {
    if ($_.path -ceq $unicode) { [ordered]@{ path=$_.path; bytes=$_.bytes; sha256=('0'*64) } } else { $_ }
})
if (Test-Stage $stage $wrong) { throw 'Changed license hash negative control did not fail.' }
Write-Output 'NOTICE_STAGE_MANIFEST_POSITIVE_AND_NEGATIVE_CONTROLS_PASS'

# Separate exact byte-identical installer inputs and explicit per-file source declarations.
$installerInput = Join-Path $fixture 'installer-input'
[void](New-Item -ItemType Directory -Path $installerInput)
foreach ($item in $manifest) {
    $relative = ([string]$item.path).Replace('/','\')
    if ($relative -notmatch '\A(?:fadda\.exe|THIRD_PARTY_NOTICES\.txt|licenses\\[A-Za-z0-9_.-]+\\[A-Za-z0-9_.-]+)\z') { throw 'Unexpected installer manifest path.' }
    $src = Join-Path $stage $relative
    $dest = Join-Path $installerInput $relative
    $parent = Split-Path -Parent $dest
    if (-not (Test-Path -LiteralPath $parent)) { [void](New-Item -ItemType Directory -Path $parent -Force) }
    Copy-Item -LiteralPath $src -Destination $dest
}
if (-not (Test-Stage $installerInput $manifest)) { throw 'Installer staging inventory differs from portable inventory.' }
foreach ($root in @($stage,$installerInput)) {
    if (@(Get-ChildItem -LiteralPath $root -Recurse -Force | Where-Object { $_.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) }).Count) {
        throw 'Unexpected staged reparse point.'
    }
}
$installerManifestPath = Join-Path $fixture 'installer_input_manifest.json'
Set-Content -LiteralPath $installerManifestPath -Value $manifestText -Encoding utf8NoBOM -NoNewline
if ((Hash $installerManifestPath) -cne (Hash $manifestPath)) { throw 'Portable/installer manifest mismatch.' }
$extraFiles = [Collections.Generic.List[string]]::new()
foreach ($item in $manifest) {
    if ($item.path -ceq 'fadda.exe') { continue }
    $relative = ([string]$item.path).Replace('/','\')
    $dest = '{app}'
    $relativeParent = Split-Path -Parent $relative
    if ($relativeParent) { $dest += '\' + $relativeParent }
    $extraFiles.Add(('Source: "installer-input\{0}"; DestDir: "{1}"; Flags: ignoreversion' -f $relative,$dest))
}
# Actual product installer already contains the exact verified locale declarations.
# Normalize checkout line endings to canonical Git blob bytes, preserve UTF-8 BOM.
$installerBytes=[IO.File]::ReadAllBytes($installerTemplate)
if ($installerBytes.Length -lt 3 -or $installerBytes[0] -ne 239 -or $installerBytes[1] -ne 187 -or $installerBytes[2] -ne 191) { throw 'Expected original UTF-8 BOM.' }
$issText=([IO.File]::ReadAllText($installerTemplate,[Text.UTF8Encoding]::new($false,$true))).Replace([string][char]13+[string][char]10,[string][char]10)
$localeMessages=@'
[Languages]
Name: "ar"; MessagesFile: "compiler:Languages\Arabic.isl"
Name: "default"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
ar.FaddaInvalidDestination=اختر قرصًا محليًا قابلًا للكتابة غير القرص (C:) لتثبيت فضّي.
default.FaddaInvalidDestination=Choose a writable local drive other than C: for Fadda.
ar.FaddaUnavailableDestination=القرص المحدد غير متاح. اختر قرصًا محليًا موجودًا غير القرص (C:).
default.FaddaUnavailableDestination=That drive is not available. Choose an existing local drive other than C:.
'@
$localeInsert=$localeMessages.Replace([string][char]13+[string][char]10,[string][char]10)+[string][char]10+[string][char]10
$invalidOriginal="Result := 'Choose a writable local drive other than C: for Fadda.'"
$unavailableOriginal="Result := 'That drive is not available. Choose an existing local drive other than C:.'"
$invalidLocalized="Result := CustomMessage('FaddaInvalidDestination')"
$unavailableLocalized="Result := CustomMessage('FaddaUnavailableDestination')"
if ([regex]::Matches($issText,[regex]::Escape($localeInsert)).Count -ne 1 -or
    [regex]::Matches($issText,[regex]::Escape($invalidLocalized)).Count -ne 1 -or
    [regex]::Matches($issText,[regex]::Escape($unavailableLocalized)).Count -ne 1 -or
    [regex]::Matches($issText,[regex]::Escape($invalidOriginal)).Count -ne 0 -or
    [regex]::Matches($issText,[regex]::Escape($unavailableOriginal)).Count -ne 0 -or
    [regex]::Matches($issText,'(?m)^\[Languages\]\r?$').Count -ne 1 -or
    [regex]::Matches($issText,'(?m)^\[CustomMessages\]\r?$').Count -ne 1) { throw 'Actual localized product source structure differs.' }
$canonicalProduct=Join-Path $fixture 'product-canonical.iss'
[IO.File]::WriteAllText($canonicalProduct,$issText,[Text.UTF8Encoding]::new($true))
$canonicalProductBlob=(& git hash-object --no-filters $canonicalProduct | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $canonicalProductBlob -cne $installerBlob) { throw 'Canonical product installer bytes differ from exact localized blob.' }
$inverseText=$issText.Replace($localeInsert,'').Replace($invalidLocalized,$invalidOriginal).Replace($unavailableLocalized,$unavailableOriginal)
$inversePath=Join-Path $fixture 'original-product-inverse.iss'
[IO.File]::WriteAllText($inversePath,$inverseText,[Text.UTF8Encoding]::new($true))
$originalBlob=(& git hash-object --no-filters $inversePath | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $originalBlob -cne '3da9a357a5b00485731eb3498f574a81ad4988dc') { throw 'Exact original installer source inverse not recovered; do not compile.' }
$localeReceipt.localized_template_reversal_exact=$true
$localeReceipt['original_installer_template_blob']=$originalBlob
$localeReceipt['actual_product_installer_template_blob']=$canonicalProductBlob
$localeReceipt['product_app_id_guard_arch_payload_version_unchanged']=$true
$localeLanguageSection=[regex]::Matches($issText,'(?ms)^\[Languages\]\r?\n(.*?)(?=^\[[^\]\r\n]+\])')
if ($localeLanguageSection.Count -ne 1) { throw 'Localized product language section not unique.' }
$localeLanguageLines=@($localeLanguageSection[0].Groups[1].Value -split '\r?\n' | Where-Object {$_.Trim().Length -ne 0})
if ($localeLanguageLines.Count -ne 2 -or
    $localeLanguageLines[0] -cne 'Name: "ar"; MessagesFile: "compiler:Languages\Arabic.isl"' -or
    $localeLanguageLines[1] -cne 'Name: "default"; MessagesFile: "compiler:Default.isl"' -or
    [regex]::Matches($issText,'(?m)^default\.FaddaInvalidDestination=').Count -ne 1 -or
    [regex]::Matches($issText,'(?m)^default\.FaddaUnavailableDestination=').Count -ne 1 -or
    [regex]::Matches($issText,'(?m)^ar\.FaddaInvalidDestination=').Count -ne 1 -or
    [regex]::Matches($issText,'(?m)^ar\.FaddaUnavailableDestination=').Count -ne 1 -or
    [regex]::Matches($issText,'(?m)^en\.Fadda(?:Invalid|Unavailable)Destination=').Count -ne 0) { throw 'Exact declared ar/default IDs or prefixes changed.' }
$localeReceipt.source_language_id_check = $true
Write-Output 'LOCALIZED_SOURCE_LANGUAGE_IDS=ar,default; BASELINE_ENGLISH_ID=default'
Write-Output 'PRODUCTION_SOURCE_BILINGUAL_LANGUAGE_DESTINATION_COPY_INVERSE_EXACT'

if ([regex]::Matches($issText,'(?m)^\[Icons\]\r?$').Count -ne 1) { throw 'Unexpected installer template anchor.' }
$qaIss = Join-Path $fixture 'fadda-arabic-installer-qa.iss'
$noticeInsert=($extraFiles -join [Environment]::NewLine)+[Environment]::NewLine+[Environment]::NewLine
$qaText = $issText.Replace('[Icons]',($noticeInsert+'[Icons]'))
$unsignedAnchor = 'OutputBaseFilename=Fadda-Setup-{#FaddaVersion}-{#FaddaArchitecture}-UNSIGNED'
if ([regex]::Matches($qaText,[regex]::Escape($unsignedAnchor)).Count -ne 1) { throw 'Unexpected unsigned template anchor.' }
$qaUnsignedAnchor=($unsignedAnchor+[Environment]::NewLine+'SignedUninstaller=no')
$qaText=$qaText.Replace($unsignedAnchor,$qaUnsignedAnchor)
if ($qaText.Replace($noticeInsert,'').Replace($qaUnsignedAnchor,$unsignedAnchor) -cne $issText) { throw 'Temporary notice QA transformation differs from actual product locale recipe.' }
Set-Content -LiteralPath $qaIss -Value $qaText -Encoding utf8BOM -NoNewline
if ($manifest.Count -ne 27 -or $extraFiles.Count -ne ($manifest.Count-1) -or
    @(Get-Content -LiteralPath $qaIss | Where-Object { $_.StartsWith('Source: "installer-input\',[StringComparison]::Ordinal) }).Count -ne $extraFiles.Count) {
    throw 'Installer source declaration count mismatch.'
}
Write-Output 'PORTABLE_INSTALLER_INPUT_MANIFESTS_BYTE_IDENTICAL'
# Do not install new compiler. Only the standard preinstalled location from the existing CI recipe is admitted.
$iscc = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Inno Setup 6\ISCC.exe'
$directReceipt=[ordered]@{status='not_attempted'; actual_product_recipe_blob=$installerBlob; source_transformed=$false; unsigned_exe_sha256=$null; unsigned_exe_bytes=$null; compiler_warnings=$null; compiler_read_arabic=$false; compiler_read_english=$false; actual_install_payload_observed=$false; original_product_file_declarations_preserved=$true; note='direct original product Files section unchanged; separate temporary notice-complete QA compile follows'}
$installerReceipt = [ordered]@{ status='not_built_compiler_unavailable'; compiler_path=$null; compiler_sha256=$null; compiler_version=$null; compiler_signer=$null; compiler_signature_status=$null; engine_version=$null; compiler_inputs=@(); unsigned_exe_sha256=$null; unsigned_exe_bytes=$null }
if (Test-Path -LiteralPath $iscc -PathType Leaf) {
    $compilerFile = Get-Item -LiteralPath $iscc
    $signature = Get-AuthenticodeSignature -LiteralPath $iscc
    $compilerInfo = [Diagnostics.FileVersionInfo]::GetVersionInfo($iscc)
    $installerReceipt.compiler_path = $compilerFile.FullName
    $installerReceipt.compiler_sha256 = Hash $iscc
    $installerReceipt.compiler_version = $compilerInfo.FileVersion
    $installerReceipt.compiler_signature_status = $signature.Status.ToString()
    $installerReceipt.compiler_signer = if ($signature.SignerCertificate) { $signature.SignerCertificate.Subject } else { $null }
    # Source: https://jrsoftware.org/inno-setup/downloads/verify identifies Pyrsys B.V.
    # ISCC 6.5.4 source identifies engine separately and supports /O- (no output).
    # The previous admitted runner's wrapper hash was recorded but its PE version was 0.0.0.0.
    # Require the same signed wrapper, exact certificate name, and verify fixed engine/preprocessor/compression siblings.
    $compilerDir = Get-Item -LiteralPath (Split-Path -Parent $iscc)
    $publisherOK = $signature.SignerCertificate -and
        ($signature.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName,$false) -ceq 'Pyrsys B.V.')
    $trusted = -not $compilerDir.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -and
        -not $compilerFile.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -and
        $signature.Status -eq 'Valid' -and $publisherOK -and
        $installerReceipt.compiler_sha256 -ceq 'eb6f4410c8db367a5f74127e8025ad2ccacc0afabbe783959d237df3050f97fb'
    $compilerInputs = [Collections.Generic.List[object]]::new()
    if ($trusted) {
        foreach ($name in @('ISCmplr.dll','ISPP.dll','islzma.dll','islzma32.exe','islzma64.exe')) {
            $path = Join-Path $compilerDir.FullName $name
            if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { $trusted = $false; break }
            $file = Get-Item -LiteralPath $path
            $sig = Get-AuthenticodeSignature -LiteralPath $path
            $nameOK = $sig.SignerCertificate -and
                ($sig.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName,$false) -ceq 'Pyrsys B.V.')
            $compilerInputs.Add([ordered]@{ name=$name; path=$file.FullName; file_version=[Diagnostics.FileVersionInfo]::GetVersionInfo($path).FileVersion; sha256=(Hash $path); signature_status=$sig.Status.ToString(); publisher_verified=[bool]$nameOK })
            if ($file.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or $sig.Status -ne 'Valid' -or -not $nameOK) {
                $trusted = $false; break
            }
        }
    }
    $installerReceipt.compiler_inputs = $compilerInputs.ToArray()
    $expectedCompilerInputs = [ordered]@{
        'ISCmplr.dll'='1a6ff68241e7f3b18543bb875283788913abbdd7b9d7403ac094598d044def7a'
        'ISPP.dll'='903729fce54ece07623c8eb795320614929ad2693d3b814e3da0ab23f9d494d2'
        'islzma.dll'='8af307ce3738ab1d37cc7e76b2f76615e2045597d4367c3e40d52b5f2fbd353d'
        'islzma32.exe'='fd977c3ac44c56997d2b4fd6647e97e2457c43991a6ae26a4b2252c0eabdfebb'
        'islzma64.exe'='87a50495aff580b78cad57906a765d3cf28ca508cfa95c24c1247c286ddf71b2'
    }
    if ($trusted -and ($compilerInputs.Count -ne $expectedCompilerInputs.Count -or
        @($compilerInputs | Where-Object { $expectedCompilerInputs[$_.name] -cne $_.sha256 }).Count)) {
        $trusted = $false
    }
    if ($trusted) {
        Assert-OfficialLocaleInputs $compilerDir.FullName
    }
    $compilerVersion = $null
    if ($trusted) {
        $probeDir = Join-Path $fixture 'compiler-version-probe'
        [void](New-Item -ItemType Directory -Path $probeDir)
        # Source: Compiler.SetupCompiler.pas creates OutputDir even if Output=no, and clears prior setup names there.
        # Own an explicit fresh, empty directory. No actual setup may be written; the script must remain unchanged.
        $probeOut = Join-Path $probeDir 'Output'
        [void](New-Item -ItemType Directory -Path $probeOut)
        if (@(Get-ChildItem -LiteralPath $probeOut -Force).Count) { throw 'Fresh probe output is not empty.' }
        $probe = Join-Path $probeDir 'version.iss'
        @'
[Setup]
AppName=Fadda compiler version probe
AppVersion=0.0.1
DefaultDirName={tmp}\FaddaCompilerProbe
Output=no
OutputDir=Output
Uninstallable=no
SignedUninstaller=no
PrivilegesRequired=lowest
'@ | Set-Content -LiteralPath $probe -Encoding utf8BOM
        $probeHash = Hash $probe
        $probeLog = @(& $iscc '/O-' "/O$probeOut" $probe 2>&1 | ForEach-Object { [string]$_ })
        $probeExit = $LASTEXITCODE
        # Deliberately do not log licensee name or other installed-tool configuration.
        $engineRows = @($probeLog | Where-Object { $_ -match '\ACompiler engine version: Inno Setup (6\.[0-9]+\.[0-9]+(?:\.[0-9]+)?)\s*\z' })
        if ($probeExit -eq 0 -and $engineRows.Count -eq 1 -and
            $engineRows[0] -match '\ACompiler engine version: Inno Setup (6\.[0-9]+\.[0-9]+(?:\.[0-9]+)?)\s*\z') {
            $compilerVersion = [Version]$Matches[1]
            $installerReceipt.engine_version = $compilerVersion.ToString()
        }
        $probeEntries = @(Get-ChildItem -LiteralPath $probeDir -Force -Recurse)
        if ($probeEntries.Count -ne 2 -or
            @($probeEntries | Where-Object { $_.FullName -ceq $probe -and -not $_.PSIsContainer }).Count -ne 1 -or
            @($probeEntries | Where-Object { $_.FullName -ceq $probeOut -and $_.PSIsContainer }).Count -ne 1 -or
            @($probeEntries | Where-Object { $_.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) }).Count -or
            @(Get-ChildItem -LiteralPath $probeOut -Force).Count -or (Hash $probe) -cne $probeHash) {
            throw 'No-output probe must preserve exact script and empty owned output directory.'
        }
        Write-Output 'OWNED_COMPILER_PROBE_EMPTY_OUTPUT_AND_SCRIPT_UNCHANGED'
    }
    if (-not $trusted -or $null -eq $compilerVersion -or $compilerVersion -ne [Version]'6.7.1') {
        $installerReceipt.status = 'not_built_compiler_trust_or_version_not_verified'
        Write-Output ('SETUP_BUILD_STATUS=' + $installerReceipt.status)
        throw 'Exact previously trusted compiler/engine version not verified; no localized package.'
    } else {
        # Compile the actual localized production recipe directly, without copying/replacing any
        # source line, using existing unsigned internal QA macro only. No new version or log hook.
        $directOut=Join-Path $fixture 'actual-product-source-output'
        [void](New-Item -ItemType Directory -Path $directOut)
        $directInputHash=Hash $installerTemplate
        $directLog=@(& $iscc '/DFaddaHostedInternalQA=1' "/DFaddaSourceExe=$(Join-Path $installerInput 'fadda.exe')" "/O$directOut" $installerTemplate 2>&1 | ForEach-Object {[string]$_})
        $directExit=$LASTEXITCODE
        $directLog | Where-Object {$_ -notmatch '(?i)\A\s*Licensee name:'} | Write-Output
        if ($directExit -ne 0) { throw 'Direct actual localized product recipe failed private compile.' }
        $actualWarnings=@($directLog | Where-Object {$_ -match '(?i)^\s*Warning:'})
        $directReceipt.compiler_warnings=$actualWarnings.Count
        $actualAr=Join-Path $compilerDir.FullName 'Languages\Arabic.isl'
        $actualEn=Join-Path $compilerDir.FullName 'Default.isl'
        $directReceipt.compiler_read_arabic=@($directLog | Where-Object {$_ -match ('(?i)^\s*Reading file:\s*'+[regex]::Escape($actualAr)+'\s*$')}).Count -ge 1
        $directReceipt.compiler_read_english=@($directLog | Where-Object {$_ -match ('(?i)^\s*Reading file:\s*'+[regex]::Escape($actualEn)+'\s*$')}).Count -ge 1
        if ($actualWarnings.Count -ne 0 -or -not $directReceipt.compiler_read_arabic -or -not $directReceipt.compiler_read_english -or
            (Hash $installerTemplate) -cne $directInputHash -or -not (Test-Stage $installerInput $manifest)) { throw 'Actual source compile provenance differs or inputs changed.' }
        Assert-OfficialLocaleInputs $compilerDir.FullName
        if ((Hash $iscc) -cne $installerReceipt.compiler_sha256 -or @($installerReceipt.compiler_inputs | Where-Object {(Hash $_.path) -cne $_.sha256}).Count) {
            throw 'Trusted compiler changed during direct compile.'
        }
        $directSetups=@(Get-ChildItem -LiteralPath $directOut -File)
        if ($directSetups.Count -ne 1 -or $directSetups[0].Name -cne 'Fadda-Setup-2.0.0-x64os-UNSIGNED.exe' -or
            (Get-AuthenticodeSignature -LiteralPath $directSetups[0].FullName).Status -ne 'NotSigned') { throw 'Unexpected direct unsigned product-source setup.' }
        $directDescription=([Diagnostics.FileVersionInfo]::GetVersionInfo($directSetups[0].FullName).FileDescription).TrimEnd(' ')
        if ($directDescription -cne 'Fadda Setup (Internal QA)') { throw 'Expected pre-existing private internal QA description.' }
        $directReceipt.status='built_direct_product_recipe_unsigned_internal_qa_not_launched'
        $directReceipt.unsigned_exe_sha256=Hash $directSetups[0].FullName
        $directReceipt.unsigned_exe_bytes=$directSetups[0].Length
        Write-Output 'ACTUAL_LOCALIZED_PRODUCT_RECIPE_DIRECT_PRIVATE_COMPILE_PASS'
        Write-Output ('DIRECT_PRODUCT_SETUP_SHA256='+$directReceipt.unsigned_exe_sha256)
        # Independently compile the prior exact notice-complete temporary QA staging recipe.
        # This does NOT change the actual product Files declarations.
        $outDir = Join-Path $fixture 'setup-output'
        [void](New-Item -ItemType Directory -Path $outDir)
        # Explicitly omit FaddaRelease/signing flags. Never execute the resulting setup.
        $setupLog = @(& $iscc '/DFaddaHostedInternalQA=1' "/DFaddaSourceExe=$(Join-Path $installerInput 'fadda.exe')" "/O$outDir" $qaIss 2>&1 | ForEach-Object { [string]$_ })
        $setupExit = $LASTEXITCODE
        $setupLog | Where-Object { $_ -notmatch '(?i)\A\s*Licensee name:' } | Write-Output
        if ($setupExit -ne 0) { throw 'Trusted preinstalled Inno compiler returned failure.' }
        $localeWarnings = @($setupLog | Where-Object { $_ -match '(?i)^\s*Warning:' })
        $localeReceipt.compiler_warnings = $localeWarnings.Count
        $arPath = Join-Path $compilerDir.FullName 'Languages\Arabic.isl'
        $enPath = Join-Path $compilerDir.FullName 'Default.isl'
        $localeReceipt.compiler_read_arabic = @($setupLog | Where-Object { $_ -match ('(?i)^\s*Reading file:\s*'+[regex]::Escape($arPath)+'\s*$') }).Count -ge 1
        $localeReceipt.compiler_read_english = @($setupLog | Where-Object { $_ -match ('(?i)^\s*Reading file:\s*'+[regex]::Escape($enPath)+'\s*$') }).Count -ge 1
        if (-not $localeReceipt.compiler_read_arabic -or -not $localeReceipt.compiler_read_english) {
            throw 'Compiler logs do not prove both exact language inputs were read.'
        }
        if ($localeWarnings.Count -ne 0) { throw 'Unexpected installer compiler warning; localized package not accepted.' }
        Assert-OfficialLocaleInputs $compilerDir.FullName
        if ((Hash $iscc) -cne $installerReceipt.compiler_sha256 -or @($installerReceipt.compiler_inputs | Where-Object { (Hash $_.path) -cne $_.sha256 }).Count) { throw 'Installer tool inputs changed during compile.' }
        $localeReceipt.post_compile_inputs_unchanged = $true

        $setups = @(Get-ChildItem -LiteralPath $outDir -File)
        if ($setups.Count -ne 1 -or $setups[0].Name -cne 'Fadda-Setup-2.0.0-x64os-UNSIGNED.exe') { throw 'Unexpected compiled setup files.' }
        $setup = $setups[0]
        $description = [Diagnostics.FileVersionInfo]::GetVersionInfo($setup.FullName).FileDescription.TrimEnd(' ')
        if ($description -cne 'Fadda Setup (Internal QA)' -or (Get-AuthenticodeSignature -LiteralPath $setup.FullName).Status -ne 'NotSigned') {
            throw 'Expected internal QA unsigned setup.'
        }
        if (-not (Test-Stage $installerInput $manifest)) { throw 'Installer input changed during compile.' }
        $installerReceipt.status = 'built_unsigned_internal_qa_not_launched'
        $installerReceipt.unsigned_exe_sha256 = Hash $setup.FullName
        $installerReceipt.unsigned_exe_bytes = $setup.Length
    }
}
Write-Output ('SETUP_BUILD_STATUS=' + $installerReceipt.status)
Write-Output ('FROZEN_NATIVE_EXE_SHA256=' + (Hash $exe))
Write-Output ('FROZEN_NATIVE_EXE_BYTES=' + (Get-Item -LiteralPath $exe).Length)
Write-Output ('FROZEN_EXE_MATCHES_PREVIOUS_BUILD=' + ((Hash $exe) -ceq $previousBuildSha256))
[ordered]@{
    schema_version=5; scope='stage3_actual_product_bilingual_recipe_direct_private_compile_and_separate_notice_complete_temporary_QA_compile_only'
    repository=$env:GITHUB_REPOSITORY; commit=$head; gate_commit=$gateHead; run_id=$env:GITHUB_RUN_ID; run_attempt=$env:GITHUB_RUN_ATTEMPT
    lock_blob=$lockBlob; lock_sha256=$lockHash; host=$target; target=$target; cargo_version=$cargo; rustc_verbose=$rust
    release_flags=@('-p','fadda','--release','--bin','fadda','--target',$target,'--frozen','-vv')
    metadata_sha256=(Hash $metaPath); tree_sha256=(Hash $treePath); build_ledger_sha256=(Hash $buildPath)
    generated_assets_sha256=(Hash $assets[0].FullName); embedded_assets='generated_none'
    registry_packages=$rows.ToArray(); native_exe_sha256=(Hash $exe); native_exe_bytes=(Get-Item -LiteralPath $exe).Length
    previous_build_sha256=$previousBuildSha256; matches_previous_build=((Hash $exe) -ceq $previousBuildSha256)
    staged_file_manifest_sha256=(Hash $manifestPath); staged_file_manifest=$manifest
    installer_template_blob=$installerBlob; installer_input_manifest_sha256=(Hash $installerManifestPath); installer_qa_source_sha256=(Hash $qaIss)
    actual_product_recipe_direct_compile=$directReceipt; temporary_notice_complete_qa_installer=$installerReceipt; localization=$localeReceipt
    baseline_source_commit=$baseline; updated_product_source_pins=$productPins; prior_integrated_ci_run='51844173176'; prior_integrated_ci_job='160281636966'; native_build_toolchain=$toolchainReceipt
    prior_registry_role_feature_and_notice_exact=$true; prior_exact_25_original_license_files_and_index=$true; prior_bound_tools_18_of_18_exact=$true; product_notice_payload_change=$false
    native_pe=$nativePe; default_target_cfg=$defaultCfg; direct_runtime_dlls=$nativeRuntime; explicit_crt_static=$false
    exclusions=@('setup/uninstaller execution or inspection of installed payload','all actually linked library tracing and complete minimum runtime-package certification','actual network-disabled install','legal compliance','signed/published release')
} | ConvertTo-Json -Depth 12 -Compress | Write-Output
if ($directReceipt.status -cne 'built_direct_product_recipe_unsigned_internal_qa_not_launched' -or $installerReceipt.status -cne 'built_unsigned_internal_qa_not_launched' -or -not $localeReceipt.post_compile_inputs_unchanged) { throw 'Direct actual product bilingual compile or separate notice-complete QA compile not accepted.' }
Write-Output 'STAGE3_ACTUAL_PRODUCT_BILINGUAL_RECIPE_AND_NOTICE_QA_PASS'
