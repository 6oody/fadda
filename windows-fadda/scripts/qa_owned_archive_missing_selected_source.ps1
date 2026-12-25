# Exact Stage13 negative-only Archive source preflight fixture.
# Precompile one exact test artifact before provisioning only the fresh owned G image.
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
$newer='33a0f00f7e4e59af87daa199d82cafaa2e30c2a9'
$branch='refs/heads/dot/fadda-stage13-archive-missing-selected-source-20261226'
$lockBlob='f3fb8c045820e8485ea12449016668944ee365ef'
$lockHash='bfc0a214ce87156b8ed62822be1bb2c0140c389a9e68f39f3e4e1e083f9ca7e7'
if($env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_OS -cne 'Windows' -or $env:RUNNER_ARCH -cne 'X64' -or
    $env:QA_RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or
    $env:GITHUB_REF -cne $branch -or $env:GITHUB_SHA -notmatch '\A[0-9a-f]{40}\z' -or $env:GITHUB_RUN_ATTEMPT -cne '1' -or
    $env:GITHUB_RUN_ID -notmatch '\A[1-9][0-9]*\z'){throw 'Exact isolated hosted Archive refusal gate required.'}
if($env:FADDA_DATA_DIR -or $env:FADDA_CAPTURE_DIR -or $env:FADDA_CAPTURE_DEMO -or
    $env:FADDA_QA_ARCHIVE_ROOT -or $env:FADDA_QA_ARCHIVE_PHASE){throw 'Unexpected existing data/capture/fixture override.'}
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
[{"path":"windows-fadda/crates/fadda-mover/src/backup.rs","sha":"beefa729491d2b3ec54032d30bf6f5d890c6f208"},{"path":"windows-fadda/crates/fadda-mover/src/lib.rs","sha":"b8074f500861f810d692b9232500ea3983ff2a4a"},{"path":"windows-fadda/crates/fadda-mover/Cargo.toml","sha":"e1b1bf3275316c6f9c760b465ff92f4fe23c428e"},{"path":"windows-fadda/crates/fadda-core/src/crypto.rs","sha":"a5aa815dba39b49feef5675908a3bf187c7b2487"},{"path":"windows-fadda/crates/fadda-core/src/storage.rs","sha":"ec66cd30d1fe433a7e690985fd487c610be0804e"},{"path":"windows-fadda/crates/fadda-core/src/write_guard.rs","sha":"b74af6de29b4a01316785960a5d30056807db1ac"},{"path":"windows-fadda/crates/fadda-core/Cargo.toml","sha":"4dbc2052d356d960659c452b25d492c4de76c588"},{"path":"windows-fadda/Cargo.lock","sha":"f3fb8c045820e8485ea12449016668944ee365ef"},{"path":"windows-fadda/Cargo.toml","sha":"1af92a2bbffc3813c2d5ef1ecd8e770234261f8e"}]
'@|ConvertFrom-Json
$fixtureSource=@'
{"path":"windows-fadda/scripts/qa_archive_missing_selected_source_fixture.rs","sha":"248fe1862001a1112d70f0c779071478332ef3e8"}
'@|ConvertFrom-Json
$testLeaf='qa_archive_missing_selected_source.rs'
$testTarget='qa_archive_missing_selected_source'
$selector='stage13_archive_missing_selected_source_refuses_before_stage'
function Assert-Inputs([bool]$Pristine){
    $head=(& git -C $newRoot rev-parse HEAD|Out-String).Trim()
    if($LASTEXITCODE -ne 0 -or $head -cne $newer){throw 'Wrong pinned product checkout.'}
    foreach($pin in $pins){
        $actual=(& git -C $newRoot rev-parse ('HEAD:'+$pin.path)|Out-String).Trim()
        if($LASTEXITCODE -ne 0 -or $actual -cne $pin.sha){throw ('Exact Archive candidate source pin differs: '+$pin.path)}
    }
    $actualLock=(& git -C $newRoot rev-parse HEAD:windows-fadda/Cargo.lock|Out-String).Trim()
    if($LASTEXITCODE -ne 0 -or $actualLock -cne $lockBlob -or (Hash (Join-Path $newRoot 'Cargo.lock')) -cne $lockHash){throw 'Exact locked dependency input changed.'}
    & git -C $newRoot diff --quiet HEAD --
    if($LASTEXITCODE -ne 0){throw 'Tracked product source changed.'}
    $status=@(& git -C $newRoot status --porcelain --untracked-files=all)
    if($LASTEXITCODE -ne 0){throw 'Cannot inspect exact product checkout status.'}
    if($Pristine -and $status.Count){throw 'Expected pristine product checkout before QA fixture copy.'}
    if(-not $Pristine -and ($status.Count -ne 1 -or $status[0] -cne ('?? windows-fadda/crates/fadda-mover/tests/'+$testLeaf))){throw 'Only one known ephemeral QA integration test allowed.'}
}
Assert-Inputs $true
$src=Join-Path $gate ($fixtureSource.path.Replace('/','\'))
Assert-PlainFile $src
$blob=(& git -C $gate rev-parse ('HEAD:'+$fixtureSource.path)|Out-String).Trim()
if($LASTEXITCODE -ne 0 -or $blob -cne $fixtureSource.sha){throw 'Exact QA fixture source pin changed.'}
$actual=(& git -C $gate hash-object ('--path='+$fixtureSource.path) -- $src|Out-String).Trim()
if($LASTEXITCODE -ne 0 -or $actual -cne $fixtureSource.sha){throw 'Actual QA source canonical bytes differ from pinned blob.'}
$dir=Join-Path $newRoot 'crates\fadda-mover\tests'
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
$fixture=Join-Path $runnerTemp ('fadda-archive-missing-source-build-'+$id)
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
    $manifest=Join-Path $newRoot 'crates\fadda-mover\Cargo.toml'
    Assert-PlainFile $manifest
    $metadataPath=Join-Path $fixture 'cargo-metadata.json'
    & cargo metadata --manifest-path $manifest --locked --offline --format-version 1 --filter-platform x86_64-pc-windows-msvc|Set-Content -LiteralPath $metadataPath -Encoding utf8NoBOM
    if($LASTEXITCODE -ne 0){throw 'Exact locked metadata failed before compile-only.'}
    Assert-PlainFile $metadataPath
    $meta=Get-Content -LiteralPath $metadataPath -Raw|ConvertFrom-Json
    $package=@($meta.packages|Where-Object {$_.name -ceq 'fadda-mover' -and $null -eq $_.source -and
        [IO.Path]::GetFullPath([string]$_.manifest_path) -ieq [IO.Path]::GetFullPath($manifest)})
    if($package.Count -ne 1){throw 'Actual exact local fadda-mover package identity unavailable.'}
    $argsList=@('test','--no-run','--locked','--offline','--target','x86_64-pc-windows-msvc','-p','fadda-mover','--test',$testTarget,'--message-format=json')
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
    [IO.Path]::GetFileName($exe) -cnotmatch '\Aqa_archive_missing_selected_source-[0-9a-f]+\.exe\z' -or
    @($receipt.filenames|Where-Object {[IO.Path]::GetFullPath([string]$_) -ieq $exe}).Count -ne 1){throw 'Actual artifact executable not exact ordinary owned-target file identity.'}
Assert-PlainFile $exe
$info=Get-Item -LiteralPath $exe -Force
if($info.Length -le 0 -or $info.FullName -ine $exe){throw 'Exact compiled test binary absent or empty.'}
$exeHash=Hash $exe
Write-Output ('EXACT_CARGO_INTEGRATION_ARTIFACT='+$receipt.target.name+';bytes='+$info.Length+';sha256='+$exeHash)
Assert-Inputs $false
if((Hash $dest) -cne (Hash $src) -or (Hash $exe) -cne $exeHash -or $env:FADDA_QA_ARCHIVE_ROOT -or $env:FADDA_QA_ARCHIVE_PHASE){throw 'Unexpected state fixture or source/output change.'}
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
    $vhdx=Join-Path $fixture 'owned-archive-missing-source.vhdx'
    $diskScript=Join-Path $fixture 'owned-archive-missing-source-vhdx.txt'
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
    Format-Volume -Partition $part -FileSystem NTFS -NewFileSystemLabel 'FaddaArchiveMissingOwned' -Confirm:$false -ErrorAction Stop|Out-Null
    $owned=[ordered]@{image=$vhdx;disk=$number;partition=$part.PartitionNumber}
    Require-OwnedG $owned
    Write-Host "OWNED_ARCHIVE_MISSING_SOURCE_NTFS_G disk=$number;partition=$($part.PartitionNumber)"
    $owned
}

