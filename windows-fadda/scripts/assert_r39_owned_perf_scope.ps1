# Pure identity predicate for the reviewed ordinary 8k hosted benchmark.
# Live inputs must come only from bench_windows_ci.ps1's existing exact
# Get-VerifiedFixtureVolume image->non-system disk->partition->volume gate.
param([switch]$SelfTest)
$ErrorActionPreference = 'Stop'

function Assert-R39ReviewedPerfVolume($Expected, $Observed, [string]$Label, [string]$SystemDrive) {
    if ($null -eq $Expected -or $null -eq $Observed -or $SystemDrive -notmatch '^[A-Za-z]:$') {
        throw 'Reviewed fixture volume identity is unavailable'
    }
    foreach ($volume in @($Expected, $Observed)) {
        $letter = [string]$volume.DriveLetter
        if ($letter -cnotmatch '^[D-Z]$' -or "$($letter):" -eq $SystemDrive -or
            $volume.FileSystemLabel -cne $Label -or $volume.FileSystem -cne 'NTFS' -or
            [string]::IsNullOrWhiteSpace([string]$volume.UniqueId)) {
            throw 'Reviewed fixture volume is invalid'
        }
    }
    if ([string]$Expected.DriveLetter -cne [string]$Observed.DriveLetter -or
        [string]$Expected.UniqueId -cne [string]$Observed.UniqueId) {
        throw 'Reviewed fixture volume identity changed'
    }
}

function Assert-R39ReviewedPerfPair($ExpectedCache, $ExpectedSource, $ObservedCache, $ObservedSource,
    [string]$SystemDrive) {
    Assert-R39ReviewedPerfVolume $ExpectedCache $ObservedCache 'FaddaPerfCache' $SystemDrive
    Assert-R39ReviewedPerfVolume $ExpectedSource $ObservedSource 'FaddaPerfScan' $SystemDrive
    if ([string]$ObservedCache.DriveLetter -cne 'G' -or
        [string]$ObservedSource.DriveLetter -ceq 'G' -or
        [string]$ObservedCache.UniqueId -eq [string]$ObservedSource.UniqueId) {
        throw 'Reviewed source and cache identities must be distinct and cache must be G:'
    }
}

if ($SelfTest) {
    function New-FabricatedVolume([string]$Letter, [string]$Label, [string]$Id, [string]$Fs = 'NTFS') {
        [pscustomobject]@{ DriveLetter = $Letter; FileSystemLabel = $Label; UniqueId = $Id; FileSystem = $Fs }
    }
    $cache = New-FabricatedVolume 'G' 'FaddaPerfCache' 'fabricated-cache'
    $source = New-FabricatedVolume 'X' 'FaddaPerfScan' 'fabricated-source'
    Assert-R39ReviewedPerfPair $cache $source $cache $source 'C:'
    $cases = @(
        @{ cache = $null; source = $source; system = 'C:' },
        @{ cache = $cache; source = $null; system = 'C:' },
        @{ cache = (New-FabricatedVolume 'H' 'FaddaPerfCache' 'fabricated-cache'); source = $source; system = 'C:' },
        @{ cache = $cache; source = (New-FabricatedVolume 'Y' 'FaddaPerfScan' 'fabricated-source'); system = 'C:' },
        @{ cache = (New-FabricatedVolume 'G' 'FaddaPerfCache' 'other'); source = $source; system = 'C:' },
        @{ cache = $cache; source = (New-FabricatedVolume 'X' 'FaddaPerfScan' 'other'); system = 'C:' },
        @{ cache = $cache; source = (New-FabricatedVolume 'X' 'FaddaPerfScan' ''); system = 'C:' },
        @{ cache = $cache; source = (New-FabricatedVolume 'X' 'Unexpected' 'fabricated-source'); system = 'C:' },
        @{ cache = $cache; source = (New-FabricatedVolume 'X' 'FaddaPerfScan' 'fabricated-source' 'FAT32'); system = 'C:' },
        @{ cache = $cache; source = $source; system = 'X:' },
        @{ cache = $cache; source = $source; system = '' }
    )
    foreach ($case in $cases) {
        $rejected = $false
        try { Assert-R39ReviewedPerfPair $cache $source $case.cache $case.source $case.system }
        catch { $rejected = $true }
        if (-not $rejected) { throw 'Fabricated mismatched volume pair was accepted' }
    }
    $aliasedSource = New-FabricatedVolume 'X' 'FaddaPerfScan' 'fabricated-cache'
    $rejected = $false
    try { Assert-R39ReviewedPerfPair $cache $aliasedSource $cache $aliasedSource 'C:' }
    catch { $rejected = $true }
    if (-not $rejected) { throw 'Fabricated aliased volume identities were accepted' }
    Write-Output "R39_REVIEWED_PERF_IDENTITY_CASE_COUNT=$($cases.Count + 2)"
}
