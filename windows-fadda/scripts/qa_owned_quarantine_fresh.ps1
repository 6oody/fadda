# Fresh QA-only exact emitted test build before one approved owned G synthetic operation.
# Two exact named test invocations only, after actual no-run compile/artifact hash and fresh owned G checks.
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
$newer='130b9a5550c4ad5009d74eb629774e39a5ec1f21'
$branch='refs/heads/dot/fadda-stage7-owned-quarantine-undo-fresh-20261225'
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
{"path":"windows-fadda/scripts/qa_owned_quarantine_compat_fixture.rs","sha":"2e62216ee3c713fc1731fc5d6b5d3d2a4ced3cd8","mode":"100644","type":"blob"}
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
$fixture=Join-Path $runnerTemp ('fadda-quarantine-undo-fresh-build-'+$id)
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
$compiledBytes=[long]$info.Length
$compiledSourceSha=Hash $srcPath
$compiledMetadataSha=Hash $metadataPath
$compiledPackageId=$package[0].id
$actualArtifact=[ordered]@{package_id=$receipt.package_id;target_name=$receipt.target.name;kind=$receipt.target.kind;src_path=$srcPath;test_profile=$receipt.profile.test;fresh=$receipt.fresh;
    executable=$exe;filename_match_count=1;owned_target_root=$root;ordinary_ancestry_verified=$true;build_finished_success=$true}
