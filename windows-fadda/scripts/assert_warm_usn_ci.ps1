# Invoked only by bench_windows_ci.ps1 -VerifyUsnMutations after VHDX provisioning.
function Test-FaddaWarmUsn(
    $Exe, $ScanImage, $ScanVolume, $DataImage, $DataVolume, $CacheRoot,
    [ValidateSet('smoke', 'large')][string]$Profile
) {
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

    function Get-ManifestSummary([string[]]$Rows) {
        $ordered = [Collections.Generic.List[string]]::new()
        $ordered.AddRange($Rows)
        $ordered.Sort([StringComparer]::Ordinal)
        $files = [long]0
        $bytes = [long]0
        foreach ($row in $ordered) {
            $parts = $row.Split([char]9)
            if ($parts.Count -ne 3) { throw 'Unexpected fixture manifest row' }
            $files += [long]($parts[1])
            $bytes += [long]($parts[2])
        }
        $canonical = [Text.Encoding]::UTF8.GetBytes(($ordered -join [char]10))
        [ordered]@{
            directories = $ordered.Count
            files = $files
            logical_bytes = $bytes
            sha256 = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($canonical))
        }
    }

    function Invoke-FixtureAnalyze([ValidatePattern('\A(?:warm|fresh-[1-3])\z')][string]$CacheName, [string]$ExpectedMode) {
        Assert-FixtureVolumes
        $env:FADDA_DATA_DIR = Join-Path $CacheRoot $CacheName
        if ($CacheName -ne 'warm' -and (Test-Path -LiteralPath $env:FADDA_DATA_DIR)) {
            throw "Fresh MFT reference cache already exists: $CacheName"
        }
        [void][IO.Directory]::CreateDirectory($env:FADDA_DATA_DIR)
        $proof = Join-Path $env:FADDA_DATA_DIR 'last_scan_completeness.json'
        $snapshot = Join-Path $env:FADDA_DATA_DIR 'usn_fixture_snapshot.tsv'
        foreach ($ephemeral in @($proof, $snapshot)) {
            if (Test-Path -LiteralPath $ephemeral -PathType Leaf) { [IO.File]::Delete($ephemeral) }
        }
        $p = Start-Process -FilePath $Exe -ArgumentList @('--analyze', $scanRoot) -PassThru
        try {
            if (-not $p.WaitForExit(120000)) {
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
    foreach ($path in @($fixture, (Join-Path $CacheRoot 'warm'))) {
        if (Test-Path -LiteralPath $path) { throw "Fixture path already exists: $path" }
    }
    $roundCount = if ($Profile -eq 'large') { 3 } else { 1 }
    $expectedInitialFiles = if ($Profile -eq 'large') { 100000 } else { 3 }
    $bulkFiles = $expectedInitialFiles - (3 * $roundCount)
    $expectedInitialBytes = [long]$bulkFiles * 1024
    $bulk = Join-Path $fixture 'bulk'
    if ($Profile -eq 'large') {
        $payload = [byte[]]::new(1024)
        for ($group = 0; $group -lt 125; $group++) {
            if ($group % 25 -eq 0) { Assert-FixtureVolumes }
            $dir = Join-Path $bulk ('group-{0:D3}' -f $group)
            [void][IO.Directory]::CreateDirectory($dir)
            # Leave room for the 9 control files, so the initial census is exactly 100,000.
            $groupFiles = if ($group -eq 124) { 800 - (3 * $roundCount) } else { 800 }
            $payload[0] = [byte]$group
            for ($file = 0; $file -lt $groupFiles; $file++) {
                [IO.File]::WriteAllBytes((Join-Path $dir ('item-{0:D4}.bin' -f $file)), $payload)
            }
        }
    }

    $scenarios = @(
        for ($n = 0; $n -lt $roundCount; $n++) {
            $scenarioRoot = if ($Profile -eq 'large') {
                # Disperse changes through populated groups rather than a single isolated corner.
                Join-Path $bulk ('group-{0:D3}\cycle-{1:D2}' -f (62 * $n), $n)
            } else { $fixture }
            foreach ($subdir in @('create', 'rename-me\nested', 'resize', 'delete')) {
                [void][IO.Directory]::CreateDirectory((Join-Path $scenarioRoot $subdir))
            }
            $rename = Join-Path $scenarioRoot 'rename-me'
            $resize = Join-Path $scenarioRoot 'resize\payload.bin'
            $remove = Join-Path $scenarioRoot 'delete\payload.bin'
            [IO.File]::WriteAllBytes((Join-Path $rename 'nested\payload.bin'), [byte[]]::new(17 + $n))
            [IO.File]::WriteAllBytes($resize, [byte[]]::new(31 + $n))
            [IO.File]::WriteAllBytes($remove, [byte[]]::new(47 + $n))
            $expectedInitialBytes += (17 + $n) + (31 + $n) + (47 + $n)
            [pscustomobject]@{
                number = $n + 1
                add = Join-Path $scenarioRoot 'create\new-dir'
                rename = $rename
                renamed = Join-Path $scenarioRoot 'renamed'
                resize = $resize
                resize_to = 307 + $n
                remove = $remove
                add_bytes = 101 + $n
            }
        }
    )

    $beforeTruth = @(Get-IndependentFixtureTruth)
    $initialManifest = Get-ManifestSummary $beforeTruth
    if ($initialManifest.files -ne $expectedInitialFiles -or
        $initialManifest.logical_bytes -ne $expectedInitialBytes) {
        throw 'The initial fixture does not match its deterministic file and byte census'
    }
    $initial = Invoke-FixtureAnalyze 'warm' 'MFT_DIRECT'
    Assert-FixtureRows $beforeTruth $initial.rows 'Initial MFT'

    $rounds = @(
        foreach ($scenario in $scenarios) {
            Assert-FixtureVolumes
            [void][IO.Directory]::CreateDirectory($scenario.add)
            [IO.File]::WriteAllBytes((Join-Path $scenario.add 'payload.bin'), [byte[]]::new($scenario.add_bytes))
            [IO.Directory]::Move($scenario.rename, $scenario.renamed)
            [IO.File]::WriteAllBytes($scenario.resize, [byte[]]::new($scenario.resize_to))
            [IO.File]::Delete($scenario.remove)

            $afterTruth = @(Get-IndependentFixtureTruth)
            $manifest = Get-ManifestSummary $afterTruth
            if ($manifest.directories -ne ($initialManifest.directories + $scenario.number) -or
                $manifest.files -ne $expectedInitialFiles -or
                $manifest.logical_bytes -ne ($expectedInitialBytes + (330 * $scenario.number)) -or
                (Test-Path -LiteralPath $scenario.rename) -or (Test-Path -LiteralPath $scenario.remove) -or
                -not (Test-Path -LiteralPath (Join-Path $scenario.renamed 'nested\payload.bin') -PathType Leaf)) {
                throw "Mutation round $($scenario.number) did not produce the expected fixture topology and totals"
            }
            $warm = Invoke-FixtureAnalyze 'warm' 'USN_INCREMENTAL'
            if ($warm.state.usn_records_applied -le 0) { throw 'Mutating USN reported no applied records' }
            Assert-FixtureRows $afterTruth $warm.rows "Round $($scenario.number): mutating USN"
            $fresh = Invoke-FixtureAnalyze ("fresh-{0}" -f $scenario.number) 'MFT_DIRECT'
            Assert-FixtureRows $afterTruth $fresh.rows "Round $($scenario.number): fresh MFT"
            Assert-FixtureRows $fresh.rows $warm.rows "Round $($scenario.number): warm/fresh differential"
            [ordered]@{
                number = $scenario.number
                mutated_mode = $warm.state.scan_mode
                fresh_mode = $fresh.state.scan_mode
                warm_usn_records = $warm.state.usn_records_applied
                independent_manifest = $manifest
                warm_manifest_sha256 = (Get-ManifestSummary $warm.rows).sha256
                fresh_manifest_sha256 = (Get-ManifestSummary $fresh.rows).sha256
            }
        }
    )

    [ordered]@{
        schema_version = 2
        commit_sha = $env:GITHUB_SHA
        executable_sha256 = (Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash
        passed = $true
        profile = $Profile
        workload = 'Disposable NTFS: create directory and file, rename populated subtree, resize file, delete file'
        initial_mode = $initial.state.scan_mode
        initial_fixture_directories = $initialManifest.directories
        initial_manifest = $initialManifest
        mutated_mode = $rounds[-1].mutated_mode
        fresh_mode = $rounds[-1].fresh_mode
        warm_usn_records = $rounds[-1].warm_usn_records
        updated_fixture_directories = $rounds[-1].independent_manifest.directories
        rounds = $rounds
        correctness = 'Exact relative directory paths, immediate file counts and logical bytes match independently enumerated truth and a fresh MFT scan in every round'
    }
}
