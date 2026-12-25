# Exact stage3-to-stage5 private owned installer lifecycle. Actual independent frozen notice stages and one QA-only language log.
# No app launch, user/device/physical drive, signing, release, package upload, or inherited workflow execute.
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
$candidate='3700f276491b9a7d2c8216636cf02c88d0331a48'
$stage5Parent='05d607210c3465e23e790e3af7b06f6ccce5018e'
$older='c848cae553d7bcbc7ba60e1ec06cce68ae0ee1c3'
$branch='refs/heads/dot/fadda-stage5-notice-owned-lifecycle-20261225'
$target='x86_64-pc-windows-msvc'
$lockBlob='f3fb8c045820e8485ea12449016668944ee365ef'
$installerBlob='b1c11231331a13b3357a683e0cd557980c92307f'
if($env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_OS -cne 'Windows' -or $env:RUNNER_ARCH -cne 'X64' -or $env:QA_RUNNER_ENVIRONMENT -cne 'github-hosted' -or
    $env:GITHUB_REF -cne $branch -or $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or $env:GITHUB_SHA -notmatch '\A[0-9a-f]{40}\z' -or
    $env:GITHUB_RUN_ID -notmatch '\A[1-9][0-9]*\z' -or $env:GITHUB_RUN_ATTEMPT -cne '1'){throw 'Exact hosted private notice gate only.'}
