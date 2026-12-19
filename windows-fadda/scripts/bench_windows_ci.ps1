# Informational benchmark. Never targets an existing, caller-supplied, or host volume.
# Only the synthetic workflow on a GitHub-hosted Windows VM is supported.
param(
    [Parameter(Mandatory)][string]$RunnerEnvironment,
    [switch]$VerifyUsnMutations,
    [switch]$VerifyRecommendations,
    [switch]$VerifyAnalyzePhases,
    [switch]$WalkProfile,
    [switch]$WalkAb,
    [switch]$WalkRepeat,
    [ValidateSet('smoke', 'scale50k')][string]$RecommendationProfile = 'smoke',
    [ValidateSet('smoke', 'large')][string]$UsnMutationProfile = 'smoke',
    [ValidateSet('none', 'producer', 'consumer')][string]$LocalMigrationRole = 'none'
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
if (-not $IsWindows -or $env:GITHUB_ACTIONS -ne 'true' -or
    $RunnerEnvironment -ne 'github-hosted' -or -not $env:RUNNER_TEMP) {
    throw 'This benchmark requires a disposable GitHub-hosted Windows runner'
}
if ($VerifyUsnMutations -and $VerifyRecommendations) {
    throw 'Choose one acceptance fixture per invocation'
}
# Existing phase opt-in plus ordinary scale50k selects one A receipt; no profiler is allowed.
if ($VerifyAnalyzePhases -and (-not $VerifyRecommendations -or
    $WalkProfile -or $WalkAb -or $WalkRepeat -or $LocalMigrationRole -cne 'none')) {
    throw 'Analyze phase evidence is restricted to the ordinary hosted recommendation walk'
}
if ($WalkRepeat -and -not $WalkAb) {
    throw 'Walk repeats require the hosted correctness and A/B controls'
}
if ($WalkAb -and -not $WalkProfile) {
    throw 'Walk A/B is restricted to the optional hosted walk profiling lane'
}
if ($WalkProfile -and (-not $VerifyRecommendations -or $RecommendationProfile -ne 'scale50k')) {
    throw 'Walk profiling is restricted to hosted scale50k recommendation acceptance'
}
if (-not $VerifyRecommendations -and $RecommendationProfile -ne 'smoke') {
    throw 'The scale50k profile is for recommendation acceptance only'
}
if (-not $VerifyUsnMutations -and $UsnMutationProfile -ne 'smoke') {
    throw 'The large profile is for correctness acceptance, not performance benchmarking'
}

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
    $partition = if ($requiredLetter) {
        New-Partition -DiskNumber $disk.Number -UseMaximumSize -DriveLetter $requiredLetter
    } else {
        New-Partition -DiskNumber $disk.Number -UseMaximumSize -AssignDriveLetter
    }
    [void](Format-Volume -Partition $partition -FileSystem NTFS -NewFileSystemLabel $label -Confirm:$false)
    Get-VerifiedFixtureVolume $imagePath $label
}

