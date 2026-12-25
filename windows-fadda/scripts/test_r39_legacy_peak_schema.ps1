# Held future comparator schema gate. No process launch, measurements, or CI invocation.
# Save as separate script only after approval; leave the R39 timing parsers unchanged.
$ErrorActionPreference = 'Stop'

function Get-R39ExactJsonFields([System.Text.Json.JsonElement]$Object, [string[]]$Names) {
    if ($Object.ValueKind -ne [System.Text.Json.JsonValueKind]::Object) {
        throw 'R39 legacy evidence must be a JSON object'
    }
    $pending = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $pending.UnionWith($Names)
    $fields = @{}
    foreach ($field in $Object.EnumerateObject()) {
        if (-not $pending.Remove($field.Name)) { throw 'Unknown or duplicate R39 legacy evidence field' }
        $fields[$field.Name] = $field.Value
    }
    if ($pending.Count -ne 0) { throw 'Missing R39 legacy evidence field' }
    return $fields
}

function Read-R39Unsigned([System.Text.Json.JsonElement]$Value) {
    [uint64]$number = 0
    if ($Value.ValueKind -ne [System.Text.Json.JsonValueKind]::Number -or
        -not $Value.TryGetUInt64([ref]$number)) {
        throw 'R39 legacy numeric evidence requires unsigned integers'
    }
    return $number
}

function Read-R39NullablePeak([System.Text.Json.JsonElement]$Value) {
    if ($Value.ValueKind -eq [System.Text.Json.JsonValueKind]::Null) { return $null }
    return (Read-R39Unsigned $Value)
}

function Get-R39LegacyPeakPair([System.Collections.IDictionary]$Fields) {
    $ws = Read-R39NullablePeak $Fields.peak_working_set_bytes
    $commit = Read-R39NullablePeak $Fields.peak_private_commit_bytes
    if (($null -eq $ws) -xor ($null -eq $commit)) { throw 'Mixed null R39 legacy memory evidence' }
    $availability = if ($null -eq $ws) {
        'unavailable'
    } elseif ($ws -eq 0 -or $commit -eq 0) {
        'reported_zero_unqualified'
    } else {
        'reported_unqualified'
    }
    # The caller has only legacy in-process lifetime peaks at an earlier
    # post-Analyze sample. Even valid nonzero values cannot be promoted to a
    # peer tool comparison: matched worker identity and endpoint are absent.
    return [ordered]@{
        peak_working_set_bytes = $ws
        peak_private_commit_bytes = $commit
        peak_availability = $availability
        measurement_scope = 'process_lifetime_through_post_analyze_sample'
        peak_memory_comparable = $false
        comparison_blocker = 'legacy_receipt_lacks_matched_worker_endpoint_evidence'
    }
}

function Read-R39LegacyAnalyzeMemoryEvidence([string]$Json) {
    $document = [System.Text.Json.JsonDocument]::Parse($Json)
    try {
        $fields = Get-R39ExactJsonFields $document.RootElement @(
            'analyze_elapsed_ms', 'peak_working_set_bytes', 'peak_private_commit_bytes',
            'inventory_return_ns', 'terminal_return_ns')
        $elapsed = Read-R39Unsigned $fields.analyze_elapsed_ms
        $inventory = Read-R39Unsigned $fields.inventory_return_ns
        $terminal = Read-R39Unsigned $fields.terminal_return_ns
        if ($inventory -gt $terminal -or ([decimal]$elapsed * 1000000) -gt [decimal]$terminal) {
            throw 'Out-of-order R39 legacy Analyze offsets'
        }
        return (Get-R39LegacyPeakPair $fields)
    } finally { $document.Dispose() }
}