$owned=New-OwnedG
Require-OwnedG $owned
$stateRoot='G:\FaddaArchiveMissingSourceQa-'+$id
if($stateRoot -notmatch '\AG:\\FaddaArchiveMissingSourceQa-[0-9a-f]{32}\z' -or (Test-Path -LiteralPath $stateRoot)){throw 'State root not fresh owned G.'}
[void](New-Item -ItemType Directory -Path $stateRoot)
[void](Get-PlainFolder $stateRoot)
$sourceDir=Join-Path $stateRoot 'source'
$available=Join-Path $sourceDir 'available'
if((Test-Path -LiteralPath $sourceDir) -or (Test-Path -LiteralPath $available)){throw 'Fresh exact source directory name occupied.'}
[void](New-Item -ItemType Directory -Path $sourceDir)
[void](Get-PlainFolder $sourceDir)
[void](New-Item -ItemType Directory -Path $available)
[void](Get-PlainFolder $available)
$plain=Join-Path $available 'plain.bin'
$control=Join-Path $stateRoot 'control.bin'
$sourceBytes=[Text.Encoding]::ASCII.GetBytes("FADDA-QA-SOURCE-ONLY"+"`n")
$controlBytes=[Text.Encoding]::ASCII.GetBytes('QA-KEEP-1234567')
if($sourceBytes.Length -ne 21 -or $controlBytes.Length -ne 15){throw 'Exact fixture byte length differs.'}
function Write-ExclusiveFixture([string]$File,[byte[]]$Bytes){
    Require-OwnedG $owned
    [void](Get-PlainFolder (Split-Path -Parent $File))
    if(Test-Path -LiteralPath $File){throw 'Exact fixture file already exists.'}
    $stream=[IO.File]::Open($File,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
    try{$stream.Write($Bytes,0,$Bytes.Length);$stream.Flush($true)}finally{$stream.Dispose()}
    Assert-PlainFile $File
}
Write-ExclusiveFixture $plain $sourceBytes
Write-ExclusiveFixture $control $controlBytes
$sourceSha=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($sourceBytes)).ToLowerInvariant()
$controlSha=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($controlBytes)).ToLowerInvariant()
function Assert-ExactChildren([string]$Dir,[string[]]$Expected){
    [void](Get-PlainFolder $Dir)
    $actual=@(Get-ChildItem -LiteralPath $Dir -Force|ForEach-Object {$_.Name}|Sort-Object)
    $want=@($Expected|Sort-Object)
    if($actual.Count -ne $want.Count -or ($actual -join '|') -cne ($want -join '|')){throw 'Unexpected entry in exact owned fixture.'}
}
function Read-ExactManifest {
    Require-OwnedG $owned
    Assert-ExactChildren $stateRoot @('source','control.bin')
    Assert-ExactChildren $sourceDir @('available')
    Assert-ExactChildren $available @('plain.bin')
    foreach($candidate in @((Join-Path $sourceDir 'missing-selected'),(Join-Path $stateRoot 'output'),
        (Join-Path $stateRoot 'output\backups'),(Join-Path $stateRoot 'output\backups\refused.faddabak'),
        (Join-Path $stateRoot 'output\backups\refused.faddabak.tmp'))){
        if(Test-Path -LiteralPath $candidate){throw 'Absent selected source or exact output/stage unexpectedly exists.'}
    }
    Assert-PlainFile $plain
    Assert-PlainFile $control
    $a=Get-Item -LiteralPath $plain
    $b=Get-Item -LiteralPath $control
    if($a.Length -ne 21 -or (Hash $plain) -cne $sourceSha -or $b.Length -ne 15 -or (Hash $control) -cne $controlSha){throw 'Exact known fixture bytes changed.'}
    @(
        [ordered]@{relative='source/available/plain.bin';bytes=$a.Length;sha256=(Hash $plain)}
        [ordered]@{relative='control.bin';bytes=$b.Length;sha256=(Hash $control)}
    )
}
$before=@(Read-ExactManifest)
if($before.Count -ne 2){throw 'Expected exactly independently known source/control files.'}
Assert-CompiledArtifact
$env:FADDA_QA_ARCHIVE_ROOT=$stateRoot
$env:FADDA_QA_ARCHIVE_PHASE='missing-selected'
$startInfo=[Diagnostics.ProcessStartInfo]::new($exe)
$startInfo.UseShellExecute=$false
$startInfo.WorkingDirectory=$newRoot
$startInfo.RedirectStandardOutput=$true
$startInfo.RedirectStandardError=$true
foreach($arg in @('--exact',$selector,'--nocapture')){$startInfo.ArgumentList.Add($arg)}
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
    $testCode=$child.ExitCode
}finally{$child.Dispose()}
if($stdout.Length -gt 131072 -or $stderr.Length -gt 131072){throw 'Unexpected bounded test log.'}
$testLog=@(($stdout -split '\r?\n')+($stderr -split '\r?\n'))
$testLog|Out-Host
$joined=$testLog -join ([string][char]10)
if($testCode -ne 0 -or $joined -notmatch 'running 1 test' -or
    $joined -notmatch 'test result: ok\. 1 passed; 0 failed; 0 ignored' -or
    -not $joined.Contains("test $selector ... ok")){throw 'Exact direct negative source test failed; no retry.'}
