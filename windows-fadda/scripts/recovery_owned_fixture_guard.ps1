# Inert recovery acceptance contract. This module consumes synthetic descriptors.
# It does not create/mount/format disks, inspect a real volume, read user data,
# start Fadda, or authorize any live command. A passing descriptor is NOT proof
# of actual image ownership, an executable's suitability, or permission to run.

function Assert-RecoveryFlag($Map, [string]$Field, [bool]$Expected) {
    if ($Map[$Field] -isnot [bool] -or $Map[$Field] -ne $Expected) {
        throw "Missing or incorrect flag: $Field"
    }
}
function Assert-RecoveryText($Map, [string]$Field, [string]$Expected) {
    if ($Map[$Field] -isnot [string] -or $Map[$Field] -cne $Expected) {
        throw "Missing or incorrect text: $Field"
    }
}
function Assert-RecoveryInteger($Map, [string]$Field, [long]$Expected) {
    $value = $Map[$Field]
    if (($value -isnot [int] -and $value -isnot [long]) -or $value -ne $Expected) {
        throw "Missing or incorrect integer: $Field"
    }
}
function Assert-RecoveryNonempty($Map, [string]$Field) {
    if ($Map[$Field] -isnot [string] -or [string]::IsNullOrWhiteSpace($Map[$Field])) {
        throw "Missing identity: $Field"
    }
}
function Assert-RecoveryHex($Map, [string]$Field, [int]$Length) {
    if ($Map[$Field] -isnot [string] -or $Map[$Field] -cnotmatch "^[0-9a-f]{$Length}$") {
        throw "Missing or malformed hex: $Field"
    }
}
function Test-RecoveryLocalPathSyntax($Value) {
    # Lexical check only, NOT a canonical handle or reparse-point proof.
    if ($Value -isnot [string] -or $Value -cnotmatch '^[A-Z]:\\') { return $false }
    foreach ($part in $Value.Substring(3).Split([char]92)) {
        if (-not $part -or $part -eq '.' -or $part -eq '..' -or
            $part.Trim() -cne $part -or $part.EndsWith('.') -or
            $part -match '[<>:"/\\|?*\x00-\x1F]') { return $false }
    }
    return $true
}

function Assert-RecoveryContext([System.Collections.IDictionary]$Context) {
    Assert-RecoveryFlag $Context 'windows' $true
    Assert-RecoveryFlag $Context 'github_actions' $true
    Assert-RecoveryText $Context 'runner_environment' 'github-hosted'
    Assert-RecoveryText $Context 'runner_arch' 'X64'
    Assert-RecoveryText $Context 'repository' '6oody/fadda'
    Assert-RecoveryText $Context 'ref' 'refs/heads/dot/fadda-recovery-owned-fixture-guards-20261225'
    Assert-RecoveryText $Context 'workflow_ref' '6oody/fadda/.github/workflows/recovery-owned-fixture-guards.yml@refs/heads/dot/fadda-recovery-owned-fixture-guards-20261225'
    Assert-RecoveryHex $Context 'github_sha' 40
    Assert-RecoveryText $Context 'checkout_sha' $Context['github_sha']
    Assert-RecoveryText $Context 'workflow_sha' $Context['github_sha']
    Assert-RecoveryText $Context 'candidate_sha' $Context['github_sha']
    Assert-RecoveryHex $Context 'candidate_executable_sha256' 64
    Assert-RecoveryHex $Context 'nonce' 32
    foreach ($field in @('run_id', 'run_attempt')) {
        if ($Context[$field] -isnot [string] -or $Context[$field] -cnotmatch '^[1-9][0-9]*$') {
            throw "Missing run identity: $field"
        }
    }
    if (-not (Test-RecoveryLocalPathSyntax $Context['runner_temp'])) {
        throw 'Runner temp must be a fully specified local path'
    }
    $work = $Context['runner_temp'] + '\fadda-recovery-' + $Context['nonce']
    Assert-RecoveryText $Context 'work_path' $work
    Assert-RecoveryFlag $Context 'work_preexisting' $false
    Assert-RecoveryFlag $Context 'work_path_ordinary_nonreparse' $true
    if ($Context['system_drive'] -isnot [string] -or $Context['system_drive'] -cnotmatch '^[A-Z]:$' -or
        $Context['system_drive'] -in @('X:', 'G:')) {
        throw 'Source and output letters must not be the system drive'
    }
}

