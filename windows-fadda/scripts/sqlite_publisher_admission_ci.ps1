# Bounded official publisher package admission only. No extraction to disk,
# execution, installation, Fadda payload transfer, artifact upload, or profile.
param([Parameter(Mandatory=$true)][string]$RunnerEnvironment)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_OS -cne 'Windows' -or
    $RunnerEnvironment -cne 'github-hosted' -or
    $env:GITHUB_REF -cne 'refs/heads/dot/fadda-sqlite-publisher-admission-20261225' -or
    $env:GITHUB_JOB -cne 'admission' -or
    $env:GITHUB_RUN_ID -cnotmatch '^[1-9][0-9]{0,31}$' -or
    $env:GITHUB_RUN_ATTEMPT -cnotmatch '^[1-9][0-9]{0,31}$') {
    throw 'BLOCKED: exact standard hosted Windows admission job required'
}
# Operational absence of sqlite3.exe only: no profile search, volume walk, or
# global absence claim. Refuse any present declared public location.
$installed = @(Get-Command sqlite3.exe -CommandType Application -All -ErrorAction SilentlyContinue)
if ($installed.Count -ne 0) { throw 'BLOCKED: sqlite3.exe already available on PATH' }
$known = @('C:\ProgramData\chocolatey\bin\sqlite3.exe',
    'C:\ProgramData\chocolatey\lib\SQLite',
    'C:\ProgramData\chocolatey\lib\SQLite.install',
    'C:\Program Files\SQLite',
    'C:\Program Files (x86)\SQLite',
    'C:\tools\sqlite',
    'C:\Program Files\Git\usr\bin\sqlite3.exe',
    'C:\msys64\usr\bin\sqlite3.exe',
    'C:\msys64\mingw64\bin\sqlite3.exe',
    'C:\msys64\ucrt64\bin\sqlite3.exe')
foreach ($candidate in $known) {
    if (Test-Path -LiteralPath $candidate -ErrorAction Stop) { throw 'BLOCKED: declared standard sqlite3 installation path present' }
}
Write-Host 'SQLITE_PREEXISTING_ABSENCE path_command_absent=true declared_public_paths_absent=true global_absence_unproved=true'

# Require the actual official digest mechanism before contacting the publisher.
if (-not [Security.Cryptography.SHA3_256]::IsSupported) { throw 'BLOCKED: native SHA3-256 unavailable; no substitute' }
$emptyCheck = [Convert]::ToHexString([Security.Cryptography.SHA3_256]::HashData([byte[]]::new(0))).ToLowerInvariant()
if ($emptyCheck -cne 'a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a') {
    throw 'BLOCKED: SHA3-256 empty-vector check failed'
}
Write-Host 'SQLITE_SHA3_SUPPORTED empty_vector_pass=true'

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
$root = Join-Path $temp ('fadda-sqlite-publisher-admission-' + $env:GITHUB_RUN_ID + '-' +
    $env:GITHUB_RUN_ATTEMPT + '-' + [Guid]::NewGuid().ToString('N'))
