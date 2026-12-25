# Compile-only QA after exact import correction; never run its test executable.
# No G query, volume provisioning, state fixture, test execution, writer, app, or cleanup.
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
$newer='130b9a5550c4ad5009d74eb629774e39a5ec1f21'
$branch='refs/heads/dot/fadda-stage7-owned-quarantine-compile-receipt-20261225'
$lockBlob='f3fb8c045820e8485ea12449016668944ee365ef'
$lockHash='bfc0a214ce87156b8ed62822be1bb2c0140c389a9e68f39f3e4e1e083f9ca7e7'
if($env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_OS -cne 'Windows' -or $env:RUNNER_ARCH -cne 'X64' -or
    $env:QA_RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or
    $env:GITHUB_REF -cne $branch -or $env:GITHUB_SHA -notmatch '\A[0-9a-f]{40}\z' -or $env:GITHUB_RUN_ATTEMPT -cne '1' -or
    $env:GITHUB_RUN_ID -notmatch '\A[1-9][0-9]*\z'){throw 'Exact isolated hosted state format gate required.'}
if($env:FADDA_DATA_DIR -or $env:FADDA_QA_STATE_ROOT -or $env:FADDA_QA_STATE_PHASE){throw 'Unexpected state root override.'}
function Hash([string]$Path){(Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()}
function Get-PlainFolder([string]$Folder){
    $dir=Get-Item -LiteralPath $Folder -Force
    if($dir -isnot [IO.DirectoryInfo] -or $dir.FullName -notmatch '^[A-Za-z]:\\'){throw 'Expected ordinary local directory.'}
    $ancestor=$dir
    while($null -ne $ancestor){
        if($ancestor -isnot [IO.DirectoryInfo] -or $ancestor.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)){throw 'Expected ordinary non-reparse ancestry.'}
        $ancestor=$ancestor.Parent
    }
    $dir
}
function Assert-PlainFile([string]$Path){
    $file=Get-Item -LiteralPath $Path -Force
    if($file -isnot [IO.FileInfo] -or $file.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)){throw 'Expected exact ordinary file.'}
    [void](Get-PlainFolder (Split-Path -Parent $file.FullName))
}
$gate=(Get-PlainFolder (Join-Path $PSScriptRoot '..\..')).FullName
$newRoot=(Get-PlainFolder (Join-Path $gate '..\candidate\windows-fadda')).FullName
$gateHead=(& git -C $gate rev-parse HEAD|Out-String).Trim()
if($LASTEXITCODE -ne 0 -or $gateHead -cne $env:GITHUB_SHA -or $gateHead -ceq $newer){throw 'Wrong separate QA checkout.'}
$pins=@'
[
  {
    "path": "windows-fadda/crates/fadda-exec/src/lib.rs",
    "sha": "3462de4af5b0287022f68dc9a08432635e51d9b9"
  },
  {
    "path": "windows-fadda/crates/fadda-guard/src/lib.rs",
    "sha": "d1c4f72275b66d98fd2547eec5c0585efc06eeb7"
  },
  {
    "path": "windows-fadda/crates/fadda-core/src/write_guard.rs",
    "sha": "69892cc2917ffc48bf8b9e6ac51104f518b4772c"
  },
  {
    "path": "windows-fadda/crates/fadda-core/src/audit.rs",
    "sha": "e7cfe8313227a9ddb062e5d8cfcb6318a82134f9"
  },
  {
    "path": "windows-fadda/crates/fadda-core/src/storage.rs",
    "sha": "ec66cd30d1fe433a7e690985fd487c610be0804e"
  },
  {
    "path": "windows-fadda/crates/fadda-core/src/crypto.rs",
    "sha": "a5aa815dba39b49feef5675908a3bf187c7b2487"
  },
  {
    "path": "windows-fadda/crates/fadda-exec/Cargo.toml",
    "sha": "1c089becf5411e3374979e2e869fd5fed8c13364"
  },
  {
    "path": "windows-fadda/crates/fadda-guard/Cargo.toml",
    "sha": "94e4445927e2e41bf21796f158a6d82d85fa7e4a"
  },
  {
    "path": "windows-fadda/crates/fadda-core/Cargo.toml",
    "sha": "4dbc2052d356d960659c452b25d492c4de76c588"
  },
  {
    "path": "windows-fadda/Cargo.lock",
    "sha": "f3fb8c045820e8485ea12449016668944ee365ef"
  },
  {
    "path": "windows-fadda/crates/fadda-cli/src/main.rs",
    "sha": "45fd14eed4063b4aabb4ef61cd2ea0eac6cca20b"
  }
]
'@|ConvertFrom-Json
$fixtureSource=@'
{"path":"windows-fadda/scripts/qa_owned_quarantine_compat_fixture.rs","sha":"381238005516df4fa7144f4311c0695be8e6b742","mode":"100644","type":"blob"}
'@|ConvertFrom-Json
$testLeaf='qa_owned_quarantine_compat.rs'
$testTarget='qa_owned_quarantine_compat'
$manualSelector='stage7_manual_one_file_quarantine_then_undo_exact_bytes_identity'
$collisionSelector='stage7_undo_occupied_original_refuses_without_replacement'
if($pins.Count -ne 11){throw 'Exact quarantine source pin count changed.'}
function Assert-Inputs([bool]$Pristine){
    $head=(& git -C $newRoot rev-parse HEAD|Out-String).Trim()
    if($LASTEXITCODE -ne 0 -or $head -cne $newer){throw 'Wrong pinned product checkout.'}
    foreach($pin in $pins){
        $actual=(& git -C $newRoot rev-parse ('HEAD:'+$pin.path)|Out-String).Trim()
        if($LASTEXITCODE -ne 0 -or $actual -cne $pin.sha){throw ('Exact actual quarantine source pin differs: '+$pin.path)}
    }
    $actualLock=(& git -C $newRoot rev-parse HEAD:windows-fadda/Cargo.lock|Out-String).Trim()
    if($LASTEXITCODE -ne 0 -or $actualLock -cne $lockBlob -or (Hash (Join-Path $newRoot 'Cargo.lock')) -cne $lockHash){throw 'Exact locked dependency input changed.'}
    & git -C $newRoot diff --quiet HEAD --
    if($LASTEXITCODE -ne 0){throw 'Tracked product source changed.'}
    $status=@(& git -C $newRoot status --porcelain --untracked-files=all)
    if($LASTEXITCODE -ne 0){throw 'Cannot inspect exact product checkout status.'}
    if($Pristine -and $status.Count){throw 'Expected pristine product checkout before QA fixture copy.'}
    if(-not $Pristine -and ($status.Count -ne 1 -or $status[0] -cne ('?? windows-fadda/crates/fadda-exec/tests/'+$testLeaf))){throw 'Only one known ephemeral QA integration test allowed.'}
}
Assert-Inputs $true
$src=Join-Path $gate ($fixtureSource.path.Replace('/','\'))
Assert-PlainFile $src
$blob=(& git -C $gate rev-parse ('HEAD:'+$fixtureSource.path)|Out-String).Trim()
if($LASTEXITCODE -ne 0 -or $blob -cne $fixtureSource.sha){throw 'Exact QA fixture source pin changed.'}
$actual=(& git -C $gate hash-object ('--path='+$fixtureSource.path) -- $src|Out-String).Trim()
if($LASTEXITCODE -ne 0 -or $actual -cne $fixtureSource.sha){throw 'Actual QA source canonical bytes differ from pinned blob.'}
$dir=Join-Path $newRoot 'crates\fadda-exec\tests'
if(-not (Test-Path -LiteralPath $dir)){
    [void](Get-PlainFolder (Split-Path -Parent $dir))
    [void](New-Item -ItemType Directory -Path $dir)
}
[void](Get-PlainFolder $dir)
$dest=Join-Path $dir $testLeaf
if(Test-Path -LiteralPath $dest){throw 'Fresh ephemeral fixture name occupied.'}
[IO.File]::Copy($src,$dest,$false)
Assert-PlainFile $dest
if((Hash $dest) -cne (Hash $src)){throw 'Copied QA fixture bytes changed.'}
Assert-Inputs $false
$rust=(& rustc -vV|Out-String).Trim()
if($LASTEXITCODE -ne 0 -or $rust -notmatch '(?m)^rustc 1\.100\.1 \(20ddd0171 2026-11-25\)\r?$' -or
    ($rust-split '\r?\n') -cnotcontains 'host: x86_64-pc-windows-msvc'){throw 'Expected pinned official Rust x64.'}
$runnerTemp=(Get-PlainFolder $env:RUNNER_TEMP).FullName
$id=[guid]::NewGuid().ToString('N')
$fixture=Join-Path $runnerTemp ('fadda-quarantine-compile-only-'+$id)
if(Test-Path -LiteralPath $fixture){throw 'Fresh runner-only fixture name collision.'}
[void](New-Item -ItemType Directory -Path $fixture)
[void](Get-PlainFolder $fixture)
$newTarget=Join-Path $fixture 'newer-build'
$cargoHome=Join-Path $fixture 'cargo-home'
[void](New-Item -ItemType Directory -Path $cargoHome,$newTarget)
$env:CARGO_HOME=$cargoHome
Push-Location $newRoot
try {
    # Only official already-authorized locked dependency hydration. No product network or app code invoked.
    & cargo fetch --locked --target x86_64-pc-windows-msvc
    if($LASTEXITCODE -ne 0){throw 'Locked Cargo hydration failed.'}
}finally {Pop-Location}
$env:CARGO_NET_OFFLINE='true'


$env:CARGO_TARGET_DIR=$newTarget
Push-Location $newRoot
try{
    # Exact test target package and emitted compiler-artifact receipt, not a guessed directory.
    $manifest=Join-Path $newRoot 'crates\fadda-exec\Cargo.toml'
    Assert-PlainFile $manifest
    $metadataPath=Join-Path $fixture 'cargo-metadata.json'
    & cargo metadata --manifest-path $manifest --locked --offline --format-version 1 --filter-platform x86_64-pc-windows-msvc|Set-Content -LiteralPath $metadataPath -Encoding utf8NoBOM
    if($LASTEXITCODE -ne 0){throw 'Exact locked metadata failed before compile-only.'}
    Assert-PlainFile $metadataPath
    $meta=Get-Content -LiteralPath $metadataPath -Raw|ConvertFrom-Json
    $package=@($meta.packages|Where-Object {$_.name -ceq 'fadda-exec' -and $null -eq $_.source -and
        [IO.Path]::GetFullPath([string]$_.manifest_path) -ieq [IO.Path]::GetFullPath($manifest)})
    if($package.Count -ne 1){throw 'Actual exact local fadda-exec package identity unavailable.'}
    $argsList=@('test','--no-run','--locked','--offline','--target','x86_64-pc-windows-msvc','-p','fadda-exec','--test',$testTarget,'--message-format=json')
    $log=@(& cargo @argsList 2>&1|ForEach-Object {[string]$_})
    $code=$LASTEXITCODE
    $log|Where-Object {-not $_.StartsWith('{')}|Out-Host
}finally{Pop-Location}
$human=@($log|Where-Object {-not $_.StartsWith('{')})-join ([string][char]10)
if($code -ne 0 -or $human -match '(?m)^\s*running\s+[0-9]+\s+test' -or $human -match '(?m)^\s*test result:'){throw 'Compile-only no-run receipt not accepted; no execution or retry.'}
$msgs=@($log|Where-Object {$_.StartsWith('{')}|ForEach-Object {$_|ConvertFrom-Json})
$finished=@($msgs|Where-Object {$_.reason -ceq 'build-finished'})
if($finished.Count -ne 1 -or -not $finished[0].success){throw 'Actual successful build-finished receipt absent.'}
$artifact=@($msgs|Where-Object {$_.reason -ceq 'compiler-artifact' -and $_.package_id -ceq $package[0].id -and
    $_.target.name -ceq $testTarget -and $_.target.kind -contains 'test' -and $null -ne $_.executable})
if($artifact.Count -ne 1 -or -not $artifact[0].profile.test -or $artifact[0].fresh){throw 'Expected exact one fresh compiled integration-test artifact receipt.'}
$receipt=$artifact[0]
$srcPath=[IO.Path]::GetFullPath([string]$receipt.target.src_path)
$exactSource=[IO.Path]::GetFullPath($dest)
if($srcPath -ine $exactSource){throw 'Actual compiled integration source is not exact copied fixture.'}
Assert-PlainFile $srcPath
if((Hash $srcPath) -cne (Hash $src)){throw 'Actual compiled integration source bytes changed.'}
$exe=[IO.Path]::GetFullPath([string]$receipt.executable)
$root=[IO.Path]::GetFullPath($newTarget).TrimEnd('\')
[void](Get-PlainFolder $root)
if(-not $exe.StartsWith(($root+'\'),[StringComparison]::OrdinalIgnoreCase) -or
    [IO.Path]::GetFileName($exe) -cnotmatch '\Aqa_owned_quarantine_compat-[0-9a-f]+\.exe\z' -or
    @($receipt.filenames|Where-Object {[IO.Path]::GetFullPath([string]$_) -ieq $exe}).Count -ne 1){throw 'Actual artifact executable not exact ordinary owned-target file identity.'}
Assert-PlainFile $exe
$info=Get-Item -LiteralPath $exe -Force
if($info.Length -le 0 -or $info.FullName -ine $exe){throw 'Exact compiled test binary absent or empty.'}
$exeHash=Hash $exe
Write-Output ('EXACT_CARGO_INTEGRATION_ARTIFACT='+$receipt.target.name+';bytes='+$info.Length+';sha256='+$exeHash)
Assert-Inputs $false
if((Hash $dest) -cne (Hash $src) -or (Hash $exe) -cne $exeHash -or $env:FADDA_QA_STATE_ROOT -or $env:FADDA_QA_STATE_PHASE){throw 'Unexpected state fixture or source/output change.'}
[ordered]@{
    schema_version=2;scope='exact_stage7_quarantine_import_fix_compile_only_actual_cargo_artifact_identity_no_run_no_volume'
    product_commit=$newer;gate_commit=$gateHead;run_id=$env:GITHUB_RUN_ID;run_attempt=$env:GITHUB_RUN_ATTEMPT;lock_sha256=$lockHash;rustc_verbose=$rust
    source_pins=$pins;fixture_pin=$fixtureSource;prior_bad_fixture_blob='0fca5deb3d906d19b26f85133d9e6e16d2a673ff'
    correction_from='use fadda_core::{StorageRoot,write_guard};';correction_to='use fadda_core::{StorageRoot,storage::write_guard};'
    command=$argsList;compile_exit=$code;cargo_metadata_sha256=(Hash $metadataPath);actual_package_id=$package[0].id
    actual_compiler_artifact=[ordered]@{package_id=$receipt.package_id;target_name=$receipt.target.name;kind=$receipt.target.kind;src_path=$srcPath;test_profile=$receipt.profile.test;fresh=$receipt.fresh;
        executable=$exe;filename_match_count=1;owned_target_root=$root;ordinary_ancestry_verified=$true;build_finished_success=$true}
    exact_test_binary_sha256=$exeHash;exact_test_binary_bytes=$info.Length;actual_source_sha256=(Hash $srcPath)
    no_run_compile_pass=$true;named_tests_executed=0;test_binary_executed=$false;volume_or_G_probe_attempted=$false;state_fixture_created=$false
    quarantine_or_undo_called=$false;actual_product_behavior_verified=$false;manual_delete_attempted=$false;app_launch_attempted=$false;release_or_upload=$false
}|ConvertTo-Json -Depth 12 -Compress|Write-Output
Write-Output 'EXACT_QUARANTINE_TEST_CARGO_ARTIFACT_NO_RUN_COMPILE_ONLY_PASS'
