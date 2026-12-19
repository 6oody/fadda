# Internal hosted helper. The A/B correctness checks and owned fixture checks are required first.
function New-FaddaWalkRepeatPhasePairs($ExistingPairs, [hashtable]$OffsetsBySlot) {
    $sourcePairs = @($ExistingPairs | Where-Object { $_.source -ceq 'a' })
    if ($sourcePairs.Count -ne 4 -or $OffsetsBySlot.Count -ne 8) {
        throw 'Source A phase sample set was incomplete'
    }
    $used = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($pair in $sourcePairs) {
        if ($pair.block -notin @(1, 2) -or $pair.first_position -notin @(1, 3)) {
            throw 'Unexpected source A phase pair slot'
        }
        $firstSlot = '{0}{1}' -f $pair.block, $pair.first_position
        $secondSlot = '{0}{1}' -f $pair.block, ($pair.first_position + 1)
        $first = $OffsetsBySlot[$firstSlot]
        $second = $OffsetsBySlot[$secondSlot]
        if ($null -eq $first -or $null -eq $second -or
            -not $used.Add($firstSlot) -or -not $used.Add($secondSlot) -or $first.variant -cne $pair.first_variant) {
            throw 'Source A phase samples did not match the verified pair order'
        }
        if ($first.variant -ceq 'legacy' -and $second.variant -ceq 'single_handle') {
            $control = $first.offsets
            $candidate = $second.offsets
        } elseif ($first.variant -ceq 'single_handle' -and $second.variant -ceq 'legacy') {
            $control = $second.offsets
            $candidate = $first.offsets
        } else {
            throw 'Source A phase pair did not contain both variants'
        }
        [ordered]@{
            block = $pair.block
            first_position = $pair.first_position
            first_variant = $pair.first_variant
            legacy_inventory_return_ns = $control.inventory_return_ns
            legacy_terminal_return_ns = $control.terminal_return_ns
            candidate_inventory_return_ns = $candidate.inventory_return_ns
            candidate_terminal_return_ns = $candidate.terminal_return_ns
        }
    }
}