# The split migration roles reuse the same provisioner and fixture checks
# below no caller-supplied drive/file path. They never initialize Fadda's CLI.
if ($LocalMigrationRole -ne 'none') {
    if ($VerifyUsnMutations -or $VerifyRecommendations -or $WalkProfile -or $WalkAb -or $WalkRepeat -or
        $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or
        $env:RUNNER_OS -cne 'Windows' -or $env:RUNNER_ARCH -cne 'X64' -or
        $env:GITHUB_REF -cne 'refs/heads/dot/fadda-quality-overhaul' -or
        $env:GITHUB_SHA -cnotmatch '^[0-9a-f]{40}$' -or
        $env:GITHUB_RUN_ID -cnotmatch '^[1-9][0-9]*$' -or $env:GITHUB_RUN_ATTEMPT -cnotmatch '^[1-9][0-9]*$') {
        throw 'Invalid hosted local migration workflow context'
    }
    $head = (& git -C (Split-Path -Parent $PSScriptRoot) rev-parse HEAD | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $head -cne $env:GITHUB_SHA) { throw 'Migration checkout changed' }
    if ((Get-PSDrive -Name 'G' -ErrorAction SilentlyContinue) -or (Test-Path -LiteralPath 'G:\')) {
        throw 'G: is already present; no migration fixture was provisioned'
    }
    $nonce = [Guid]::NewGuid().ToString('N')
    $work = Join-Path $env:RUNNER_TEMP ('fadda-migration-' + $nonce)
    $receipt = Join-Path $env:RUNNER_TEMP 'fadda-local-migration-role.json'
    if ((Test-Path -LiteralPath $work) -or (Test-Path -LiteralPath $receipt)) {
        throw 'Refusing to reuse migration fixture state'
    }
    [void](New-Item -ItemType Directory -Path $work -ErrorAction Stop)
    $dataImage = Join-Path $work 'migration.vhdx'
    $label = 'FaddaMigrationCi'
    $ownerPath = 'G:\fadda-owner.txt'
    $report = [ordered]@{
        commit_sha = $head
        run_id = $env:GITHUB_RUN_ID
        run_attempt = $env:GITHUB_RUN_ATTEMPT
        runner_arch = $env:RUNNER_ARCH
        runner_image = $env:ImageOS
        runner_image_version = $env:ImageVersion
        rustc = (& rustc --version | Out-String).Trim()
        stage = 'local-migration-provision'
        passed = $false
    }
    try {
        $owned = New-DisposableNtfsVolume $dataImage 256 $label 'G'
        function Assert-OwnedVolumes([switch]$CheckNonce) {
            $live = Get-VerifiedFixtureVolume $dataImage $label
            if ($live.DriveLetter -cne 'G' -or $live.UniqueId -cne $owned.UniqueId) {
                throw 'Migration fixture volume identity changed'
            }
            if ($CheckNonce) {
                $marker = Get-Item -LiteralPath $ownerPath -Force
                if ($marker.PSIsContainer -or ($marker.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
                    [IO.File]::ReadAllText($ownerPath) -cne $nonce) {
                    throw 'Migration fixture owner changed'
                }
            }
        }
        Assert-OwnedVolumes
        $handle = [IO.File]::Open($ownerPath, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
        try {
            $token = [Text.Encoding]::ASCII.GetBytes($nonce)
            $handle.Write($token, 0, $token.Length)
        } finally { $handle.Dispose() }
        Assert-OwnedVolumes -CheckNonce
        . (Join-Path $PSScriptRoot 'assert_local_migration_ci.ps1')
        Test-FaddaLocalMigrationFixture $work $nonce $report -Role $LocalMigrationRole
        Assert-OwnedVolumes -CheckNonce
        $report.stage = 'passed'
        $report.passed = $true
    } catch {
        throw ('Synthetic migration role failed during ' + $report.stage)
    } finally {
        # Dismount only this invocation's unique image file, never a letter.
        if (Test-Path -LiteralPath $dataImage) {
            $image = Get-DiskImage -ImagePath $dataImage -ErrorAction SilentlyContinue
            if ($image -and $image.Attached) { Dismount-DiskImage -ImagePath $dataImage | Out-Null }
        }
        $report | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $receipt -Encoding utf8
    }
    return
}

$exe = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\target\release\fadda.exe')).Path
$phaseProvenance = $null
if ($VerifyAnalyzePhases) {
    if ($env:RUNNER_ARCH -cne 'X64' -or -not $env:GITHUB_REPOSITORY -or
        $env:GITHUB_REF -cne 'refs/heads/dot/fadda-quality-overhaul' -or
        $env:GITHUB_WORKFLOW_REF -cne "$env:GITHUB_REPOSITORY/.github/workflows/verify-recommendations.yml@$env:GITHUB_REF") {
        throw 'Analyze phase evidence requires the scoped hosted recommendation workflow'
    }
    . (Join-Path $PSScriptRoot 'assert_recommendations_ci.ps1')
    $checkoutSha = (& git -C (Split-Path -Parent $PSScriptRoot) rev-parse HEAD 2>$null | Out-String).Trim()
    if ($LASTEXITCODE -ne 0) { throw 'Analyze phase checkout could not be verified' }
}
$work = Join-Path $env:RUNNER_TEMP ('fadda-perf-' + [guid]::NewGuid().ToString('N'))
$outputName = if ($VerifyRecommendations) { 'fadda-recommendation-acceptance.json' }
elseif ($VerifyUsnMutations) { 'fadda-usn-acceptance.json' }
else { 'fadda-perf.json' }
$output = Join-Path $env:RUNNER_TEMP $outputName
$scanImage = Join-Path $work 'synthetic-source.vhdx'
$dataImage = Join-Path $work 'scan-cache.vhdx'
$recommendationImage = Join-Path $work 'recommendation-source-b.vhdx'
[void][IO.Directory]::CreateDirectory($work)

$groups = 512
$filesPerGroup = 16
$payload = [byte[]]::new(1024)
$payload[0] = 97
$samples = [Collections.Generic.List[object]]::new()
$exeSha = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
if ($VerifyAnalyzePhases) {
    $phaseProvenance = New-FaddaAnalyzePhaseProvenance $checkoutSha $env:GITHUB_SHA $env:GITHUB_WORKFLOW_SHA $env:GITHUB_RUN_ID $env:GITHUB_RUN_ATTEMPT $exeSha
}
$report = [ordered]@{
    schema_version = 1
    commit_sha = $env:GITHUB_SHA
    executable_sha256 = $exeSha
    rustc = (& rustc --version | Out-String).Trim()
    runner_os = $env:RUNNER_OS
    runner_arch = $env:RUNNER_ARCH
    runner_image = $env:ImageOS
    runner_image_version = $env:ImageVersion
    cpu = [Environment]::GetEnvironmentVariable('PROCESSOR_IDENTIFIER')
    logical_processors = [Environment]::ProcessorCount
    fixture = 'NTFS VHDX; 512 directories of 16 synthetic files at 1024 bytes each'
    fixture_files = $groups * $filesPerGroup
    fixture_payload_bytes = $groups * $filesPerGroup * $payload.Length
    os_file_cache = 'not flushed or controlled; materializing the fixture can warm it before run 1'
    cold_definition = 'no Fadda index; fresh process'
    warm_definition = 'existing verified Fadda index; fresh process; no deliberate fixture mutations'
    private_commit_definition = 'peak process commit charge, not bytes actually paged out'
    usn_journal_available = $false
    comparable = $false
    reason = $null
    cold_analyze_ms = $null
    warm_median_analyze_ms = $null
    samples = @()
}

if ($VerifyRecommendations) {
    $report = [ordered]@{
        schema_version = 2
        commit_sha = $report.commit_sha
        executable_sha256 = $report.executable_sha256
        rustc = $report.rustc
        runner_image = $report.runner_image
        runner_image_version = $report.runner_image_version
        logical_processors = $report.logical_processors
        profile = $RecommendationProfile
        hosted_walk_profile = [bool]$WalkProfile
        hosted_walk_ab = [bool]$WalkAb
        hosted_walk_repeat = [bool]$WalkRepeat
        source_image_mib = if ($RecommendationProfile -eq 'scale50k') { 512 } else { 256 }
        passed = $false
        stage = 'provision'
        fixture = 'two synthetic NTFS profile subtrees, independently analyzed; only the separate public advisory is evaluated for observations'
        cache = 'fresh Fadda storage per Analyze source; advisory must not create storage; OS file cache not flushed or controlled'
        timing = if ($RecommendationProfile -eq 'scale50k') {
            'fresh process wall excludes fixture verification; joint envelope includes hosted ownership checks, not UI paint'
        } else {
            'Analyze and advisory process wall are separate; each two-source wall includes its own inter-run validation; not UI paint'
        }
        private_commit_definition = 'peak process commit charge, not bytes paged out'
        sources = @()
        first_completed_analyze_process_wall_ms = $null
        two_source_analyze_sequence_wall_ms = $null
        first_completed_advisory_process_wall_ms = $null
        two_source_advisory_sequence_wall_ms = $null
        native_advisory = $null
        both_sources_unchanged = $null
    }
}

$oldData = $env:FADDA_DATA_DIR
$oldMetrics = $env:FADDA_CAPTURE_ANALYZE_METRICS
$oldFixtureCapture = $env:FADDA_CAPTURE_USN_FIXTURE
$oldWalkProfile = $env:FADDA_CI_WALK_PROFILE
$oldWalkGuid = $env:FADDA_CI_WALK_GUID
$oldWalkVariant = $env:FADDA_CI_WALK_VARIANT
$oldWalkRepeatSlot = $env:FADDA_CI_WALK_REPEAT_SLOT
try {
    $env:FADDA_CI_WALK_PROFILE = $null
    $env:FADDA_CI_WALK_GUID = $null
    $env:FADDA_CI_WALK_VARIANT = $null
    $env:FADDA_CI_WALK_REPEAT_SLOT = $null
    if ($VerifyRecommendations) {
        foreach ($letter in @('G', 'X', 'Y')) {
            if ((Get-PSDrive -Name $letter -ErrorAction SilentlyContinue) -or
                (Test-Path -LiteralPath ('{0}:\' -f $letter))) {
                throw 'Required fixture drive letter is already occupied'
            }
        }
        $data = New-DisposableNtfsVolume $dataImage 256 'FaddaPerfCache' 'G'
        $sourceA = New-DisposableNtfsVolume $scanImage $report.source_image_mib 'FaddaRecA' 'X'
        $sourceB = New-DisposableNtfsVolume $recommendationImage $report.source_image_mib 'FaddaRecB' 'Y'
        if (-not $VerifyAnalyzePhases) { . (Join-Path $PSScriptRoot 'assert_recommendations_ci.ps1') }
        Test-FaddaRecommendationFixtures $exe $work $dataImage $data $scanImage $sourceA $recommendationImage $sourceB $report $RecommendationProfile -WalkProfile:$WalkProfile -WalkAb:$WalkAb -WalkRepeat:$WalkRepeat -AnalyzePhaseProvenance $phaseProvenance
        return
    }
    # Fadda persists only to G:. Refuse any existing G: instead of reusing it.
    if (Test-Path 'G:\') { throw 'G: is already in use; benchmark did not touch it' }
    $largeAcceptance = $VerifyUsnMutations -and $UsnMutationProfile -eq 'large'
    $dataMiB = if ($largeAcceptance) { 512 } else { 256 }
    $scanMiB = if ($largeAcceptance) { 2048 } else { 512 }
    $data = New-DisposableNtfsVolume $dataImage $dataMiB 'FaddaPerfCache' 'G'
    if ($data.DriveLetter -ne 'G') { throw 'Benchmark cache is not on verified G:' }
    $scan = New-DisposableNtfsVolume $scanImage $scanMiB 'FaddaPerfScan'
    if ($scan.DriveLetter -eq $data.DriveLetter) { throw 'Scan and cache volumes must be distinct' }
    $scanMount = "{0}:" -f $scan.DriveLetter
    $scanRoot = "$scanMount\"
    $env:FADDA_DATA_DIR = Join-Path ("{0}:\" -f $data.DriveLetter) 'FaddaCache'
    $env:FADDA_CAPTURE_ANALYZE_METRICS = '1'
    [void][IO.Directory]::CreateDirectory($env:FADDA_DATA_DIR)

    # USN can be disabled on a newly formatted NTFS volume. Touch only the verified fixture.
    & fsutil.exe usn createjournal m=33554432 a=8388608 $scanMount | Out-Host
    $createExit = $LASTEXITCODE
    & fsutil.exe usn queryjournal $scanMount | Out-Host
    $report.usn_journal_available = $createExit -eq 0 -and $LASTEXITCODE -eq 0
    if (-not $report.usn_journal_available) {
        Write-Warning 'USN journal was unavailable on the disposable fixture; collecting observed modes only'
    }

    if ($VerifyUsnMutations) {
        if (-not $report.usn_journal_available) {
            throw 'USN journal was unavailable for the acceptance fixture'
        }
        . (Join-Path $PSScriptRoot 'assert_warm_usn_ci.ps1')
        $report = Test-FaddaWarmUsn $exe $scanImage $scan $dataImage $data $env:FADDA_DATA_DIR $UsnMutationProfile
        return
    }

    $fixture = Join-Path $scanRoot 'synthetic'
    for ($group = 0; $group -lt $groups; $group++) {
        $dir = Join-Path $fixture ('group-{0:D4}' -f $group)
        [void][IO.Directory]::CreateDirectory($dir)
        for ($file = 0; $file -lt $filesPerGroup; $file++) {
            [IO.File]::WriteAllBytes((Join-Path $dir ('item-{0:D2}.bin' -f $file)), $payload)
        }
    }

    $reportPath = Join-Path $env:FADDA_DATA_DIR 'last_scan_completeness.json'
    $telemetryPath = Join-Path $env:FADDA_DATA_DIR 'analyze_benchmark.json'
    for ($run = 1; $run -le 4; $run++) {
        $current = Get-VerifiedFixtureVolume $scanImage 'FaddaPerfScan'
        if ($current.DriveLetter -ne $scan.DriveLetter -or $current.UniqueId -ne $scan.UniqueId) {
            throw 'Synthetic volume identity changed before launch'
        }
        # Never parse a previous invocation's outputs after a failure.
        foreach ($oldReport in @($reportPath, $telemetryPath)) {
            if (Test-Path -LiteralPath $oldReport) {
                Remove-Item -LiteralPath $oldReport
            }
        }
        $wall = [Diagnostics.Stopwatch]::StartNew()
        $p = Start-Process -FilePath $exe -ArgumentList @('--analyze', $scanRoot) -PassThru
        try {
            # Hung-process protection only; not a performance threshold.
            if (-not $p.WaitForExit(120000)) {
                $p.Kill()
                $p.WaitForExit()
                throw 'Analyze did not exit within the operational safety timeout'
            }
            $wall.Stop()
            if ($p.ExitCode -ne 0) { throw "Analyze exited $($p.ExitCode)" }
        } finally {
            $p.Dispose()
        }
        $scanReport = Get-Content -LiteralPath $reportPath -Raw | ConvertFrom-Json
        $telemetry = Get-Content -LiteralPath $telemetryPath -Raw | ConvertFrom-Json
        if ($scanReport.target_root -ne $scanRoot -or $null -eq $telemetry.analyze_elapsed_ms) {
            throw 'Benchmark output did not match the synthetic scan root'
        }
        $requested = if ($run -eq 1) { 'MFT_DIRECT' } else { 'USN_INCREMENTAL' }
        $samples.Add([ordered]@{
            run = $run
            requested_mode = $requested
            actual_mode = $scanReport.scan_mode
            base_index_mode = $scanReport.base_index_mode
            wall_ms = $wall.ElapsedMilliseconds
            analyze_ms = $telemetry.analyze_elapsed_ms
            peak_working_set_bytes = $telemetry.peak_working_set_bytes
            peak_private_commit_bytes = $telemetry.peak_private_commit_bytes
            indexed_files = $scanReport.indexed_files
            indexed_dirs = $scanReport.indexed_dirs
            mft_total_records = $scanReport.mft_total_records
            mft_records_read = $scanReport.mft_records_read
            usn_records_applied = $scanReport.usn_records_applied
            index_db_bytes = $scanReport.index_db_bytes
        })
    }

    $cold = $samples[0]
    $mixed = @($samples | Where-Object { $_.requested_mode -ne $_.actual_mode })
    if (-not $report.usn_journal_available -or $mixed.Count -ne 0 -or
        $cold.mft_total_records -le 0 -or $cold.mft_records_read -ne $cold.mft_total_records -or
        $cold.indexed_files -lt ($groups * $filesPerGroup)) {
        $report.reason = 'MFT/USN mode or fixture coverage did not match the comparable workload'
    } else {
        $report.comparable = $true
        $report.cold_analyze_ms = $cold.analyze_ms
        $warm = @($samples | Select-Object -Skip 1 | ForEach-Object { $_.analyze_ms } | Sort-Object)
        $report.warm_median_analyze_ms = $warm[1]
    }
} catch {
    if ($VerifyRecommendations) {
        # Public CI reports carry case IDs and phase names, not paths or raw process errors.
        throw ('Synthetic recommendation acceptance failed during ' + $report.stage)
    }
    if ($VerifyUsnMutations) {
        $report = [ordered]@{
            commit_sha = $env:GITHUB_SHA
            profile = $UsnMutationProfile
            passed = $false
            reason = $_.Exception.Message
        }
        throw
    }
    $report.reason = $_.Exception.Message
    Write-Warning ("Non-comparable benchmark: {0}" -f $report.reason)
} finally {
    $env:FADDA_DATA_DIR = $oldData
    $env:FADDA_CAPTURE_ANALYZE_METRICS = $oldMetrics
    $env:FADDA_CAPTURE_USN_FIXTURE = $oldFixtureCapture
    $env:FADDA_CI_WALK_PROFILE = $oldWalkProfile
    $env:FADDA_CI_WALK_GUID = $oldWalkGuid
    $env:FADDA_CI_WALK_VARIANT = $oldWalkVariant
    $env:FADDA_CI_WALK_REPEAT_SLOT = $oldWalkRepeatSlot
    foreach ($image in @($scanImage, $recommendationImage, $dataImage)) {
        # Never detach by drive letter or disk number. These paths are unique to this invocation.
        if (Test-Path -LiteralPath $image) {
            Dismount-DiskImage -ImagePath $image -ErrorAction SilentlyContinue | Out-Null
        }
    }
    if (-not $VerifyUsnMutations -and -not $VerifyRecommendations) { $report.samples = $samples.ToArray() }
    $json = $report | ConvertTo-Json -Depth 6
    $json | Set-Content -LiteralPath $output -Encoding utf8
    Write-Output $json
}