function Marker([string]$Name,[string]$Pattern){
    $found=@($testLog|Where-Object {$_.StartsWith($Name+'=',[StringComparison]::Ordinal)})
    if($found.Count -ne 1){throw ('Expected exact one marker '+$Name)}
    $value=$found[0].Substring($Name.Length+1)
    if($value -cnotmatch $Pattern){throw ('Invalid exact marker '+$Name)}
    $value
}
$reason=Marker 'FADDA_ARCHIVE_PREFLIGHT_REFUSAL' '\Ametadata-not-found-source-2-no-start\z'
$sourceId=Marker 'FADDA_ARCHIVE_SOURCE_ID' '\A[0-9]+:[0-9]+:[0-9]+\z'
$controlId=Marker 'FADDA_ARCHIVE_CONTROL_ID' '\A[0-9]+:[0-9]+:[0-9]+\z'
$observedSourceSha=Marker 'FADDA_ARCHIVE_SOURCE_SHA' '\A[0-9a-f]{64}\z'
$observedControlSha=Marker 'FADDA_ARCHIVE_CONTROL_SHA' '\A[0-9a-f]{64}\z'
$manifestWitness=Marker 'FADDA_ARCHIVE_MANIFEST_UNCHANGED' '\Asource-and-control-only\z'
if($sourceId -ceq $controlId -or ($sourceId -split ':')[0] -cne ($controlId -split ':')[0] -or
    $observedSourceSha -cne $sourceSha -or $observedControlSha -cne $controlSha){throw 'Independent source/control identity or bytes mismatch.'}
