# Owned hosted fixture provisioning/reader validation ONLY.
# No Fadda build, launch, raw scan, deleted-file recovery, user data or user disk.
# The sole disk operations are exact new invocation-owned VHDX paths and their
# freshly associated non-system file-backed virtual CIM objects.
param([switch]$SelfTest, [switch]$ProvisionOnly, [string]$RunnerEnvironment)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
. (Join-Path $PSScriptRoot 'recovery_owned_fixture_guard.ps1')

function Assert-OwnedDiskObservation($Observed, [string]$ExpectedFileId, [string]$Style, [bool]$ReadOnly) {
    Assert-RecoveryText $Observed 'file_id' $ExpectedFileId
    Assert-RecoveryFlag $Observed 'attached' $true
    Assert-RecoveryInteger $Observed 'disk_count' 1
    Assert-RecoveryInteger $Observed 'bus_code' 15
    Assert-RecoveryInteger $Observed 'size_bytes' 268435456
    Assert-RecoveryText $Observed 'style' $Style
    Assert-RecoveryFlag $Observed 'boot' $false
    Assert-RecoveryFlag $Observed 'system' $false
    Assert-RecoveryFlag $Observed 'offline' $false
    Assert-RecoveryFlag $Observed 'read_only' $ReadOnly
}
function Assert-OwnedVolumeReceipt($Expected, $Observed, [string]$SystemDrive) {
    if ($null -eq $Expected -or $null -eq $Observed -or $SystemDrive -cnotmatch '^[A-Z]:$') {
        throw 'Missing volume identity'
    }
    foreach ($v in @($Expected, $Observed)) {
        if ($v.letter -cnotmatch '^[D-Z]$' -or ($v.letter + ':') -eq $SystemDrive -or
            $v.filesystem -cne 'NTFS' -or -not $v.image_file_id -or -not $v.disk_id -or
            -not $v.partition_id -or -not $v.volume_id -or -not $v.label) {
            throw 'Unqualified owned volume identity'
        }
    }
    foreach ($key in @('letter','image_file_id','disk_id','partition_id','volume_id','label','filesystem')) {
        if ($Expected[$key] -cne $Observed[$key]) { throw "Owned volume identity changed: $key" }
    }
}
function Assert-RunnerAncestorFlags($Flags) {
    Assert-RecoveryFlag $Flags 'same_component' $true
    Assert-RecoveryFlag $Flags 'directory_info' $true
    Assert-RecoveryFlag $Flags 'directory_attribute' $true
    Assert-RecoveryFlag $Flags 'provider_container_true' $true
    Assert-RecoveryFlag $Flags 'reparse_attribute' $false
}
if ($SelfTest) {
    $good = @{ file_id = 'owned'; attached = $true; disk_count = 1; bus_code = 15; size_bytes = 268435456L
        style = 'RAW'; boot = $false; system = $false; offline = $false; read_only = $false }
    Assert-OwnedDiskObservation $good 'owned' 'RAW' $false
    $cases = @(
        @{ field = 'file_id'; value = 'different' }, @{ field = 'attached'; value = $false }
        @{ field = 'disk_count'; value = 2 }, @{ field = 'bus_code'; value = 7 }
        @{ field = 'bus_code'; value = 0 }, @{ field = 'bus_code'; value = '15' }
        @{ field = 'size_bytes'; value = 1024L }, @{ field = 'style'; value = 'GPT' }
        @{ field = 'boot'; value = $true }, @{ field = 'system'; value = $true }
        @{ field = 'offline'; value = $true }, @{ field = 'read_only'; value = $true }
    )
    foreach ($case in $cases) {
        $bad = $good.Clone(); $bad[$case.field] = $case.value
        $denied = $false
        try { Assert-OwnedDiskObservation $bad 'owned' 'RAW' $false } catch { $denied = $true }
        if (-not $denied) { throw "Unqualified disk observation accepted: $($case.field)" }
    }
    $v = @{ letter = 'X'; image_file_id = 'image'; disk_id = 'disk'; partition_id = 'part'; volume_id = 'vol'
        label = 'FaddaRecoverySrc'; filesystem = 'NTFS' }
    Assert-OwnedVolumeReceipt $v $v 'C:'
    foreach ($field in @('letter','image_file_id','disk_id','partition_id','volume_id','label','filesystem')) {
        $bad = $v.Clone(); $bad[$field] = 'other'
        $denied = $false
        try { Assert-OwnedVolumeReceipt $v $bad 'C:' } catch { $denied = $true }
        if (-not $denied) { throw "Unqualified volume observation accepted: $field" }
    }
    # Raw DirectoryInfo.Parent lacks provider-added PSIsContainer. A fresh
    # Get-Item of the very same ordinary component supplies that metadata.
    $ordinary = @{ same_component = $true; directory_info = $true; directory_attribute = $true
        provider_container_true = $true; reparse_attribute = $false }
    Assert-RunnerAncestorFlags $ordinary
    $rawParent = $ordinary.Clone(); $rawParent.provider_container_true = $false
    $denied = $false
    try { Assert-RunnerAncestorFlags $rawParent } catch { $denied = $true }
    if (-not $denied) { throw 'Absent provider container metadata cannot qualify' }
    $ancestorCases = @(
        @{ field = 'same_component'; value = $false }, @{ field = 'directory_info'; value = $false }
        @{ field = 'directory_attribute'; value = $false }, @{ field = 'provider_container_true'; value = $false }
        @{ field = 'provider_container_true'; value = 'true' }, @{ field = 'reparse_attribute'; value = $true }
    )
    foreach ($case in $ancestorCases) {
        $bad = $ordinary.Clone(); $bad[$case.field] = $case.value
        $denied = $false
        try { Assert-RunnerAncestorFlags $bad } catch { $denied = $true }
        if (-not $denied) { throw "Unqualified ancestor flags accepted: $($case.field)" }
    }
    Write-Output "OWNED_PROVISION_GUARD_CASES=$($cases.Count + 9 + $ancestorCases.Count + 2)"
    return
}