$head=(& git rev-parse HEAD|Out-String).Trim()
if($LASTEXITCODE -ne 0 -or $head -cne $candidate){throw 'Wrong production notice snapshot.'}
$gateHead=(& git -C $PSScriptRoot rev-parse HEAD|Out-String).Trim()
if($LASTEXITCODE -ne 0 -or $gateHead -cne $env:GITHUB_SHA -or $gateHead -ceq $head){throw 'Wrong separate gate snapshot.'}
$parentStage5=( & git rev-parse HEAD^ | Out-String).Trim()
if($LASTEXITCODE -ne 0 -or $parentStage5 -cne $stage5Parent){throw 'Wrong previously verified stage5 parent.'}
$stage5OriginalPins=@'
[
  {
    "path": "windows-fadda/crates/fadda-undelete/src/lib.rs",
    "blob": "98620accc37cb6da524bb0f22824bde1e2b11592"
  },
  {
    "path": "windows-fadda/crates/fadda-undelete/src/mft_stream.rs",
    "blob": "1763fce3981e8fa32d1f207ef4807af6fe323e62"
  },
  {
    "path": "windows-fadda/crates/fadda-mover/src/appmove_stream_admission.rs",
    "blob": "403606db208c2340a39bc0513d336f6cc8ca1768"
  },
  {
    "path": "windows-fadda/crates/fadda-mover/src/lib.rs",
    "blob": "e37abf373c58e633ff28a06941f30f5e54532397"
  },
  {
    "path": "windows-fadda/crates/fadda-cli/src/analyze_all_local.rs",
    "blob": "8aff45cba8066fd9dfe47d721722e8ac420614a6"
  },
  {
    "path": "windows-fadda/crates/fadda-mover/src/backup.rs",
    "blob": "53c994b26055d09aa967fe724395546b8e5b767f"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/layout.rs",
    "blob": "9c8317799e31bcefcfb2b834942607de0510abc9"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/win_d2d.rs",
    "blob": "793f23379febb7c874f4aa17e36b5c975a523f6f"
  },
  {
    "path": "windows-fadda/crates/fadda-undelete/src/fat.rs",
    "blob": "de4b4b284f52395872313fbeafedd0e9f1219917"
  },
  {
    "path": "windows-fadda/crates/fadda-core/src/completeness_share.rs",
    "blob": "4404bef153c802281ed2beadd9c7e3969cbac4d5"
  },
  {
    "path": "windows-fadda/crates/fadda-index/src/lib.rs",
    "blob": "e25ae97c78bce71a2dfd2043e86246378a7385b2"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/state.rs",
    "blob": "cb496997cc4dabe14b8072837101bb4ad571da44"
  },
  {
    "path": "windows-fadda/crates/fadda-cli/src/verify_duplicates.rs",
    "blob": "8e122d056c848caf52ec46b62e6daeac761478ce"
  },
  {
    "path": "windows-fadda/crates/fadda-index/src/smart.rs",
    "blob": "af790777564f8637819ef2a152d19cbb5322154a"
  },
  {
    "path": "windows-fadda/crates/fadda-index/src/mft.rs",
    "blob": "b9f388e75abfce727bc6753228b0638b6bcf4649"
  },
  {
    "path": "windows-fadda/crates/fadda-core/src/types.rs",
    "blob": "876ecc5173f35acfd51fff3c24eb0804c5d5cd26"
  },
  {
    "path": "windows-fadda/crates/fadda-undelete/tests/fixtures/name_consumer_fixture.rs",
    "blob": "536f0f088022b36bd2158a62ee74384d1b07ab0a"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/inventory_progress.rs",
    "blob": "9c5c195ccfc531109f44ad11a5fca75e3e2971d7"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/lib.rs",
    "blob": "9d647854842c5d2011d8f8339bcd331299672281"
  },
  {
    "path": "windows-fadda/crates/fadda-cli/src/main.rs",
    "blob": "49f52c2126cf3d360d1fdd069af19b007798c966"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/smart_review_display.rs",
    "blob": "a7843ffc9f5ee2b190cdc48199eaed708861f4cb"
  },
  {
    "path": "windows-fadda/crates/fadda-mover/src/profile_handoff.rs",
    "blob": "610023288632b8335d425f4fbde7cc8859f1878d"
  },
  {
    "path": "windows-fadda/crates/fadda-mover/src/profile_handoff/sidecar.rs",
    "blob": "4f98a9d812067cca5bd7a205a35ae9a8061ef0b9"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/duplicate_review.rs",
    "blob": "ff8235a94d874435038707c3c56e4d395357c4c6"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/duplicate_review/retention_anchor.rs",
    "blob": "f38cf480cd53311edd689142d6320b095193dbc9"
  },
  {
    "path": "windows-fadda/installer/fadda.iss",
    "blob": "ecf4a2c70059ffb490699714ea37c46b5e208010"
  }
]
'@|ConvertFrom-Json
if($stage5OriginalPins.Count -ne 26){throw 'Expected exact 26 original stage5 source pins.'}
foreach($originalPin in $stage5OriginalPins){
    $originalBlob=(& git rev-parse ('HEAD^:'+$originalPin.path)|Out-String).Trim()
    if($LASTEXITCODE -ne 0 -or $originalBlob -cne $originalPin.blob){throw ('Original stage5 product pin differs: '+$originalPin.path)}
}
$expectedNoticePaths=@('windows-fadda/installer/RELEASE.md','windows-fadda/installer/fadda.iss','windows-fadda/installer/registry-notice-pins.json','windows-fadda/scripts/native_notice_stage.ps1')
$noticeChanges=@(& git diff --name-only HEAD^ HEAD)
if($LASTEXITCODE -ne 0 -or $noticeChanges.Count -ne 4 -or @($noticeChanges|Where-Object {$_ -cnotin $expectedNoticePaths}).Count){throw 'Expected exact four disjoint notice recipe changes only.'}
$sourcePins=@'
[
  {
    "path": "windows-fadda/crates/fadda-undelete/src/lib.rs",
    "blob": "98620accc37cb6da524bb0f22824bde1e2b11592"
  },
  {
    "path": "windows-fadda/crates/fadda-undelete/src/mft_stream.rs",
    "blob": "1763fce3981e8fa32d1f207ef4807af6fe323e62"
  },
  {
    "path": "windows-fadda/crates/fadda-mover/src/appmove_stream_admission.rs",
    "blob": "403606db208c2340a39bc0513d336f6cc8ca1768"
  },
  {
    "path": "windows-fadda/crates/fadda-mover/src/lib.rs",
    "blob": "e37abf373c58e633ff28a06941f30f5e54532397"
  },
  {
    "path": "windows-fadda/crates/fadda-cli/src/analyze_all_local.rs",
    "blob": "8aff45cba8066fd9dfe47d721722e8ac420614a6"
  },
  {
    "path": "windows-fadda/crates/fadda-mover/src/backup.rs",
    "blob": "53c994b26055d09aa967fe724395546b8e5b767f"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/layout.rs",
    "blob": "9c8317799e31bcefcfb2b834942607de0510abc9"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/win_d2d.rs",
    "blob": "793f23379febb7c874f4aa17e36b5c975a523f6f"
  },
  {
    "path": "windows-fadda/crates/fadda-undelete/src/fat.rs",
    "blob": "de4b4b284f52395872313fbeafedd0e9f1219917"
  },
  {
    "path": "windows-fadda/crates/fadda-core/src/completeness_share.rs",
    "blob": "4404bef153c802281ed2beadd9c7e3969cbac4d5"
  },
  {
    "path": "windows-fadda/crates/fadda-index/src/lib.rs",
    "blob": "e25ae97c78bce71a2dfd2043e86246378a7385b2"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/state.rs",
    "blob": "cb496997cc4dabe14b8072837101bb4ad571da44"
  },
  {
    "path": "windows-fadda/crates/fadda-cli/src/verify_duplicates.rs",
    "blob": "8e122d056c848caf52ec46b62e6daeac761478ce"
  },
  {
    "path": "windows-fadda/crates/fadda-index/src/smart.rs",
    "blob": "af790777564f8637819ef2a152d19cbb5322154a"
  },
  {
    "path": "windows-fadda/crates/fadda-index/src/mft.rs",
    "blob": "b9f388e75abfce727bc6753228b0638b6bcf4649"
  },
  {
    "path": "windows-fadda/crates/fadda-core/src/types.rs",
    "blob": "876ecc5173f35acfd51fff3c24eb0804c5d5cd26"
  },
  {
    "path": "windows-fadda/crates/fadda-undelete/tests/fixtures/name_consumer_fixture.rs",
    "blob": "536f0f088022b36bd2158a62ee74384d1b07ab0a"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/inventory_progress.rs",
    "blob": "9c5c195ccfc531109f44ad11a5fca75e3e2971d7"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/lib.rs",
    "blob": "9d647854842c5d2011d8f8339bcd331299672281"
  },
  {
    "path": "windows-fadda/crates/fadda-cli/src/main.rs",
    "blob": "49f52c2126cf3d360d1fdd069af19b007798c966"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/smart_review_display.rs",
    "blob": "a7843ffc9f5ee2b190cdc48199eaed708861f4cb"
  },
  {
    "path": "windows-fadda/crates/fadda-mover/src/profile_handoff.rs",
    "blob": "610023288632b8335d425f4fbde7cc8859f1878d"
  },
  {
    "path": "windows-fadda/crates/fadda-mover/src/profile_handoff/sidecar.rs",
    "blob": "4f98a9d812067cca5bd7a205a35ae9a8061ef0b9"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/duplicate_review.rs",
    "blob": "ff8235a94d874435038707c3c56e4d395357c4c6"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/duplicate_review/retention_anchor.rs",
    "blob": "f38cf480cd53311edd689142d6320b095193dbc9"
  },
  {
    "path": "windows-fadda/installer/fadda.iss",
    "blob": "b1c11231331a13b3357a683e0cd557980c92307f"
  },
  {
    "path": "windows-fadda/installer/RELEASE.md",
    "blob": "f2c362e8219d8995a4e09e01d550d95a3ad60cf4"
  },
  {
    "path": "windows-fadda/installer/registry-notice-pins.json",
    "blob": "ad837577c6fc819435fd0f15b56e8f87215b508d"
  },
  {
    "path": "windows-fadda/scripts/native_notice_stage.ps1",
    "blob": "0dd6a05615be46b9d502f768560a8c9cd7743ed4"
  },
  {
    "path": ".github/workflows/build-windows.yml",
    "blob": "5b754cea4a162633fb8347a709efcdc66d54ace2"
  }
]
'@|ConvertFrom-Json
if($sourcePins.Count -ne 30){throw 'Expected 25 unchanged stage5 Rust pins, one replacement installer, three notice recipe siblings, and original build workflow pin.'}
foreach($pin in $sourcePins) {
    $actual=(& git rev-parse ("HEAD:"+$pin.path)|Out-String).Trim()
    if($LASTEXITCODE -ne 0 -or $actual -cne $pin.blob){throw ('Exact product source pin differs: '+$pin.path)}
}
$actualLock=(& git rev-parse HEAD:windows-fadda/Cargo.lock|Out-String).Trim()
if($LASTEXITCODE -ne 0 -or $actualLock -cne $lockBlob){throw 'Exact lock blob changed.'}
function Hash([string]$Path){(Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()}
$lockPath=Join-Path $PWD.Path 'Cargo.lock';$lockHash=Hash $lockPath
if($lockHash -cne 'bfc0a214ce87156b8ed62822be1bb2c0140c389a9e68f39f3e4e1e083f9ca7e7'){throw 'Exact lock hash changed.'}
$installerTemplate=Join-Path $PWD.Path 'installer\fadda.iss'
$installerHash=Hash $installerTemplate
$stageScript=Join-Path $PWD.Path 'scripts\native_notice_stage.ps1'
$rust=(& rustc -vV|Out-String).Trim()
if($LASTEXITCODE -ne 0 -or ($rust-split '\r?\n') -cnotcontains 'host: x86_64-pc-windows-msvc' -or
    $rust -notmatch '(?m)^rustc 1\.100\.1 \(20ddd0171 2026-11-25\)\r?$'){throw 'Expected pinned official Rust.'}
$cargo=(& cargo --version|Out-String).Trim()
if($LASTEXITCODE -ne 0){throw 'Cargo unavailable.'}
$defaultCfg=@(& rustc --print cfg --target $target)
if($LASTEXITCODE -ne 0 -or $defaultCfg -cnotcontains 'target_arch="x86_64"' -or $defaultCfg -cnotcontains 'target_env="msvc"' -or $defaultCfg -ccontains 'target_feature="crt-static"'){throw 'Default dynamic CRT required.'}
if(@(@($env:RUSTFLAGS,$env:CARGO_ENCODED_RUSTFLAGS,$env:CARGO_BUILD_TARGET,$env:RUSTC,$env:RUSTC_WRAPPER,$env:RUSTC_WORKSPACE_WRAPPER,$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS,
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER,$env:LINK,$env:_LINK_)|Where-Object {-not [string]::IsNullOrEmpty($_)}).Count){throw 'Unexpected compiler override.'}
$runnerTemp=Get-Item -LiteralPath $env:RUNNER_TEMP
if(-not $runnerTemp.PSIsContainer -or $runnerTemp.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or $runnerTemp.FullName -notmatch '^[A-Za-z]:\\'){throw 'Expected ordinary hosted workspace.'}
$fixture=Join-Path $runnerTemp.FullName ('fadda-production-notice-qa-'+[guid]::NewGuid().ToString('N'))
if(Test-Path -LiteralPath $fixture){throw 'Fixture collision.'}
$cargoHome=Join-Path $fixture 'cargo-home'
$stageWork=Join-Path $fixture 'actual-notice-work'
[void](New-Item -ItemType Directory -Path $fixture)
[void](New-Item -ItemType Directory -Path $cargoHome,$stageWork)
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
    candidate_languages=@('ar','default'); baseline_english_id_preserved=$true; language_selection='standard_os_language_detection_and_previous_language_rules_with_select_language_dialog'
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
Write-Output 'NOTICE_STAGE_PRIOR_TOOLS_18_OF_18_EXACT'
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

$env:CARGO_HOME=$cargoHome
# QA authorized existing official locked dependency hydration only. Product stage script itself is offline/frozen.
& cargo fetch --locked --target $target
if($LASTEXITCODE -ne 0){throw 'Locked existing dependency hydration failed.'}
$env:CARGO_NET_OFFLINE='true'
$built=& $stageScript -Mode Build -WorkRoot $stageWork
$verified=& $stageScript -Mode Verify -WorkRoot $stageWork
if($null -eq $built -or $null -eq $verified -or $built.source_commit -cne $candidate -or $built.native_sha256 -cne $verified.native_sha256 -or
    $built.compiler_receipt_sha256 -cne $verified.compiler_receipt_sha256 -or $built.payload_manifest.Count -ne 27 -or $verified.payload_manifest.Count -ne 27 -or
    $verified.registry_packages.Count -ne 12 -or $verified.lock_sha256 -cne $lockHash){throw 'Actual product stage Build/Verify failed exact identity.'}
$stageAudit=Get-Content -LiteralPath $verified.audit_receipt -Raw|ConvertFrom-Json
if($verified.source_commit -cne $candidate -or $stageAudit.source_commit -cne $candidate -or $candidate -ceq $stage5Parent){throw 'Receipt must bind actual stage5 derived notice candidate, not the older baseline.'}
Write-Output 'EXACT_STAGE5_PARENT_26_CURRENT_30_PINS_AND_ACTUAL_NOTICE_SOURCE_COMMIT'
if((Hash $stageAudit.original_build_executable) -cne $verified.native_sha256 -or (Hash $verified.native_path) -cne $verified.native_sha256){throw 'Actual freshly built native and staged payload hash not bound.'}
$priorNotices=@'
[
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
'@|ConvertFrom-Json
if($priorNotices.Count -ne 25){throw 'Expected 25 original prior license pins.'}
foreach($item in $priorNotices) {
    $got=@($verified.payload_manifest|Where-Object {$_.path -ceq $item.path})
    if($got.Count -ne 1 -or $got[0].bytes -ne $item.bytes -or $got[0].sha256 -cne $item.sha256){throw 'Prior original license file does not match actual product stage.'}
}
$index=Join-Path $verified.payload_root 'THIRD_PARTY_NOTICES.txt'
$indexText=Get-Content -LiteralPath $index -Raw
if((Hash $index) -cne $verified.notice_index_sha256 -or -not $indexText.Contains(('Native unsigned build SHA-256: '+$verified.native_sha256),[StringComparison]::Ordinal) -or
    -not $indexText.Contains(('Source commit: '+$candidate),[StringComparison]::Ordinal) -or -not $indexText.Contains(('Cargo.lock SHA-256: '+$lockHash),[StringComparison]::Ordinal)){
    throw 'Actual generated notice index not bound to native/source/lock.'
}
foreach($row in $actualTools){
    if(-not (PlainNonzero $row.path) -or (Get-Item -LiteralPath $row.path).Length -ne $row.bytes -or (Hash $row.path) -cne $row.sha256){throw 'Selected build inputs changed.'}
}
$toolchainReceipt.rustc_explicit_linker_command_verified=$true
$toolchainReceipt.selected_inputs_stable_postbuild=$true
$nativePe=[FaddaX64StaticPe]::Inspect($verified.native_path)
$runtime=@($nativePe.imports|Where-Object {$_.kind -ceq 'regular' -and $_.dll -match '(?i)^(?:vcruntime[^\\]*|api-ms-win-crt-[^\\]*|ucrtbase)\.dll$'}|ForEach-Object {$_.dll.ToLowerInvariant()}|Sort-Object -Unique)
if($runtime -cnotcontains 'vcruntime140.dll' -or @($runtime|Where-Object {$_ -match '^api-ms-win-crt-'}).Count -eq 0){throw 'Expected actual default dynamic runtime imports.'}
$bytes=[IO.File]::ReadAllBytes($verified.native_path)
$peOffset=[BitConverter]::ToUInt32($bytes,0x3c)
if($peOffset -gt ($bytes.Length-28)){throw 'Unexpected native PE header.'}
$toolchainReceipt.pe_linker_major=[int]$bytes[$peOffset+26]
$toolchainReceipt.pe_linker_minor=[int]$bytes[$peOffset+27]
$toolchainReceipt.pe_linker_version_matches=($toolchainReceipt.pe_linker_major -eq $linkEvidence.file_major -and $toolchainReceipt.pe_linker_minor -eq $linkEvidence.file_minor)
if(-not $toolchainReceipt.pe_linker_version_matches){throw 'Native artifact linker family mismatch.'}
$actualIss=Get-Content -LiteralPath $installerTemplate -Raw
$languageSection=[regex]::Matches($actualIss,'(?ms)^\[Languages\]\r?\n(.*?)(?=^\[[^\]\r\n]+\])')
if($languageSection.Count -ne 1){throw 'Actual production installer language section not unique.'}
$langLines=@($languageSection[0].Groups[1].Value -split '\r?\n'|Where-Object {$_.Trim().Length -ne 0})
if($langLines.Count -ne 2 -or $langLines[0] -cne 'Name: "ar"; MessagesFile: "compiler:Languages\Arabic.isl"' -or
    $langLines[1] -cne 'Name: "default"; MessagesFile: "compiler:Default.isl"' -or
    [regex]::Matches($actualIss,"Result := CustomMessage\('FaddaInvalidDestination'\)").Count -ne 1 -or
    [regex]::Matches($actualIss,"Result := CustomMessage\('FaddaUnavailableDestination'\)").Count -ne 1){throw 'Existing exact bilingual source semantics changed.'}
$localeReceipt.source_language_id_check=$true
$localeReceipt['production_locale_copy_preserved']=$true
Write-Output 'ACTUAL_PRODUCTION_NOTICE_STAGE_BUILD_VERIFY_27_FILES_PASS'
# Frozen independently verified older stage, with exactly the same notice recipe.
$oldRoot=(Resolve-Path -LiteralPath (Join-Path $PWD.Path '..\..\baseline\windows-fadda')).Path
$oldHead=(& git -C $oldRoot rev-parse HEAD | Out-String).Trim()
if($LASTEXITCODE -ne 0 -or $oldHead -cne $older -or $oldHead -ceq $candidate){throw 'Wrong distinct older source checkout.'}
$oldPins=@'
[
  {
    "path": ".github/workflows/build-windows.yml",
    "blob": "61b112abe9dc1af262f7c310055fa3699256ceb5"
  },
  {
    "path": "windows-fadda/installer/RELEASE.md",
    "blob": "f2c362e8219d8995a4e09e01d550d95a3ad60cf4"
  },
  {
    "path": "windows-fadda/installer/fadda.iss",
    "blob": "b1c11231331a13b3357a683e0cd557980c92307f"
  },
  {
    "path": "windows-fadda/installer/registry-notice-pins.json",
    "blob": "ad837577c6fc819435fd0f15b56e8f87215b508d"
  },
  {
    "path": "windows-fadda/scripts/native_notice_stage.ps1",
    "blob": "0dd6a05615be46b9d502f768560a8c9cd7743ed4"
  },
  {
    "path": "windows-fadda/crates/fadda-cli/src/analyze_all_local.rs",
    "blob": "8aff45cba8066fd9dfe47d721722e8ac420614a6"
  },
  {
    "path": "windows-fadda/crates/fadda-cli/src/main.rs",
    "blob": "49f52c2126cf3d360d1fdd069af19b007798c966"
  },
  {
    "path": "windows-fadda/crates/fadda-cli/src/verify_duplicates.rs",
    "blob": "8e122d056c848caf52ec46b62e6daeac761478ce"
  },
  {
    "path": "windows-fadda/crates/fadda-core/src/completeness_share.rs",
    "blob": "4404bef153c802281ed2beadd9c7e3969cbac4d5"
  },
  {
    "path": "windows-fadda/crates/fadda-core/src/types.rs",
    "blob": "876ecc5173f35acfd51fff3c24eb0804c5d5cd26"
  },
  {
    "path": "windows-fadda/crates/fadda-index/src/lib.rs",
    "blob": "e25ae97c78bce71a2dfd2043e86246378a7385b2"
  },
  {
    "path": "windows-fadda/crates/fadda-index/src/mft.rs",
    "blob": "b9f388e75abfce727bc6753228b0638b6bcf4649"
  },
  {
    "path": "windows-fadda/crates/fadda-index/src/smart.rs",
    "blob": "af790777564f8637819ef2a152d19cbb5322154a"
  },
  {
    "path": "windows-fadda/crates/fadda-mover/src/appmove_stream_admission.rs",
    "blob": "403606db208c2340a39bc0513d336f6cc8ca1768"
  },
  {
    "path": "windows-fadda/crates/fadda-mover/src/backup.rs",
    "blob": "53c994b26055d09aa967fe724395546b8e5b767f"
  },
  {
    "path": "windows-fadda/crates/fadda-mover/src/lib.rs",
    "blob": "e37abf373c58e633ff28a06941f30f5e54532397"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/inventory_progress.rs",
    "blob": "9c5c195ccfc531109f44ad11a5fca75e3e2971d7"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/layout.rs",
    "blob": "2262ede44d72bcec3c65cabc57b608211cd5425f"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/lib.rs",
    "blob": "661aa94cd8366a696cb26c02fcaae09b38e02490"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/state.rs",
    "blob": "152d73d5f1567697d6cb25fcdeb1f89daf78dcbd"
  },
  {
    "path": "windows-fadda/crates/fadda-ui/src/win_d2d.rs",
    "blob": "d2879c70d7e1dd930f9f916ae6fef398127db5d5"
  },
  {
    "path": "windows-fadda/crates/fadda-undelete/src/fat.rs",
    "blob": "8977233db6d845ee94151dd1fd1e4d133b23b4fb"
  },
  {
    "path": "windows-fadda/crates/fadda-undelete/src/lib.rs",
    "blob": "98620accc37cb6da524bb0f22824bde1e2b11592"
  },
  {
    "path": "windows-fadda/crates/fadda-undelete/src/mft_stream.rs",
    "blob": "1763fce3981e8fa32d1f207ef4807af6fe323e62"
  },
  {
    "path": "windows-fadda/crates/fadda-undelete/tests/fixtures/name_consumer_fixture.rs",
    "blob": "536f0f088022b36bd2158a62ee74384d1b07ab0a"
  }
]
'@|ConvertFrom-Json
if($oldPins.Count -ne 25){throw 'Expected exact 25 older source pins.'}
foreach($pin in $oldPins){
    $oldBlob=(& git -C $oldRoot rev-parse ('HEAD:'+$pin.path)|Out-String).Trim()
    if($LASTEXITCODE -ne 0 -or $oldBlob -cne $pin.blob){throw ('Older exact source pin differs: '+$pin.path)}
}
$oldLock=(& git -C $oldRoot rev-parse HEAD:windows-fadda/Cargo.lock|Out-String).Trim()
if($LASTEXITCODE -ne 0 -or $oldLock -cne $lockBlob -or (Hash (Join-Path $oldRoot 'Cargo.lock')) -cne $lockHash){throw 'Older exact lock differs.'}
$oldStageScript=Join-Path $oldRoot 'scripts\native_notice_stage.ps1'
$oldInstaller=Join-Path $oldRoot 'installer\fadda.iss'
if((Hash $oldStageScript) -cne (Hash $stageScript) -or (Hash $oldInstaller) -cne $installerHash -or
    (Hash (Join-Path $oldRoot 'installer\registry-notice-pins.json')) -cne (Hash (Join-Path $PWD.Path 'installer\registry-notice-pins.json'))){throw 'Older private product source recipe differs.'}
$oldWork=Join-Path $fixture 'older-actual-notice-work'
[void](New-Item -ItemType Directory -Path $oldWork)
$oldBuilt=& $oldStageScript -Mode Build -WorkRoot $oldWork
$oldVerified=& $oldStageScript -Mode Verify -WorkRoot $oldWork
$oldAudit=Get-Content -LiteralPath $oldVerified.audit_receipt -Raw|ConvertFrom-Json
if($oldBuilt.source_commit -cne $older -or $oldVerified.source_commit -cne $older -or $oldAudit.source_commit -cne $older -or
    $oldBuilt.compiler_receipt_sha256 -cne $oldVerified.compiler_receipt_sha256 -or $oldVerified.payload_manifest.Count -ne 27 -or
    $oldVerified.registry_packages.Count -ne 12 -or $oldVerified.lock_sha256 -cne $lockHash -or
    $oldVerified.native_sha256 -ceq $verified.native_sha256 -or $oldVerified.notice_index_sha256 -ceq $verified.notice_index_sha256 -or
    (Hash $oldAudit.original_build_executable) -cne $oldVerified.native_sha256 -or
    (Hash $oldVerified.native_path) -cne $oldVerified.native_sha256){throw 'Exact older frozen stage/native/index identity not established.'}
foreach($item in $priorNotices){
    $got=@($oldVerified.payload_manifest|Where-Object {$_.path -ceq $item.path})
    if($got.Count -ne 1 -or $got[0].bytes -ne $item.bytes -or $got[0].sha256 -cne $item.sha256){throw 'Older notice does not match exact original file pin.'}
}
$oldIndex=Join-Path $oldVerified.payload_root 'THIRD_PARTY_NOTICES.txt'
$oldIndexText=Get-Content -LiteralPath $oldIndex -Raw
if((Hash $oldIndex) -cne $oldVerified.notice_index_sha256 -or -not $oldIndexText.Contains(('Native unsigned build SHA-256: '+$oldVerified.native_sha256),[StringComparison]::Ordinal) -or
    -not $oldIndexText.Contains(('Source commit: '+$older),[StringComparison]::Ordinal) -or -not $oldIndexText.Contains(('Cargo.lock SHA-256: '+$lockHash),[StringComparison]::Ordinal)){throw 'Older actual generated index is not bound to older native/source/lock.'}
$oldPe=[FaddaX64StaticPe]::Inspect($oldVerified.native_path)
$oldRuntime=@($oldPe.imports|Where-Object {$_.kind -ceq 'regular' -and $_.dll -match '(?i)^(?:vcruntime[^\\]*|api-ms-win-crt-[^\\]*|ucrtbase)\.dll# Do not install new compiler. Only the standard preinstalled location from the existing CI recipe is admitted.
$iscc = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Inno Setup 6\ISCC.exe'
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
}|ForEach-Object {$_.dll.ToLowerInvariant()}|Sort-Object -Unique)
if($oldRuntime -cnotcontains 'vcruntime140.dll' -or @($oldRuntime|Where-Object {$_ -match '^api-ms-win-crt-'}).Count -eq 0){throw 'Expected older dynamic runtime import.'}
foreach($row in $actualTools){if(-not (PlainNonzero $row.path) -or (Get-Item -LiteralPath $row.path).Length -ne $row.bytes -or (Hash $row.path) -cne $row.sha256){throw 'Selected build inputs changed after both builds.'}}
Write-Output 'BOTH_ACTUAL_FROZEN_NOTICE_STAGES_27_FILES_25_ORIGINALS_PASS'
# Do not install new compiler. Only the standard preinstalled location from the existing CI recipe is admitted.
$iscc = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Inno Setup 6\ISCC.exe'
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
        # Actual product [Files]/destination/language/identity are preserved. QA-only single log observation.
        $sourceSections=@([regex]::Matches($actualIss,'(?m)^\[([A-Za-z]+)\]\s*$')|ForEach-Object {$_.Groups[1].Value})
        if(($sourceSections -join ',') -cne 'Setup,Languages,CustomMessages,Files,Icons,Code' -or
            $actualIss -notmatch '(?m)^PrivilegesRequired=lowest\r?$' -or $actualIss -notmatch '(?m)^SignedUninstaller=no\r?$' -or
            $actualIss -notmatch '(?m)^AppName=Fadda \(فضّي\)\r?$' -or $actualIss -match '(?m)^AppId=' -or
            $actualIss.Contains('FADDA_QA_ACTIVE_LANGUAGE=')){throw 'Unexpected product installer sections/privilege/implicit identity or existing observation.'}
        $nl=if($actualIss.Contains(([string][char]13+[string][char]10))){[string][char]13+[string][char]10}else{[string][char]10}
        $prepareHead='function PrepareToInstall(var NeedsRestart: Boolean): String;'+$nl+'begin'+$nl
        $prepareFull=$prepareHead+'  Result := DestinationError(WizardDirValue);'+$nl+'end;'
        if([regex]::Matches($actualIss,[regex]::Escape($prepareFull)).Count -ne 1){throw 'Exact existing PrepareToInstall anchor absent.'}
        $qaLogLine="  Log('FADDA_QA_ACTIVE_LANGUAGE=' + ActiveLanguage);"
        $qaText=$actualIss.Replace($prepareFull,($prepareHead+$qaLogLine+$nl+'  Result := DestinationError(WizardDirValue);'+$nl+'end;'))
        if($qaText.Replace(($qaLogLine+$nl),'') -cne $actualIss -or [regex]::Matches($qaText,[regex]::Escape($qaLogLine)).Count -ne 1){throw 'Expected one reversible read-only QA language log.'}
        $qaDir=Join-Path $fixture 'owned-qa-language-recipe'
        [void](New-Item -ItemType Directory -Path $qaDir)
        $qaIss=Join-Path $qaDir 'fadda.iss'
        if(Test-Path -LiteralPath $qaIss){throw 'Unexpected existing QA source.'}
        [IO.File]::WriteAllText($qaIss,$qaText,[Text.UTF8Encoding]::new($true))
        $qaHash=Hash $qaIss
        if((Get-Content -LiteralPath $qaIss -Raw) -cne $qaText -or (Hash $oldInstaller) -cne $installerHash -or (Hash $installerTemplate) -cne $installerHash){throw 'QA source or actual source changed.'}
        function Compile-OwnedNoticeSetup([object]$v,[string]$version,[string]$label) {
            if($label -cnotin @('older','current') -or $version -cnotin @('2.0.0.501','2.0.0.502') -or
                ($label -ceq 'older' -and ($version -cne '2.0.0.501' -or $v.source_commit -cne $older)) -or
                ($label -ceq 'current' -and ($version -cne '2.0.0.502' -or $v.source_commit -cne $candidate))){throw 'Unexpected exact package label/source/version.'}
            if((Hash $qaIss) -cne $qaHash -or (Hash $v.native_path) -cne $v.native_sha256 -or
                (Hash $v.compiler_receipt) -cne $v.compiler_receipt_sha256 -or $v.payload_manifest.Count -ne 27){throw 'Exact package inputs changed.'}
            $out=Join-Path $fixture ('owned-'+$label+'-setup')
            if(Test-Path -LiteralPath $out){throw 'Setup output name not fresh.'}
            [void](New-Item -ItemType Directory -Path $out)
            $argsList=@('/DFaddaHostedInternalQA=1',('/DFaddaVersion='+$version),('/DFaddaNoticeRoot='+$v.payload_root),
                ('/DFaddaBuildReceipt='+$v.compiler_receipt),('/DFaddaBuildReceiptSHA256='+$v.compiler_receipt_sha256),('/DFaddaSourceExe='+$v.native_path),('/O'+$out),$qaIss)
            $log=@(& $iscc @argsList 2>&1|ForEach-Object {[string]$_})
            $exitCode=$LASTEXITCODE
            $log|Where-Object {$_ -notmatch '(?i)\A\s*Licensee name:'}|Out-Host
            if($exitCode -ne 0){throw 'Private owned setup compile failed.'}
            $warnings=@($log|Where-Object {$_ -match '(?i)^\s*Warning:'})
            $arPath=Join-Path $compilerDir.FullName 'Languages\Arabic.isl'
            $enPath=Join-Path $compilerDir.FullName 'Default.isl'
            $arRead=@($log|Where-Object {$_ -match ('(?i)^\s*Reading file:\s*'+[regex]::Escape($arPath)+'\s*$')}).Count -ge 1
            $enRead=@($log|Where-Object {$_ -match ('(?i)^\s*Reading file:\s*'+[regex]::Escape($enPath)+'\s*$')}).Count -ge 1
            if($warnings.Count -ne 0 -or -not $arRead -or -not $enRead){throw 'Expected both official messages and zero warnings.'}
            $compressed=@($log|Where-Object {$_ -match '^\s*(?:Compressing|Storing):\s*'})
            $rel=[Collections.Generic.List[string]]::new()
            foreach($row in $v.payload_manifest){
                $exact=Join-Path $v.payload_root ($row.path.Replace('/','\'))
                if(@($compressed|Where-Object {$_ -match ('(?i)^\s*(?:Compressing|Storing):\s*'+[regex]::Escape($exact)+'(?:\s+\(.*\))?\s*$')}).Count -ne 1){throw ('Exact compiler payload path absent: '+$row.path)}
                $rel.Add([string]$row.path)
            }
            if($compressed.Count -ne 27 -or $rel.Count -ne 27){throw 'Expected exactly 27 compressed payload rows.'}
            $setups=@(Get-ChildItem -LiteralPath $out -Force)
            $expectedName='Fadda-Setup-'+$version+'-x64os-UNSIGNED.exe'
            if($setups.Count -ne 1 -or $setups[0].PSIsContainer -or $setups[0].Name -cne $expectedName -or
                $setups[0].Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or
                (Get-AuthenticodeSignature -LiteralPath $setups[0].FullName).Status -ne 'NotSigned'){throw 'Expected exactly one ordinary unsigned private setup.'}
            $info=[Diagnostics.FileVersionInfo]::GetVersionInfo($setups[0].FullName)
            $actualVersion=(@($info.FileMajorPart,$info.FileMinorPart,$info.FileBuildPart,$info.FilePrivatePart) -join '.')
            if($info.FileDescription.TrimEnd(' ') -cne 'Fadda Setup (Internal QA)' -or $actualVersion -cne $version){throw 'Exact QA version metadata mismatch.'}
            [ordered]@{label=$label;version=$version;product_commit=$v.source_commit;full_name=$setups[0].FullName;bytes=$setups[0].Length;sha256=(Hash $setups[0].FullName);
                native_sha256=$v.native_sha256;index_sha256=$v.notice_index_sha256;compiler_receipt_sha256=$v.compiler_receipt_sha256;audit_receipt_sha256=$v.audit_receipt_sha256;
                qa_source_sha256=$qaHash;actual_product_source_sha256=$installerHash;qa_log_only_inverse_exact=$true;actual_product_recipe_byte_identical=$false;
                compressed_payload_paths=$rel.ToArray();compiler_read_arabic=$arRead;compiler_read_english=$enRead;compiler_warning_count=$warnings.Count}
        }
        $oldSetup=Compile-OwnedNoticeSetup $oldVerified '2.0.0.501' 'older'
        $newSetup=Compile-OwnedNoticeSetup $verified '2.0.0.502' 'current'
        if($oldSetup.sha256 -ceq $newSetup.sha256 -or $oldSetup.native_sha256 -ceq $newSetup.native_sha256 -or $oldSetup.index_sha256 -ceq $newSetup.index_sha256){throw 'Expected distinct source-bound package/native/index hashes.'}
        Assert-OfficialLocaleInputs $compilerDir.FullName
        if((Hash $iscc) -cne $installerReceipt.compiler_sha256 -or @($installerReceipt.compiler_inputs|Where-Object {(Hash $_.path) -cne $_.sha256}).Count -or
            (Hash $qaIss) -cne $qaHash -or (Hash $oldInstaller) -cne $installerHash -or (Hash $installerTemplate) -cne $installerHash){throw 'Compiler/source input changed after both compiles.'}
        $localeReceipt.post_compile_inputs_unchanged=$true
        $localeReceipt.compiler_read_arabic=$true
        $localeReceipt.compiler_read_english=$true
        $localeReceipt.compiler_warnings=0
        $installerReceipt.status='two_private_qa_language_probe_setups_compiled_not_yet_launched'
        $installerReceipt['versions']=@($oldSetup,$newSetup)
        $installerReceipt['qa_only_log_source_sha256']=$qaHash
        $installerReceipt['actual_product_recipe_byte_identical']=$false
        Write-Output 'BOTH_QA_LOG_ONLY_SETUPS_EXACT_27_COMPILER_PATHS_PASS'
    }
}
if($installerReceipt.status -cne 'two_private_qa_language_probe_setups_compiled_not_yet_launched' -or -not $localeReceipt.post_compile_inputs_unchanged){throw 'No verified two private setups; no lifecycle.'}
function Invoke-Bounded([string]$Exe, [string[]]$Arguments, [int]$Seconds) {
    $start = [Diagnostics.ProcessStartInfo]::new($Exe)
    $start.UseShellExecute = $false
    $start.WorkingDirectory = $fixture
    foreach ($argument in $Arguments) { $start.ArgumentList.Add($argument) }
    $p = [Diagnostics.Process]::Start($start)
    try {
        if (-not $p.WaitForExit($Seconds * 1000)) {
            try { if(-not $p.HasExited){$p.Kill()} } catch { Write-Warning "Could not stop exact owned timed-out direct child: $_" }
            throw "Timed out after $Seconds seconds: $Exe"
        }
        return $p.ExitCode
    } finally { $p.Dispose() }
}

function Get-StartShortcutMismatch([string]$ExpectedTarget, [string]$ActualTarget, [string]$ActualArguments) {
    $issues = @(
        if ($ActualTarget -ine $ExpectedTarget) {
            $expected = ConvertTo-Json -InputObject $ExpectedTarget -Compress
            $actual = ConvertTo-Json -InputObject $ActualTarget -Compress
            "target mismatch: expected $expected; COM returned $actual"
        }
        if ($ActualArguments.Length -ne 0) {
            "arguments mismatch: expected empty; COM returned $($ActualArguments.Length) characters"
        }
    )
    return ($issues -join '; ')
}

function Read-OwnedShortcutMismatch([string]$Group, [string]$Leaf, [string]$Installed) {
    $groupInfo = Get-Item -LiteralPath $Group -Force
    if (-not $groupInfo.PSIsContainer -or ($groupInfo.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Installer did not create a plain fixture Start menu group'
    }
    $linkInfo = Get-Item -LiteralPath (Join-Path $Group $Leaf) -Force
    if ($linkInfo.PSIsContainer -or ($linkInfo.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Expected one plain fixture Start menu shortcut'
    }
    if (-not ('FaddaCiNativeShortcut' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;
using System.Threading;

public static class FaddaCiNativeShortcut
{
    private const uint SlgpRawPath = 4;
    private const int StgmRead = 0;

    [DllImport("ole32.dll")]
    private static extern int CoInitializeEx(IntPtr reserved, uint apartment);

    [DllImport("ole32.dll")]
    private static extern void CoUninitialize();

    [ComImport, Guid("000214F9-0000-0000-C000-000000000046"),
     InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IShellLinkW
    {
        [PreserveSig] int GetPath(IntPtr path, int chars, IntPtr findData, uint flags);
        [PreserveSig] int GetIDList(out IntPtr idList);
        [PreserveSig] int SetIDList(IntPtr idList);
        [PreserveSig] int GetDescription(IntPtr description, int chars);
        [PreserveSig] int SetDescription([MarshalAs(UnmanagedType.LPWStr)] string description);
        [PreserveSig] int GetWorkingDirectory(IntPtr directory, int chars);
        [PreserveSig] int SetWorkingDirectory([MarshalAs(UnmanagedType.LPWStr)] string directory);
        [PreserveSig] int GetArguments(IntPtr arguments, int chars);
    }

    private static string ReadText(Func<IntPtr, int, int> read, int capacity, string field)
    {
        IntPtr buffer = Marshal.AllocHGlobal(checked(capacity * sizeof(char)));
        try
        {
            for (int i = 0; i < capacity; ++i)
                Marshal.WriteInt16(buffer, i * sizeof(char), -1);
            int hr = read(buffer, capacity);
            // S_FALSE from GetPath is not success: no valid path was retrieved.
            if (hr != 0)
                throw new COMException(field + " failed (HRESULT 0x" + hr.ToString("X8") + ")", hr);
            for (int i = 0; i < capacity - 1; ++i)
                if (Marshal.ReadInt16(buffer, i * sizeof(char)) == 0)
                    return Marshal.PtrToStringUni(buffer, i);
            throw new InvalidOperationException(field + " was not terminated within the bounded buffer");
        }
        finally
        {
            Marshal.FreeHGlobal(buffer);
        }
    }

    private static string[] ReadOnSta(string path)
    {
        int hr = CoInitializeEx(IntPtr.Zero, 2); // COINIT_APARTMENTTHREADED
        if (hr < 0) Marshal.ThrowExceptionForHR(hr);
        object instance = null;
        try
        {
            var clsid = new Guid("00021401-0000-0000-C000-000000000046");
            instance = Activator.CreateInstance(Type.GetTypeFromCLSID(clsid, true));
            ((IPersistFile)instance).Load(path, StgmRead);
            var link = (IShellLinkW)instance;
            string target = ReadText((buffer, chars) =>
                link.GetPath(buffer, chars, IntPtr.Zero, SlgpRawPath), 260, "GetPath(SLGP_RAWPATH)");
            if (String.IsNullOrEmpty(target))
                throw new InvalidOperationException("Native Shell Link returned an empty raw target");
            string arguments = ReadText(link.GetArguments, 32768, "GetArguments");
            return new[] { target, arguments };
        }
        finally
        {
            try
            {
                if (instance != null) Marshal.FinalReleaseComObject(instance);
            }
            finally
            {
                CoUninitialize();
            }
        }
    }

    public static string[] Read(string path)
    {
        string[] result = null;
        ExceptionDispatchInfo failure = null;
        var thread = new Thread(() =>
        {
            try { result = ReadOnSta(path); }
            catch (Exception e) { failure = ExceptionDispatchInfo.Capture(e); }
        });
        thread.IsBackground = true;
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
        if (!thread.Join(TimeSpan.FromSeconds(10)))
            throw new TimeoutException("Native shortcut metadata read did not finish");
        if (failure != null) failure.Throw();
        return result;
    }
}
'@
    }
    try {
        # Read only the exact verified file. Never resolve, save, or launch the shortcut.
        $fields = [FaddaCiNativeShortcut]::Read($linkInfo.FullName)
    } catch {
        return "native metadata unavailable: $($_.Exception.Message)"
    }
    return (Get-StartShortcutMismatch $Installed $fields[0] $fields[1])
}



function Read-FaddaRegistration {
    # Read only the exact expected product key, not registry enumeration or unrelated installations.
    $subkey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\Fadda (فضّي)_is1'
    foreach ($hive in @('CurrentUser','LocalMachine')) {
        foreach ($view in @('Registry64','Registry32')) {
            $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey([Microsoft.Win32.RegistryHive]$hive,[Microsoft.Win32.RegistryView]$view)
            try {
                $key = $base.OpenSubKey($subkey,$false)
                if ($null -ne $key) {
                    try {
                        [ordered]@{
                            hive=$hive; view=$view; install_location=$key.GetValue('InstallLocation',$null)
                            display_name=$key.GetValue('DisplayName',$null); display_version=$key.GetValue('DisplayVersion',$null)
                            uninstall_string=$key.GetValue('UninstallString',$null); quiet_uninstall_string=$key.GetValue('QuietUninstallString',$null)
                        }
                    } finally { $key.Dispose() }
                }
            } finally { $base.Dispose() }
        }
    }
}
function Get-PlainFolder([string]$Folder) {
    $dir = Get-Item -LiteralPath $Folder -Force
    if ($dir -isnot [IO.DirectoryInfo] -or $dir.FullName -notmatch '^[A-Za-z]:\\') { throw 'Expected an ordinary local folder.' }
    $ancestor=$dir
    while($null -ne $ancestor){
        if($ancestor -isnot [IO.DirectoryInfo] -or $ancestor.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)){throw 'Expected non-reparse ancestry.'}
        $ancestor=$ancestor.Parent
    }
    $dir
}
function Require-OwnedG([string]$Image,[int]$DiskNumber) {
    $ownedImage = Get-DiskImage -ImagePath $Image -ErrorAction Stop
    $ownedDisks = @($ownedImage | Get-Disk -ErrorAction Stop)
    if (-not $ownedImage.Attached -or $ownedDisks.Count -ne 1 -or $ownedDisks[0].Number -ne $DiskNumber -or
        $ownedDisks[0].IsSystem -or $ownedDisks[0].IsBoot -or $ownedDisks[0].IsReadOnly -or $ownedDisks[0].IsOffline) {
        throw 'Owned image identity not current.'
    }
    $assigned = Get-Partition -DriveLetter G -ErrorAction Stop
    if ($assigned.DiskNumber -ne $DiskNumber -or (Get-Volume -DriveLetter G -ErrorAction Stop).FileSystem -ne 'NTFS') {
        throw 'G is not the known owned NTFS fixture.'
    }
}
function New-OwnedG {
    # Preserve prior integrated VHDX gate; never select or format a preexisting physical/user disk.
    if ($env:SystemDrive -ieq 'G:' -or (Test-Path 'G:\') -or
        @(Get-PSDrive -Name G -ErrorAction SilentlyContinue).Count -or
        @([IO.DriveInfo]::GetDrives() | Where-Object { $_.Name -ieq 'G:\' }).Count -or
        @(Get-Partition -DriveLetter G -ErrorAction SilentlyContinue).Count) { throw 'G is not vacant; stop.' }
    $vhdx = Join-Path $fixture 'owned-installer-lifecycle.vhdx'
    $diskScript = Join-Path $fixture 'owned-vhdx.txt'
    if ((Test-Path -LiteralPath $vhdx) -or (Test-Path -LiteralPath $diskScript)) { throw 'Owned fixture names already exist.' }
    @"
create vdisk file="$vhdx" maximum=1024 type=expandable
select vdisk file="$vhdx"
attach vdisk
"@ | Set-Content -LiteralPath $diskScript -Encoding ascii
    & diskpart /s $diskScript | Out-Host
    if ($LASTEXITCODE -ne 0) { throw 'Fresh owned VHDX creation or attach failed.' }
    $file = Get-Item -LiteralPath $vhdx
    if ($file.PSIsContainer -or $file.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { throw 'Not an ordinary owned image file.' }
    $image = Get-DiskImage -ImagePath $vhdx -ErrorAction Stop
    $disks = @($image | Get-Disk -ErrorAction Stop)
    if (-not $image.Attached -or $disks.Count -ne 1) { throw 'Owned image does not identify exactly one attached disk.' }
    $disk = $disks[0]
    if ($disk.IsBoot -or $disk.IsSystem -or $disk.IsReadOnly -or $disk.PartitionStyle -ne 'RAW') {
        throw 'Refusing initialization of anything other than fresh owned RAW image.'
    }
    $number = $disk.Number
    if ($disk.IsOffline) { Set-Disk -Number $number -IsOffline $false -ErrorAction Stop }
    $recheck = @((Get-DiskImage -ImagePath $vhdx -ErrorAction Stop) | Get-Disk -ErrorAction Stop)
    if ($recheck.Count -ne 1 -or $recheck[0].Number -ne $number -or $recheck[0].IsSystem -or $recheck[0].IsBoot -or
        $recheck[0].PartitionStyle -ne 'RAW' -or $recheck[0].IsOffline -or $recheck[0].IsReadOnly) { throw 'Owned disk identity changed.' }
    Initialize-Disk -Number $number -PartitionStyle GPT -ErrorAction Stop | Out-Null
    $part = New-Partition -DiskNumber $number -UseMaximumSize -DriveLetter G -ErrorAction Stop
    $ownedAfter = @((Get-DiskImage -ImagePath $vhdx -ErrorAction Stop) | Get-Disk -ErrorAction Stop)
    $assigned = Get-Partition -DriveLetter G -ErrorAction Stop
    if ($ownedAfter.Count -ne 1 -or $ownedAfter[0].Number -ne $number -or $ownedAfter[0].IsSystem -or $ownedAfter[0].IsBoot -or
        $part.DiskNumber -ne $number -or $assigned.DiskNumber -ne $number -or $assigned.PartitionNumber -ne $part.PartitionNumber) {
        throw 'G partition identity changed before format.'
    }
    Format-Volume -Partition $part -FileSystem NTFS -NewFileSystemLabel 'FaddaLifecycleOwned' -Confirm:$false -ErrorAction Stop | Out-Null
    Require-OwnedG $vhdx $number
    Write-Host "Owned VHDX NTFS fixture attached as G; disk=$number"
    [ordered]@{ image=$vhdx; disk=$number }
}

function Read-OwnedInstalledState {
    param([string]$App,[string]$Version,[object[]]$Expected,[string]$GroupPath,[string]$StartLeaf,
          [string]$Desktop,[string]$DesktopLeaf,[string]$RetainedAppFile,[string]$RetainedAppHash)
    [void](Get-PlainFolder $App)
    $all = @(Get-ChildItem -LiteralPath $App -Recurse -Force)
    if (@($all | Where-Object { $_.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) }).Count) {
        throw 'Unexpected installed reparse point; stop.'
    }
    $installedRows = [Collections.Generic.List[object]]::new()
    $known = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($item in $Expected) {
        $path = Join-Path $App (([string]$item.path).Replace('/','\'))
        if (-not (Test-Path -LiteralPath $path -PathType Leaf) -or (Get-Item -LiteralPath $path).Length -ne $item.bytes -or
            (Hash $path) -cne $item.sha256 -or -not $known.Add($path)) { throw 'Installed byte evidence mismatch.' }
        $installedRows.Add([ordered]@{ path=$item.path; bytes=$item.bytes; sha256=$item.sha256 })
    }
    $uninstaller = Join-Path $App 'unins000.exe'
    $uninstallData = Join-Path $App 'unins000.dat'
    $uninstallMsg = Join-Path $App 'unins000.msg'
    if (-not (Test-Path -LiteralPath $uninstaller -PathType Leaf) -or -not (Test-Path -LiteralPath $uninstallData -PathType Leaf)) {
        throw 'Exact fresh uninstaller/exact log absent.'
    }
    $uninstallRows = [Collections.Generic.List[object]]::new()
    foreach ($path in @($uninstaller,$uninstallData,$uninstallMsg)) {
        if (Test-Path -LiteralPath $path -PathType Leaf) {
            $file = Get-Item -LiteralPath $path -Force
            if ($file.Length -le 0 -or -not $known.Add($file.FullName)) { throw 'Invalid owned uninstall file.' }
            $uninstallRows.Add([ordered]@{ path=$file.Name; bytes=$file.Length; sha256=(Hash $file.FullName) })
        }
    }
    if ($RetainedAppFile) {
        if (-not (Test-Path -LiteralPath $RetainedAppFile -PathType Leaf) -or
            (Hash $RetainedAppFile) -cne $RetainedAppHash -or -not $known.Add($RetainedAppFile)) { throw 'App-local synthetic file not retained.' }
    }
    $installedFiles = @($all | Where-Object { -not $_.PSIsContainer })
    if ($installedFiles.Count -ne $known.Count -or @($installedFiles | Where-Object { -not $known.Contains($_.FullName) }).Count) {
        throw 'Unexpected installed files; no upgrade/uninstall without complete owned inventory.'
    }
    if ((Get-AuthenticodeSignature -LiteralPath $uninstaller).Status -ne 'NotSigned') { throw 'Unexpected signed uninstall fixture.' }
    $registration = @(Read-FaddaRegistration)
    $uninstallQuoted = '"' + $uninstaller + '"'
    if ($registration.Count -lt 1 -or $registration.Count -gt 2 -or @($registration | Where-Object {
        $_.hive -cne 'CurrentUser' -or $_.install_location -ine ($App + '\') -or $_.display_version -cne $Version -or
        $_.display_name -notlike 'Fadda (فضّي)*' -or
        $_.uninstall_string -cnotin @($uninstallQuoted,($uninstallQuoted + ' /LOG')) -or
        $_.quiet_uninstall_string -cnotin @(($uninstallQuoted + ' /SILENT'),($uninstallQuoted + ' /SILENT /LOG'))
    }).Count) { throw 'Exact per-user uninstall registration does not identify owned version and target.' }
    $installed = Join-Path $App 'fadda.exe'
    $startMismatch = Read-OwnedShortcutMismatch $GroupPath $StartLeaf $installed
    $desktopMismatch = Read-OwnedShortcutMismatch $Desktop $DesktopLeaf $installed
    if ($startMismatch -or $desktopMismatch) { throw "Owned shortcut metadata mismatch. Start: $startMismatch Desktop: $desktopMismatch" }
    $groupFiles = @(Get-ChildItem -LiteralPath $GroupPath -Force)
    if ($groupFiles.Count -ne 1 -or $groupFiles[0].Name -cne $StartLeaf) { throw 'Unexpected fixture group entries.' }
    [ordered]@{
        version=$Version; manifest=$installedRows.ToArray(); manifest_count=$installedRows.Count
        installed_exe_sha256=(Hash $installed); uninstaller_files=$uninstallRows.ToArray()
        registry=$registration; start_link_sha256=(Hash (Join-Path $GroupPath $StartLeaf)); desktop_link_sha256=(Hash (Join-Path $Desktop $DesktopLeaf))
    }
}

function Assert-OwnedStagePackage([object]$Build,[object]$Expected,[string]$Script,[string]$Work){
    if($Build.label -cnotin @('older','current')){throw 'Unknown private setup label.'}
    $exactParent=Join-Path $fixture ('owned-'+$Build.label+'-setup')
    [void](Get-PlainFolder $exactParent)
    $setupFile=Get-Item -LiteralPath $Build.full_name -Force
    if($setupFile.PSIsContainer -or $setupFile.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or
       (Split-Path -Parent $setupFile.FullName) -ine $exactParent -or $setupFile.Name -cne ('Fadda-Setup-'+$Build.version+'-x64os-UNSIGNED.exe')){throw 'Setup path not exact owned ordinary compiler output.'}
    $actual=& $Script -Mode Verify -WorkRoot $Work
    if($actual.source_commit -cne $Build.product_commit -or $actual.native_sha256 -cne $Build.native_sha256 -or
       $actual.notice_index_sha256 -cne $Build.index_sha256 -or $actual.compiler_receipt_sha256 -cne $Build.compiler_receipt_sha256 -or
       $actual.audit_receipt_sha256 -cne $Build.audit_receipt_sha256 -or $actual.payload_manifest.Count -ne 27 -or
       (ConvertTo-Json -InputObject $actual.payload_manifest -Depth 6 -Compress) -cne (ConvertTo-Json -InputObject $Expected.payload_manifest -Depth 6 -Compress) -or
       (Hash $Build.full_name) -cne $Build.sha256 -or (Get-Item -LiteralPath $Build.full_name).Length -ne $Build.bytes -or
       (Get-AuthenticodeSignature -LiteralPath $Build.full_name).Status -ne 'NotSigned' -or (Hash $qaIss) -cne $qaHash){throw 'Source-bound owned stage or exact setup identity changed.'}
}
function Read-OwnedSetupLanguageEvidence([string]$LogPath,[string]$ExpectedLanguage) {
    if($ExpectedLanguage -cnotin @('default','ar')){throw 'Unreviewed language.'}
    $file=Get-Item -LiteralPath $LogPath -Force
    if($file.PSIsContainer -or $file.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or
        $file.Length -le 0 -or $file.Length -gt 16MB -or (Split-Path -Parent $file.FullName) -ine $fixture){throw 'Exact bounded owned language log absent.'}
    $lines=@(Get-Content -LiteralPath $LogPath | Where-Object {$_.Contains('FADDA_QA_ACTIVE_LANGUAGE=')})
    $pattern='\A[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}:[0-9]{2}\.[0-9]{3}   FADDA_QA_ACTIVE_LANGUAGE='+[regex]::Escape($ExpectedLanguage)+'\z'
    if($lines.Count -lt 1 -or @($lines|Where-Object {$_ -cnotmatch $pattern}).Count){throw 'Actual active language not the exact requested internal name.'}
    Write-Host ('OWNED_ACTIVE_INSTALLER_LANGUAGE='+$ExpectedLanguage+';rows='+$lines.Count)
    [ordered]@{requested_internal_language=$ExpectedLanguage;actual_active_internal_language=$ExpectedLanguage;matching_log_rows=$lines.Count;log_sha256=(Hash $LogPath)}
}
function Assert-Seeds([object[]]$Rows,[string]$OwnedRoot,[string]$App){
    if($Rows.Count -ne 6){throw 'Expected exact six preexisting synthetic siblings.'}
    foreach($seed in $Rows){
        if(-not $seed.path.StartsWith(($OwnedRoot+'\'),[StringComparison]::OrdinalIgnoreCase) -or
            $seed.path.StartsWith(($App+'\'),[StringComparison]::OrdinalIgnoreCase) -or -not (Test-Path -LiteralPath $seed.path -PathType Leaf)){throw 'Synthetic seed outside ordinary sibling scope.'}
        [void](Get-PlainFolder (Split-Path -Parent $seed.path))
        $f=Get-Item -LiteralPath $seed.path -Force
        if($f.PSIsContainer -or $f.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or $f.Length -ne $seed.bytes -or (Hash $seed.path) -cne $seed.sha256){throw 'Pre-existing inert synthetic sibling changed.'}
    }
}
function Assert-OwnedRootFiles([string]$Root,[object[]]$Rows,[string]$App,[object]$Installed){
    [void](Get-PlainFolder $Root)
    $wanted=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach($seed in $Rows){if(-not $wanted.Add($seed.path)){throw 'Duplicate seed.'}}
    if($null -ne $Installed){
        foreach($row in @($Installed.manifest)+@($Installed.uninstaller_files)){
            if(-not $wanted.Add((Join-Path $App (([string]$row.path).Replace('/','\'))))){throw 'Duplicate owned file.'}
        }
    }
    $all=@(Get-ChildItem -LiteralPath $Root -Force -Recurse)
    if(@($all|Where-Object {$_.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)}).Count){throw 'Unknown reparse in owned fixture.'}
    $files=@($all|Where-Object {-not $_.PSIsContainer})
    if($files.Count -ne $wanted.Count -or @($files|Where-Object {-not $wanted.Contains($_.FullName)}).Count){throw 'Unexpected owned fixture file outside exact inventory.'}
}
function Assert-InstalledNoticeIndex([object]$Installed,[object]$Build,[string]$App){
    if($Installed.manifest_count -ne 27 -or $Installed.installed_exe_sha256 -cne $Build.native_sha256){throw 'Exact installed native or manifest mismatch.'}
    $got=@($Installed.manifest|Where-Object {$_.path -ceq 'THIRD_PARTY_NOTICES.txt'})
    if($got.Count -ne 1 -or $got[0].sha256 -cne $Build.index_sha256){throw 'Installed index does not bind this exact build.'}
    $idx=Join-Path $App 'THIRD_PARTY_NOTICES.txt'
    $txt=Get-Content -LiteralPath $idx -Raw
    if((Hash $idx) -cne $Build.index_sha256 -or -not $txt.Contains(('Native unsigned build SHA-256: '+$Build.native_sha256),[StringComparison]::Ordinal) -or
        -not $txt.Contains(('Source commit: '+$Build.product_commit),[StringComparison]::Ordinal) -or
        -not $txt.Contains(('Cargo.lock SHA-256: '+$lockHash),[StringComparison]::Ordinal)){throw 'Installed notice index source/native/lock binding mismatch.'}
    foreach($original in $priorNotices){
        $matches=@($Installed.manifest|Where-Object {$_.path -ceq $original.path})
        if($matches.Count -ne 1 -or $matches[0].bytes -ne $original.bytes -or $matches[0].sha256 -cne $original.sha256){throw 'Installed original license byte hash mismatch.'}
    }
}
function Assert-CheckedG([object]$Ownership){
    $img=Get-Item -LiteralPath $Ownership.image -Force
    if($img.PSIsContainer -or $img.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or
        (Split-Path -Parent $img.FullName) -ine $fixture){throw 'Exact owned image path changed.'}
    Require-OwnedG $Ownership.image $Ownership.disk
}
function Invoke-OwnedNoticeLifecycle {
    # Only exact product key/known shortcuts and one proven fresh disposable G VHD; all data is synthetic and app is never started.
    Assert-OwnedStagePackage $oldSetup $oldVerified $oldStageScript $oldWork
    Assert-OwnedStagePackage $newSetup $verified $stageScript $stageWork
    if(@(Read-FaddaRegistration).Count){throw 'Preexisting unrelated product registration; no lifecycle.'}
    $profile=(Get-PlainFolder ([Environment]::GetFolderPath([Environment+SpecialFolder]::UserProfile))).FullName
    $programs=(Get-PlainFolder ([Environment]::GetFolderPath([Environment+SpecialFolder]::Programs))).FullName
    $desktop=(Get-PlainFolder ([Environment]::GetFolderPath([Environment+SpecialFolder]::DesktopDirectory))).FullName
    if(-not $programs.StartsWith(($profile+'\'),[StringComparison]::OrdinalIgnoreCase) -or
       -not $desktop.StartsWith(($profile+'\'),[StringComparison]::OrdinalIgnoreCase)){throw 'Known hosted current-user shortcut roots not ordinary current-user descendants.'}
    $id=[guid]::NewGuid().ToString('N')
    $groupName='FaddaNoticeLifecycleQa-'+$id
    $groupPath=Join-Path $programs $groupName
    $startLeaf='فضّي — نضّف جهازك بأمان.lnk'
    $desktopLeaf='فضّي.lnk'
    $startLink=Join-Path $groupPath $startLeaf
    $desktopLink=Join-Path $desktop $desktopLeaf
    if((Test-Path -LiteralPath $groupPath) -or (Test-Path -LiteralPath $desktopLink)){throw 'Pre-existing exact runner shortcut; no lifecycle.'}
    [void](Get-PlainFolder $fixture)
    $ownership=New-OwnedG
    Assert-CheckedG $ownership
    $ownedRoot='G:\FaddaNoticeLifecycleQa-'+$id
    $app=Join-Path $ownedRoot 'app'
    if($app -notmatch '\AG:\\FaddaNoticeLifecycleQa-[0-9a-f]{32}\\app\z' -or (Test-Path -LiteralPath $ownedRoot)){throw 'Target must be fresh owned G fixture.'}
    [void](New-Item -ItemType Directory -Path $ownedRoot)
    $workspace=Join-Path $ownedRoot 'workspace'
    [void](New-Item -ItemType Directory -Path $workspace)
    [void](New-Item -ItemType Directory -Path (Join-Path $workspace 'backups'),(Join-Path $workspace 'quarantine'))
    [void](Get-PlainFolder $ownedRoot)
    $lf=[string][char]10
    $settingsText=(@('{','  "refpack_enabled": false,','  "live_query_opt_in": false,','  "shadow_mode": true,','  "quarantine_days": 17,','  "language_ar": true,','  "critical_free_mb": 768,','  "dark_mode": true','}')-join $lf)+$lf
    $seeds=@(
        [ordered]@{path=(Join-Path $workspace 'settings.json');text=$settingsText},
        [ordered]@{path=(Join-Path $workspace 'backups\qa-inert.faddabak');text='QA-only archive placeholder bytes; not a valid archive or recovery input.'},
        [ordered]@{path=(Join-Path $workspace 'quarantine\qa-inert.bin');text='QA-only inert quarantine placeholder bytes; no real quarantined content.'},
        [ordered]@{path=(Join-Path $workspace 'audit.jsonl');text=('{"ts":0,"event":"qa-inert-record","target":"synthetic-only"}'+$lf)},
        [ordered]@{path=(Join-Path $workspace 'moved_apps.tsv');text=('QA-only opaque non-operational sentinel'+$lf)},
        [ordered]@{path=(Join-Path $ownedRoot 'outside-fixture-sentinel.txt');text='QA-only owned sibling, pre-created before installer.'}
    )
    $seedRows=[Collections.Generic.List[object]]::new()
    foreach($seed in $seeds){
        [void](Get-PlainFolder (Split-Path -Parent $seed.path))
        if(Test-Path -LiteralPath $seed.path){throw 'Owned seed already exists.'}
        $data=[Text.UTF8Encoding]::new($false).GetBytes($seed.text)
        $file=[IO.File]::Open($seed.path,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
        try{$file.Write($data,0,$data.Length)}finally{$file.Dispose()}
        $seedRows.Add([ordered]@{path=$seed.path;bytes=(Get-Item -LiteralPath $seed.path).Length;sha256=(Hash $seed.path)})
    }
    $seedArray=$seedRows.ToArray()
    Assert-Seeds $seedArray $ownedRoot $app
    Assert-OwnedRootFiles $ownedRoot $seedArray $app $null
    Assert-CheckedG $ownership
    Assert-OwnedStagePackage $oldSetup $oldVerified $oldStageScript $oldWork
    if((Test-Path -LiteralPath $app) -or @(Read-FaddaRegistration).Count -or (Test-Path -LiteralPath $groupPath) -or
        (Test-Path -LiteralPath $desktopLink)){throw 'First install scope changed.'}
    $flags=@('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/SP-','/NOCLOSEAPPLICATIONS','/NORESTARTAPPLICATIONS')
    $firstLog=Join-Path $fixture 'owned-first-install.log'
    if(Test-Path -LiteralPath $firstLog){throw 'First log name not fresh.'}
    $exit=Invoke-Bounded $oldSetup.full_name ($flags+@('/LANG=default',"/DIR=$app","/GROUP=$groupName","/LOG=$firstLog")) 90
    if($exit -ne 0){throw ('Owned first install failed: '+$exit)}
    $firstLanguage=Read-OwnedSetupLanguageEvidence $firstLog 'default'
    Assert-CheckedG $ownership
    $first=Read-OwnedInstalledState -App $app -Version $oldSetup.version -Expected $oldVerified.payload_manifest -GroupPath $groupPath -StartLeaf $startLeaf -Desktop $desktop -DesktopLeaf $desktopLeaf -RetainedAppFile '' -RetainedAppHash ''
    Assert-InstalledNoticeIndex $first $oldSetup $app
    Assert-Seeds $seedArray $ownedRoot $app
    Assert-OwnedRootFiles $ownedRoot $seedArray $app $first
    Write-Host 'OWNED_STAGE3_NOTICE_FIRST_INSTALL_27_HASHES_6_PREEXISTING_SIBLINGS_PASS'
    # Re-observe complete exact known installation, both stages, and all synthetic siblings immediately before same-ID upgrade.
    Assert-CheckedG $ownership
    Assert-OwnedStagePackage $oldSetup $oldVerified $oldStageScript $oldWork
    Assert-OwnedStagePackage $newSetup $verified $stageScript $stageWork
    $firstAgain=Read-OwnedInstalledState -App $app -Version $oldSetup.version -Expected $oldVerified.payload_manifest -GroupPath $groupPath -StartLeaf $startLeaf -Desktop $desktop -DesktopLeaf $desktopLeaf -RetainedAppFile '' -RetainedAppHash ''
    if((ConvertTo-Json -InputObject $first -Depth 8 -Compress) -cne (ConvertTo-Json -InputObject $firstAgain -Depth 8 -Compress)){throw 'Exact first installation identity changed.'}
    Assert-InstalledNoticeIndex $firstAgain $oldSetup $app
    Assert-Seeds $seedArray $ownedRoot $app
    Assert-OwnedRootFiles $ownedRoot $seedArray $app $firstAgain
    $secondLog=Join-Path $fixture 'owned-second-upgrade.log'
    if(Test-Path -LiteralPath $secondLog){throw 'Second log name not fresh.'}
    Assert-CheckedG $ownership
    $exit=Invoke-Bounded $newSetup.full_name ($flags+@('/LANG=ar',"/DIR=$app","/GROUP=$groupName","/LOG=$secondLog")) 90
    if($exit -ne 0){throw ('Owned same-AppId notice upgrade failed: '+$exit)}
    $secondLanguage=Read-OwnedSetupLanguageEvidence $secondLog 'ar'
    Assert-CheckedG $ownership
    $second=Read-OwnedInstalledState -App $app -Version $newSetup.version -Expected $verified.payload_manifest -GroupPath $groupPath -StartLeaf $startLeaf -Desktop $desktop -DesktopLeaf $desktopLeaf -RetainedAppFile '' -RetainedAppHash ''
    Assert-InstalledNoticeIndex $second $newSetup $app
    if($first.installed_exe_sha256 -ceq $second.installed_exe_sha256 -or
       ($first.manifest|Where-Object {$_.path -ceq 'THIRD_PARTY_NOTICES.txt'}).sha256 -ceq ($second.manifest|Where-Object {$_.path -ceq 'THIRD_PARTY_NOTICES.txt'}).sha256 -or
       (ConvertTo-Json -InputObject @($first.manifest|Where-Object {$_.path.StartsWith('licenses/',[StringComparison]::Ordinal)}) -Depth 4 -Compress) -cne
       (ConvertTo-Json -InputObject @($second.manifest|Where-Object {$_.path.StartsWith('licenses/',[StringComparison]::Ordinal)}) -Depth 4 -Compress)){throw 'Upgrade did not replace source-bound binary/index while retaining exact 25 original notices.'}
    Assert-Seeds $seedArray $ownedRoot $app
    Assert-OwnedRootFiles $ownedRoot $seedArray $app $second
    Write-Host 'OWNED_STAGE5_NOTICE_UPGRADE_REPLACED_EXE_INDEX_RETAINED_25_ORIGINALS_6_PREEXISTING_SIBLINGS_PASS'
    # Only exact uninstaller generated by owned same-AppId upgrade, after full recheck.
    Assert-CheckedG $ownership
    Assert-OwnedStagePackage $newSetup $verified $stageScript $stageWork
    $secondAgain=Read-OwnedInstalledState -App $app -Version $newSetup.version -Expected $verified.payload_manifest -GroupPath $groupPath -StartLeaf $startLeaf -Desktop $desktop -DesktopLeaf $desktopLeaf -RetainedAppFile '' -RetainedAppHash ''
    if((ConvertTo-Json -InputObject $second -Depth 8 -Compress) -cne (ConvertTo-Json -InputObject $secondAgain -Depth 8 -Compress)){throw 'Exact upgraded owned identity changed.'}
    Assert-Seeds $seedArray $ownedRoot $app
    Assert-OwnedRootFiles $ownedRoot $seedArray $app $secondAgain
    $uninstaller=Join-Path $app 'unins000.exe'
    $uninstallerRow=@($secondAgain.uninstaller_files|Where-Object {$_.path -ceq 'unins000.exe'})
    if($uninstallerRow.Count -ne 1 -or (Hash $uninstaller) -cne $uninstallerRow[0].sha256 -or
        (Get-AuthenticodeSignature -LiteralPath $uninstaller).Status -ne 'NotSigned'){throw 'Exact owned unsigned uninstaller not identified.'}
    $uninstallLog=Join-Path $fixture 'owned-upgrade-uninstall.log'
    if(Test-Path -LiteralPath $uninstallLog){throw 'Uninstall log name not fresh.'}
    Assert-CheckedG $ownership
    $exit=Invoke-Bounded $uninstaller @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART',"/LOG=$uninstallLog") 90
    if($exit -ne 0){throw ('Owned upgraded uninstaller failed: '+$exit+'. No manual delete.')}
    for($i=0;$i -lt 80 -and ((Test-Path -LiteralPath $uninstaller) -or (Test-Path -LiteralPath $startLink) -or (Test-Path -LiteralPath $desktopLink) -or @(Read-FaddaRegistration).Count);$i++){Start-Sleep -Milliseconds 250}
    Assert-CheckedG $ownership
    foreach($row in @($second.manifest)+@($second.uninstaller_files)){
        if(Test-Path -LiteralPath (Join-Path $app (([string]$row.path).Replace('/','\')))){throw 'Owned uninstaller left package or generated uninstaller file.'}
    }
    if((Test-Path -LiteralPath $startLink) -or (Test-Path -LiteralPath $desktopLink) -or @(Read-FaddaRegistration).Count){throw 'Owned uninstall left exact runner shortcut/product registration.'}
    Assert-Seeds $seedArray $ownedRoot $app
    Assert-OwnedRootFiles $ownedRoot $seedArray $app $null
    $uLog=Get-Item -LiteralPath $uninstallLog -Force
    if($uLog.PSIsContainer -or $uLog.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or $uLog.Length -le 0 -or $uLog.Length -gt 16MB -or (Split-Path -Parent $uLog.FullName) -ine $fixture){throw 'Missing exact owned uninstall log.'}
    Write-Host 'OWNED_NOTICE_UNINSTALL_ALL_27_PAYLOAD_FILES_LINKS_REGISTRATION_REMOVED_6_PREEXISTING_SIBLINGS_UNCHANGED'
    [ordered]@{
        status='owned_stage3_to_stage5_notice_install_upgrade_uninstall_pass_no_app_launch';same_implicit_app_id=$true
        first_version=$first.version;second_version=$second.version;first_source=$oldSetup.product_commit;second_source=$newSetup.product_commit
        first_language=$firstLanguage;second_language=$secondLanguage;first_installed=$first;second_installed=$second
        first_installed_notice_hash=$oldSetup.index_sha256;second_installed_notice_hash=$newSetup.index_sha256
        exact_old_new_original_license_count=25;exact_each_payload_count=27;distinct_installed_exe_and_index_replacement=$true
        exact_seed_hashes=@($seedArray|ForEach-Object {[ordered]@{name=$_.path.Substring($ownedRoot.Length+1);bytes=$_.bytes;sha256=$_.sha256}})
        exact_seed_count_before_first=6;retained_after_first=6;retained_after_upgrade=6;retained_after_uninstall=6
        seed_app_format_compatibility_verified=$false;actual_archive_or_quarantine_operation_tested=$false
        uninstalled_manifest_count=$second.manifest_count;uninstaller_files_removed=$second.uninstaller_files.Count;both_shortcuts_removed=$true;exact_registration_removed=$true
        exact_uninstall_log_sha256=(Hash $uninstallLog);owned_disk_number=$ownership.disk;owned_image_path=$ownership.image
        setup_launch_attempts=2;uninstaller_launch_attempted=$true;app_launch_attempted=$false;manual_delete_attempted=$false
        actual_visual_rtl_or_existing_real_user_preference_verified=$false
    }
}
$lifecycle=Invoke-OwnedNoticeLifecycle
if($lifecycle.status -cne 'owned_stage3_to_stage5_notice_install_upgrade_uninstall_pass_no_app_launch'){throw 'Owned lifecycle not accepted.'}
$installerReceipt.status='two_private_qa_language_probe_setups_executed_only_owned_fixture_then_exact_uninstall'
[ordered]@{
    schema_version=1;scope='exact_stage3_to_stage5_actual_notice_recipe_with_qa_language_log_owned_hosted_lifecycle_only'
    older_product_commit=$older;product_commit=$candidate;stage5_parent_commit=$stage5Parent;gate_commit=$gateHead;run_id=$env:GITHUB_RUN_ID;run_attempt=$env:GITHUB_RUN_ATTEMPT
    older_source_pins_verified=25;stage5_parent_source_pins_verified=26;current_source_pins_verified=30;lock_sha256=$lockHash
    older_pins=$oldPins;current_pins=$sourcePins;stage5_parent_pins=$stage5OriginalPins
    old_stage=[ordered]@{source_commit=$oldVerified.source_commit;native_sha256=$oldVerified.native_sha256;native_bytes=$oldAudit.native_bytes;index_sha256=$oldVerified.notice_index_sha256;compiler_receipt_sha256=$oldVerified.compiler_receipt_sha256;audit_receipt_sha256=$oldVerified.audit_receipt_sha256;manifest=$oldVerified.payload_manifest}
    new_stage=[ordered]@{source_commit=$verified.source_commit;native_sha256=$verified.native_sha256;native_bytes=$stageAudit.native_bytes;index_sha256=$verified.notice_index_sha256;compiler_receipt_sha256=$verified.compiler_receipt_sha256;audit_receipt_sha256=$verified.audit_receipt_sha256;manifest=$verified.payload_manifest}
    actual_tool_hashes_18_exact=$true;native_toolchain=$toolchainReceipt;older_dynamic_runtime=$oldRuntime;current_dynamic_runtime=$runtime
    actual_registry_count_each=12;exact_original_licenses_each=25;installer=$installerReceipt;localization=$localeReceipt;lifecycle=$lifecycle
    legacy_release_workflow_executed=$false;release_pipeline_hold=$true;actual_product_recipe_byte_identical=$false;qa_only_language_log_inverse_exact=$true
    exclusions=@('no Fadda app or engine launch; no actual user data or app-format state compatibility; no clean-client, visual RTL, signed mode, upload/release, legal completeness')
}|ConvertTo-Json -Depth 12 -Compress|Write-Output
Write-Output 'ACTUAL_PRIVATE_NOTICE_LIFECYCLE_GATE_PASS'
