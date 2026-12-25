# Inert tests only: no disk acquisition, real environment probe, filesystem
# payload, executable launch, or recovery operation.
param(
    [Parameter(Mandatory)]
    [ValidateSet('owned_context_guard', 'owned_image_identity_guard', 'predeclared_synthetic_hashes', 'recovery_output_oracle')]
    [string]$TestName
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'recovery_owned_fixture_guard.ps1')
$script:assertions = 0
function Check-Recovery([bool]$Condition, [string]$Detail) {
    $script:assertions++
    if (-not $Condition) { throw $Detail }
}
function Copy-RecoveryMap($Map) { $Map | ConvertTo-Json -Depth 10 | ConvertFrom-Json -AsHashtable }
function New-InertContext {
    $sha = 'a' * 40
    $nonce = 'b' * 32
    return @{
        windows = $true; github_actions = $true; runner_environment = 'github-hosted'
        runner_arch = 'X64'; repository = '6oody/fadda'
        ref = 'refs/heads/dot/fadda-recovery-owned-fixture-guards-20261225'
        workflow_ref = '6oody/fadda/.github/workflows/recovery-owned-fixture-guards.yml@refs/heads/dot/fadda-recovery-owned-fixture-guards-20261225'
        github_sha = $sha; checkout_sha = $sha; workflow_sha = $sha; candidate_sha = $sha
        candidate_executable_sha256 = ('c' * 64)
        nonce = $nonce; run_id = '123'; run_attempt = '1'
        runner_temp = 'D:\RunnerTemp'
        work_path = ('D:\RunnerTemp\fadda-recovery-' + $nonce)
        work_preexisting = $false; work_path_ordinary_nonreparse = $true
        system_drive = 'C:'
    }
}
function New-InertRole($Context, [bool]$Source) {
    $roleName = if ($Source) { 'source' } else { 'output' }
    $letter = if ($Source) { 'X' } else { 'G' }
    $label = if ($Source) { 'FaddaRecoverySrc' } else { 'FaddaRecoveryOut' }
    $mode = if ($Source) { 'ReadOnly' } else { 'ReadWrite' }
    $image = $Context.work_path + '\' + $roleName + '.vhdx'
    $role = @{
        role = $roleName; image_path = $image; created_nonce = $Context.nonce
        image_preexisting = $false; letter_psdrive_preexisting = $false; letter_root_preexisting = $false
        image_path_ordinary_nonreparse = $true
        image_file_identity = ("image-file-" + $roleName)
        disk_unique_id = ("disk-" + $roleName)
        volume_unique_id = ("volume-" + $roleName)
        partition_unique_id = ("partition-" + $roleName)
        initial_image_path = $image; initial_image_file_identity = ("image-file-" + $roleName)
        initial_attached = $true; initial_disk_count = 1; initial_disk_is_boot = $false
        initial_disk_is_system = $false; initial_partition_style = 'RAW'; initial_size_bytes = 268435456L
    }
    if ($Source) {
        $role.fixture_predelete_hashes_verified = $true
        $role.fixture_positive_entries_deleted = $true
        $role.sealed_after_fixture = $true
        $role.negative_control_preserved = $true
    } else {
        $role.output_root = 'G:\FaddaRecoveryOutput'
        $role.output_root_initially_empty = $true
        $role.output_root_bound_nonreparse = $true
        $role.output_root_identity = 'output-root-identity'
    }
    foreach ($checkpoint in @('before', 'after')) {
        $snapshot = @{
            image_path = $image; image_file_identity = $role.image_file_identity
            disk_unique_id = $role.disk_unique_id; volume_unique_id = $role.volume_unique_id
            partition_unique_id = $role.partition_unique_id
            attached = $true; disk_count = 1; is_boot = $false; is_system = $false
            disk_size_bytes = 268435456L; letter_partition_count = 1; drive_letter = $letter
            filesystem = 'NTFS'; label = $label; owner_nonce = $Context.nonce
            owner_marker_ordinary_nonreparse = $true; attachment_mode = $mode; disk_read_only = $Source
        }
        if (-not $Source) {
            $snapshot.output_root_identity = $role.output_root_identity
            $snapshot.output_root_bound_nonreparse = $true
        }
        $role[$checkpoint] = $snapshot
    }
    return $role
}
function Check-Descriptor($Context, $Source, $Output, [bool]$Expected, [string]$Name) {
    $decision = Test-FaddaRecoveryFixtureDescriptor $Context $Source $Output
    Check-Recovery ($decision.descriptor_checks_passed -eq $Expected) ("Descriptor decision: " + $Name + ' ' + $decision.reason)
    Check-Recovery (-not $decision.live_execution_allowed) 'Inert descriptor must never authorize execution'
}
function New-ObservedFile($Item) {
    return @{
        name = $Item.name; size = $Item.size; sha256 = $Item.sha256
        ordinary_file = $true; inside_bound_output_root = $true; reparse_point = $false
    }
}

