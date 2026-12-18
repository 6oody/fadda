# Dot-sourced by recommendation smoke after explicit disposable-volume verification.
# No caller-supplied device path, no cloud/offline provider, and no cleanup execution.
function Test-FaddaDuplicateMainStreamFixture([string]$exe, [string]$work, [string]$nonce, $report) {
    $report.stage = 'duplicate-main-stream-ownership'
    if (-not $IsWindows -or $env:GITHUB_ACTIONS -cne 'true' -or
        $RunnerEnvironment -cne 'github-hosted' -or $nonce -cnotmatch '\A[0-9a-f]{32}\z') {
        throw 'Duplicate fixture requires the owned hosted NTFS smoke harness'
    }
    Assert-OwnedVolumes -CheckNonce
    $dir = 'X:\FaddaDuplicateQa-' + $nonce
    $sentinel = 'G:\FaddaDuplicateMustNotCreate-' + $nonce
    if ((Test-Path -LiteralPath $dir) -or (Test-Path -LiteralPath $sentinel)) {
        throw 'Duplicate fixture requires fresh locations'
    }

    $streamName = 'fadda_fixture_note'
    $paths = @(@('a.bin', 'b.bin', 'c.bin') | ForEach-Object { Join-Path $dir $_ })
    $notes = @('alpha', 'bravo', $null)

    function Get-DuplicateFixtureTruth {
        Assert-OwnedVolumes -CheckNonce
        $folder = Get-Item -LiteralPath $dir -Force
        if (-not $folder.PSIsContainer -or ($folder.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Duplicate fixture root was not an ordinary directory'
        }
        $names = @(Get-ChildItem -LiteralPath $dir -Name -Force | Sort-Object -CaseSensitive)
        if (($names -join '|') -cne 'a.bin|b.bin|c.bin') {
            throw 'Duplicate fixture paths changed'
        }
        $hashes = [Collections.Generic.List[string]]::new()
        for ($i = 0; $i -lt $paths.Count; $i++) {
            $path = $paths[$i]
            $file = Get-Item -LiteralPath $path -Force
            if ($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
                $file.Length -ne 1048576) {
                throw 'Duplicate fixture file metadata changed'
            }
            $streams = @(Get-Item -LiteralPath $path -Stream '*')
            $default = @($streams | Where-Object { @(':$DATA', '::$DATA') -ccontains $_.Stream })
            $named = @($streams | Where-Object { $_.Stream -ceq $streamName })
            $expectedNamed = if ($null -ne $notes[$i]) { 1 } else { 0 }
            if ($default.Count -ne 1 -or $default[0].Length -ne 1048576 -or
                $named.Count -ne $expectedNamed -or $streams.Count -ne (1 + $expectedNamed)) {
                throw 'Duplicate fixture stream list did not match the known seed'
            }
            if ($expectedNamed -eq 1 -and ($named[0].Length -ne $notes[$i].Length -or
                (Get-Content -LiteralPath $path -Stream $streamName -Raw) -cne $notes[$i])) {
                throw 'Duplicate fixture stream content did not match the known seed'
            }
            $hashes.Add((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash)
        }
        if ($hashes[0] -cne $hashes[1] -or $hashes[0] -ceq $hashes[2]) {
            throw 'Duplicate fixture primary-stream controls did not exercise the intended comparison'
        }
        return ($hashes -join '|')
    }

    $report.stage = 'duplicate-main-stream-seed'
    [void][IO.Directory]::CreateDirectory($dir)
    $payload = [byte[]]::new(1048576)
    $payload[0] = 37
    [IO.File]::WriteAllBytes($paths[0], $payload)
    [IO.File]::WriteAllBytes($paths[1], $payload)
    $payload[524288] = 91
    [IO.File]::WriteAllBytes($paths[2], $payload)
    Set-Content -LiteralPath $paths[0] -Stream $streamName -Value $notes[0] -Encoding ascii -NoNewline
    Set-Content -LiteralPath $paths[1] -Stream $streamName -Value $notes[1] -Encoding ascii -NoNewline
    $report.stage = 'duplicate-main-stream-prevalidate'
    $before = Get-DuplicateFixtureTruth

    $stdout = Join-Path $work 'duplicate-main-stream.stdout'
    $stderr = Join-Path $work 'duplicate-main-stream.stderr'
    $oldData = $env:FADDA_DATA_DIR
    $report.stage = 'duplicate-main-stream-cli'
    try {
        $env:FADDA_DATA_DIR = $sentinel
        $arguments = @('--verify-duplicates') + $paths
        $p = Start-Process -FilePath $exe -ArgumentList $arguments -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
        try {
            if (-not $p.WaitForExit(30000)) {
                try { $p.Kill($true) } catch { }
                throw 'Explicit duplicate CLI fixture timed out'
            }
            $exitCode = $p.ExitCode
        } finally {
            $p.Dispose()
        }
    } finally {
        $env:FADDA_DATA_DIR = $oldData
    }

    $report.stage = 'duplicate-main-stream-postvalidate'
    if ((Get-DuplicateFixtureTruth) -cne $before -or (Test-Path -LiteralPath $sentinel)) {
        throw 'Explicit duplicate CLI changed fixture files or created Fadda storage'
    }

    $report.stage = 'duplicate-main-stream-contract'
    $stdoutSize = (Get-Item -LiteralPath $stdout).Length
    if ($exitCode -ne 0 -or $stdoutSize -lt 1 -or $stdoutSize -gt 8192 -or (Get-Item -LiteralPath $stderr).Length -ne 0) {
        throw 'Explicit duplicate CLI did not return the expected bounded output'
    }
    $lines = @(Get-Content -LiteralPath $stdout)
    $headline = 'Confirmed main file data matches (review only): 1 group(s)'
    $scope = 'Scope: Main file data stream only; alternate NTFS streams and file metadata are not compared.'
    $groups = @($lines | Where-Object { $_.StartsWith('Group ', [StringComparison]::Ordinal) })
    if ($lines -cnotcontains $headline -or $lines -cnotcontains $scope -or $groups.Count -ne 1 -or
        $groups[0] -cne 'Group 1: argument numbers [1, 2], 1048576 main-stream bytes per file') {
        throw 'Default-stream match, nonmatching control, or explicit scope wording differed'
    }
    $report.duplicate_main_stream = [ordered]@{
        mode = 'explicit_main_stream_only'
        primary_match_1_2 = $true
        different_primary_3_excluded = $true
        named_fixture_streams_differ = $true
        scope_label_present = $true
        fixture_unchanged = $true
        cache_created = $false
    }
}