function Test-FaddaWalkRepeat($profiles, $candidateExe, $sourceA, $sourceB, $report) {
    $report.stage = 'walk-repeat-verify-control'
    Assert-OwnedVolumes -CheckNonce
    $controlExe = Join-Path $env:RUNNER_TEMP 'fadda-walk-repeat-control.exe'
    $controlItem = Get-Item -LiteralPath $controlExe -Force
    if ($controlItem.PSIsContainer -or ($controlItem.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Walk repeat control was not an ordinary local executable'
    }
    $controlHash = (Get-FileHash -LiteralPath $controlExe -Algorithm SHA256).Hash
    $candidateHash = (Get-FileHash -LiteralPath $candidateExe -Algorithm SHA256).Hash
    if ($controlHash -eq $candidateHash -or -not $report.walk_ab.parity_verified) {
        throw 'Walk repeat needs distinct builds and the preceding profiled parity check'
    }
    $report.walk_repeat = [ordered]@{
        builds = [ordered]@{
            control_feature_off_sha256 = $controlHash
            candidate_hits_only_sha256 = $candidateHash
        }
        design = 'two ABBA/BAAB blocks per owned source; A starts ABBA, B starts BAAB; A=feature-off control'
        clocks = 'fresh process wall; internal Analyze; candidate acceptance-hit receipt only, no per-entry phase timers'
        limitations = 'OS cache uncontrolled and warmed by previous fixture verification/scans; one hosted runner; no p95, cold-device or production speed claim'
        samples = @()
        pairs = @()
        passed = $false
    }

    $invocations = [Collections.Generic.List[object]]::new()
    foreach ($block in 1, 2) {
        foreach ($profile in $profiles) {
            $controlFirst = ($profile.Id -eq 'a' -and $block -eq 1) -or ($profile.Id -eq 'b' -and $block -eq 2)
            $pattern = if ($controlFirst) { @('legacy', 'single_handle', 'single_handle', 'legacy') }
                else { @('single_handle', 'legacy', 'legacy', 'single_handle') }
            foreach ($position in 1..4) {
                $variant = $pattern[$position - 1]
                $slot = '{0}{1}' -f $block, $position
                $report.stage = 'walk-repeat-launch-' + $profile.Id + '-' + $slot
                Assert-OwnedVolumes -CheckNonce
                $cache = Join-Path 'G:\' ('FaddaRecRepeat-' + $profile.Id + '-' + $slot)
                if (Test-Path -LiteralPath $cache) { throw 'Walk repeat cache must be new' }
                $env:FADDA_DATA_DIR = $cache
                $env:FADDA_CAPTURE_ANALYZE_METRICS = '1'
                try {
                    if ($variant -eq 'single_handle') {
                        $env:FADDA_CI_WALK_PROFILE = $RunnerEnvironment
                        $env:FADDA_CI_WALK_GUID = if ($profile.Id -eq 'a') { $sourceA.UniqueId } else { $sourceB.UniqueId }
                        $env:FADDA_CI_WALK_VARIANT = 'single_handle'
                        $env:FADDA_CI_WALK_REPEAT_SLOT = $slot
                    }
                    $binary = if ($variant -eq 'legacy') { $controlExe } else { $candidateExe }
                    $result = Invoke-ScopedFixtureCommand $profile '--analyze' $null $variant $slot $binary
                } finally {
                    $env:FADDA_CI_WALK_PROFILE = $null
                    $env:FADDA_CI_WALK_GUID = $null
                    $env:FADDA_CI_WALK_VARIANT = $null
                    $env:FADDA_CI_WALK_REPEAT_SLOT = $null
                }
                $invocations.Add([pscustomobject]@{
                    Profile = $profile; Block = $block; Position = $position
                    Slot = $slot; Variant = $variant; Cache = $cache; WallMs = $result.WallMs
                    Stdout = $result.Stdout
                })
            }
        }
    }

    $env:FADDA_CAPTURE_ANALYZE_METRICS = $null
    Assert-OwnedVolumes -CheckNonce
    $stagedPhasesA = [Collections.Generic.List[object]]::new()
    foreach ($run in $invocations) {
        $profile = $run.Profile
        $report.stage = 'walk-repeat-verify-' + $profile.Id + '-' + $run.Slot
        $scanJson = Get-Content -LiteralPath (Join-Path $run.Cache 'last_scan_completeness.json') -Raw
        Assert-FaddaMeasuredWalkIterationZero $scanJson
        $scan = $scanJson | ConvertFrom-Json
        $metricsJson = Get-Content -LiteralPath (Join-Path $run.Cache 'analyze_benchmark.json') -Raw
        $metrics = $metricsJson | ConvertFrom-Json
        $verified = $profile.Evidence.inventory
        if ($scan.target_root -cne $profile.Root -or $scan.scan_mode -ne 'WALK_FALLBACK' -or
            $scan.base_index_mode -ne 'WALK_FALLBACK' -or $scan.filesystem_type -ne 'NTFS' -or
            $scan.indexed_files -ne $verified.expected_files -or $scan.indexed_logical_bytes -ne $verified.expected_logical_bytes -or
            $scan.indexed_dirs -ne $verified.walk_profile.read_dir_open.calls -or
            $scan.index_db_bytes -ne 0 -or $scan.reparse_junctions_skipped -ne 0 -or
            $scan.permission_denied_dirs -ne 0 -or $scan.cloud_placeholders_skipped -ne 0 -or
            $scan.hardlink_extra_names_deduped -ne $verified.hardlink_extra_names_deduped -or
            $null -eq $metrics.analyze_elapsed_ms) {
            throw 'Walk repeat inventory failed verified fixture parity'
        }

        $hits = $null
        $receiptPath = Join-Path $run.Cache 'walk_profile.json'
        if ($run.Variant -eq 'single_handle') {
            $length = (Get-Item -LiteralPath $receiptPath).Length
            if ($length -le 0 -or $length -gt 512) { throw 'Walk repeat hit receipt was not bounded' }
            $receipt = Get-Content -LiteralPath $receiptPath -Raw | ConvertFrom-Json
            Assert-ExactJsonFields $receipt @('schema_version', 'variant', 'single_handle_hits')
            $hits = $receipt.single_handle_hits
            if ($receipt.schema_version -ne 1 -or $receipt.variant -cne 'single_handle' -or
                ($hits -isnot [long] -and $hits -isnot [int]) -or $hits -le 0 -or
                $hits -gt ($scan.indexed_files + $scan.hardlink_extra_names_deduped)) {
                throw 'Walk repeat variant was not exercised'
            }
        } elseif (Test-Path -LiteralPath $receiptPath) {
            throw 'Feature-off walk control emitted a candidate receipt'
        }

        if ($profile.Id -ceq 'a') {
            $stagedPhasesA.Add([pscustomobject]@{
                Run = $run; Json = $metricsJson; Files = $scan.indexed_files
                LogicalBytes = $scan.indexed_logical_bytes; ExtraLinks = $scan.hardlink_extra_names_deduped; Hits = $hits
            })
        }
        $report.walk_repeat.samples += [ordered]@{
            source = $profile.Id
            block = $run.Block
            position = $run.Position
            variant = $run.Variant
            mode = $scan.scan_mode
            indexed_dirs = $scan.indexed_dirs
            indexed_files = $scan.indexed_files
            indexed_logical_bytes = $scan.indexed_logical_bytes
            hardlink_extra_names_deduped = $scan.hardlink_extra_names_deduped
            candidate_hits = $hits
            process_wall_ms = $run.WallMs
            analyze_ms = $metrics.analyze_elapsed_ms
            peak_working_set_bytes = $metrics.peak_working_set_bytes
            peak_private_commit_bytes = $metrics.peak_private_commit_bytes
        }
    }

    $report.stage = 'walk-repeat-pair-summary'
    foreach ($source in 'a', 'b') {
        foreach ($block in 1, 2) {
            foreach ($first in 1, 3) {
                $pair = @($report.walk_repeat.samples | Where-Object {
                    $_.source -eq $source -and $_.block -eq $block -and $_.position -in @($first, ($first + 1))
                } | Sort-Object { $_.position })
                $actual = @($pair | Where-Object { $_.variant -eq 'single_handle' })
                $control = @($pair | Where-Object { $_.variant -eq 'legacy' })
                if ($actual.Count -ne 1 -or $control.Count -ne 1 -or $pair.Count -ne 2) {
                    throw 'Walk repeat pair was not balanced'
                }
                $report.walk_repeat.pairs += [ordered]@{
                    source = $source; block = $block; first_position = $first
                    first_variant = $pair[0].variant
                    candidate_to_control_wall = if ($control[0].process_wall_ms -gt 0) {
                        [Math]::Round($actual[0].process_wall_ms / $control[0].process_wall_ms, 3)
                    } else { $null }
                    candidate_to_control_analyze = if ($control[0].analyze_ms -gt 0) {
                        [Math]::Round($actual[0].analyze_ms / $control[0].analyze_ms, 3)
                    } else { $null }
                }
            }
        }
    }
    if ($report.walk_repeat.samples.Count -ne 16 -or $report.walk_repeat.pairs.Count -ne 8) {
        throw 'Walk repeat result set was incomplete'
    }
    $report.walk_repeat.passed = $true

    # Post-process existing A offsets; no added work inside the timed calls.
    $report.stage = 'walk-repeat-analyze-phases-a'
    Assert-OwnedVolumes -CheckNonce
    $offsetsBySlot = @{}
    foreach ($entry in $stagedPhasesA) {
        $run = $entry.Run
        if ($entry.Files -ne 50005 -or $entry.LogicalBytes -ne 51243008 -or $entry.ExtraLinks -ne 1 -or
            ($run.Variant -ceq 'single_handle' -and $entry.Hits -ne 50006)) {
            throw 'Source A phase sample was not the exact fully exercised hardlink fixture'
        }
        $jsonBytes = [Text.Encoding]::UTF8.GetByteCount($entry.Json)
        $stdoutBytes = (Get-Item -LiteralPath $run.Stdout).Length
        if ($jsonBytes -le 0 -or $jsonBytes -gt 1024 -or $stdoutBytes -le 0 -or $stdoutBytes -gt 16384) {
            throw 'Source A phase metrics or stdout were not bounded'
        }
        $offsets = ConvertFrom-FaddaAnalyzePhases $entry.Json @(Get-Content -LiteralPath $run.Stdout) $run.Profile.Root $run.Cache -ExpectedFiles 50005
        $offsetsBySlot.Add($run.Slot, [ordered]@{ variant = $run.Variant; offsets = $offsets })
    }
    # Return privately; the outer fixture publishes this only after all existing postchecks.
    return [ordered]@{
        files = 50005
        logical_bytes = 51243008
        extra_hardlink_names = 1
        pairs = @(New-FaddaWalkRepeatPhasePairs $report.walk_repeat.pairs $offsetsBySlot)
        limitations = 'Owned hosted source A with one hardlink; OS cache uncontrolled. Analyze offsets only, not model CPU, p95, first paint, or real-drive speed.'
    }
}
