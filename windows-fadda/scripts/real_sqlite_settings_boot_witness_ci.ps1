# Read-only boot/VM witness for the isolated hosted synthetic fixture.
# Never emits raw boot timestamp, SMBIOS UUID, computer name or user details.
# This is CI evidence, not physical machine identity or attestation.
param(
    [Parameter(Mandatory = $true)][string]$RunnerEnvironment,
    [Parameter(Mandatory = $true)][string]$RunnerName
)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_OS -cne 'Windows' -or
    $RunnerEnvironment -cne 'github-hosted' -or
    $env:GITHUB_REF -cne 'refs/heads/dot/fadda-sqlite-settings-two-job-review-20261225' -or
    $env:GITHUB_JOB -cnotin @('producer', 'consumer') -or
    $env:GITHUB_RUN_ID -cnotmatch '^[1-9][0-9]{0,31}$' -or
    $env:GITHUB_RUN_ATTEMPT -cnotmatch '^[1-9][0-9]{0,31}$') {
    throw 'Expected exact hosted Windows witness job'
}
if (-not ($RunnerName -cmatch '^GitHub Actions ([1-9][0-9]*)$')) {
    throw 'Platform runner registration not available in standard runner context'
}
$registration = [UInt64]$Matches[1]
if ($registration -eq 0 -or $env:FADDA_LOCAL_RUNNER_REGISTRATION -or
    $env:FADDA_LOCAL_BOOT_SHA -or $env:FADDA_LOCAL_UUID_SHA) {
    throw 'Invalid or preexisting local witness'
}

function Read-LocalWitness {
    try {
        # Local CIM only, documented scalar properties; no remote query or
        # enumeration of users/logons, no credentials or machine profile.
        $os = @(Get-CimInstance -ClassName Win32_OperatingSystem -Property LastBootUpTime -ErrorAction Stop)
        $product = @(Get-CimInstance -ClassName Win32_ComputerSystemProduct -Property UUID -ErrorAction Stop)
        if ($os.Count -ne 1 -or $product.Count -ne 1 -or $null -eq $os[0].LastBootUpTime) {
            throw 'Missing local witness value'
        }
        $boot = ([DateTime]$os[0].LastBootUpTime).ToUniversalTime()
        $uuid = [Guid]::Parse([string]$product[0].UUID)
        if ($uuid -eq [Guid]::Empty -or $uuid -eq [Guid]'ffffffff-ffff-ffff-ffff-ffffffffffff' -or
            $boot.Year -lt 2000 -or $boot -gt [DateTime]::UtcNow) {
            throw 'Unavailable local witness value'
        }
        [PSCustomObject]@{
            Boot = $boot.Ticks.ToString([Globalization.CultureInfo]::InvariantCulture)
            UUID = $uuid.ToString('D').ToLowerInvariant()
        }
    } catch {
        # Avoid revealing raw machine/boot identifiers or provider messages.
        throw 'Documented local boot or VM UUID witness unavailable'
    }
}

function Hash-Witness([string]$Domain, [string]$Value) {
    # Run-specific domain separation, independent boot and UUID digests.
    $material = 'fadda-real-sqlite-settings-witness-v1|' + $env:GITHUB_RUN_ID + '|' +
        $env:GITHUB_RUN_ATTEMPT + '|' + $Domain + '|' + $Value
    [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData(
        [Text.Encoding]::UTF8.GetBytes($material)
    )).ToLowerInvariant()
}

$first = Read-LocalWitness
$second = Read-LocalWitness
if ($first.Boot -cne $second.Boot -or $first.UUID -cne $second.UUID) {
    throw 'Local boot/UUID witness not stable across two independent reads'
}
$bootSha = Hash-Witness 'boot' $first.Boot
$uuidSha = Hash-Witness 'uuid' $first.UUID
$first = $null
$second = $null
if ($bootSha -cnotmatch '^[0-9a-f]{64}$' -or $uuidSha -cnotmatch '^[0-9a-f]{64}$') {
    throw 'Invalid local witness digest'
}
@(
    ('FADDA_LOCAL_RUNNER_REGISTRATION=' + $registration)
    ('FADDA_LOCAL_BOOT_SHA=' + $bootSha)
    ('FADDA_LOCAL_UUID_SHA=' + $uuidSha)
) | Add-Content -LiteralPath $env:GITHUB_ENV -Encoding utf8
Write-Host "LOCAL_BOOT_WITNESS registration=$registration boot_sha256=$bootSha uuid_sha256=$uuidSha stable=true"