$after=@(Read-ExactManifest)
if(($before|ConvertTo-Json -Compress) -cne ($after|ConvertTo-Json -Compress)){throw 'Owned root manifest changed.'}
Assert-CompiledArtifact
Require-OwnedG $owned
$diskIdentity=$owned.disk
$partitionIdentity=$owned.partition
Dismount-DiskImage -ImagePath $owned.image -ErrorAction Stop|Out-Null
$detached=Get-DiskImage -ImagePath $owned.image -ErrorAction Stop
Assert-PlainFile $owned.image
if($detached.Attached -or (Test-Path 'G:\') -or @(Get-Partition -DriveLetter G -ErrorAction SilentlyContinue).Count -or
    @(Get-PSDrive -Name G -ErrorAction SilentlyContinue).Count -or
    @([IO.DriveInfo]::GetDrives()|Where-Object {$_.Name -ieq 'G:\'}).Count){throw 'Exact owned image detach state or G vacancy not proven.'}
Assert-Inputs $false
[ordered]@{
    schema_version=1;scope='exact_stage13_owned_missing_selected_source_refuses_before_stage_only'
    product_commit=$newer;gate_commit=$gateHead;run_id=$env:GITHUB_RUN_ID;run_attempt=$env:GITHUB_RUN_ATTEMPT;lock_sha256=$lockHash;rustc_verbose=$rust
    source_pins=$pins;fixture_pin=$fixtureSource;named_test=[ordered]@{selector=$selector;passed=1;failed=0;ignored=0;exit=$testCode}
    compile_no_run_before_G=$true;actual_compiler_artifact=$actualArtifact;actual_test_binary_sha256=$exeHash;actual_test_binary_bytes=$compiledBytes;actual_compiled_source_sha256=$compiledSourceSha;cargo_metadata_sha256=$compiledMetadataSha
    actual_public_create_calls=1;actual_expected_no_start_refusal=$reason;selected_available_source_bytes=21;selected_missing_source_proven_absent=$true;control_bytes=15
    source_id=$sourceId;control_id=$controlId;source_sha256=$sourceSha;control_sha256=$controlSha;source_control_identity_unchanged_by_test=$true
    before_manifest=$before;after_manifest=$after;manifest_unchanged=$true;manifest_witness=$manifestWitness;output_parent_and_stage_absent=$true
    one_owned_vhd_disk=$diskIdentity;owned_partition=$partitionIdentity;exact_owned_image_detached=$true;G_vacancy_verified=$true;image_retained=$true;manual_delete_attempted=$false
    app_engine_launch_attempted=$false;positive_archive_writer_attempted=$false;restore_attempted=$false;real_user_data=$false;global_source_identity_claim=$false;release_or_upload=$false
}|ConvertTo-Json -Depth 12 -Compress|Write-Output
Write-Output 'EXACT_OWNED_ARCHIVE_MISSING_SELECTED_SOURCE_REFUSAL_PASS'
