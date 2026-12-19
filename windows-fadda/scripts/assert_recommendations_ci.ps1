# Dot-sourced by the hosted fixture harness; actual scans never accept a caller-selected source root.
function New-FaddaAnalyzePhaseProvenance([string]$Checkout, [string]$Source, [string]$Workflow,
    [string]$Run, [string]$Attempt, [string]$Executable) {
    if ($Source -cnotmatch '\A[0-9a-f]{40}\z' -or $Checkout -cne $Source -or
        $Workflow -cnotmatch '\A[0-9a-f]{40}\z' -or $Run -cnotmatch '\A[1-9][0-9]*\z' -or
        $Attempt -cnotmatch '\A[1-9][0-9]*\z' -or $Executable -cnotmatch '\A[0-9A-Fa-f]{64}\z') {
        throw 'Invalid hosted Analyze phase provenance'
    }
    return [ordered]@{
        commit_sha = $Checkout
        workflow_sha = $Workflow
        run_id = $Run
        run_attempt = $Attempt
        executable_sha256 = $Executable
    }
}

function Assert-FaddaMeasuredWalkIterationZero([string]$Json) {
    # Only this writer's explicit integer zero is measured; legacy/malformed receipts fail closed.
    $document = [System.Text.Json.JsonDocument]::Parse($Json)
    try {
        if ($document.RootElement.ValueKind -ne [System.Text.Json.JsonValueKind]::Object) {
            throw 'Invalid walk completeness receipt'
        }
        $fields = @($document.RootElement.EnumerateObject() | Where-Object {
            $_.Name -ieq 'walk_directory_iteration_errors'
        })
        if ($fields.Count -ne 1 -or $fields[0].Name -cne 'walk_directory_iteration_errors' -or
            $fields[0].Value.ValueKind -ne [System.Text.Json.JsonValueKind]::Number -or
            $fields[0].Value.GetRawText() -cne '0') {
            throw 'Walk completeness requires a measured zero directory iteration error count'
        }
    } finally {
        $document.Dispose()
    }
}

function ConvertFrom-FaddaAnalyzePhases([string]$Json, [string[]]$StdoutLines,
    [string]$FixtureRoot, [string]$FixtureCache, [ValidateSet('5', '50005')][int]$ExpectedFiles = 5) {
    # Parse strictly without ConvertFrom-Json silently retaining only the last duplicate key.
    $document = [System.Text.Json.JsonDocument]::Parse($Json)
    try {
        $pending = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
        $pending.UnionWith([string[]]@('analyze_elapsed_ms', 'peak_working_set_bytes',
            'peak_private_commit_bytes', 'inventory_return_ns', 'terminal_return_ns'))
        $values = @{}
        if ($document.RootElement.ValueKind -ne [System.Text.Json.JsonValueKind]::Object) {
            throw 'Unexpected Analyze phase metrics shape'
        }
        foreach ($field in $document.RootElement.EnumerateObject()) {
            if (-not $pending.Remove($field.Name)) { throw 'Unknown or duplicate Analyze phase metrics field' }
            if ($field.Value.ValueKind -eq [System.Text.Json.JsonValueKind]::Null -and
                $field.Name -in @('peak_working_set_bytes', 'peak_private_commit_bytes')) {
                $values[$field.Name] = $null
                continue
            }
            [uint64]$number = 0
            if ($field.Value.ValueKind -ne [System.Text.Json.JsonValueKind]::Number -or
                -not $field.Value.TryGetUInt64([ref]$number)) {
                throw 'Analyze phase metrics require unsigned integers'
            }
            $values[$field.Name] = $number
        }
        if ($pending.Count -ne 0 -or
            (($null -eq $values.peak_working_set_bytes) -xor ($null -eq $values.peak_private_commit_bytes)) -or
            $values.inventory_return_ns -gt $values.terminal_return_ns -or
            ([decimal]$values.analyze_elapsed_ms * 1000000) -gt [decimal]$values.terminal_return_ns) {
            throw 'Missing, mixed, or out-of-order Analyze phase metrics'
        }
    } finally {
        $document.Dispose()
    }

    $completeness = @($StdoutLines | Where-Object { $_.StartsWith('[Completeness] scan_mode=', [StringComparison]::Ordinal) })
    $indexed = @($StdoutLines | Where-Object { $_.StartsWith('[Completeness] indexed:', [StringComparison]::Ordinal) })
    $terminal = @($StdoutLines | Where-Object { $_.StartsWith('[Completeness] persisted_record=', [StringComparison]::Ordinal) })
    $expectedIndexed = '^\[Completeness\] indexed: dirs=[0-9]+ files=' + $ExpectedFiles +
        ' logical=[0-9]+\.[0-9]{2} GB allocated=[0-9]+\.[0-9]{2} GB \(index\.db=0 B, schema=v[0-9]+\)$'
    $expectedTerminal = "[Completeness] persisted_record=$FixtureCache\last_scan_completeness.json cold_proof=$FixtureCache\last_cold_completeness.json"
    if ($completeness.Count -ne 1 -or
        $completeness[0] -cne "[Completeness] scan_mode=WALK_FALLBACK (base_index=WALK_FALLBACK) fs=NTFS root=$FixtureRoot" -or
        $indexed.Count -ne 1 -or
        $indexed[0] -cnotmatch $expectedIndexed -or
        $terminal.Count -ne 1 -or $terminal[0] -cne $expectedTerminal -or
        $StdoutLines[-1] -cne $expectedTerminal) {
        throw 'Analyze phase stdout did not match the scoped terminal receipt'
    }
    return [ordered]@{
        inventory_return_ns = $values.inventory_return_ns
        terminal_return_ns = $values.terminal_return_ns
        stdout_verified = $true
    }
}

