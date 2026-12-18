# Internal scale helpers. Caller has already verified the GitHub-hosted X:/Y: fixture images.
function New-FaddaNoiseFixture($profile) {
    Assert-OwnedVolumes -CheckNonce
    Assert-PlainFixtureRoot $profile
    $root = Join-Path $profile.Root 'documents\fadda-scale-noise'
    $parent = Get-Item -LiteralPath (Split-Path -Parent $root) -Force
    if (-not $parent.PSIsContainer -or ($parent.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        (Test-Path -LiteralPath $root)) {
        throw 'Expected a new scale subtree under an ordinary fixture directory'
    }

    $payload = [byte[]]::new(1024)
    $payload[0] = 83
    $payload[1023] = 42
    $sha256 = [Security.Cryptography.SHA256]::Create()
    try { $profile.NoiseSampleHash = [Convert]::ToHexString($sha256.ComputeHash($payload)) }
    finally { $sha256.Dispose() }

    for ($group = 0; $group -lt 500; $group++) {
        $folder = Join-Path $root ('g{0:D3}' -f $group)
        [void][IO.Directory]::CreateDirectory($folder)
        for ($file = 0; $file -lt 100; $file++) {
            [IO.File]::WriteAllBytes((Join-Path $folder ('item-{0:D3}.bin' -f $file)), $payload)
        }
    }
    if ($WalkAb) {
        # One extra name references an existing payload in exactly the same owned directory.
        Assert-OwnedVolumes -CheckNonce
        $existing = Join-Path $root 'g000\item-000.bin'
        $second = Join-Path $root 'g000\hardlink-parity.bin'
        if (Test-Path -LiteralPath $second) { throw 'Fixture hardlink path was already occupied' }
        $null = & fsutil.exe hardlink create $second $existing
        if ($LASTEXITCODE -ne 0) { throw 'Could not create the owned hardlink fixture' }
    }
}

function Assert-FaddaNoiseFixture($profile) {
    Assert-OwnedVolumes -CheckNonce
    Assert-PlainFixtureRoot $profile
    $root = Join-Path $profile.Root 'documents\fadda-scale-noise'
    foreach ($component in @((Split-Path -Parent $root), $root)) {
        $item = Get-Item -LiteralPath $component -Force
        if (-not $item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Scale fixture root no longer names an ordinary directory'
        }
    }

    # Enumerate independently of Fadda and hold only one group's seen-set at a time.
    $seenGroups = [Collections.Generic.HashSet[int]]::new()
    [long]$totalFiles = 0
    [long]$totalBytes = 0
    [long]$sampledFiles = 0
    $extraNames = 0
    foreach ($group in [IO.DirectoryInfo]::new($root).EnumerateFileSystemInfos()) {
        $match = [regex]::Match($group.Name, '\Ag([0-9]{3})\z')
        if (-not $match.Success -or $group -isnot [IO.DirectoryInfo] -or
            ($group.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Unexpected item at scale fixture root'
        }
        $groupId = [int]$match.Groups[1].Value
        if ($groupId -ge 500 -or -not $seenGroups.Add($groupId)) {
            throw 'Unexpected or duplicate scale fixture group'
        }
        $seenFiles = [Collections.Generic.HashSet[int]]::new()
        foreach ($file in $group.EnumerateFileSystemInfos()) {
            if ($WalkAb -and $groupId -eq 0 -and $file.Name -ceq 'hardlink-parity.bin') {
                if ($file -isnot [IO.FileInfo] -or $file.Length -ne 1024 -or
                    ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                    throw 'Unexpected type or length for fixture hardlink'
                }
                $extraNames++
                continue
            }
            $match = [regex]::Match($file.Name, '\Aitem-([0-9]{3})\.bin\z')
            if (-not $match.Success -or $file -isnot [IO.FileInfo] -or
                ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $file.Length -ne 1024) {
                throw 'Unexpected scale fixture file name, type or length'
            }
            $fileId = [int]$match.Groups[1].Value
            if ($fileId -ge 100 -or -not $seenFiles.Add($fileId)) {
                throw 'Unexpected or duplicate scale fixture file index'
            }
            $totalFiles++
            $totalBytes += $file.Length
            if ($fileId -in @(0, 99)) {
                $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
                if ($hash -cne $profile.NoiseSampleHash) { throw 'Scale fixture payload sample changed' }
                $sampledFiles++
            }
        }
        if ($seenFiles.Count -ne 100) { throw 'Scale fixture group is incomplete' }
    }
    if ($seenGroups.Count -ne 500 -or $totalFiles -ne 50000 -or
        $totalBytes -ne 51200000 -or $sampledFiles -ne 1000) {
        throw 'Scale fixture did not match independent file, byte and sample totals'
    }

    if ($WalkAb) {
        $existing = Join-Path $root 'g000\item-000.bin'
        $second = Join-Path $root 'g000\hardlink-parity.bin'
        $listed = @(& fsutil.exe hardlink list $existing)
        if ($LASTEXITCODE -ne 0 -or $extraNames -ne 1) {
            throw 'Could not independently verify the owned hardlink fixture'
        }
        $paths = @(foreach ($line in $listed) {
            $name = $line.Trim()
            if ($name.Length -eq 0) { continue }
            if ($name.StartsWith($existing.Substring(0, 2) + '\', [StringComparison]::OrdinalIgnoreCase)) {
                $name = $name.Substring(2)
            }
            $name
        })
        if ($paths.Count -ne 2 -or $paths -notcontains $existing.Substring(2) -or
            $paths -notcontains $second.Substring(2)) {
            throw 'Fixture hardlink did not point to exactly the two owned names'
        }
    }

    [ordered]@{
        source = $profile.Id
        independently_verified_extra_hardlink_names = $extraNames
        files = $totalFiles
        logical_bytes = $totalBytes
        paths_and_lengths_verified = $true
        payload_hashes_verified = $sampledFiles
        all_payloads_hashed = $false
    }
}