function Read-R39LegacyTimingMemoryEvidence([string]$Json) {
    $document = [System.Text.Json.JsonDocument]::Parse($Json)
    try {
        $fields = Get-R39ExactJsonFields $document.RootElement @(
            'schema_version', 'commit_sha', 'executable_sha256', 'rustc', 'runner_os',
            'runner_arch', 'runner_image', 'runner_image_version', 'cpu', 'logical_processors',
            'fixture', 'fixture_files', 'fixture_payload_bytes', 'os_file_cache', 'cold_definition',
            'warm_definition', 'private_commit_definition', 'usn_journal_available',
            'comparable', 'reason', 'cold_analyze_ms', 'warm_median_analyze_ms', 'samples')
        if ((Read-R39Unsigned $fields.schema_version) -ne 1 -or
            $fields.comparable.ValueKind -notin @(
                [System.Text.Json.JsonValueKind]::True, [System.Text.Json.JsonValueKind]::False) -or
            $fields.samples.ValueKind -ne [System.Text.Json.JsonValueKind]::Array) {
            throw 'Unexpected R39 legacy timing receipt schema'
        }
        $sampleEvidence = [System.Collections.Generic.List[object]]::new()
        $runs = [System.Collections.Generic.HashSet[uint64]]::new()
        foreach ($row in $fields.samples.EnumerateArray()) {
            $sample = Get-R39ExactJsonFields $row @(
                'run', 'requested_mode', 'actual_mode', 'base_index_mode', 'wall_ms',
                'analyze_ms', 'peak_working_set_bytes', 'peak_private_commit_bytes',
                'indexed_files', 'indexed_dirs', 'mft_total_records', 'mft_records_read',
                'usn_records_applied', 'index_db_bytes')
            $run = Read-R39Unsigned $sample.run
            if ($run -eq 0 -or -not $runs.Add($run)) { throw 'Invalid R39 legacy sample run identity' }
            $evidence = Get-R39LegacyPeakPair $sample
            $evidence['run'] = $run
            $sampleEvidence.Add($evidence)
        }
        # Preserve the reported timing flag as metadata only. This reader does
        # not recalculate timing/file/mode truth or treat that flag as memory eligibility.
        return [ordered]@{
            legacy_schema_version = 1
            timing_comparable_reported = $fields.comparable.GetBoolean()
            peak_memory_comparable = $false
            comparison_blocker = 'legacy_receipt_lacks_matched_worker_endpoint_evidence'
            samples = $sampleEvidence.ToArray()
        }
    } finally { $document.Dispose() }
}

# ---- Held fabricated-receipt regression section ----
# Uses existing parser definitions only; no fixture creation or file access.
. (Join-Path $PSScriptRoot 'assert_recommendations_ci.ps1')

function Assert-R39Throws([string]$Case, [scriptblock]$Check) {
    $rejected = $false
    try { & $Check | Out-Null } catch { $rejected = $true }
    if (-not $rejected) { throw "Legacy memory case '$Case' should have been rejected" }
}
$root = 'X:\Users\fixture'
$cache = 'G:\FaddaFixture'
$stdout = @(
    "[Completeness] scan_mode=WALK_FALLBACK (base_index=WALK_FALLBACK) fs=NTFS root=$root",
    '[Completeness] indexed: dirs=2 files=5 logical=0.00 GB allocated=0.00 GB (index.db=0 B, schema=v1)',
    "[Completeness] persisted_record=$cache\last_scan_completeness.json cold_proof=$cache\last_cold_completeness.json")
$phaseTemplate = '{"analyze_elapsed_ms":1,"peak_working_set_bytes":@WS@,"peak_private_commit_bytes":@PC@,"inventory_return_ns":2,"terminal_return_ns":1000001}'
$phaseCases = @(
    @{ ws = 'null'; pc = 'null'; availability = 'unavailable' },
    @{ ws = '52428800'; pc = '83886080'; availability = 'reported_unqualified' },
    @{ ws = '0'; pc = '0'; availability = 'reported_zero_unqualified' },
    @{ ws = '0'; pc = '83886080'; availability = 'reported_zero_unqualified' },
    @{ ws = '18446744073709551615'; pc = '18446744073709551615'; availability = 'reported_unqualified' })
foreach ($case in $phaseCases) {
    $json = $phaseTemplate.Replace('@WS@', $case.ws).Replace('@PC@', $case.pc)
    $timing = ConvertFrom-FaddaAnalyzePhases $json $stdout $root $cache -ExpectedFiles 5
    if (-not $timing.stdout_verified -or $timing.inventory_return_ns -ne 2 -or
        $timing.terminal_return_ns -ne 1000001 -or
        $timing.Contains('peak_working_set_bytes') -or $timing.Contains('peak_private_commit_bytes')) {
        throw 'Pinned phase parser contract changed'
    }
    $evidence = Read-R39LegacyAnalyzeMemoryEvidence $json
    if ($evidence.peak_memory_comparable -ne $false -or $evidence.peak_availability -cne $case.availability) {
        throw 'Legacy raw phase receipt became memory-comparable'
    }
    if ($case.ws -ceq 'null') {
        if ($null -ne $evidence.peak_working_set_bytes -or $null -ne $evidence.peak_private_commit_bytes) {
            throw 'Null memory evidence was not preserved'
        }
    } elseif ($evidence.peak_working_set_bytes -ne [uint64]$case.ws -or
        $evidence.peak_private_commit_bytes -ne [uint64]$case.pc) {
        throw 'Raw reported memory bytes changed'
    }
}
$valid = $phaseTemplate.Replace('@WS@', '52428800').Replace('@PC@', '83886080')
$invalid = [ordered]@{
    missing = $valid.Replace('"peak_working_set_bytes":52428800,', '')
    extra = $valid.Replace('{', '{"worker_pid":7,')
    duplicate = $valid.Replace('{', '{"peak_working_set_bytes":1,')
    mixed_null = $valid.Replace('"peak_working_set_bytes":52428800', '"peak_working_set_bytes":null')
    quoted = $valid.Replace('52428800', '"52428800"')
    negative = $valid.Replace('52428800', '-1')
    fractional = $valid.Replace('52428800', '0.5')
    overflow = $valid.Replace('52428800', '18446744073709551616')
    null_time = $valid.Replace('"inventory_return_ns":2', '"inventory_return_ns":null')
    reversed = $valid.Replace('"inventory_return_ns":2', '"inventory_return_ns":1000002')
    elapsed_after_terminal = $valid.Replace('"analyze_elapsed_ms":1', '"analyze_elapsed_ms":2')
}
foreach ($case in $invalid.GetEnumerator()) {
    Assert-R39Throws $case.Key { ConvertFrom-FaddaAnalyzePhases $case.Value $stdout $root $cache -ExpectedFiles 5 }
    Assert-R39Throws $case.Key { Read-R39LegacyAnalyzeMemoryEvidence $case.Value }
}

