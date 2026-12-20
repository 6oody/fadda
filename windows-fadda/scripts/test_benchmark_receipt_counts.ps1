# Standalone hosted-parser contract test: fabricated receipts only, no fixture or scan.
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'assert_recommendations_ci.ps1')

function Assert-Rejected([string]$Case, [string]$Expected, [scriptblock]$Check) {
    try {
        & $Check
    } catch {
        if ($_.Exception.Message -cne $Expected) {
            throw "Case '${Case}' failed for an unexpected reason: $_"
        }
        return
    }
    throw "Case '${Case}' accepted a missing or invalid receipt count"
}

$iterationError = 'Walk completeness requires a measured zero directory iteration error count'
Assert-FaddaMeasuredWalkIterationZero '{"indexed_files":5,"walk_directory_iteration_errors":0}'
$invalidIterationReceipts = [ordered]@{
    missing = '{"indexed_files":5}'
    'null' = '{"walk_directory_iteration_errors":null}'
    nonzero = '{"walk_directory_iteration_errors":1}'
    fractional = '{"walk_directory_iteration_errors":0.0}'
    quoted = '{"walk_directory_iteration_errors":"0"}'
    duplicate = '{"walk_directory_iteration_errors":0,"walk_directory_iteration_errors":0}'
}
foreach ($test in $invalidIterationReceipts.GetEnumerator()) {
    Assert-Rejected $test.Key $iterationError { Assert-FaddaMeasuredWalkIterationZero $test.Value }
}

$root = 'X:\Users\fixture'
$cache = 'G:\FaddaFixture'
$header = "[Completeness] scan_mode=WALK_FALLBACK (base_index=WALK_FALLBACK) fs=NTFS root=$root"
$indexed = '[Completeness] indexed: dirs=2 files=5 logical=0.00 GB allocated=0.00 GB (index.db=0 B, schema=v1)'
$terminal = "[Completeness] persisted_record=$cache\last_scan_completeness.json cold_proof=$cache\last_cold_completeness.json"
$metrics = '{"analyze_elapsed_ms":1,"peak_working_set_bytes":null,"peak_private_commit_bytes":null,"inventory_return_ns":2,"terminal_return_ns":1000001}'
$accepted = ConvertFrom-FaddaAnalyzePhases $metrics @($header, $indexed, $terminal) $root $cache -ExpectedFiles 5
if (-not $accepted.stdout_verified -or $accepted.inventory_return_ns -ne 2 -or $accepted.terminal_return_ns -ne 1000001) {
    throw 'Valid fixture count did not return verified Analyze phase offsets'
}
$stdoutError = 'Analyze phase stdout did not match the scoped terminal receipt'
$invalidIndexRows = [ordered]@{
    missingRow = @($header, $terminal)
    missingCount = @($header, ($indexed.Replace(' files=5', '')), $terminal)
    zeroCount = @($header, ($indexed.Replace('files=5', 'files=0')), $terminal)
    otherProfileCount = @($header, ($indexed.Replace('files=5', 'files=50005')), $terminal)
    duplicateRow = @($header, $indexed, $indexed, $terminal)
}
foreach ($test in $invalidIndexRows.GetEnumerator()) {
    Assert-Rejected $test.Key $stdoutError {
        ConvertFrom-FaddaAnalyzePhases $metrics $test.Value $root $cache -ExpectedFiles 5
    }
}

$cases = 2 + $invalidIterationReceipts.Count + $invalidIndexRows.Count
Write-Output "BENCHMARK_RECEIPT_COUNTS_PASS: $cases synthetic cases"