function Assert-RecoveryRole(
    [System.Collections.IDictionary]$Context,
    [System.Collections.IDictionary]$Role,
    [bool]$Source
) {
    $roleName = if ($Source) { 'source' } else { 'output' }
    $letter = if ($Source) { 'X' } else { 'G' }
    $label = if ($Source) { 'FaddaRecoverySrc' } else { 'FaddaRecoveryOut' }
    $imagePath = $Context['work_path'] + '\' + $roleName + '.vhdx'
    $mountMode = if ($Source) { 'ReadOnly' } else { 'ReadWrite' }
    $imageSize = 268435456L # 256 MiB, fixed fixture geometry
    Assert-RecoveryText $Role 'role' $roleName
    Assert-RecoveryText $Role 'image_path' $imagePath
    Assert-RecoveryText $Role 'created_nonce' $Context['nonce']
    Assert-RecoveryFlag $Role 'image_preexisting' $false
    Assert-RecoveryFlag $Role 'letter_psdrive_preexisting' $false
    Assert-RecoveryFlag $Role 'letter_root_preexisting' $false
    Assert-RecoveryFlag $Role 'image_path_ordinary_nonreparse' $true
    Assert-RecoveryText $Role 'initial_image_path' $imagePath
    Assert-RecoveryText $Role 'initial_image_file_identity' $Role['image_file_identity']
    Assert-RecoveryFlag $Role 'initial_attached' $true
    Assert-RecoveryInteger $Role 'initial_disk_count' 1
    Assert-RecoveryFlag $Role 'initial_disk_is_boot' $false
    Assert-RecoveryFlag $Role 'initial_disk_is_system' $false
    Assert-RecoveryText $Role 'initial_partition_style' 'RAW'
    Assert-RecoveryInteger $Role 'initial_size_bytes' $imageSize
    foreach ($id in @('image_file_identity', 'disk_unique_id', 'volume_unique_id', 'partition_unique_id')) {
        Assert-RecoveryNonempty $Role $id
    }

    if ($Source) {
        Assert-RecoveryFlag $Role 'fixture_predelete_hashes_verified' $true
        Assert-RecoveryFlag $Role 'fixture_positive_entries_deleted' $true
        Assert-RecoveryFlag $Role 'sealed_after_fixture' $true
    } else {
        Assert-RecoveryText $Role 'output_root' 'G:\FaddaRecoveryOutput'
        Assert-RecoveryFlag $Role 'output_root_initially_empty' $true
        Assert-RecoveryFlag $Role 'output_root_bound_nonreparse' $true
        Assert-RecoveryNonempty $Role 'output_root_identity'
    }

    # These checkpoints are declared observations, not acquired by this module.
    # A future trusted adapter must bind the pre-run and post-run snapshots to
    # the exact owned image. Never derive write authority from a drive letter.
    foreach ($checkpoint in @('before', 'after')) {
        $snapshot = $Role[$checkpoint]
        if ($snapshot -isnot [System.Collections.IDictionary]) {
            throw 'Missing identity checkpoint'
        }
        Assert-RecoveryText $snapshot 'image_path' $imagePath
        foreach ($id in @('image_file_identity', 'disk_unique_id', 'volume_unique_id', 'partition_unique_id')) {
            Assert-RecoveryText $snapshot $id $Role[$id]
        }
        Assert-RecoveryFlag $snapshot 'attached' $true
        Assert-RecoveryInteger $snapshot 'disk_count' 1
        Assert-RecoveryFlag $snapshot 'is_boot' $false
        Assert-RecoveryFlag $snapshot 'is_system' $false
        Assert-RecoveryInteger $snapshot 'disk_size_bytes' $imageSize
        Assert-RecoveryInteger $snapshot 'letter_partition_count' 1
        Assert-RecoveryText $snapshot 'drive_letter' $letter
        Assert-RecoveryText $snapshot 'filesystem' 'NTFS'
        Assert-RecoveryText $snapshot 'label' $label
        Assert-RecoveryText $snapshot 'owner_nonce' $Context['nonce']
        Assert-RecoveryFlag $snapshot 'owner_marker_ordinary_nonreparse' $true
        Assert-RecoveryText $snapshot 'attachment_mode' $mountMode
        Assert-RecoveryFlag $snapshot 'disk_read_only' $Source
        if (-not $Source) {
            Assert-RecoveryText $snapshot 'output_root_identity' $Role['output_root_identity']
            Assert-RecoveryFlag $snapshot 'output_root_bound_nonreparse' $true
        }
    }
    if ($Source) {
        Assert-RecoveryFlag $Role 'negative_control_preserved' $true
    }
}

function Test-FaddaRecoveryFixtureDescriptor(
    [System.Collections.IDictionary]$Context,
    [System.Collections.IDictionary]$Source,
    [System.Collections.IDictionary]$Output
) {
    try {
        Assert-RecoveryContext $Context
        Assert-RecoveryRole $Context $Source $true
        Assert-RecoveryRole $Context $Output $false
        foreach ($id in @('image_path', 'image_file_identity', 'disk_unique_id', 'volume_unique_id', 'partition_unique_id')) {
            if ($Source[$id] -ieq $Output[$id]) { throw "Source and output share identity: $id" }
        }
        # No live-authority issuer exists in this harness-only branch.
        return [pscustomobject]@{
            descriptor_checks_passed = $true
            live_execution_allowed = $false
            stage = 'inert-policy-only'
        }
    } catch {
        return [pscustomobject]@{
            descriptor_checks_passed = $false
            live_execution_allowed = $false
            stage = 'inert-policy-denied'
            reason = $_.Exception.Message
        }
    }
}

