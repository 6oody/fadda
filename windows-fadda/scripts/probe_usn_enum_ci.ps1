# Dedicated disposable fixture only. No device/volume arguments.
param(
    [Parameter(Mandatory)][string]$RunnerEnvironment,
    [ValidateSet('smoke', 'large')][string]$Profile = 'smoke'
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
if (-not $IsWindows -or $env:GITHUB_ACTIONS -ne 'true' -or
    $RunnerEnvironment -ne 'github-hosted' -or -not $env:RUNNER_TEMP) {
    throw 'Requires a disposable GitHub-hosted Windows runner'
}

$sizeMiB = if ($Profile -eq 'large') { 1024 } else { 256 }
$nonce = [guid]::NewGuid().ToString('N')
$label = 'FaddaUsnProbe-' + $nonce.Substring(0, 8)
$work = Join-Path $env:RUNNER_TEMP ('fadda-usn-enum-' + $nonce)
$imagePath = Join-Path $work 'synthetic-ntfs.vhdx'
[void][IO.Directory]::CreateDirectory($work)

$keys = @('FADDA_USN_PROBE_RUNNER', 'FADDA_USN_PROBE_LETTER', 'FADDA_USN_PROBE_GUID', 'FADDA_USN_PROBE_NONCE', 'FADDA_USN_PROBE_PROFILE')
$old = @{}
foreach ($key in $keys) { $old[$key] = [Environment]::GetEnvironmentVariable($key) }

$stage = 'attach_disposable_image'
try {
    if (Test-Path -LiteralPath $imagePath) { throw 'Refusing to reuse an existing image' }
    $dp = Join-Path $work 'attach.txt'
    @(
        ('create vdisk file="{0}" maximum={1} type=expandable' -f $imagePath, $sizeMiB)
        ('select vdisk file="{0}"' -f $imagePath)
        'attach vdisk'
    ) | Set-Content -LiteralPath $dp -Encoding ascii
    & diskpart.exe /s $dp | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Could not attach new disposable VHDX ($LASTEXITCODE)" }

    $stage = 'verify_fresh_raw_disk'
    $image = Get-DiskImage -ImagePath $imagePath
    $disks = @($image | Get-Disk)
    if (-not $image.Attached -or $disks.Count -ne 1 -or $disks[0].IsBoot -or $disks[0].IsSystem -or
        $disks[0].PartitionStyle -ne 'RAW' -or $disks[0].Size -ne ($sizeMiB * 1MB)) {
        throw 'Expected one fresh RAW synthetic disk, not an existing system or data disk'
    }
    $stage = 'format_disposable_ntfs'
    $disk = Initialize-Disk -InputObject $disks[0] -PartitionStyle GPT -PassThru
    $partition = New-Partition -DiskNumber $disk.Number -UseMaximumSize -AssignDriveLetter
    [void](Format-Volume -Partition $partition -FileSystem NTFS -NewFileSystemLabel $label -Confirm:$false)
    $stage = 'verify_mount_identity'
    $volumes = @(Get-DiskImage -ImagePath $imagePath | Get-Disk | Get-Partition |
        Where-Object { $_.DriveLetter -match '^[D-Z]$' } | Get-Volume)
    if ($volumes.Count -ne 1 -or $volumes[0].FileSystem -ne 'NTFS' -or
        $volumes[0].FileSystemLabel -ne $label -or -not $volumes[0].UniqueId -or
        ("{0}:" -f $volumes[0].DriveLetter) -eq $env:SystemDrive) {
        throw 'Fresh fixture failed the image, NTFS, label, GUID or system-drive check'
    }
    $volume = $volumes[0]
    $stage = 'seed_disposable_namespace'
    $fixture = Join-Path ("{0}:\" -f $volume.DriveLetter) "FaddaUsnProbe-$nonce"
    if (Test-Path -LiteralPath $fixture) { throw 'Refusing an existing fixture directory' }
    foreach ($name in @('alpha', 'beta')) {
        $parent = Join-Path $fixture $name
        [void][IO.Directory]::CreateDirectory($parent)
        $seed = Join-Path $parent 'فضّي-💾.seed'
        [IO.File]::Open($seed, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None).Dispose()
    }
    if ($Profile -eq 'large') {
        $corpus = Join-Path $fixture 'corpus'
        for ($group = 0; $group -lt 125; $group++) {
            $parent = Join-Path $corpus ('group-{0:D3}' -f $group)
            [void][IO.Directory]::CreateDirectory($parent)
            # Two separately ID-verified Unicode seeds bring the total to exactly 100,000.
            $count = if ($group -eq 124) { 798 } else { 800 }
            for ($file = 0; $file -lt $count; $file++) {
                $path = Join-Path $parent ('item-{0:D4}.seed' -f $file)
                [IO.File]::Open($path, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None).Dispose()
            }
        }
    }
    # Do not enable a journal or change permissions. The test performs metadata-only queries.
    $env:FADDA_USN_PROBE_RUNNER = $RunnerEnvironment
    $env:FADDA_USN_PROBE_LETTER = [string]$volume.DriveLetter
    $env:FADDA_USN_PROBE_GUID = $volume.UniqueId
    $env:FADDA_USN_PROBE_NONCE = $nonce
    $env:FADDA_USN_PROBE_PROFILE = $Profile

    $stage = 'run_native_probe'
    $filter = 'usn_enum_baseline_tests::hosted_probe::hosted_usn_enum_metadata_only'
    $result = @(& cargo test --locked -p fadda-usn --lib --target x86_64-pc-windows-msvc -- --ignored --exact --nocapture $filter 2>&1)
    $code = $LASTEXITCODE
    $status = @($result | Select-String '^USN_ENUM_PROBE status=(available|unavailable) stage=')
    if ($code -ne 0 -or $status.Count -ne 1) {
        throw 'USN enum probe or fixture guard failed without one terminal capability status'
    }
    $status[0].Line | Write-Output
} catch {
    # Avoid forwarding paths from native exceptions or fixture provisioning.
    throw "Hosted USN fixture failed at stage $stage; no capability result is available"
} finally {
    foreach ($key in $keys) { [Environment]::SetEnvironmentVariable($key, $old[$key]) }
    if (Test-Path -LiteralPath $imagePath) {
        Dismount-DiskImage -ImagePath $imagePath -ErrorAction SilentlyContinue | Out-Null
    }
}
