# Bounded baseline/diagnostic cold 262k comparison, existing owned fixture only.
# No arbitrary target or cache path; no user/system/physical source.
param([Parameter(Mandatory)][string]$RunnerEnvironment)
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$false
if (-not $IsWindows -or $RunnerEnvironment -cne 'github-hosted' -or
    $env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or
    $env:RUNNER_OS -cne 'Windows' -or $env:RUNNER_ARCH -cne 'X64' -or
    $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or $env:GITHUB_EVENT_NAME -cne 'push' -or
    $env:GITHUB_REF -cne 'refs/heads/dot/fadda-owned-262k-chunk-ab-20261225' -or
    $env:GITHUB_WORKFLOW_REF -cne "$env:GITHUB_REPOSITORY/.github/workflows/r39-owned-262k-chunk-ab.yml@$env:GITHUB_REF" -or
    $env:GITHUB_SHA -cnotmatch '^[0-9a-f]{40}$' -or $env:GITHUB_WORKFLOW_SHA -cne $env:GITHUB_SHA -or
    $env:GITHUB_RUN_ID -cnotmatch '^[1-9][0-9]*$' -or $env:GITHUB_RUN_ATTEMPT -cnotmatch '^[1-9][0-9]*$' -or
    $env:SystemDrive -notmatch '^[A-Za-z]:$' -or -not $env:RUNNER_TEMP) {
    throw 'Reviewed 262k MFT phase comparison context refused'
}
$checkout=Split-Path -Parent $PSScriptRoot
$head=(& git -C $checkout rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $head -cne $env:GITHUB_SHA) { throw 'Reviewed checkout changed' }
$parent=(& git -C $checkout rev-parse 'HEAD^' | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $parent -cne '03c532fa072d45b40f754f82a26f97e702e239bd') {
    throw 'Reviewed chunk comparison not based on exact prior 262k coarse timing proof'
}
foreach ($name in @('FADDA_DATA_DIR','FADDA_CAPTURE_ANALYZE_METRICS','FADDA_CAPTURE_USN_FIXTURE',
    'FADDA_CI_WALK_PROFILE','FADDA_CI_WALK_GUID','FADDA_CI_WALK_VARIANT','FADDA_CI_WALK_REPEAT_SLOT','FADDA_CI_MFT_PROFILE','FADDA_CI_MFT_CHUNK')) {
    if (Test-Path -LiteralPath "Env:$name") { throw 'Unexpected inherited fixture environment' }
}
foreach ($letter in @('G','X')) {
    if ((Get-PSDrive -Name $letter -ErrorAction SilentlyContinue) -or
        (Test-Path -LiteralPath ('{0}:\' -f $letter)) -or "$($letter):" -eq $env:SystemDrive) {
        throw 'G or X already occupied/system; no fixture provisioned'
    }
}
$temp=Get-Item -LiteralPath $env:RUNNER_TEMP -Force
$tempRoot=[IO.Path]::GetPathRoot($temp.FullName)
if (-not $temp.PSIsContainer -or ($temp.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
    $tempRoot -cnotmatch '^[A-Z]:\\$' -or $tempRoot.Substring(0,2) -eq $env:SystemDrive) {
    throw 'Reviewed phase fixture requires local non-system runner-temp'
}
$tempDrive=[IO.DriveInfo]::new($tempRoot)
if (-not $tempDrive.IsReady -or $tempDrive.DriveType -ne [IO.DriveType]::Fixed -or
    $tempDrive.AvailableFreeSpace -lt 12GB) { throw 'Reviewed 262k runner-temp capacity refused' }
$tempFree=$tempDrive.AvailableFreeSpace
. (Join-Path $PSScriptRoot 'assert_r39_owned_perf_scope.ps1')
$script:stageClock=[Diagnostics.Stopwatch]::StartNew()
function Assert-Budget([switch]$Setup,[switch]$BeforeChild) {
    $seconds=$script:stageClock.Elapsed.TotalSeconds
    if ($seconds -ge 1080 -or ($Setup -and $seconds -ge 420) -or ($BeforeChild -and $seconds -ge 950)) {
        throw 'Reviewed 262k phase fixture deadline exhausted'
    }
}
# Exact original reviewed provisioner, with its identity-rebinding path fixed on.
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

$work=Join-Path $env:RUNNER_TEMP ('fadda-mft-phase-'+[guid]::NewGuid().ToString('N'))
if (Test-Path -LiteralPath $work) { throw 'Refusing reused fixture directory' }
[void](New-Item -Path $work -ItemType Directory -ErrorAction Stop)
$dataImage=Join-Path $work 'cache.vhdx'
$scanImage=Join-Path $work 'source.vhdx'
$exe=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\target\release\fadda.exe')).Path
$item=Get-Item -LiteralPath $exe -Force
if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Reviewed binary not ordinary' }
$groups=16384
$filesPerGroup=16
$payload=[byte[]]::new(1024)
$payload[0]=97
$script:reviewGuardChecks=0
$script:reviewWitnessChecks=0
$data=$null;$scan=$null
$report=[ordered]@{
    commit_sha=$env:GITHUB_SHA;run_id=$env:GITHUB_RUN_ID;run_attempt=$env:GITHUB_RUN_ATTEMPT
    scope='one owned 262144-file synthetic NTFS source, four index-empty cold 16/32 MiB AB/BA child processes, shared alignment and exact prefix guard'
    fixture_files=262144;fixture_logical_bytes=268435456;fixture_dirs=16384
    source_image_mib=4096;cache_image_mib=256;runner_temp_available_bytes_at_preflight=$tempFree
    setup_deadline_seconds=420;stage_deadline_seconds=1080;before_child_reserve_seconds=130
    runner_image=$env:ImageOS;runner_image_version=$env:ImageVersion;cpu=[Environment]::GetEnvironmentVariable('PROCESSOR_IDENTIFIER')
    logical_processors=[Environment]::ProcessorCount;rustc=(& rustc --version | Out-String).Trim()
    executable_sha256=(Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
    seed_name_length_manifest_sha256=$null;setup_elapsed_ms=$null;guarded_stage_elapsed_ms=$null
    pair_rechecks=0;seed_witness_checks=0;detached_images_verified=0
    os_cache_state='uncontrolled; fixed AB/BA, source seed and witnesses warm cache; no cache flushing'
    phase_scope='coarse existing read/seek chunk including exact prefix guard, combined fixup/parse/ingest, setup/reconcile/aggregate, existing save/report; no per-record clocks; returned bytes not physical IO'
    chunk_experiment='16MiB versus 32MiB synchronous reads; same 64KiB aligned backing slice, authoritative ordered extent prefix only, complete delivery, no fallback, <=320MiB'
    memory_scope='per-process lifetime through post-Analyze sample';whole_volume_manifest_verified=$false
    index_digest_scope='exact generated owned cache index file bytes; no normalization, no payload proof'
    rows=@();qualified=$false;reason=$null
}
$rows=[Collections.Generic.List[object]]::new()
$passed=$false
function Assert-OwnedReviewedPerfVolumes {
    Assert-Budget
    $liveCache=Get-VerifiedFixtureVolume $dataImage 'FaddaPerfCache'
    $liveSource=Get-VerifiedFixtureVolume $scanImage 'FaddaPerfScan'
    Assert-R39ReviewedPerfPair $data $scan $liveCache $liveSource $env:SystemDrive
    if ([string]$liveSource.DriveLetter -cne 'X') { throw 'Reviewed source letter changed' }
    $script:reviewGuardChecks++
}
function Assert-OrdinaryDirectory([string]$Path) {
    $item=Get-Item -LiteralPath $Path -Force
    if (-not $item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Reviewed fixture directory not ordinary'
    }
}
try {
    Assert-Budget -Setup
    $data=New-DisposableNtfsVolume $dataImage 256 'FaddaPerfCache' 'G'
    Assert-Budget -Setup
    $scan=New-DisposableNtfsVolume $scanImage 4096 'FaddaPerfScan' 'X'
    Assert-Budget -Setup
    Assert-OwnedReviewedPerfVolumes
    & fsutil.exe usn createjournal m=33554432 a=8388608 'X:' | Out-Host
    $created=$LASTEXITCODE
    Assert-OwnedReviewedPerfVolumes
    & fsutil.exe usn queryjournal 'X:' | Out-Host
    $queried=$LASTEXITCODE
    if ($created -ne 0 -or $queried -ne 0) { throw 'Reviewed source USN unavailable' }
    Assert-OwnedReviewedPerfVolumes
    $fixture='X:\synthetic'
    if (Test-Path -LiteralPath $fixture) { throw 'Refusing reused seed fixture root' }
    [void](New-Item -Path $fixture -ItemType Directory -ErrorAction Stop)
    Assert-OrdinaryDirectory $fixture
    for ($group=0; $group -lt $groups; $group++) {
        if ($group%128 -eq 0) { Assert-Budget -Setup; Assert-OwnedReviewedPerfVolumes }
        $dir=Join-Path $fixture ('group-{0:D4}' -f $group)
        if (Test-Path -LiteralPath $dir) { throw 'Refusing reused group' }
        [void][IO.Directory]::CreateDirectory($dir)
        Assert-OrdinaryDirectory $dir
        for ($file=0; $file -lt $filesPerGroup; $file++) {
            $filePath=Join-Path $dir ('item-{0:D2}.bin' -f $file)
            $handle=[IO.File]::Open($filePath,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
            try { $handle.Write($payload,0,$payload.Length) } finally { $handle.Dispose() }
        }
    }
    Assert-OwnedReviewedPerfVolumes
    Assert-Budget -Setup
    # Exact prior deterministic name/length manifest and witness, unchanged logic.
    function Get-ManifestDigest([Text.StringBuilder]$Builder) {
        return [Convert]::ToHexString(
            [System.Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($Builder.ToString())))
    }
    $expectedManifest = [Text.StringBuilder]::new()
    for ($g = 0; $g -lt $groups; $g++) {
        $groupName = 'group-{0:D4}' -f $g
        for ($f = 0; $f -lt $filesPerGroup; $f++) {
            $fileName = 'item-{0:D2}.bin' -f $f
            [void]$expectedManifest.Append(('{0}/{1}:{2}' -f $groupName, $fileName, $payload.Length))
            [void]$expectedManifest.Append([char]10)
        }
    }
    $reviewSeedManifestSha256 = Get-ManifestDigest $expectedManifest
    if ($reviewSeedManifestSha256 -cne '5AB5225FAAD2E8D27F3D561E6F8B489A559410C57E973FD6DA494B3509726297') {
        throw 'Reviewed deterministic seed manifest plan did not match'
    }
    function Assert-ReviewedPerfSeed {
        Assert-OwnedReviewedPerfVolumes
        $rootInfo = [IO.DirectoryInfo]::new($fixture)
        if (-not $rootInfo.Exists -or ($rootInfo.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Reviewed seed root witness did not match'
        }
        $groupNames = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
        foreach ($entry in [IO.Directory]::EnumerateFileSystemEntries($fixture)) {
            if (-not $groupNames.Add([IO.Path]::GetFileName($entry))) { throw 'Duplicate seed directory name' }
        }
        if ($groupNames.Count -ne $groups) { throw 'Reviewed seed directory count did not match' }
        $observedManifest = [Text.StringBuilder]::new()
        for ($g = 0; $g -lt $groups; $g++) {
            $groupName = 'group-{0:D4}' -f $g
            if (-not $groupNames.Remove($groupName)) { throw 'Reviewed seed directory name did not match' }
            $dir = Join-Path $fixture $groupName
            $dirInfo = [IO.DirectoryInfo]::new($dir)
            if (-not $dirInfo.Exists -or ($dirInfo.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                throw 'Reviewed seed group witness did not match'
            }
            $fileNames = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
            foreach ($entry in [IO.Directory]::EnumerateFileSystemEntries($dir)) {
                if (-not $fileNames.Add([IO.Path]::GetFileName($entry))) { throw 'Duplicate seed file name' }
            }
            if ($fileNames.Count -ne $filesPerGroup) { throw 'Reviewed seed file count did not match' }
            for ($f = 0; $f -lt $filesPerGroup; $f++) {
                $fileName = 'item-{0:D2}.bin' -f $f
                if (-not $fileNames.Remove($fileName)) { throw 'Reviewed seed file name did not match' }
                $fileInfo = [IO.FileInfo]::new((Join-Path $dir $fileName))
                if (-not $fileInfo.Exists -or ($fileInfo.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
                    $fileInfo.Length -ne $payload.Length) {
                    throw 'Reviewed seed file length witness did not match'
                }
                [void]$observedManifest.Append(('{0}/{1}:{2}' -f $groupName, $fileName, $fileInfo.Length))
                [void]$observedManifest.Append([char]10)
            }
            if ($fileNames.Count -ne 0) { throw 'Unmatched seed file names' }
        }
        if ($groupNames.Count -ne 0 -or (Get-ManifestDigest $observedManifest) -cne $reviewSeedManifestSha256) {
            throw 'Reviewed seed manifest did not match'
        }
        Assert-OwnedReviewedPerfVolumes
        $script:reviewWitnessChecks++
    }
    $report.seed_name_length_manifest_sha256=$reviewSeedManifestSha256
    $order=@('A1','B1','B2','A2')
    for ($run=0;$run -lt $order.Count;$run++) {
        Assert-ReviewedPerfSeed
        $slot=$order[$run]
        $chunkMiB=if ($slot.StartsWith('A',[StringComparison]::Ordinal)) { 16 } else { 32 }
        $cache='G:\FaddaMftChunk-'+$slot
        Assert-OwnedReviewedPerfVolumes
        if (Test-Path -LiteralPath $cache) { throw 'Refusing reused cold index cache' }
        [void](New-Item -Path $cache -ItemType Directory -ErrorAction Stop)
        Assert-OrdinaryDirectory $cache
        if (@([IO.Directory]::EnumerateFileSystemEntries($cache)).Count -ne 0) { throw 'Cold cache not empty' }
        if (([IO.DriveInfo]::new('G:\')).AvailableFreeSpace -lt 32MB) { throw 'Reviewed cache space reserve refused' }
        Assert-OwnedReviewedPerfVolumes
        if ($run -eq 0) { Assert-Budget -Setup; $report.setup_elapsed_ms=$script:stageClock.ElapsedMilliseconds }
        Assert-Budget -BeforeChild
        $psi=[Diagnostics.ProcessStartInfo]::new()
        $psi.FileName=$exe
        $psi.UseShellExecute=$false
        $psi.WorkingDirectory=$PSScriptRoot
        $psi.ArgumentList.Add('--analyze')
        $psi.ArgumentList.Add('X:\')
        $psi.Environment['FADDA_DATA_DIR']=$cache
        $psi.Environment['FADDA_CAPTURE_ANALYZE_METRICS']='1'
        $psi.Environment['FADDA_CI_MFT_PROFILE']='1'
        $psi.Environment['FADDA_CI_MFT_CHUNK']=[string]$chunkMiB
        $wall=[Diagnostics.Stopwatch]::StartNew()
        $p=[Diagnostics.Process]::Start($psi)
        if ($null -eq $p) { throw 'Reviewed owned child launch failed' }
        try {
            if (-not $p.WaitForExit(120000)) {
                $p.Kill();$p.WaitForExit()
                throw 'Reviewed Analyze child exceeded safety timeout'
            }
            $wall.Stop()
            if ($p.ExitCode -ne 0) { throw 'Reviewed Analyze child failed' }
        } finally { $p.Dispose() }
        Assert-ReviewedPerfSeed
        Assert-OwnedReviewedPerfVolumes
        Assert-OrdinaryDirectory $cache
        $scanPath=Join-Path $cache 'last_scan_completeness.json'
        $telemetryPath=Join-Path $cache 'analyze_benchmark.json'
        foreach ($path in @($scanPath,$telemetryPath)) {
            $receiptItem=Get-Item -LiteralPath $path -Force
            if ($receiptItem.PSIsContainer -or ($receiptItem.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                throw 'Reviewed owned receipt not ordinary'
            }
        }
        $scanReport=Get-Content -LiteralPath $scanPath -Raw | ConvertFrom-Json
        $telemetry=Get-Content -LiteralPath $telemetryPath -Raw | ConvertFrom-Json
        if ($scanReport.target_root -cne 'X:\' -or $scanReport.scan_mode -cne 'MFT_DIRECT' -or
            $scanReport.base_index_mode -cne 'MFT_DIRECT' -or $null -eq $scanReport.mft_total_records -or
            $scanReport.mft_total_records -le 0 -or $scanReport.mft_records_read -ne $scanReport.mft_total_records -or
            $null -eq $scanReport.indexed_files -or $scanReport.indexed_files -lt 262144 -or
            $null -eq $scanReport.indexed_dirs -or $scanReport.indexed_dirs -lt 16384 -or
            $null -eq $scanReport.indexed_logical_bytes -or $scanReport.indexed_logical_bytes -lt 268435456 -or
            $null -eq $scanReport.indexed_allocated_bytes -or $scanReport.indexed_allocated_bytes -lt 0 -or
            $null -eq $scanReport.usn_records_applied -or $scanReport.usn_records_applied -ne 0 -or
            $null -eq $scanReport.index_db_bytes -or $scanReport.index_db_bytes -le 0 -or
            $null -eq $telemetry.analyze_elapsed_ms -or $null -eq $telemetry.terminal_return_ns -or
            $null -eq $telemetry.inventory_return_ns -or $telemetry.inventory_return_ns -gt $telemetry.terminal_return_ns -or
            $null -eq $telemetry.peak_working_set_bytes -or $null -eq $telemetry.peak_private_commit_bytes) {
            throw 'Reviewed cold coverage/timing receipt mismatch'
        }
        $profileProperty=$telemetry.PSObject.Properties['ci_mft_profile']
        if ($null -eq $profileProperty -or $null -eq $profileProperty.Value) { throw 'Required chunk profile missing' }
        $profile=$profileProperty.Value
        $keys=@('schema_version','chunks','chunk_read_bytes','processed_records','complete_total_records',
            'setup_ns','read_seek_ns','fixup_parse_ingest_ns','reconcile_volume_ns','aggregate_finish_ns',
            'mft_report_ns','save_index_ns','persist_reports_ns','inventory_measured_sum_ns','index_saved',
            'chunk_cap_bytes','coverage_prefix_bytes','coverage_ranges','record_bytes','sector_bytes','cluster_bytes',
            'ordered_extent_prefix_sha256','authoritative_extents','full_delivery')
        $found=@($profile.PSObject.Properties.Name)
        if ($found.Count -ne $keys.Count -or @($found|Where-Object { $_ -cnotin $keys }).Count -ne 0) {
            throw 'Required profile field scope mismatch'
        }
        if ($profile.schema_version -ne 1 -or $profile.chunks -le 0 -or
            $profile.chunk_cap_bytes -ne ($chunkMiB*1MB) -or
            $profile.coverage_prefix_bytes -le 0 -or $profile.coverage_prefix_bytes -gt 320MB -or
            $profile.chunk_read_bytes -ne $profile.coverage_prefix_bytes -or
            $profile.coverage_ranges -le 0 -or $profile.coverage_ranges -gt 4096 -or
            $profile.ordered_extent_prefix_sha256 -cnotmatch '^[0-9a-f]{64}$' -or
            $profile.authoritative_extents -ne $true -or $profile.full_delivery -ne $true -or
            $profile.record_bytes -le 0 -or $profile.sector_bytes -le 0 -or $profile.sector_bytes -gt 65536 -or
            $profile.cluster_bytes -le 0 -or
            $profile.processed_records -ne $scanReport.mft_records_read -or
            $profile.complete_total_records -ne $scanReport.mft_total_records -or
            $profile.processed_records*$profile.record_bytes -ne $profile.coverage_prefix_bytes -or
            $profile.index_saved -ne $true) { throw 'Reviewed exact chunk/extent/record coverage mismatch' }
        foreach ($key in @('setup_ns','read_seek_ns','fixup_parse_ingest_ns','reconcile_volume_ns','aggregate_finish_ns',
            'mft_report_ns','save_index_ns','persist_reports_ns','inventory_measured_sum_ns')) {
            if ($null -eq $profile.$key -or $profile.$key -lt 0) { throw 'Profile duration unavailable' }
        }
        $sum=$profile.setup_ns+$profile.read_seek_ns+$profile.fixup_parse_ingest_ns+
            $profile.reconcile_volume_ns+$profile.aggregate_finish_ns+$profile.mft_report_ns
        if ($sum -ne $profile.inventory_measured_sum_ns -or $sum -gt $telemetry.inventory_return_ns -or
            $profile.save_index_ns+$profile.persist_reports_ns -gt ($telemetry.terminal_return_ns-$telemetry.inventory_return_ns)) {
            throw 'Profile timing domains do not qualify'
        }
        Assert-OwnedReviewedPerfVolumes
        $index=@(Get-ChildItem -LiteralPath $cache -Filter 'index-*.db' -File -Force)
        if ($index.Count -ne 1 -or ($index[0].Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            $index[0].Length -ne $scanReport.index_db_bytes) { throw 'Reviewed owned saved index identity/length unavailable' }
        $hash=(Get-FileHash -LiteralPath $index[0].FullName -Algorithm SHA256).Hash
        Assert-OwnedReviewedPerfVolumes
        $rows.Add([ordered]@{
            slot=$slot;chunk_mib=$chunkMiB;wall_ms=$wall.ElapsedMilliseconds;analyze_ms=$telemetry.analyze_elapsed_ms
            inventory_return_ns=$telemetry.inventory_return_ns;terminal_return_ns=$telemetry.terminal_return_ns
            peak_working_set_bytes=$telemetry.peak_working_set_bytes;peak_private_commit_bytes=$telemetry.peak_private_commit_bytes
            indexed_files=$scanReport.indexed_files;indexed_dirs=$scanReport.indexed_dirs
            indexed_logical_bytes=$scanReport.indexed_logical_bytes;indexed_allocated_bytes=$scanReport.indexed_allocated_bytes
            mft_total_records=$scanReport.mft_total_records;mft_records_read=$scanReport.mft_records_read
            usn_records_applied=$scanReport.usn_records_applied;index_db_bytes=$scanReport.index_db_bytes
            index_sha256=$hash;profile=$profile
        })
        # Stop immediately if actual normalized ordered extent coverage or
        # exact output digest differs; do not launch another slot.
        $first=$rows[0]
        $r=$rows[$rows.Count-1]
        if ($r.indexed_files -ne $first.indexed_files -or $r.indexed_dirs -ne $first.indexed_dirs -or
            $r.indexed_logical_bytes -ne $first.indexed_logical_bytes -or
            $r.indexed_allocated_bytes -ne $first.indexed_allocated_bytes -or
            $r.mft_total_records -ne $first.mft_total_records -or $r.index_db_bytes -ne $first.index_db_bytes -or
            $r.index_sha256 -cne $first.index_sha256 -or
            $r.profile.ordered_extent_prefix_sha256 -cne $first.profile.ordered_extent_prefix_sha256 -or
            $r.profile.coverage_prefix_bytes -ne $first.profile.coverage_prefix_bytes -or
            $r.profile.coverage_ranges -ne $first.profile.coverage_ranges -or
            $r.profile.record_bytes -ne $first.profile.record_bytes -or
            $r.profile.sector_bytes -ne $first.profile.sector_bytes -or
            $r.profile.cluster_bytes -ne $first.profile.cluster_bytes) {
            throw 'Reviewed exact read coverage or index digest diverged; no subsequent slot'
        }
    }
    Assert-OwnedReviewedPerfVolumes
    if ($rows.Count -ne 4 -or $script:reviewWitnessChecks -ne 8) { throw 'Reviewed cold cohort incomplete' }
    $passed=$true
} catch {
    $report.reason=$_.Exception.Message
} finally {
    $detached=0
    try {
        if (-not $passed -or $null -eq $data -or $null -eq $scan) { throw 'Reviewed pair or benchmark not fully qualified' }
        Assert-OwnedReviewedPerfVolumes
        foreach ($lease in @(
            @{image=$scanImage;expected=$scan;label='FaddaPerfScan'},
            @{image=$dataImage;expected=$data;label='FaddaPerfCache'}
        )) {
            $live=Get-VerifiedFixtureVolume $lease.image $lease.label
            Assert-R39ReviewedPerfVolume $lease.expected $live $lease.label $env:SystemDrive
            Dismount-DiskImage -ImagePath $lease.image -ErrorAction Stop | Out-Null
            $after=Get-DiskImage -ImagePath $lease.image -ErrorAction Stop
            if ($after.Attached) { throw 'Reviewed image detach not confirmed' }
            $detached++
        }
    } catch { Write-Warning 'Reviewed image cleanup not fully verified; no further detach attempted' }
    $report.detached_images_verified=$detached
    $report.pair_rechecks=$script:reviewGuardChecks
    $report.seed_witness_checks=$script:reviewWitnessChecks
    $report.guarded_stage_elapsed_ms=$script:stageClock.ElapsedMilliseconds
    $report.rows=$rows.ToArray()
    $report.qualified=$passed -and $detached -eq 2
    Write-Output ('R39_OWNED_CHUNK_AB_JSON='+($report|ConvertTo-Json -Depth 7 -Compress))
    if (-not $report.qualified) { throw 'Reviewed cold diagnostic cohort did not qualify' }
    Write-Output 'R39_OWNED_CHUNK_AB_PASS'
}
