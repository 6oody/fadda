# QA-only old typed settings/archive creation -> new read-only state compatibility.
# Exactly six named tests; only one proven fresh G VHD, no app/restore/quarantine move/purge/cleanup.
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
$older='53d683f185eb03739a7ef2df80ceccc194eb2818'
$newer='902b60e35b92527d005969dfbaa72a2fd6d3a8fd'
$branch='refs/heads/dot/fadda-stage6-owned-state-format-20261225'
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
$oldRoot=(Get-PlainFolder (Join-Path $gate '..\older\windows-fadda')).FullName
$newRoot=(Get-PlainFolder (Join-Path $gate '..\candidate\windows-fadda')).FullName
$gateHead=(& git -C $gate rev-parse HEAD|Out-String).Trim()
if($LASTEXITCODE -ne 0 -or $gateHead -cne $env:GITHUB_SHA -or $gateHead -cin @($older,$newer)){throw 'Wrong separate QA checkout.'}
$pins=@'
[
  {
    "path": "windows-fadda/crates/fadda-core/src/types.rs",
    "sha": "876ecc5173f35acfd51fff3c24eb0804c5d5cd26"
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
    "path": "windows-fadda/crates/fadda-mover/src/backup.rs",
    "sha": "53c994b26055d09aa967fe724395546b8e5b767f"
  },
  {
    "path": "windows-fadda/crates/fadda-exec/src/lib.rs",
    "sha": "3462de4af5b0287022f68dc9a08432635e51d9b9"
  },
  {
    "path": "windows-fadda/crates/fadda-guard/src/lib.rs",
    "sha": "d1c4f72275b66d98fd2547eec5c0585efc06eeb7"
  },
  {
    "path": "windows-fadda/crates/fadda-core/src/audit.rs",
    "sha": "e7cfe8313227a9ddb062e5d8cfcb6318a82134f9"
  },
  {
    "path": "windows-fadda/crates/fadda-core/src/lib.rs",
    "sha": "f54a0c1ff77b4dd361c660779d03516068b9e4f8"
  },
  {
    "path": "windows-fadda/crates/fadda-core/src/write_guard.rs",
    "sha": "69892cc2917ffc48bf8b9e6ac51104f518b4772c"
  }
]
'@|ConvertFrom-Json
$fixtures=@'
[
  {
    "path": "windows-fadda/scripts/qa_state_format_fixtures/qa_state_compat_settings.rs",
    "blob": "29496ea8a3421341783635e261c8fd38dc021fa3",
    "crate": "fadda-core",
    "name": "qa_state_compat_settings",
    "old": "older_settings_four_typed_cases_and_fresh_save",
    "new": "newer_settings_reads_older_canonical_and_saved_bytes"
  },
  {
    "path": "windows-fadda/scripts/qa_state_format_fixtures/qa_state_compat_archive.rs",
    "blob": "34c8a4563c5e017a4463439706a5b5b3ae2858c0",
    "crate": "fadda-mover",
    "name": "qa_state_compat_archive",
    "old": "older_archive_creates_exact_two_file_v1",
    "new": "newer_archive_reads_older_header_list_and_bounded_members"
  },
  {
    "path": "windows-fadda/scripts/qa_state_format_fixtures/qa_state_compat_quarantine.rs",
    "blob": "64ca2a02bebff2fa19cbc49ad5a31f29abdb5af8",
    "crate": "fadda-exec",
    "name": "qa_state_compat_quarantine",
    "old": "older_quarantine_canonical_manual_slot_read_visibility",
    "new": "newer_quarantine_reads_older_manual_slot_without_writes"
  }
]
'@|ConvertFrom-Json
if($pins.Count -ne 9 -or $fixtures.Count -ne 3){throw 'Exact schema/source fixture pin count changed.'}
function Assert-Inputs([string]$Root,[string]$Commit,[bool]$Pristine){
    $head=(& git -C $Root rev-parse HEAD|Out-String).Trim()
    if($LASTEXITCODE -ne 0 -or $head -cne $Commit){throw 'Wrong pinned product checkout.'}
    foreach($pin in $pins){
        $actual=(& git -C $Root rev-parse ('HEAD:'+$pin.path)|Out-String).Trim()
        if($LASTEXITCODE -ne 0 -or $actual -cne $pin.sha){throw ('Actual exact persisted state source pin differs: '+$pin.path)}
    }
    $actualLock=(& git -C $Root rev-parse HEAD:windows-fadda/Cargo.lock|Out-String).Trim()
    if($LASTEXITCODE -ne 0 -or $actualLock -cne $lockBlob -or (Hash (Join-Path $Root 'Cargo.lock')) -cne $lockHash){throw 'Exact locked dependency input changed.'}
    & git -C $Root diff --quiet HEAD --
    if($LASTEXITCODE -ne 0){throw 'Tracked pristine product source changed.'}
    $status=@(& git -C $Root status --porcelain --untracked-files=all)
    if($LASTEXITCODE -ne 0){throw 'Cannot inspect exact product checkout status.'}
    if($Pristine -and $status.Count){throw 'Expected pristine product checkout before QA fixture copy.'}
    if(-not $Pristine){
        $expected=@($fixtures|ForEach-Object {'?? windows-fadda/crates/'+$_.crate+'/tests/'+$_.name+'.rs'})
        if($status.Count -ne 3 -or @($status|Where-Object {$_ -cnotin $expected}).Count){throw 'Only three known ephemeral QA integration tests allowed.'}
    }
}
Assert-Inputs $oldRoot $older $true
Assert-Inputs $newRoot $newer $true
foreach($row in $fixtures){
    $src=Join-Path $gate ($row.path.Replace('/','\'))
    Assert-PlainFile $src
    $blob=(& git -C $gate rev-parse ('HEAD:'+$row.path)|Out-String).Trim()
    if($LASTEXITCODE -ne 0 -or $blob -cne $row.blob){throw 'Exact QA fixture source pin changed.'}
    $actual=(& git -C $gate hash-object ('--path='+$row.path) -- $src|Out-String).Trim()
    if($LASTEXITCODE -ne 0 -or $actual -cne $row.blob){throw 'Actual QA fixture file bytes differ from pinned blob.'}
    foreach($root in @($oldRoot,$newRoot)){
        $dir=Join-Path $root ('crates\'+$row.crate+'\tests')
        if(-not (Test-Path -LiteralPath $dir)){
            [void](Get-PlainFolder (Split-Path -Parent $dir))
            [void](New-Item -ItemType Directory -Path $dir)
        }
        [void](Get-PlainFolder $dir)
        $dest=Join-Path $dir ($row.name+'.rs')
        if(Test-Path -LiteralPath $dest){throw 'Fresh ephemeral fixture name occupied.'}
        [IO.File]::Copy($src,$dest,$false)
        Assert-PlainFile $dest
        if((Hash $dest) -cne (Hash $src)){throw 'Copied QA fixture bytes changed.'}
    }
}
Assert-Inputs $oldRoot $older $false
Assert-Inputs $newRoot $newer $false
$rust=(& rustc -vV|Out-String).Trim()
if($LASTEXITCODE -ne 0 -or $rust -notmatch '(?m)^rustc 1\.100\.1 \(20ddd0171 2026-11-25\)\r?$' -or
    ($rust-split '\r?\n') -cnotcontains 'host: x86_64-pc-windows-msvc'){throw 'Expected pinned official Rust x64.'}
$runnerTemp=(Get-PlainFolder $env:RUNNER_TEMP).FullName
$id=[guid]::NewGuid().ToString('N')
$fixture=Join-Path $runnerTemp ('fadda-state-compat-build-'+$id)
if(Test-Path -LiteralPath $fixture){throw 'Fresh runner-only fixture name collision.'}
[void](New-Item -ItemType Directory -Path $fixture)
[void](Get-PlainFolder $fixture)
$oldTarget=Join-Path $fixture 'older-build'
$newTarget=Join-Path $fixture 'newer-build'
$cargoHome=Join-Path $fixture 'cargo-home'
[void](New-Item -ItemType Directory -Path $cargoHome,$oldTarget,$newTarget)
$env:CARGO_HOME=$cargoHome
Push-Location $newRoot
try {
    # Only official already-authorized locked dependency hydration. No product network or app code invoked.
    & cargo fetch --locked --target x86_64-pc-windows-msvc
    if($LASTEXITCODE -ne 0){throw 'Locked Cargo hydration failed.'}
}finally {Pop-Location}
$env:CARGO_NET_OFFLINE='true'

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
    $vhdx=Join-Path $fixture 'owned-state-compat.vhdx'
    $diskScript=Join-Path $fixture 'owned-state-vhdx.txt'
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
    Format-Volume -Partition $part -FileSystem NTFS -NewFileSystemLabel 'FaddaStateCompatOwned' -Confirm:$false -ErrorAction Stop|Out-Null
    $owned=[ordered]@{image=$vhdx;disk=$number;partition=$part.PartitionNumber}
    Require-OwnedG $owned
    Write-Host "OWNED_STATE_NTFS_G disk=$number;partition=$($part.PartitionNumber)"
    $owned
}
$owned=New-OwnedG
Require-OwnedG $owned
$stateRoot='G:\FaddaStateCompatQa-'+$id
if($stateRoot -notmatch '\AG:\\FaddaStateCompatQa-[0-9a-f]{32}\z' -or (Test-Path -LiteralPath $stateRoot)){throw 'State root not fresh owned G.'}
[void](New-Item -ItemType Directory -Path $stateRoot)
[void](New-Item -ItemType Directory -Path (Join-Path $stateRoot 'store'))
[void](Get-PlainFolder $stateRoot)
[void](Get-PlainFolder (Join-Path $stateRoot 'store'))
$env:FADDA_QA_STATE_ROOT=$stateRoot
$receipts=[Collections.Generic.List[object]]::new()
function Invoke-ExactStateTest([object]$Row,[string]$Phase){
    if($Phase -cnotin @('older','newer')){throw 'Unexpected exact test phase.'}
    Require-OwnedG $owned
    [void](Get-PlainFolder $stateRoot)
    $root=if($Phase -ceq 'older'){$oldRoot}else{$newRoot}
    $commit=if($Phase -ceq 'older'){$older}else{$newer}
    $targetDir=if($Phase -ceq 'older'){$oldTarget}else{$newTarget}
    $selector=if($Phase -ceq 'older'){$Row.old}else{$Row.new}
    Assert-Inputs $root $commit $false
    $src=Join-Path $gate ($Row.path.Replace('/','\'))
    $dest=Join-Path $root ('crates\'+$Row.crate+'\tests\'+$Row.name+'.rs')
    Assert-PlainFile $dest
    if((Hash $dest) -cne (Hash $src)){throw 'QA test file changed.'}
    $env:FADDA_QA_STATE_PHASE=$Phase
    $env:CARGO_TARGET_DIR=$targetDir
    Push-Location $root
    try {
        $argsList=@('test','--locked','--offline','--target','x86_64-pc-windows-msvc','-p',$Row.crate,'--test',$Row.name,$selector,'--','--exact','--nocapture')
        $log=@(& cargo @argsList 2>&1|ForEach-Object {[string]$_})
        $code=$LASTEXITCODE
        $log|Out-Host
    }finally{Pop-Location}
    $joined=$log -join ([string][char]10)
    if($code -ne 0 -or $joined -notmatch 'running 1 test' -or
        $joined -notmatch 'test result: ok\. 1 passed; 0 failed; 0 ignored'){throw ('Exact nonzero state test failed: '+$Phase+'/'+$selector)}
    Require-OwnedG $owned
    Assert-Inputs $root $commit $false
    $receipts.Add([ordered]@{phase=$Phase;commit=$commit;package=$Row.crate;test_target=$Row.name;selector=$selector;passed=1;failed=0;ignored=0;exit=$code})
    Write-Host ('EXACT_STATE_TEST_PASS '+$Phase+' '+$selector)
    # All output is the synthetic fixture's bounded markers or test log, no actual user data.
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
$oldSettings=Invoke-ExactStateTest $fixtures[0] older
foreach($label in @('DEFAULT','MINIMUM','MAXIMUM','MIXED')){
    $value=Marker $oldSettings ('FADDA_STATE_OLD_SETTINGS_'+$label+'_HEX') '\A(?:[0-9a-f]{2}){1,2048}\z'
    [Environment]::SetEnvironmentVariable(('FADDA_QA_SETTINGS_'+$label+'_HEX'),$value)
}
$env:FADDA_QA_SETTINGS_FILE_SHA=Marker $oldSettings 'FADDA_STATE_OLD_SETTINGS_FILE_SHA' '\A[0-9a-f]{64}\z'
[void](Marker $oldSettings 'FADDA_STATE_OLD_SETTINGS_CASES' '\A4\z')
$oldArchive=Invoke-ExactStateTest $fixtures[1] older
$meta=Marker $oldArchive 'FADDA_STATE_OLD_ARCHIVE_META' '\A[0-9]+:[0-9]+:[0-9a-f]{64}\z'
$parts=$meta.Split(':')
$env:FADDA_QA_ARCHIVE_CREATED=$parts[0];$env:FADDA_QA_ARCHIVE_BYTES=$parts[1];$env:FADDA_QA_ARCHIVE_SHA=$parts[2]
[void](Marker $oldArchive 'FADDA_STATE_OLD_ARCHIVE_CREATED_FILES' '\A2;LOGICAL_BYTES=15\z')
$oldQuarantine=Invoke-ExactStateTest $fixtures[2] older
$env:FADDA_QA_QUARANTINE_ORIGIN_SHA=Marker $oldQuarantine 'FADDA_STATE_OLD_QUARANTINE_ORIGIN_SHA' '\A[0-9a-f]{64}\z'
$env:FADDA_QA_QUARANTINE_PAYLOAD_SHA=Marker $oldQuarantine 'FADDA_STATE_OLD_QUARANTINE_PAYLOAD_SHA' '\A[0-9a-f]{64}\z'
[void](Marker $oldQuarantine 'FADDA_STATE_OLD_QUARANTINE_VISIBLE' '\A1;MANUAL_SLOT=1;MOVE=0\z')
function Read-ExactStateManifest {
    Require-OwnedG $owned
    [void](Get-PlainFolder $stateRoot)
    $expectedFiles=@('source/empty.bin','source/ملف.txt','store/backups/legacy.faddabak',
        'store/quarantine/q_1/origin.txt','store/quarantine/q_1/qa-cache.bin','store/settings.json')
    $expectedDirs=@('source','origin','store','store/backups','store/quarantine','store/quarantine/q_1')
    $all=@(Get-ChildItem -LiteralPath $stateRoot -Recurse -Force)
    if(@($all|Where-Object {$_.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)}).Count){throw 'Unexpected reparse in exact owned fixture.'}
    $dirs=@($all|Where-Object {$_.PSIsContainer}|ForEach-Object {$_.FullName.Substring($stateRoot.Length+1).Replace('\','/')})
    $files=@($all|Where-Object {-not $_.PSIsContainer})
    if($dirs.Count -ne 6 -or @($dirs|Where-Object {$_ -cnotin $expectedDirs}).Count -or $files.Count -ne 6){throw 'Unexpected state fixture inventory.'}
    foreach($rel in $expectedFiles){
        $path=Join-Path $stateRoot ($rel.Replace('/','\'))
        Assert-PlainFile $path
        $m=Get-Item -LiteralPath $path
        if($m.Length -gt 65536){throw 'Fixture exceeds fixed bounded size.'}
        [ordered]@{path=$rel;bytes=$m.Length;sha256=(Hash $path)}
    }
}
$before=@(Read-ExactStateManifest)
if($before.Count -ne 6 -or ($before|Where-Object {$_.path -ceq 'store/settings.json'}).sha256 -cne $env:FADDA_QA_SETTINGS_FILE_SHA -or
    ($before|Where-Object {$_.path -ceq 'store/backups/legacy.faddabak'}).sha256 -cne $env:FADDA_QA_ARCHIVE_SHA -or
    ($before|Where-Object {$_.path -ceq 'store/quarantine/q_1/origin.txt'}).sha256 -cne $env:FADDA_QA_QUARANTINE_ORIGIN_SHA -or
    ($before|Where-Object {$_.path -ceq 'store/quarantine/q_1/qa-cache.bin'}).sha256 -cne $env:FADDA_QA_QUARANTINE_PAYLOAD_SHA){throw 'Old actual state bytes not bound to fixture manifest.'}
function Assert-Immutable {
    $now=@(Read-ExactStateManifest)
    if((ConvertTo-Json -InputObject $now -Depth 6 -Compress) -cne (ConvertTo-Json -InputObject $before -Depth 6 -Compress)){throw 'Old actual fixture bytes or inventory changed during newest read.'}
    if((Test-Path -LiteralPath (Join-Path $stateRoot 'store\audit.jsonl')) -or (Test-Path -LiteralPath (Join-Path $stateRoot 'origin\qa-cache.bin'))){throw 'Unexpected actual audit/origin write.'}
}
$newSettings=Invoke-ExactStateTest $fixtures[0] newer
[void](Marker $newSettings 'FADDA_STATE_NEW_SETTINGS_CASES' '\A4;PERSISTED=1;UNCHANGED=1\z')
Assert-Immutable
$newArchive=Invoke-ExactStateTest $fixtures[1] newer
[void](Marker $newArchive 'FADDA_STATE_NEW_ARCHIVE_HEADER_LIST' '\A1;INDEPENDENT_MEMBERS=2;EOF=1;UNCHANGED=1;RESTORE=0\z')
Assert-Immutable
$newQuarantine=Invoke-ExactStateTest $fixtures[2] newer
[void](Marker $newQuarantine 'FADDA_STATE_NEW_QUARANTINE_VISIBLE' '\A1;UNCHANGED=1;UNDO=0;PURGE=0\z')
Assert-Immutable
if($receipts.Count -ne 6){throw 'Expected six exact nonzero test receipts.'}
$after=@(Read-ExactStateManifest)
# Detach only exact still-proven owned image. Retain all on-image files and the image; no manual delete.
Require-OwnedG $owned
$diskIdentity=$owned.disk;$partitionIdentity=$owned.partition
Dismount-DiskImage -ImagePath $owned.image -ErrorAction Stop|Out-Null
$detached=Get-DiskImage -ImagePath $owned.image -ErrorAction Stop
Assert-PlainFile $owned.image
if($detached.Attached -or (Test-Path 'G:\') -or @(Get-Partition -DriveLetter G -ErrorAction SilentlyContinue).Count){throw 'Exact owned image detach state or G vacancy not proven.'}
Assert-Inputs $oldRoot $older $false
Assert-Inputs $newRoot $newer $false
[ordered]@{
    schema_version=1;scope='actual_exact_stage3_to_stage6_owned_canonical_synthetic_state_format_read_compatibility_only'
    older_commit=$older;newer_commit=$newer;gate_commit=$gateHead;run_id=$env:GITHUB_RUN_ID;run_attempt=$env:GITHUB_RUN_ATTEMPT;lock_sha256=$lockHash;rustc_verbose=$rust
    exact_shared_state_source_pins=$pins;fixture_source_pins=$fixtures;named_tests=$receipts.ToArray()
    settings_pure_cases=4;old_settings_save=1;new_settings_file_read=1;settings_file_hash=$env:FADDA_QA_SETTINGS_FILE_SHA
    archive_actual_old_create_files=2;archive_old_logical_bytes=15;archive_current_header_list=1;independent_bounded_members=2;archive_sha256=$env:FADDA_QA_ARCHIVE_SHA
    archive_actual_restore_member_reader_tested=$false;actual_restore_called=$false
    quarantine_manual_canonical_slot=$true;old_and_new_actual_read_visibility=$true;quarantine_actual_old_writer_called=$false;quarantine_undo_or_purge_called=$false
    quarantine_origin_sha256=$env:FADDA_QA_QUARANTINE_ORIGIN_SHA;quarantine_payload_sha256=$env:FADDA_QA_QUARANTINE_PAYLOAD_SHA
    old_manifest=$before;new_read_manifest=$after;exact_current_read_bytes_immutable=$true;actual_origin_or_audit_written=$false
    one_owned_vhd_disk=$diskIdentity;owned_partition=$partitionIdentity;exact_owned_image_detached=$true;image_retained=$true;manual_delete_attempted=$false
    app_launch_attempted=$false;actual_app_effects_tested=$false;actual_restoration_or_cleanup_tested=$false;release_or_upload=$false
}|ConvertTo-Json -Depth 12 -Compress|Write-Output
Write-Output 'EXACT_OWNED_STATE_FORMAT_SIX_NONZERO_CASES_AND_DETACH_PASS'