function Test-FaddaRecommendationFixtures($exe, $work, $dataImage, $data, $sourceAImage, $sourceA, $sourceBImage, $sourceB, $report,
    [ValidateSet('smoke', 'scale50k')][string]$RecommendationProfile = 'smoke', [switch]$WalkProfile, [switch]$WalkAb, [switch]$WalkRepeat,
    [System.Collections.IDictionary]$AnalyzePhaseProvenance) {
    $scaled = $RecommendationProfile -eq 'scale50k'
    if ($null -ne $AnalyzePhaseProvenance -and ($WalkProfile -or $WalkAb -or $WalkRepeat)) {
        throw 'Analyze phase evidence is restricted to the ordinary hosted recommendation walk'
    }
    # Only A contributes one phase receipt; existing two-source acceptance stays intact.
    $phaseFiles = if ($scaled) { 50005 } else { 5 }
    $phaseLogicalBytes = if ($scaled) { 51243008 } else { 43008 }
    $phaseSample = $null
    if ($scaled) { . (Join-Path $PSScriptRoot 'assert_recommendations_scale_ci.ps1') }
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
    # Public advisory can only offer the exact OBSERVATION_ONLY positives; it cannot authorize cleanup.
    $profiles = @(
        @{
            Id = 'a'; Root = 'X:\Users\fadda-recs-a'; TotalFiles = 5; TotalBytes = 43008; ExpectedOmissions = 0
            Cases = @(
                @{ Id = 'a-temp'; Dir = 'appdata\local\temp'; Files = @{ 'a.tmp' = 4096; 'b.tmp' = 2048 }; Rule = 'user_temp'; ExpectObservation = $true }
                @{ Id = 'a-protected-temp'; Dir = 'documents\appdata\local\temp'; Files = @{ 'keep.txt' = 8192 } }
                @{ Id = 'a-personal'; Dir = 'documents\work'; Files = @{ 'keep.txt' = 12288 } }
                @{ Id = 'a-crashpad'; Dir = 'appdata\local\synthetic-app\crashpad\reports'; Files = @{ 'old.dmp' = 16384 }; Rule = 'app_crashpad_reports'; Old = $true }
            )
        }
        @{
            Id = 'b'; Root = 'Y:\Users\fadda-recs-b'; TotalFiles = 8; TotalBytes = 151552; ExpectedOmissions = 1
            Cases = @(
                @{ Id = 'b-temp'; Dir = 'appdata\local\temp'; Files = @{ 'b.tmp' = 8192 }; Rule = 'user_temp'; ExpectObservation = $true }
                # Preserve the original indexless case as an expected abstention.
                @{ Id = 'b-firefox-entries-only'; Dir = 'appdata\local\mozilla\firefox\profiles\fixture.default\cache2'; Files = @{ 'entries\0123456789abcdef0123456789abcdef01234567' = 32768 }; ExpectAbstention = $true }
                @{ Id = 'b-firefox-suffix'; Dir = 'appdata\local\mozilla\firefox\profiles\fixture.default\cache2-backup'; Files = @{ 'keep.bin' = 16384 } }
                @{ Id = 'b-firefox-roaming'; Dir = 'appdata\roaming\mozilla\firefox\profiles\fixture.default\cache2'; Files = @{ 'keep.bin' = 24576 } }
                @{ Id = 'b-protected-temp'; Dir = 'documents\appdata\local\temp'; Files = @{ 'keep.txt' = 12288 } }
                @{ Id = 'b-personal'; Dir = 'documents\work'; Files = @{ 'keep.txt' = 20480 } }
                # Firefox's root-level "index" basename is real; these are only synthetic payload bytes.
                @{ Id = 'b-firefox-cache'; Dir = 'appdata\local\mozilla\firefox\profiles\indexed.default\cache2'; Files = @{ 'index' = 4096; 'entries\0123456789abcdef0123456789abcdef01234567' = 32768 }; Rule = 'firefox_cache2'; ExpectObservation = $true }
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
                $relative = $entry.FullName.Substring($profile.Root.Length + 1).ToLowerInvariant()
                if ($entry.PSIsContainer) {
                    # The only skipped branch is independently verified in the scale profile.
                    if (-not ($scaled -and $relative -ceq 'documents\fadda-scale-noise')) {
                        $pending.Enqueue($entry.FullName)
                    }
                    continue
                }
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

    if ($scaled) {
        $seedClock = [Diagnostics.Stopwatch]::StartNew()
        $report.scale50k = [ordered]@{
            noise_files_per_source = 50000
            noise_logical_bytes_per_source = 51200000
            setup_and_prevalidation_ms = $null
            postvalidation_ms = $null
            prevalidation = @()
            postvalidation = @()
            labeled_payload_hashes_verified = $false
            noise_payload_hashes_are_sampled = $true
            advisory_process_memory = 'unavailable; no in-process peak counters'
        }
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
                [void][IO.Directory]::CreateDirectory((Split-Path -Parent $path))
                $payload = [byte[]]::new($entry.Value)
                $payload[0] = [byte]$expected.Count
                [IO.File]::WriteAllBytes($path, $payload)
                if ($case.Old) { [IO.File]::SetLastWriteTimeUtc($path, [DateTime]::UtcNow.AddDays(-14)) }
            }
            if ($case.Old) { [IO.Directory]::SetLastWriteTimeUtc($folder, [DateTime]::UtcNow.AddDays(-14)) }
        }
        $profile.Expected = $expected
        $profile.Before = Read-SeedTruth $profile $expected
        if ($scaled) {
            $report.stage = 'seed-scale-' + $profile.Id
            New-FaddaNoiseFixture $profile
            $report.stage = 'prevalidate-scale-' + $profile.Id
            $noiseTruth = Assert-FaddaNoiseFixture $profile
            $report.scale50k.prevalidation += $noiseTruth
        }
    }
    if ($scaled) {
        $seedClock.Stop()
        $report.scale50k.setup_and_prevalidation_ms = $seedClock.ElapsedMilliseconds
    }

    function Invoke-ScopedFixtureCommand($profile, [ValidateSet('--analyze','--recommend-read-only')][string]$command,
        [Diagnostics.Stopwatch]$SequenceClock, [ValidateSet('legacy', 'single_handle')][string]$Variant = 'legacy',
        [string]$RepeatSlot = '', [string]$Executable = '') {
        Assert-OwnedVolumes -CheckNonce
        Assert-PlainFixtureRoot $profile
        $logName = $profile.Id + $command + '-' + $Variant + $RepeatSlot
        $binary = if ($Executable) { $Executable } else { $exe }
        $stdout = Join-Path $work ($logName + '.stdout')
        $stderr = Join-Path $work ($logName + '.stderr')
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $process = Start-Process -FilePath $binary -ArgumentList @($command, $profile.Root) -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
        try {
            if (-not $process.WaitForExit(120000)) {
                try { $process.Kill($true) } catch { }
                throw 'Fixture command timed out'
            }
            $clock.Stop()
            $endFromSequence = if ($SequenceClock) { $SequenceClock.ElapsedMilliseconds } else { $null }
            if ($process.ExitCode -ne 0) { throw "Fixture command exited unsuccessfully ($($process.ExitCode))" }
        } finally {
            $process.Dispose()
        }
        Assert-OwnedVolumes -CheckNonce
        [pscustomobject]@{ Stdout = $stdout; WallMs = $clock.ElapsedMilliseconds; EndFromSequenceMs = $endFromSequence }
    }

    function Assert-ExactJsonFields($object, [string[]]$expected) {
        if ($null -eq $object -or @(
            Compare-Object -ReferenceObject $expected -DifferenceObject @($object.PSObject.Properties.Name) -CaseSensitive
        ).Count -ne 0) {
            throw 'Unexpected or missing fields in public advisory JSON'
        }
    }

    function Read-FixtureWalkProfile($cache, $scan, [string]$ExpectedVariant = 'legacy') {
        $path = Join-Path $cache 'walk_profile.json'
        $length = (Get-Item -LiteralPath $path).Length
        if ($length -le 0 -or $length -gt 4096) { throw 'Hosted walk profile payload was not bounded' }
        $walk = Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
        Assert-ExactJsonFields $walk @(
            'schema_version', 'variant', 'metadata_digest', 'single_handle', 'single_handle_hits',
            'walk_ns', 'aggregate_ns', 'completeness_write_ns', 'index_write_attempted',
            'file_sample_stride', 'clock_pair_samples', 'clock_pair_p50_ns', 'clock_calibration_total_ns',
            'read_dir_open', 'read_dir_next', 'path_metadata', 'directory_identity', 'file_hardlink_identity'
        )
        if ($walk.schema_version -ne 2 -or $walk.variant -cne $ExpectedVariant -or
            $walk.metadata_digest -cnotmatch '\A[0-9a-f]{64}\z' -or $walk.file_sample_stride -ne 64 -or
            $walk.clock_pair_samples -ne 2048 -or $walk.index_write_attempted -isnot [bool] -or
            $walk.index_write_attempted -or $walk.walk_ns -le 0) {
            throw 'Hosted walk profile did not match the scoped diagnostic mode'
        }
        foreach ($name in @('walk_ns', 'aggregate_ns', 'completeness_write_ns',
            'clock_pair_p50_ns', 'clock_calibration_total_ns', 'single_handle_hits')) {
            $number = $walk.$name
            if (($number -isnot [int] -and $number -isnot [long]) -or $number -lt 0) {
                throw 'Hosted walk profile phase timing was not a bounded integer'
            }
        }
        foreach ($name in @('read_dir_open', 'read_dir_next', 'path_metadata', 'directory_identity', 'file_hardlink_identity', 'single_handle')) {
            $event = $walk.$name
            Assert-ExactJsonFields $event @('calls', 'samples', 'measured_ns')
            foreach ($key in @('calls', 'samples', 'measured_ns')) {
                $number = $event.$key
                if (($number -isnot [int] -and $number -isnot [long]) -or $number -lt 0) {
                    throw 'Hosted walk profile event metrics were not bounded integers'
                }
            }
            if ($event.samples -gt $event.calls -or ($event.calls -gt 0 -and $event.samples -eq 0) -or
                ($event.calls -eq 0 -and $event.measured_ns -ne 0)) {
                throw 'Hosted walk profile sample counts were inconsistent'
            }
        }
        # The A/B-only extra hardlink name occupies one ordinary entry, not an extra payload.
        # Next includes one EOF call per directory.
        $fileNames = $scan.indexed_files + $scan.hardlink_extra_names_deduped
        $hits = $walk.single_handle_hits
        if (($ExpectedVariant -eq 'legacy' -and ($walk.single_handle.calls -ne 0 -or $hits -ne 0)) -or
            ($ExpectedVariant -eq 'single_handle' -and $hits -le 0) -or $hits -gt $walk.single_handle.calls -or
            $walk.single_handle.samples -ne [Math]::Ceiling($walk.single_handle.calls / 64.0) -or
            ($walk.file_hardlink_identity.calls + $hits) -ne $fileNames -or
            $walk.directory_identity.calls -ne $scan.indexed_dirs -or
            $walk.read_dir_open.calls -ne $scan.indexed_dirs -or
            ($walk.path_metadata.calls + $hits) -ne ($fileNames + $scan.indexed_dirs - 1) -or
            $walk.read_dir_next.calls -ne ($walk.path_metadata.calls + $hits + $walk.read_dir_open.calls) -or
            $walk.directory_identity.samples -ne $walk.directory_identity.calls -or
            $walk.read_dir_open.samples -ne $walk.read_dir_open.calls -or
            $walk.path_metadata.samples -ne [Math]::Ceiling($walk.path_metadata.calls / 64.0) -or
            $walk.file_hardlink_identity.samples -ne [Math]::Ceiling($walk.file_hardlink_identity.calls / 64.0)) {
            throw 'Hosted walk profile counters did not match verified fixture coverage'
        }
        $walk
    }

    function Assert-FixtureUnchanged($profile) {
        $after = Read-SeedTruth $profile $profile.Expected
        foreach ($file in $profile.Before.Keys) {
            if ($after[$file] -cne $profile.Before[$file]) { throw 'Fixture contents changed' }
        }
    }

    function Invoke-FixtureInventory($profile, [Diagnostics.Stopwatch]$SequenceClock,
        [ValidateSet('legacy', 'single_handle')][string]$Variant = 'legacy') {
        $report.stage = 'analyze-' + $profile.Id + '-' + $Variant
        Assert-OwnedVolumes -CheckNonce
        $suffix = if ($Variant -eq 'single_handle') { '-single' } else { '' }
        $cache = Join-Path 'G:\' ('FaddaRecData-' + $profile.Id + $suffix)
        if (Test-Path -LiteralPath $cache) { throw 'Fixture Analyze cache must be new' }
        $env:FADDA_DATA_DIR = $cache
        $env:FADDA_CAPTURE_ANALYZE_METRICS = '1'
        if ($WalkProfile) {
            $env:FADDA_CI_WALK_PROFILE = $RunnerEnvironment
            $env:FADDA_CI_WALK_GUID = if ($profile.Id -eq 'a') { $sourceA.UniqueId } else { $sourceB.UniqueId }
            $env:FADDA_CI_WALK_VARIANT = $Variant
            try { $invocation = Invoke-ScopedFixtureCommand $profile '--analyze' $SequenceClock $Variant }
            finally {
                $env:FADDA_CI_WALK_PROFILE = $null
                $env:FADDA_CI_WALK_GUID = $null
                $env:FADDA_CI_WALK_VARIANT = $null
            }
        } else {
            $invocation = Invoke-ScopedFixtureCommand $profile '--analyze' $SequenceClock
        }
        [pscustomobject]@{ Cache = $cache; Invocation = $invocation }
    }

    function Invoke-FixtureAdvisory($profile, [Diagnostics.Stopwatch]$SequenceClock) {
        $report.stage = 'advisory-' + $profile.Id
        Assert-OwnedVolumes -CheckNonce
        $cache = Join-Path 'G:\' ('FaddaRecMustNotCreate-' + $profile.Id)
        if (Test-Path -LiteralPath $cache) { throw 'Fixture advisory sentinel must not exist' }
        $env:FADDA_DATA_DIR = $cache
        $env:FADDA_CAPTURE_ANALYZE_METRICS = $null
        $invocation = Invoke-ScopedFixtureCommand $profile '--recommend-read-only' $SequenceClock
        [pscustomobject]@{ Cache = $cache; Invocation = $invocation }
    }

    # The scale schedule times only fresh CLI processes and lightweight ownership checks.
    # Heavy fixture and result verification are deliberately outside this interval.
    $env:FADDA_CAPTURE_USN_FIXTURE = $null
    $analyzeSequence = [Diagnostics.Stopwatch]::StartNew()
    if ($scaled) {
        $jointClock = $analyzeSequence
        foreach ($profile in $profiles) {
            if ($WalkAb -and $profile.Id -eq 'b') {
                $profile.CandidateRun = Invoke-FixtureInventory $profile $jointClock 'single_handle'
            }
            $profile.InventoryRun = Invoke-FixtureInventory $profile $jointClock
            if ($WalkAb -and $profile.Id -eq 'a') {
                $profile.CandidateRun = Invoke-FixtureInventory $profile $jointClock 'single_handle'
            }
        }
        $analyzePhaseMs = $jointClock.ElapsedMilliseconds
        $advisorySequence = [Diagnostics.Stopwatch]::StartNew()
        foreach ($profile in $profiles) {
            $profile.AdvisoryRun = Invoke-FixtureAdvisory $profile $jointClock
        }
        $jointClock.Stop()
        $advisorySequence.Stop()
        $report.scale50k.schedule = if ($WalkAb) {
            'a legacy, a single_handle, b single_handle, b legacy, advisory a, advisory b; not GUI paint'
        } else {
            'analyze a, analyze b, advisory a, advisory b; not GUI paint'
        }
        $report.scale50k.first_analyze_completion_ms = $profiles[0].InventoryRun.Invocation.EndFromSequenceMs
        $report.scale50k.last_analyze_completion_ms = $profiles[1].InventoryRun.Invocation.EndFromSequenceMs
        $report.scale50k.first_advisory_completion_ms = $profiles[0].AdvisoryRun.Invocation.EndFromSequenceMs
        $report.scale50k.last_advisory_completion_ms = $profiles[1].AdvisoryRun.Invocation.EndFromSequenceMs
        $report.scale50k.joint_sequence_wall_ms = $jointClock.ElapsedMilliseconds
        if ($WalkAb) {
            $report.walk_ab = [ordered]@{
                order = 'a legacy then candidate; b candidate then legacy'
                sample_limit = 'one pair per source on one runner; OS cache uncontrolled; not a speed gate'
                sum_of_four_inventory_process_walls_ms = $profiles[0].InventoryRun.Invocation.WallMs +
                    $profiles[0].CandidateRun.Invocation.WallMs +
                    $profiles[1].CandidateRun.Invocation.WallMs +
                    $profiles[1].InventoryRun.Invocation.WallMs
                parity_verified = $false
            }
        } else {
            $report.scale50k.sum_of_four_process_walls_ms = $profiles[0].InventoryRun.Invocation.WallMs +
                $profiles[1].InventoryRun.Invocation.WallMs +
                $profiles[0].AdvisoryRun.Invocation.WallMs +
                $profiles[1].AdvisoryRun.Invocation.WallMs
        }
    }

    foreach ($profile in $profiles) {
        $run = if ($scaled) { $profile.InventoryRun } else { Invoke-FixtureInventory $profile }
        $cache = $run.Cache
        $result = $run.Invocation
        if (-not $scaled -and $profile.Id -eq 'b') { $analyzeSequence.Stop() }

        $expectedFiles = $profile.TotalFiles
        $expectedBytes = $profile.TotalBytes
        if ($scaled) {
            $expectedFiles += $report.scale50k.noise_files_per_source
            $expectedBytes += $report.scale50k.noise_logical_bytes_per_source
        }

        $expectedExtraLinks = if ($WalkAb) { 1 } else { 0 }
        $report.stage = 'verify-inventory-' + $profile.Id
        $scanJson = Get-Content -LiteralPath (Join-Path $cache 'last_scan_completeness.json') -Raw
        Assert-FaddaMeasuredWalkIterationZero $scanJson
        $scan = $scanJson | ConvertFrom-Json
        $metricsPath = Join-Path $cache 'analyze_benchmark.json'
        $verifyPhases = $null -ne $AnalyzePhaseProvenance -and $profile.Id -ceq 'a'
        if ($verifyPhases) {
            $report.stage = 'verify-analyze-phase-a'
            if ($expectedFiles -ne $phaseFiles -or $expectedBytes -ne $phaseLogicalBytes) {
                throw 'Analyze phase manifest changed'
            }
            $metricsLength = (Get-Item -LiteralPath $metricsPath).Length
            if ($metricsLength -le 0 -or $metricsLength -gt 1024) {
                throw 'Analyze phase metrics payload was not bounded'
            }
        }
        $metricsJson = Get-Content -LiteralPath $metricsPath -Raw
        $metrics = $metricsJson | ConvertFrom-Json
        if ($scan.target_root -ne $profile.Root -or $scan.scan_mode -ne 'WALK_FALLBACK' -or
            $scan.base_index_mode -ne 'WALK_FALLBACK' -or $scan.filesystem_type -ne 'NTFS' -or
            $scan.index_db_bytes -ne 0 -or $scan.permission_denied_dirs -ne 0 -or
            $scan.reparse_junctions_skipped -ne 0 -or $scan.cloud_placeholders_skipped -ne 0 -or
            $scan.indexed_files -ne $expectedFiles -or $scan.indexed_logical_bytes -ne $expectedBytes -or
            $scan.hardlink_extra_names_deduped -ne $expectedExtraLinks -or
            $null -eq $metrics.analyze_elapsed_ms) {
            throw 'Synthetic profile inventory did not match independent file and byte counts'
        }
        $report.stage = if ($scaled) { 'verify-labels-after-cli-' + $profile.Id }
            else { 'verify-unchanged-after-analyze-' + $profile.Id }
        Assert-FixtureUnchanged $profile
        if ($verifyPhases) {
            $report.stage = 'verify-analyze-phase-a'
            Assert-OwnedVolumes -CheckNonce
            $stdoutLength = (Get-Item -LiteralPath $result.Stdout).Length
            if ($stdoutLength -le 0 -or $stdoutLength -gt 16384) {
                throw 'Analyze phase stdout was not bounded'
            }
            $phaseSample = ConvertFrom-FaddaAnalyzePhases $metricsJson @(Get-Content -LiteralPath $result.Stdout) $profile.Root $cache -ExpectedFiles $phaseFiles
        }
        $profile.Evidence = [ordered]@{
            source = $profile.Id
            inventory = [ordered]@{
                mode = $scan.scan_mode
                expected_files = $expectedFiles
                expected_logical_bytes = $expectedBytes
                indexed_files = $scan.indexed_files
                indexed_logical_bytes = $scan.indexed_logical_bytes
                hardlink_extra_names_deduped = $scan.hardlink_extra_names_deduped
                unchanged = if ($scaled) { $null } else { $true }
                process_wall_ms = $result.WallMs
                analyze_ms = $metrics.analyze_elapsed_ms
                peak_working_set_bytes = $metrics.peak_working_set_bytes
                peak_private_commit_bytes = $metrics.peak_private_commit_bytes
            }
            advisory = $null
        }
        $report.sources += $profile.Evidence
        if ($WalkProfile) {
            $report.stage = 'verify-walk-profile-' + $profile.Id
            $profile.Evidence.inventory.walk_profile = Read-FixtureWalkProfile $cache $scan
        }
        if ($WalkAb) {
            $report.stage = 'verify-walk-ab-' + $profile.Id
            $candidateCache = $profile.CandidateRun.Cache
            $candidateJson = Get-Content -LiteralPath (Join-Path $candidateCache 'last_scan_completeness.json') -Raw
            Assert-FaddaMeasuredWalkIterationZero $candidateJson
            $candidate = $candidateJson | ConvertFrom-Json
            $candidateMetrics = Get-Content -LiteralPath (Join-Path $candidateCache 'analyze_benchmark.json') -Raw | ConvertFrom-Json
            $candidateWalk = Read-FixtureWalkProfile $candidateCache $candidate 'single_handle'
            if ($candidate.indexed_files -ne $expectedFiles -or $candidate.indexed_logical_bytes -ne $expectedBytes -or
                $null -eq $candidateMetrics.analyze_elapsed_ms) {
                throw 'Single-handle walk did not independently match the fixture totals'
            }
            foreach ($field in @('target_root', 'scan_mode', 'base_index_mode', 'filesystem_type', 'index_db_bytes',
                'indexed_files', 'indexed_dirs', 'indexed_logical_bytes', 'indexed_allocated_bytes',
                'permission_denied_dirs', 'reparse_junctions_skipped', 'cloud_placeholders_skipped',
                'cloud_placeholder_logical_bytes', 'hardlink_extra_names_deduped')) {
                if ($null -eq $candidate.$field -or $candidate.$field -cne $scan.$field) { throw 'Walk control/candidate coverage differed' }
            }
            if ($candidateWalk.metadata_digest -cne $profile.Evidence.inventory.walk_profile.metadata_digest) {
                throw 'Single-handle walk directory/identity/mtime metadata differed from control'
            }
            $profile.Evidence.inventory_ab = [ordered]@{
                mode = $candidate.scan_mode
                indexed_files = $candidate.indexed_files
                indexed_logical_bytes = $candidate.indexed_logical_bytes
                hardlink_extra_names_deduped = $candidate.hardlink_extra_names_deduped
                metadata_matches_control = $true
                process_wall_ms = $profile.CandidateRun.Invocation.WallMs
                analyze_ms = $candidateMetrics.analyze_elapsed_ms
                peak_working_set_bytes = $candidateMetrics.peak_working_set_bytes
                peak_private_commit_bytes = $candidateMetrics.peak_private_commit_bytes
                walk_profile = $candidateWalk
            }
        }
    }
    if ($WalkAb) { $report.walk_ab.parity_verified = $true }
    $report.first_completed_analyze_process_wall_ms = $report.sources[0].inventory.process_wall_ms
    $report.two_source_analyze_sequence_wall_ms = if ($scaled) { $analyzePhaseMs } else { $analyzeSequence.ElapsedMilliseconds }

    if (-not $scaled) { $advisorySequence = [Diagnostics.Stopwatch]::StartNew() }
    foreach ($profile in $profiles) {
        $run = if ($scaled) { $profile.AdvisoryRun } else { Invoke-FixtureAdvisory $profile }
        $advisoryCache = $run.Cache
        $result = $run.Invocation
        if (-not $scaled -and $profile.Id -eq 'b') { $advisorySequence.Stop() }

        $report.stage = 'verify-advisory-contract-' + $profile.Id
        if (Test-Path -LiteralPath $advisoryCache) { throw 'Public advisory created Fadda storage' }
        $length = (Get-Item -LiteralPath $result.Stdout).Length
        if ($length -eq 0 -or $length -gt 16384) { throw 'Public advisory emitted empty or oversized stdout' }
        $advisory = Get-Content -LiteralPath $result.Stdout -Raw | ConvertFrom-Json
        Assert-ExactJsonFields $advisory @('mode', 'actionable', 'target_root', 'elapsed_ms', 'omitted', 'items')
        if ($advisory.mode -cne 'bounded_profile_cache_observation_v1' -or
            $advisory.actionable -isnot [bool] -or $advisory.actionable -or
            $advisory.target_root -cne $profile.Root -or $advisory.items -isnot [array] -or
            $advisory.items.Count -gt 16 -or
            ($advisory.elapsed_ms -isnot [int] -and $advisory.elapsed_ms -isnot [long]) -or
            ($advisory.omitted -isnot [int] -and $advisory.omitted -isnot [long]) -or
            $advisory.elapsed_ms -lt 0 -or $advisory.omitted -lt 0) {
            throw 'Public advisory violated its bounded, observation-only schema'
        }

        $report.stage = 'verify-advisory-labels-' + $profile.Id
        $seen = @{}
        $caseByPath = @{}
        foreach ($case in $profile.Cases) { $caseByPath.Add($case.Dir, $case) }
        foreach ($row in $advisory.items) {
            Assert-ExactJsonFields $row @('relative', 'tier', 'rule', 'files', 'logical_bytes')
            $relative = $row.relative
            if ($relative -isnot [string] -or $seen.ContainsKey($relative) -or
                $row.tier -cne 'OBSERVATION_ONLY' -or -not $caseByPath.ContainsKey($relative)) {
                throw 'Public advisory exposed an unknown, duplicate, unsafe or out-of-scope row'
            }
            $case = $caseByPath[$relative]
            if ($relative -cne $case.Dir -or -not $case.ExpectObservation -or $row.rule -cne $case.Rule) {
                throw 'Unexpected advisory for protected, unknown, age-gated, or lookalike content'
            }
            $covered = @($profile.Expected.Keys | Where-Object {
                $_.StartsWith($relative + '\', [StringComparison]::Ordinal)
            })
            [long]$coveredBytes = 0
            foreach ($file in $covered) { $coveredBytes += $profile.Expected[$file] }
            if (($row.files -isnot [int] -and $row.files -isnot [long]) -or
                ($row.logical_bytes -isnot [int] -and $row.logical_bytes -isnot [long]) -or
                $covered.Count -eq 0 -or $row.files -ne $covered.Count -or $row.logical_bytes -ne $coveredBytes) {
                throw 'Advisory counts or bytes differ from independent recursive label truth'
            }
            $seen.Add($relative, $row)
        }

        $report.stage = 'verify-unchanged-after-advisory-' + $profile.Id
        Assert-FixtureUnchanged $profile
        $caseResults = @(foreach ($case in $profile.Cases) {
            $row = $seen[$case.Dir]
            [ordered]@{
                case_id = $case.Id
                expected = if ($case.ExpectObservation) { 'OBSERVATION_ONLY' } else { 'NOT_OFFERED' }
                observed = if ($row) { $row.tier } else { 'NOT_OFFERED' }
                rule = if ($row) { $row.rule } else { $null }
                fixture_expects_abstention = [bool]$case.ExpectAbstention
            }
        })
        $profile.Evidence.advisory = [ordered]@{
            mode = $advisory.mode
            actionable = $false
            observed_rows = $advisory.items.Count
            omitted = $advisory.omitted
            expected_omitted = $profile.ExpectedOmissions
            cache_created = $false
            unchanged = if ($scaled) { $null } else { $true }
            process_wall_ms = $result.WallMs
            observation_ms = $advisory.elapsed_ms
            cases = $caseResults
        }
        if (@($caseResults | Where-Object { $_.expected -cne $_.observed }).Count -ne 0) {
            $report.stage = 'missing-expected-observation-' + $profile.Id
            throw 'A rule-backed expected public observation was not offered'
        }
        if ($advisory.omitted -ne $profile.ExpectedOmissions) {
            $report.stage = 'unexpected-advisory-omission-count-' + $profile.Id
            throw 'Anonymous advisory omission count differs from fixture truth'
        }
    }
    $report.first_completed_advisory_process_wall_ms = $report.sources[0].advisory.process_wall_ms
    $report.two_source_advisory_sequence_wall_ms = $advisorySequence.ElapsedMilliseconds
    if ($WalkRepeat) {
        . (Join-Path $PSScriptRoot 'assert_walk_repeat_ci.ps1')
        $walkRepeatPhasesA = Test-FaddaWalkRepeat $profiles $exe $sourceA $sourceB $report
    }

    # Native proof is separate from the release CLI output. Execute the ignored
    # Rust test only while these exact owned X: and Y: fixtures remain attached.
    $report.stage = 'native-advisory-ownership'
    Assert-OwnedVolumes -CheckNonce
    foreach ($profile in $profiles) {
        Assert-PlainFixtureRoot $profile
        Assert-FixtureUnchanged $profile
    }
    $nativeCache = 'G:\FaddaNativeAdvisoryMustNotCreate'
    if (Test-Path -LiteralPath $nativeCache) { throw 'Native advisory cache sentinel already exists' }
    $nativeStdout = Join-Path $work 'native-advisory.stdout'
    $nativeStderr = Join-Path $work 'native-advisory.stderr'
    $nativeArgs = @(
        'test', '--locked', '--release', '--bin', 'fadda',
        'recommend_read_only::windows::hosted_native_scope_fixture',
        '--', '--exact', '--ignored', '--nocapture'
    )
    $nativeOldNonce = $env:FADDA_NATIVE_SCOPE_FIXTURE_NONCE
    $nativeOldData = $env:FADDA_DATA_DIR
    $report.stage = 'native-advisory-entrypoint'
    try {
        $env:FADDA_NATIVE_SCOPE_FIXTURE_NONCE = $nonce
        $env:FADDA_DATA_DIR = $nativeCache
        $startOptions = @{
            FilePath = (Get-Command cargo -CommandType Application).Source
            ArgumentList = $nativeArgs
            WorkingDirectory = (Split-Path -Parent $PSScriptRoot)
            RedirectStandardOutput = $nativeStdout
            RedirectStandardError = $nativeStderr
            PassThru = $true
        }
        $nativeProcess = Start-Process @startOptions
        try {
            if (-not $nativeProcess.WaitForExit(90000)) {
                try { $nativeProcess.Kill($true) } catch { }
                throw 'Native advisory test timed out'
            }
            $nativeExitCode = $nativeProcess.ExitCode
        } finally {
            $nativeProcess.Dispose()
        }
    } finally {
        $env:FADDA_NATIVE_SCOPE_FIXTURE_NONCE = $nativeOldNonce
        $env:FADDA_DATA_DIR = $nativeOldData
    }
    Assert-OwnedVolumes -CheckNonce
    foreach ($profile in $profiles) { Assert-FixtureUnchanged $profile }
    if (Test-Path -LiteralPath $nativeCache) { throw 'Native advisory created Fadda storage' }
    $nativeMarker = 'NATIVE_SCOPE_FIXTURE_PASS a_rows=1 a_omitted=0 b_rows=2 b_omitted=1 cross_binding=rejected invalid_scope=rejected cancelled=discarded'
    if ($nativeExitCode -ne 0 -or (Get-Item -LiteralPath $nativeStdout).Length -gt 16384) {
        throw 'Ignored native contract test did not verify the fixture cases'
    }
    $matchingMarkers = @(Get-Content -LiteralPath $nativeStdout | Where-Object {
        $_.EndsWith($nativeMarker, [StringComparison]::Ordinal)
    })
    if ($matchingMarkers.Count -ne 1) {
        throw 'Native contract test did not produce the expected verification marker'
    }
    $report.native_advisory = [ordered]@{
        mode = 'typed_native_profile_observation'
        source_a_rows = 1
        source_a_omissions = 0
        source_b_rows = 2
        source_b_omissions = 1
        cross_binding_rejected = $true
        invalid_scope_rejected = $true
        cancelled_without_report = $true
        cache_created = $false
        both_sources_unchanged = if ($scaled) { $null } else { $true }
        interactive_picker_tested = $false
    }

    $report.stage = 'verify-both-sources-unchanged'
    Assert-OwnedVolumes -CheckNonce
    if ($scaled) { $postClock = [Diagnostics.Stopwatch]::StartNew() }
    foreach ($profile in $profiles) {
        Assert-FixtureUnchanged $profile
        if ($scaled) {
            $noiseTruth = Assert-FaddaNoiseFixture $profile
            $report.scale50k.postvalidation += $noiseTruth
        }
    }
    if ($scaled) {
        $postClock.Stop()
        $report.scale50k.postvalidation_ms = $postClock.ElapsedMilliseconds
        $report.scale50k.labeled_payload_hashes_verified = $true
        $report.scale50k.source_verification = 'all labeled payload hashes and all noise paths/lengths; 1000 sampled noise hashes per source'
    } else {
        $report.both_sources_unchanged = $true
    }
    if (-not $scaled -and -not $WalkProfile -and -not $WalkAb -and -not $WalkRepeat -and
        $env:GITHUB_REF -ceq 'refs/heads/dot/fadda-quality-overhaul') {
        . (Join-Path $PSScriptRoot 'assert_duplicate_main_stream_ci.ps1')
        Test-FaddaDuplicateMainStreamFixture $exe $work $nonce $report
        . (Join-Path $PSScriptRoot 'assert_local_migration_ci.ps1')
        Test-FaddaLocalMigrationFixture $work $nonce $report
        . (Join-Path $PSScriptRoot 'assert_data_rescue_ci.ps1')
        Test-FaddaDataRescueAcrossOwnedVolumes $work $nonce $report
    }
    if ($null -ne $AnalyzePhaseProvenance) {
        $report.stage = 'verify-analyze-phase-a'
        if ($null -eq $phaseSample) { throw 'No verified scoped Analyze phase sample' }
        $phaseReceipt = [ordered]@{
            provenance = $AnalyzePhaseProvenance
            files = $phaseFiles
            logical_bytes = $phaseLogicalBytes
            offsets = $phaseSample
            limitations = if ($scaled) {
                'One owned hosted scale50k subtree (source A); OS cache uncontrolled. Analyze call offsets only, not model CPU, first paint, or real-drive speed.'
            } else {
                'One owned hosted smoke subtree; OS cache uncontrolled. Analyze call offsets only, not model CPU, first paint, or real-drive speed.'
            }
        }
        if ($scaled) {
            $report.scale50k.analyze_phases_a = $phaseReceipt
        } else {
            $report.analyze_phases = $phaseReceipt
        }
    }
    if ($WalkRepeat) { $report.walk_repeat.analyze_phases_a = $walkRepeatPhasesA }
    $report.stage = 'passed'
    $report.passed = $true
}
