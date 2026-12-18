# No device/volume inputs. This script is only for the independent hosted fixture workflow.
param([Parameter(Mandatory)][string]$RunnerEnvironment)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
if (-not $IsWindows -or $env:GITHUB_ACTIONS -ne 'true' -or
    $RunnerEnvironment -ne 'github-hosted' -or -not $env:RUNNER_TEMP) {
    throw 'Requires a disposable GitHub-hosted Windows runner'
}

$nonce = [guid]::NewGuid().ToString('N')
$label = 'FaddaMftProbe-' + $nonce.Substring(0, 8)
$work = Join-Path $env:RUNNER_TEMP ('fadda-mft-handle-' + $nonce)
$imagePath = Join-Path $work 'synthetic-ntfs.vhdx'
[void][IO.Directory]::CreateDirectory($work)

$keys = @('FADDA_MFT_PROBE_RUNNER', 'FADDA_MFT_PROBE_LETTER', 'FADDA_MFT_PROBE_GUID', 'FADDA_MFT_PROBE_NONCE')
$old = @{}
foreach ($key in $keys) { $old[$key] = [Environment]::GetEnvironmentVariable($key) }

try {
    if (Test-Path -LiteralPath $imagePath) { throw 'Refusing to reuse an existing image' }
    $dp = Join-Path $work 'attach.txt'
    @(
        ('create vdisk file="{0}" maximum=256 type=expandable' -f $imagePath)
        ('select vdisk file="{0}"' -f $imagePath)
        'attach vdisk'
    ) | Set-Content -LiteralPath $dp -Encoding ascii
    & diskpart.exe /s $dp | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Could not attach new disposable VHDX ($LASTEXITCODE)" }

    $image = Get-DiskImage -ImagePath $imagePath
    $disks = @($image | Get-Disk)
    if (-not $image.Attached -or $disks.Count -ne 1 -or $disks[0].IsBoot -or $disks[0].IsSystem -or
        $disks[0].PartitionStyle -ne 'RAW' -or $disks[0].Size -ne 256MB) {
        throw 'Expected exactly one fresh RAW synthetic disk, not an existing system or data disk'
    }
    $disk = Initialize-Disk -InputObject $disks[0] -PartitionStyle GPT -PassThru
    $partition = New-Partition -DiskNumber $disk.Number -UseMaximumSize -AssignDriveLetter
    [void](Format-Volume -Partition $partition -FileSystem NTFS -NewFileSystemLabel $label -Confirm:$false)
    # Re-resolve through the exact image before creating the marker or passing a mount.
    $volumes = @(Get-DiskImage -ImagePath $imagePath | Get-Disk | Get-Partition |
        Where-Object { $_.DriveLetter -match '^[D-Z]$' } | Get-Volume)
    if ($volumes.Count -ne 1 -or $volumes[0].FileSystem -ne 'NTFS' -or
        $volumes[0].FileSystemLabel -ne $label -or -not $volumes[0].UniqueId -or
        ("{0}:" -f $volumes[0].DriveLetter) -eq $env:SystemDrive) {
        throw 'New fixture failed the image, NTFS, label, GUID or system-drive check'
    }
    $volume = $volumes[0]
    $marker = Join-Path ("{0}:\" -f $volume.DriveLetter) "FaddaMftProbe-$nonce.marker"
    [IO.File]::Open($marker, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None).Dispose()
    $env:FADDA_MFT_PROBE_RUNNER = $RunnerEnvironment
    $env:FADDA_MFT_PROBE_LETTER = [string]$volume.DriveLetter
    $env:FADDA_MFT_PROBE_GUID = $volume.UniqueId
    $env:FADDA_MFT_PROBE_NONCE = $nonce

    $filter = 'mft_census::handle_probe::hosted_mft_metadata_handle_only'
    $result = @(& cargo test --locked -p fadda-index --lib --target x86_64-pc-windows-msvc -- --ignored --exact --nocapture $filter 2>&1)
    $code = $LASTEXITCODE
    $result | Write-Output
    if ($code -ne 0) { throw "Probe test or fixture guard failed ($code)" }
    if (-not ($result | Select-String -Quiet 'MFT_HANDLE_PROBE status=(available|unavailable) stage=')) {
        throw 'No terminal metadata probe status; did the intended ignored test run?'
    }
} finally {
    foreach ($key in $keys) { [Environment]::SetEnvironmentVariable($key, $old[$key]) }
    if (Test-Path -LiteralPath $imagePath) {
        Dismount-DiskImage -ImagePath $imagePath -ErrorAction SilentlyContinue | Out-Null
    }
}
