# Held pure regression classifier for R39's ordinary legacy benchmark receipt.
# Pass JSON produced by a future authorized reader. No process/cache/fixture I/O.
function Get-R39WarmFields([System.Text.Json.JsonElement]$Object, [string[]]$Names) {
    if ($Object.ValueKind -ne [System.Text.Json.JsonValueKind]::Object) { throw 'Expected R39 object' }
    $pending = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $pending.UnionWith($Names)
    $fields = @{}
    foreach ($field in $Object.EnumerateObject()) {
        if (-not $pending.Remove($field.Name)) { throw 'Unknown or duplicate R39 field' }
        $fields[$field.Name] = $field.Value
    }
    if ($pending.Count -ne 0) { throw 'Missing R39 field' }
    return $fields
}
function Read-R39WarmU64OrNull([System.Text.Json.JsonElement]$Value) {
    if ($Value.ValueKind -eq [System.Text.Json.JsonValueKind]::Null) { return $null }
    [uint64]$number = 0
    if ($Value.ValueKind -ne [System.Text.Json.JsonValueKind]::Number -or
        -not $Value.TryGetUInt64([ref]$number)) { throw 'Expected R39 unsigned integer or null' }
    return $number
}
function Read-R39WarmStringOrNull([System.Text.Json.JsonElement]$Value) {
    if ($Value.ValueKind -eq [System.Text.Json.JsonValueKind]::Null) { return $null }
    if ($Value.ValueKind -ne [System.Text.Json.JsonValueKind]::String) { throw 'Expected R39 string or null' }
    return $Value.GetString()
}
function Read-R39LegacyNoDeltaEvidence([string]$Json) {
    $document = [System.Text.Json.JsonDocument]::Parse($Json)
    try {
        $top = Get-R39WarmFields $document.RootElement @(
            'schema_version', 'commit_sha', 'executable_sha256', 'rustc', 'runner_os', 'runner_arch',
            'runner_image', 'runner_image_version', 'cpu', 'logical_processors', 'fixture',
            'fixture_files', 'fixture_payload_bytes', 'os_file_cache', 'cold_definition',
            'warm_definition', 'private_commit_definition', 'usn_journal_available',
            'comparable', 'reason', 'cold_analyze_ms', 'warm_median_analyze_ms', 'samples')
        if ((Read-R39WarmU64OrNull $top.schema_version) -ne 1 -or
            $top.comparable.ValueKind -notin @(
                [System.Text.Json.JsonValueKind]::True, [System.Text.Json.JsonValueKind]::False) -or
            $top.usn_journal_available.ValueKind -notin @(
                [System.Text.Json.JsonValueKind]::True, [System.Text.Json.JsonValueKind]::False) -or
            $top.samples.ValueKind -ne [System.Text.Json.JsonValueKind]::Array) {
            throw 'Unexpected R39 ordinary benchmark schema'
        }
        $timing = $top.comparable.GetBoolean()
        $journal = $top.usn_journal_available.GetBoolean()
        $fixtureFiles = Read-R39WarmU64OrNull $top.fixture_files
        $cacheDescription = Read-R39WarmStringOrNull $top.os_file_cache
        $cacheMatches = $cacheDescription -ceq 'not flushed or controlled; materializing the fixture can warm it before run 1'
        $definitionsMatch = (Read-R39WarmStringOrNull $top.cold_definition) -ceq 'no Fadda index; fresh process' -and
            (Read-R39WarmStringOrNull $top.warm_definition) -ceq 'existing verified Fadda index; fresh process; no deliberate fixture mutations'
        $runs = [System.Collections.Generic.HashSet[uint64]]::new()
        $rows = [System.Collections.Generic.List[object]]::new()
        foreach ($row in $top.samples.EnumerateArray()) {
            $f = Get-R39WarmFields $row @(
                'run', 'requested_mode', 'actual_mode', 'base_index_mode', 'wall_ms', 'analyze_ms',
                'peak_working_set_bytes', 'peak_private_commit_bytes', 'indexed_files', 'indexed_dirs',
                'mft_total_records', 'mft_records_read', 'usn_records_applied', 'index_db_bytes')
            $run = Read-R39WarmU64OrNull $f.run
            if ($null -eq $run -or $run -eq 0 -or -not $runs.Add($run)) { throw 'Invalid R39 run identity' }
            $rows.Add([ordered]@{
                run = $run
                requested_mode = (Read-R39WarmStringOrNull $f.requested_mode)
                actual_mode = (Read-R39WarmStringOrNull $f.actual_mode)
                base_index_mode = (Read-R39WarmStringOrNull $f.base_index_mode)
                indexed_files = (Read-R39WarmU64OrNull $f.indexed_files)
                indexed_dirs = (Read-R39WarmU64OrNull $f.indexed_dirs)
                mft_total_records = (Read-R39WarmU64OrNull $f.mft_total_records)
                mft_records_read = (Read-R39WarmU64OrNull $f.mft_records_read)
                usn_records_applied = (Read-R39WarmU64OrNull $f.usn_records_applied)
                # Neither field is carried in ordinary R39 benchmark rows.
                indexed_logical_bytes = $null
                independent_source_manifest_sha256 = $null
            })
        }
        $modesMatch = $rows.Count -eq 4
        $coldProof = $false
        $fileParity = $null
        $dirParity = $null
        $warmDelta = 'unavailable'
        if ($modesMatch) {
            for ($i = 0; $i -lt 4; $i++) {
                $expected = if ($i -eq 0) { 'MFT_DIRECT' } else { 'USN_INCREMENTAL' }
                if ($rows[$i].run -ne ($i + 1) -or $rows[$i].requested_mode -cne $expected -or
                    $rows[$i].actual_mode -cne $expected -or $rows[$i].base_index_mode -cne 'MFT_DIRECT') {
                    $modesMatch = $false
                }
            }
        }
        if ($modesMatch) {
            $cold = $rows[0]
            $coldProof = $fixtureFiles -eq 8192 -and
                $null -ne $cold.indexed_files -and $cold.indexed_files -ge $fixtureFiles -and
                $null -ne $cold.mft_total_records -and $cold.mft_total_records -gt 0 -and
                $null -ne $cold.mft_records_read -and $cold.mft_records_read -eq $cold.mft_total_records
            if (@($rows | Where-Object { $null -eq $_.indexed_files }).Count -eq 0) {
                $fileParity = @($rows | Where-Object { $_.indexed_files -ne $cold.indexed_files }).Count -eq 0
            }
            if (@($rows | Where-Object { $null -eq $_.indexed_dirs }).Count -eq 0) {
                $dirParity = @($rows | Where-Object { $_.indexed_dirs -ne $cold.indexed_dirs }).Count -eq 0
            }
            $warm = @($rows | Select-Object -Skip 1)
            $nonzero = @($warm | Where-Object { $null -ne $_.usn_records_applied -and $_.usn_records_applied -gt 0 }).Count -gt 0
            $unknown = @($warm | Where-Object { $null -eq $_.usn_records_applied }).Count -gt 0
            $warmDelta = if ($nonzero -and $unknown) { 'observed_nonzero_and_unavailable' }
                elseif ($nonzero) { 'observed_nonzero' }
                elseif ($unknown) { 'unavailable' }
                else { 'observed_zero' }
        }
        $candidate = $timing -and $journal -and $cacheMatches -and $definitionsMatch -and
            $modesMatch -and $coldProof -and $fileParity -eq $true -and $dirParity -eq $true -and
            $warmDelta -ceq 'observed_zero'
        # Legacy receipts can describe an observed zero-record candidate only.
        # They cannot qualify identical before/after scope/byte truth.
        return [ordered]@{
            legacy_timing_comparable_reported = $timing
            storage_cache_cold_proven = $false
            os_cache_state = if ($cacheMatches) { 'uncontrolled' } else { 'unqualified' }
            requested_mode_sequence_matched = $modesMatch
            cold_mode_and_count_floor_met = $coldProof
            indexed_file_count_parity = $fileParity
            indexed_directory_count_parity = $dirParity
            warm_records_applied_status = $warmDelta
            observed_zero_record_candidate = $candidate
            indexed_logical_bytes_status = 'unavailable_in_legacy_receipt'
            independent_manifest_status = 'unavailable_in_legacy_receipt'
            warm_mft_count_basis = 'historical_cold_proof_not_current_read_count'
            unchanged_repeat_eligible = $false
            unchanged_repeat_blocker = 'legacy_receipt_lacks_independent_scope_and_logical_byte_parity'
            samples = $rows.ToArray()
        }
    } finally { $document.Dispose() }
}