if (-not $ProvisionOnly -or -not $IsWindows -or $RunnerEnvironment -cne 'github-hosted' -or
    $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:RUNNER_OS -cne 'Windows' -or
    $env:RUNNER_ARCH -cne 'X64' -or $env:GITHUB_ACTIONS -cne 'true' -or
    $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or
    $env:GITHUB_REF -cne 'refs/heads/dot/fadda-owned-recovery-provision-review-20261225' -or
    $env:GITHUB_WORKFLOW_REF -cne '6oody/fadda/.github/workflows/owned-recovery-provision-review.yml@refs/heads/dot/fadda-owned-recovery-provision-review-20261225' -or
    $env:GITHUB_EVENT_NAME -cne 'push' -or $env:GITHUB_SHA -cnotmatch '^[0-9a-f]{40}$' -or
    $env:GITHUB_WORKFLOW_SHA -cne $env:GITHUB_SHA -or $env:GITHUB_RUN_ID -cnotmatch '^[1-9][0-9]*$' -or
    $env:GITHUB_RUN_ATTEMPT -cnotmatch '^[1-9][0-9]*$' -or $env:SystemDrive -cnotmatch '^[A-Z]:$' -or
    $env:SystemDrive -in @('G:', 'X:')) { throw 'Not the isolated authorized provision-only workflow' }
