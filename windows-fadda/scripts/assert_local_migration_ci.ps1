# Only called after the recommendation harness has proved ownership of its disposable G:.
function Test-FaddaLocalMigrationFixture([string]$Work, [string]$Nonce, $Report) {
    if (-not $IsWindows -or $RunnerEnvironment -cne 'github-hosted' -or $env:GITHUB_ACTIONS -cne 'true' -or
        $env:RUNNER_OS -cne 'Windows' -or $env:GITHUB_REF -cne 'refs/heads/dot/fadda-quality-overhaul' -or
        $Nonce -cnotmatch '^[0-9a-f]{32}$') {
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

    $test = 'selected_local_archive_restores_exact_manifest_without_changing_source'
    $stdout = Join-Path $Work 'local-migration-manifest.stdout'
    $stderr = Join-Path $Work 'local-migration-manifest.stderr'
    $oldNonce = $env:FADDA_CI_LOCAL_MIGRATION_NONCE
    $Report.stage = 'local-migration-manifest'
    Assert-OwnedVolumes -CheckNonce
    try {
        $env:FADDA_CI_LOCAL_MIGRATION_NONCE = $Nonce
        $start = @{
            FilePath = (Get-Command cargo -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
            ArgumentList = @(
                'test', '--locked', '--offline', '--release', '-p', 'fadda-mover',
                '--test', 'local_migration_manifest', $test, '--', '--exact', '--ignored'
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
    if ($remaining.Count -ne 1 -or $remaining[0].Name -cne 'fadda-migration-owner.txt' -or
        $remaining[0].PSIsContainer -or ($remaining[0].Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        [IO.File]::ReadAllText($marker) -cne $Nonce) {
        throw 'Local migration fixture did not retain only its original ownership marker'
    }
    if ($exitCode -ne 0 -or (Get-Item -LiteralPath $stdout).Length -gt 16384) {
        throw 'Local migration manifest test failed'
    }
    $lines = @(Get-Content -LiteralPath $stdout)
    if (@($lines | Where-Object { $_ -ceq 'running 1 test' }).Count -ne 1 -or
        @($lines | Where-Object { $_ -ceq "test $test ... ok" }).Count -ne 1 -or
        @($lines | Where-Object { $_ -cmatch '^test result: ok\. 1 passed; 0 failed; 0 ignored;' }).Count -ne 1) {
        throw 'Local migration manifest test did not prove the exact ignored test ran'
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
    Write-Output "LOCAL_MIGRATION_MANIFEST_PASS: $test (same owned synthetic NTFS volume)"
}