function Get-FaddaRecoveryManifest {
    # SHA-256 and byte lengths were fixed before any candidate run.
    @(
        [pscustomobject]@{ name = 'fadda-ascii.txt'; size = 24L; sha256 = '6b0b47b3633a81c48df52f9b7ed00f07b82386cac607ef100239357f2d279220'; expected = $true }
        [pscustomobject]@{ name = 'فضّي-اختبار.txt'; size = 7600L; sha256 = 'c00b5fa21ba109ef30f7c06c2244fda8d87cc39c4610396cc1dec0c66a021c14'; expected = $true }
        [pscustomobject]@{ name = 'not-deleted-control.txt'; size = 39L; sha256 = 'ddeb278275163054e0360b9bdb41f9316859b5b75b001b84ba388480eabb6b12'; expected = $false }
    )
}

function Get-FaddaSyntheticRecoveryBytes([string]$Name) {
    # Memory-only payload generator. UTF-8 without BOM, LF only.
    $text = switch -CaseSensitive ($Name) {
        'fadda-ascii.txt' { 'FADDA-RECOVERY-ASCII-V1' + [char]10; break }
        'فضّي-اختبار.txt' { ('فضّي | ملف تجريبي فقط' + [char]10) * 200; break }
        'not-deleted-control.txt' { 'FADDA-RECOVERY-NEGATIVE-NOT-DELETED-V1' + [char]10; break }
        default { throw 'Not a declared synthetic fixture' }
    }
    return ,([Text.Encoding]::UTF8.GetBytes($text))
}

function Measure-FaddaRecoveryOutput(
    $InventoryComplete,
    $NegativeControlPreserved,
    [object[]]$Outputs
) {
    # Observations must come from a complete independently acquired output
    # inventory in a future adapter, not from claimed CLI success messages.
    if ($InventoryComplete -isnot [bool] -or -not $InventoryComplete) {
        return [pscustomobject]@{
            observations_complete = $false; oracle_passed = $false; live_execution_allowed = $false
            exact_matches = $null; missing_or_skipped = $null; wrong_bytes = $null
            negative_saves = $null; unexpected_saves = $null; duplicate_saves = $null
            invalid_observations = $null; disallowed_saves = $null
        }
    }
    $manifest = @(Get-FaddaRecoveryManifest)
    $positiveCount = @($manifest | Where-Object expected).Count
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $positiveSeen = 0; $exact = 0; $wrong = 0; $negative = 0; $unexpected = 0; $duplicates = 0; $invalid = 0
    foreach ($record in $Outputs) {
        try {
            if ($record -isnot [System.Collections.IDictionary]) { throw 'Invalid inventory record' }
            Assert-RecoveryNonempty $record 'name'
            Assert-RecoveryFlag $record 'ordinary_file' $true
            Assert-RecoveryFlag $record 'inside_bound_output_root' $true
            Assert-RecoveryFlag $record 'reparse_point' $false
            Assert-RecoveryHex $record 'sha256' 64
            $size = $record['size']
            if (($size -isnot [long] -and $size -isnot [int]) -or $size -lt 0) { throw 'Invalid observed length' }
        } catch {
            $invalid++
            continue
        }
        $name = $record['name']
        if (-not $seen.Add($name)) { $duplicates++; continue }
        $item = $manifest | Where-Object { $_.name -ceq $name }
        if (-not $item) { $unexpected++; continue }
        if (-not $item.expected) { $negative++; continue }
        $positiveSeen++
        if ($size -ne $item.size -or $record['sha256'] -cne $item.sha256) { $wrong++ }
        else { $exact++ }
    }
    $missing = $positiveCount - $positiveSeen
    $disallowed = $wrong + $negative + $unexpected + $duplicates + $invalid
    $negativePreserved = $NegativeControlPreserved -is [bool] -and $NegativeControlPreserved
    return [pscustomobject]@{
        observations_complete = $true
        exact_matches = $exact
        missing_or_skipped = $missing
        wrong_bytes = $wrong
        negative_saves = $negative
        unexpected_saves = $unexpected
        duplicate_saves = $duplicates
        invalid_observations = $invalid
        disallowed_saves = $disallowed
        negative_control_preserved = $negativePreserved
        oracle_passed = ($exact -eq $positiveCount -and $missing -eq 0 -and $disallowed -eq 0 -and $negativePreserved)
        live_execution_allowed = $false
    }
}