# Full v1 harness shape, with 4 fabricated run rows and timing-comparable true.
# This construction is a JSON fixture only, not a measured receipt.
$fixture = [ordered]@{
    schema_version = 1
    commit_sha = '73a6a25a08572e412353ad2c81314c156cf68b1a'
    executable_sha256 = ('0' * 64)
    rustc = 'synthetic'
    runner_os = 'Windows'
    runner_arch = 'X64'
    runner_image = 'synthetic'
    runner_image_version = 'synthetic'
    cpu = 'synthetic'
    logical_processors = 2
    fixture = 'NTFS VHDX; 512 directories of 16 synthetic files at 1024 bytes each'
    fixture_files = 8192
    fixture_payload_bytes = 8388608
    os_file_cache = 'not flushed or controlled; materializing the fixture can warm it before run 1'
    cold_definition = 'no Fadda index; fresh process'
    warm_definition = 'existing verified Fadda index; fresh process; no deliberate fixture mutations'
    private_commit_definition = 'peak process commit charge, not bytes actually paged out'
    usn_journal_available = $true
    comparable = $true
    reason = $null
    cold_analyze_ms = 150
    warm_median_analyze_ms = 1
    samples = @(1..4 | ForEach-Object {
        $mode = if ($_ -eq 1) { 'MFT_DIRECT' } else { 'USN_INCREMENTAL' }
        [ordered]@{
            run = $_
            requested_mode = $mode
            actual_mode = $mode
            base_index_mode = 'MFT_DIRECT'
            wall_ms = if ($_ -eq 1) { 200 } else { 25 }
            analyze_ms = if ($_ -eq 1) { 150 } else { 1 }
            peak_working_set_bytes = if ($_ -eq 1) { $null } else { 52428800 }
            peak_private_commit_bytes = if ($_ -eq 1) { $null } else { 83886080 }
            indexed_files = 8192
            indexed_dirs = 513
            mft_total_records = 9000
            mft_records_read = 9000
            usn_records_applied = 0
            index_db_bytes = 1
        }
    })
}
$reported = Read-R39LegacyTimingMemoryEvidence ($fixture | ConvertTo-Json -Depth 6)
if (-not $reported.timing_comparable_reported -or $reported.peak_memory_comparable -ne $false -or
    $reported.samples.Count -ne 4 -or $reported.samples[0].peak_availability -cne 'unavailable' -or
    $null -ne $reported.samples[0].peak_working_set_bytes -or
    $null -ne $reported.samples[0].peak_private_commit_bytes -or
    $reported.samples[1].peak_availability -cne 'reported_unqualified' -or
    @($reported.samples | Where-Object { $_.peak_memory_comparable }).Count -ne 0) {
    throw 'Timing flag or nullable memory distinction was not preserved'
}
$fixture.comparable = $false
$reported = Read-R39LegacyTimingMemoryEvidence ($fixture | ConvertTo-Json -Depth 6)
if ($reported.timing_comparable_reported -ne $false -or $reported.peak_memory_comparable -ne $false) {
    throw 'Legacy timing flag was promoted or rewritten'
}
$fixture.comparable = $true
$fixture.samples[0].peak_working_set_bytes = 1
Assert-R39Throws mixed_sample_null { Read-R39LegacyTimingMemoryEvidence ($fixture | ConvertTo-Json -Depth 6) }
$fixture.samples[0].peak_working_set_bytes = $null
$fixture.samples[0].Remove('peak_private_commit_bytes')
Assert-R39Throws missing_sample_peak { Read-R39LegacyTimingMemoryEvidence ($fixture | ConvertTo-Json -Depth 6) }
Write-Output 'R39_LEGACY_PEAK_SCHEMA_GATES_PASS'

Write-Output "R39_LEGACY_PEAK_SCHEMA_CASE_COUNT=$($phaseCases.Count + $invalid.Count + 4)"
