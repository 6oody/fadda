# Invoked only by bench_windows_ci.ps1 -VerifyUsnMutations after VHDX provisioning.
function Test-FaddaWarmUsn($Exe, $ScanImage, $ScanVolume, $DataImage, $DataVolume, $CacheRoot) {
    if ($CacheRoot -ne 'G:\FaddaCache' -or $DataVolume.DriveLetter -ne 'G') {
        throw 'Acceptance cache is not the pinned disposable G: cache'
    }
    $scanRoot = '{0}:\' -f $ScanVolume.DriveLetter
    $fixture = Join-Path $scanRoot 'fadda-usn-fixture'
    $env:FADDA_CAPTURE_ANALYZE_METRICS = '0'
    $env:FADDA_CAPTURE_USN_FIXTURE = '1'

    function Assert-FixtureVolumes {
        $source = Get-VerifiedFixtureVolume $ScanImage 'FaddaPerfScan'
        $cache = Get-VerifiedFixtureVolume $DataImage 'FaddaPerfCache'
        if ($source.DriveLetter -ne $ScanVolume.DriveLetter -or $source.UniqueId -ne $ScanVolume.UniqueId -or
            $cache.DriveLetter -ne 'G' -or $cache.UniqueId -ne $DataVolume.UniqueId -or
            $source.DriveLetter -eq $cache.DriveLetter) {
            throw 'The verified fixture volume binding changed'
        }
    }

    function Get-IndependentFixtureTruth {
        $dirs = @((Get-Item -LiteralPath $fixture)) +
            @(Get-ChildItem -LiteralPath $fixture -Directory -Recurse -Force)
        foreach ($dir in $dirs) {
            $relative = [IO.Path]::GetRelativePath($fixture, $dir.FullName).ToLowerInvariant()
            $files = @(Get-ChildItem -LiteralPath $dir.FullName -File -Force)
            $bytes = [long]0
            foreach ($file in $files) { $bytes += $file.Length }
            "$relative$([char]9)$($files.Count)$([char]9)$bytes"
        }
    }

    function Invoke-FixtureAnalyze([ValidateSet('warm', 'fresh')][string]$CacheName, [string]$ExpectedMode) {
        Assert-FixtureVolumes
        $env:FADDA_DATA_DIR = Join-Path $CacheRoot $CacheName
        [void][IO.Directory]::CreateDirectory($env:FADDA_DATA_DIR)
        $proof = Join-Path $env:FADDA_DATA_DIR 'last_scan_completeness.json'
        $snapshot = Join-Path $env:FADDA_DATA_DIR 'usn_fixture_snapshot.tsv'
        foreach ($ephemeral in @($proof, $snapshot)) {
            if (Test-Path -LiteralPath $ephemeral -PathType Leaf) { [IO.File]::Delete($ephemeral) }
        }
        $p = Start-Process -FilePath $Exe -ArgumentList @('--analyze', $scanRoot) -PassThru
        try {
            if (-not $p.WaitForExit(60000)) {
                try { $p.Kill($true) } catch { Write-Warning "Timed-out analyze could not be stopped: $_" }
                throw "Synthetic analyze timed out expecting $ExpectedMode"
            }
            if ($p.ExitCode -ne 0) { throw "Synthetic analyze exited $($p.ExitCode) expecting $ExpectedMode" }
        } finally { $p.Dispose() }

        $state = Get-Content -LiteralPath $proof -Raw | ConvertFrom-Json
        if ($state.target_root -ne $scanRoot -or $state.scan_mode -ne $ExpectedMode) {
            throw "Expected $ExpectedMode on the verified fixture, got $($state.scan_mode): $($state.mft_fallback_reason)"
        }
        if ($ExpectedMode -eq 'MFT_DIRECT' -and
            ($state.mft_total_records -le 0 -or $state.mft_records_read -ne $state.mft_total_records)) {
            throw 'Fresh MFT did not read all fixture volume records'
        }
        $rows = @(Get-Content -LiteralPath $snapshot)
        if ($rows.Count -eq 0 -or @($rows | Sort-Object -Unique).Count -ne $rows.Count) {
            throw 'Fixture snapshot is empty or contains duplicate rows'
        }
        [pscustomobject]@{ rows = $rows; state = $state }
    }

    function Assert-FixtureRows([string[]]$Expected, [string[]]$Observed, [string]$Stage) {
        $differences = @(Compare-Object -ReferenceObject $Expected -DifferenceObject $Observed -CaseSensitive)
        if ($Expected.Count -ne $Observed.Count -or $differences.Count -ne 0) {
            $examples = $differences | Select-Object -First 12 | Format-Table -AutoSize | Out-String
            throw "$Stage diverged from fixture truth ($($Observed.Count) vs $($Expected.Count) rows): $examples"
        }
    }

    Assert-FixtureVolumes
    foreach ($path in @($fixture, (Join-Path $CacheRoot 'warm'), (Join-Path $CacheRoot 'fresh'))) {
        if (Test-Path -LiteralPath $path) { throw "Fixture path already exists: $path" }
    }
    foreach ($subdir in @('create', 'rename-me\nested', 'resize', 'delete')) {
        [void][IO.Directory]::CreateDirectory((Join-Path $fixture $subdir))
    }
    $rename = Join-Path $fixture 'rename-me'
    $renamed = Join-Path $fixture 'renamed'
    $resize = Join-Path $fixture 'resize\payload.bin'
    $remove = Join-Path $fixture 'delete\payload.bin'
    [IO.File]::WriteAllBytes((Join-Path $rename 'nested\payload.bin'), [byte[]]::new(17))
    [IO.File]::WriteAllBytes($resize, [byte[]]::new(31))
    [IO.File]::WriteAllBytes($remove, [byte[]]::new(47))

    $beforeTruth = @(Get-IndependentFixtureTruth)
    $initial = Invoke-FixtureAnalyze 'warm' 'MFT_DIRECT'
    Assert-FixtureRows $beforeTruth $initial.rows 'Initial MFT'

    Assert-FixtureVolumes
    $added = Join-Path $fixture 'create\new-dir'
    [void][IO.Directory]::CreateDirectory($added)
    [IO.File]::WriteAllBytes((Join-Path $added 'payload.bin'), [byte[]]::new(101))
    [IO.Directory]::Move($rename, $renamed)
    [IO.File]::WriteAllBytes($resize, [byte[]]::new(307))
    [IO.File]::Delete($remove)

    $afterTruth = @(Get-IndependentFixtureTruth)
    if ($beforeTruth.Count -eq $afterTruth.Count -or
        (Test-Path -LiteralPath $rename) -or (Test-Path -LiteralPath $remove) -or
        -not (Test-Path -LiteralPath (Join-Path $renamed 'nested\payload.bin') -PathType Leaf)) {
        throw 'The deterministic mutation batch did not produce the expected fixture topology'
    }
    $warm = Invoke-FixtureAnalyze 'warm' 'USN_INCREMENTAL'
    if ($warm.state.usn_records_applied -le 0) { throw 'Mutating USN reported no applied records' }
    Assert-FixtureRows $afterTruth $warm.rows 'Mutating USN'
    $fresh = Invoke-FixtureAnalyze 'fresh' 'MFT_DIRECT'
    Assert-FixtureRows $afterTruth $fresh.rows 'Fresh MFT'
    Assert-FixtureRows $fresh.rows $warm.rows 'Warm/fresh differential'

    [ordered]@{
        commit_sha = $env:GITHUB_SHA
        executable_sha256 = (Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash
        passed = $true
        workload = 'Disposable NTFS: create directory and file, rename populated subtree, resize file, delete file'
        initial_mode = $initial.state.scan_mode
        mutated_mode = $warm.state.scan_mode
        fresh_mode = $fresh.state.scan_mode
        warm_usn_records = $warm.state.usn_records_applied
        initial_fixture_directories = $beforeTruth.Count
        updated_fixture_directories = $afterTruth.Count
        correctness = 'Exact relative directory paths, immediate file counts and logical bytes match independently enumerated truth and a fresh MFT scan'
    }
}
