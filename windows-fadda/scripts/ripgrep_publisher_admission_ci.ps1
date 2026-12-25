# Bounded official publisher package admission only. No extraction to disk,
# execution, installation, Fadda payload transfer, artifact upload, or profile.
param([Parameter(Mandatory=$true)][string]$RunnerEnvironment)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_OS -cne 'Windows' -or
    $RunnerEnvironment -cne 'github-hosted' -or
    $env:GITHUB_REF -cne 'refs/heads/dot/fadda-ripgrep-publisher-admission-20261225' -or
    $env:GITHUB_JOB -cne 'admission' -or
    $env:GITHUB_RUN_ID -cnotmatch '^[1-9][0-9]{0,31}$' -or
    $env:GITHUB_RUN_ATTEMPT -cnotmatch '^[1-9][0-9]{0,31}$') {
    throw 'BLOCKED: exact standard hosted Windows admission job required'
}
# Operational absence only; don't search real profiles, unrelated drives or
# claim global installed-program absence. Refuse if any declared path exists.
$installed = @(Get-Command rg.exe -CommandType Application -All -ErrorAction SilentlyContinue)
if ($installed.Count -ne 0) { throw 'BLOCKED: rg.exe already available on PATH' }
$known = @('C:\ProgramData\chocolatey\bin\rg.exe',
    'C:\ProgramData\chocolatey\lib\ripgrep',
    'C:\ProgramData\chocolatey\lib\ripgrep.install',
    'C:\Program Files\ripgrep\rg.exe')
foreach ($candidate in $known) {
    if (Test-Path -LiteralPath $candidate) { throw 'BLOCKED: declared standard rg installation path present' }
}
Write-Host 'RG_PREEXISTING_ABSENCE path_command_absent=true declared_public_paths_absent=true global_absence_unproved=true'