# Fabricated JSON fixtures only. No actual receipt or scan observed.
function New-R39WarmFixture {
    return [ordered]@{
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
                peak_working_set_bytes = $null
                peak_private_commit_bytes = $null
                indexed_files = 8193
                indexed_dirs = 513
                mft_total_records = 9000
                mft_records_read = 9000
                usn_records_applied = 0
                index_db_bytes = 1
            }
        })
    }
}
$cases = @(
    @{ name = 'aligned candidate only'; change = {}; candidate = $true; files = $true; dirs = $true; delta = 'observed_zero' },
    @{ name = 'file count drift'; change = { param($r) $r.samples[1].indexed_files = 8192 }; candidate = $false; files = $false; dirs = $true; delta = 'observed_zero' },
    @{ name = 'directory count drift'; change = { param($r) $r.samples[2].indexed_dirs = 512 }; candidate = $false; files = $true; dirs = $false; delta = 'observed_zero' },
    @{ name = 'nonzero records'; change = { param($r) $r.samples[3].usn_records_applied = 1 }; candidate = $false; files = $true; dirs = $true; delta = 'observed_nonzero' },
    @{ name = 'unknown records'; change = { param($r) $r.samples[1].usn_records_applied = $null }; candidate = $false; files = $true; dirs = $true; delta = 'unavailable' },
    @{ name = 'nonzero and unknown'; change = { param($r) $r.samples[1].usn_records_applied = $null; $r.samples[2].usn_records_applied = 1 }; candidate = $false; files = $true; dirs = $true; delta = 'observed_nonzero_and_unavailable' },
    @{ name = 'unknown dirs'; change = { param($r) $r.samples[2].indexed_dirs = $null }; candidate = $false; files = $true; dirs = $null; delta = 'observed_zero' },
    @{ name = 'fallback'; change = { param($r) $r.samples[2].actual_mode = 'WALK_FALLBACK' }; candidate = $false; files = $null; dirs = $null; delta = 'unavailable' },
    @{ name = 'cold proof incomplete'; change = { param($r) $r.samples[0].mft_records_read = 8999 }; candidate = $false; files = $true; dirs = $true; delta = 'observed_zero' },
    @{ name = 'partial sequence'; change = { param($r) $r.samples = @($r.samples | Select-Object -First 3) }; candidate = $false; files = $null; dirs = $null; delta = 'unavailable' },
    @{ name = 'timing flagged ineligible'; change = { param($r) $r.comparable = $false }; candidate = $false; files = $true; dirs = $true; delta = 'observed_zero' },
    @{ name = 'unqualified cache description'; change = { param($r) $r.os_file_cache = 'cold storage' }; candidate = $false; files = $true; dirs = $true; delta = 'observed_zero' }
)
foreach ($case in $cases) {
    $receipt = New-R39WarmFixture
    & ($case.change) $receipt
    $evidence = Read-R39LegacyNoDeltaEvidence ($receipt | ConvertTo-Json -Depth 6)
    if ($evidence.legacy_timing_comparable_reported -ne $receipt.comparable -or
        $evidence.storage_cache_cold_proven -ne $false -or
        $evidence.unchanged_repeat_eligible -ne $false -or
        $evidence.observed_zero_record_candidate -ne $case.candidate -or
        $evidence.indexed_file_count_parity -ne $case.files -or
        $evidence.indexed_directory_count_parity -ne $case.dirs -or
        $evidence.warm_records_applied_status -cne $case.delta -or
        $evidence.indexed_logical_bytes_status -cne 'unavailable_in_legacy_receipt' -or
        $evidence.independent_manifest_status -cne 'unavailable_in_legacy_receipt' -or
        @($evidence.samples | Where-Object {
            $null -ne $_.indexed_logical_bytes -or $null -ne $_.independent_source_manifest_sha256
        }).Count -ne 0) {
        throw "Unexpected no-delta evidence in fabricated case $($case.name)"
    }
}
function Assert-R39Rejected([string]$Json) {
    $rejected = $false
    try { Read-R39LegacyNoDeltaEvidence $Json | Out-Null } catch { $rejected = $true }
    if (-not $rejected) { throw 'Malformed R39 benchmark fixture was accepted' }
}
$receipt = New-R39WarmFixture
$receipt.samples[1].Remove('usn_records_applied')
Assert-R39Rejected ($receipt | ConvertTo-Json -Depth 6)
$receipt = New-R39WarmFixture
$receipt.samples[1].run = 1
Assert-R39Rejected ($receipt | ConvertTo-Json -Depth 6)
$receipt = New-R39WarmFixture
$receipt.samples[1].usn_records_applied = -1
Assert-R39Rejected ($receipt | ConvertTo-Json -Depth 6)
Write-Output 'R39_LEGACY_NO_DELTA_SCHEMA_GATES_PASS'

Write-Output "R39_LEGACY_NO_DELTA_SCHEMA_CASE_COUNT=$($cases.Count + 3)"
