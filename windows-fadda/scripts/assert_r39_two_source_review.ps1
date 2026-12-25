# Fabricated-only eligibility helpers for the two explicit-source CLI workload.
param([switch]$SelfTest)
$ErrorActionPreference = 'Stop'
$runSelfTest=[bool]$SelfTest
. (Join-Path $PSScriptRoot 'assert_r39_owned_perf_scope.ps1')

function Assert-R39ReviewedPerfTriad($ExpectedCache, $ExpectedX, $ExpectedY,
    $ObservedCache, $ObservedX, $ObservedY, [string]$SystemDrive) {
    Assert-R39ReviewedPerfPair $ExpectedCache $ExpectedX $ObservedCache $ObservedX $SystemDrive
    Assert-R39ReviewedPerfPair $ExpectedCache $ExpectedY $ObservedCache $ObservedY $SystemDrive
    if ([string]$ObservedX.DriveLetter -cne 'X' -or [string]$ObservedY.DriveLetter -cne 'Y' -or
        [string]$ObservedX.UniqueId -eq [string]$ObservedY.UniqueId) {
        throw 'Reviewed source identities are not fixed X/Y and distinct'
    }
}
function Test-R39OrderedAnalyzePhases($Receipt) {
    if ($null -eq $Receipt) { return $false }
    $inventory = $Receipt.inventory_return_ns
    $terminal = $Receipt.terminal_return_ns
    foreach ($n in @($inventory, $terminal)) {
        if ($null -eq $n -or ($n -isnot [int] -and $n -isnot [long] -and $n -isnot [uint64])) { return $false }
    }
    return ($inventory -ge 0 -and $terminal -gt 0 -and $terminal -ge $inventory)
}
function Test-R39TwoSourceCoverage($Rows) {
    # Two repeat orders, each with sequential/concurrent and cold/warm, exactly
    # one row per fixed scoped source. Coverage parity is NOT full-volume truth.
    if ($null -eq $Rows -or @($Rows).Count -ne 16) { return $false }
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($r in $Rows) {
        if ($r.round -notin @(1,2) -or $r.method -cnotin @('sequential','concurrent') -or
            $r.phase -cnotin @('cold','warm') -or $r.source -cnotin @('X','Y') -or
            $r.target_root -cne ('{0}:\' -f $r.source) -or
            -not $seen.Add("$($r.round)/$($r.method)/$($r.phase)/$($r.source)") -or
            $r.base_index_mode -cne 'MFT_DIRECT' -or
            $null -eq $r.indexed_files -or $r.indexed_files -lt 131072 -or
            $null -eq $r.indexed_dirs -or $r.indexed_dirs -lt 8192 -or
            $null -eq $r.indexed_logical_bytes -or $r.indexed_logical_bytes -lt 134217728 -or
            $null -eq $r.usn_records_applied -or $r.usn_records_applied -ne 0 -or
            $null -eq $r.mft_total_records -or $r.mft_total_records -le 0 -or
            $null -eq $r.mft_records_read -or $r.mft_records_read -ne $r.mft_total_records -or
            $null -eq $r.index_db_bytes -or $r.index_db_bytes -le 0 -or
            $null -eq $r.peak_working_set_bytes -or $null -eq $r.peak_private_commit_bytes -or
            $null -eq $r.analyze_ms -or $r.analyze_ms -lt 0 -or
            -not (Test-R39OrderedAnalyzePhases $r)) { return $false }
        $wanted = if ($r.phase -ceq 'cold') { 'MFT_DIRECT' } else { 'USN_INCREMENTAL' }
        if ($r.actual_mode -cne $wanted) { return $false }
    }
    foreach ($letter in @('X','Y')) {
        $cohort = @($Rows | Where-Object { $_.source -ceq $letter })
        if ($cohort.Count -ne 8) { return $false }
        foreach ($r in $cohort) {
            if ($r.indexed_files -ne $cohort[0].indexed_files -or
                $r.indexed_dirs -ne $cohort[0].indexed_dirs -or
                $r.indexed_logical_bytes -ne $cohort[0].indexed_logical_bytes -or
                $r.mft_total_records -ne $cohort[0].mft_total_records) { return $false }
        }
    }
    return ($seen.Count -eq 16)
}

if ($runSelfTest) {
    function New-FabricatedVolume([string]$Letter, [string]$Label, [string]$Id, [string]$Fs='NTFS') {
        [pscustomobject]@{ DriveLetter=$Letter; FileSystemLabel=$Label; UniqueId=$Id; FileSystem=$Fs }
    }
    $c=New-FabricatedVolume 'G' 'FaddaPerfCache' 'cache'
    $x=New-FabricatedVolume 'X' 'FaddaPerfScan' 'source-x'
    $y=New-FabricatedVolume 'Y' 'FaddaPerfScan' 'source-y'
    Assert-R39ReviewedPerfTriad $c $x $y $c $x $y 'C:'
    $aliased=New-FabricatedVolume 'Y' 'FaddaPerfScan' 'SOURCE-X'
    $triadCases=@(
        @{ a=$c; b=$x; d=$null; system='C:' },
        @{ a=$c; b=$x; d=$x; system='C:' },
        @{ a=$c; b=$y; d=$x; system='C:' },
        @{ a=$c; b=$x; d=$y; system='X:' },
        @{ a=$c; b=$x; d=$y; system='Y:' },
        @{ a=$c; b=$x; d=$y; system='G:' },
        @{ a=$c; b=$x; d=(New-FabricatedVolume 'Y' 'FaddaPerfScan' 'other'); system='C:' }
    )
    foreach ($case in $triadCases) {
        $rejected=$false
        try { Assert-R39ReviewedPerfTriad $c $x $y $case.a $case.b $case.d $case.system }
        catch { $rejected=$true }
        if (-not $rejected) { throw 'Fabricated triad mismatch admitted' }
    }
    $rejected=$false
    try { Assert-R39ReviewedPerfTriad $c $x $aliased $c $x $aliased 'C:' }
    catch { $rejected=$true }
    if (-not $rejected) { throw 'Fabricated cross-source alias admitted' }
    Write-Output "R39_TWO_SOURCE_TRIAD_CASE_COUNT=$($triadCases.Count+2)"

    $phaseCases=@(
        @{ a=[long]0; b=[long]1; ok=$true },
        @{ a=[long]7; b=[long]7; ok=$true },
        @{ a=[long]7; b=[long]8; ok=$true },
        @{ a=$null; b=[long]8; ok=$false },
        @{ a=[long]7; b=$null; ok=$false },
        @{ a=[long]8; b=[long]7; ok=$false },
        @{ a=[long]-1; b=[long]7; ok=$false },
        @{ a=[long]0; b=[long]0; ok=$false },
        @{ a='7'; b=[long]8; ok=$false },
        @{ a=[double]7.5; b=[long]8; ok=$false }
    )
    foreach ($case in $phaseCases) {
        if ((Test-R39OrderedAnalyzePhases @{inventory_return_ns=$case.a;terminal_return_ns=$case.b}) -ne $case.ok) {
            throw 'Fabricated phase admission mismatch'
        }
    }
    Write-Output "R39_TWO_SOURCE_PHASE_CASE_COUNT=$($phaseCases.Count)"

    function New-FabricatedRows {
        foreach ($round in @(1,2)) {
            foreach ($method in @('sequential','concurrent')) {
                foreach ($phase in @('cold','warm')) {
                    foreach ($letter in @('X','Y')) {
                        [pscustomobject]@{
                            round=$round;method=$method;phase=$phase;source=$letter;target_root=('{0}:\' -f $letter)
                            base_index_mode='MFT_DIRECT';actual_mode=$(if($phase -eq 'cold'){'MFT_DIRECT'}else{'USN_INCREMENTAL'})
                            indexed_files=131073;indexed_dirs=8195;indexed_logical_bytes=134217740
                            usn_records_applied=0;mft_total_records=140000;mft_records_read=140000;index_db_bytes=50
                            peak_working_set_bytes=100;peak_private_commit_bytes=200;analyze_ms=1
                            inventory_return_ns=[long]500000;terminal_return_ns=[long]1000000
                        }
                    }
                }
            }
        }
    }
    if (-not (Test-R39TwoSourceCoverage @(New-FabricatedRows))) { throw 'Fabricated valid cohort refused' }
    $rowCases=@(
        { param($r) $r[0].target_root='Y:\' },
        { param($r) $r[0].indexed_files-- },
        { param($r) $r[0].indexed_logical_bytes-- },
        { param($r) $r[0].mft_records_read-- },
        { param($r) $r[0].usn_records_applied=1 },
        { param($r) $r[0].actual_mode='USN_INCREMENTAL' },
        { param($r) $r[0].terminal_return_ns=$null },
        { param($r) $r[0].peak_working_set_bytes=$null },
        { param($r) $r[0].source=$r[1].source; $r[0].target_root=$r[1].target_root },
        { param($r) $r[0].round=3 }
    )
    foreach ($change in $rowCases) {
        $rows=@(New-FabricatedRows)
        & $change $rows
        if (Test-R39TwoSourceCoverage $rows) { throw 'Fabricated mismatched cohort admitted' }
    }
    $rows=@(New-FabricatedRows)
    if (Test-R39TwoSourceCoverage @($rows | Select-Object -Skip 1)) { throw 'Fabricated incomplete cohort admitted' }
    Write-Output "R39_TWO_SOURCE_COVERAGE_CASE_COUNT=$($rowCases.Count+2)"
}
