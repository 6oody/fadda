# Bounded official publisher package admission only. One exact sqlite3.exe member is
# inspected and launched only for bounded .version. No transfer, install or upload.
param([Parameter(Mandatory=$true)][string]$RunnerEnvironment)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_OS -cne 'Windows' -or
    $RunnerEnvironment -cne 'github-hosted' -or
    $env:GITHUB_REF -cne 'refs/heads/dot/fadda-sqlite-settings-two-job-review-20261225' -or
    $env:GITHUB_JOB -cnotin @('producer','consumer') -or
    $env:GITHUB_RUN_ID -cnotmatch '^[1-9][0-9]{0,31}$' -or
    $env:GITHUB_RUN_ATTEMPT -cnotmatch '^[1-9][0-9]{0,31}$') {
    throw 'BLOCKED: exact standard hosted Windows admission job required'
}
# Receiver must independently pass the known prior triple witness before even
# obtaining the local vendor dependency (and again before artifact download).
if ($env:GITHUB_JOB -ceq 'consumer') {
    if ($env:FADDA_PRODUCER_HEAD -cne $env:GITHUB_SHA -or
        $env:FADDA_PRODUCER_RUN -cne $env:GITHUB_RUN_ID -or
        $env:FADDA_PRODUCER_ATTEMPT -cne $env:GITHUB_RUN_ATTEMPT -or
        $env:FADDA_PRODUCER_REGISTRATION -cnotmatch '^[1-9][0-9]*$' -or
        $env:FADDA_LOCAL_RUNNER_REGISTRATION -cnotmatch '^[1-9][0-9]*$' -or
        $env:FADDA_PRODUCER_REGISTRATION -ceq $env:FADDA_LOCAL_RUNNER_REGISTRATION -or
        $env:FADDA_PRODUCER_BOOT_SHA -cnotmatch '^[0-9a-f]{64}$' -or
        $env:FADDA_LOCAL_BOOT_SHA -cnotmatch '^[0-9a-f]{64}$' -or
        $env:FADDA_PRODUCER_UUID_SHA -cnotmatch '^[0-9a-f]{64}$' -or
        $env:FADDA_LOCAL_UUID_SHA -cnotmatch '^[0-9a-f]{64}$' -or
        $env:FADDA_PRODUCER_BOOT_SHA -ceq $env:FADDA_LOCAL_BOOT_SHA -or
        $env:FADDA_PRODUCER_UUID_SHA -ceq $env:FADDA_LOCAL_UUID_SHA) {
        throw 'BLOCKED: receiver independent same-run witness unavailable or equal'
    }
    Write-Host 'SQLITE_VENDOR_RECEIVER_WITNESS_PASS distinct_registration=true distinct_boot=true distinct_uuid=true before_vendor_download=true'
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
$root = Join-Path $temp ('fadda-sqlite-settings-vendor-' + $env:GITHUB_RUN_ID + '-' +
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
    # Exact original package and sole approved member; never persist the other
    # utilities. The exact package has no license notice leaf.
    Add-Type -AssemblyName System.IO.Compression
    $zip = [IO.Compression.ZipArchive]::new($stream,[IO.Compression.ZipArchiveMode]::Read,$true)
    if ($zip.Entries.Count -ne 3) { throw 'BLOCKED: exact ZIP shape differs' }
    $expectedLengths = [Collections.Generic.Dictionary[string,long]]::new([StringComparer]::Ordinal)
    $expectedLengths.Add('sqlite3.exe',4392960)
    $expectedLengths.Add('sqldiff.exe',3537408)
    $expectedLengths.Add('sqlite3_rsync.exe',3455488)
    $names = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($entry in $zip.Entries) {
        $name = $entry.FullName
        if (-not $expectedLengths.ContainsKey($name) -or $entry.Name -cne $name -or
            -not $names.Add($name) -or $entry.Length -ne $expectedLengths[$name]) {
            throw 'BLOCKED: ZIP leaf differs from admitted exact shape'
        }
        $attrs = $entry.ExternalAttributes
        $unixType = ($attrs -shr 16) -band 0xF000
        if (($attrs -band 0x410) -ne 0 -or ($unixType -ne 0 -and $unixType -ne 0x8000)) {
            throw 'BLOCKED: nonordinary ZIP leaf'
        }
    }
    $target = $zip.GetEntry('sqlite3.exe')
    $targetSize = 4392960
    $targetSha = '12fcfacba589ec810d824688074c7b5065e0f117378fc5a50a3816a9dc158b18'
    if ($null -eq $target -or $target.Length -ne $targetSize -or $target.CompressedLength -ne 1800519) {
        throw 'BLOCKED: exact approved sqlite3.exe member differs'
    }
    $memberBytes = [byte[]]::new($targetSize)
    $data = $target.Open()
    try {
        $memberCount = 0
        while ($memberCount -lt $targetSize) {
            $read = $data.Read($memberBytes,$memberCount,[Math]::Min(65536,$targetSize-$memberCount))
            if ($read -le 0) { throw 'BLOCKED: member truncated' }
            $memberCount += $read
        }
        if ($data.ReadByte() -ne -1) { throw 'BLOCKED: member exceeds exact size' }
    } finally { $data.Dispose() }
    $memberSha = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($memberBytes)).ToLowerInvariant()
    if ($memberSha -cne $targetSha) { throw 'BLOCKED: approved member SHA256 differs' }
    Write-Host "SQLITE_LOCAL_MEMBER_PIN_PASS bytes=$targetSize sha256=$memberSha other_utilities_extracted=false"
} finally {
    if ($null -ne $zip) { $zip.Dispose() }
    $stream.Dispose()
}
function New-OwnedChild([string]$Name) {
    if ($Name -cnotin @('app','home','scratch')) { throw 'BLOCKED: unexpected child name' }
    $child = Join-Path $root $Name
    if (Test-Path -LiteralPath $child) { throw 'BLOCKED: isolated child already present' }
    $created = New-Item -ItemType Directory -Path $child -ErrorAction Stop
    if (-not $created.PSIsContainer -or $created -isnot [IO.DirectoryInfo] -or -not $created.Exists -or
        -not ($created.Attributes -band [IO.FileAttributes]::Directory) -or
        ($created.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        $created.Parent.FullName -ne $root -or @(Get-ChildItem -LiteralPath $child -Force).Count -ne 0) {
        throw 'BLOCKED: child not ordinary fresh owned directory'
    }
    return $child
}
$app = New-OwnedChild 'app'
$ownedHome = New-OwnedChild 'home'
$scratch = New-OwnedChild 'scratch'
$exe = Join-Path $app 'sqlite3.exe'
$exeStream = [IO.File]::Open($exe,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
try { $exeStream.Write($memberBytes,0,$memberBytes.Length); $exeStream.Flush() }
finally { $exeStream.Dispose() }
$memberBytes = $null
function Assert-ExactExe {
    $f = Get-Item -LiteralPath $exe -Force
    if ($f.PSIsContainer -or $f -isnot [IO.FileInfo] -or -not $f.Exists -or
        ($f.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $f.Length -ne $targetSize -or
        (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant() -cne $targetSha -or
        @(Get-ChildItem -LiteralPath $app -Force).Count -ne 1) { throw 'BLOCKED: exact extracted app differs' }
}
Assert-ExactExe
Write-Host 'SQLITE_LOCAL_EXTRACT_PASS exactly_one_member=true ordinary=true exclusive_created=true app_root_fresh=true'

# Inspect only public exact digest-bound app bytes using built-in .NET PE
# header/section mapping. Microsoft PE Format Import Directory and Delay
# Import Table, DLL names only; no symbols, process memory or other binaries.
Add-Type -AssemblyName System.Reflection.Metadata
function Read-DllName($Pe,[uint32]$Rva) {
    if ($Rva -eq 0 -or $Rva -gt [int]::MaxValue) { throw 'BLOCKED: invalid import name RVA' }
    $block = $Pe.GetSectionData([int]$Rva)
    $limit = [Math]::Min(256,$block.Length)
    if ($limit -lt 2) { throw 'BLOCKED: import name data unavailable' }
    $bytes = [byte[]]$block.GetContent(0,$limit)
    $nul = [Array]::IndexOf($bytes,[byte]0)
    if ($nul -le 0) { throw 'BLOCKED: import name not bounded terminated ASCII' }
    $dll = [Text.Encoding]::ASCII.GetString($bytes,0,$nul)
    if ($dll -cnotmatch '^[A-Za-z0-9_.-]{1,251}\.[dD][lL][lL]$') { throw 'BLOCKED: unexpected import filename format' }
    return $dll
}
function Read-Imports($Pe,$Directory,[int]$Stride,[int]$NameOffset,[bool]$Delay) {
    if ($Directory.RelativeVirtualAddress -eq 0 -and $Directory.Size -eq 0) { return }
    if ($Directory.RelativeVirtualAddress -le 0 -or $Directory.Size -lt $Stride -or $Directory.Size -gt 65536) {
        throw 'BLOCKED: invalid import directory range'
    }
    $block = $Pe.GetSectionData($Directory.RelativeVirtualAddress)
    if ($block.Length -lt $Directory.Size) { throw 'BLOCKED: import table crosses mapped section' }
    $bytes = [byte[]]$block.GetContent(0,$Directory.Size)
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    $terminator = $false
    for ($offset=0; $offset+$Stride -le $bytes.Length; $offset += $Stride) {
        $zero = $true
        for ($i=0;$i -lt $Stride;$i++) { if ($bytes[$offset+$i] -ne 0) { $zero = $false; break } }
        if ($zero) { $terminator = $true; break }
        if ($seen.Count -ge 64) { throw 'BLOCKED: import count budget exceeded' }
        if ($Delay -and [BitConverter]::ToUInt32($bytes,$offset) -ne 1) { throw 'BLOCKED: delay import not RVA-based' }
        $nameRva = [BitConverter]::ToUInt32($bytes,$offset+$NameOffset)
        $dll = Read-DllName $Pe $nameRva
        if (-not $seen.Add($dll)) { throw 'BLOCKED: duplicate import DLL descriptor' }
        Write-Output $dll
    }
    if (-not $terminator) { throw 'BLOCKED: no terminating import descriptor' }
}
$exeRead = [IO.File]::Open($exe,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
$peReader = $null
try {
    $peReader = [System.Reflection.PortableExecutable.PEReader]::new($exeRead,[System.Reflection.PortableExecutable.PEStreamOptions]::LeaveOpen)
    $header = $peReader.PEHeaders.PEHeader
    if ($null -eq $header -or $header.Magic.ToString() -cne 'PE32Plus' -or
        $peReader.PEHeaders.CoffHeader.Machine.ToString() -cne 'Amd64') { throw 'BLOCKED: app is not exact expected x64 PE' }
    $normal = @(Read-Imports $peReader $header.ImportTableDirectory 20 12 $false)
    $delay = @(Read-Imports $peReader $header.DelayImportTableDirectory 32 4 $true)
    if ($normal.Count -ne 1 -or $normal[0] -cne 'KERNEL32.dll' -or $delay.Count -ne 0) {
        throw 'BLOCKED: exact local PE imports differ from admitted artifact'
    }
    Write-Host "SQLITE_LOCAL_PE_IMPORTS machine=Amd64 format=PE32Plus normal_count=$($normal.Count) delay_count=$($delay.Count)"
    foreach ($dll in $normal) { Write-Host "SQLITE_LOCAL_PE_NORMAL_DLL $dll" }
    foreach ($dll in $delay) { Write-Host "SQLITE_LOCAL_PE_DELAY_DLL $dll" }
} finally {
    if ($null -ne $peReader) { $peReader.Dispose() }
    $exeRead.Dispose()
}
Assert-ExactExe

# Exactly one bounded local version query. No init or config read request, no
# SQL, extension, arbitrary arg, external app, upload or license activation.
# -safe disables init per pinned shell source. Absolute owned exe, isolated
# environment and working directory; no inherited user/profile config or PATH.
$systemRoot = [IO.Path]::GetFullPath($env:SystemRoot)
$system32 = Join-Path $systemRoot 'System32'
if ($systemRoot -cne 'C:\Windows' -and $systemRoot -cne 'C:\WINDOWS') { throw 'BLOCKED: unexpected system root' }
$psi = [Diagnostics.ProcessStartInfo]::new()
$psi.FileName = $exe
$psi.WorkingDirectory = $ownedHome
$psi.UseShellExecute = $false
$psi.CreateNoWindow = $true
$psi.RedirectStandardInput = $true
$psi.RedirectStandardOutput = $true
$psi.RedirectStandardError = $true
$psi.StandardOutputEncoding = [Text.Encoding]::UTF8
$psi.StandardErrorEncoding = [Text.Encoding]::UTF8
$psi.Environment.Clear()
$psi.Environment['SystemRoot'] = $systemRoot
$psi.Environment['WINDIR'] = $systemRoot
$psi.Environment['PATH'] = $system32
$psi.Environment['HOME'] = $ownedHome
$psi.Environment['USERPROFILE'] = $ownedHome
$psi.Environment['APPDATA'] = $ownedHome
$psi.Environment['LOCALAPPDATA'] = $ownedHome
$psi.Environment['XDG_CONFIG_HOME'] = $ownedHome
$psi.Environment['TEMP'] = $scratch
$psi.Environment['TMP'] = $scratch
foreach ($arg in @('-safe','-batch','-bail',':memory:','.version')) { $psi.ArgumentList.Add($arg) }
if (@(Get-ChildItem -LiteralPath $ownedHome -Force).Count -ne 0 -or
    @(Get-ChildItem -LiteralPath $scratch -Force).Count -ne 0) { throw 'BLOCKED: isolated profile or scratch not empty' }
$process = [Diagnostics.Process]::new()
$process.StartInfo = $psi
$started = $false
try {
    Write-Host 'SQLITE_LOCAL_VERSION_START exact_owned_app=true single_invocation=true'
    $started = $process.Start()
    if (-not $started) { throw 'BLOCKED: exact version process failed to start' }
    $process.StandardInput.Close()
    $outChars = [char[]]::new(4097)
    $errChars = [char[]]::new(4097)
    $outTask = $process.StandardOutput.ReadBlockAsync($outChars,0,$outChars.Length)
    $errTask = $process.StandardError.ReadBlockAsync($errChars,0,$errChars.Length)
    if (-not $process.WaitForExit(10000)) { throw 'BLOCKED: version probe exceeded 10 seconds' }
    if (-not $outTask.Wait(1000) -or -not $errTask.Wait(1000)) { throw 'BLOCKED: bounded stdout/stderr read timeout' }
    $outCount = $outTask.GetAwaiter().GetResult()
    $errCount = $errTask.GetAwaiter().GetResult()
    if ($process.ExitCode -ne 0 -or $errCount -ne 0 -or $outCount -le 0 -or $outCount -ge $outChars.Length) {
        throw 'BLOCKED: version probe exit/output unexpected'
    }
    $version = [string]::new($outChars,0,$outCount)
    $version = $version.Trim()
    # Only ordinary printable build rows; reject unreviewed/unbounded output.
    $versionRows = @($version -split '\r?\n' | Where-Object { $_.Length -gt 0 })
    if ($versionRows.Count -gt 3 -or $versionRows.Count -lt 2) { throw 'BLOCKED: unexpected version row count' }
    $source = '2026-12-07 14:18:39 c63252be05c68d554991a6c822b67595ea358916c16f2c27d1c611000e56a985'
    foreach ($row in $versionRows) {
        if ($row -cnotmatch '^[A-Za-z0-9 .:_()/,+-]{1,512}$') { throw 'BLOCKED: build report contains unreviewed text' }
    }
    foreach ($row in $versionRows) { Write-Host "SQLITE_LOCAL_VERSION_ROW $row" }
    if ($versionRows[0] -cne "SQLite 3.55.0 $source") { throw 'BLOCKED: exact version/source ID mismatch' }
    if ($versionRows[-1] -cnotmatch '^(msvc-[0-9]+|clang-[0-9.]+|gcc-[A-Za-z0-9 .()+-]+) \(64-bit\)$') {
        throw 'BLOCKED: compiler or 64-bit build report unverified'
    }
    $zlibReported = $false
    if ($versionRows.Count -eq 3) {
        if ($versionRows[1] -cnotmatch '^zlib version [A-Za-z0-9.+-]{1,50}$') {
            throw 'BLOCKED: unexpected optional component report'
        }
        $zlibReported = $true
    }
    if (-not $zlibReported -or $versionRows[1] -cne 'zlib version 1.3' -or $versionRows[-1] -cne 'msvc-1951 (64-bit)') {
        throw 'BLOCKED: exact local build component report differs from admitted artifact'
    }
    Write-Host "SQLITE_LOCAL_VERSION_PASS exact_source_id=true x64_compiler_report=true zlib_reported=$zlibReported only_version_command=true isolated_profile=true no_init=true"
} finally {
    if ($started -and -not $process.HasExited) { $process.Kill($true); [void]$process.WaitForExit(3000) }
    $process.Dispose()
}
Assert-ExactExe
if ((Get-FileHash -LiteralPath $package -Algorithm SHA256).Hash.ToLowerInvariant() -cne $expectedSha256 -or
    @(Get-ChildItem -LiteralPath $root -Force).Count -ne 4 -or
    @(Get-ChildItem -LiteralPath $ownedHome -Force).Count -ne 0 -or
    @(Get-ChildItem -LiteralPath $scratch -Force).Count -ne 0) {
    throw 'BLOCKED: package or isolated output scope changed'
}
Write-Host 'SQLITE_LOCAL_BUILD_INSPECTION_PASS exact_app_unchanged=true exact_zip_unchanged=true profile_empty=true scratch_empty=true no_install=true no_transfer=true no_upload=true compiled_notice_review=pending'

# This is an owned runner path for subsequent local validation only. Neither
# path nor vendor payload belongs in the settings carrier or artifact.
if ($env:FADDA_SQLITE_LOCAL_ROOT -or $env:FADDA_SQLITE_LOCAL_ADMITTED) {
    throw 'BLOCKED: local vendor admission marker already exists'
}
@(
    ('FADDA_SQLITE_LOCAL_ROOT=' + $root)
    'FADDA_SQLITE_LOCAL_ADMITTED=exact-vendor-3.55.0-local-only'
) | Add-Content -LiteralPath $env:GITHUB_ENV -Encoding utf8