if (Test-Path -LiteralPath $root) { throw 'BLOCKED: admission root not absent' }
$created = New-Item -ItemType Directory -Path $root -ErrorAction Stop
if (-not $created.PSIsContainer -or $created -isnot [IO.DirectoryInfo] -or -not $created.Exists -or
    -not ($created.Attributes -band [IO.FileAttributes]::Directory) -or
    ($created.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
    $created.Parent.FullName -ne $temp.TrimEnd('\') -or
    @(Get-ChildItem -LiteralPath $root -Force).Count -ne 0) { throw 'BLOCKED: root not fresh ordinary owned child' }
Write-Host 'SQLITE_ADMISSION_ROOT_PASS non_system=true ordinary=true nonreparse=true fresh_empty=true'

# Exact owner-approved single publisher asset, no redirect or alternate
# mirror/provider. Bound stream to exact published size; use no credentials.
$packageName = 'sqlite-tools-win-x64-3550000.zip'
$expectedSize = [long]4676892
$expectedSha3 = '44f171f4e6a60b71f07863c30047862cf0a0d0dc980e9db2c11bb14ed447d890'
$expectedSha256 = 'dc37d68b0009281e489531dbd76b078161e5d002a08056ec4f79e6e31542ebfe'
$uri = [Uri]'https://www.sqlite.org/2026/sqlite-tools-win-x64-3550000.zip'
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
    if ($uri.Scheme -cne 'https' -or $uri.Port -ne 443 -or $uri.UserInfo -ne '' -or
        $uri.Host -cne 'www.sqlite.org' -or $uri.Query -ne '' -or $uri.Fragment -ne '' -or
        $uri.AbsolutePath -cne '/2026/sqlite-tools-win-x64-3550000.zip') {
        throw 'Unapproved SQLite publisher URL'
    }
    $response = $client.GetAsync($uri,[Net.Http.HttpCompletionOption]::ResponseHeadersRead).GetAwaiter().GetResult()
    if ([int]$response.StatusCode -ne 200) { throw 'Publisher package requires exact HTTP 200 without redirect' }
    if ($null -ne $response.Content.Headers.ContentLength -and $response.Content.Headers.ContentLength -ne $expectedSize) {
        throw 'Publisher Content-Length mismatch'
    }
    $bodyStream = $response.Content.ReadAsStream()
    $packageStream = [IO.File]::Open($package,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
    $buffer = [byte[]]::new(65536)
    $count = [long]0
    while ($true) {
        $available = [int][Math]::Min($buffer.Length, $expectedSize - $count + 1)
        $n = $bodyStream.Read($buffer,0,$available)
        if ($n -eq 0) { break }
        if ($count + $n -gt $expectedSize) { throw 'Package exceeded fixed byte budget' }
        $packageStream.Write($buffer,0,$n)
        $count += $n
    }
    $packageStream.Flush()
    if ($count -ne $expectedSize) { throw 'Package incomplete' }
} catch {
    throw 'BLOCKED: exact approved SQLite publisher package download failed origin/size/stream gate'
} finally {
    if ($null -ne $packageStream) { $packageStream.Dispose() }
    if ($null -ne $bodyStream) { $bodyStream.Dispose() }
    if ($null -ne $response) { $response.Dispose() }
    $client.Dispose()
    $handler.Dispose()
}
$f = Get-Item -LiteralPath $package -Force
if ($f.PSIsContainer -or $f -isnot [IO.FileInfo] -or -not $f.Exists -or
    ($f.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $f.Length -ne $expectedSize -or
    @(Get-ChildItem -LiteralPath $root -Force).Count -ne 1) {
    throw 'BLOCKED: exact publisher package file size/shape differs'
}
# Hold sole read handle during both digest calculations and ZIP inspection.
$stream = [IO.File]::Open($package,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
$zip = $null
try {
    if ($stream.Length -ne $expectedSize) { throw 'BLOCKED: exact package size differs on read handle' }
    $sha3 = [Convert]::ToHexString([Security.Cryptography.SHA3_256]::HashData($stream)).ToLowerInvariant()
    $stream.Position = 0
    $sha256 = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($stream)).ToLowerInvariant()
    if ($sha3 -cne $expectedSha3 -or $sha256 -cne $expectedSha256) {
        throw 'BLOCKED: publisher SHA3-256 or Winget SHA256 differs; no ZIP inspection'
    }
    Write-Host "SQLITE_PUBLISHER_ZIP_PIN_PASS bytes=$expectedSize sha3_256=$sha3 sha256=$sha256"
    $stream.Position = 0
    # Exact three publisher-listed bare executable leaves, no extraction or
    # execution. Upper limits are review admission budgets, not expected sizes.
    Add-Type -AssemblyName System.IO.Compression
    $zip = [IO.Compression.ZipArchive]::new($stream,[IO.Compression.ZipArchiveMode]::Read,$true)
    if ($zip.Entries.Count -ne 3) { throw 'BLOCKED: publisher ZIP entry count differs' }
    $expectedFiles = @('sqlite3.exe','sqldiff.exe','sqlite3_rsync.exe')
    $names = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $sum = [long]0
    foreach ($entry in $zip.Entries) {
        $name = $entry.FullName
        if ($name -cnotin $expectedFiles -or $entry.Name -cne $name -or -not $names.Add($name)) {
            throw 'BLOCKED: ZIP leaf outside fixed allowlist or duplicate'
        }
        $attrs = $entry.ExternalAttributes
        $unixType = ($attrs -shr 16) -band 0xF000
        if (($attrs -band 0x410) -ne 0 -or ($unixType -ne 0 -and $unixType -ne 0x8000)) {
            throw 'BLOCKED: nonordinary ZIP leaf'
        }
        if ($entry.Length -le 0 -or $entry.Length -gt 32MB -or
            $entry.CompressedLength -le 0 -or $entry.CompressedLength -gt $expectedSize) {
            throw 'BLOCKED: ZIP member outside admitted size budget'
        }
        $sum += $entry.Length
        if ($sum -gt 64MB) { throw 'BLOCKED: ZIP total logical-byte budget exceeded' }
        $data = $entry.Open()
        $hash = [Security.Cryptography.IncrementalHash]::CreateHash([Security.Cryptography.HashAlgorithmName]::SHA256)
        $memberCount = [long]0
        try {
            while ($true) {
                $available = [int][Math]::Min($buffer.Length,$entry.Length - $memberCount + 1)
                $read = $data.Read($buffer,0,$available)
                if ($read -eq 0) { break }
                if ($memberCount + $read -gt $entry.Length) { throw 'BLOCKED: ZIP member exceeded declared bytes' }
                $hash.AppendData($buffer,0,$read)
                $memberCount += $read
            }
            if ($memberCount -ne $entry.Length) { throw 'BLOCKED: ZIP member stream length mismatch' }
            $digest = [Convert]::ToHexString($hash.GetHashAndReset()).ToLowerInvariant()
            Write-Host "SQLITE_VERIFIED_ZIP_MEMBER leaf=$name bytes=$memberCount compressed_bytes=$($entry.CompressedLength) sha256=$digest extracted=false launched=false"
        } finally {
            $hash.Dispose()
            $data.Dispose()
        }
    }
    foreach ($name in $expectedFiles) {
        if (-not $names.Contains($name)) { throw 'BLOCKED: expected exact publisher leaf missing' }
    }
    Write-Host "SQLITE_PUBLISHER_ZIP_SHAPE_PASS files=3 logical_bytes=$sum all_entries_allowlisted=true"
} finally {
    if ($null -ne $zip) { $zip.Dispose() }
    $stream.Dispose()
}
if ((Get-FileHash -LiteralPath $package -Algorithm SHA256).Hash.ToLowerInvariant() -cne $expectedSha256 -or
    @(Get-ChildItem -LiteralPath $root -Force).Count -ne 1) { throw 'BLOCKED: package changed or unexpected output' }
# Source public-domain declaration does not attest actual linked optional zlib,
# compiler/runtime or notice completeness. No executable launch or transfer.
Write-Host 'SQLITE_PUBLISHER_ADMISSION_PASS intact_original_zip=true all_three_exe_member_hashes=true no_extraction=true no_launch=true no_install=true no_binary_artifact=true compiled_notice_gate=unresolved'
