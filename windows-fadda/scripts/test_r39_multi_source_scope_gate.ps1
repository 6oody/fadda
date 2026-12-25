# Fabricated multi-source timing eligibility only. No disk, process or timer I/O.
# A valid synthetic envelope is NOT evidence that Fadda supports a joined scan.
$ErrorActionPreference = 'Stop'
function Test-R39SyntheticJoinedScope($Receipt) {
    if ($null -eq $Receipt -or $Receipt.timing_kind -cne 'single_joint_process' -or
        $Receipt.terminal_complete -ne $true -or
        [string]::IsNullOrWhiteSpace([string]$Receipt.process_instance) -or
        $null -eq $Receipt.process_wall_ms -or $Receipt.process_wall_ms -lt 0) {
        return $false
    }
    $expected = @($Receipt.expected)
    $observed = @($Receipt.observed)
    if ($expected.Count -lt 2 -or $observed.Count -ne $expected.Count) { return $false }
    $remaining = [Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
    foreach ($row in $expected) {
        if ([string]::IsNullOrWhiteSpace([string]$row.scope_id) -or $remaining.ContainsKey($row.scope_id) -or
            $null -eq $row.fixture_files -or $row.fixture_files -le 0 -or
            $null -eq $row.fixture_logical_bytes -or $row.fixture_logical_bytes -lt 0) {
            return $false
        }
        $remaining.Add($row.scope_id, $row)
    }
    foreach ($row in $observed) {
        if ([string]::IsNullOrWhiteSpace([string]$row.scope_id) -or
            -not $remaining.ContainsKey($row.scope_id) -or
            $row.process_instance -cne $Receipt.process_instance -or
            $row.scope_complete -ne $true -or $row.independent_scope_manifest_verified -ne $true) {
            return $false
        }
        $truth = $remaining[$row.scope_id]
        if ($null -eq $row.observed_files -or $row.observed_files -ne $truth.fixture_files -or
            $null -eq $row.observed_logical_bytes -or $row.observed_logical_bytes -ne $truth.fixture_logical_bytes) {
            return $false
        }
        [void]$remaining.Remove($row.scope_id)
    }
    return ($remaining.Count -eq 0)
}
function New-R39JoinedScopeFixture {
    return [ordered]@{
        timing_kind = 'single_joint_process'
        process_instance = 'fabricated-joint'
        process_wall_ms = 10
        terminal_complete = $true
        expected = @(
            [ordered]@{ scope_id = 'A'; fixture_files = 5; fixture_logical_bytes = 43008 },
            [ordered]@{ scope_id = 'B'; fixture_files = 8; fixture_logical_bytes = 151552 }
        )
        observed = @(
            [ordered]@{ scope_id = 'A'; process_instance = 'fabricated-joint'; scope_complete = $true; independent_scope_manifest_verified = $true; observed_files = 5; observed_logical_bytes = 43008 },
            [ordered]@{ scope_id = 'B'; process_instance = 'fabricated-joint'; scope_complete = $true; independent_scope_manifest_verified = $true; observed_files = 8; observed_logical_bytes = 151552 }
        )
    }
}
$cases = @(
    @{ change = {}; allowed = $true },
    @{ change = { param($x) $x.expected = @($x.expected[0]); $x.observed = @($x.observed[0]) }; allowed = $false },
    @{ change = { param($x) $x.expected[1].scope_id = 'A' }; allowed = $false },
    @{ change = { param($x) $x.observed = @($x.observed[0]) }; allowed = $false },
    @{ change = { param($x) $x.observed[1].scope_id = 'A' }; allowed = $false },
    @{ change = { param($x) $x.observed[1].observed_files = 7 }; allowed = $false },
    @{ change = { param($x) $x.observed[1].observed_logical_bytes = 151551 }; allowed = $false },
    @{ change = { param($x) $x.observed[1].scope_complete = $false }; allowed = $false },
    @{ change = { param($x) $x.observed[1].independent_scope_manifest_verified = $false }; allowed = $false },
    @{ change = { param($x) $x.observed[1].process_instance = 'fabricated-other' }; allowed = $false },
    @{ change = { param($x) $x.timing_kind = 'sum_separate_processes' }; allowed = $false },
    @{ change = { param($x) $x.terminal_complete = $false }; allowed = $false },
    @{ change = { param($x) $x.process_wall_ms = $null }; allowed = $false }
)
foreach ($case in $cases) {
    $r = New-R39JoinedScopeFixture
    & ($case.change) $r
    $json = $r | ConvertTo-Json -Depth 5
    if ((Test-R39SyntheticJoinedScope ($json | ConvertFrom-Json)) -ne $case.allowed) {
        throw 'Synthetic joined-scope admission did not match expected result'
    }
}
Write-Output "R39_SYNTHETIC_JOINED_SCOPE_CASE_COUNT=$($cases.Count)"