$head = (& git -C (Split-Path -Parent $PSScriptRoot) rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $head -cne $env:GITHUB_SHA) { throw 'Checkout identity mismatch' }
$parent = (& git -C (Split-Path -Parent $PSScriptRoot) rev-parse 'HEAD^' | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $parent -cne 'e0a335369d853e0fecb61966a419cec8156f8a76') {
    throw 'Not the exact provision-harness representation correction'
}
$baseAdapter = (& git -C (Split-Path -Parent $PSScriptRoot) rev-parse 'HEAD^^' | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $baseAdapter -cne '1d86fd8de7859eb80cfdcc5e0ffc853128c8fd15') {
    throw 'Provision harness not based on verified adapter'
}
if (-not (Test-RecoveryLocalPathSyntax $env:RUNNER_TEMP) -or $env:RUNNER_TEMP -cnotmatch '^[A-Z]:\\[A-Za-z0-9_ .\\-]+$') {
    throw 'Runner temporary path not safe for literal VHDX creation'
}
$ancestor = Get-Item -LiteralPath $env:RUNNER_TEMP -Force
$ancestorDepth = 0
while ($null -ne $ancestor) {
    # DirectoryInfo.Parent is not a provider result. Re-query precisely that
    # same component so its PSIsContainer evidence is not silently absent.
    try { $fresh = Get-Item -LiteralPath $ancestor.FullName -Force }
    catch { throw "Runner ancestor provider requery failed at depth $ancestorDepth" }
    $container = $fresh.PSObject.Properties['PSIsContainer']
    $flags = @{
        same_component = ($fresh.FullName -ceq $ancestor.FullName)
        directory_info = ($fresh -is [IO.DirectoryInfo])
        directory_attribute = (($fresh.Attributes -band [IO.FileAttributes]::Directory) -ne 0)
        provider_container_true = ($null -ne $container -and $container.Value -is [bool] -and $container.Value)
        reparse_attribute = (($fresh.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0)
    }
    try { Assert-RunnerAncestorFlags $flags }
    catch {
        [ordered]@{ depth = $ancestorDepth; flags = $flags } | ConvertTo-Json -Depth 3 -Compress | Write-Output
        throw 'Runner ancestor ordinary nonreparse identity unavailable'
    }
    $ancestor = $fresh.Parent
    $ancestorDepth++
}
if ($ancestorDepth -eq 0) { throw 'No runner ancestor evidence' }
foreach ($letter in @('G','X')) {
    if ((Get-PSDrive -Name $letter -ErrorAction SilentlyContinue) -or (Test-Path -LiteralPath ($letter + ':\'))) {
        throw 'Required runner fixture letter already present'
    }
}
$nonce = [Guid]::NewGuid().ToString('N')
$work = $env:RUNNER_TEMP + '\fadda-recovery-provision-' + $nonce
if (Test-Path -LiteralPath $work) { throw 'Refusing existing fixture directory' }
[void](New-Item -ItemType Directory -Path $work -ErrorAction Stop)

# File/dir handle metadata only; no raw-device handle or data read here.
Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;
using System.ComponentModel;
public static class FaddaOwnedIdentity {
    [StructLayout(LayoutKind.Sequential)]
    struct Info {
        public uint Attributes, CreationLow, CreationHigh, AccessLow, AccessHigh,
            WriteLow, WriteHigh, Serial, SizeHigh, SizeLow, Links, IndexHigh, IndexLow;
    }
    public sealed class Result {
        public string Identity, FinalPath;
        public bool Directory, Reparse;
        public uint Links;
        public ulong Size;
    }
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true, ExactSpelling=true)]
    static extern SafeFileHandle CreateFileW(string path, uint access, uint share, IntPtr sa,
        uint creation, uint flags, IntPtr template);
    [DllImport("kernel32.dll", SetLastError=true)]
    static extern bool GetFileInformationByHandle(SafeFileHandle handle, out Info info);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true, ExactSpelling=true)]
    static extern uint GetFinalPathNameByHandleW(SafeFileHandle handle, StringBuilder path, uint size, uint flags);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true, ExactSpelling=true)]
    static extern bool CreateDirectoryW(string path, IntPtr securityAttributes);
    public static void CreateDirectoryExclusive(string path) {
        if (!CreateDirectoryW(path, IntPtr.Zero)) throw new Win32Exception(Marshal.GetLastWin32Error());
    }
    public static SafeFileHandle Open(string path) {
        // FILE_READ_ATTRIBUTES, share read/write but NOT delete, OPEN_EXISTING,
        // BACKUP_SEMANTICS | OPEN_REPARSE_POINT.
        var h = CreateFileW(path, 0x80, 3, IntPtr.Zero, 3, 0x02200000, IntPtr.Zero);
        if (h.IsInvalid) { int e=Marshal.GetLastWin32Error(); h.Dispose(); throw new Win32Exception(e); }
        return h;
    }
    public static Result Read(SafeFileHandle handle) {
        Info info;
        if (!GetFileInformationByHandle(handle, out info)) throw new Win32Exception(Marshal.GetLastWin32Error());
        if (info.IndexHigh==0 && info.IndexLow==0) throw new InvalidOperationException("No file ID");
        var final = new StringBuilder(4096);
        uint n = GetFinalPathNameByHandleW(handle, final, (uint)final.Capacity, 1);
        if (n==0 || n>=(uint)final.Capacity) throw new InvalidOperationException("No volume-GUID path from handle");
        return new Result {
            Identity=String.Format("{0:x8}:{1:x8}{2:x8}",info.Serial,info.IndexHigh,info.IndexLow),
            FinalPath=final.ToString(), Directory=(info.Attributes & 0x10)!=0,
            Reparse=(info.Attributes & 0x400)!=0, Links=info.Links,
            Size=((ulong)info.SizeHigh<<32)|info.SizeLow
        };
    }
}
'@