function Assert-CompiledArtifact {
    Assert-PlainFile $exe
    Assert-PlainFile $dest
    if(-not $exe.StartsWith(([IO.Path]::GetFullPath($newTarget).TrimEnd('\')+'\'),[StringComparison]::OrdinalIgnoreCase) -or
        (Hash $exe) -cne $exeHash -or (Get-Item -LiteralPath $exe).Length -ne $compiledBytes -or
        (Hash $dest) -cne $compiledSourceSha -or (Hash $src) -cne $compiledSourceSha){throw 'Exact retained compiled binary/source changed. No execution.'}
    Assert-Inputs $false
}
Assert-CompiledArtifact
Write-Output 'EXACT_NO_RUN_ARTIFACT_HASH_BOUND_BEFORE_G_PROVISION'
function Require-OwnedG([object]$Ownership){
    Assert-PlainFile $Ownership.image
    if((Split-Path -Parent $Ownership.image) -ine $fixture){throw 'Owned image outside runner fixture.'}
    $im=Get-DiskImage -ImagePath $Ownership.image -ErrorAction Stop
    $disks=@($im|Get-Disk -ErrorAction Stop)
    if(-not $im.Attached -or $disks.Count -ne 1 -or $disks[0].Number -ne $Ownership.disk -or
        $disks[0].IsSystem -or $disks[0].IsBoot -or $disks[0].IsReadOnly -or $disks[0].IsOffline){throw 'Exact owned attached disk no longer verified.'}
    $parts=@(Get-Partition -DriveLetter G -ErrorAction Stop)
    $vols=@(Get-Volume -DriveLetter G -ErrorAction Stop)
    if($parts.Count -ne 1 -or $parts[0].DiskNumber -ne $Ownership.disk -or $parts[0].PartitionNumber -ne $Ownership.partition -or
        $vols.Count -ne 1 -or $vols[0].FileSystem -cne 'NTFS'){throw 'Exact owned G NTFS partition identity changed.'}
}
function New-OwnedG {
    if($env:SystemDrive -ieq 'G:' -or (Test-Path 'G:\') -or
        @(Get-PSDrive -Name G -ErrorAction SilentlyContinue).Count -or
        @([IO.DriveInfo]::GetDrives()|Where-Object {$_.Name -ieq 'G:\'}).Count -or
        @(Get-Partition -DriveLetter G -ErrorAction SilentlyContinue).Count){throw 'G not vacant. No alternate disk.'}
    $vhdx=Join-Path $fixture 'owned-quarantine-undo.vhdx'
    $diskScript=Join-Path $fixture 'owned-quarantine-vhdx.txt'
    if((Test-Path -LiteralPath $vhdx) -or (Test-Path -LiteralPath $diskScript)){throw 'Owned image or script name exists.'}
    @"
create vdisk file="$vhdx" maximum=1024 type=expandable
select vdisk file="$vhdx"
attach vdisk
"@|Set-Content -LiteralPath $diskScript -Encoding ascii
    & diskpart /s $diskScript|Out-Host
    if($LASTEXITCODE -ne 0){throw 'Exact fresh owned VHDX creation/attach failed.'}
    Assert-PlainFile $vhdx
    $im=Get-DiskImage -ImagePath $vhdx -ErrorAction Stop
    $disks=@($im|Get-Disk -ErrorAction Stop)
    if(-not $im.Attached -or $disks.Count -ne 1){throw 'Owned image does not identify exactly one attached disk.'}
    $disk=$disks[0]
    if($disk.IsBoot -or $disk.IsSystem -or $disk.IsReadOnly -or $disk.PartitionStyle -ne 'RAW'){throw 'No initialization unless exact fresh owned RAW image.'}
    $number=$disk.Number
    if($disk.IsOffline){Set-Disk -Number $number -IsOffline $false -ErrorAction Stop}
    $recheck=@((Get-DiskImage -ImagePath $vhdx -ErrorAction Stop)|Get-Disk -ErrorAction Stop)
    if($recheck.Count -ne 1 -or $recheck[0].Number -ne $number -or $recheck[0].IsSystem -or $recheck[0].IsBoot -or
        $recheck[0].PartitionStyle -ne 'RAW' -or $recheck[0].IsOffline -or $recheck[0].IsReadOnly){throw 'Owned RAW identity changed before init.'}
    Initialize-Disk -Number $number -PartitionStyle GPT -ErrorAction Stop|Out-Null
    $part=New-Partition -DiskNumber $number -UseMaximumSize -DriveLetter G -ErrorAction Stop
    $ownedAfter=@((Get-DiskImage -ImagePath $vhdx -ErrorAction Stop)|Get-Disk -ErrorAction Stop)
    $assigned=@(Get-Partition -DriveLetter G -ErrorAction Stop)
    if($ownedAfter.Count -ne 1 -or $ownedAfter[0].Number -ne $number -or $ownedAfter[0].IsSystem -or $ownedAfter[0].IsBoot -or
        $ownedAfter[0].IsReadOnly -or $ownedAfter[0].IsOffline -or $assigned.Count -ne 1 -or
        $part.DiskNumber -ne $number -or $assigned[0].DiskNumber -ne $number -or $assigned[0].PartitionNumber -ne $part.PartitionNumber){throw 'G partition identity changed before format.'}
    Format-Volume -Partition $part -FileSystem NTFS -NewFileSystemLabel 'FaddaQuarantineOwned' -Confirm:$false -ErrorAction Stop|Out-Null
    $owned=[ordered]@{image=$vhdx;disk=$number;partition=$part.PartitionNumber}
    Require-OwnedG $owned
    Write-Host "OWNED_QUARANTINE_NTFS_G disk=$number;partition=$($part.PartitionNumber)"
    $owned
}
$owned=New-OwnedG
Require-OwnedG $owned
$stateRoot='G:\FaddaQuarantineQa-'+$id
if($stateRoot -notmatch '\AG:\\FaddaQuarantineQa-[0-9a-f]{32}\z' -or (Test-Path -LiteralPath $stateRoot)){throw 'State root not fresh owned G.'}
[void](New-Item -ItemType Directory -Path $stateRoot)
[void](Get-PlainFolder $stateRoot)
$env:FADDA_QA_STATE_ROOT=$stateRoot
$receipts=[Collections.Generic.List[object]]::new()
function Invoke-ExactQuarantineTest([string]$Selector){
    if($Selector -cnotin @($manualSelector,$collisionSelector) -or @($receipts|Where-Object {$_.selector -ceq $Selector}).Count){throw 'Unexpected or repeated exact selector; no retry.'}
    Require-OwnedG $owned
    [void](Get-PlainFolder $stateRoot)
    Assert-CompiledArtifact
    $env:FADDA_QA_STATE_PHASE='newer'
    $startInfo=[Diagnostics.ProcessStartInfo]::new($exe)
    $startInfo.UseShellExecute=$false
    $startInfo.WorkingDirectory=$newRoot
    $startInfo.RedirectStandardOutput=$true
    $startInfo.RedirectStandardError=$true
    foreach($arg in @('--exact',$Selector,'--nocapture')){$startInfo.ArgumentList.Add($arg)}
    $child=[Diagnostics.Process]::Start($startInfo)
    if($null -eq $child){throw 'Exact direct compiled test child not started.'}
    try{
        $outTask=$child.StandardOutput.ReadToEndAsync()
        $errTask=$child.StandardError.ReadToEndAsync()
        if(-not $child.WaitForExit(90000)){
            try {if(-not $child.HasExited){$child.Kill()}}catch{Write-Warning 'Could not stop exact owned test child; disposable runner ending.'}
            throw 'Exact named direct test timed out; no retry.'
        }
        $stdout=$outTask.GetAwaiter().GetResult()
        $stderr=$errTask.GetAwaiter().GetResult()
        $code=$child.ExitCode
    }finally{$child.Dispose()}
    if($stdout.Length -gt 131072 -or $stderr.Length -gt 131072){throw 'Unexpected bounded synthetic test output.'}
    $log=@(($stdout -split '\r?\n')+($stderr -split '\r?\n'))
    $log|Out-Host
    $joined=$log -join ([string][char]10)
    if($code -ne 0 -or $joined -notmatch 'running 1 test' -or
        $joined -notmatch 'test result: ok\. 1 passed; 0 failed; 0 ignored'){throw ('Exact direct nonzero quarantine test failed: '+$Selector+'. No retry.')}
    Require-OwnedG $owned
    Assert-CompiledArtifact
    $receipts.Add([ordered]@{commit=$newer;package='fadda-exec';test_target=$testTarget;selector=$Selector;passed=1;failed=0;ignored=0;exit=$code;
        precompiled_binary_sha256=$exeHash;direct_child_bound_seconds=90;direct_exact_binary=$true})
    Write-Host ('EXACT_PRECOMPILED_QUARANTINE_TEST_PASS '+$Selector)
    [pscustomobject]@{lines=$log}
}
function Marker([object]$Log,[string]$Name,[string]$Pattern){
    $prefix=$Name+'='
    $lines=@($Log.lines|Where-Object {$_.Contains($prefix,[StringComparison]::Ordinal)})
    if($lines.Count -ne 1){throw ('Exact unique synthetic marker not found: '+$Name)}
    $line=[string]$lines[0]
    $i=$line.IndexOf($prefix,[StringComparison]::Ordinal)
    $value=$line.Substring($i+$prefix.Length).Trim()
    if($value -cnotmatch $Pattern){throw ('Exact synthetic marker malformed: '+$Name)}
    return $value
}
function AsciiHash([string]$Text){[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::ASCII.GetBytes($Text))).ToLowerInvariant()}
function Read-ExactQuarantineManifest([string]$Phase,[string]$Slot){
    Require-OwnedG $owned
    [void](Get-PlainFolder $stateRoot)
    if($Phase -cnotin @('success','collision') -or $Slot -cnotmatch '\Aq_[0-9]{1,40}\z'){throw 'Unexpected fixture manifest scope.'}
    $expectedFiles=@('work_cache/qa-disposable.bin','control/qa-control.txt','store-success/audit.jsonl',('store-success/quarantine/'+$Slot+'/origin.txt'))
    $expectedDirs=@('work_cache','control','store-success','store-success/quarantine',('store-success/quarantine/'+$Slot))
    if($Phase -ceq 'collision'){
        $expectedFiles+=@('work_collision/qa-occupied.bin','store-collision/quarantine/q_1/origin.txt','store-collision/quarantine/q_1/qa-occupied.bin')
        $expectedDirs+=@('work_collision','store-collision','store-collision/quarantine','store-collision/quarantine/q_1')
    }
    $all=@(Get-ChildItem -LiteralPath $stateRoot -Recurse -Force)
    if(@($all|Where-Object {$_.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)}).Count){throw 'Unexpected reparse in exact owned fixture.'}
    $dirs=@($all|Where-Object {$_.PSIsContainer}|ForEach-Object {$_.FullName.Substring($stateRoot.Length+1).Replace('\','/')})
    $files=@($all|Where-Object {-not $_.PSIsContainer})
    if($dirs.Count -ne $expectedDirs.Count -or @($dirs|Where-Object {$_ -cnotin $expectedDirs}).Count -or $files.Count -ne $expectedFiles.Count){throw 'Unexpected exact owned quarantine fixture inventory.'}
    foreach($rel in $expectedFiles){
        $path=Join-Path $stateRoot ($rel.Replace('/','\'))
        Assert-PlainFile $path
        $m=Get-Item -LiteralPath $path
        if($m.Length -gt 4096){throw 'Fixture exceeds bounded size.'}
        [ordered]@{path=$rel;bytes=$m.Length;sha256=(Hash $path)}
    }
}
function Assert-PriorImmutable([object[]]$Prior,[object[]]$Current){
    foreach($row in $Prior){
        $got=@($Current|Where-Object {$_.path -ceq $row.path})
        if($got.Count -ne 1 -or $got[0].bytes -ne $row.bytes -or $got[0].sha256 -cne $row.sha256){throw 'Exact previously accepted success fixture changed.'}
    }
}
if(@(Get-ChildItem -LiteralPath $stateRoot -Force).Count){throw 'Initial owned root not empty.'}
$manual=Invoke-ExactQuarantineTest $manualSelector
[void](Marker $manual 'FADDA_QUARANTINE_MANUAL' '\A1;LOGICAL_BYTES=24;SOURCE_ABSENT_BEFORE_UNDO=1;UNDO=1;PAYLOAD_ID_RETAINED=1;CONTROL_AUDIT_UNCHANGED=1\z')
$slot=Marker $manual 'FADDA_QUARANTINE_SLOT' '\Aq_[0-9]{1,40}\z'
$sourceId=Marker $manual 'FADDA_QUARANTINE_SOURCE_ID' '\A[0-9]+:[0-9]+:[0-9]+\z'
$payloadId=Marker $manual 'FADDA_QUARANTINE_PAYLOAD_ID' '\A[0-9]+:[0-9]+:[0-9]+\z'
$restoredId=Marker $manual 'FADDA_QUARANTINE_RESTORED_ID' '\A[0-9]+:[0-9]+:[0-9]+\z'
$controlId=Marker $manual 'FADDA_QUARANTINE_CONTROL_ID' '\A[0-9]+:[0-9]+:[0-9]+\z'
$originId=Marker $manual 'FADDA_QUARANTINE_ORIGIN_ID' '\A[0-9]+:[0-9]+:[0-9]+\z'
$auditId=Marker $manual 'FADDA_QUARANTINE_AUDIT_ID' '\A[0-9]+:[0-9]+:[0-9]+\z'
$sourceSha=Marker $manual 'FADDA_QUARANTINE_SOURCE_SHA' '\A[0-9a-f]{64}\z'
$controlSha=Marker $manual 'FADDA_QUARANTINE_CONTROL_SHA' '\A[0-9a-f]{64}\z'
$originSha=Marker $manual 'FADDA_QUARANTINE_ORIGIN_SHA' '\A[0-9a-f]{64}\z'
$auditSha=Marker $manual 'FADDA_QUARANTINE_AUDIT_SHA' '\A[0-9a-f]{64}\z'
$freeObserved=Marker $manual 'FADDA_QUARANTINE_G_FREE_OBSERVATIONS' '\A(?:true|false):(?:true|false)\z'
if($sourceId -ceq $payloadId -or $payloadId -cne $restoredId -or
    $sourceId.Split(':')[0] -cne $payloadId.Split(':')[0] -or $sourceSha -cne (AsciiHash 'Fadda QA reversible file') -or
    $controlSha -cne (AsciiHash 'Fadda QA untouched control')){throw 'Exact manual copy/Undo identity or source bytes not verified.'}
$success=@(Read-ExactQuarantineManifest success $slot)
if($success.Count -ne 4 -or $success[0].bytes -ne 24 -or $success[0].sha256 -cne $sourceSha -or
    $success[1].bytes -ne 26 -or $success[1].sha256 -cne $controlSha -or $success[2].sha256 -cne $auditSha -or
    $success[3].sha256 -cne $originSha){throw 'Independent successful exact synthetic fixture manifest mismatch.'}
$env:FADDA_QA_SUCCESS_SLOT=$slot
$env:FADDA_QA_SUCCESS_AUDIT_SHA=$auditSha
$env:FADDA_QA_SUCCESS_RESTORED_ID=$restoredId
$env:FADDA_QA_SUCCESS_CONTROL_ID=$controlId
$env:FADDA_QA_SUCCESS_ORIGIN_ID=$originId
$env:FADDA_QA_SUCCESS_AUDIT_ID=$auditId
if((Test-Path -LiteralPath (Join-Path $stateRoot 'store-collision')) -or (Test-Path -LiteralPath (Join-Path $stateRoot 'work_collision'))){throw 'Separate collision fixture not fresh.'}
$collision=Invoke-ExactQuarantineTest $collisionSelector
[void](Marker $collision 'FADDA_QUARANTINE_OCCUPIED' '\AALREADY_EXISTS;EXISTING_UNCHANGED=1;PAYLOAD_RETAINED=1;SUCCESS_UNCHANGED=1;SECOND_MOVE=0\z')
$existingSha=Marker $collision 'FADDA_COLLISION_EXISTING_SHA' '\A[0-9a-f]{64}\z'
$collisionPayloadSha=Marker $collision 'FADDA_COLLISION_PAYLOAD_SHA' '\A[0-9a-f]{64}\z'
$collisionOriginSha=Marker $collision 'FADDA_COLLISION_ORIGIN_SHA' '\A[0-9a-f]{64}\z'
$existingId=Marker $collision 'FADDA_COLLISION_EXISTING_ID' '\A[0-9]+:[0-9]+:[0-9]+\z'
$collisionPayloadId=Marker $collision 'FADDA_COLLISION_PAYLOAD_ID' '\A[0-9]+:[0-9]+:[0-9]+\z'
$collisionOriginId=Marker $collision 'FADDA_COLLISION_ORIGIN_ID' '\A[0-9]+:[0-9]+:[0-9]+\z'
if($existingSha -cne (AsciiHash 'occupied-origin') -or $collisionPayloadSha -cne (AsciiHash 'Fadda QA collision payload') -or
    $existingId -ceq $collisionPayloadId -or $existingId.Split(':')[0] -cne $collisionPayloadId.Split(':')[0]){throw 'Exact separate occupied bytes/identity mismatch.'}
$afterCollision=@(Read-ExactQuarantineManifest collision $slot)
Assert-PriorImmutable $success $afterCollision
if($afterCollision.Count -ne 7 -or $afterCollision[4].bytes -ne 15 -or $afterCollision[4].sha256 -cne $existingSha -or
    $afterCollision[5].sha256 -cne $collisionOriginSha -or $afterCollision[6].bytes -ne 26 -or $afterCollision[6].sha256 -cne $collisionPayloadSha -or
    (Test-Path -LiteralPath (Join-Path $stateRoot 'store-collision\audit.jsonl'))){throw 'Independent occupied original/payload/manifest evidence mismatch.'}
if($receipts.Count -ne 2){throw 'Expected exactly two nonzero test receipts.'}
Require-OwnedG $owned
$diskIdentity=$owned.disk;$partitionIdentity=$owned.partition
Dismount-DiskImage -ImagePath $owned.image -ErrorAction Stop|Out-Null
$detached=Get-DiskImage -ImagePath $owned.image -ErrorAction Stop
Assert-PlainFile $owned.image
if($detached.Attached -or (Test-Path 'G:\') -or @(Get-Partition -DriveLetter G -ErrorAction SilentlyContinue).Count){throw 'Exact owned image detach state or G vacancy not proven.'}
Assert-Inputs $false
[ordered]@{
    schema_version=1;scope='exact_stage7_owned_one_generated_ordinary_file_manual_quarantine_undo_and_separate_occupied_original_refusal_only'
    product_commit=$newer;gate_commit=$gateHead;run_id=$env:GITHUB_RUN_ID;run_attempt=$env:GITHUB_RUN_ATTEMPT;lock_sha256=$lockHash;rustc_verbose=$rust
    source_pins=$pins;fixture_pin=$fixtureSource;named_tests=$receipts.ToArray()
    compile_exit=0;compile_no_run_before_G=$true;actual_compiler_artifact=$actualArtifact;actual_test_binary_sha256=$exeHash;actual_test_binary_bytes=$compiledBytes;actual_compiled_source_sha256=$compiledSourceSha;cargo_metadata_sha256=$compiledMetadataSha
    actual_manual_quarantine_count=1;exact_source_logical_bytes=24;actual_success_undo_count=1;source_path_absent_before_undo=$true
    original_file_id=$sourceId;quarantined_copy_file_id=$payloadId;restored_file_id=$restoredId;source_original_id_preserved=$false;quarantine_payload_id_preserved_through_undo=$true
    control_file_id=$controlId;origin_manifest_file_id=$originId;audit_file_id=$auditId;source_sha256=$sourceSha;control_sha256=$controlSha;origin_manifest_sha256=$originSha;audit_sha256=$auditSha
    g_free_space_observation_presence=$freeObserved;causal_freed_space_claim=$false;manifest_only_slot_retained=$true;visibility_false_after_success=$true
    separate_collision_manual_slot=$true;actual_collision_undo_calls=1;collision_typed_already_exists=$true;collision_existing_sha256=$existingSha;collision_payload_sha256=$collisionPayloadSha;collision_origin_sha256=$collisionOriginSha
    collision_existing_file_id=$existingId;collision_payload_file_id=$collisionPayloadId;collision_origin_file_id=$collisionOriginId;collision_bytes_and_ids_unchanged=$true
    success_manifest=$success;post_collision_manifest=$afterCollision;success_bytes_and_ids_unchanged=$true
    one_owned_vhd_disk=$diskIdentity;owned_partition=$partitionIdentity;exact_owned_image_detached=$true;image_retained=$true;manual_delete_attempted=$false
    app_engine_launch_attempted=$false;safe_token_or_purge_attempted=$false;real_user_data=$false;global_race_or_rollback_safety_claim=$false;release_or_upload=$false
}|ConvertTo-Json -Depth 12 -Compress|Write-Output
Write-Output 'EXACT_OWNED_MANUAL_QUARANTINE_AND_UNDO_NO_REPLACEMENT_PASS'
