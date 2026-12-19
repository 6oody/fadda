# Verify only the bounded archive emitted by the split synthetic manifest.
function Get-FaddaMigrationArchiveFacts([string]$Path) {
    $file = Get-Item -LiteralPath $Path -Force
    if ($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        $file.Length -lt 1 -or $file.Length -gt 4096) {
        throw 'Expected one plain, bounded synthetic migration archive'
    }
    return @{ sha256 = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash; byte_length = $file.Length }
}

# An exact invocation must produce one attempted named test and one terminal result.
function Assert-FaddaMigrationExactTestReceipt([string]$Test, [string[]]$Lines) {
    $starts = @($Lines | Where-Object { $_ -cmatch '^running [0-9]+ tests?$' })
    $tests = @($Lines | Where-Object { $_ -cmatch '^test .+ \.\.\. ' })
    $results = @($Lines | Where-Object { $_ -cmatch '^test result:' })
    if ($starts.Count -ne 1 -or $starts[0] -cne 'running 1 test' -or
        $tests.Count -ne 1 -or $tests[0] -cne "test $Test ... ok" -or
        $results.Count -ne 1 -or $results[0] -cnotmatch '^test result: ok\. 1 passed; 0 failed; 0 ignored;') {
        throw "Local migration manifest test did not prove that only the exact ignored test ran: $Test"
    }
}

