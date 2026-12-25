# Ownership observation adapter, INJECTED MOCKS ONLY.
# Dot-source recovery_owned_fixture_guard.ps1 first. No actual Win32 provider,
# disk operation, executable launch, raw recovery route, or authority issuer.
# The injected record contract is intentionally strict. A future trusted live
# adapter must independently acquire these observations, not accept user JSON.

function Get-OnlyRecoveryObservation($Items, [string]$Kind) {
    if ($Items -isnot [array] -or $Items.Count -ne 1 -or
        $Items[0] -isnot [System.Collections.IDictionary]) {
        throw "Expected one uniquely associated $Kind observation"
    }
    return $Items[0]
}
function Get-RecoveryObservedNumber($Map, [string]$Field) {
    $n = $Map[$Field]
    # Normalized exact unsigned provider values; never coerce text or null.
    if (($n -isnot [int] -and $n -isnot [long] -and $n -isnot [uint16] -and
         $n -isnot [uint32] -and $n -isnot [uint64]) -or $n -lt 0 -or $n -gt [long]::MaxValue) {
        throw "Invalid provider integer: $Field"
    }
    return [long]$n
}
function Assert-RecoveryObservedNumber($Map, [string]$Field, [long]$Expected) {
    if ((Get-RecoveryObservedNumber $Map $Field) -ne $Expected) {
        throw "Mismatched provider integer: $Field"
    }
}

function Assert-FaddaMockExecutableIdentity($Context, $Receipt, $Before, $After) {
    # The real packaged candidate has not been supplied. Here a synthetic
    # trusted-build receipt and independent mock file observations are compared.
    if (-not (Test-RecoveryLocalPathSyntax $Context['workspace'])) {
        throw 'Missing exact runner workspace'
    }
    Assert-RecoveryFlag $Context 'workspace_nonreparse' $true
    Assert-RecoveryText $Context 'approved_candidate_sha' $Context['github_sha']
    $exePath = $Context['workspace'] + '\windows-fadda\target\release\fadda.exe'
    foreach ($field in @('repository', 'ref', 'workflow_ref', 'run_id', 'run_attempt')) {
        Assert-RecoveryText $Receipt $field $Context[$field]
    }
    Assert-RecoveryText $Receipt 'checkout_sha' $Context['github_sha']
    Assert-RecoveryText $Receipt 'source_commit' $Context['approved_candidate_sha']
    Assert-RecoveryText $Receipt 'target' 'x86_64-pc-windows-msvc'
    Assert-RecoveryText $Receipt 'profile' 'release'
    Assert-RecoveryText $Receipt 'path' $exePath
    Assert-RecoveryNonempty $Receipt 'file_identity'
    Assert-RecoveryHex $Receipt 'sha256' 64
    Assert-RecoveryText $Receipt 'sha256' $Context['candidate_executable_sha256']
    $expectedSize = Get-RecoveryObservedNumber $Receipt 'size'
    if ($expectedSize -le 0) { throw 'Empty packaged candidate' }
    Assert-RecoveryFlag $Receipt 'build_receipt_from_workflow' $true
    foreach ($observed in @($Before, $After)) {
        Assert-RecoveryText $observed 'path' $exePath
        Assert-RecoveryText $observed 'file_identity' $Receipt['file_identity']
        Assert-RecoveryText $observed 'sha256' $Receipt['sha256']
        Assert-RecoveryObservedNumber $observed 'size' $expectedSize
        Assert-RecoveryFlag $observed 'ordinary_file' $true
        Assert-RecoveryFlag $observed 'reparse_point' $false
        Assert-RecoveryFlag $observed 'path_components_nonreparse' $true
        Assert-RecoveryFlag $observed 'hash_from_bound_open_file' $true
        Assert-RecoveryFlag $observed 'full_file_hash_observed' $true
    }
}

