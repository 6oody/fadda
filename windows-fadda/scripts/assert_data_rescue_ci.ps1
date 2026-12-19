# Called only in recommendation smoke after X: and G: are positively owned.
function Test-FaddaDataRescueAcrossOwnedVolumes([string]$Work, [string]$Nonce, $Report) {
    if (-not $IsWindows -or $RunnerEnvironment -cne 'github-hosted' -or
        $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:GITHUB_ACTIONS -cne 'true' -or
        $env:RUNNER_OS -cne 'Windows' -or $env:RUNNER_ARCH -cne 'X64' -or
        $env:GITHUB_REF -cne 'refs/heads/dot/fadda-quality-overhaul' -or
        $Nonce -cnotmatch '^[0-9a-f]{32}$') {
        throw 'Data Rescue requires the owned hosted X: and G: fixtures'
    }
    $Report.stage = 'data-rescue-ownership'
    Assert-OwnedVolumes -CheckNonce
    $source = 'X:\FaddaDataRescueCi-' + $Nonce
    $destination = 'G:\FaddaDataRescueCi-' + $Nonce
    if ((Test-Path -LiteralPath $source) -or (Test-Path -LiteralPath $destination)) {
        throw 'Data Rescue fixture root already exists'
    }

    $test = 'data_rescue_copies_only_selected_documents_between_owned_volumes'
    $stdout = Join-Path $Work 'data-rescue.stdout'
    $stderr = Join-Path $Work 'data-rescue.stderr'
    $oldNonce = $env:FADDA_CI_DATA_RESCUE_NONCE
    $Report.stage = 'data-rescue-cross-volume'
    try {
        $env:FADDA_CI_DATA_RESCUE_NONCE = $Nonce
        $start = @{
            FilePath = (Get-Command cargo -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
            ArgumentList = @(
                'test', '--locked', '--offline', '--release', '-p', 'fadda-mover',
                '--test', 'data_rescue_two_volumes', $test, '--', '--exact', '--ignored'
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
                throw 'Data Rescue fixture test timed out'
            }
            $exitCode = $process.ExitCode
        } finally { $process.Dispose() }
    } finally { $env:FADDA_CI_DATA_RESCUE_NONCE = $oldNonce }
    Assert-OwnedVolumes -CheckNonce
    if ($exitCode -ne 0 -or (Get-Item -LiteralPath $stdout).Length -gt 16384) {
        throw 'Data Rescue fixture test failed'
    }
    $lines = @(Get-Content -LiteralPath $stdout)
    if (@($lines | Where-Object { $_ -ceq 'running 1 test' }).Count -ne 1 -or
        @($lines | Where-Object { $_ -ceq "test $test ... ok" }).Count -ne 1 -or
        @($lines | Where-Object { $_ -cmatch '^test result: ok\. 1 passed; 0 failed; 0 ignored;' }).Count -ne 1) {
        throw 'Data Rescue did not prove the exact test ran'
    }

    $Report.stage = 'data-rescue-manifest'
    # Read only exact test-owned paths, and verify each parent before descending.
    function Read-FaddaRescueFixtureHash([string]$Root, [string[]]$Parts) {
        $next = $Root
        foreach ($part in $Parts) {
            $dir = Get-Item -LiteralPath $next -Force
            if (-not $dir.PSIsContainer -or ($dir.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                throw 'Data Rescue fixture directory changed'
            }
            $next = Join-Path $next $part
        }
        $file = Get-Item -LiteralPath $next -Force
        if ($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            $file.Length -gt 32) { throw 'Unexpected synthetic Data Rescue file' }
        return (Get-FileHash -LiteralPath $next -Algorithm SHA256).Hash
    }
    $expected = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData(
        [Text.Encoding]::ASCII.GetBytes("fadda-data-rescue" + [char]13 + [char]10)))
    $excluded = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData(
        [Text.Encoding]::ASCII.GetBytes("unselected-download" + [char]13 + [char]10)))
    if ((Read-FaddaRescueFixtureHash $source @('Users','RescueFixture','Documents','مستند.txt')) -cne $expected -or
        (Read-FaddaRescueFixtureHash $source @('Users','RescueFixture','Downloads','keep.bin')) -cne $excluded -or
        (Read-FaddaRescueFixtureHash $destination @('RescueFixture','Documents','مستند.txt')) -cne $expected) {
        throw 'Data Rescue synthetic source or destination content changed'
    }
    Assert-OwnedVolumes -CheckNonce
    $Report.data_rescue = [ordered]@{
        passed = $true
        test = $test
        exact_test_count = 1
        scope = 'separate X: and G: owned synthetic NTFS volumes on one hosted VM'
        copied_files = 1
        copied_bytes = 19
        content_sha256 = $expected
        source_unchanged = $true
        unselected_folder_not_copied = $true
        overwrite_refused = $true
        archive_transport_tested = $false
    }
    Write-Output "DATA_RESCUE_TWO_OWNED_VOLUMES_PASS: $test"
}
