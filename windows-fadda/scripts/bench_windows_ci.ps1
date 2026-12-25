# Informational benchmark. Never targets an existing, caller-supplied, or host volume.
# Only the synthetic workflow on a GitHub-hosted Windows VM is supported.
param(
    [Parameter(Mandatory)][string]$RunnerEnvironment,
    [switch]$VerifyUsnMutations,
    [switch]$VerifyRecommendations,
    [switch]$VerifyAnalyzePhases,
    [switch]$VerifyOwnedRepeatBenchmark,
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
# Independent reviewed ordinary mode. Existing quality-overhaul gates remain unchanged.
if ($VerifyOwnedRepeatBenchmark) {
    if ($VerifyUsnMutations -or $VerifyRecommendations -or $VerifyAnalyzePhases -or
        $WalkProfile -or $WalkAb -or $WalkRepeat -or $LocalMigrationRole -cne 'none' -or
        $RecommendationProfile -cne 'smoke' -or $UsnMutationProfile -cne 'smoke' -or
        $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:RUNNER_OS -cne 'Windows' -or
        $env:RUNNER_ARCH -cne 'X64' -or $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or
        $env:GITHUB_EVENT_NAME -cne 'push' -or
        $env:GITHUB_REF -cne 'refs/heads/dot/fadda-owned-1048576-native-seed-20261225' -or
        $env:GITHUB_WORKFLOW_REF -cne "$env:GITHUB_REPOSITORY/.github/workflows/r39-owned-1048576-native-seed.yml@$env:GITHUB_REF" -or
        $env:GITHUB_SHA -cnotmatch '^[0-9a-f]{40}$' -or $env:GITHUB_WORKFLOW_SHA -cne $env:GITHUB_SHA -or
        $env:GITHUB_RUN_ID -cnotmatch '^[1-9][0-9]*$' -or $env:GITHUB_RUN_ATTEMPT -cnotmatch '^[1-9][0-9]*$') {
        throw 'Invalid reviewed ordinary benchmark workflow context'
    }
    $checkout = Split-Path -Parent $PSScriptRoot
    $reviewHead = (& git -C $checkout rev-parse HEAD | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $reviewHead -cne $env:GITHUB_SHA) { throw 'Reviewed benchmark checkout changed' }
    $reviewParent = (& git -C $checkout rev-parse 'HEAD^' | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $reviewParent -cne '44e2435820a153971313d5ae8c67f385992c6287') {
        throw 'Reviewed native seed retry must be directly based on the recorded 1M setup refusal'
    }
    foreach ($name in @('FADDA_DATA_DIR', 'FADDA_CAPTURE_ANALYZE_METRICS', 'FADDA_CAPTURE_USN_FIXTURE',
        'FADDA_CI_WALK_PROFILE', 'FADDA_CI_WALK_GUID', 'FADDA_CI_WALK_VARIANT', 'FADDA_CI_WALK_REPEAT_SLOT',
        'FADDA_REVIEW_SEED_BUDGET_MS')) {
        if (Test-Path -LiteralPath "Env:$name") { throw 'Unexpected inherited fixture environment' }
    }
    if ((Get-PSDrive -Name 'G' -ErrorAction SilentlyContinue) -or (Test-Path -LiteralPath 'G:\')) {
        throw 'G: is already occupied; no reviewed benchmark image provisioned'
    }
    # The retry writer has exactly one built-in root; no arbitrary mount or path.
    if ((Get-PSDrive -Name 'X' -ErrorAction SilentlyContinue) -or (Test-Path -LiteralPath 'X:\') -or
        $env:SystemDrive -eq 'X:') {
        throw 'X: is occupied or is system; no reviewed benchmark image provisioned'
    }
    # Preflight only the local non-system runner-temp backing volume, not a
    # user or system drive. The two dynamic images have a combined 16640 MiB
    # maximum; keep a conservative >=48 GiB available before any image.
    $reviewTemp = Get-Item -LiteralPath $env:RUNNER_TEMP -Force
    $reviewTempRoot = [IO.Path]::GetPathRoot($reviewTemp.FullName)
    if (-not $reviewTemp.PSIsContainer -or ($reviewTemp.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        $reviewTempRoot -cnotmatch '^[A-Z]:\\$' -or
        $reviewTempRoot.Substring(0, 2) -eq $env:SystemDrive) {
        throw 'Reviewed scale requires an ordinary local non-system runner-temp directory'
    }
    $reviewDriveInfo = [IO.DriveInfo]::new($reviewTempRoot)
    if (-not $reviewDriveInfo.IsReady -or $reviewDriveInfo.DriveType -ne [IO.DriveType]::Fixed -or
        $reviewDriveInfo.AvailableFreeSpace -lt 48GB) {
        throw 'Reviewed scale runner-temp space preflight failed'
    }
    $reviewTempFreeBytes = $reviewDriveInfo.AvailableFreeSpace
    . (Join-Path $PSScriptRoot 'assert_r39_owned_perf_scope.ps1')
    . (Join-Path $PSScriptRoot 'assert_r39_review_deadline.ps1')
    # This larger predeclared fixture must fit the existing hosted job cap.
    # No new benchmark scope is substituted if the deadline is exceeded.
    $script:reviewStageClock = [Diagnostics.Stopwatch]::StartNew()
    $script:reviewSetupElapsedMs = $null
    $script:reviewSeedGeneratorSha = $null
    $script:reviewSeedProvisionElapsedMs = $null
    $script:reviewSeedGeneratorExit = $null
    function Assert-ReviewedPerfBudget([switch]$Setup, [switch]$BeforeChild) {
        Assert-R39ReviewDeadline $script:reviewStageClock.Elapsed.TotalSeconds -Setup:$Setup -BeforeChild:$BeforeChild
    }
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
if ($VerifyOwnedRepeatBenchmark -and ((Test-Path -LiteralPath $work) -or (Test-Path -LiteralPath $output))) {
    throw 'Refusing to reuse reviewed benchmark fixture or receipt'
}
[void][IO.Directory]::CreateDirectory($work)

$groups = if ($VerifyOwnedRepeatBenchmark) { 65536 } else { 512 }
$filesPerGroup = 16
$payload = [byte[]]::new(1024)
$payload[0] = 97
$samples = [Collections.Generic.List[object]]::new()
$reviewRows = [Collections.Generic.List[object]]::new()
$script:reviewGuardChecks = 0
$script:reviewWitnessChecks = 0
$reviewPassed = $false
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
    fixture = if ($VerifyOwnedRepeatBenchmark) {
        'NTFS VHDX; 65536 directories of 16 synthetic files at 1024 bytes each'
    } else {
        'NTFS VHDX; 512 directories of 16 synthetic files at 1024 bytes each'
    }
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
    $scanMiB = if ($largeAcceptance) { 2048 } elseif ($VerifyOwnedRepeatBenchmark) { 16384 } else { 512 }
    if ($VerifyOwnedRepeatBenchmark) { Assert-ReviewedPerfBudget -Setup }
    $data = New-DisposableNtfsVolume $dataImage $dataMiB 'FaddaPerfCache' 'G'
    if ($VerifyOwnedRepeatBenchmark) { Assert-ReviewedPerfBudget -Setup }
    if ($data.DriveLetter -ne 'G') { throw 'Benchmark cache is not on verified G:' }
    $scan = if ($VerifyOwnedRepeatBenchmark) {
        New-DisposableNtfsVolume $scanImage $scanMiB 'FaddaPerfScan' 'X'
    } else { New-DisposableNtfsVolume $scanImage $scanMiB 'FaddaPerfScan' }
    if ($VerifyOwnedRepeatBenchmark) { Assert-ReviewedPerfBudget -Setup }
    if ($scan.DriveLetter -eq $data.DriveLetter) { throw 'Scan and cache volumes must be distinct' }
    if ($VerifyOwnedRepeatBenchmark) {
        function Assert-OwnedReviewedPerfVolumes {
            Assert-ReviewedPerfBudget
            $liveCache = Get-VerifiedFixtureVolume $dataImage 'FaddaPerfCache'
            $liveSource = Get-VerifiedFixtureVolume $scanImage 'FaddaPerfScan'
            Assert-R39ReviewedPerfPair $data $scan $liveCache $liveSource $env:SystemDrive
            $script:reviewGuardChecks++
        }
        Assert-OwnedReviewedPerfVolumes
    }
    $scanMount = "{0}:" -f $scan.DriveLetter
    $scanRoot = "$scanMount\"
    $env:FADDA_DATA_DIR = Join-Path ("{0}:\" -f $data.DriveLetter) 'FaddaCache'
    $env:FADDA_CAPTURE_ANALYZE_METRICS = '1'
    if ($VerifyOwnedRepeatBenchmark) { Assert-OwnedReviewedPerfVolumes }
    [void][IO.Directory]::CreateDirectory($env:FADDA_DATA_DIR)
    if ($VerifyOwnedRepeatBenchmark) { Assert-OwnedReviewedPerfVolumes }

    # USN can be disabled on a newly formatted NTFS volume. Touch only the verified fixture.
    & fsutil.exe usn createjournal m=33554432 a=8388608 $scanMount | Out-Host
    $createExit = $LASTEXITCODE
    if ($VerifyOwnedRepeatBenchmark) { Assert-OwnedReviewedPerfVolumes }
    & fsutil.exe usn queryjournal $scanMount | Out-Host
    $report.usn_journal_available = $createExit -eq 0 -and $LASTEXITCODE -eq 0
    if ($VerifyOwnedRepeatBenchmark) {
        Assert-OwnedReviewedPerfVolumes
        if (-not $report.usn_journal_available) { throw 'Reviewed fixture USN journal unavailable' }
    }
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
    if ($VerifyOwnedRepeatBenchmark) {
        Assert-OwnedReviewedPerfVolumes
        if (Test-Path -LiteralPath $fixture) { throw 'Refusing to reuse seed fixture subtree' }
        Assert-ReviewedPerfBudget -Setup
        if ($scan.DriveLetter -ne 'X' -or $fixture -cne 'X:\synthetic') {
            throw 'Reviewed seed fixed owned root did not match'
        }
        $seedExe = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\target\release\r39_review_seed.exe')).Path
        $seedItem = Get-Item -LiteralPath $seedExe -Force
        if ($seedItem.PSIsContainer -or ($seedItem.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Reviewed seed generator is not an ordinary executable'
        }
        $script:reviewSeedGeneratorSha = (Get-FileHash -LiteralPath $seedExe -Algorithm SHA256).Hash
        Assert-OwnedReviewedPerfVolumes
        Assert-ReviewedPerfBudget -Setup
        # No Force and no reuse. The only child working directory is this newly
        # created root of the independently owned, exact verified X: image.
        [void](New-Item -Path $fixture -ItemType Directory -ErrorAction Stop)
        Assert-OwnedReviewedPerfVolumes
        $seedRootInfo = Get-Item -LiteralPath $fixture -Force
        if (-not $seedRootInfo.PSIsContainer -or ($seedRootInfo.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Reviewed seed root is not an ordinary directory'
        }
        Assert-ReviewedPerfBudget -Setup
        # Reserve one additional second for spawn/return; no extension to the
        # prior predeclared 420-second setup boundary.
        $remaining = [int][Math]::Floor(419000 - $script:reviewStageClock.ElapsedMilliseconds)
        if ($remaining -lt 1 -or $remaining -gt 419000) { throw 'Reviewed seed has no setup budget remaining' }
        $env:FADDA_REVIEW_SEED_BUDGET_MS = [string]$remaining
        $seedClock = [Diagnostics.Stopwatch]::StartNew()
        $seedProcess = $null
        try {
            $seedProcess = Start-Process -FilePath $seedExe -WorkingDirectory $fixture -NoNewWindow -PassThru
            $seedTimedOut = -not $seedProcess.WaitForExit($remaining)
            if ($seedTimedOut) {
                # Only this invocation's exact child; no search or other process.
                $seedProcess.Kill()
                $seedProcess.WaitForExit()
            }
            $script:reviewSeedGeneratorExit = $seedProcess.ExitCode
            Assert-OwnedReviewedPerfVolumes
            if ($seedTimedOut) { throw 'Reviewed seed generator exhausted remaining setup budget' }
            if ($script:reviewSeedGeneratorExit -ne 0) { throw 'Reviewed seed generator refused or failed' }
        } finally {
            $script:reviewSeedProvisionElapsedMs = $seedClock.ElapsedMilliseconds
            Remove-Item -LiteralPath 'Env:FADDA_REVIEW_SEED_BUDGET_MS' -ErrorAction SilentlyContinue
            if ($null -ne $seedProcess) { $seedProcess.Dispose() }
        }
    } else {
        for ($group = 0; $group -lt $groups; $group++) {
            $dir = Join-Path $fixture ('group-{0:D4}' -f $group)
            [void][IO.Directory]::CreateDirectory($dir)
            for ($file = 0; $file -lt $filesPerGroup; $file++) {
                [IO.File]::WriteAllBytes((Join-Path $dir ('item-{0:D2}.bin' -f $file)), $payload)
            }
        }
    }

    if ($VerifyOwnedRepeatBenchmark) {
        Assert-ReviewedPerfBudget -Setup
        Assert-OwnedReviewedPerfVolumes
        # Deterministic manifest of the generated subtree only. Match actual
        # enumerated names case-sensitively and actual logical lengths; do
        # not follow reparses or call this payload/file-ID/full-volume proof.
        # All qualification I/O is outside the timed child.
        function Get-ManifestDigest([Text.StringBuilder]$Builder) {
            return [Convert]::ToHexString(
                [System.Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($Builder.ToString())))
        }
        $expectedManifest = [Text.StringBuilder]::new()
        for ($g = 0; $g -lt $groups; $g++) {
            if ($g % 128 -eq 0) { Assert-ReviewedPerfBudget -Setup }
            $groupName = 'group-{0:D4}' -f $g
            for ($f = 0; $f -lt $filesPerGroup; $f++) {
                $fileName = 'item-{0:D2}.bin' -f $f
                [void]$expectedManifest.Append(('{0}/{1}:{2}' -f $groupName, $fileName, $payload.Length))
                [void]$expectedManifest.Append([char]10)
            }
        }
        $reviewSeedManifestSha256 = Get-ManifestDigest $expectedManifest
        if ($reviewSeedManifestSha256 -cne '294D81A917A54B1F6F19543019FA2F861CC91E9A06DB5D8DE802B45CF686071B') {
            throw 'Reviewed deterministic seed manifest plan did not match'
        }
        Assert-ReviewedPerfBudget -Setup
        function Assert-ReviewedPerfSeed([switch]$InitialSetup) {
            Assert-ReviewedPerfBudget -Setup:$InitialSetup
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
                if ($g % 128 -eq 0) { Assert-ReviewedPerfBudget -Setup:$InitialSetup }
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
            Assert-ReviewedPerfBudget -Setup:$InitialSetup
            $script:reviewWitnessChecks++
        }
    }
    $reportPath = Join-Path $env:FADDA_DATA_DIR 'last_scan_completeness.json'
    $telemetryPath = Join-Path $env:FADDA_DATA_DIR 'analyze_benchmark.json'
    for ($run = 1; $run -le 4; $run++) {
        $current = Get-VerifiedFixtureVolume $scanImage 'FaddaPerfScan'
        if ($current.DriveLetter -ne $scan.DriveLetter -or $current.UniqueId -ne $scan.UniqueId) {
            throw 'Synthetic volume identity changed before launch'
        }
        if ($VerifyOwnedRepeatBenchmark) {
            Assert-ReviewedPerfSeed -InitialSetup:($run -eq 1)
            if ($run -eq 1) { $script:reviewSetupElapsedMs = $script:reviewStageClock.ElapsedMilliseconds }
        }
        # Never parse a previous invocation's outputs after a failure.
        foreach ($oldReport in @($reportPath, $telemetryPath)) {
            if (Test-Path -LiteralPath $oldReport) {
                if ($VerifyOwnedRepeatBenchmark) {
                    Assert-OwnedReviewedPerfVolumes
                    $oldItem = Get-Item -LiteralPath $oldReport -Force
                    if ($oldItem.PSIsContainer -or ($oldItem.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                        throw 'Reviewed benchmark old report is not an ordinary file'
                    }
                }
                Remove-Item -LiteralPath $oldReport
                if ($VerifyOwnedRepeatBenchmark) { Assert-OwnedReviewedPerfVolumes }
            }
        }
        if ($VerifyOwnedRepeatBenchmark) {
            Assert-OwnedReviewedPerfVolumes
            Assert-ReviewedPerfBudget -BeforeChild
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
        if ($VerifyOwnedRepeatBenchmark) { Assert-ReviewedPerfSeed }
        $scanReport = Get-Content -LiteralPath $reportPath -Raw | ConvertFrom-Json
        $telemetry = Get-Content -LiteralPath $telemetryPath -Raw | ConvertFrom-Json
        if ($scanReport.target_root -ne $scanRoot -or $null -eq $telemetry.analyze_elapsed_ms) {
            throw 'Benchmark output did not match the synthetic scan root'
        }
        if ($VerifyOwnedRepeatBenchmark) {
            Assert-OwnedReviewedPerfVolumes
            if ($null -eq $scanReport.indexed_logical_bytes -or
                $scanReport.indexed_logical_bytes -lt $report.fixture_payload_bytes) {
                throw 'Reviewed benchmark indexed logical byte evidence unavailable'
            }
            $reviewRows.Add([ordered]@{ run = $run; indexed_logical_bytes = [uint64]$scanReport.indexed_logical_bytes })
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
    if ($VerifyOwnedRepeatBenchmark) {
        Assert-OwnedReviewedPerfVolumes
        # Separate observed repeat qualification; do not redefine v1
        # comparable or call seed names/lengths a full-volume manifest.
        $reviewPassed = $report.comparable -and $samples.Count -eq 4 -and
            $reviewRows.Count -eq 4 -and $script:reviewWitnessChecks -eq 8 -and
            @($samples | Where-Object {
                $_.base_index_mode -cne 'MFT_DIRECT' -or
                $null -eq $_.indexed_files -or $_.indexed_files -ne $cold.indexed_files -or
                $null -eq $_.indexed_dirs -or $_.indexed_dirs -ne $cold.indexed_dirs -or
                $null -eq $_.usn_records_applied -or $_.usn_records_applied -ne 0 -or
                $null -eq $_.peak_working_set_bytes -or $null -eq $_.peak_private_commit_bytes
            }).Count -eq 0 -and
            @($reviewRows | Where-Object {
                $_.indexed_logical_bytes -ne $reviewRows[0].indexed_logical_bytes
            }).Count -eq 0
        if (-not $reviewPassed) { throw 'Reviewed repeat cohort did not qualify' }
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
    if ($VerifyOwnedRepeatBenchmark) { throw 'Reviewed benchmark did not qualify' }
    Write-Warning ("Non-comparable benchmark: {0}" -f $report.reason)
} finally {
    $env:FADDA_DATA_DIR = $oldData
    $env:FADDA_CAPTURE_ANALYZE_METRICS = $oldMetrics
    $env:FADDA_CAPTURE_USN_FIXTURE = $oldFixtureCapture
    $env:FADDA_CI_WALK_PROFILE = $oldWalkProfile
    $env:FADDA_CI_WALK_GUID = $oldWalkGuid
    $env:FADDA_CI_WALK_VARIANT = $oldWalkVariant
    $env:FADDA_CI_WALK_REPEAT_SLOT = $oldWalkRepeatSlot
    $reviewDetached = 0
    if ($VerifyOwnedRepeatBenchmark) {
        # Refuse cleanup too if the exact owned pair cannot be re-verified.
        # Leave uncertainty to the disposable hosted VM's teardown; do not
        # detach by letter/disk number or attempt host-volume cleanup.
        try {
            if (-not $reviewPassed -or $null -eq $data -or $null -eq $scan) {
                throw 'Reviewed pair or benchmark not fully qualified'
            }
            Assert-OwnedReviewedPerfVolumes
            foreach ($lease in @(
                @{ image = $scanImage; expected = $scan; label = 'FaddaPerfScan' },
                @{ image = $dataImage; expected = $data; label = 'FaddaPerfCache' }
            )) {
                $live = Get-VerifiedFixtureVolume $lease.image $lease.label
                Assert-R39ReviewedPerfVolume $lease.expected $live $lease.label $env:SystemDrive
                Dismount-DiskImage -ImagePath $lease.image -ErrorAction Stop | Out-Null
                $after = Get-DiskImage -ImagePath $lease.image -ErrorAction Stop
                if ($after.Attached) { throw 'Reviewed image detach not confirmed' }
                $reviewDetached++
            }
        } catch {
            Write-Warning 'Reviewed image cleanup was not fully verified; no further detach attempted'
        }
    } else {
        foreach ($image in @($scanImage, $recommendationImage, $dataImage)) {
            # Never detach by drive letter or disk number. These paths are unique to this invocation.
            if (Test-Path -LiteralPath $image) {
                Dismount-DiskImage -ImagePath $image -ErrorAction SilentlyContinue | Out-Null
            }
        }
    }
    if (-not $VerifyUsnMutations -and -not $VerifyRecommendations) { $report.samples = $samples.ToArray() }
    $json = $report | ConvertTo-Json -Depth 6
    $json | Set-Content -LiteralPath $output -Encoding utf8
    Write-Output $json
    if ($VerifyOwnedRepeatBenchmark) {
        $reviewEvidence = [ordered]@{
            commit_sha = $env:GITHUB_SHA
            run_id = $env:GITHUB_RUN_ID
            run_attempt = $env:GITHUB_RUN_ATTEMPT
            scope = 'one owned disposable NTFS VHDX; 1048576 generated names with 1024 logical bytes each'
            source_image_mib = 16384
            cache_image_mib = 256
            runner_temp_available_bytes_at_preflight = $reviewTempFreeBytes
            setup_deadline_seconds = 420
            stage_deadline_seconds = 1080
            before_child_reserve_seconds = 130
            seed_generator_sha256 = $script:reviewSeedGeneratorSha
            seed_generator_exit_code = $script:reviewSeedGeneratorExit
            seed_provision_elapsed_ms = $script:reviewSeedProvisionElapsedMs
            setup_elapsed_ms = $script:reviewSetupElapsedMs
            guarded_stage_elapsed_ms = $script:reviewStageClock.ElapsedMilliseconds
            seed_name_length_manifest_sha256 = $reviewSeedManifestSha256
            volume_pair_rechecks = $script:reviewGuardChecks
            seed_name_length_witness_checks = $script:reviewWitnessChecks
            detached_images_verified = $reviewDetached
            memory_scope = 'process lifetime through post-Analyze sample'
            os_cache_state = 'uncontrolled'
            whole_volume_manifest_verified = $false
            indexed_logical_rows = $reviewRows.ToArray()
            observed_repeat_qualified = $reviewPassed -and $reviewDetached -eq 2
        }
        Write-Output ("R39_OWNED_REPEAT_REVIEW_JSON=" + ($reviewEvidence | ConvertTo-Json -Depth 5 -Compress))
        if (-not $reviewEvidence.observed_repeat_qualified) { throw 'Reviewed owned benchmark did not qualify' }
        Write-Output 'R39_OWNED_REPEAT_REVIEW_PASS'
    }
}