function Open-OwnedMetadata([string]$Path, [bool]$Directory) {
    $handle = [FaddaOwnedIdentity]::Open($Path)
    try {
        $info = [FaddaOwnedIdentity]::Read($handle)
        if ($info.Reparse -or $info.Directory -ne $Directory -or (-not $Directory -and $info.Links -ne 1)) {
            throw 'Not an ordinary expected object'
        }
        return @{ handle = $handle; info = $info }
    } catch { $handle.Dispose(); throw }
}
function Assert-PathIdentity([string]$Path, $Held) {
    $observed = Open-OwnedMetadata $Path $false
    try {
        if ($observed.info.Identity -cne $Held.info.Identity -or $observed.info.FinalPath -cne $Held.info.FinalPath) {
            throw 'Owned image file was replaced or rebound'
        }
    } finally { $observed.handle.Dispose() }
}
function Get-OwnedDisk($Owned, [string]$Style, [bool]$ReadOnly) {
    Assert-PathIdentity $Owned.path $Owned.held
    $image = Get-DiskImage -ImagePath $Owned.path
    if ($null -eq $image -or $image.ImagePath -cne $Owned.path) { throw 'Exact image association unavailable' }
    $disks = @($image | Get-Disk)
    if ($disks.Count -ne 1) { throw 'Image does not resolve to exactly one disk' }
    $disk = $disks[0]
    # Use the underlying provider property, not a guessed displayed string.
    $rawBus = $disk.CimInstanceProperties['BusType'].Value
    if ($rawBus -isnot [uint16] -and $rawBus -isnot [int] -and $rawBus -isnot [uint32]) {
        throw 'File-backed virtual bus type not measured'
    }
    $observation = @{ file_id = $Owned.held.info.Identity; attached = $image.Attached
        disk_count = $disks.Count; bus_code = [int]$rawBus; size_bytes = [long]$disk.Size
        style = [string]$disk.PartitionStyle; boot = $disk.IsBoot; system = $disk.IsSystem
        offline = $disk.IsOffline; read_only = $disk.IsReadOnly }
    Assert-OwnedDiskObservation $observation $Owned.held.info.Identity $Style $ReadOnly
    if ($Style -ceq 'GPT' -and [string]::IsNullOrWhiteSpace([string]$disk.UniqueId)) {
        throw 'Initialized disk identity unavailable'
    }
    return $disk
}
function Get-OwnedPartition($Owned, $Disk) {
    $partitions = @(Get-Partition -DiskNumber $Disk.Number)
    foreach ($partition in $partitions) {
        if ($partition.DiskNumber -ne $Disk.Number) { throw 'Partition association mismatch' }
    }
    $lettered = @($partitions | Where-Object { [string]$_.DriveLetter -match '^[A-Z]$' })
    if ($lettered.Count -ne 1 -or [string]$lettered[0].DriveLetter -cne $Owned.letter -or
        [string]::IsNullOrWhiteSpace([string]$lettered[0].Guid) -or
        $lettered[0].IsBoot -isnot [bool] -or $lettered[0].IsBoot -or
        $lettered[0].IsSystem -isnot [bool] -or $lettered[0].IsSystem) {
        throw 'No exact single expected non-system partition'
    }
    return $lettered[0]
}
function Get-OwnedVolume($Owned, [bool]$ReadOnly) {
    $disk = Get-OwnedDisk $Owned 'GPT' $ReadOnly
    $partition = Get-OwnedPartition $Owned $disk
    $volumes = @(Get-Volume -Partition $partition)
    if ($volumes.Count -ne 1) { throw 'No exact single partition-bound volume' }
    $v = $volumes[0]
    $uid = [string]$v.UniqueId
    if ($v.FileSystemLabel -cne $Owned.label -or $v.FileSystem -cne 'NTFS' -or
        [string]$v.DriveLetter -cne $Owned.letter -or ($Owned.letter + ':') -eq $env:SystemDrive -or
        $uid -cnotmatch '^\\\\\?\\Volume\{[0-9a-fA-F-]{36}\}\\$') {
        throw 'Expected bound non-system NTFS volume GUID unavailable'
    }
    return @{ letter = $Owned.letter; label = $Owned.label; filesystem = 'NTFS'
        image_file_id = $Owned.held.info.Identity; disk_id = [string]$disk.UniqueId
        partition_id = [string]$partition.Guid; volume_id = $uid; disk_number = $disk.Number
        read_only = $ReadOnly }
}
function Open-OwnedVolumeRoot($Volume) {
    $root = Open-OwnedMetadata ($Volume.letter + ':\') $true
    if ($root.info.FinalPath -ine $Volume.volume_id) {
        $root.handle.Dispose()
        throw 'Root handle not bound to expected volume GUID'
    }
    return $root
}
function Assert-OwnedPair($ExpectedSource, $ExpectedOutput, $Source, $Output, [bool]$ReadOnly) {
    $liveSource = Get-OwnedVolume $Source $ReadOnly
    $liveOutput = Get-OwnedVolume $Output $false
    Assert-OwnedVolumeReceipt $ExpectedSource $liveSource $env:SystemDrive
    Assert-OwnedVolumeReceipt $ExpectedOutput $liveOutput $env:SystemDrive
    foreach ($id in @('image_file_id','disk_id','partition_id','volume_id','disk_number')) {
        if ($liveSource[$id] -eq $liveOutput[$id]) { throw 'Source and output identity alias' }
    }
    return @{ source = $liveSource; output = $liveOutput }
}
function Open-OwnedChildDirectory($Parent, [string]$Leaf, [bool]$Create) {
    if ($Leaf -cnotin @('FaddaRecoveryFixture','FaddaRecoveryOutput')) { throw 'Not a fixed fixture directory' }
    $path = $Parent.info.FinalPath.TrimEnd('\') + '\' + $Leaf
    if ($Create) { [FaddaOwnedIdentity]::CreateDirectoryExclusive($path) }
    $child = Open-OwnedMetadata $path $true
    if ($child.info.FinalPath -ine $path) { $child.handle.Dispose(); throw 'Child directory identity not under bound volume root' }
    return $child
}
function Write-OwnedSynthetic($Root, [string]$Leaf, [byte[]]$Bytes) {
    if ($Leaf -notmatch '^[^\\/:*?"<>|\x00-\x1F]+$' -or $Leaf -in @('.','..')) {
        throw 'Invalid fixed synthetic leaf'
    }
    # Exact volume-GUID root from a held rooted directory, never a caller letter.
    $path = $Root.info.FinalPath.TrimEnd('\') + '\' + $Leaf
    $file = [IO.FileStream]::new($path,[IO.FileMode]::CreateNew,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
    try {
        $info = [FaddaOwnedIdentity]::Read($file.SafeFileHandle)
        if ($info.FinalPath -ine $path -or $info.Directory -or $info.Reparse -or $info.Links -ne 1) {
            throw 'New synthetic leaf not bound to expected owned root'
        }
        $file.Write($Bytes,0,$Bytes.Length)
        $file.Flush($true)
        $file.Position = 0
        $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($file)).ToLowerInvariant()
        return @{ name = $Leaf; identity = $info.Identity; size = $Bytes.Length; sha256 = $hash }
    } finally { $file.Dispose() }
}
function Read-OwnedSynthetic($Root, $Expected) {
    $path = $Root.info.FinalPath.TrimEnd('\') + '\' + $Expected.name
    $file = [IO.FileStream]::new($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
    try {
        $info = [FaddaOwnedIdentity]::Read($file.SafeFileHandle)
        if ($info.FinalPath -ine $path -or $info.Directory -or $info.Reparse -or $info.Links -ne 1 -or
            $info.Identity -cne $Expected.identity -or $info.Size -ne $Expected.size) {
            throw 'Synthetic leaf identity or size changed'
        }
        $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($file)).ToLowerInvariant()
        if ($hash -cne $Expected.sha256) { throw 'Synthetic leaf hash changed' }
    } finally { $file.Dispose() }
}

$report = [ordered]@{
    commit_sha = $head; run_id = $env:GITHUB_RUN_ID; run_attempt = $env:GITHUB_RUN_ATTEMPT
    nonce = $nonce; system_drive = $env:SystemDrive; runner_environment = $RunnerEnvironment
    scope = 'owned hosted provisioning and ordinary synthetic readback only'
    live_recovery_allowed = $false; fixture_deletion_performed = $false
    phase = 'new-work'; completed = $false; pair_rechecks = 0; detaches = 0
}
$images = [Collections.Generic.List[object]]::new()
$workHandle = $null; $sourceRoot = $null; $outputRoot = $null
$sourceFixture = $null; $outputFixture = $null
$failure = $null
function New-OwnedImage([string]$Role, [string]$Letter, [string]$Label) {
    $path = $work + '\' + $Role + '.vhdx'
    if (Test-Path -LiteralPath $path) { throw 'Refusing existing image' }
    $dp = $path + '.diskpart'
    # Only a CREATE VDISK command for the fixed new invocation path.
    $command = 'create vdisk file="' + $path + '" maximum=256 type=expandable' + [Environment]::NewLine
    $scriptFile = [IO.FileStream]::new($dp,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
    try {
        $bytes = [Text.Encoding]::ASCII.GetBytes($command)
        $scriptFile.Write($bytes,0,$bytes.Length)
    } finally { $scriptFile.Dispose() }
    & diskpart.exe /s $dp | Out-Host
    if ($LASTEXITCODE -ne 0) { throw 'New VHDX creation failed' }
    $held = Open-OwnedMetadata $path $false
    $owned = @{ path = $path; held = $held; letter = $Letter; label = $Label }
    $images.Add($owned)
    if ($held.info.FinalPath -ine ($workHandle.info.FinalPath.TrimEnd('\') + '\' + $Role + '.vhdx')) {
        throw 'New image handle not bound to owned work directory'
    }
    # Retain the no-delete-sharing image identity handle. If attachment or
    # reopening metadata while mounted is unsupported, stop; do not relax it.
    Mount-DiskImage -ImagePath $path -StorageType VHDx -Access ReadWrite | Out-Null
    $raw = Get-OwnedDisk $owned 'RAW' $false
    $report.phase = 'initialize-' + $Role
    [void](Initialize-Disk -InputObject $raw -PartitionStyle GPT -PassThru)
    $gpt = Get-OwnedDisk $owned 'GPT' $false
    if ($gpt.Number -ne $raw.Number) { throw 'Unexpected disk number change during initialization' }
    if ((Get-PSDrive -Name $Letter -ErrorAction SilentlyContinue) -or (Test-Path -LiteralPath ($Letter + ':\'))) {
        throw 'Requested owned fixture letter no longer free'
    }
    $report.phase = 'partition-' + $Role
    $newPartitions = @(New-Partition -InputObject $gpt -UseMaximumSize -DriveLetter $Letter)
    if ($newPartitions.Count -ne 1 -or [string]::IsNullOrWhiteSpace([string]$newPartitions[0].Guid)) {
        throw 'Expected exactly one newly created partition'
    }
    $newPartition = $newPartitions[0]
    $liveDisk = Get-OwnedDisk $owned 'GPT' $false
    $partition = Get-OwnedPartition $owned $liveDisk
    if ($liveDisk.UniqueId -cne $gpt.UniqueId -or $partition.Guid -cne $newPartition.Guid) {
        throw 'New partition identity changed before format'
    }
    $report.phase = 'format-' + $Role
    [void](Format-Volume -Partition $partition -FileSystem NTFS -NewFileSystemLabel $Label -Confirm:$false)
    $owned.volume = Get-OwnedVolume $owned $false
    return $owned
}
try {
    $workHandle = Open-OwnedMetadata $work $true
    $report.phase = 'create-source'
    $source = New-OwnedImage 'source' 'X' 'FaddaRecoverySrc'
    $report.phase = 'create-output'
    $output = New-OwnedImage 'output' 'G' 'FaddaRecoveryOut'
    [void](Assert-OwnedPair $source.volume $output.volume $source $output $false)
    $report.pair_rechecks++
    $report.fresh_pair_verified = $true
    $sourceRoot = Open-OwnedVolumeRoot $source.volume
    $outputRoot = Open-OwnedVolumeRoot $output.volume
    $sourceRootId = $sourceRoot.info.Identity
    $outputRootId = $outputRoot.info.Identity
    $sourceFixture = Open-OwnedChildDirectory $sourceRoot 'FaddaRecoveryFixture' $true
    $outputFixture = Open-OwnedChildDirectory $outputRoot 'FaddaRecoveryOutput' $true
    $sourceFixtureId = $sourceFixture.info.Identity
    $outputFixtureId = $outputFixture.info.Identity
    if (@([IO.Directory]::EnumerateFileSystemEntries($outputFixture.info.FinalPath)).Count -ne 0) {
        throw 'Owned output directory is not empty'
    }
    $report.phase = 'write-owned-synthetic-only'
    $markerBytes = [Text.Encoding]::ASCII.GetBytes($nonce)
    $sourceMarker = Write-OwnedSynthetic $sourceRoot 'fadda-owner.txt' $markerBytes
    $outputMarker = Write-OwnedSynthetic $outputRoot 'fadda-owner.txt' $markerBytes
    $written = @()
    foreach ($item in @(Get-FaddaRecoveryManifest)) {
        [void](Assert-OwnedPair $source.volume $output.volume $source $output $false)
        $report.pair_rechecks++
        $record = Write-OwnedSynthetic $sourceFixture $item.name (Get-FaddaSyntheticRecoveryBytes $item.name)
        if ($record.size -ne $item.size -or $record.sha256 -cne $item.sha256) { throw 'Fixed synthetic hash mismatch' }
        $written += $record
    }
    # This phase deliberately does NOT delete positives or invoke Fadda.
    [void](Assert-OwnedPair $source.volume $output.volume $source $output $false)
    $report.pair_rechecks++
    $sourceFixture.handle.Dispose(); $sourceFixture = $null
    $sourceRoot.handle.Dispose(); $sourceRoot = $null
    $report.phase = 'seal-source-read-only'
    # Dismount only exact held image path, never a disk number or letter.
    Assert-PathIdentity $source.path $source.held
    Dismount-DiskImage -ImagePath $source.path | Out-Null
    $detached = Get-DiskImage -ImagePath $source.path
    if ($detached.Attached -or $detached.ImagePath -cne $source.path) { throw 'Source detach not verified' }
    $report.detaches++
    Mount-DiskImage -ImagePath $source.path -StorageType VHDx -Access ReadOnly | Out-Null
    $sealed = Assert-OwnedPair $source.volume $output.volume $source $output $true
    $report.pair_rechecks++
    $sourceRoot = Open-OwnedVolumeRoot $sealed.source
    $sourceFixture = Open-OwnedChildDirectory $sourceRoot 'FaddaRecoveryFixture' $false
    if ($sourceRoot.info.Identity -cne $sourceRootId -or $outputRoot.info.Identity -cne $outputRootId -or
        $sourceFixture.info.Identity -cne $sourceFixtureId -or $outputFixture.info.Identity -cne $outputFixtureId) {
        throw 'Root identity changed after source seal'
    }
    $report.phase = 'ordinary-readback-from-proven-readonly-source'
    Read-OwnedSynthetic $sourceRoot $sourceMarker
    Read-OwnedSynthetic $outputRoot $outputMarker
    foreach ($record in $written) {
        [void](Assert-OwnedPair $source.volume $output.volume $source $output $true)
        $report.pair_rechecks++
        Read-OwnedSynthetic $sourceFixture $record
    }
    $final = Assert-OwnedPair $source.volume $output.volume $source $output $true
    $report.pair_rechecks++
    $report.source = $final.source
    $report.output = $final.output
    $report.source_image_path = $source.path
    $report.output_image_path = $output.path
    $report.source_root_id = $sourceRootId
    $report.output_root_id = $outputRootId
    $report.source_fixture_id = $sourceFixtureId
    $report.output_fixture_id = $outputFixtureId
    $report.output_fixture_remains_empty = (@([IO.Directory]::EnumerateFileSystemEntries($outputFixture.info.FinalPath)).Count -eq 0)
    if (-not $report.output_fixture_remains_empty) { throw 'Unexpected file in owned output directory' }
    $report.source_read_only_attachment_requested = $true
    $report.source_disk_read_only_observed = $true
    $report.synthetic_files = $written
    $report.source_marker_readback = $true
    $report.output_marker_readback = $true
    $report.phase = 'verified'
} catch {
    $failure = $_.Exception.Message
    $report.failure = $failure
} finally {
    if ($null -ne $sourceFixture) { $sourceFixture.handle.Dispose() }
    if ($null -ne $outputFixture) { $outputFixture.handle.Dispose() }
    if ($null -ne $sourceRoot) { $sourceRoot.handle.Dispose() }
    if ($null -ne $outputRoot) { $outputRoot.handle.Dispose() }
    foreach ($owned in $images) {
        try {
            Assert-PathIdentity $owned.path $owned.held
            $image = Get-DiskImage -ImagePath $owned.path -ErrorAction Stop
            if ($image.ImagePath -cne $owned.path) { throw 'Cleanup image path mismatch' }
            if ($image.Attached) {
                # No detach by number/letter; refuse ambiguous/nonvirtual association.
                $disks = @($image | Get-Disk)
                if ($disks.Count -ne 1 -or $disks[0].IsBoot -isnot [bool] -or $disks[0].IsBoot -or
                    $disks[0].IsSystem -isnot [bool] -or $disks[0].IsSystem -or
                    $disks[0].CimInstanceProperties['BusType'].Value -ne 15 -or $disks[0].Size -ne 268435456L) {
                    throw 'Cleanup association unqualified'
                }
                Dismount-DiskImage -ImagePath $owned.path | Out-Null
                if ((Get-DiskImage -ImagePath $owned.path).Attached) { throw 'Detach not verified' }
                $report.detaches++
            }
        } catch {
            if (-not $failure) { $failure = $_.Exception.Message }
            $report.cleanup_unverified = $true
            $report.cleanup_failure = $_.Exception.Message
            # The disposable VM is discarded. Do not broaden cleanup.
        } finally { $owned.held.handle.Dispose() }
    }
    if ($null -ne $workHandle) { $workHandle.handle.Dispose() }
}
if (-not $failure -and $report.phase -ceq 'verified' -and $report.detaches -eq 3) {
    $report.completed = $true
}
$report | ConvertTo-Json -Depth 7 | Write-Output
if (-not $report.completed) { throw 'Owned provisioning/reader gate not qualified; no recovery attempted' }
Write-Output 'OWNED_RECOVERY_PROVISION_PROOF_PASS'
