# Actual production (not temporary QA row transformation) registry notice staging and compile.
# Verify private direct compile plus exact negative fixtures on owned copies only, no install/launch/upload/sign/release.
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
$candidate='3700f276491b9a7d2c8216636cf02c88d0331a48'
$stage5Parent='05d607210c3465e23e790e3af7b06f6ccce5018e'
$branch='refs/heads/dot/fadda-stage5-production-notice-private-20261225'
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
        # Compile direct actual product source; no transformed [Files] rows, no signing, no launch.
        $outDir=Join-Path $fixture 'actual-product-setup'
        [void](New-Item -ItemType Directory -Path $outDir)
        function CompilerArgs([object]$v,[string]$output) {
            @('/DFaddaHostedInternalQA=1',('/DFaddaNoticeRoot='+$v.payload_root),('/DFaddaBuildReceipt='+$v.compiler_receipt),
                ('/DFaddaBuildReceiptSHA256='+$v.compiler_receipt_sha256),('/DFaddaSourceExe='+$v.native_path),('/O'+$output),$installerTemplate)
        }
        $posArgs=@(CompilerArgs $verified $outDir)
        $setupLog=@(& $iscc @posArgs 2>&1 | ForEach-Object {[string]$_})
        $setupExit=$LASTEXITCODE
        $setupLog | Where-Object {$_ -notmatch '(?i)\A\s*Licensee name:'}|Write-Output
        if($setupExit -ne 0){throw 'Actual hash-bound production installer compile failed.'}
        $warnings=@($setupLog|Where-Object {$_ -match '(?i)^\s*Warning:'})
        $localeReceipt.compiler_warnings=$warnings.Count
        $arPath=Join-Path $compilerDir.FullName 'Languages\Arabic.isl'
        $enPath=Join-Path $compilerDir.FullName 'Default.isl'
        $localeReceipt.compiler_read_arabic=@($setupLog|Where-Object {$_ -match ('(?i)^\s*Reading file:\s*'+[regex]::Escape($arPath)+'\s*$')}).Count -ge 1
        $localeReceipt.compiler_read_english=@($setupLog|Where-Object {$_ -match ('(?i)^\s*Reading file:\s*'+[regex]::Escape($enPath)+'\s*$')}).Count -ge 1
        if($warnings.Count -ne 0 -or -not $localeReceipt.compiler_read_arabic -or -not $localeReceipt.compiler_read_english){throw 'Both actual official locale inputs and zero warnings required.'}
        $compressed=@($setupLog|Where-Object {$_ -match '^\s*(?:Compressing|Storing):\s*'})
        $compressedRel=[Collections.Generic.List[string]]::new()
        foreach($row in $verified.payload_manifest) {
            $expectedPath=Join-Path $verified.payload_root ($row.path.Replace('/','\'))
            $hits=@($compressed|Where-Object {$_ -match ('(?i)^\s*(?:Compressing|Storing):\s*'+[regex]::Escape($expectedPath)+'(?:\s+\(.*\))?\s*$')})
            if($hits.Count -ne 1){throw ('Actual compiler input did not prove exactly one known staged payload file: '+$row.path)}
            $compressedRel.Add([string]$row.path)
        }
        if($compressed.Count -ne 27 -or $compressedRel.Count -ne 27){throw 'Actual compiler compression log differs from expected 27 staged payload files.'}
        $setups=@(Get-ChildItem -LiteralPath $outDir -File)
        if($setups.Count -ne 1 -or $setups[0].Name -cne 'Fadda-Setup-2.0.0-x64os-UNSIGNED.exe' -or
            (Get-AuthenticodeSignature -LiteralPath $setups[0].FullName).Status -ne 'NotSigned'){throw 'Expected one unsigned private staged product setup.'}
        $desc=[Diagnostics.FileVersionInfo]::GetVersionInfo($setups[0].FullName).FileDescription.TrimEnd(' ')
        if($desc -cne 'Fadda Setup (Internal QA)'){throw 'Expected internal QA metadata.'}
        $installerReceipt.status='actual_product_notice_files_hash_bound_private_unsigned_not_launched'
        $installerReceipt.unsigned_exe_sha256=Hash $setups[0].FullName
        $installerReceipt.unsigned_exe_bytes=$setups[0].Length
        $installerReceipt['exact_compressed_payload_paths']=$compressedRel.ToArray()
        $installerReceipt['actual_product_recipe_transformed']=$false
        Write-Output 'ACTUAL_PRODUCT_NOTICE_COMPILER_27_OF_27_PASS'

        # Inert negative copies: copy only explicitly audited stage files, never alter original or launch anything.
        function NegativeCopy([string]$Case,[string]$MissingOrWrong,[string]$Kind) {
            $w=Join-Path $fixture ('negative-'+$Case)
            $sroot=Join-Path $w 'stage';$pay=Join-Path $sroot 'payload';$aud=Join-Path $sroot 'audit'
            [void](New-Item -ItemType Directory -Path $w)
            [void](New-Item -ItemType Directory -Path $sroot)
            [void](New-Item -ItemType Directory -Path $pay,$aud)
            foreach($entry in $verified.payload_manifest) {
                $rel=$entry.path
                $dst=Join-Path $pay ($rel.Replace('/','\'))
                $parent=Split-Path -Parent $dst
                if(-not (Test-Path -LiteralPath $parent)){[void](New-Item -ItemType Directory -Path $parent -Force)}
                if($rel -ceq $MissingOrWrong -and $Kind -ceq 'missing'){continue}
                if($rel -ceq $MissingOrWrong -and $Kind -ceq 'wrong-text'){
                    [IO.File]::WriteAllText($dst,'Synthetic QA mismatch only; not an original notice.',[Text.UTF8Encoding]::new($false))
                    continue
                }
                $src=Join-Path $verified.payload_root ($rel.Replace('/','\'))
                if((Hash $src) -cne $entry.sha256){throw 'Original accepted payload changed before negative copy.'}
                Copy-Item -LiteralPath $src -Destination $dst
                if($rel -ceq $MissingOrWrong -and $Kind -ceq 'wrong-native'){
                    # Only owned synthetic negative copy; preserve PE shape, change one already bounded header timestamp byte.
                    $copy=[IO.File]::ReadAllBytes($dst)
                    $offset=[BitConverter]::ToUInt32($copy,0x3c)
                    if($offset -gt ($copy.Length-12)){throw 'Expected bounded owned copied PE.'}
                    $copy[$offset+8]=$copy[$offset+8] -bxor 1
                    [IO.File]::WriteAllBytes($dst,$copy)
                    if((Hash $dst) -ceq $entry.sha256){throw 'Synthetic native hash did not change.'}
                }
            }
            $sourceAudit=Split-Path -Parent $verified.audit_receipt
            foreach($name in @('native-stage.json','compiler-pins.ini','metadata.json','dependency-tree.txt','build.jsonl','build-verbose.txt')){
                Copy-Item -LiteralPath (Join-Path $sourceAudit $name) -Destination (Join-Path $aud $name)
            }
            if($Kind -ceq 'wrong-receipt'){
                [IO.File]::AppendAllText((Join-Path $aud 'compiler-pins.ini'),'; synthetic QA mismatch only'+[Environment]::NewLine,[Text.UTF8Encoding]::new($false))
            }
            if($Kind -ceq 'extra'){
                [IO.File]::WriteAllText((Join-Path $pay 'synthetic-extra.txt'),'Synthetic extra file not in explicit product payload.',[Text.UTF8Encoding]::new($false))
            }
            [pscustomobject]@{work=$w;payload_root=$pay;native_path=(Join-Path $pay 'fadda.exe');compiler_receipt=(Join-Path $aud 'compiler-pins.ini');compiler_receipt_sha256=$verified.compiler_receipt_sha256}
        }

        $negRows=[Collections.Generic.List[object]]::new()
        $cases=@(
            [ordered]@{name='missing-original-license';path='licenses/unicode-ident-1.0.27/LICENSE-UNICODE';kind='missing';verifyError='Exact 27-file payload';compileError='does not exist';compile=$true},
            [ordered]@{name='tampered-original-license';path='licenses/proc-macro2-1.0.107/LICENSE-MIT';kind='wrong-text';verifyError='Pinned original license mismatch';compileError='The hash of the file is incorrect';compile=$true},
            [ordered]@{name='mismatched-native-bytes';path='fadda.exe';kind='wrong-native';verifyError='Exact stage manifest verification failed';compileError='The hash of the file is incorrect';compile=$true},
            [ordered]@{name='mismatched-notice-index';path='THIRD_PARTY_NOTICES.txt';kind='wrong-text';verifyError='Exact stage manifest verification failed';compileError='The hash of the file is incorrect';compile=$true},
            [ordered]@{name='tampered-build-receipt';path='';kind='wrong-receipt';verifyError='Compiler build receipt differs';compileError='Fadda build receipt SHA-256 mismatch';compile=$true},
            [ordered]@{name='extra-unexpected-stage-file';path='';kind='extra';verifyError='Unexpected payload file';compileError='';compile=$false}
        )
        foreach($case in $cases) {
            $copy=NegativeCopy $case.name $case.path $case.kind
            $rejected=$false;$reason=$null
            try { $unexpected=& $stageScript -Mode Verify -WorkRoot $copy.work }
            catch { $reason=$_.Exception.Message; $rejected=$reason.Contains($case.verifyError,[StringComparison]::Ordinal) }
            if(-not $rejected){throw ('Actual product Verify did not reject exact expected negative: '+$case.name+' '+$reason)}
            $neg=[ordered]@{case=$case.name;stage_verify_rejected=$true;verified_failure=$reason;compiler_attempted=$false;compiler_rejected=$null;compiler_exit=$null;compiler_error_matched=$null;output_file_count=$null}
            if($case.compile){
                $out=Join-Path $fixture ('output-negative-'+$case.name)
                [void](New-Item -ItemType Directory -Path $out)
                $negativeArgs=@(CompilerArgs $copy $out)
                $log=@(& $iscc @negativeArgs 2>&1|ForEach-Object {[string]$_})
                $exit=$LASTEXITCODE
                $neg.compiler_attempted=$true;$neg.compiler_exit=$exit;$neg.compiler_rejected=($exit -ne 0)
                $neg.compiler_error_matched=(@($log|Where-Object {$_ -match [regex]::Escape($case.compileError)}).Count -gt 0)
                $neg.output_file_count=@(Get-ChildItem -LiteralPath $out -File).Count
                if($exit -eq 0 -or -not $neg.compiler_error_matched -or $neg.output_file_count -ne 0){
                    $log | Where-Object {$_ -notmatch '(?i)\A\s*Licensee name:'}|Write-Output
                    throw ('Actual compiler failed to reject exact expected negative safely: '+$case.name)
                }
                if($case.path -and -not (@($log|Where-Object {$_ -match [regex]::Escape(($case.path.Replace('/','\')))}).Count)){throw 'Negative compiler log did not name exact synthetic payload path.'}
            }
            $negRows.Add($neg)
            Write-Output ('ACTUAL_NOTICE_NEGATIVE_PASS='+$case.name)
        }
        # Missing required production staging defines must fail before any package is emitted.
        $missingOut=Join-Path $fixture 'output-negative-missing-defines'
        [void](New-Item -ItemType Directory -Path $missingOut)
        $missingLog=@(& $iscc '/DFaddaHostedInternalQA=1' "/O$missingOut" $installerTemplate 2>&1|ForEach-Object {[string]$_})
        $missingExit=$LASTEXITCODE
        $missingMatched=@($missingLog|Where-Object {$_ -match 'Required FaddaNoticeRoot'}).Count -gt 0
        $missingCount=@(Get-ChildItem -LiteralPath $missingOut -File).Count
        if($missingExit -eq 0 -or -not $missingMatched -or $missingCount -ne 0){throw 'Actual production installer did not fail closed without staging definition.'}
        $negRows.Add([ordered]@{case='missing-mandatory-stage-defines';stage_verify_rejected=$null;compiler_attempted=$true;compiler_rejected=$true;compiler_exit=$missingExit;compiler_error_matched=$true;output_file_count=$missingCount})
        Write-Output 'ACTUAL_NOTICE_NEGATIVE_PASS=missing-mandatory-stage-defines'
        if($negRows.Count -ne 7){throw 'Expected seven distinct actual negative receipts.'}
        # Recheck original accepted stage and compiler inputs after all owned-negative copies.
        $post=& $stageScript -Mode Verify -WorkRoot $stageWork
        if($post.native_sha256 -cne $verified.native_sha256 -or $post.compiler_receipt_sha256 -cne $verified.compiler_receipt_sha256 -or
            (Hash $setups[0].FullName) -cne $installerReceipt.unsigned_exe_sha256 -or (Hash $installerTemplate) -cne $installerHash){throw 'Accepted product source/stage/setup changed.'}
        Assert-OfficialLocaleInputs $compilerDir.FullName
        if((Hash $iscc) -cne $installerReceipt.compiler_sha256 -or @($installerReceipt.compiler_inputs|Where-Object {(Hash $_.path) -cne $_.sha256}).Count){throw 'Compiler input changed.'}
        $localeReceipt.post_compile_inputs_unchanged=$true
    }
}
if($installerReceipt.status -cne 'actual_product_notice_files_hash_bound_private_unsigned_not_launched' -or -not $localeReceipt.post_compile_inputs_unchanged){throw 'Actual product package not accepted.'}
[ordered]@{
    schema_version=1;scope='actual_production_notice_stage_and_hash_bound_unsigned_installer_private_compile_plus_owned_negative_fixtures_only'
    product_commit=$head;gate_commit=$gateHead;run_id=$env:GITHUB_RUN_ID;run_attempt=$env:GITHUB_RUN_ATTEMPT;source_pins=$sourcePins
    stage5_parent_commit=$stage5Parent;stage5_parent_source_pins=$stage5OriginalPins;stage5_original_pins_verified_26=$true;current_source_pins_verified_30=$true;exact_notice_source_only_paths=$noticeChanges;legacy_notice_build_compile_retargeted=$false;release_pipeline_hold=$true
    lock_blob=$lockBlob;lock_sha256=$lockHash;target=$target;rustc_verbose=$rust;cargo_version=$cargo
    native_build_toolchain=$toolchainReceipt;prior_tool_library_hashes_18_exact=$true;native_pe=$nativePe;direct_runtime_dlls=$runtime;explicit_crt_static=$false
    product_stage=$verified;product_stage_audit=$stageAudit;actual_stage_build_and_verify=$true;prior_exact_25_original_license_files=$true
    actual_installer=$installerReceipt;localization=$localeReceipt;negative_receipts=$negRows.ToArray()
    original_accepted_stage_unchanged_after_negatives=$true;production_workflow_triggers_unchanged=$true;production_artifact_upload_scope_unchanged=$true;legacy_release_workflow_executed=$false
    exclusions=@('actual install or uninstall, loader, clean clients, Arabic visual RTL, signed release, production artifact upload, legal completeness')
}|ConvertTo-Json -Depth 12 -Compress|Write-Output
Write-Output 'ACTUAL_PRODUCTION_NOTICE_PACKAGING_AND_NEGATIVE_GATES_PASS'