# Only called after the recommendation harness has proved ownership of its disposable G:.
function Test-FaddaLocalMigrationFixture([string]$Work, [string]$Nonce, $Report,
    [ValidateSet('combined', 'producer', 'consumer')][string]$Role = 'combined') {
    if (-not $IsWindows -or $RunnerEnvironment -cne 'github-hosted' -or $env:GITHUB_ACTIONS -cne 'true' -or
        $env:RUNNER_OS -cne 'Windows' -or $env:GITHUB_REF -cne 'refs/heads/dot/fadda-quality-overhaul' -or
        $Nonce -cnotmatch '^[0-9a-f]{32}$' -or
        ($Role -ne 'combined' -and $env:RUNNER_ARCH -cne 'X64')) {
        throw 'Local migration manifest test requires the owned hosted fixture'
    }
    $Report.stage = 'local-migration-ownership'
    Assert-OwnedVolumes -CheckNonce
    $fixtureRoot = 'G:\FaddaLocalMigrationCi-' + $Nonce
    if (Test-Path -LiteralPath $fixtureRoot) { throw 'Local migration fixture already exists' }
    $rootInfo = New-Item -ItemType Directory -Path $fixtureRoot -ErrorAction Stop
    if (-not $rootInfo.PSIsContainer -or ($rootInfo.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Local migration fixture is not a plain directory'
    }
    $marker = Join-Path $fixtureRoot 'fadda-migration-owner.txt'
    $markerHandle = [IO.File]::Open($marker, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
    try {
        $bytes = [Text.Encoding]::ASCII.GetBytes($Nonce)
        $markerHandle.Write($bytes, 0, $bytes.Length)
    } finally {
        $markerHandle.Dispose()
    }

    $test = switch ($Role) {
        'producer' { 'windows_hosted_local_migration_archive_producer' }
        'consumer' { 'windows_hosted_local_migration_archive_consumer' }
        default { 'selected_local_archive_restores_exact_manifest_without_changing_source' }
    }
    $fixtureArchive = Join-Path $fixtureRoot 'transfer.faddabak'
    $carrierRoot = Join-Path $env:RUNNER_TEMP 'fadda-local-migration-carrier'
    $carrierArchive = Join-Path $carrierRoot 'transfer.faddabak'
    if ($Role -eq 'producer' -and (Test-Path -LiteralPath $carrierRoot)) {
        throw 'Refusing to reuse a migration carrier path'
    }
    if ($Role -eq 'consumer') {
        $Report.stage = 'local-migration-carrier'
        $dir = Get-Item -LiteralPath $carrierRoot -Force
        if (-not $dir.PSIsContainer -or ($dir.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Consumer carrier must be a plain directory'
        }
        $items = @(Get-ChildItem -LiteralPath $carrierRoot -Force)
        if ($items.Count -ne 1 -or $items[0].Name -cne 'transfer.faddabak') {
            throw 'Consumer requires the archive alone as its input'
        }
        $carrier = Get-FaddaMigrationArchiveFacts $carrierArchive
        if ($env:FADDA_MIGRATION_EXPECTED_ARCHIVE_SHA -cnotmatch '^[0-9A-F]{64}$' -or
            $env:FADDA_MIGRATION_EXPECTED_ARCHIVE_BYTES -cnotmatch '^[1-9][0-9]{0,3}$' -or
            $carrier.sha256 -cne $env:FADDA_MIGRATION_EXPECTED_ARCHIVE_SHA -or
            $carrier.byte_length -ne [long]$env:FADDA_MIGRATION_EXPECTED_ARCHIVE_BYTES) {
            throw 'Consumer raw archive disagrees with producer evidence'
        }
        Assert-OwnedVolumes -CheckNonce
        # No replacement and no caller-supplied path.
        [IO.File]::Copy($carrierArchive, $fixtureArchive, $false)
        $staged = Get-FaddaMigrationArchiveFacts $fixtureArchive
        if ($staged.sha256 -cne $carrier.sha256 -or $staged.byte_length -ne $carrier.byte_length) {
            throw 'Synthetic archive changed during fixture staging'
        }
    }
    $conflictTest = 'offline_receiver_refuses_first_file_conflict_then_restores_into_fresh_folder'
    $cases = @(@{ test = $test; log = 'local-migration-manifest' })
    # Reuse the proved root, but not the roundtrip's stdout or receipt.
    if ($Role -eq 'combined') {
        $cases += @{ test = $conflictTest; log = 'local-migration-offline-conflict' }
    }
    foreach ($case in $cases) {
        $stdout = Join-Path $Work "$($case.log).stdout"
        $stderr = Join-Path $Work "$($case.log).stderr"
        $oldNonce = $env:FADDA_CI_LOCAL_MIGRATION_NONCE
        $Report.stage = $case.log
        Assert-OwnedVolumes -CheckNonce
        try {
            $env:FADDA_CI_LOCAL_MIGRATION_NONCE = $Nonce
            $start = @{
                FilePath = (Get-Command cargo -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
                ArgumentList = @(
                    'test', '--locked', '--offline', '--release', '-p', 'fadda-mover',
                    '--test', 'local_migration_manifest', $case.test, '--', '--exact', '--ignored'
                )
                WorkingDirectory = (Split-Path -Parent $PSScriptRoot)
                RedirectStandardOutput = $stdout
                RedirectStandardError = $stderr
                PassThru = $true
            }
            $process = Start-Process @start
            try {
                if (-not $process.WaitForExit(180000)) {
                    try {
                        $process.Kill($true)
                        [void]$process.WaitForExit(10000)
                    } catch { }
                    throw 'Local migration manifest test timed out'
                }
                $exitCode = $process.ExitCode
            } finally {
                $process.Dispose()
            }
        } finally {
            $env:FADDA_CI_LOCAL_MIGRATION_NONCE = $oldNonce
        }
        Assert-OwnedVolumes -CheckNonce
        $rootInfo = Get-Item -LiteralPath $fixtureRoot -Force
        if (-not $rootInfo.PSIsContainer -or ($rootInfo.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Local migration fixture root changed'
        }
        $remaining = @(Get-ChildItem -LiteralPath $fixtureRoot -Force)
        $expectedNames = @('fadda-migration-owner.txt')
        if ($Role -ne 'combined') { $expectedNames += 'transfer.faddabak' }
        if (@(Compare-Object ($remaining.Name | Sort-Object) ($expectedNames | Sort-Object) -CaseSensitive).Count -ne 0 -or
            @($remaining | Where-Object { $_.PSIsContainer -or ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) }).Count -ne 0 -or
            [IO.File]::ReadAllText($marker) -cne $Nonce) {
            throw 'Local migration fixture retained unexpected entries'
        }
        if ($exitCode -ne 0 -or (Get-Item -LiteralPath $stdout).Length -gt 16384) {
            throw "Local migration manifest test failed: $($case.test)"
        }
        Assert-FaddaMigrationExactTestReceipt $case.test @(Get-Content -LiteralPath $stdout)
    }
    if ($Role -ne 'combined') {
        $Report.stage = 'local-migration-verify-handoff'
        $archive = Get-FaddaMigrationArchiveFacts $fixtureArchive
        if ($Role -eq 'producer') {
            [void](New-Item -ItemType Directory -Path $carrierRoot -ErrorAction Stop)
            [IO.File]::Copy($fixtureArchive, $carrierArchive, $false)
            $copied = Get-FaddaMigrationArchiveFacts $carrierArchive
            if ($copied.sha256 -cne $archive.sha256 -or $copied.byte_length -ne $archive.byte_length) {
                throw 'Synthetic archive changed during export to carrier'
            }
        } elseif ($archive.sha256 -cne $carrier.sha256 -or $archive.byte_length -ne $carrier.byte_length) {
            throw 'Consumer mutated its fixture archive'
        }
        Assert-OwnedVolumes -CheckNonce
        $Report.local_migration = [ordered]@{
            passed = $true
            role = $Role
            test = $test
            exact_test_count = 1
            selected_files = 3
            archive_sha256 = $archive.sha256
            archive_bytes = $archive.byte_length
        }
        Write-Output "LOCAL_MIGRATION_ROLE_PASS: $test"
        return
    }
    $Report.local_migration = [ordered]@{
        passed = $true
        test = $test
        exact_test_count = 1
        scope = 'same owned synthetic NTFS volume'
        selected_files = 3
        source_unchanged = $true
        archive_unchanged = $true
        device_to_device_tested = $false
        network_transfer_tested = $false
    }
    $Report.local_migration_offline_conflict = [ordered]@{
        passed = $true
        test = $conflictTest
        exact_test_count = 1
        scope = 'same owned synthetic NTFS volume'
        first_entry_conflict_preserved = $true
        clean_retry_selected_files = 3
        archive_unchanged = $true
        device_to_device_tested = $false
        network_transfer_tested = $false
    }
    Write-Output "LOCAL_MIGRATION_MANIFEST_PASS: $test (same owned synthetic NTFS volume)"
    Write-Output "LOCAL_MIGRATION_MANIFEST_PASS: $conflictTest (same owned synthetic NTFS volume)"
}