function Get-FaddaMockImageDisk($Observation, [string]$ExpectedPath, [string]$Style) {
    $image = $Observation['image']
    $disk = Get-OnlyRecoveryObservation $Observation['disks'] 'disk'
    Assert-RecoveryText $image 'image_path' $ExpectedPath
    Assert-RecoveryNonempty $image 'file_identity'
    Assert-RecoveryFlag $image 'attached' $true
    Assert-RecoveryFlag $image 'ordinary_nonreparse' $true
    Assert-RecoveryFlag $image 'parent_bound_nonreparse' $true
    # Require the observation to come from the exact image association, not
    # an arbitrary disk number or letter selected elsewhere.
    Assert-RecoveryText $disk 'associated_image_path' $ExpectedPath
    # MSFT_Disk BusType 15 = File Backed Virtual; 14 is reserved, 0 unknown.
    # A bus code alone is not ownership; exact association and all other gates
    # stay mandatory. Unknown or different providers are conservatively denied.
    Assert-RecoveryObservedNumber $disk 'bus_type_code' 15
    Assert-RecoveryText $disk 'partition_style' $Style
    Assert-RecoveryObservedNumber $disk 'size_bytes' 268435456
    Assert-RecoveryFlag $disk 'is_boot' $false
    Assert-RecoveryFlag $disk 'is_system' $false
    Assert-RecoveryFlag $disk 'is_offline' $false
    $number = Get-RecoveryObservedNumber $disk 'number'
    return @{ image = $image; disk = $disk; number = $number }
}

function Convert-FaddaMockSnapshot($Context, $Observation, [bool]$Source) {
    $letter = if ($Source) { 'X' } else { 'G' }
    $roleName = if ($Source) { 'source' } else { 'output' }
    $label = if ($Source) { 'FaddaRecoverySrc' } else { 'FaddaRecoveryOut' }
    $mountMode = if ($Source) { 'ReadOnly' } else { 'ReadWrite' }
    $path = $Context['work_path'] + '\' + $roleName + '.vhdx'
    $association = Get-FaddaMockImageDisk $Observation $path 'GPT'
    $image = $association.image
    $disk = $association.disk
    Assert-RecoveryText $image 'access' $mountMode
    Assert-RecoveryFlag $disk 'is_read_only' $Source
    Assert-RecoveryNonempty $disk 'unique_id'

    # Unlettered GPT reserved partitions may exist; every observed partition
    # must still be on the exact associated disk. Exactly one lettered one.
    $partitions = $Observation['partitions']
    if ($partitions -isnot [array]) { throw 'Missing partition observation collection' }
    $lettered = @()
    foreach ($partition in $partitions) {
        if ($partition -isnot [System.Collections.IDictionary]) { throw 'Invalid partition observation' }
        Assert-RecoveryObservedNumber $partition 'disk_number' $association.number
        $partLetter = $partition['drive_letter']
        if ($null -ne $partLetter -and $partLetter -cne '') {
            Assert-RecoveryText $partition 'drive_letter' $letter
            $lettered += $partition
        }
    }
    $partition = Get-OnlyRecoveryObservation $lettered 'lettered partition'
    Assert-RecoveryNonempty $partition 'partition_unique_id'
    Assert-RecoveryFlag $partition 'is_boot' $false
    Assert-RecoveryFlag $partition 'is_system' $false

    $volume = Get-OnlyRecoveryObservation $Observation['volumes'] 'partition-bound volume'
    Assert-RecoveryText $volume 'associated_partition_id' $partition['partition_unique_id']
    Assert-RecoveryObservedNumber $volume 'associated_disk_number' $association.number
    Assert-RecoveryText $volume 'drive_letter' $letter
    Assert-RecoveryText $volume 'filesystem' 'NTFS'
    Assert-RecoveryText $volume 'label' $label
    Assert-RecoveryNonempty $volume 'unique_id'
    $marker = $Observation['owner_marker']
    Assert-RecoveryText $marker 'path' ($letter + ':\fadda-owner.txt')
    Assert-RecoveryText $marker 'bound_volume_unique_id' $volume['unique_id']
    Assert-RecoveryText $marker 'contents' $Context['nonce']
    Assert-RecoveryFlag $marker 'ordinary_file' $true
    Assert-RecoveryFlag $marker 'reparse_point' $false
    Assert-RecoveryFlag $marker 'read_from_bound_file' $true

    $snapshot = @{
        image_path = $path; image_file_identity = $image['file_identity']
        disk_unique_id = $disk['unique_id']; volume_unique_id = $volume['unique_id']
        partition_unique_id = $partition['partition_unique_id']
        attached = $true; disk_count = 1; is_boot = $false; is_system = $false
        disk_size_bytes = 268435456L; letter_partition_count = 1; drive_letter = $letter
        filesystem = 'NTFS'; label = $label; owner_nonce = $marker['contents']
        owner_marker_ordinary_nonreparse = $true; attachment_mode = $mountMode
        disk_read_only = $Source
    }
    if (-not $Source) {
        $root = $Observation['output_root']
        Assert-RecoveryText $root 'path' 'G:\FaddaRecoveryOutput'
        Assert-RecoveryText $root 'bound_volume_unique_id' $volume['unique_id']
        Assert-RecoveryNonempty $root 'identity'
        Assert-RecoveryFlag $root 'bound_nonreparse' $true
        $snapshot.output_root_identity = $root['identity']
        $snapshot.output_root_bound_nonreparse = $true
    }
    return @{ snapshot = $snapshot; disk_number = $association.number }
}

