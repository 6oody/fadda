# Reviewed two explicit owned source CLI comparison; NOT native all-drive scan.
# No caller path/letter/scale, no enumeration of host/user/physical volumes.
param([Parameter(Mandatory)][string]$RunnerEnvironment)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
if (-not $IsWindows -or $RunnerEnvironment -cne 'github-hosted' -or
    $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:RUNNER_OS -cne 'Windows' -or
    $env:RUNNER_ARCH -cne 'X64' -or $env:GITHUB_ACTIONS -cne 'true' -or
    $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or $env:GITHUB_EVENT_NAME -cne 'push' -or
    $env:GITHUB_REF -cne 'refs/heads/dot/fadda-owned-two-source-review-20261225' -or
    $env:GITHUB_WORKFLOW_REF -cne "$env:GITHUB_REPOSITORY/.github/workflows/r39-owned-two-source-review.yml@$env:GITHUB_REF" -or
    $env:GITHUB_SHA -cnotmatch '^[0-9a-f]{40}$' -or $env:GITHUB_WORKFLOW_SHA -cne $env:GITHUB_SHA -or
    $env:GITHUB_RUN_ID -cnotmatch '^[1-9][0-9]*$' -or $env:GITHUB_RUN_ATTEMPT -cnotmatch '^[1-9][0-9]*$' -or
    $env:SystemDrive -notmatch '^[A-Za-z]:$' -or -not $env:RUNNER_TEMP) {
    throw 'Reviewed two-source hosted workflow context refused'
}
$checkout=Split-Path -Parent $PSScriptRoot
$head=(& git -C $checkout rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $head -cne $env:GITHUB_SHA) { throw 'Reviewed checkout changed' }
$reviewParent=(& git -C $checkout rev-parse 'HEAD^' | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $reviewParent -cne '99162dc45d58ebd28f93e8a3785bc496d9ebef35') { throw 'Reviewed two-source parent changed' }
foreach ($name in @('FADDA_DATA_DIR','FADDA_CAPTURE_ANALYZE_METRICS','FADDA_CAPTURE_USN_FIXTURE',
    'FADDA_CI_WALK_PROFILE','FADDA_CI_WALK_GUID','FADDA_CI_WALK_VARIANT','FADDA_CI_WALK_REPEAT_SLOT',
    'FADDA_REVIEW_SEED_BUDGET_MS')) {
    if (Test-Path -LiteralPath "Env:$name") { throw 'Unexpected inherited fixture environment' }
}
foreach ($letter in @('G','X','Y')) {
    if ((Get-PSDrive -Name $letter -ErrorAction SilentlyContinue) -or
        (Test-Path -LiteralPath ('{0}:\' -f $letter)) -or "$($letter):" -eq $env:SystemDrive) {
        throw 'A protected fixture drive letter is occupied; no image provisioned'
    }
}
$reviewTemp=Get-Item -LiteralPath $env:RUNNER_TEMP -Force
$tempRoot=[IO.Path]::GetPathRoot($reviewTemp.FullName)
if (-not $reviewTemp.PSIsContainer -or ($reviewTemp.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
    $tempRoot -cnotmatch '^[A-Z]:\\$' -or $tempRoot.Substring(0,2) -eq $env:SystemDrive) {
    throw 'Reviewed two-source requires non-system local runner-temp'
}
$tempDrive=[IO.DriveInfo]::new($tempRoot)
if (-not $tempDrive.IsReady -or $tempDrive.DriveType -ne [IO.DriveType]::Fixed -or
    $tempDrive.AvailableFreeSpace -lt 48GB) { throw 'Reviewed two-source temp capacity refused' }
$tempAvailable=$tempDrive.AvailableFreeSpace
. (Join-Path $PSScriptRoot 'assert_r39_two_source_review.ps1')
. (Join-Path $PSScriptRoot 'assert_r39_review_deadline.ps1')
$script:stageClock=[Diagnostics.Stopwatch]::StartNew()
function Assert-Budget([switch]$Setup,[switch]$BeforeChild) {
    try { Assert-R39ReviewDeadline $script:stageClock.Elapsed.TotalSeconds -Setup:$Setup -BeforeChild:$BeforeChild }
    catch { throw 'Reviewed predeclared two-source fixture time budget exhausted' }
}
# Exact pinned provisioner below is copied byte-for-byte. Only its reviewed
# identity-rebinding path is allowed; the recommendation logging mode is off.
$VerifyOwnedRepeatBenchmark=$true
$VerifyRecommendations=$false

function Get-VerifiedFixtureVolume([string]$imagePath, [string]$label) {
    $image = Get-DiskImage -ImagePath $imagePath
    if (-not $image.Attached) { throw "Fixture image is no longer attached: $label" }
    $disks = @($image | Get-Disk)
    if ($disks.Count -ne 1 -or $disks[0].IsBoot -or $disks[0].IsSystem) {
        throw "Cannot uniquely identify a non-system disk for fixture $label"
    }
    $partitions = @(Get-Partition -DiskNumber $disks[0].Number |
        Where-Object { $_.DriveLetter -match '^[D-Z]$' })
    if ($partitions.Count -ne 1) { throw "Fixture $label lacks a unique drive letter" }
    $volume = Get-Volume -Partition $partitions[0]
    if ($volume.FileSystemLabel -ne $label -or $volume.FileSystem -ne 'NTFS' -or
        -not $volume.UniqueId -or $volume.DriveLetter -notmatch '^[D-Z]$' -or
        ("{0}:" -f $volume.DriveLetter) -eq $env:SystemDrive) {
        throw "Fixture $label is not a verified non-system NTFS volume"
    }
    return $volume
}

function New-DisposableNtfsVolume([string]$imagePath, [int]$sizeMiB, [string]$label, [string]$requiredLetter = '') {
    if (Test-Path -LiteralPath $imagePath) { throw 'Refusing to reuse an image' }
    $dp = "$imagePath.diskpart"
    @(
        ('create vdisk file="{0}" maximum={1} type=expandable' -f $imagePath, $sizeMiB)
        ('select vdisk file="{0}"' -f $imagePath)
        'attach vdisk'
    ) | Set-Content -LiteralPath $dp -Encoding ascii
    $diskpartOutput = & diskpart.exe /s $dp
    $diskpartExit = $LASTEXITCODE
    if (-not $VerifyRecommendations) { $diskpartOutput | Out-Host }
    if ($diskpartExit -ne 0) { throw "DiskPart could not attach $label" }

    $image = Get-DiskImage -ImagePath $imagePath
    $disks = @($image | Get-Disk)
    # No volume operations until the exact new image resolves to one fresh RAW disk.
    if (-not $image.Attached -or $disks.Count -ne 1 -or
        $disks[0].IsBoot -or $disks[0].IsSystem -or $disks[0].PartitionStyle -ne 'RAW' -or
        $disks[0].Size -ne ($sizeMiB * 1MB)) {
        throw "Fresh disposable image identity was not verified: $label"
    }
    $disk = Initialize-Disk -InputObject $disks[0] -PartitionStyle GPT -PassThru
    if ($VerifyOwnedRepeatBenchmark) {
        # Rebind to the exact invocation-owned image before using a disk number.
        $image = Get-DiskImage -ImagePath $imagePath
        $liveDisks = @($image | Get-Disk)
        if (-not $image.Attached -or $liveDisks.Count -ne 1 -or
            $liveDisks[0].IsBoot -or $liveDisks[0].IsSystem -or $liveDisks[0].Size -ne ($sizeMiB * 1MB) -or
            $liveDisks[0].PartitionStyle -ne 'GPT' -or $liveDisks[0].Number -ne $disk.Number) {
            throw 'Reviewed fresh image identity changed after initialization'
        }
    }
    $partition = if ($requiredLetter) {
        New-Partition -DiskNumber $disk.Number -UseMaximumSize -DriveLetter $requiredLetter
    } else {
        New-Partition -DiskNumber $disk.Number -UseMaximumSize -AssignDriveLetter
    }
    if ($VerifyOwnedRepeatBenchmark) {
        $image = Get-DiskImage -ImagePath $imagePath
        $liveDisks = @($image | Get-Disk)
        if (-not $image.Attached -or $liveDisks.Count -ne 1 -or
            $liveDisks[0].IsBoot -or $liveDisks[0].IsSystem -or $liveDisks[0].Size -ne ($sizeMiB * 1MB) -or
            $liveDisks[0].PartitionStyle -ne 'GPT' -or $liveDisks[0].Number -ne $disk.Number -or
            $partition.DiskNumber -ne $disk.Number -or -not $partition.PartitionNumber) {
            throw 'Reviewed image identity changed before format'
        }
        $livePartition = @(Get-Partition -DiskNumber $disk.Number -PartitionNumber $partition.PartitionNumber)
        if ($livePartition.Count -ne 1 -or -not $partition.Guid -or
            $livePartition[0].Guid -cne $partition.Guid -or $livePartition[0].Size -ne $partition.Size -or
            $livePartition[0].DriveLetter -cne $partition.DriveLetter -or
            $livePartition[0].DriveLetter -cnotmatch '^[D-Z]$' -or
            ("{0}:" -f $livePartition[0].DriveLetter) -eq $env:SystemDrive -or
            ($requiredLetter -and $livePartition[0].DriveLetter -cne $requiredLetter)) {
            throw 'Reviewed exact image partition could not be re-verified'
        }
    }
    [void](Format-Volume -Partition $partition -FileSystem NTFS -NewFileSystemLabel $label -Confirm:$false)
    Get-VerifiedFixtureVolume $imagePath $label
}

$work=Join-Path $env:RUNNER_TEMP ('fadda-two-source-'+[guid]::NewGuid().ToString('N'))
if (Test-Path -LiteralPath $work) { throw 'Refusing reused two-source invocation directory' }
[void](New-Item -Path $work -ItemType Directory -ErrorAction Stop)
$cacheImage=Join-Path $work 'cache.vhdx'
$xImage=Join-Path $work 'source-x.vhdx'
$yImage=Join-Path $work 'source-y.vhdx'
$exe=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\target\release\fadda.exe')).Path
$exeItem=Get-Item -LiteralPath $exe -Force
if ($exeItem.PSIsContainer -or ($exeItem.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'Reviewed release executable is not an ordinary file'
}
$report=[ordered]@{
    commit_sha=$env:GITHUB_SHA;run_id=$env:GITHUB_RUN_ID;run_attempt=$env:GITHUB_RUN_ATTEMPT
    scope='two separately identified owned NTFS VHDX sources; explicit CLI process per source; NOT native all-drive or single joined process'
    fixture_files_per_source=131072;fixture_dirs_per_source=8192;fixture_logical_bytes_per_source=134217728
    source_image_mib_each=4096;cache_image_mib=256;runner_temp_available_bytes_at_preflight=$tempAvailable
    setup_deadline_seconds=420;stage_deadline_seconds=1080;before_child_reserve_seconds=130
    runner_image=$env:ImageOS;runner_image_version=$env:ImageVersion;cpu=[Environment]::GetEnvironmentVariable('PROCESSOR_IDENTIFIER')
    logical_processors=[Environment]::ProcessorCount;rustc=(& rustc --version | Out-String).Trim()
    executable_sha256=(Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
    process_wall_definition='sequential sum of observed child wall; concurrent joint elapsed is back-to-back launch through both exits after shared exact triad precheck; raw sequential batch includes between-child recheck'
    phases_definition='clock starts at Analyze entry; inventory return after index acquisition; terminal before telemetry write, not UI-ready'
    os_cache_state='uncontrolled; AB/BA order, no cache flushing; source generation and manifest witnesses warm OS cache'
    memory_scope='per-process lifetime through post-Analyze sample, not aggregate concurrent resident peak'
    no_native_all_drive_claim=$true;whole_volume_manifest_verified=$false
    seed_manifest_sha256=@{X='58AF8B26E3C67AA27EF5187708D7110BB7C36FAD96D02B1DCAC28F13BE32DC73';Y='933222865855BAA0F6B2DCB2DA8C3F3A62E9DB10560B5A98CC5FF3FDFE538DAF'}
    setup_elapsed_ms=$null;guarded_stage_elapsed_ms=$null;triad_rechecks=0;witness_checks=0
    detached_images_verified=0;qualified=$false;reason=$null;rows=@();batches=@()
}
$rows=[Collections.Generic.List[object]]::new()
$batches=[Collections.Generic.List[object]]::new()
$script:guardChecks=0
$script:witnessChecks=0
$qualified=$false
$cache=$null;$sourceX=$null;$sourceY=$null
function Assert-OwnedTriad {
    Assert-Budget
    $liveCache=Get-VerifiedFixtureVolume $cacheImage 'FaddaPerfCache'
    $liveX=Get-VerifiedFixtureVolume $xImage 'FaddaPerfScan'
    $liveY=Get-VerifiedFixtureVolume $yImage 'FaddaPerfScan'
    Assert-R39ReviewedPerfTriad $cache $sourceX $sourceY $liveCache $liveX $liveY $env:SystemDrive
    $script:guardChecks++
}
function Get-SeedRoot([ValidateSet('X','Y')][string]$Letter) { return ('{0}:\synthetic' -f $Letter) }
function Get-GroupName([ValidateSet('X','Y')][string]$Letter,[int]$Group) {
    return ('group-{0}-{1:D4}' -f $Letter.ToLowerInvariant(),$Group)
}
function Get-Digest([Text.StringBuilder]$Builder) {
    return [Convert]::ToHexString([System.Security.Cryptography.SHA256]::HashData(
        [Text.Encoding]::UTF8.GetBytes($Builder.ToString())))
}
function Assert-OrdinaryDirectory([string]$Path) {
    $di=Get-Item -LiteralPath $Path -Force
    if (-not $di.PSIsContainer -or ($di.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Reviewed fixture directory is not ordinary'
    }
}
function Populate-Source([ValidateSet('X','Y')][string]$Letter) {
    Assert-Budget -Setup
    Assert-OwnedTriad
    $root=Get-SeedRoot $Letter
    if (Test-Path -LiteralPath $root) { throw 'Refusing reused seed root' }
    [void](New-Item -Path $root -ItemType Directory -ErrorAction Stop)
    Assert-OrdinaryDirectory $root
    $bytes=[byte[]]::new(1024);$bytes[0]=97
    $planned=[Text.StringBuilder]::new()
    for ($g=0;$g -lt 8192;$g++) {
        if ($g%128 -eq 0) { Assert-Budget -Setup; Assert-OwnedTriad }
        $gn=Get-GroupName $Letter $g
        $dir=[IO.Path]::Combine($root,$gn)
        if (Test-Path -LiteralPath $dir) { throw 'Refusing reused fixture group' }
        [void][IO.Directory]::CreateDirectory($dir)
        Assert-OrdinaryDirectory $dir
        for ($f=0;$f -lt 16;$f++) {
            $fn=('item-{0:D2}.bin' -f $f)
            $path=[IO.Path]::Combine($dir,$fn)
            $stream=[IO.File]::Open($path,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
            try { $stream.Write($bytes,0,$bytes.Length) } finally { $stream.Dispose() }
            [void]$planned.Append(('{0}/{1}:{2}' -f $gn,$fn,$bytes.Length));[void]$planned.Append([char]10)
        }
    }
    if ((Get-Digest $planned) -cne $report.seed_manifest_sha256[$Letter]) { throw 'Reviewed seed plan mismatch' }
    Assert-OwnedTriad
    Assert-Budget -Setup
}
function Assert-Seed([ValidateSet('X','Y')][string]$Letter,[switch]$InitialSetup) {
    Assert-Budget -Setup:$InitialSetup
    Assert-OwnedTriad
    $root=Get-SeedRoot $Letter
    Assert-OrdinaryDirectory $root
    $groups=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($entry in [IO.Directory]::EnumerateFileSystemEntries($root)) {
        if (-not $groups.Add([IO.Path]::GetFileName($entry))) { throw 'Duplicate seed directory name' }
    }
    if ($groups.Count -ne 8192) { throw 'Reviewed source seed directory count mismatch' }
    $observed=[Text.StringBuilder]::new()
    for ($g=0;$g -lt 8192;$g++) {
        if ($g%128 -eq 0) { Assert-Budget -Setup:$InitialSetup }
        $gn=Get-GroupName $Letter $g
        if (-not $groups.Remove($gn)) { throw 'Reviewed source seed directory name mismatch' }
        $dir=[IO.Path]::Combine($root,$gn)
        $di=[IO.DirectoryInfo]::new($dir)
        if (-not $di.Exists -or ($di.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Reviewed source seed group is not ordinary'
        }
        $names=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
        foreach ($entry in [IO.Directory]::EnumerateFileSystemEntries($dir)) {
            if (-not $names.Add([IO.Path]::GetFileName($entry))) { throw 'Duplicate seed file name' }
        }
        if ($names.Count -ne 16) { throw 'Reviewed source seed file count mismatch' }
        for ($f=0;$f -lt 16;$f++) {
            $fn=('item-{0:D2}.bin' -f $f)
            if (-not $names.Remove($fn)) { throw 'Reviewed source seed file name mismatch' }
            $fi=[IO.FileInfo]::new([IO.Path]::Combine($dir,$fn))
            if (-not $fi.Exists -or ($fi.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $fi.Length -ne 1024) {
                throw 'Reviewed source seed file length/type mismatch'
            }
            [void]$observed.Append(('{0}/{1}:{2}' -f $gn,$fn,$fi.Length));[void]$observed.Append([char]10)
        }
        if ($names.Count -ne 0) { throw 'Unmatched seed file name' }
    }
    if ($groups.Count -ne 0 -or (Get-Digest $observed) -cne $report.seed_manifest_sha256[$Letter]) {
        throw 'Reviewed source seed manifest mismatch'
    }
    Assert-OwnedTriad
    Assert-Budget -Setup:$InitialSetup
    $script:witnessChecks++
}
function Get-CacheSlot([ValidateRange(1,2)][int]$Round,
    [ValidateSet('sequential','concurrent')][string]$Method,[ValidateSet('X','Y')][string]$Letter) {
    return ('G:\FaddaMulti-{0}-{1}-{2}' -f $Round,$Method,$Letter)
}
function Prepare-CacheSlot([string]$Slot,[ValidateSet('cold','warm')][string]$Phase) {
    Assert-OwnedTriad
    # Only the eight closed-template G: child directories are accepted.
    if ($Slot -cnotmatch '^G:\\FaddaMulti-[12]-(sequential|concurrent)-[XY]$') { throw 'Reviewed cache slot outside template' }
    if ($Phase -ceq 'cold') {
        if (Test-Path -LiteralPath $Slot) { throw 'Refusing reused cold cache slot' }
        [void](New-Item -Path $Slot -ItemType Directory -ErrorAction Stop)
        Assert-OrdinaryDirectory $Slot
        if (@([IO.Directory]::EnumerateFileSystemEntries($Slot)).Count -ne 0) { throw 'Cold cache slot not empty' }
    } else {
        Assert-OrdinaryDirectory $Slot
        $index=@(Get-ChildItem -LiteralPath $Slot -Filter 'index-*.db' -File -Force)
        if ($index.Count -ne 1 -or ($index[0].Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            $index[0].Length -le 0) { throw 'Warm cache slot has no sole ordinary verified index' }
        # Prior report evidence already retained in memory. Retire only exact
        # ordinary owned cache report names by non-replacing rename, never recursively.
        foreach ($name in @('last_scan_completeness.json','analyze_benchmark.json')) {
            Assert-OwnedTriad
            $from=Join-Path $Slot $name
            $dest=Join-Path $Slot ('prior-cold-'+$name)
            $item=Get-Item -LiteralPath $from -Force
            if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
                (Test-Path -LiteralPath $dest)) { throw 'Reviewed cache output cannot be retired' }
            [IO.File]::Move($from,$dest)
            Assert-OwnedTriad
        }
    }
    Assert-OwnedTriad
    if (([IO.DriveInfo]::new('G:\')).AvailableFreeSpace -lt 32MB) { throw 'Reviewed cache capacity reserve refused' }
}
function New-OwnedAnalyzeStartInfo([ValidateSet('X','Y')][string]$Letter,[string]$Slot) {
    Assert-OrdinaryDirectory $Slot
    if ($Slot -cnotmatch ('^G:\\FaddaMulti-[12]-(sequential|concurrent)-{0}$' -f $Letter)) { throw 'Reviewed cache role mismatched' }
    $psi=[Diagnostics.ProcessStartInfo]::new()
    $psi.FileName=$exe
    $psi.UseShellExecute=$false
    $psi.WorkingDirectory=$PSScriptRoot
    $psi.ArgumentList.Add('--analyze')
    $psi.ArgumentList.Add(('{0}:\' -f $Letter))
    $psi.Environment['FADDA_DATA_DIR']=$Slot
    $psi.Environment['FADDA_CAPTURE_ANALYZE_METRICS']='1'
    return [pscustomobject]@{startInfo=$psi;source=$Letter;slot=$Slot}
}
function Start-OwnedAnalyze($Prepared) {
    # Only the prepared, fixed-role descriptor of this invocation, after the
    # complete X/Y/G triad was verified. No global discovery/parameter fallback.
    if ($Prepared.source -cnotin @('X','Y') -or
        $Prepared.startInfo.FileName -cne $exe -or
        $Prepared.startInfo.ArgumentList.Count -ne 2 -or
        $Prepared.startInfo.ArgumentList[0] -cne '--analyze' -or
        $Prepared.startInfo.ArgumentList[1] -cne ('{0}:\' -f $Prepared.source) -or
        $Prepared.startInfo.Environment['FADDA_DATA_DIR'] -cne $Prepared.slot) {
        throw 'Reviewed scoped child descriptor mismatch'
    }
    Assert-Budget -BeforeChild
    $clock=[Diagnostics.Stopwatch]::StartNew()
    $p=[Diagnostics.Process]::Start($Prepared.startInfo)
    if ($null -eq $p) { throw 'Reviewed scoped Analyze child launch failed' }
    return [pscustomobject]@{process=$p;clock=$clock;source=$Prepared.source;slot=$Prepared.slot}
}
function Wait-OwnedChild($Launch,[int]$WaitMs) {
    if ($WaitMs -lt 1 -or -not $Launch.process.WaitForExit($WaitMs)) { throw 'Reviewed scoped Analyze child deadline exhausted' }
    $Launch.clock.Stop()
    if ($Launch.process.ExitCode -ne 0) { throw 'Reviewed scoped Analyze child failed' }
}
function Release-OwnedChildren($Launches) {
    foreach ($launch in $Launches) {
        if ($null -ne $launch) {
            try {
                if (-not $launch.process.HasExited) {
                    # This exact child was launched by this invocation only.
                    $launch.process.Kill()
                    $launch.process.WaitForExit()
                }
            } finally { $launch.process.Dispose() }
        }
    }
}
function Read-ChildReceipt($Launch,[int]$Round,[string]$Method,[string]$Phase,$WallMs) {
    Assert-OwnedTriad
    Assert-OrdinaryDirectory $Launch.slot
    $reportPath=Join-Path $Launch.slot 'last_scan_completeness.json'
    $telemetryPath=Join-Path $Launch.slot 'analyze_benchmark.json'
    foreach ($path in @($reportPath,$telemetryPath)) {
        $item=Get-Item -LiteralPath $path -Force
        if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Reviewed scoped output is not ordinary'
        }
    }
    $scan=Get-Content -LiteralPath $reportPath -Raw | ConvertFrom-Json
    $telemetry=Get-Content -LiteralPath $telemetryPath -Raw | ConvertFrom-Json
    $wanted=if ($Phase -ceq 'cold') { 'MFT_DIRECT' } else { 'USN_INCREMENTAL' }
    if ($scan.target_root -cne ('{0}:\' -f $Launch.source) -or -not (Test-R39OrderedAnalyzePhases $telemetry) -or
        $scan.scan_mode -cne $wanted -or $scan.base_index_mode -cne 'MFT_DIRECT' -or
        $null -eq $scan.indexed_files -or $scan.indexed_files -lt 131072 -or
        $null -eq $scan.indexed_dirs -or $scan.indexed_dirs -lt 8192 -or
        $null -eq $scan.indexed_logical_bytes -or $scan.indexed_logical_bytes -lt 134217728 -or
        $null -eq $scan.usn_records_applied -or $scan.usn_records_applied -ne 0 -or
        $null -eq $scan.mft_total_records -or $scan.mft_total_records -le 0 -or
        $null -eq $scan.mft_records_read -or $scan.mft_records_read -ne $scan.mft_total_records -or
        $null -eq $scan.index_db_bytes -or $scan.index_db_bytes -le 0 -or
        $null -eq $telemetry.analyze_elapsed_ms -or $telemetry.analyze_elapsed_ms -lt 0 -or
        $null -eq $telemetry.peak_working_set_bytes -or $null -eq $telemetry.peak_private_commit_bytes) {
        throw 'Reviewed scoped receipt mode, coverage or ordered phase evidence mismatch'
    }
    Assert-OwnedTriad
    $rows.Add([ordered]@{
        round=$Round;method=$Method;phase=$Phase;source=$Launch.source
        target_root=$scan.target_root;actual_mode=$scan.scan_mode;base_index_mode=$scan.base_index_mode
        wall_ms=$WallMs;analyze_ms=$telemetry.analyze_elapsed_ms
        inventory_return_ns=$telemetry.inventory_return_ns;terminal_return_ns=$telemetry.terminal_return_ns
        post_inventory_ns=($telemetry.terminal_return_ns-$telemetry.inventory_return_ns)
        peak_working_set_bytes=$telemetry.peak_working_set_bytes;peak_private_commit_bytes=$telemetry.peak_private_commit_bytes
        indexed_files=$scan.indexed_files;indexed_dirs=$scan.indexed_dirs;indexed_logical_bytes=$scan.indexed_logical_bytes
        mft_total_records=$scan.mft_total_records;mft_records_read=$scan.mft_records_read
        usn_records_applied=$scan.usn_records_applied;index_db_bytes=$scan.index_db_bytes
    })
}
function Invoke-ScopedBatch([ValidateRange(1,2)][int]$Round,
    [ValidateSet('sequential','concurrent')][string]$Method,[ValidateSet('cold','warm')][string]$Phase,
    [switch]$InitialSetup) {
    Assert-Seed 'X' -InitialSetup:$InitialSetup
    Assert-Seed 'Y' -InitialSetup:$InitialSetup
    $slotX=Get-CacheSlot $Round $Method 'X'
    $slotY=Get-CacheSlot $Round $Method 'Y'
    Prepare-CacheSlot $slotX $Phase
    Prepare-CacheSlot $slotY $Phase
    if ($InitialSetup) { Assert-Budget -Setup; $report.setup_elapsed_ms=$script:stageClock.ElapsedMilliseconds }
    $preparedX=New-OwnedAnalyzeStartInfo 'X' $slotX
    $preparedY=New-OwnedAnalyzeStartInfo 'Y' $slotY
    # This single exact triad check binds BOTH owned sources and cache roles
    # immediately before the two-child experiment. Concurrent launches are
    # back-to-back; no expensive query inserted between launch calls.
    Assert-OwnedTriad
    Assert-Budget -BeforeChild
    $joint=[Diagnostics.Stopwatch]::StartNew()
    $a=$null;$b=$null;$overlapObserved=$false
    try {
        $a=Start-OwnedAnalyze $preparedX
        if ($Method -ceq 'sequential') {
            Wait-OwnedChild $a 120000
            Assert-OwnedTriad
            Assert-OrdinaryDirectory $slotY
            $b=Start-OwnedAnalyze $preparedY
            Wait-OwnedChild $b 120000
        } else {
            $b=Start-OwnedAnalyze $preparedY
            # X alive after Y launched, then Y still alive: an observed overlap.
            # If either already ended, do not claim simultaneous execution.
            $overlapObserved=(-not $a.process.HasExited -and -not $b.process.HasExited)
            $remaining=[int][Math]::Max(0,120000-$joint.ElapsedMilliseconds)
            Wait-OwnedChild $a $remaining
            $remaining=[int][Math]::Max(0,120000-$joint.ElapsedMilliseconds)
            Wait-OwnedChild $b $remaining
        }
        $joint.Stop()
        Assert-OwnedTriad
        # Concurrent per-child terminal wait is not an independent accurate
        # elapsed observation; record NULL wall per child, never sum their peaks.
        $wallX=if ($Method -ceq 'sequential') { $a.clock.ElapsedMilliseconds } else { $null }
        $wallY=if ($Method -ceq 'sequential') { $b.clock.ElapsedMilliseconds } else { $null }
        Read-ChildReceipt $a $Round $Method $Phase $wallX
        Read-ChildReceipt $b $Round $Method $Phase $wallY
        $batches.Add([ordered]@{
            round=$Round;method=$Method;phase=$Phase;processes=2
            raw_batch_wall_ms=$joint.ElapsedMilliseconds
            sequential_active_child_sum_ms=$(if($Method -ceq 'sequential'){$wallX+$wallY}else{$null})
            concurrent_joint_wall_ms=$(if($Method -ceq 'concurrent'){$joint.ElapsedMilliseconds}else{$null})
            concurrent_overlap_observed=$(if($Method -ceq 'concurrent'){$overlapObserved}else{$null})
        })
    } finally { Release-OwnedChildren @($a,$b) }
    Assert-OwnedTriad
    Assert-Seed 'X'
    Assert-Seed 'Y'
}
try {
    Assert-Budget -Setup
    $cache=New-DisposableNtfsVolume $cacheImage 256 'FaddaPerfCache' 'G'
    Assert-Budget -Setup
    $sourceX=New-DisposableNtfsVolume $xImage 4096 'FaddaPerfScan' 'X'
    Assert-Budget -Setup
    $sourceY=New-DisposableNtfsVolume $yImage 4096 'FaddaPerfScan' 'Y'
    Assert-Budget -Setup
    Assert-OwnedTriad
    foreach ($letter in @('X','Y')) {
        Assert-OwnedTriad
        & fsutil.exe usn createjournal m=33554432 a=8388608 ('{0}:' -f $letter) | Out-Host
        $created=$LASTEXITCODE
        Assert-OwnedTriad
        & fsutil.exe usn queryjournal ('{0}:' -f $letter) | Out-Host
        $queried=$LASTEXITCODE
        Assert-OwnedTriad
        if ($created -ne 0 -or $queried -ne 0) { throw 'Reviewed source USN unavailable' }
    }
    Populate-Source 'X'
    Populate-Source 'Y'
    # Fixed AB/BA; each cold process uses a separate new G: cache root, then
    # corresponding warm reuses only that root. No cache flush or alternate scale.
    Invoke-ScopedBatch 1 'sequential' 'cold' -InitialSetup
    Invoke-ScopedBatch 1 'sequential' 'warm'
    Invoke-ScopedBatch 1 'concurrent' 'cold'
    Invoke-ScopedBatch 1 'concurrent' 'warm'
    Invoke-ScopedBatch 2 'concurrent' 'cold'
    Invoke-ScopedBatch 2 'concurrent' 'warm'
    Invoke-ScopedBatch 2 'sequential' 'cold'
    Invoke-ScopedBatch 2 'sequential' 'warm'
    Assert-OwnedTriad
    $qualified=($script:witnessChecks -eq 32 -and $batches.Count -eq 8 -and
        (Test-R39TwoSourceCoverage ($rows.ToArray())))
    if (-not $qualified) { throw 'Reviewed two-source repeat coverage did not qualify' }
} catch {
    $report.reason=$_.Exception.Message
} finally {
    $detached=0
    try {
        if (-not $qualified) { throw 'Reviewed triad or trial not fully qualified' }
        Assert-OwnedTriad
        foreach ($lease in @(
            @{image=$xImage;expected=$sourceX;label='FaddaPerfScan'},
            @{image=$yImage;expected=$sourceY;label='FaddaPerfScan'},
            @{image=$cacheImage;expected=$cache;label='FaddaPerfCache'}
        )) {
            $live=Get-VerifiedFixtureVolume $lease.image $lease.label
            Assert-R39ReviewedPerfVolume $lease.expected $live $lease.label $env:SystemDrive
            Dismount-DiskImage -ImagePath $lease.image -ErrorAction Stop | Out-Null
            $after=Get-DiskImage -ImagePath $lease.image -ErrorAction Stop
            if ($after.Attached) { throw 'Reviewed image detach not confirmed' }
            $detached++
        }
    } catch { Write-Warning 'Reviewed image cleanup not completely verified; no further detach attempted' }
    $report.detached_images_verified=$detached
    $report.triad_rechecks=$script:guardChecks
    $report.witness_checks=$script:witnessChecks
    $report.guarded_stage_elapsed_ms=$script:stageClock.ElapsedMilliseconds
    $report.rows=$rows.ToArray()
    $report.batches=$batches.ToArray()
    $report.qualified=$qualified -and $detached -eq 3
    $report.cold_overlap_observed_both_rounds=(@($batches | Where-Object { $_.method -ceq 'concurrent' -and $_.phase -ceq 'cold' -and $_.concurrent_overlap_observed -eq $true }).Count -eq 2)
    $report.warm_overlap_observed_both_rounds=(@($batches | Where-Object { $_.method -ceq 'concurrent' -and $_.phase -ceq 'warm' -and $_.concurrent_overlap_observed -eq $true }).Count -eq 2)
    Write-Output ('R39_TWO_SOURCE_REVIEW_JSON='+($report|ConvertTo-Json -Depth 7 -Compress))
    if (-not $report.qualified) { throw 'Reviewed two-source comparison did not qualify' }
    Write-Output 'R39_TWO_SOURCE_REVIEW_PASS'
}