switch ($TestName) {
    'owned_context_guard' {
        $context = New-InertContext
        $source = New-InertRole $context $true
        $output = New-InertRole $context $false
        Check-Descriptor $context $source $output $true 'valid synthetic descriptor'
        $mutations = @(
            @{ field = 'windows'; value = $false }, @{ field = 'github_actions'; value = 'true' }
            @{ field = 'runner_environment'; value = 'self-hosted' }, @{ field = 'runner_arch'; value = 'ARM64' }
            @{ field = 'repository'; value = 'another/repo' }, @{ field = 'ref'; value = 'refs/heads/main' }
            @{ field = 'workflow_ref'; value = 'wrong workflow' }, @{ field = 'github_sha'; value = 'short' }
            @{ field = 'checkout_sha'; value = ('d' * 40) }, @{ field = 'workflow_sha'; value = ('d' * 40) }
            @{ field = 'candidate_sha'; value = ('d' * 40) }, @{ field = 'candidate_executable_sha256'; value = 'missing' }
            @{ field = 'nonce'; value = '..' }, @{ field = 'run_id'; value = '0' }
            @{ field = 'run_attempt'; value = '' }, @{ field = 'runner_temp'; value = '\\server\share' }
            @{ field = 'runner_temp'; value = 'D:\RunnerTemp\..\other' }, @{ field = 'work_path'; value = 'D:\other' }
            @{ field = 'work_preexisting'; value = $true }, @{ field = 'work_path_ordinary_nonreparse'; value = $false }
            @{ field = 'system_drive'; value = 'X:' }, @{ field = 'system_drive'; value = 'G:' }
            @{ field = 'system_drive'; value = $null }
        )
        foreach ($mutation in $mutations) {
            $bad = Copy-RecoveryMap $context
            $bad[$mutation.field] = $mutation.value
            Check-Descriptor $bad $source $output $false $mutation.field
        }
    }
    'owned_image_identity_guard' {
        $context = New-InertContext
        $source = New-InertRole $context $true
        $output = New-InertRole $context $false
        Check-Descriptor $context $source $output $true 'distinct synthetic images'
        $sourceMutations = @(
            @{ field = 'image_path'; value = 'D:\unowned.vhdx' }, @{ field = 'created_nonce'; value = 'other' }
            @{ field = 'image_preexisting'; value = $true }, @{ field = 'letter_psdrive_preexisting'; value = $true }
            @{ field = 'letter_root_preexisting'; value = $true }, @{ field = 'image_path_ordinary_nonreparse'; value = $false }
            @{ field = 'initial_image_path'; value = 'D:\unowned.vhdx' }, @{ field = 'initial_image_file_identity'; value = 'replacement' }
            @{ field = 'initial_attached'; value = $false }, @{ field = 'initial_disk_count'; value = 2 }
            @{ field = 'initial_disk_is_boot'; value = $true }, @{ field = 'initial_disk_is_system'; value = $true }
            @{ field = 'initial_partition_style'; value = 'GPT' }, @{ field = 'initial_size_bytes'; value = 123 }
            @{ field = 'fixture_predelete_hashes_verified'; value = $false }, @{ field = 'fixture_positive_entries_deleted'; value = $false }
            @{ field = 'sealed_after_fixture'; value = $false }, @{ field = 'negative_control_preserved'; value = $false }
            @{ field = 'volume_unique_id'; value = '' }
        )
        foreach ($mutation in $sourceMutations) {
            $bad = Copy-RecoveryMap $source
            $bad[$mutation.field] = $mutation.value
            Check-Descriptor $context $bad $output $false $mutation.field
        }
        $checkpointMutations = @(
            @{ field = 'image_path'; value = 'D:\unowned.vhdx' }, @{ field = 'image_file_identity'; value = 'replaced' }
            @{ field = 'disk_unique_id'; value = 'other' }, @{ field = 'volume_unique_id'; value = 'other' }
            @{ field = 'partition_unique_id'; value = 'other' }, @{ field = 'attached'; value = $false }
            @{ field = 'disk_count'; value = 2 }, @{ field = 'is_boot'; value = $true }
            @{ field = 'is_system'; value = $true }, @{ field = 'disk_size_bytes'; value = 123 }
            @{ field = 'letter_partition_count'; value = 2 }, @{ field = 'drive_letter'; value = 'G' }
            @{ field = 'filesystem'; value = 'FAT32' }, @{ field = 'label'; value = 'wrong' }
            @{ field = 'owner_nonce'; value = 'wrong' }, @{ field = 'owner_marker_ordinary_nonreparse'; value = $false }
            @{ field = 'attachment_mode'; value = 'ReadWrite' }, @{ field = 'disk_read_only'; value = $false }
            @{ field = 'disk_read_only'; value = 'true' }, @{ field = 'disk_read_only'; value = $null }
        )
        foreach ($checkpoint in @('before', 'after')) {
            foreach ($mutation in $checkpointMutations) {
                $bad = Copy-RecoveryMap $source
                $bad[$checkpoint][$mutation.field] = $mutation.value
                Check-Descriptor $context $bad $output $false ($checkpoint + '/' + $mutation.field)
            }
        }
        $outputMutations = @(
            @{ field = 'image_path'; value = $source.image_path }, @{ field = 'image_preexisting'; value = $true }
            @{ field = 'letter_root_preexisting'; value = $true }, @{ field = 'output_root'; value = 'C:\other' }
            @{ field = 'output_root_initially_empty'; value = $false }, @{ field = 'output_root_bound_nonreparse'; value = $false }
        )
        foreach ($mutation in $outputMutations) {
            $bad = Copy-RecoveryMap $output
            $bad[$mutation.field] = $mutation.value
            Check-Descriptor $context $source $bad $false $mutation.field
        }
        foreach ($checkpoint in @('before', 'after')) {
            foreach ($field in @('output_root_identity', 'owner_nonce', 'drive_letter', 'attachment_mode')) {
                $bad = Copy-RecoveryMap $output
                $bad[$checkpoint][$field] = 'wrong'
                Check-Descriptor $context $source $bad $false ($checkpoint + '/' + $field)
            }
            foreach ($field in @('output_root_bound_nonreparse', 'owner_marker_ordinary_nonreparse')) {
                $bad = Copy-RecoveryMap $output
                $bad[$checkpoint][$field] = $false
                Check-Descriptor $context $source $bad $false ($checkpoint + '/' + $field)
            }
            $bad = Copy-RecoveryMap $output
            $bad[$checkpoint].disk_read_only = $true
            Check-Descriptor $context $source $bad $false ($checkpoint + '/disk_read_only')
        }
        foreach ($field in @('image_file_identity','disk_unique_id','volume_unique_id','partition_unique_id')) {
            $bad = Copy-RecoveryMap $output
            $bad[$field] = $source[$field]
            $bad.before[$field] = $source[$field]
            $bad.after[$field] = $source[$field]
            if ($field -eq 'image_file_identity') { $bad.initial_image_file_identity = $source[$field] }
            Check-Descriptor $context $source $bad $false ('shared ' + $field)
        }
    }
    'predeclared_synthetic_hashes' {
        $manifest = @(Get-FaddaRecoveryManifest)
        Check-Recovery ($manifest.Count -eq 3) 'Three fixed synthetic fixtures'
        Check-Recovery (@($manifest | Where-Object expected).Count -eq 2) 'Two intended positives'
        foreach ($item in $manifest) {
            $bytes = Get-FaddaSyntheticRecoveryBytes $item.name
            $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)).ToLowerInvariant()
            Check-Recovery ($bytes.Length -eq $item.size) 'Predeclared byte length must match'
            Check-Recovery ($hash -ceq $item.sha256) 'Predeclared hash must match'
        }
        Check-Recovery (@($manifest | Where-Object { -not $_.expected }).Count -eq 1) 'One negative control remains undeleted'
    }
    'recovery_output_oracle' {
        $manifest = @(Get-FaddaRecoveryManifest)
        $positives = @($manifest | Where-Object expected)
        $a = New-ObservedFile $positives[0]
        $b = New-ObservedFile $positives[1]
        $negative = New-ObservedFile ($manifest | Where-Object { -not $_.expected })
        $ok = Measure-FaddaRecoveryOutput $true $true @($a, $b)
        Check-Recovery ($ok.oracle_passed -and $ok.exact_matches -eq 2 -and $ok.missing_or_skipped -eq 0 -and $ok.disallowed_saves -eq 0) 'Two exact matches required'
        Check-Recovery (-not $ok.live_execution_allowed) 'Oracle is not live authorization'
        $skip = Measure-FaddaRecoveryOutput $true $true @($a)
        Check-Recovery (-not $skip.oracle_passed -and $skip.exact_matches -eq 1 -and $skip.missing_or_skipped -eq 1 -and $skip.wrong_bytes -eq 0) 'Missing positive not a successful save'
        $wrong = Copy-RecoveryMap $b
        $wrong.sha256 = '0' * 64
        $bad = Measure-FaddaRecoveryOutput $true $true @($a, $wrong)
        Check-Recovery (-not $bad.oracle_passed -and $bad.wrong_bytes -eq 1 -and $bad.disallowed_saves -eq 1 -and $bad.missing_or_skipped -eq 0) 'Same length, wrong hash forbidden'
        $wrong = Copy-RecoveryMap $b
        $wrong.size = 11
        $bad = Measure-FaddaRecoveryOutput $true $true @($a, $wrong)
        Check-Recovery (-not $bad.oracle_passed -and $bad.wrong_bytes -eq 1) 'Wrong length forbidden'
        $bad = Measure-FaddaRecoveryOutput $true $true @($a, $b, $negative)
        Check-Recovery (-not $bad.oracle_passed -and $bad.negative_saves -eq 1 -and $bad.disallowed_saves -eq 1) 'Never-deleted negative control must not be saved'
        $unknown = Copy-RecoveryMap $a
        $unknown.name = 'FADDA-ASCII.TXT'
        $bad = Measure-FaddaRecoveryOutput $true $true @($unknown, $b)
        Check-Recovery (-not $bad.oracle_passed -and $bad.unexpected_saves -eq 1 -and $bad.missing_or_skipped -eq 1) 'Exact fixture names required'
        $bad = Measure-FaddaRecoveryOutput $true $true @($a, $b, $a)
        Check-Recovery (-not $bad.oracle_passed -and $bad.duplicate_saves -eq 1 -and $bad.disallowed_saves -eq 1) 'Duplicate save forbidden'
        $invalid = Copy-RecoveryMap $b
        $invalid.reparse_point = $true
        $bad = Measure-FaddaRecoveryOutput $true $true @($a, $invalid)
        Check-Recovery (-not $bad.oracle_passed -and $bad.invalid_observations -eq 1) 'Unqualified output is not proof'
        $invalid = Copy-RecoveryMap $b
        $invalid.inside_bound_output_root = 'true'
        $bad = Measure-FaddaRecoveryOutput $true $true @($a, $invalid)
        Check-Recovery (-not $bad.oracle_passed -and $bad.invalid_observations -eq 1) 'String flag is not an observed boolean'
        $bad = Measure-FaddaRecoveryOutput $false $true @($a, $b)
        Check-Recovery (-not $bad.oracle_passed -and -not $bad.observations_complete -and $null -eq $bad.exact_matches -and $null -eq $bad.wrong_bytes) 'Incomplete inventory cannot assert counts'
        $bad = Measure-FaddaRecoveryOutput $true $false @($a, $b)
        Check-Recovery (-not $bad.oracle_passed -and -not $bad.negative_control_preserved) 'Negative control preservation required'
        $bad = Measure-FaddaRecoveryOutput $true 'true' @($a, $b)
        Check-Recovery (-not $bad.oracle_passed) 'String preservation claim not evidence'
    }
}
if ($script:assertions -le 0) { throw 'No assertions ran' }
Write-Output ("PASS " + $TestName + " assertions=" + $script:assertions)