function Get-FaddaMockSourceInventory($Inventory, $ExpectedItems, [string]$VolumeId, [string]$RootId) {
    Assert-RecoveryText $Inventory 'root_path' 'X:\FaddaRecoveryFixture'
    Assert-RecoveryText $Inventory 'bound_volume_unique_id' $VolumeId
    Assert-RecoveryText $Inventory 'root_identity' $RootId
    Assert-RecoveryFlag $Inventory 'root_bound_nonreparse' $true
    Assert-RecoveryFlag $Inventory 'inventory_complete' $true
    $files = $Inventory['files']
    if ($files -isnot [array] -or $files.Count -ne $ExpectedItems.Count) {
        throw 'Fixture inventory differs from the predeclared source set'
    }
    $ids = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    $matched = @{}
    foreach ($item in $ExpectedItems) {
        $observed = @($files | Where-Object {
            $_ -is [System.Collections.IDictionary] -and $_['name'] -ceq $item.name
        })
        $file = Get-OnlyRecoveryObservation $observed 'fixture file'
        Assert-RecoveryText $file 'path' ('X:\FaddaRecoveryFixture\' + $item.name)
        Assert-RecoveryText $file 'bound_root_identity' $RootId
        Assert-RecoveryFlag $file 'ordinary_file' $true
        Assert-RecoveryFlag $file 'reparse_point' $false
        Assert-RecoveryFlag $file 'hash_from_bound_open_file' $true
        Assert-RecoveryObservedNumber $file 'size' $item.size
        Assert-RecoveryText $file 'sha256' $item.sha256
        Assert-RecoveryNonempty $file 'file_identity'
        if (-not $ids.Add($file['file_identity'])) { throw 'Synthetic fixture identity alias' }
        $matched[$item.name] = $file['file_identity']
    }
    return $matched
}

function Convert-FaddaMockRole($Context, $Raw, [bool]$Source) {
    $roleName = if ($Source) { 'source' } else { 'output' }
    $path = $Context['work_path'] + '\' + $roleName + '.vhdx'
    $preflight = $Raw['preflight']
    Assert-RecoveryText $preflight 'requested_image_path' $path
    Assert-RecoveryFlag $preflight 'image_exists' $false
    Assert-RecoveryObservedNumber $preflight 'psdrive_count' 0
    Assert-RecoveryFlag $preflight 'drive_root_exists' $false
    Assert-RecoveryText $Raw 'created_nonce' $Context['nonce']
    $created = Get-FaddaMockImageDisk $Raw['creation'] $path 'RAW'
    $before = Convert-FaddaMockSnapshot $Context $Raw['before'] $Source
    $after = Convert-FaddaMockSnapshot $Context $Raw['after'] $Source
    $first = $before.snapshot
    $role = @{
        role = $roleName; image_path = $path; created_nonce = $Raw['created_nonce']
        image_preexisting = $false; letter_psdrive_preexisting = $false; letter_root_preexisting = $false
        image_path_ordinary_nonreparse = $true
        initial_image_path = $path; initial_image_file_identity = $created.image['file_identity']
        initial_attached = $true; initial_disk_count = 1; initial_disk_is_boot = $false
        initial_disk_is_system = $false; initial_partition_style = 'RAW'; initial_size_bytes = 268435456L
        image_file_identity = $first.image_file_identity; disk_unique_id = $first.disk_unique_id
        volume_unique_id = $first.volume_unique_id; partition_unique_id = $first.partition_unique_id
        before = $first; after = $after.snapshot
    }
    if ($Source) {
        # Derive source-phase evidence from complete inventories against the
        # immutable manifest; do not accept caller-declared deletion flags.
        $manifest = @(Get-FaddaRecoveryManifest)
        $negative = @($manifest | Where-Object { -not $_.expected })
        $pre = $Raw['predelete_inventory']
        Assert-RecoveryNonempty $pre 'root_identity'
        $rootId = $pre['root_identity']
        $preIds = Get-FaddaMockSourceInventory $pre $manifest $first.volume_unique_id $rootId
        $postIds = Get-FaddaMockSourceInventory $Raw['after_delete_inventory'] $negative $first.volume_unique_id $rootId
        $finalIds = Get-FaddaMockSourceInventory $Raw['after_candidate_inventory'] $negative $first.volume_unique_id $rootId
        foreach ($item in $negative) {
            if ($postIds[$item.name] -cne $preIds[$item.name] -or $finalIds[$item.name] -cne $preIds[$item.name]) {
                throw 'Negative source file identity changed'
            }
        }
        # The seal itself is a separate observed transition. Require it
        # after fixture completion in addition to both read-only snapshots.
        Assert-RecoveryFlag $Raw['seal_observation'] 'after_fixture_completion' $true
        Assert-RecoveryText $Raw['seal_observation'] 'image_file_identity' $first.image_file_identity
        Assert-RecoveryText $Raw['seal_observation'] 'attachment_mode' 'ReadOnly'
        $role.fixture_predelete_hashes_verified = $true
        $role.fixture_positive_entries_deleted = $true
        $role.sealed_after_fixture = $true
        $role.negative_control_preserved = $true
    } else {
        $root = $Raw['before']['output_root']
        Assert-RecoveryFlag $root 'inventory_complete' $true
        Assert-RecoveryObservedNumber $root 'child_count' 0
        $role.output_root = 'G:\FaddaRecoveryOutput'
        $role.output_root_initially_empty = $true
        $role.output_root_bound_nonreparse = $true
        $role.output_root_identity = $first.output_root_identity
    }
    return @{ role = $role; before_disk_number = $before.disk_number; after_disk_number = $after.disk_number }
}

function Test-FaddaRecoveryObservationAdapter([System.Collections.IDictionary]$Mock) {
    try {
        Assert-RecoveryText $Mock 'mode' 'injected-mock-only'
        $context = $Mock['context']
        Assert-RecoveryContext $context
        Assert-FaddaMockExecutableIdentity $context $Mock['build_receipt'] $Mock['exe_before'] $Mock['exe_after']
        $source = Convert-FaddaMockRole $context $Mock['source'] $true
        $output = Convert-FaddaMockRole $context $Mock['output'] $false
        if ($source.before_disk_number -eq $output.before_disk_number -or
            $source.after_disk_number -eq $output.after_disk_number) {
            throw 'Source and output share an observed disk number'
        }
        $decision = Test-FaddaRecoveryFixtureDescriptor $context $source.role $output.role
        if (-not $decision.descriptor_checks_passed) { throw $decision.reason }
        return [pscustomobject]@{
            observation_contract_passed = $true
            executable_identity_contract_passed = $true
            descriptor_checks_passed = $true
            live_execution_allowed = $false
            stage = 'injected-mock-observations'
        }
    } catch {
        return [pscustomobject]@{
            observation_contract_passed = $false
            executable_identity_contract_passed = $false
            descriptor_checks_passed = $false
            live_execution_allowed = $false
            stage = 'injected-mock-denied'
            reason = $_.Exception.Message
        }
    }
}
