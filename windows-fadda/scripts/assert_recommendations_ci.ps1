# Dot-sourced only by the hosted fixture harness; never accepts a caller-selected source root.
function Test-FaddaRecommendationFixtures($exe, $work, $dataImage, $data, $sourceAImage, $sourceA, $sourceBImage, $sourceB, $report) {
    $nonce = [guid]::NewGuid().ToString('N')
    $owners = @(
        @{ Image = $dataImage; Letter = 'G'; Id = $data.UniqueId; Label = 'FaddaPerfCache' }
        @{ Image = $sourceAImage; Letter = 'X'; Id = $sourceA.UniqueId; Label = 'FaddaRecA' }
        @{ Image = $sourceBImage; Letter = 'Y'; Id = $sourceB.UniqueId; Label = 'FaddaRecB' }
    )
    if (@($owners.Id | Sort-Object -Unique).Count -ne 3) {
        throw 'Fixture volume IDs were not distinct'
    }
    function Assert-OwnedVolumes([switch]$CheckNonce) {
        foreach ($owner in $owners) {
            $current = Get-VerifiedFixtureVolume $owner.Image $owner.Label
            if ($current.DriveLetter -ne $owner.Letter -or $current.UniqueId -ne $owner.Id) {
                throw 'Fixture mount identity changed'
            }
            if ($CheckNonce -and [IO.File]::ReadAllText(('{0}:\fadda-owner.txt' -f $owner.Letter)) -cne $nonce) {
                throw 'Fixture ownership marker changed'
            }
        }
    }
    Assert-OwnedVolumes
    foreach ($owner in $owners) {
        [IO.File]::WriteAllText(('{0}:\fadda-owner.txt' -f $owner.Letter), $nonce)
    }
    Assert-OwnedVolumes -CheckNonce

    # This is the independent, hand-labeled truth table, not a replay of scanner rules.
    # Safe and Review are both accepted for the positive set; the model can abstain.
    $profiles = @(
        @{
            Id = 'a'; Root = 'X:\Users\fadda-recs-a'; TotalFiles = 5; TotalBytes = 43008
            Cases = @(
                @{ Id = 'a-temp'; Dir = 'appdata\local\temp'; Files = @{ 'a.tmp' = 4096; 'b.tmp' = 2048 }; Rule = 'user_temp'; MayBeSafe = $true }
                @{ Id = 'a-protected-temp'; Dir = 'documents\appdata\local\temp'; Files = @{ 'keep.txt' = 8192 } }
                @{ Id = 'a-personal'; Dir = 'documents\work'; Files = @{ 'keep.txt' = 12288 } }
                @{ Id = 'a-crashpad'; Dir = 'appdata\local\synthetic-app\crashpad\reports'; Files = @{ 'old.dmp' = 16384 }; Rule = 'app_crashpad_reports'; Old = $true }
            )
        }
        @{
            Id = 'b'; Root = 'Y:\Users\fadda-recs-b'; TotalFiles = 6; TotalBytes = 114688
            Cases = @(
                @{ Id = 'b-temp'; Dir = 'appdata\local\temp'; Files = @{ 'b.tmp' = 8192 }; Rule = 'user_temp'; MayBeSafe = $true }
                @{ Id = 'b-firefox-cache'; Dir = 'appdata\local\mozilla\firefox\profiles\fixture.default\cache2'; Files = @{ 'entry.bin' = 32768 }; Rule = 'firefox_cache2'; MayBeSafe = $true }
                @{ Id = 'b-firefox-suffix'; Dir = 'appdata\local\mozilla\firefox\profiles\fixture.default\cache2-backup'; Files = @{ 'keep.bin' = 16384 } }
                @{ Id = 'b-firefox-roaming'; Dir = 'appdata\roaming\mozilla\firefox\profiles\fixture.default\cache2'; Files = @{ 'keep.bin' = 24576 } }
                @{ Id = 'b-protected-temp'; Dir = 'documents\appdata\local\temp'; Files = @{ 'keep.txt' = 12288 } }
                @{ Id = 'b-personal'; Dir = 'documents\work'; Files = @{ 'keep.txt' = 20480 } }
            )
        }
    )

    function Assert-PlainFixtureRoot($profile) {
        # Don't follow a reparse point, including one at either profile-root component.
        foreach ($component in @((Split-Path -Parent $profile.Root), $profile.Root)) {
            $item = Get-Item -LiteralPath $component -Force
            if (-not $item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                throw 'Fixture root no longer names a plain directory'
            }
        }
    }
    function Read-SeedTruth($profile, $expected) {
        Assert-PlainFixtureRoot $profile
        $files = @{}
        $pending = [Collections.Generic.Queue[string]]::new()
        $pending.Enqueue($profile.Root)
        $visited = 0
        [long]$bytes = 0
        while ($pending.Count -gt 0) {
            foreach ($entry in Get-ChildItem -LiteralPath ($pending.Dequeue()) -Force) {
                if ((++$visited -gt 64) -or ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                    throw 'Fixture traversal no longer matches its bounds'
                }
                if ($entry.PSIsContainer) { $pending.Enqueue($entry.FullName); continue }
                $relative = $entry.FullName.Substring($profile.Root.Length + 1).ToLowerInvariant()
                if (-not $expected.ContainsKey($relative) -or $entry.Length -ne $expected[$relative]) {
                    throw 'Fixture file name or size differs from its label'
                }
                $files.Add($relative, (Get-FileHash -LiteralPath $entry.FullName -Algorithm SHA256).Hash)
                $bytes += $entry.Length
            }
        }
        if ($files.Count -ne $profile.TotalFiles -or $bytes -ne $profile.TotalBytes) {
            throw 'Fixture file count or logical bytes differ from its label'
        }
        return $files
    }

    foreach ($profile in $profiles) {
        $report.stage = 'seed-' + $profile.Id
        Assert-OwnedVolumes -CheckNonce
        $expected = @{}
        foreach ($case in $profile.Cases) {
            $folder = Join-Path $profile.Root $case.Dir
            [void][IO.Directory]::CreateDirectory($folder)
            foreach ($entry in $case.Files.GetEnumerator()) {
                $relative = $case.Dir + '\' + $entry.Key
                $expected.Add($relative, $entry.Value)
                $path = Join-Path $folder $entry.Key
                $payload = [byte[]]::new($entry.Value)
                $payload[0] = [byte]$expected.Count
                [IO.File]::WriteAllBytes($path, $payload)
                if ($case.Old) { [IO.File]::SetLastWriteTimeUtc($path, [DateTime]::UtcNow.AddDays(-14)) }
            }
            if ($case.Old) { [IO.Directory]::SetLastWriteTimeUtc($folder, [DateTime]::UtcNow.AddDays(-14)) }
        }
        $profile.Expected = $expected
        $profile.Before = Read-SeedTruth $profile $expected
    }

    $totalClock = $null
    foreach ($profile in $profiles) {
        $report.stage = 'analyze-' + $profile.Id
        $cache = Join-Path 'G:\' ('FaddaRecData-' + $profile.Id)
        Assert-OwnedVolumes -CheckNonce
        Assert-PlainFixtureRoot $profile
        if (Test-Path -LiteralPath $cache) { throw 'Fixture cache must be new' }
        $env:FADDA_DATA_DIR = $cache
        $env:FADDA_CAPTURE_ANALYZE_METRICS = '1'
        $env:FADDA_CAPTURE_USN_FIXTURE = $null
        $env:FADDA_CAPTURE_RECOMMENDATION_FIXTURE = '1'
        if (-not $totalClock) { $totalClock = [Diagnostics.Stopwatch]::StartNew() }
        $wall = [Diagnostics.Stopwatch]::StartNew()
        $launch = @{
            FilePath = $exe
            ArgumentList = @('--analyze', $profile.Root)
            PassThru = $true
            RedirectStandardOutput = Join-Path $work ($profile.Id + '.stdout')
            RedirectStandardError = Join-Path $work ($profile.Id + '.stderr')
        }
        $process = Start-Process @launch
        try {
            # Operational hang guard, not a speed assertion.
            if (-not $process.WaitForExit(120000)) {
                $process.Kill()
                $process.WaitForExit()
                throw 'Fixture Analyze timed out'
            }
            $wall.Stop()
            if ($profile.Id -eq 'b') { $totalClock.Stop() }
            if ($process.ExitCode -ne 0) { throw 'Fixture Analyze exited unsuccessfully' }
        } finally {
            $process.Dispose()
        }
        Assert-OwnedVolumes -CheckNonce

        $report.stage = 'verify-output-' + $profile.Id
        $scan = Get-Content -LiteralPath (Join-Path $cache 'last_scan_completeness.json') -Raw | ConvertFrom-Json
        $metrics = Get-Content -LiteralPath (Join-Path $cache 'analyze_benchmark.json') -Raw | ConvertFrom-Json
        $manifestPath = Join-Path $cache 'recommendation_fixture_snapshot.json'
        if ((Get-Item -LiteralPath $manifestPath).Length -gt 16384) {
            throw 'Fixture recommendation manifest was oversized'
        }
        $manifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
        if ($scan.target_root -ne $profile.Root -or $manifest.target_root -ne $profile.Root -or
            $scan.scan_mode -ne 'WALK_FALLBACK' -or $scan.base_index_mode -ne 'WALK_FALLBACK' -or
            $scan.filesystem_type -ne 'NTFS' -or $scan.index_db_bytes -ne 0 -or
            $scan.permission_denied_dirs -ne 0 -or $scan.reparse_junctions_skipped -ne 0 -or
            $scan.cloud_placeholders_skipped -ne 0 -or $scan.indexed_files -ne $profile.TotalFiles -or
            $scan.indexed_logical_bytes -ne $profile.TotalBytes -or
            $manifest.schema_version -ne 1 -or $null -eq $manifest.items -or
            $manifest.items.Count -gt 32 -or $null -eq $metrics.analyze_elapsed_ms) {
            throw 'Missing or incomplete output for synthetic scoped analysis'
        }

        $report.stage = 'verify-labels-' + $profile.Id
        $seen = @{}
        $caseByPath = @{}
        foreach ($case in $profile.Cases) { $caseByPath.Add($case.Dir, $case) }
        $positiveCount = 0
        $safeCount = 0
        $unknownReviewCount = 0
        foreach ($row in $manifest.items) {
            $relative = [string]$row.relative
            if ($seen.ContainsKey($relative) -or $row.tier -cnotin @('SAFE', 'REVIEW', 'FOUND_BY_AI')) {
                throw 'Duplicate row or invalid recommendation tier'
            }
            $seen.Add($relative, $row)
            $covered = @($profile.Expected.Keys | Where-Object {
                $relative -eq '.' -or $_.StartsWith($relative + '\', [StringComparison]::OrdinalIgnoreCase)
            })
            [long]$coveredBytes = 0
            foreach ($file in $covered) { $coveredBytes += $profile.Expected[$file] }
            if ($covered.Count -eq 0 -or $row.files -ne $covered.Count -or $row.logical_bytes -ne $coveredBytes) {
                throw 'Recommendation scope or logical size differs from truth'
            }
            $case = $caseByPath[$relative]
            if ($row.tier -eq 'SAFE') {
                # Exact positive leaves only, never an ancestor of any protected bytes.
                if (-not $case.MayBeSafe -or $row.rule -cne $case.Rule) {
                    throw 'False SAFE or wrong SAFE provenance on fixture'
                }
                $safeCount++
            }
            if ($case.Rule -and ($row.rule -cne $case.Rule -or $row.tier -eq 'FOUND_BY_AI')) {
                throw 'Wrong recommendation rule or tier for labeled evidence'
            }
            if ($case.MayBeSafe) { $positiveCount++ }
            if (-not $case.Rule) { $unknownReviewCount++ }
        }

        $report.stage = 'verify-unchanged-' + $profile.Id
        $after = Read-SeedTruth $profile $profile.Expected
        foreach ($file in $profile.Before.Keys) {
            if ($after[$file] -cne $profile.Before[$file]) { throw 'Fixture contents changed during Analyze' }
        }
        $caseResults = @(foreach ($case in $profile.Cases) {
            $row = $seen[$case.Dir]
            [ordered]@{ case_id = $case.Id; observed = if ($row) { $row.tier } else { 'NOT_OFFERED' } }
        })
        $report.sources += [ordered]@{
            source = $profile.Id
            mode = $scan.scan_mode
            scope_coverage = 'analyzed count and bytes match; independently verified unchanged seeded names and payloads'
            expected_files = $profile.TotalFiles
            expected_logical_bytes = $profile.TotalBytes
            indexed_files = $scan.indexed_files
            indexed_logical_bytes = $scan.indexed_logical_bytes
            recommendation_rows = $manifest.items.Count
            safe_rows = $safeCount
            rows_without_labeled_rule = $unknownReviewCount
            matched_positive_cases = $positiveCount
            model_loaded = $manifest.model_loaded
            cases = $caseResults
            wall_ms = $wall.ElapsedMilliseconds
            analyze_ms = $metrics.analyze_elapsed_ms
            peak_working_set_bytes = $metrics.peak_working_set_bytes
            peak_private_commit_bytes = $metrics.peak_private_commit_bytes
        }
        if ($positiveCount -eq 0) {
            $report.stage = 'no-positive-recommendation-' + $profile.Id
            throw 'No rule-backed positive recommendation was offered for the fixture source'
        }
    }
    $report.stage = 'verify-both-sources-unchanged'
    Assert-OwnedVolumes -CheckNonce
    foreach ($profile in $profiles) {
        $after = Read-SeedTruth $profile $profile.Expected
        foreach ($file in $profile.Before.Keys) {
            if ($after[$file] -cne $profile.Before[$file]) { throw 'Fixture contents changed during sequence' }
        }
    }
    $report.first_completed_analyze_process_wall_ms = $report.sources[0].wall_ms
    $report.two_source_sequence_wall_ms = $totalClock.ElapsedMilliseconds
    $report.stage = 'passed'
    $report.passed = $true
}
