# Inert raw-like observations only. No storage provider, device, executable,
# filesystem payload, or recovery invocation is called.
param(
    [Parameter(Mandatory)]
    [ValidateSet('observation_adapter_identity', 'packaged_executable_identity_gate', 'negative_control_source_inventory')]
    [string]$TestName
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'recovery_owned_fixture_guard.ps1')
. (Join-Path $PSScriptRoot 'recovery_owned_observation_adapter.ps1')
$script:assertions = 0
function Check-Observation([bool]$Condition, [string]$Detail) {
    $script:assertions++
    if (-not $Condition) { throw $Detail }
}
function Clone-Observation($Map) { $Map | ConvertTo-Json -Depth 20 | ConvertFrom-Json -AsHashtable }
function New-MockContext {
    $sha = 'a' * 40
    $nonce = 'b' * 32
    return @{
        windows = $true; github_actions = $true; runner_environment = 'github-hosted'
        runner_arch = 'X64'; repository = '6oody/fadda'
        ref = 'refs/heads/dot/fadda-recovery-owned-fixture-guards-20261225'
        workflow_ref = '6oody/fadda/.github/workflows/recovery-owned-fixture-guards.yml@refs/heads/dot/fadda-recovery-owned-fixture-guards-20261225'
        github_sha = $sha; checkout_sha = $sha; workflow_sha = $sha; candidate_sha = $sha
        approved_candidate_sha = $sha; candidate_executable_sha256 = ('c' * 64)
        nonce = $nonce; run_id = '123'; run_attempt = '1'
        runner_temp = 'D:\RunnerTemp'; work_path = ('D:\RunnerTemp\fadda-recovery-' + $nonce)
        work_preexisting = $false; work_path_ordinary_nonreparse = $true
        system_drive = 'C:'; workspace = 'D:\RunnerWorkspace'; workspace_nonreparse = $true
    }
}
function New-MockImage($Context, [string]$Role, [string]$Access) {
    return @{
        image_path = ($Context.work_path + '\' + $Role + '.vhdx')
        file_identity = ('image-' + $Role); attached = $true; access = $Access
        ordinary_nonreparse = $true; parent_bound_nonreparse = $true
    }
}
function New-MockDisk($Image, [string]$Role, [string]$Style, [int]$Number, [bool]$ReadOnly) {
    return @{
        associated_image_path = $Image.image_path; bus_type_code = 15
        partition_style = $Style; size_bytes = 268435456L; is_boot = $false
        is_system = $false; is_offline = $false; number = $Number
        unique_id = ('disk-' + $Role); is_read_only = $ReadOnly
    }
}
function New-MockSnapshot($Context, [bool]$Source, [int]$Number, [bool]$Before) {
    $role = if ($Source) { 'source' } else { 'output' }
    $letter = if ($Source) { 'X' } else { 'G' }
    $label = if ($Source) { 'FaddaRecoverySrc' } else { 'FaddaRecoveryOut' }
    $mode = if ($Source) { 'ReadOnly' } else { 'ReadWrite' }
    $image = New-MockImage $Context $role $mode
    $disk = New-MockDisk $image $role 'GPT' $Number $Source
    $partition = @{
        disk_number = $Number; drive_letter = $letter; partition_unique_id = ('partition-' + $role)
        is_boot = $false; is_system = $false
    }
    $volume = @{
        associated_partition_id = $partition.partition_unique_id; associated_disk_number = $Number
        drive_letter = $letter; filesystem = 'NTFS'; label = $label; unique_id = ('volume-' + $role)
    }
    $marker = @{
        path = ($letter + ':\fadda-owner.txt'); bound_volume_unique_id = $volume.unique_id
        contents = $Context.nonce; ordinary_file = $true; reparse_point = $false; read_from_bound_file = $true
    }
    $snapshot = @{
        image = $image; disks = @($disk)
        partitions = @(@{ disk_number = $Number; drive_letter = $null }, $partition)
        volumes = @($volume); owner_marker = $marker
    }
    if (-not $Source) {
        $snapshot.output_root = @{
            path = 'G:\FaddaRecoveryOutput'; bound_volume_unique_id = $volume.unique_id
            identity = 'output-root'; bound_nonreparse = $true; inventory_complete = $true
            child_count = $(if ($Before) { 0 } else { 2 })
        }
    }
    return $snapshot
}
function New-MockSourceInventory($Items) {
    $files = @()
    foreach ($item in $Items) {
        $files += @{
            name = $item.name; path = ('X:\FaddaRecoveryFixture\' + $item.name)
            file_identity = ('file-' + $item.name); bound_root_identity = 'source-root'
            ordinary_file = $true; reparse_point = $false; hash_from_bound_open_file = $true
            sha256 = $item.sha256; size = $item.size
        }
    }
    return @{
        root_path = 'X:\FaddaRecoveryFixture'; bound_volume_unique_id = 'volume-source'
        root_identity = 'source-root'; root_bound_nonreparse = $true; inventory_complete = $true
        files = $files
    }
}
function New-MockRawRole($Context, [bool]$Source) {
    $role = if ($Source) { 'source' } else { 'output' }
    $number = if ($Source) { 21 } else { 22 }
    $image = New-MockImage $Context $role 'ReadWrite'
    $disk = New-MockDisk $image $role 'RAW' $number $false
    $raw = @{
        preflight = @{ requested_image_path = $image.image_path; image_exists = $false; psdrive_count = 0; drive_root_exists = $false }
        created_nonce = $Context.nonce
        creation = @{ image = $image; disks = @($disk) }
        before = (New-MockSnapshot $Context $Source $number $true)
        after = (New-MockSnapshot $Context $Source ($number + 10) $false)
    }
    if ($Source) {
        $manifest = @(Get-FaddaRecoveryManifest)
        $negative = @($manifest | Where-Object { -not $_.expected })
        $raw.predelete_inventory = New-MockSourceInventory $manifest
        $raw.after_delete_inventory = New-MockSourceInventory $negative
        $raw.after_candidate_inventory = New-MockSourceInventory $negative
        $raw.seal_observation = @{
            after_fixture_completion = $true; image_file_identity = $image.file_identity; attachment_mode = 'ReadOnly'
        }
    }
    return $raw
}
function New-InjectedRecoveryMock {
    $context = New-MockContext
    $exePath = $context.workspace + '\windows-fadda\target\release\fadda.exe'
    $receipt = @{
        repository = $context.repository; ref = $context.ref; workflow_ref = $context.workflow_ref
        run_id = $context.run_id; run_attempt = $context.run_attempt
        checkout_sha = $context.github_sha; source_commit = $context.approved_candidate_sha
        target = 'x86_64-pc-windows-msvc'; profile = 'release'; path = $exePath
        file_identity = 'mock-exe-id'; sha256 = $context.candidate_executable_sha256; size = 1000000L
        build_receipt_from_workflow = $true
    }
    $exeObservation = @{
        path = $exePath; file_identity = $receipt.file_identity; sha256 = $receipt.sha256; size = $receipt.size
        ordinary_file = $true; reparse_point = $false; path_components_nonreparse = $true
        hash_from_bound_open_file = $true; full_file_hash_observed = $true
    }
    return @{
        mode = 'injected-mock-only'; context = $context; build_receipt = $receipt
        exe_before = $exeObservation; exe_after = (Clone-Observation $exeObservation)
        source = (New-MockRawRole $context $true); output = (New-MockRawRole $context $false)
    }
}
function Check-Adapter($Mock, [bool]$Expected, [string]$Name) {
    $decision = Test-FaddaRecoveryObservationAdapter $Mock
    Check-Observation ($decision.observation_contract_passed -eq $Expected) ($Name + ': ' + $decision.reason)
    Check-Observation ($decision.executable_identity_contract_passed -eq $Expected) ($Name + ': executable identity decision')
    Check-Observation ($decision.descriptor_checks_passed -eq $Expected) ($Name + ': derived descriptor decision')
    Check-Observation (-not $decision.live_execution_allowed) ($Name + ': mock path must never authorize live execution')
}

switch ($TestName) {
    'observation_adapter_identity' {
        $mock = New-InjectedRecoveryMock
        Check-Adapter $mock $true 'exact raw-like associated observations'
        $bad = Clone-Observation $mock; $bad.mode = 'live'
        Check-Adapter $bad $false 'no live observation mode'
        foreach ($bus in @(0, 7, 11, 14, 17, '15', $null)) {
            $bad = Clone-Observation $mock; $bad.source.creation.disks[0].bus_type_code = $bus
            Check-Adapter $bad $false 'physical/unknown startup disk type'
        }
        foreach ($field in @('image_exists','drive_root_exists')) {
            $bad = Clone-Observation $mock; $bad.source.preflight[$field] = $true
            Check-Adapter $bad $false 'preexisting image or root'
        }
        $bad = Clone-Observation $mock; $bad.source.preflight.psdrive_count = 1
        Check-Adapter $bad $false 'preexisting PSDrive'
        $bad = Clone-Observation $mock; $bad.source.creation.disks[0].partition_style = 'GPT'
        Check-Adapter $bad $false 'not a fresh RAW disk'
        $bad = Clone-Observation $mock; $bad.source.creation.disks[0].associated_image_path = 'D:\else.vhdx'
        Check-Adapter $bad $false 'creation association mismatch'
        $bad = Clone-Observation $mock; $bad.source.creation.image.file_identity = 'switched'
        Check-Adapter $bad $false 'creation file identity does not survive'
        $bad = Clone-Observation $mock; $bad.source.creation.disks += $bad.source.creation.disks[0]
        Check-Adapter $bad $false 'ambiguous image association'
        foreach ($phase in @('before','after')) {
            foreach ($mutation in @(
                @{ field = 'bus_type_code'; value = 7 }, @{ field = 'bus_type_code'; value = $null }
                @{ field = 'is_system'; value = $true }, @{ field = 'is_boot'; value = $true }
                @{ field = 'is_offline'; value = $true }, @{ field = 'is_read_only'; value = $false }
                @{ field = 'associated_image_path'; value = 'D:\else.vhdx' }
            )) {
                $bad = Clone-Observation $mock
                $bad.source[$phase].disks[0][$mutation.field] = $mutation.value
                Check-Adapter $bad $false ($phase + '/' + $mutation.field)
            }
            $bad = Clone-Observation $mock; $bad.source[$phase].image.access = 'ReadWrite'
            Check-Adapter $bad $false 'source attachment not read-only'
            $bad = Clone-Observation $mock; $bad.source[$phase].image.ordinary_nonreparse = $false
            Check-Adapter $bad $false 'unqualified host image path'
            $bad = Clone-Observation $mock; $bad.source[$phase].partitions[1].disk_number = 99
            Check-Adapter $bad $false 'partition belongs to different disk'
            $bad = Clone-Observation $mock; $bad.source[$phase].partitions += $bad.source[$phase].partitions[1]
            Check-Adapter $bad $false 'ambiguous lettered partitions'
            $bad = Clone-Observation $mock; $bad.source[$phase].volumes[0].associated_partition_id = 'wrong'
            Check-Adapter $bad $false 'volume not associated with selected partition'
            $bad = Clone-Observation $mock; $bad.source[$phase].volumes[0].associated_disk_number = 99
            Check-Adapter $bad $false 'volume association wrong disk'
            $bad = Clone-Observation $mock; $bad.source[$phase].owner_marker.bound_volume_unique_id = 'wrong'
            Check-Adapter $bad $false 'owner marker not volume-bound'
            $bad = Clone-Observation $mock; $bad.source[$phase].owner_marker.contents = 'wrong'
            Check-Adapter $bad $false 'owner nonce changed'
            $bad = Clone-Observation $mock; $bad.output[$phase].output_root.bound_nonreparse = $false
            Check-Adapter $bad $false 'output root not bound'
            $bad = Clone-Observation $mock; $bad.output[$phase].output_root.bound_volume_unique_id = 'wrong'
            Check-Adapter $bad $false 'output root wrong volume'
            $bad = Clone-Observation $mock
            $n = $bad.source[$phase].disks[0].number
            $bad.output[$phase].disks[0].number = $n
            foreach ($p in $bad.output[$phase].partitions) { $p.disk_number = $n }
            $bad.output[$phase].volumes[0].associated_disk_number = $n
            Check-Adapter $bad $false 'source and output same observed disk number'
        }
        $bad = Clone-Observation $mock; $bad.output.after.output_root.identity = 'different-root'
        Check-Adapter $bad $false 'output root identity changed'
        $bad = Clone-Observation $mock; $bad.output.before.output_root.child_count = 1
        Check-Adapter $bad $false 'output root was not empty'
        $bad = Clone-Observation $mock; $bad.source.seal_observation.after_fixture_completion = $false
        Check-Adapter $bad $false 'source sealing order unverified'
    }
    'packaged_executable_identity_gate' {
        $mock = New-InjectedRecoveryMock
        Check-Adapter $mock $true 'exact synthetic build and independent file snapshots'
        foreach ($mutation in @(
            @{ field = 'source_commit'; value = ('d' * 40) }, @{ field = 'checkout_sha'; value = ('d' * 40) }
            @{ field = 'run_id'; value = '999' }, @{ field = 'run_attempt'; value = '2' }
            @{ field = 'workflow_ref'; value = 'untrusted' }, @{ field = 'target'; value = 'x86_64-pc-windows-gnu' }
            @{ field = 'profile'; value = 'debug' }, @{ field = 'path'; value = 'D:\some.exe' }
            @{ field = 'sha256'; value = ('d' * 64) }, @{ field = 'size'; value = 0 }
            @{ field = 'build_receipt_from_workflow'; value = $false }
        )) {
            $bad = Clone-Observation $mock; $bad.build_receipt[$mutation.field] = $mutation.value
            Check-Adapter $bad $false ('receipt/' + $mutation.field)
        }
        $bad = Clone-Observation $mock; $bad.context.approved_candidate_sha = ('d' * 40)
        Check-Adapter $bad $false 'wrong authorized candidate commit'
        $bad = Clone-Observation $mock; $bad.context.workspace_nonreparse = $false
        Check-Adapter $bad $false 'workspace unqualified'
        foreach ($phase in @('exe_before','exe_after')) {
            foreach ($mutation in @(
                @{ field = 'path'; value = 'D:\some.exe' }, @{ field = 'file_identity'; value = 'switched' }
                @{ field = 'sha256'; value = ('d' * 64) }, @{ field = 'size'; value = 999 }
                @{ field = 'ordinary_file'; value = $false }, @{ field = 'reparse_point'; value = $true }
                @{ field = 'path_components_nonreparse'; value = $false }, @{ field = 'hash_from_bound_open_file'; value = $false }
                @{ field = 'full_file_hash_observed'; value = $false }, @{ field = 'full_file_hash_observed'; value = 'true' }
            )) {
                $bad = Clone-Observation $mock; $bad[$phase][$mutation.field] = $mutation.value
                Check-Adapter $bad $false ($phase + '/' + $mutation.field)
            }
        }
    }
    'negative_control_source_inventory' {
        $mock = New-InjectedRecoveryMock
        Check-Adapter $mock $true 'two positives absent and negative retained by exact identity'
        $bad = Clone-Observation $mock; $bad.source.predelete_inventory.files = @($bad.source.predelete_inventory.files[1], $bad.source.predelete_inventory.files[2])
        Check-Adapter $bad $false 'pre-delete missing positive'
        $bad = Clone-Observation $mock; $bad.source.predelete_inventory.files[0].sha256 = ('0' * 64)
        Check-Adapter $bad $false 'pre-delete wrong bytes'
        $bad = Clone-Observation $mock; $bad.source.predelete_inventory.files[1].file_identity = $bad.source.predelete_inventory.files[0].file_identity
        Check-Adapter $bad $false 'pre-delete aliased identities'
        $bad = Clone-Observation $mock; $bad.source.predelete_inventory.inventory_complete = $false
        Check-Adapter $bad $false 'incomplete pre-delete inventory'
        foreach ($phase in @('after_delete_inventory','after_candidate_inventory')) {
            $bad = Clone-Observation $mock; $bad.source[$phase].files = @()
            Check-Adapter $bad $false 'negative control absent'
            $bad = Clone-Observation $mock; $bad.source[$phase].files += $bad.source.predelete_inventory.files[0]
            Check-Adapter $bad $false 'positive still present in source fixture'
            $bad = Clone-Observation $mock; $bad.source[$phase].files[0].file_identity = 'replaced'
            Check-Adapter $bad $false 'negative control replaced despite matching bytes'
            $bad = Clone-Observation $mock; $bad.source[$phase].files[0].sha256 = ('0' * 64)
            Check-Adapter $bad $false 'negative control bytes changed'
            $bad = Clone-Observation $mock; $bad.source[$phase].files[0].size = 1
            Check-Adapter $bad $false 'negative control length changed'
            $bad = Clone-Observation $mock; $bad.source[$phase].files[0].hash_from_bound_open_file = $false
            Check-Adapter $bad $false 'negative source hash unbound'
            $bad = Clone-Observation $mock; $bad.source[$phase].root_identity = 'different'
            Check-Adapter $bad $false 'source fixture root changed'
            $bad = Clone-Observation $mock; $bad.source[$phase].inventory_complete = $false
            Check-Adapter $bad $false 'negative source result unknown'
        }
    }
}
if ($script:assertions -le 0) { throw 'No assertions ran' }
Write-Output ("PASS " + $TestName + " assertions=" + $script:assertions)