# Strict non-system ordinary hosted temp authority; re-query the exact same
# ancestor to preserve provider metadata on DirectoryInfo.Parent objects.
if (-not $env:RUNNER_TEMP -or -not $env:SystemDrive) { throw 'BLOCKED: hosted temp authority unavailable' }
$temp = [IO.Path]::GetFullPath($env:RUNNER_TEMP)
$drive = [IO.Path]::GetPathRoot($temp)
if ($drive -notmatch '^[A-Za-z]:\\$' -or $drive.TrimEnd('\') -eq $env:SystemDrive -or
    $drive -eq 'C:\' -or $temp.TrimEnd('\') -eq $drive.TrimEnd('\')) { throw 'BLOCKED: non-system normal runner temp required' }
if (-not [string]::Equals($temp.TrimEnd('\'), $env:RUNNER_TEMP.TrimEnd('\'), [StringComparison]::OrdinalIgnoreCase)) {
    throw 'BLOCKED: runner temp is not normalized'
}
$p = Get-Item -LiteralPath $temp
while ($p) {
    $p = Get-Item -LiteralPath $p.FullName
    if (-not $p.PSIsContainer -or $p -isnot [IO.DirectoryInfo] -or -not $p.Exists -or
        -not ($p.Attributes -band [IO.FileAttributes]::Directory) -or
        ($p.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'BLOCKED: runner temp ancestor not ordinary'
    }
    $p = $p.Parent
}
$root = Join-Path $temp ('fadda-ripgrep-publisher-admission-' + $env:GITHUB_RUN_ID + '-' +
    $env:GITHUB_RUN_ATTEMPT + '-' + [Guid]::NewGuid().ToString('N'))
if (Test-Path -LiteralPath $root) { throw 'BLOCKED: admission root not absent' }
$created = New-Item -ItemType Directory -Path $root -ErrorAction Stop
if (-not $created.PSIsContainer -or $created -isnot [IO.DirectoryInfo] -or -not $created.Exists -or
    -not ($created.Attributes -band [IO.FileAttributes]::Directory) -or
    ($created.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
    $created.Parent.FullName -ne $temp.TrimEnd('\') -or
    @(Get-ChildItem -LiteralPath $root -Force).Count -ne 0) { throw 'BLOCKED: root not fresh ordinary owned child' }
Write-Host 'RG_ADMISSION_ROOT_PASS non_system=true ordinary=true nonreparse=true fresh_empty=true'

# Explicit owner-approved single vendor asset, exact fixed size and digest.
$packageName = 'ripgrep-16.0.0-x86_64-pc-windows-msvc.zip'
$expectedSize = [long]1782487
$expectedSha = 'f418ae83e63046a94a7b5f3a44bf3a169f66e689164856ecee02547131c73931'
$uri = [Uri]'https://github.com/BurntSushi/ripgrep/releases/download/16.0.0/ripgrep-16.0.0-x86_64-pc-windows-msvc.zip'
$allowedHosts = @('github.com','release-assets.githubusercontent.com','objects.githubusercontent.com','github-releases.githubusercontent.com')
$package = Join-Path $root $packageName
$handler = [Net.Http.HttpClientHandler]::new()
$handler.AllowAutoRedirect = $false
$handler.UseDefaultCredentials = $false
$client = [Net.Http.HttpClient]::new($handler)
$client.Timeout = [TimeSpan]::FromSeconds(60)
$response = $null
$bodyStream = $null
$packageStream = $null
try {
    for ($hop=0; $hop -lt 5; $hop++) {
        if ($uri.Scheme -cne 'https' -or $uri.Port -ne 443 -or $uri.UserInfo -ne '' -or $uri.Host -cnotin $allowedHosts) {
            throw 'Disallowed release asset redirect'
        }
        $response = $client.GetAsync($uri,[Net.Http.HttpCompletionOption]::ResponseHeadersRead).GetAwaiter().GetResult()
        if ([int]$response.StatusCode -in @(301,302,303,307,308)) {
            if ($null -eq $response.Headers.Location) { throw 'Redirect missing location' }
            $next = [Uri]::new($uri,$response.Headers.Location)
            $response.Dispose()
            $response = $null
            $uri = $next
            continue
        }
        break
    }
    if ($null -eq $response -or [int]$response.StatusCode -ne 200) { throw 'Release asset not admitted' }
    if ($null -ne $response.Content.Headers.ContentLength -and $response.Content.Headers.ContentLength -ne $expectedSize) {
        throw 'Release asset Content-Length mismatch'
    }
    $bodyStream = $response.Content.ReadAsStream()
    $packageStream = [IO.File]::Open($package,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
    $buffer = [byte[]]::new(65536)
    $count = [long]0
    while ($true) {
        $available = [int][Math]::Min($buffer.Length, $expectedSize - $count + 1)
        $n = $bodyStream.Read($buffer,0,$available)
        if ($n -eq 0) { break }
        if ($count + $n -gt $expectedSize) { throw 'Release asset exceeded fixed byte budget' }
        $packageStream.Write($buffer,0,$n)
        $count += $n
    }
    $packageStream.Flush()
    if ($count -ne $expectedSize) { throw 'Release asset incomplete' }
} catch {
    # Do not disclose signed redirect URLs or external server detail.
    throw 'BLOCKED: exact approved GitHub release asset download failed size/origin/stream gate'
} finally {
    if ($null -ne $packageStream) { $packageStream.Dispose() }
    if ($null -ne $bodyStream) { $bodyStream.Dispose() }
    if ($null -ne $response) { $response.Dispose() }
    $client.Dispose()
    $handler.Dispose()
}
$f = Get-Item -LiteralPath $package -Force
if ($f.PSIsContainer -or ($f.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $f.Length -ne $expectedSize -or
    (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash.ToLowerInvariant() -cne $expectedSha -or
    @(Get-ChildItem -LiteralPath $root -Force).Count -ne 1) {
    throw 'BLOCKED: exact publisher package digest or shape differs'
}
Write-Host "RG_PUBLISHER_ZIP_PIN_PASS asset_id=780739355 bytes=$expectedSize sha256=$expectedSha"

# The publisher's exact release job documented 3 folders, 14 files and
# 4,480,315 uncompressed bytes. Read only the exact verified ZIP entries in
# memory streams, no generic extraction, execution, or file output.
Add-Type -AssemblyName System.IO.Compression
$base = 'ripgrep-16.0.0-x86_64-pc-windows-msvc/'
$directories = @($base,($base+'complete/'),($base+'doc/'))
$leaves = @('rg.exe','README.md','COPYING','UNLICENSE','LICENSE-MIT',
    'doc/CHANGELOG.md','doc/FAQ.md','doc/GUIDE.md','doc/rg.1',
    'complete/rg.bash','complete/rg.fish','complete/rg-completions.nu','complete/_rg.ps1','complete/_rg')
$expectedFiles = @($leaves | ForEach-Object { $base + $_ })
$noticePins = @{
    'COPYING' = @('01c266bced4a434da0051174d6bee16a4c82cf634e2679b6155d40d75012390f','dfe7d0a6134a17d3de7409762e08dc02133303912875cab40a74ba07a390f85a')
    'LICENSE-MIT' = @('0f96a83840e146e43c0ec96a22ec1f392e0680e6c1226e6f3ba87e0740af850f','970813655a1bf777d2ead189cef71ab73ab92ce04dc864027d61a45de03e6728')
    'UNLICENSE' = @('7e12e5df4bae12cb21581ba157ced20e1986a0508dd10d0e8a4cf94e85c','640514163b17f977adc997cb16f51871122cfb0555ebad1a3f01e167b7ba8857')
}
$stream = [IO.File]::OpenRead($package)
$zip = $null
try {
    $zip = [IO.Compression.ZipArchive]::new($stream,[IO.Compression.ZipArchiveMode]::Read,$true)
    if ($zip.Entries.Count -ne 17) { throw 'BLOCKED: exact publisher entry count differed' }
    $names = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $fileCount = 0
    $dirCount = 0
    $sum = [long]0
    foreach ($entry in $zip.Entries) {
        $name = $entry.FullName
        if (-not $names.Add($name)) { throw 'BLOCKED: duplicate ZIP entry' }
        $attrs = $entry.ExternalAttributes
        if (($attrs -band 0x400) -ne 0 -or (($attrs -shr 16) -band 0xF000) -eq 0xA000) { throw 'BLOCKED: nonordinary ZIP entry' }
        if ($name -cin $directories) {
            if ($entry.Length -ne 0) { throw 'BLOCKED: directory entry had payload' }
            $dirCount++
            continue
        }
        if ($name -cnotin $expectedFiles -or $entry.Length -le 0 -or $entry.Length -gt 4480315) {
            throw 'BLOCKED: ZIP entry not in exact official package allowlist'
        }
        $fileCount++
        $sum += $entry.Length
        if ($sum -gt 4480315) { throw 'BLOCKED: ZIP logical-byte budget exceeded' }
        $leaf = $name.Substring($base.Length)
        if ($leaf -ceq 'rg.exe' -or $noticePins.ContainsKey($leaf)) {
            $data = $entry.Open()
            try { $digest = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($data)).ToLowerInvariant() }
            finally { $data.Dispose() }
            if ($leaf -ceq 'rg.exe') {
                Write-Host "RG_VERIFIED_ZIP_EXE_MEMBER bytes=$($entry.Length) sha256=$digest launch=false extracted=false"
            } elseif ($digest -cnotin $noticePins[$leaf]) {
                throw 'BLOCKED: embedded notice bytes differ from pinned source (LF/CRLF only)'
            } else {
                Write-Host "RG_PACKAGE_NOTICE_MATCH leaf=$leaf bytes=$($entry.Length) sha256=$digest"
            }
        }
    }
    if ($fileCount -ne 14 -or $dirCount -ne 3 -or $sum -ne 4480315 -or $names.Count -ne 17) {
        throw 'BLOCKED: publisher file/directory count or logical size mismatch'
    }
    foreach ($name in ($directories + $expectedFiles)) {
        if (-not $names.Contains($name)) { throw 'BLOCKED: required exact publisher package leaf missing' }
    }
    Write-Host 'RG_PUBLISHER_ZIP_SHAPE_PASS dirs=3 files=14 logical_bytes=4480315 all_entries_allowlisted=true'
} finally {
    if ($null -ne $zip) { $zip.Dispose() }
    $stream.Dispose()
}
if ((Get-FileHash -LiteralPath $package -Algorithm SHA256).Hash.ToLowerInvariant() -cne $expectedSha -or
    @(Get-ChildItem -LiteralPath $root -Force).Count -ne 1) { throw 'BLOCKED: package changed or unexpected output' }
# The original ZIP contains its main publisher notices. Static PCRE2/SLJIT
# and broader Rust runtime notice completeness remains a distinct review gate.
Write-Host 'RG_PUBLISHER_ADMISSION_PASS intact_original_zip=true embedded_main_notices_verified=true exe_member_hashed=true no_extraction=true no_launch=true no_install=true no_binary_artifact=true redistribution_notice_gate=unresolved'
