# QA-only old actual typed archive creation -> new actual owned restore and first-member collision refusal.
# Exactly three named tests; one proven fresh G VHD, no app/Engine/quarantine/migration/cleanup.
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
$older='53d683f185eb03739a7ef2df80ceccc194eb2818'
$newer='130b9a5550c4ad5009d74eb629774e39a5ec1f21'
$branch='refs/heads/dot/fadda-stage7-owned-archive-restore-20261225'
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
    "path": "windows-fadda/crates/fadda-mover/src/backup.rs",
    "older": "53c994b26055d09aa967fe724395546b8e5b767f",
    "newer": "53c994b26055d09aa967fe724395546b8e5b767f"
  },
  {
    "path": "windows-fadda/crates/fadda-core/src/crypto.rs",
    "older": "a5aa815dba39b49feef5675908a3bf187c7b2487",
    "newer": "a5aa815dba39b49feef5675908a3bf187c7b2487"
  },
  {
    "path": "windows-fadda/crates/fadda-core/src/storage.rs",
    "older": "ec66cd30d1fe433a7e690985fd487c610be0804e",
    "newer": "ec66cd30d1fe433a7e690985fd487c610be0804e"
  },
  {
    "path": "windows-fadda/crates/fadda-core/src/write_guard.rs",
    "older": "69892cc2917ffc48bf8b9e6ac51104f518b4772c",
    "newer": "69892cc2917ffc48bf8b9e6ac51104f518b4772c"
  },
  {
    "path": "windows-fadda/crates/fadda-mover/src/lib.rs",
    "older": "e37abf373c58e633ff28a06941f30f5e54532397",
    "newer": "b8074f500861f810d692b9232500ea3983ff2a4a"
  },
  {
    "path": "windows-fadda/crates/fadda-mover/Cargo.toml",
    "older": "e1b1bf3275316c6f9c760b465ff92f4fe23c428e",
    "newer": "e1b1bf3275316c6f9c760b465ff92f4fe23c428e"
  },
  {
    "path": "windows-fadda/crates/fadda-core/Cargo.toml",
    "older": "4dbc2052d356d960659c452b25d492c4de76c588",
    "newer": "4dbc2052d356d960659c452b25d492c4de76c588"
  },
  {
    "path": "windows-fadda/Cargo.lock",
    "older": "f3fb8c045820e8485ea12449016668944ee365ef",
    "newer": "f3fb8c045820e8485ea12449016668944ee365ef"
  }
]
'@|ConvertFrom-Json
$fixtureSource=@'
{"path":"windows-fadda/scripts/qa_archive_stage_compat_fixture.rs","sha":"393869214a90a5ab83b2fc183bc8246562c9ae3e","mode":"100644","type":"blob"}
'@|ConvertFrom-Json
$testLeaf='qa_archive_stage_compat.rs'
$testTarget='qa_archive_stage_compat'
$oldSelector='older_archive_creates_exact_two_file_restore_fixture'
$newSuccess='newer_archive_actual_restore_two_members_and_read_back'
$newCollision='newer_archive_first_member_occupied_refuses_without_replacement'
if($pins.Count -ne 8){throw 'Exact archive source pin count changed.'}
function Assert-Inputs([string]$Root,[string]$Commit,[bool]$Pristine){
    if($Commit -cnotin @($older,$newer)){throw 'Unknown exact product snapshot.'}
    $head=(& git -C $Root rev-parse HEAD|Out-String).Trim()
    if($LASTEXITCODE -ne 0 -or $head -cne $Commit){throw 'Wrong pinned product checkout.'}
    foreach($pin in $pins){
        $actual=(& git -C $Root rev-parse ('HEAD:'+$pin.path)|Out-String).Trim()
        $expected=if($Commit -ceq $older){$pin.older}else{$pin.newer}
        if($LASTEXITCODE -ne 0 -or $actual -cne $expected){throw ('Actual exact archive schema/source pin differs: '+$pin.path)}
    }
    $actualLock=(& git -C $Root rev-parse HEAD:windows-fadda/Cargo.lock|Out-String).Trim()
    if($LASTEXITCODE -ne 0 -or $actualLock -cne $lockBlob -or (Hash (Join-Path $Root 'Cargo.lock')) -cne $lockHash){throw 'Exact locked dependency input changed.'}
    & git -C $Root diff --quiet HEAD --
    if($LASTEXITCODE -ne 0){throw 'Tracked pristine product source changed.'}
    $status=@(& git -C $Root status --porcelain --untracked-files=all)
    if($LASTEXITCODE -ne 0){throw 'Cannot inspect exact product checkout status.'}
    if($Pristine -and $status.Count){throw 'Expected pristine product checkout before QA fixture copy.'}
    if(-not $Pristine -and ($status.Count -ne 1 -or $status[0] -cne ('?? windows-fadda/crates/fadda-mover/tests/'+$testLeaf))){throw 'Only the single known ephemeral QA integration-test path allowed.'}
}
Assert-Inputs $oldRoot $older $true
Assert-Inputs $newRoot $newer $true
$src=Join-Path $gate ($fixtureSource.path.Replace('/','\'))
Assert-PlainFile $src
$blob=(& git -C $gate rev-parse ('HEAD:'+$fixtureSource.path)|Out-String).Trim()
if($LASTEXITCODE -ne 0 -or $blob -cne $fixtureSource.sha){throw 'Exact QA fixture source pin changed.'}
$actual=(& git -C $gate hash-object ('--path='+$fixtureSource.path) -- $src|Out-String).Trim()
if($LASTEXITCODE -ne 0 -or $actual -cne $fixtureSource.sha){throw 'Actual QA source canonical bytes differ from pinned blob.'}
foreach($root in @($oldRoot,$newRoot)){
    $dir=Join-Path $root 'crates\fadda-mover\tests'
    [void](Get-PlainFolder $dir)
    $dest=Join-Path $dir $testLeaf
    if(Test-Path -LiteralPath $dest){throw 'Fresh ephemeral fixture name occupied.'}
    [IO.File]::Copy($src,$dest,$false)
    Assert-PlainFile $dest
    if((Hash $dest) -cne (Hash $src)){throw 'Copied QA fixture bytes changed.'}
}
Assert-Inputs $oldRoot $older $false
Assert-Inputs $newRoot $newer $false
$rust=(& rustc -vV|Out-String).Trim()
if($LASTEXITCODE -ne 0 -or $rust -notmatch '(?m)^rustc 1\.100\.1 \(20ddd0171 2026-11-25\)\r?$' -or
    ($rust-split '\r?\n') -cnotcontains 'host: x86_64-pc-windows-msvc'){throw 'Expected pinned official Rust x64.'}
$runnerTemp=(Get-PlainFolder $env:RUNNER_TEMP).FullName
$id=[guid]::NewGuid().ToString('N')
$fixture=Join-Path $runnerTemp ('fadda-archive-restore-build-'+$id)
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
    $vhdx=Join-Path $fixture 'owned-archive-restore.vhdx'
    $diskScript=Join-Path $fixture 'owned-archive-vhdx.txt'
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
    Format-Volume -Partition $part -FileSystem NTFS -NewFileSystemLabel 'FaddaArchiveRestoreOwned' -Confirm:$false -ErrorAction Stop|Out-Null
    $owned=[ordered]@{image=$vhdx;disk=$number;partition=$part.PartitionNumber}
    Require-OwnedG $owned
    Write-Host "OWNED_ARCHIVE_NTFS_G disk=$number;partition=$($part.PartitionNumber)"
    $owned
}
$owned=New-OwnedG
Require-OwnedG $owned
$stateRoot='G:\FaddaArchiveCompatQa-'+$id
if($stateRoot -notmatch '\AG:\\FaddaArchiveCompatQa-[0-9a-f]{32}\z' -or (Test-Path -LiteralPath $stateRoot)){throw 'State root not fresh owned G.'}
[void](New-Item -ItemType Directory -Path $stateRoot)
[void](New-Item -ItemType Directory -Path (Join-Path $stateRoot 'store'))
[void](Get-PlainFolder $stateRoot)
[void](Get-PlainFolder (Join-Path $stateRoot 'store'))
$env:FADDA_QA_STATE_ROOT=$stateRoot
$receipts=[Collections.Generic.List[object]]::new()
function Invoke-ExactArchiveTest([string]$Phase,[string]$Selector){
    if(($Phase -ceq 'older' -and $Selector -cne $oldSelector) -or
       ($Phase -ceq 'newer' -and $Selector -cnotin @($newSuccess,$newCollision)) -or
       $Phase -cnotin @('older','newer') -or @($receipts|Where-Object {$_.selector -ceq $Selector}).Count){throw 'Unexpected or repeated exact test selector; no retry.'}
    Require-OwnedG $owned
    [void](Get-PlainFolder $stateRoot)
    $root=if($Phase -ceq 'older'){$oldRoot}else{$newRoot}
    $commit=if($Phase -ceq 'older'){$older}else{$newer}
    $targetDir=if($Phase -ceq 'older'){$oldTarget}else{$newTarget}
    Assert-Inputs $root $commit $false
    $dest=Join-Path $root ('crates\fadda-mover\tests\'+$testLeaf)
    Assert-PlainFile $dest
    if((Hash $dest) -cne (Hash $src)){throw 'QA test file changed.'}
    $env:FADDA_QA_STATE_PHASE=$Phase
    $env:CARGO_TARGET_DIR=$targetDir
    Push-Location $root
    try {
        $argsList=@('test','--locked','--offline','--target','x86_64-pc-windows-msvc','-p','fadda-mover','--test',$testTarget,$Selector,'--','--exact','--nocapture')
        $log=@(& cargo @argsList 2>&1|ForEach-Object {[string]$_})
        $code=$LASTEXITCODE
        $log|Out-Host
    }finally{Pop-Location}
    $joined=$log -join ([string][char]10)
    if($code -ne 0 -or $joined -notmatch 'running 1 test' -or
        $joined -notmatch 'test result: ok\. 1 passed; 0 failed; 0 ignored'){throw ('Exact nonzero archive test failed: '+$Phase+'/'+$Selector+'. No retry.')}
    Require-OwnedG $owned
    Assert-Inputs $root $commit $false
    $receipts.Add([ordered]@{phase=$Phase;commit=$commit;package='fadda-mover';test_target=$testTarget;selector=$Selector;passed=1;failed=0;ignored=0;exit=$code})
    Write-Host ('EXACT_ARCHIVE_COMPAT_TEST_PASS '+$Phase+' '+$Selector)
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
function Read-ExactArchiveManifest([string]$Phase,[string]$CollisionFirst=''){
    Require-OwnedG $owned
    [void](Get-PlainFolder $stateRoot)
    if($Phase -cnotin @('older','success','collision')){throw 'Unexpected manifest phase.'}
    $expectedFiles=@('source/empty.bin','source/ملف.txt','store/backups/legacy.faddabak')
    $expectedDirs=@('source','store','store/backups')
    if($Phase -cin @('success','collision')){
        $expectedFiles+=@('restore-fresh/Selected/empty.bin','restore-fresh/Selected/ملف.txt')
        $expectedDirs+=@('restore-fresh','restore-fresh/Selected')
    }
    if($Phase -ceq 'collision'){
        if($CollisionFirst -cnotin @('Selected/empty.bin','Selected/ملف.txt')){throw 'Only actual first known archive member allowed.'}
        $expectedFiles+=('restore-collision/'+$CollisionFirst)
        $expectedDirs+=@('restore-collision','restore-collision/Selected')
    }
    $all=@(Get-ChildItem -LiteralPath $stateRoot -Recurse -Force)
    if(@($all|Where-Object {$_.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)}).Count){throw 'Unexpected reparse in owned fixture.'}
    $dirs=@($all|Where-Object {$_.PSIsContainer}|ForEach-Object {$_.FullName.Substring($stateRoot.Length+1).Replace('\','/')})
    $files=@($all|Where-Object {-not $_.PSIsContainer})
    if($dirs.Count -ne $expectedDirs.Count -or @($dirs|Where-Object {$_ -cnotin $expectedDirs}).Count -or $files.Count -ne $expectedFiles.Count){throw 'Unexpected exact owned archive fixture inventory.'}
    foreach($rel in $expectedFiles){
        $path=Join-Path $stateRoot ($rel.Replace('/','\'))
        Assert-PlainFile $path
        $m=Get-Item -LiteralPath $path
        if($m.Length -gt 65536){throw 'Fixture exceeds exact bounded size.'}
        [ordered]@{path=$rel;bytes=$m.Length;sha256=(Hash $path)}
    }
}
function Assert-PriorImmutable([object[]]$Prior,[object[]]$Current){
    foreach($row in $Prior){
        $got=@($Current|Where-Object {$_.path -ceq $row.path})
        if($got.Count -ne 1 -or $got[0].bytes -ne $row.bytes -or $got[0].sha256 -cne $row.sha256){throw 'Original archive/source or successful output changed.'}
    }
}
$old=Invoke-ExactArchiveTest older $oldSelector
$meta=Marker $old 'FADDA_ARCHIVE_OLDER_META' '\A[0-9]+:[0-9]+:[0-9a-f]{64}\z'
$parts=$meta.Split(':')
$env:FADDA_QA_ARCHIVE_CREATED=$parts[0];$env:FADDA_QA_ARCHIVE_BYTES=$parts[1];$env:FADDA_QA_ARCHIVE_SHA=$parts[2]
[void](Marker $old 'FADDA_ARCHIVE_OLDER_CREATE' '\A2;LOGICAL_BYTES=15;SOURCE_UNCHANGED=1\z')
$before=@(Read-ExactArchiveManifest older)
if($before.Count -ne 3 -or $before[0].bytes -ne 0 -or $before[0].sha256 -cne 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855' -or
    $before[1].bytes -ne 15 -or $before[1].sha256 -cne '24852fc3bd8b5f9bde13f7c3d856fd635130d19a14c14b49346ac35c191eac6b' -or
    $before[2].bytes -ne [long]$env:FADDA_QA_ARCHIVE_BYTES -or $before[2].sha256 -cne $env:FADDA_QA_ARCHIVE_SHA){throw 'Old actual archive/source fixture bytes not exact.'}
if((Test-Path -LiteralPath (Join-Path $stateRoot 'restore-fresh')) -or (Test-Path -LiteralPath (Join-Path $stateRoot 'restore-collision'))){throw 'Fresh disjoint restore target absent requirement failed.'}
$success=Invoke-ExactArchiveTest newer $newSuccess
[void](Marker $success 'FADDA_ARCHIVE_NEW_RESTORE' '\A2;LOGICAL_BYTES=15;INDEPENDENT_OUTPUT_READBACK=2;ORIGINALS_UNCHANGED=1\z')
$afterSuccess=@(Read-ExactArchiveManifest success)
Assert-PriorImmutable $before $afterSuccess
if($afterSuccess.Count -ne 5 -or $afterSuccess[3].bytes -ne $before[0].bytes -or $afterSuccess[3].sha256 -cne $before[0].sha256 -or
   $afterSuccess[4].bytes -ne $before[1].bytes -or $afterSuccess[4].sha256 -cne $before[1].sha256){throw 'Independent successful destination bytes mismatch.'}
if(Test-Path -LiteralPath (Join-Path $stateRoot 'restore-collision')){throw 'Separate collision root not fresh.'}
$collision=Invoke-ExactArchiveTest newer $newCollision
$first=Marker $collision 'FADDA_ARCHIVE_COLLISION_FIRST' '\ASelected/(?:empty\.bin|ملف\.txt)\z'
[void](Marker $collision 'FADDA_ARCHIVE_COLLISION' '\ADESTINATION_OCCUPIED;PREFIX_FILES=0;PREFIX_BYTES=0;SENTINEL_UNCHANGED=1;LATER_ABSENT=1\z')
$afterCollision=@(Read-ExactArchiveManifest collision $first)
Assert-PriorImmutable $before $afterCollision
Assert-PriorImmutable $afterSuccess $afterCollision
$sentinelHash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::ASCII.GetBytes('occupied'))).ToLowerInvariant()
if($afterCollision.Count -ne 6 -or $afterCollision[5].bytes -ne 8 -or $afterCollision[5].sha256 -cne $sentinelHash){throw 'Exact first collision sentinel bytes changed.'}
if($receipts.Count -ne 3){throw 'Expected exactly three nonzero test receipts.'}
Require-OwnedG $owned
$diskIdentity=$owned.disk;$partitionIdentity=$owned.partition
Dismount-DiskImage -ImagePath $owned.image -ErrorAction Stop|Out-Null
$detached=Get-DiskImage -ImagePath $owned.image -ErrorAction Stop
Assert-PlainFile $owned.image
if($detached.Attached -or (Test-Path 'G:\') -or @(Get-Partition -DriveLetter G -ErrorAction SilentlyContinue).Count){throw 'Exact owned image detach state or G vacancy not proven.'}
Assert-Inputs $oldRoot $older $false
Assert-Inputs $newRoot $newer $false
[ordered]@{
    schema_version=1;scope='exact_stage3_to_stage7_owned_two_file_actual_archive_restore_and_first_member_collision_refusal_only'
    older_commit=$older;newer_commit=$newer;gate_commit=$gateHead;run_id=$env:GITHUB_RUN_ID;run_attempt=$env:GITHUB_RUN_ATTEMPT;lock_sha256=$lockHash;rustc_verbose=$rust
    source_pins=$pins;fixture_pin=$fixtureSource;named_tests=$receipts.ToArray()
    actual_old_archive_created_files=2;actual_old_archive_logical_bytes=15;actual_old_archive_sha256=$env:FADDA_QA_ARCHIVE_SHA;actual_old_archive_bytes=[long]$env:FADDA_QA_ARCHIVE_BYTES
    admitted_exact_two_known_members_and_digests_eof_before_each_actual_restore=$true;actual_new_public_restore_calls=2
    actual_success_restored_files=2;actual_success_logical_bytes=15;actual_success_independent_output_readback=2;actual_success_fresh_disjoint_destination=$true
    collision_actual_first_member=$first;collision_typed_destination_occupied=$true;collision_written_prefix_files=0;collision_written_prefix_bytes=0;collision_typed_stop_evidence=$false
    collision_sentinel_sha256=$sentinelHash;collision_later_absent=$true;collision_existing_bytes_unchanged=$true
    pre_restore_manifest=$before;post_success_manifest=$afterSuccess;post_collision_manifest=$afterCollision;originals_and_successful_outputs_immutable=$true
    one_owned_vhd_disk=$diskIdentity;owned_partition=$partitionIdentity;exact_owned_image_detached=$true;image_retained=$true;manual_delete_attempted=$false
    app_launch_attempted=$false;real_user_data=$false;quarantine_undo_tested=$false;general_migration_or_recovery_parity=$false;release_or_upload=$false
}|ConvertTo-Json -Depth 12 -Compress|Write-Output
Write-Output 'EXACT_OWNED_ARCHIVE_RESTORE_AND_FIRST_MEMBER_COLLISION_PASS'
