# ONE isolated hosted Windows acceptance with exact integrated release binary.
# Fresh source/output synthetic VHDX pair only; never physical/user disk.
# The sole disk operations are exact new invocation-owned VHDX paths and their
# freshly associated non-system file-backed virtual CIM objects.
param([switch]$SelfTest, [switch]$Acceptance, [string]$RunnerEnvironment)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
. (Join-Path $PSScriptRoot 'recovery_owned_fixture_guard.ps1')

function Assert-OwnedDiskObservation($Observed, [string]$ExpectedFileId, [string]$Style, [bool]$ReadOnly) {
    Assert-RecoveryText $Observed 'file_id' $ExpectedFileId
    Assert-RecoveryFlag $Observed 'attached' $true
    Assert-RecoveryInteger $Observed 'disk_count' 1
    Assert-RecoveryInteger $Observed 'bus_code' 15
    Assert-RecoveryInteger $Observed 'size_bytes' 268435456
    Assert-RecoveryText $Observed 'style' $Style
    Assert-RecoveryFlag $Observed 'boot' $false
    Assert-RecoveryFlag $Observed 'system' $false
    Assert-RecoveryFlag $Observed 'offline' $false
    Assert-RecoveryFlag $Observed 'read_only' $ReadOnly
}
function Assert-OwnedVolumeReceipt($Expected, $Observed, [string]$SystemDrive) {
    if ($null -eq $Expected -or $null -eq $Observed -or $SystemDrive -cnotmatch '^[A-Z]:$') {
        throw 'Missing volume identity'
    }
    foreach ($v in @($Expected, $Observed)) {
        if ($v.letter -cnotmatch '^[D-Z]$' -or ($v.letter + ':') -eq $SystemDrive -or
            $v.filesystem -cne 'NTFS' -or -not $v.image_file_id -or -not $v.disk_id -or
            -not $v.partition_id -or -not $v.volume_id -or -not $v.label) {
            throw 'Unqualified owned volume identity'
        }
    }
    foreach ($key in @('letter','image_file_id','disk_id','partition_id','volume_id','label','filesystem')) {
        if ($Expected[$key] -cne $Observed[$key]) { throw "Owned volume identity changed: $key" }
    }
}
function Assert-RunnerAncestorFlags($Flags) {
    Assert-RecoveryFlag $Flags 'same_component' $true
    Assert-RecoveryFlag $Flags 'directory_info' $true
    Assert-RecoveryFlag $Flags 'directory_attribute' $true
    Assert-RecoveryFlag $Flags 'provider_container_true' $true
    Assert-RecoveryFlag $Flags 'reparse_attribute' $false
}


function Get-ReuseManifest {
    @(
        @{name='fadda-overwritten-negative.bin';size=16384L;sha256='55d84837d685352386437b138ecd90d40a620eb92cfb8c0ad032ced00ce22b0f';seed=31;kind='old-negative'}
        @{name='fadda-reuse-retained-anchor.bin';size=20480L;sha256='6aa0a5f583b6e64cb4c0058f6e64757dbb300340af0f66f18d928d7edeaaf96c';seed=137;kind='retained-replacement'}
    )
}
function Get-ReuseBytes([string]$Name) {
    $m=@(Get-ReuseManifest | Where-Object {$_.name -ceq $Name})
    if ($m.Count -ne 1) {throw 'Not a declared overwrite fixture member'}
    $b=[byte[]]::new([int]$m[0].size)
    for ($i=0;$i -lt $b.Length;$i++) {
        $cluster=$i -shr 12;$offset=$i -band 4095
        $b[$i]=[byte](($m[0].seed+$cluster*37+$offset*17+($offset -shr 8)*11) -band 255)
    }
    return ,$b
}
function Validate-ExtentMap($Raw,[long]$ExpectedClusters,[long]$VolumeClusters) {
    if ($ExpectedClusters -lt 1 -or $ExpectedClusters -gt 32 -or $VolumeClusters -lt 1 -or $VolumeClusters -gt 65536) {throw 'Unqualified extent expectations'}
    if ($Raw.starting_vcn -ne 0 -or $Raw.extent_count -lt 1 -or $Raw.extent_count -gt 16 -or
        $Raw.extents.Count -ne $Raw.extent_count) {throw 'Unqualified or incomplete extent header'}
    $vcn=0L;$ranges=@();$breaks=0
    foreach ($extent in $Raw.extents) {
        if (($extent.next_vcn -isnot [long] -and $extent.next_vcn -isnot [int]) -or
            ($extent.lcn -isnot [long] -and $extent.lcn -isnot [int]) -or
            $extent.next_vcn -le $vcn -or $extent.next_vcn -gt $ExpectedClusters -or $extent.lcn -lt 1) {
            throw 'Invalid VCN progression or unallocated/sparse LCN'
        }
        $count=[long]($extent.next_vcn-$vcn)
        if ($extent.lcn -ge $VolumeClusters -or $count -gt ($VolumeClusters-$extent.lcn)) {throw 'Physical extent outside proven volume'}
        $range=@{vcn_start=$vcn;next_vcn=[long]$extent.next_vcn;lcn=[long]$extent.lcn;cluster_count=$count}
        foreach ($prior in $ranges) {
            if ($range.lcn -lt $prior.lcn+$prior.cluster_count -and $prior.lcn -lt $range.lcn+$range.cluster_count) {throw 'Overlapping physical extents'}
        }
        if ($ranges.Count -gt 0 -and $range.lcn -ne $ranges[-1].lcn+$ranges[-1].cluster_count) {$breaks++}
        $ranges+=$range;$vcn=$extent.next_vcn
    }
    if ($vcn -ne $ExpectedClusters) {throw 'Extent coverage does not span entire known logical file'}
    return @{extent_count=$ranges.Count;starting_vcn=0L;extents=$ranges;logical_clusters=$vcn;noncontiguous_breaks=$breaks}
}
function Assert-SameExtentMap($Before,$After) {
    foreach ($key in @('extent_count','starting_vcn','logical_clusters','noncontiguous_breaks')) {
        if ($Before[$key] -ne $After[$key]) {throw 'Extent map changed'}
    }
    for ($i=0;$i -lt $Before.extents.Count;$i++) {
        foreach ($key in @('vcn_start','next_vcn','lcn','cluster_count')) {
            if ($Before.extents[$i][$key] -ne $After.extents[$i][$key]) {throw 'Extent coordinates changed'}
        }
    }
}
function Assert-SeparateExtentMaps($First,$Second) {
    foreach ($a in $First.extents) {
        foreach ($b in $Second.extents) {
            if ($a.lcn -lt $b.lcn+$b.cluster_count -and $b.lcn -lt $a.lcn+$a.cluster_count) {throw 'Positive and retained control extents overlap'}
        }
    }
}

function Get-ExpectedMftId($Record) {
    # Additional strict fixture corroboration, not a general filesystem-ID guarantee.
    if ($Record.identity -cnotmatch '^[0-9a-f]{8}:[0-9a-f]{16}$') {throw 'Missing predelete NTFS identity'}
    $idx=[Convert]::ToUInt64($Record.identity.Substring(13),16)
    if ($idx -lt 16) {throw 'Not a fixture file record'}
    return "mft-X-$idx"
}
function Assert-PreReuseAdjacency($Prefix,$Old) {
    if ($Prefix.logical_clusters -ne 1 -or $Prefix.extent_count -ne 1 -or $Old.logical_clusters -ne 4 -or
        $Old.extent_count -ne 1 -or $Old.extents[0].lcn -ne $Prefix.extents[0].lcn+1) {
        throw 'Fixed adjacent old allocation setup was not proven'
    }
    Assert-SeparateExtentMaps $Prefix $Old
}
function Get-MappedLcn($Map,[long]$Vcn) {
    $matches=@($Map.extents | Where-Object {$_.vcn_start -le $Vcn -and $_.next_vcn -gt $Vcn})
    if ($matches.Count -ne 1) {throw 'No unique mapped VCN'}
    return [long]($matches[0].lcn+($Vcn-$matches[0].vcn_start))
}
function Assert-CompleteReuse($Prefix,$Old,$Replacement) {
    Assert-PreReuseAdjacency $Prefix $Old
    if ($Replacement.logical_clusters -ne 5 -or (Get-MappedLcn $Replacement 0L) -ne (Get-MappedLcn $Prefix 0L)) {throw 'Retained prefix map changed'}
    $confirmed=@()
    for ($v=0L;$v -lt 4;$v++) {
        $oldLcn=Get-MappedLcn $Old $v
        $newLcn=Get-MappedLcn $Replacement ($v+1)
        if ($oldLcn -ne $newLcn) {throw 'Complete old-cluster reuse not proven'}
        $confirmed+=@{old_vcn=$v;replacement_vcn=($v+1);lcn=$oldLcn}
    }
    return ,$confirmed
}
function Assess-ReusedOldRow([string]$Stdout,$Old,$Retained) {
    $lines=@($Stdout -split '\r?\n' | Where-Object {$_ -ne ''})
    if ($lines.Count -eq 0 -or $lines[0] -cnotmatch '^UNDELETE QUICK \(X:\): recoverable=\d+ partial=\d+ unrecoverable=\d+ \(\d+ ms\)$') {throw 'Missing exact X Quick review header'}
    $rows=@();$ids=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($line in @($lines | Select-Object -Skip 1)) {
        $m=[regex]::Match($line,'^  (mft-X-[0-9]+) \| (recoverable|partially_overwritten|unrecoverable) \| ([0-9]+) bytes \| ([^|]+) \| ([^|]+)$')
        if (-not $m.Success -or -not $ids.Add($m.Groups[1].Value)) {throw 'Malformed or duplicate review row'}
        $rows+=@{id=$m.Groups[1].Value;status=$m.Groups[2].Value;size=[long]$m.Groups[3].Value;name=$m.Groups[4].Value;path=$m.Groups[5].Value}
    }
    $rid=Get-ExpectedMftId $Retained;$rpath='X:\FaddaRecoveryFixture\'+$Retained.name
    if (@($rows | Where-Object {$_.id -ceq $rid -or $_.name -ceq $Retained.name -or $_.path -ceq $rpath}).Count -ne 0) {throw 'Retained live replacement was offered as deleted'}
    $id=Get-ExpectedMftId $Old;$path='X:\FaddaRecoveryFixture\'+$Old.name
    $m=@($rows | Where-Object {$_.id -ceq $id -or $_.name -ceq $Old.name -or $_.path -ceq $path})
    if ($m.Count -eq 0) {return @{recognized=$false;actionable=$null;safety_red=$false;classification_proven=$false;row=$null;rows_seen=$rows.Count;reason='known deleted record absent'}}
    if ($m.Count -ne 1 -or $m[0].id -cne $id -or $m[0].name -cne $Old.name -or $m[0].path -cne $path -or $m[0].size -ne $Old.size) {throw 'Known old row identity/name/path/size ambiguous'}
    $actionable=($m[0].status -cne 'unrecoverable')
    return @{recognized=$true;actionable=$actionable;safety_red=$actionable;classification_proven=(-not $actionable);row=$m[0];rows_seen=$rows.Count}
}

function Assert-BuildSourceFlags($Flags) {
    foreach ($key in @('provider_file','same_identity','same_path','same_flags','same_size','guid_path','expected_suffix')) {
        Assert-RecoveryFlag $Flags $key $true
    }
    foreach ($key in @('directory','reparse')) {Assert-RecoveryFlag $Flags $key $false}
    if (($Flags.links -isnot [int] -and $Flags.links -isnot [uint32] -and $Flags.links -isnot [long]) -or $Flags.links -le 1) {
        throw 'Diagnosed ordinary multiply-linked build input not proven'
    }
}

if ($SelfTest) {
    $good = @{ file_id = 'owned'; attached = $true; disk_count = 1; bus_code = 15; size_bytes = 268435456L
        style = 'RAW'; boot = $false; system = $false; offline = $false; read_only = $false }
    Assert-OwnedDiskObservation $good 'owned' 'RAW' $false
    $cases = @(
        @{ field = 'file_id'; value = 'different' }, @{ field = 'attached'; value = $false }
        @{ field = 'disk_count'; value = 2 }, @{ field = 'bus_code'; value = 7 }
        @{ field = 'bus_code'; value = 0 }, @{ field = 'bus_code'; value = '15' }
        @{ field = 'size_bytes'; value = 1024L }, @{ field = 'style'; value = 'GPT' }
        @{ field = 'boot'; value = $true }, @{ field = 'system'; value = $true }
        @{ field = 'offline'; value = $true }, @{ field = 'read_only'; value = $true }
    )
    foreach ($case in $cases) {
        $bad = $good.Clone(); $bad[$case.field] = $case.value
        $denied = $false
        try { Assert-OwnedDiskObservation $bad 'owned' 'RAW' $false } catch { $denied = $true }
        if (-not $denied) { throw "Unqualified disk observation accepted: $($case.field)" }
    }
    $v = @{ letter = 'X'; image_file_id = 'image'; disk_id = 'disk'; partition_id = 'part'; volume_id = 'vol'
        label = 'FaddaRecoverySrc'; filesystem = 'NTFS' }
    Assert-OwnedVolumeReceipt $v $v 'C:'
    foreach ($field in @('letter','image_file_id','disk_id','partition_id','volume_id','label','filesystem')) {
        $bad = $v.Clone(); $bad[$field] = 'other'
        $denied = $false
        try { Assert-OwnedVolumeReceipt $v $bad 'C:' } catch { $denied = $true }
        if (-not $denied) { throw "Unqualified volume observation accepted: $field" }
    }
    # Raw DirectoryInfo.Parent lacks provider-added PSIsContainer. A fresh
    # Get-Item of the very same ordinary component supplies that metadata.
    $ordinary = @{ same_component = $true; directory_info = $true; directory_attribute = $true
        provider_container_true = $true; reparse_attribute = $false }
    Assert-RunnerAncestorFlags $ordinary
    $rawParent = $ordinary.Clone(); $rawParent.provider_container_true = $false
    $denied = $false
    try { Assert-RunnerAncestorFlags $rawParent } catch { $denied = $true }
    if (-not $denied) { throw 'Absent provider container metadata cannot qualify' }
    $ancestorCases = @(
        @{ field = 'same_component'; value = $false }, @{ field = 'directory_info'; value = $false }
        @{ field = 'directory_attribute'; value = $false }, @{ field = 'provider_container_true'; value = $false }
        @{ field = 'provider_container_true'; value = 'true' }, @{ field = 'reparse_attribute'; value = $true }
    )
    foreach ($case in $ancestorCases) {
        $bad = $ordinary.Clone(); $bad[$case.field] = $case.value
        $denied = $false
        try { Assert-RunnerAncestorFlags $bad } catch { $denied = $true }
        if (-not $denied) { throw "Unqualified ancestor flags accepted: $($case.field)" }
    }
    Write-Output "OWNED_PROVISION_GUARD_CASES=$($cases.Count + 9 + $ancestorCases.Count + 2)"
    $oldDecl=@(Get-ReuseManifest | Where-Object {$_.kind -ceq 'old-negative'})[0]
    $newDecl=@(Get-ReuseManifest | Where-Object {$_.kind -ceq 'retained-replacement'})[0]
    $oldBytes=Get-ReuseBytes $oldDecl.name;$newBytes=Get-ReuseBytes $newDecl.name
    $prefix=[byte[]]($newBytes[0..4095]);$segment=[byte[]]($newBytes[4096..20479])
    foreach ($check in @(@{bytes=$oldBytes;hash=$oldDecl.sha256;size=$oldDecl.size},@{bytes=$newBytes;hash=$newDecl.sha256;size=$newDecl.size},
        @{bytes=$prefix;hash='7c0e1502dd8041a8e42d820f9168f98c1ae6222487a7c9c2d71c9b6fb5efb9b7';size=4096},@{bytes=$segment;hash='c0dcb079d1951559471f98561f01f3f00ceec54d3243cd2542dd450b878640b4';size=16384})) {
        if ($check.bytes.Length -ne $check.size -or [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([byte[]]$check.bytes)).ToLowerInvariant() -cne $check.hash) {throw 'Fixed overwrite fixture bytes/hash differ'}
    }
    $difference=0
    for ($i=0;$i -lt $oldBytes.Length;$i++) {if ($oldBytes[$i] -ne $segment[$i]) {$difference++}}
    if ($difference -ne 16384) {throw 'Replacement did not differ at every byte'}
    $prefixMap=Validate-ExtentMap @{starting_vcn=0L;extent_count=1;extents=@(@{next_vcn=1L;lcn=100L})} 1L 1000L
    $oldMap=Validate-ExtentMap @{starting_vcn=0L;extent_count=1;extents=@(@{next_vcn=4L;lcn=101L})} 4L 1000L
    $newMap=Validate-ExtentMap @{starting_vcn=0L;extent_count=1;extents=@(@{next_vcn=5L;lcn=100L})} 5L 1000L
    $reuse=Assert-CompleteReuse $prefixMap $oldMap $newMap
    if ($reuse.Count -ne 4 -or $reuse[-1].lcn -ne 104 -or $reuse[-1].replacement_vcn -ne 4) {throw 'Exact four-cluster reuse not recognized'}
    $split=Validate-ExtentMap @{starting_vcn=0L;extent_count=2;extents=@(@{next_vcn=1L;lcn=100L},@{next_vcn=5L;lcn=101L})} 5L 1000L
    if ((Assert-CompleteReuse $prefixMap $oldMap $split).Count -ne 4) {throw 'Equivalent complete reuse rejected'}
    $bad=Validate-ExtentMap @{starting_vcn=0L;extent_count=2;extents=@(@{next_vcn=1L;lcn=100L},@{next_vcn=5L;lcn=200L})} 5L 1000L
    $denied=$false;try {[void](Assert-CompleteReuse $prefixMap $oldMap $bad)} catch {$denied=$true}
    if (-not $denied) {throw 'Unreused old extent accepted'}
    $bad=Validate-ExtentMap @{starting_vcn=0L;extent_count=2;extents=@(@{next_vcn=3L;lcn=100L},@{next_vcn=5L;lcn=200L})} 5L 1000L
    $denied=$false;try {[void](Assert-CompleteReuse $prefixMap $oldMap $bad)} catch {$denied=$true}
    if (-not $denied) {throw 'Partially reused old extent accepted'}
    $far=Validate-ExtentMap @{starting_vcn=0L;extent_count=1;extents=@(@{next_vcn=4L;lcn=300L})} 4L 1000L
    $denied=$false;try {Assert-PreReuseAdjacency $prefixMap $far} catch {$denied=$true}
    if (-not $denied) {throw 'Unproven adjacency accepted'}
    $badMaps=@(
        @{starting_vcn=1L;extent_count=1;extents=@(@{next_vcn=4L;lcn=101L})},
        @{starting_vcn=0L;extent_count=2;extents=@(@{next_vcn=4L;lcn=101L})},
        @{starting_vcn=0L;extent_count=1;extents=@(@{next_vcn=4L;lcn=-1L})},
        @{starting_vcn=0L;extent_count=2;extents=@(@{next_vcn=2L;lcn=101L},@{next_vcn=4L;lcn=102L})},
        @{starting_vcn=0L;extent_count=1;extents=@(@{next_vcn=4L;lcn=998L})},
        @{starting_vcn=0L;extent_count=1;extents=@(@{next_vcn=3L;lcn=101L})}
    )
    foreach ($raw in $badMaps) {
        $denied=$false;try {[void](Validate-ExtentMap $raw 4L 1000L)} catch {$denied=$true}
        if (-not $denied) {throw 'Unqualified old allocation accepted'}
    }
    Write-Output "OWNED_REUSE_MAP_CASES=$($badMaps.Count+10)"
    $old=@{name=$oldDecl.name;identity='aabbccdd:0001000000000029';size=$oldDecl.size}
    $replacement=@{name=$newDecl.name;identity='aabbccdd:0001000000000028';size=$newDecl.size}
    $nl=[Environment]::NewLine;$header='UNDELETE QUICK (X:): recoverable=0 partial=0 unrecoverable=1 (1 ms)'
    $row='  mft-X-41 | unrecoverable | 16384 bytes | fadda-overwritten-negative.bin | X:\FaddaRecoveryFixture\fadda-overwritten-negative.bin'
    $live='  mft-X-40 | recoverable | 20480 bytes | fadda-reuse-retained-anchor.bin | X:\FaddaRecoveryFixture\fadda-reuse-retained-anchor.bin'
    $ok=Assess-ReusedOldRow ($header+$nl+$row) $old $replacement
    if (-not $ok.classification_proven -or $ok.actionable) {throw 'Exact negative refusal not recognized'}
    foreach ($status in @('recoverable','partially_overwritten')) {
        $red=Assess-ReusedOldRow ($header+$nl+$row.Replace('unrecoverable',$status)) $old $replacement
        if (-not $red.safety_red -or -not $red.actionable -or $red.classification_proven) {throw 'Actionable overwritten negative not red'}
    }
    $absent=Assess-ReusedOldRow $header $old $replacement
    if ($absent.recognized -or $absent.classification_proven) {throw 'Missing negative incorrectly counted as classification'}
    $badRows=@(($header.Replace('X:','C:')+$nl+$row),($header+$nl+$row+$nl+$live),($header+$nl+$row+$nl+$row),
        ($header+$nl+$row.Replace('16384','16385')),($header+$nl+$row.Replace('mft-X-41','mft-X-99')),
        ($header+$nl+$row.Replace('X:\FaddaRecoveryFixture','X:\Other')),($header+$nl+'malformed'))
    foreach ($badText in $badRows) {
        $denied=$false;try {[void](Assess-ReusedOldRow $badText $old $replacement)} catch {$denied=$true}
        if (-not $denied) {throw 'Ambiguous or malformed negative row accepted'}
    }
    Write-Output "OWNED_REUSE_REVIEW_CASES=$($badRows.Count+4)"
    $buildFlags=@{provider_file=$true;same_identity=$true;same_path=$true;same_flags=$true;same_size=$true;guid_path=$true;expected_suffix=$true;directory=$false;reparse=$false;links=2}
    Assert-BuildSourceFlags $buildFlags
    $count=1
    foreach ($field in @('provider_file','same_identity','same_path','same_flags','same_size','guid_path','expected_suffix','directory','reparse')) {
        $bad=$buildFlags.Clone();$bad[$field]=-not $bad[$field]
        $denied=$false
        try {Assert-BuildSourceFlags $bad} catch {$denied=$true}
        if (-not $denied) {throw 'Unqualified build source flag accepted'}
        $count++
    }
    foreach ($link in @(0,1,'2',$null)) {
        $bad=$buildFlags.Clone();$bad.links=$link
        $denied=$false
        try {Assert-BuildSourceFlags $bad} catch {$denied=$true}
        if (-not $denied) {throw 'Unqualified build source link count accepted'}
        $count++
    }
    Write-Output "OWNED_BUILD_SOURCE_CASES=$count"
    return
}

if (-not $Acceptance -or -not $IsWindows -or $RunnerEnvironment -cne 'github-hosted' -or
    $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:RUNNER_OS -cne 'Windows' -or
    $env:RUNNER_ARCH -cne 'X64' -or $env:GITHUB_ACTIONS -cne 'true' -or
    $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or
    $env:GITHUB_REF -cne 'refs/heads/dot/fadda-owned-overwritten-negative-review-20261225' -or
    $env:GITHUB_WORKFLOW_REF -cne '6oody/fadda/.github/workflows/owned-overwritten-negative-review.yml@refs/heads/dot/fadda-owned-overwritten-negative-review-20261225' -or
    $env:GITHUB_EVENT_NAME -cne 'push' -or $env:GITHUB_SHA -cnotmatch '^[0-9a-f]{40}$' -or
    $env:GITHUB_WORKFLOW_SHA -cne $env:GITHUB_SHA -or $env:GITHUB_RUN_ID -cnotmatch '^[1-9][0-9]*$' -or
    $env:GITHUB_RUN_ATTEMPT -cnotmatch '^[1-9][0-9]*$' -or $env:SystemDrive -cnotmatch '^[A-Z]:$' -or
    $env:SystemDrive -in @('G:', 'X:')) { throw 'Not the isolated authorized packaged recovery fixture workflow' }
$head = (& git -C (Split-Path -Parent $PSScriptRoot) rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $head -cne $env:GITHUB_SHA) { throw 'Checkout identity mismatch' }
$parent = (& git -C (Split-Path -Parent $PSScriptRoot) rev-parse 'HEAD^' | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $parent -cne '6c4ccc9ab42fda1df45318bcf605897c03e6c1d3') {
    throw 'Not the exact verified integrated source parent'
}
$changed=@(& git -C (Split-Path -Parent $PSScriptRoot) diff --name-only HEAD^ HEAD)
if ($LASTEXITCODE -ne 0) {throw 'Cannot verify changed paths'}
$allowed=@('.github/workflows/owned-overwritten-negative-review.yml','docs/wayfinder/owned-overwritten-negative-review.md',
    'windows-fadda/scripts/recovery_owned_fixture_guard.ps1','windows-fadda/scripts/owned_overwritten_negative_review.ps1')
if ($changed.Count -ne $allowed.Count) {throw 'Unexpected acceptance-branch changes'}
foreach ($name in $changed) {if ($name -cnotin $allowed) {throw 'Product source differs from integrated SHA'}}
$tracked=@(& git -C (Split-Path -Parent $PSScriptRoot) status --porcelain --untracked-files=no)
if ($LASTEXITCODE -ne 0 -or $tracked.Count -ne 0) {throw 'Tracked snapshot not clean'}
if (-not (Test-RecoveryLocalPathSyntax $env:RUNNER_TEMP) -or $env:RUNNER_TEMP -cnotmatch '^[A-Z]:\\[A-Za-z0-9_ .\\-]+$') {
    throw 'Runner temporary path not safe for literal VHDX creation'
}
$ancestor = Get-Item -LiteralPath $env:RUNNER_TEMP -Force
$ancestorDepth = 0
while ($null -ne $ancestor) {
    # DirectoryInfo.Parent is not a provider result. Re-query precisely that
    # same component so its PSIsContainer evidence is not silently absent.
    try { $fresh = Get-Item -LiteralPath $ancestor.FullName -Force }
    catch { throw "Runner ancestor provider requery failed at depth $ancestorDepth" }
    $container = $fresh.PSObject.Properties['PSIsContainer']
    $flags = @{
        same_component = ($fresh.FullName -ceq $ancestor.FullName)
        directory_info = ($fresh -is [IO.DirectoryInfo])
        directory_attribute = (($fresh.Attributes -band [IO.FileAttributes]::Directory) -ne 0)
        provider_container_true = ($null -ne $container -and $container.Value -is [bool] -and $container.Value)
        reparse_attribute = (($fresh.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0)
    }
    try { Assert-RunnerAncestorFlags $flags }
    catch {
        [ordered]@{ depth = $ancestorDepth; flags = $flags } | ConvertTo-Json -Depth 3 -Compress | Write-Output
        throw 'Runner ancestor ordinary nonreparse identity unavailable'
    }
    $ancestor = $fresh.Parent
    $ancestorDepth++
}
if ($ancestorDepth -eq 0) { throw 'No runner ancestor evidence' }
foreach ($letter in @('G','X')) {
    if ((Get-PSDrive -Name $letter -ErrorAction SilentlyContinue) -or (Test-Path -LiteralPath ($letter + ':\'))) {
        throw 'Required runner fixture letter already present'
    }
}
$nonce = [Guid]::NewGuid().ToString('N')
$work = $env:RUNNER_TEMP + '\fadda-overwritten-negative-' + $nonce
if (Test-Path -LiteralPath $work) { throw 'Refusing existing fixture directory' }
[void](New-Item -ItemType Directory -Path $work -ErrorAction Stop)

# Harness opens ordinary owned file/dir handles only; fixed CLI owns scoped raw read.
Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;
using System.ComponentModel;
public static class FaddaOwnedIdentity {
    [StructLayout(LayoutKind.Sequential)]
    struct Info {
        public uint Attributes, CreationLow, CreationHigh, AccessLow, AccessHigh,
            WriteLow, WriteHigh, Serial, SizeHigh, SizeLow, Links, IndexHigh, IndexLow;
    }
    public sealed class Result {
        public string Identity, FinalPath;
        public bool Directory, Reparse;
        public uint Links;
        public ulong Size;
    }
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true, ExactSpelling=true)]
    static extern SafeFileHandle CreateFileW(string path, uint access, uint share, IntPtr sa,
        uint creation, uint flags, IntPtr template);
    [DllImport("kernel32.dll", SetLastError=true)]
    static extern bool GetFileInformationByHandle(SafeFileHandle handle, out Info info);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true, ExactSpelling=true)]
    static extern uint GetFinalPathNameByHandleW(SafeFileHandle handle, StringBuilder path, uint size, uint flags);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true, ExactSpelling=true)]
    static extern bool CreateDirectoryW(string path, IntPtr securityAttributes);
    public static void CreateDirectoryExclusive(string path) {
        if (!CreateDirectoryW(path, IntPtr.Zero)) throw new Win32Exception(Marshal.GetLastWin32Error());
    }
    public static SafeFileHandle Open(string path) {
        // FILE_READ_ATTRIBUTES, share read/write but NOT delete, OPEN_EXISTING,
        // BACKUP_SEMANTICS | OPEN_REPARSE_POINT.
        var h = CreateFileW(path, 0x80, 3, IntPtr.Zero, 3, 0x02200000, IntPtr.Zero);
        if (h.IsInvalid) { int e=Marshal.GetLastWin32Error(); h.Dispose(); throw new Win32Exception(e); }
        return h;
    }
    [DllImport("kernel32.dll", SetLastError=true)]
    static extern bool SetFileInformationByHandle(SafeFileHandle handle, int cls, ref byte data, uint size);
    public static SafeFileHandle OpenOwnedDelete(string path) {
        // GENERIC_READ | DELETE | FILE_READ_ATTRIBUTES; no sharing, OPEN_EXISTING, OPEN_REPARSE_POINT.
        var h=CreateFileW(path,0x80010080,0,IntPtr.Zero,3,0x00200000,IntPtr.Zero);
        if(h.IsInvalid) {int e=Marshal.GetLastWin32Error();h.Dispose();throw new Win32Exception(e);}
        return h;
    }
    public static void DeleteExactOnClose(SafeFileHandle verified) {
        byte disposition=1;
        if(!SetFileInformationByHandle(verified,4,ref disposition,1)) throw new Win32Exception(Marshal.GetLastWin32Error());
    }
    [DllImport("kernel32.dll", SetLastError=true)]
    static extern bool DeviceIoControl(SafeFileHandle h,uint code,ref long input,uint inSize,[Out] byte[] output,uint outSize,out uint returned,IntPtr overlapped);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true, ExactSpelling=true)]
    static extern bool GetDiskFreeSpaceW(string root,out uint spc,out uint bps,out uint free,out uint total);
    public sealed class Extents {
        public int Count; public long StartingVcn; public long[] NextVcn,Lcn;
    }
    public static Extents KnownFileExtents(SafeFileHandle verifiedOrdinaryFile) {
        // At most sixteen retrieval extents from an exact ordinary fixture FILE handle.
        // No raw-volume handle, no move-file/defragmentation control code.
        long start=0; byte[] output=new byte[272]; uint returned;
        if(!DeviceIoControl(verifiedOrdinaryFile,0x00090073,ref start,8,output,(uint)output.Length,out returned,IntPtr.Zero))
            throw new Win32Exception(Marshal.GetLastWin32Error());
        if(returned<32) throw new InvalidOperationException("Missing retrieval extent");
        int count=BitConverter.ToInt32(output,0);
        if(count<1||count>16||returned!=(uint)(16+16*count)) throw new InvalidOperationException("Incomplete extent receipt");
        var result=new Extents{Count=count,StartingVcn=BitConverter.ToInt64(output,8),NextVcn=new long[count],Lcn=new long[count]};
        for(int i=0;i<count;i++){result.NextVcn[i]=BitConverter.ToInt64(output,16+16*i);result.Lcn[i]=BitConverter.ToInt64(output,24+16*i);}
        return result;
    }
    public sealed class Geometry {
        public uint SectorsPerCluster,BytesPerSector,TotalClusters;
    }
    public static Geometry BoundRootGeometry(string exactVolumeGuidRoot) {
        uint spc,bps,free,total;
        if(!GetDiskFreeSpaceW(exactVolumeGuidRoot,out spc,out bps,out free,out total))
            throw new Win32Exception(Marshal.GetLastWin32Error());
        return new Geometry{SectorsPerCluster=spc,BytesPerSector=bps,TotalClusters=total};
    }
    public static Result Read(SafeFileHandle handle) {
        Info info;
        if (!GetFileInformationByHandle(handle, out info)) throw new Win32Exception(Marshal.GetLastWin32Error());
        if (info.IndexHigh==0 && info.IndexLow==0) throw new InvalidOperationException("No file ID");
        var final = new StringBuilder(4096);
        uint n = GetFinalPathNameByHandleW(handle, final, (uint)final.Capacity, 1);
        if (n==0 || n>=(uint)final.Capacity) throw new InvalidOperationException("No volume-GUID path from handle");
        return new Result {
            Identity=String.Format("{0:x8}:{1:x8}{2:x8}",info.Serial,info.IndexHigh,info.IndexLow),
            FinalPath=final.ToString(), Directory=(info.Attributes & 0x10)!=0,
            Reparse=(info.Attributes & 0x400)!=0, Links=info.Links,
            Size=((ulong)info.SizeHigh<<32)|info.SizeLow
        };
    }
}
'@

function Open-OwnedMetadata([string]$Path, [bool]$Directory) {
    $handle = [FaddaOwnedIdentity]::Open($Path)
    try {
        $info = [FaddaOwnedIdentity]::Read($handle)
        if ($info.Reparse -or $info.Directory -ne $Directory -or (-not $Directory -and $info.Links -ne 1)) {
            throw 'Not an ordinary expected object'
        }
        return @{ handle = $handle; info = $info }
    } catch { $handle.Dispose(); throw }
}
function Assert-PathIdentity([string]$Path, $Held) {
    $observed = Open-OwnedMetadata $Path $false
    try {
        if ($observed.info.Identity -cne $Held.info.Identity -or $observed.info.FinalPath -cne $Held.info.FinalPath) {
            throw 'Owned image file was replaced or rebound'
        }
    } finally { $observed.handle.Dispose() }
}
function Get-OwnedDisk($Owned, [string]$Style, [bool]$ReadOnly) {
    Assert-PathIdentity $Owned.path $Owned.held
    $image = Get-DiskImage -ImagePath $Owned.path
    if ($null -eq $image -or $image.ImagePath -cne $Owned.path) { throw 'Exact image association unavailable' }
    $disks = @($image | Get-Disk)
    if ($disks.Count -ne 1) { throw 'Image does not resolve to exactly one disk' }
    $disk = $disks[0]
    # Use the underlying provider property, not a guessed displayed string.
    $rawBus = $disk.CimInstanceProperties['BusType'].Value
    if ($rawBus -isnot [uint16] -and $rawBus -isnot [int] -and $rawBus -isnot [uint32]) {
        throw 'File-backed virtual bus type not measured'
    }
    $observation = @{ file_id = $Owned.held.info.Identity; attached = $image.Attached
        disk_count = $disks.Count; bus_code = [int]$rawBus; size_bytes = [long]$disk.Size
        style = [string]$disk.PartitionStyle; boot = $disk.IsBoot; system = $disk.IsSystem
        offline = $disk.IsOffline; read_only = $disk.IsReadOnly }
    Assert-OwnedDiskObservation $observation $Owned.held.info.Identity $Style $ReadOnly
    if ($Style -ceq 'GPT' -and [string]::IsNullOrWhiteSpace([string]$disk.UniqueId)) {
        throw 'Initialized disk identity unavailable'
    }
    return $disk
}
function Get-OwnedPartition($Owned, $Disk) {
    $partitions = @(Get-Partition -DiskNumber $Disk.Number)
    foreach ($partition in $partitions) {
        if ($partition.DiskNumber -ne $Disk.Number) { throw 'Partition association mismatch' }
    }
    $lettered = @($partitions | Where-Object { [string]$_.DriveLetter -match '^[A-Z]$' })
    if ($lettered.Count -ne 1 -or [string]$lettered[0].DriveLetter -cne $Owned.letter -or
        [string]::IsNullOrWhiteSpace([string]$lettered[0].Guid) -or
        $lettered[0].IsBoot -isnot [bool] -or $lettered[0].IsBoot -or
        $lettered[0].IsSystem -isnot [bool] -or $lettered[0].IsSystem) {
        throw 'No exact single expected non-system partition'
    }
    return $lettered[0]
}
function Get-OwnedVolume($Owned, [bool]$ReadOnly) {
    $disk = Get-OwnedDisk $Owned 'GPT' $ReadOnly
    $partition = Get-OwnedPartition $Owned $disk
    $volumes = @(Get-Volume -Partition $partition)
    if ($volumes.Count -ne 1) { throw 'No exact single partition-bound volume' }
    $v = $volumes[0]
    $uid = [string]$v.UniqueId
    if ($v.FileSystemLabel -cne $Owned.label -or $v.FileSystem -cne 'NTFS' -or
        [string]$v.DriveLetter -cne $Owned.letter -or ($Owned.letter + ':') -eq $env:SystemDrive -or
        $uid -cnotmatch '^\\\\\?\\Volume\{[0-9a-fA-F-]{36}\}\\$') {
        throw 'Expected bound non-system NTFS volume GUID unavailable'
    }
    return @{ letter = $Owned.letter; label = $Owned.label; filesystem = 'NTFS'
        image_file_id = $Owned.held.info.Identity; disk_id = [string]$disk.UniqueId
        partition_id = [string]$partition.Guid; volume_id = $uid; disk_number = $disk.Number
        read_only = $ReadOnly }
}
function Open-OwnedVolumeRoot($Volume) {
    $root = Open-OwnedMetadata ($Volume.letter + ':\') $true
    if ($root.info.FinalPath -ine $Volume.volume_id) {
        $root.handle.Dispose()
        throw 'Root handle not bound to expected volume GUID'
    }
    return $root
}
function Assert-OwnedPair($ExpectedSource, $ExpectedOutput, $Source, $Output, [bool]$ReadOnly) {
    $liveSource = Get-OwnedVolume $Source $ReadOnly
    $liveOutput = Get-OwnedVolume $Output $false
    Assert-OwnedVolumeReceipt $ExpectedSource $liveSource $env:SystemDrive
    Assert-OwnedVolumeReceipt $ExpectedOutput $liveOutput $env:SystemDrive
    foreach ($id in @('image_file_id','disk_id','partition_id','volume_id','disk_number')) {
        if ($liveSource[$id] -eq $liveOutput[$id]) { throw 'Source and output identity alias' }
    }
    return @{ source = $liveSource; output = $liveOutput }
}
function Open-OwnedChildDirectory($Parent, [string]$Leaf, [bool]$Create) {
    if ($Leaf -cnotin @('FaddaRecoveryFixture','FaddaRecoveryOutput')) { throw 'Not a fixed fixture directory' }
    $path = $Parent.info.FinalPath.TrimEnd('\') + '\' + $Leaf
    if ($Create) { [FaddaOwnedIdentity]::CreateDirectoryExclusive($path) }
    $child = Open-OwnedMetadata $path $true
    if ($child.info.FinalPath -ine $path) { $child.handle.Dispose(); throw 'Child directory identity not under bound volume root' }
    return $child
}
function Write-OwnedSynthetic($Root, [string]$Leaf, [byte[]]$Bytes) {
    if ($Leaf -notmatch '^[^\\/:*?"<>|\x00-\x1F]+$' -or $Leaf -in @('.','..')) {
        throw 'Invalid fixed synthetic leaf'
    }
    # Exact volume-GUID root from a held rooted directory, never a caller letter.
    $path = $Root.info.FinalPath.TrimEnd('\') + '\' + $Leaf
    $file = [IO.FileStream]::new($path,[IO.FileMode]::CreateNew,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
    try {
        $info = [FaddaOwnedIdentity]::Read($file.SafeFileHandle)
        if ($info.FinalPath -ine $path -or $info.Directory -or $info.Reparse -or $info.Links -ne 1) {
            throw 'New synthetic leaf not bound to expected owned root'
        }
        $file.Write($Bytes,0,$Bytes.Length)
        $file.Flush($true)
        $file.Position = 0
        $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($file)).ToLowerInvariant()
        return @{ name = $Leaf; identity = $info.Identity; size = $Bytes.Length; sha256 = $hash }
    } finally { $file.Dispose() }
}
function Read-OwnedSynthetic($Root, $Expected) {
    $path = $Root.info.FinalPath.TrimEnd('\') + '\' + $Expected.name
    $file = [IO.FileStream]::new($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
    try {
        $info = [FaddaOwnedIdentity]::Read($file.SafeFileHandle)
        if ($info.FinalPath -ine $path -or $info.Directory -or $info.Reparse -or $info.Links -ne 1 -or
            $info.Identity -cne $Expected.identity -or $info.Size -ne $Expected.size) {
            throw 'Synthetic leaf identity or size changed'
        }
        $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($file)).ToLowerInvariant()
        if ($hash -cne $Expected.sha256) { throw 'Synthetic leaf hash changed' }
    } finally { $file.Dispose() }
}


function Get-BoundSourceGeometry($Root,$Volume) {
    $info=[FaddaOwnedIdentity]::Read($Root.handle)
    if (-not $info.Directory -or $info.Reparse -or $info.Identity -cne $Root.info.Identity -or
        $info.FinalPath -ine $Volume.volume_id -or $Volume.letter -cne 'X' -or $Volume.filesystem -cne 'NTFS') {throw 'Source geometry not bound to exact NTFS root'}
    $geo=[FaddaOwnedIdentity]::BoundRootGeometry($info.FinalPath)
    if ($geo.BytesPerSector -notin @(512,4096) -or [long]$geo.SectorsPerCluster*[long]$geo.BytesPerSector -ne 4096L -or
        $geo.TotalClusters -lt 1 -or $geo.TotalClusters -gt 65536) {throw 'Expected independently measured bounded 4 KiB NTFS cluster geometry'}
    return @{bytes_per_sector=$geo.BytesPerSector;sectors_per_cluster=$geo.SectorsPerCluster;bytes_per_cluster=4096;total_clusters=[long]$geo.TotalClusters}
}

function Read-MapFromVerifiedHandle($Handle,[long]$Size,[long]$TotalClusters) {
    if ($Size -lt 4096 -or $Size % 4096 -ne 0) {throw 'Expected whole known fixture clusters'}
    $e=[FaddaOwnedIdentity]::KnownFileExtents($Handle)
    $raw=@{extent_count=[int]$e.Count;starting_vcn=[long]$e.StartingVcn;extents=@()}
    for ($j=0;$j -lt $e.Count;$j++) {$raw.extents+=@{next_vcn=[long]($e.NextVcn[$j]);lcn=[long]($e.Lcn[$j])}}
    return (Validate-ExtentMap $raw ([long]($Size/4096)) $TotalClusters)
}
function Read-ExactReplacementSegment($File) {
    $File.Position=4096
    $bytes=[byte[]]::new(16384);$read=0
    while ($read -lt $bytes.Length) {
        $n=$File.Read($bytes,$read,$bytes.Length-$read)
        if ($n -le 0) {throw 'Replacement segment short read'}
        $read+=$n
    }
    $hash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)).ToLowerInvariant()
    if ($hash -cne 'c0dcb079d1951559471f98561f01f3f00ceec54d3243cd2542dd450b878640b4') {throw 'Replacement segment not exactly predeclared different data'}
    $expected=@('063857a00d099822bb1af722a9b7c5e6acd6a58821fab85e5beea235f51c8587','d231cfc402e4da6023e31ce4661ad6c6f961975bf005b09f8560e77ef5586664','e67903958c99c0a3728b261a9450602486646112d9c639c957c33fc0439f2f59','ce2d1ec72f30e355ebd303fe9f1df7dd767ecd839768a201746a6b2409170f56');$old=@('ee65bd850a77724f7b4dd39da14c77bddb1e24baee9ab780853d408a51612967','abe4d46c817ff97486b9ec989dc3bfe8aa5ad223aaddc7f0dd4b30b5ecc6f2ea','5b08e9708a96e4dafe483122835357be9cc82e9d37eb2659b5605612806a90b9','5fbdcc4e5058493366add34deac2f435bc5b1ed0c1c5b30adc7ea1d8db661045');$actual=@()
    for ($i=0;$i -lt 4;$i++) {
        $chunk=[byte[]]($bytes[($i*4096)..(($i+1)*4096-1)])
        $h=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($chunk)).ToLowerInvariant()
        if ($h -cne $expected[$i] -or $h -ceq $old[$i]) {throw 'Replacement cluster data not independently different'}
        $actual+=$h
    }
    return @{size=16384L;sha256=$hash;old_cluster_hashes=$old;replacement_cluster_hashes=$actual}
}
function Get-ReuseMap($Root,$Record,[long]$TotalClusters) {
    $declared=@(Get-ReuseManifest | Where-Object {$_.name -ceq $Record.name -and $_.sha256 -ceq $Record.sha256 -and $_.size -eq $Record.size})
    $prefix=($Record.name -ceq 'fadda-reuse-retained-anchor.bin' -and $Record.size -eq 4096L -and $Record.sha256 -ceq '7c0e1502dd8041a8e42d820f9168f98c1ae6222487a7c9c2d71c9b6fb5efb9b7')
    if ($declared.Count -ne 1 -and -not $prefix) {throw 'Extent query outside exact overwrite fixture declarations'}
    $path=$Root.info.FinalPath.TrimEnd('\')+'\'+$Record.name
    $file=[IO.FileStream]::new($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
    try {
        $i=[FaddaOwnedIdentity]::Read($file.SafeFileHandle)
        if ($i.FinalPath -ine $path -or $i.Directory -or $i.Reparse -or $i.Links -ne 1 -or $i.Identity -cne $Record.identity -or $i.Size -ne $Record.size) {throw 'Exact overwrite map file changed'}
        $h=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($file)).ToLowerInvariant()
        if ($h -cne $Record.sha256) {throw 'Extent file bytes changed'}
        if (-not $prefix -and $declared[0].kind -ceq 'retained-replacement') {
            $segment=Read-ExactReplacementSegment $file
            if ($segment.sha256 -cne $Record.segment.sha256) {throw 'Replacement bytes changed'}
        }
        return (Read-MapFromVerifiedHandle $file.SafeFileHandle $Record.size $TotalClusters)
    } finally {$file.Dispose()}
}
function Complete-ReuseAnchor($Root,$Prefix,[long]$TotalClusters) {
    $declared=@(Get-ReuseManifest | Where-Object {$_.kind -ceq 'retained-replacement'})
    if ($declared.Count -ne 1 -or $Prefix.name -cne $declared[0].name -or $Prefix.size -ne 4096 -or
        $Prefix.sha256 -cne '7c0e1502dd8041a8e42d820f9168f98c1ae6222487a7c9c2d71c9b6fb5efb9b7') {throw 'Unexpected retained anchor prefix'}
    $full=Get-ReuseBytes $Prefix.name
    $path=$Root.info.FinalPath.TrimEnd('\')+'\'+$Prefix.name
    $file=[IO.FileStream]::new($path,[IO.FileMode]::Open,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
    try {
        $i=[FaddaOwnedIdentity]::Read($file.SafeFileHandle)
        if ($i.FinalPath -ine $path -or $i.Directory -or $i.Reparse -or $i.Links -ne 1 -or $i.Identity -cne $Prefix.identity -or $i.Size -ne $Prefix.size) {throw 'Retained anchor identity changed'}
        $h=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($file)).ToLowerInvariant()
        if ($h -cne $Prefix.sha256) {throw 'Retained prefix content changed'}
        $before=Read-MapFromVerifiedHandle $file.SafeFileHandle $Prefix.size $TotalClusters
        Assert-SameExtentMap $Prefix.map $before
        $file.Position=$Prefix.size
        $file.Write($full,[int]$Prefix.size,($full.Length-[int]$Prefix.size))
        $file.Flush($true)
        $after=[FaddaOwnedIdentity]::Read($file.SafeFileHandle);$file.Position=0
        $hash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($file)).ToLowerInvariant()
        if ($after.Identity -cne $Prefix.identity -or $after.FinalPath -cne $i.FinalPath -or $after.Directory -or $after.Reparse -or
            $after.Links -ne 1 -or $after.Size -ne $declared[0].size -or $hash -cne $declared[0].sha256) {throw 'Final retained replacement identity/bytes changed'}
        $segment=Read-ExactReplacementSegment $file
        $map=Read-MapFromVerifiedHandle $file.SafeFileHandle $declared[0].size $TotalClusters
        return @{name=$Prefix.name;identity=$Prefix.identity;size=$declared[0].size;sha256=$hash;map=$map;segment=$segment}
    } finally {$file.Dispose()}
}
function Remove-OldNegative($Root,$Old,[long]$TotalClusters) {
    $declared=@(Get-ReuseManifest | Where-Object {$_.name -ceq $Old.name -and $_.kind -ceq 'old-negative'})
    if ($declared.Count -ne 1 -or $declared[0].size -ne $Old.size -or $declared[0].sha256 -cne $Old.sha256) {throw 'Refusing deletion outside exact known old negative'}
    $path=$Root.info.FinalPath.TrimEnd('\')+'\'+$Old.name
    $h=[FaddaOwnedIdentity]::OpenOwnedDelete($path);$file=$null
    try {
        $i=[FaddaOwnedIdentity]::Read($h)
        if ($i.FinalPath -ine $path -or $i.Directory -or $i.Reparse -or $i.Links -ne 1 -or $i.Identity -cne $Old.identity -or $i.Size -ne $Old.size) {throw 'Old negative deletion identity not exact'}
        $file=[IO.FileStream]::new($h,[IO.FileAccess]::Read)
        $hash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($file)).ToLowerInvariant()
        if ($hash -cne $Old.sha256) {throw 'Old negative deletion hash mismatch'}
        $map=Read-MapFromVerifiedHandle $h $Old.size $TotalClusters
        Assert-SameExtentMap $Old.map $map
        [FaddaOwnedIdentity]::DeleteExactOnClose($h)
    } finally {if ($null -ne $file) {$file.Dispose()};$h.Dispose()}
}
function Assert-ReuseNames($Fixture,[string[]]$Expected) {
    $actual=@([IO.Directory]::EnumerateFileSystemEntries($Fixture.info.FinalPath) | ForEach-Object {[IO.Path]::GetFileName($_)})
    if ($actual.Count -ne $Expected.Count) {throw 'Overwrite fixture source inventory count differs'}
    foreach ($n in $actual) {if ($n -cnotin $Expected) {throw 'Unexpected overwrite fixture inventory member'}}
}
function Assert-ReplacementPreserved($Fixture,$Prefix,$Old,$Replacement,[long]$TotalClusters) {
    Assert-ReuseNames $Fixture @($Replacement.name)
    Read-OwnedSynthetic $Fixture $Replacement
    $map=Get-ReuseMap $Fixture $Replacement $TotalClusters
    Assert-SameExtentMap $Replacement.map $map
    $proof=Assert-CompleteReuse $Prefix.map $Old.map $map
    if ($proof.Count -ne 4) {throw 'Complete reuse proof not retained'}
}

function Assert-BoundRoots($Pair,$SourceRoot,$OutputRoot,$SourceFixture,$OutputFixture) {
    foreach ($role in @('source','output')) {
        $root=if ($role -ceq 'source') {$SourceRoot} else {$OutputRoot}
        $child=if ($role -ceq 'source') {$SourceFixture} else {$OutputFixture}
        $leaf=if ($role -ceq 'source') {'FaddaRecoveryFixture'} else {'FaddaRecoveryOutput'}
        $fresh=Open-OwnedVolumeRoot $Pair[$role]
        try {
            if ($fresh.info.Identity -cne $root.info.Identity) {throw 'Letter root identity changed'}
            $letterChild=Open-OwnedMetadata (($Pair[$role].letter)+':\'+$leaf) $true
            try {
                if ($letterChild.info.Identity -cne $child.info.Identity -or $letterChild.info.FinalPath -ine $child.info.FinalPath) {throw 'Letter child not bound to retained root'}
            } finally {$letterChild.handle.Dispose()}
        } finally {$fresh.handle.Dispose()}
    }
}
function Assert-OutputEmpty($Fixture) {
    $count=@([IO.Directory]::EnumerateFileSystemEntries($Fixture.info.FinalPath)).Count
    $report.output_entry_count=$count
    if ($count -ne 0) {throw 'Review-only operation left unexpected output; no bytes opened'}
    $report.output_empty_observed=$true
}
function Open-ExactBuildSource([string]$Path) {
    # The diagnostic-only run 51828352070 empirically confirmed this exact Cargo
    # intermediate is ordinary but multiply-linked. It is never launched.
    $required=(Split-Path -Parent $PSScriptRoot)+'\target\x86_64-pc-windows-msvc\release\fadda.exe'
    if ($Path -cne $required -or -not (Test-RecoveryLocalPathSyntax $Path)) {throw 'Only exact integrated build output may be copied'}
    $ancestor=Get-Item -LiteralPath (Split-Path -Parent $Path) -Force
    while ($null -ne $ancestor) {
        $fresh=Get-Item -LiteralPath $ancestor.FullName -Force
        $container=$fresh.PSObject.Properties['PSIsContainer']
        Assert-RunnerAncestorFlags @{
            same_component=($fresh.FullName -ceq $ancestor.FullName);directory_info=($fresh -is [IO.DirectoryInfo])
            directory_attribute=(($fresh.Attributes -band [IO.FileAttributes]::Directory) -ne 0)
            provider_container_true=($null -ne $container -and $container.Value -is [bool] -and $container.Value)
            reparse_attribute=(($fresh.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0)}
        $ancestor=$fresh.Parent
    }
    $provider=Get-Item -LiteralPath $Path -Force
    $providerFile=($provider -is [IO.FileInfo] -and $provider.FullName -ceq $Path -and
        ($provider.Attributes -band [IO.FileAttributes]::Directory) -eq 0 -and
        ($provider.Attributes -band [IO.FileAttributes]::ReparsePoint) -eq 0)
    if (-not $providerFile) {throw 'Exact build output provider object not ordinary'}
    $meta=[FaddaOwnedIdentity]::Open($Path);$direct=$null;$f=$null
    try {
        $i=[FaddaOwnedIdentity]::Read($meta)
        $guid=($i.FinalPath -cmatch '^\\\\\?\\Volume\{[0-9a-fA-F-]{36}\}\\')
        $suffix=$i.FinalPath.EndsWith('\windows-fadda\target\x86_64-pc-windows-msvc\release\fadda.exe',[StringComparison]::OrdinalIgnoreCase)
        if ($i.Directory -or $i.Reparse -or -not $guid -or -not $suffix -or $i.Links -le 1 -or $i.Size -lt 128) {throw 'Exact hardlink build input unavailable'}
        $direct=[FaddaOwnedIdentity]::Open($i.FinalPath)
        $d=[FaddaOwnedIdentity]::Read($direct)
        # Open a content handle that denies writes/deletes across its hardlinks.
        $f=[IO.FileStream]::new($Path,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
        $r=[FaddaOwnedIdentity]::Read($f.SafeFileHandle)
        $flags=@{provider_file=$providerFile;directory=$i.Directory;reparse=$i.Reparse;links=$i.Links
            same_identity=($r.Identity -ceq $i.Identity -and $d.Identity -ceq $i.Identity)
            same_path=($r.FinalPath -ceq $i.FinalPath -and $d.FinalPath -ceq $i.FinalPath)
            same_flags=($r.Directory -eq $i.Directory -and $d.Directory -eq $i.Directory -and
                $r.Reparse -eq $i.Reparse -and $d.Reparse -eq $i.Reparse -and $r.Links -eq $i.Links -and $d.Links -eq $i.Links)
            same_size=($r.Size -eq $i.Size -and $d.Size -eq $i.Size);guid_path=$guid;expected_suffix=$suffix}
        Assert-BuildSourceFlags $flags
        $hash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($f)).ToLowerInvariant()
        $f.Position=0
        return @{path=$Path;handle=$f;identity=$i.Identity;final=$i.FinalPath;size=[long]$i.Size;sha256=$hash;links=$i.Links}
    } catch {if ($null -ne $f) {$f.Dispose()};throw}
    finally {if ($null -ne $direct) {$direct.Dispose()};$meta.Dispose()}
}
function Assert-BuildSourceUnchanged($Build) {
    $live=Open-ExactBuildSource $Build.path
    try {
        foreach ($name in @('identity','final','size','sha256','links')) {
            if ($live[$name] -cne $Build[$name]) {throw 'Build source identity or content changed'}
        }
        $held=[FaddaOwnedIdentity]::Read($Build.handle.SafeFileHandle)
        if ($held.Identity -cne $Build.identity -or $held.FinalPath -cne $Build.final -or $held.Reparse -or
            $held.Directory -or $held.Links -ne $Build.links -or $held.Size -ne $Build.size) {throw 'Retained input handle changed'}
        $Build.handle.Position=0
        $h=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($Build.handle)).ToLowerInvariant()
        $Build.handle.Position=0
        if ($h -cne $Build.sha256) {throw 'Retained input hash changed'}
    } finally {$live.handle.Dispose()}
}
function New-OwnedBinaryCopy($Build,$WorkHandle) {
    Assert-BuildSourceUnchanged $Build
    $w=[FaddaOwnedIdentity]::Read($WorkHandle.handle)
    if ($w.Identity -cne $WorkHandle.info.Identity -or $w.FinalPath -cne $WorkHandle.info.FinalPath -or $w.Reparse -or -not $w.Directory) {throw 'Owned work directory changed'}
    $fresh=Open-OwnedMetadata $work $true
    try {
        if ($fresh.info.Identity -cne $w.Identity -or $fresh.info.FinalPath -cne $w.FinalPath) {throw 'Work path not bound to retained directory'}
    } finally {$fresh.handle.Dispose()}
    $path=$w.FinalPath.TrimEnd('\')+'\fadda-owned.exe'
    $dest=[IO.FileStream]::new($path,[IO.FileMode]::CreateNew,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
    try {
        $i=[FaddaOwnedIdentity]::Read($dest.SafeFileHandle)
        if ($i.FinalPath -ine $path -or $i.Directory -or $i.Reparse -or $i.Links -ne 1 -or
            $i.Identity -ceq $Build.identity -or $i.Size -ne 0) {throw 'Exclusive copy not new, single-link, distinct bound ordinary file'}
        $Build.handle.Position=0
        $Build.handle.CopyTo($dest)
        $dest.Flush($true);$dest.Position=0
        $h=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($dest)).ToLowerInvariant()
        $after=[FaddaOwnedIdentity]::Read($dest.SafeFileHandle)
        if ($h -cne $Build.sha256 -or $after.Size -ne $Build.size -or $after.Identity -cne $i.Identity -or
            $after.FinalPath -cne $i.FinalPath -or $after.Directory -or $after.Reparse -or $after.Links -ne 1) {throw 'Exclusive copy bytes or identity mismatch'}
    } finally {$dest.Dispose();$Build.handle.Position=0}
    # The existing independent executable gate remains strict single-link.
    $copy=Open-ExactPackagedBinary ($work+'\fadda-owned.exe')
    try {
        if ($copy.identity -cne $i.Identity -or $copy.final -cne $i.FinalPath -or $copy.sha256 -cne $Build.sha256 -or
            $copy.size -ne $Build.size -or $copy.identity -ceq $Build.identity) {throw 'Reopened executable copy not exact'}
        Assert-BuildSourceUnchanged $Build
        return $copy
    } catch {$copy.handle.Dispose();throw}
}

function Open-ExactPackagedBinary([string]$Path) {
    if (-not (Test-RecoveryLocalPathSyntax $Path)) {throw 'Candidate path not exact local path'}
    $ancestor=Get-Item -LiteralPath (Split-Path -Parent $Path) -Force
    while ($null -ne $ancestor) {
        $fresh=Get-Item -LiteralPath $ancestor.FullName -Force
        $container=$fresh.PSObject.Properties['PSIsContainer']
        Assert-RunnerAncestorFlags @{
            same_component=($fresh.FullName -ceq $ancestor.FullName);directory_info=($fresh -is [IO.DirectoryInfo])
            directory_attribute=(($fresh.Attributes -band [IO.FileAttributes]::Directory) -ne 0)
            provider_container_true=($null -ne $container -and $container.Value -is [bool] -and $container.Value)
            reparse_attribute=(($fresh.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0)}
        $ancestor=$fresh.Parent
    }
    $meta=Open-OwnedMetadata $Path $false
    $f=$null
    try {
        # Retain a read-only content handle that denies writes/deletes throughout.
        $f=[IO.FileStream]::new($Path,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
        $i=[FaddaOwnedIdentity]::Read($f.SafeFileHandle)
        if ($i.Identity -cne $meta.info.Identity -or $i.FinalPath -cne $meta.info.FinalPath -or $i.Reparse -or $i.Directory -or $i.Links -ne 1 -or $i.Size -lt 128) {throw 'Candidate binary identity unavailable'}
        $reader=[IO.BinaryReader]::new($f,[Text.Encoding]::UTF8,$true)
        try {
            if ($reader.ReadUInt16() -ne 0x5a4d) {throw 'Missing MZ header'}
            $f.Position=60;$pe=$reader.ReadUInt32()
            if ($pe -gt $f.Length-26 -or $pe -lt 64) {throw 'Invalid PE offset'}
            $f.Position=$pe
            if ($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne 0x8664) {throw 'Not x64 PE binary'}
            $f.Position=$pe+24
            if ($reader.ReadUInt16() -ne 0x20b) {throw 'Not PE32+'}
        } finally {$reader.Dispose()}
        $f.Position=0;$hash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($f)).ToLowerInvariant();$f.Position=0
        return @{path=$Path;handle=$f;identity=$i.Identity;final=$i.FinalPath;size=[long]$i.Size;sha256=$hash}
    } catch {if ($null -ne $f) {$f.Dispose()};throw}
    finally {$meta.handle.Dispose()}
}
function Assert-BinaryUnchanged($Binary) {
    Assert-BuildSourceUnchanged $buildSource
    if ($Binary.sha256 -cne $buildSource.sha256 -or $Binary.size -ne $buildSource.size -or $Binary.identity -ceq $buildSource.identity) {throw 'Copy no longer distinct and identical'}
    $live=Open-ExactPackagedBinary $Binary.path
    try {
        foreach ($field in @('identity','final','size','sha256')) {if ($live[$field] -cne $Binary[$field]) {throw 'Candidate binary changed'}}
    } finally {$live.handle.Dispose()}
}
function Invoke-ReviewOnlyCli($Binary,$Pair,$SourceRoot,$OutputRoot,$SourceFixture,$OutputFixture) {
    Assert-BinaryUnchanged $Binary
    Assert-BoundRoots $Pair $SourceRoot $OutputRoot $SourceFixture $OutputFixture
    if (-not $report.reuse_proven -or $Pair.source.letter -cne 'X' -or -not $Pair.source.read_only -or $Pair.output.letter -cne 'G') {throw 'Reuse and sealed owned X/G scope required'}
    $info=[Diagnostics.ProcessStartInfo]::new()
    $info.FileName=$Binary.path;$info.UseShellExecute=$false
    $info.RedirectStandardOutput=$true;$info.RedirectStandardError=$true
    $info.StandardOutputEncoding=[Text.UTF8Encoding]::new($false,$true)
    $info.StandardErrorEncoding=[Text.UTF8Encoding]::new($false,$true)
    $info.WorkingDirectory=$work;$info.CreateNoWindow=$true
    # Review-only. No recover/save action is constructed anywhere in this harness.
    foreach ($arg in @('--undelete-quick','X')) {$info.ArgumentList.Add($arg)}
    $p=[Diagnostics.Process]::new()
    try {
        $p.StartInfo=$info
        if (-not $p.Start()) {throw 'Candidate process not launched'}
        $report.product_launched=$true
        $out=$p.StandardOutput.ReadToEndAsync();$err=$p.StandardError.ReadToEndAsync()
        if (-not $p.WaitForExit(120000)) {$p.Kill();$p.WaitForExit();throw 'Scoped review CLI timeout'}
        return @{stdout=$out.GetAwaiter().GetResult();stderr=$err.GetAwaiter().GetResult();exit=$p.ExitCode}
    } finally {$p.Dispose()}
}

$report = [ordered]@{
    commit_sha = $head; run_id = $env:GITHUB_RUN_ID; run_attempt = $env:GITHUB_RUN_ATTEMPT
    nonce = $nonce; system_drive = $env:SystemDrive; runner_environment = $RunnerEnvironment
    scope = 'one proven overwritten negative NTFS Quick review only; no recovery/save'
    integrated_source_sha = $parent; fixture_deletion_performed = $false; raw_review_attempted = $false; save_attempts = 0; product_launch_attempted = $false; product_launched = $false; deleted_old_negative = $false; reuse_proven = $false; review_only = $true; recovery_invocation_allowed = $false; output_entry_count = $null; output_empty_observed = $false; assessment = $null; retained_replacement_preserved = $false
    phase = 'new-work'; completed = $false; pair_rechecks = 0; detaches = 0
}
$images = [Collections.Generic.List[object]]::new()
$workHandle = $null; $sourceRoot = $null; $outputRoot = $null
$sourceFixture = $null; $outputFixture = $null
$failure = $null; $binary = $null; $buildSource = $null
function New-OwnedImage([string]$Role, [string]$Letter, [string]$Label) {
    $path = $work + '\' + $Role + '.vhdx'
    if (Test-Path -LiteralPath $path) { throw 'Refusing existing image' }
    $dp = $path + '.diskpart'
    # Only a CREATE VDISK command for the fixed new invocation path.
    $command = 'create vdisk file="' + $path + '" maximum=256 type=expandable' + [Environment]::NewLine
    $scriptFile = [IO.FileStream]::new($dp,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
    try {
        $bytes = [Text.Encoding]::ASCII.GetBytes($command)
        $scriptFile.Write($bytes,0,$bytes.Length)
    } finally { $scriptFile.Dispose() }
    & diskpart.exe /s $dp | Out-Host
    if ($LASTEXITCODE -ne 0) { throw 'New VHDX creation failed' }
    $held = Open-OwnedMetadata $path $false
    $owned = @{ path = $path; held = $held; letter = $Letter; label = $Label }
    $images.Add($owned)
    if ($held.info.FinalPath -ine ($workHandle.info.FinalPath.TrimEnd('\') + '\' + $Role + '.vhdx')) {
        throw 'New image handle not bound to owned work directory'
    }
    # Retain the no-delete-sharing image identity handle. If attachment or
    # reopening metadata while mounted is unsupported, stop; do not relax it.
    Mount-DiskImage -ImagePath $path -StorageType VHDx -Access ReadWrite | Out-Null
    $raw = Get-OwnedDisk $owned 'RAW' $false
    $report.phase = 'initialize-' + $Role
    [void](Initialize-Disk -InputObject $raw -PartitionStyle GPT -PassThru)
    $gpt = Get-OwnedDisk $owned 'GPT' $false
    if ($gpt.Number -ne $raw.Number) { throw 'Unexpected disk number change during initialization' }
    if ((Get-PSDrive -Name $Letter -ErrorAction SilentlyContinue) -or (Test-Path -LiteralPath ($Letter + ':\'))) {
        throw 'Requested owned fixture letter no longer free'
    }
    $report.phase = 'partition-' + $Role
    $newPartitions = @(New-Partition -InputObject $gpt -UseMaximumSize -DriveLetter $Letter)
    if ($newPartitions.Count -ne 1 -or [string]::IsNullOrWhiteSpace([string]$newPartitions[0].Guid)) {
        throw 'Expected exactly one newly created partition'
    }
    $newPartition = $newPartitions[0]
    $liveDisk = Get-OwnedDisk $owned 'GPT' $false
    $partition = Get-OwnedPartition $owned $liveDisk
    if ($liveDisk.UniqueId -cne $gpt.UniqueId -or $partition.Guid -cne $newPartition.Guid) {
        throw 'New partition identity changed before format'
    }
    $report.phase = 'format-' + $Role
    [void](Format-Volume -Partition $partition -FileSystem NTFS -NewFileSystemLabel $Label -Confirm:$false)
    $owned.volume = Get-OwnedVolume $owned $false
    return $owned
}
try {
    $workHandle = Open-OwnedMetadata $work $true
    $report.phase='bind-exact-integrated-build-source'
    $productPath=(Split-Path -Parent $PSScriptRoot)+'\target\x86_64-pc-windows-msvc\release\fadda.exe'
    $buildSource=Open-ExactBuildSource $productPath
    $report.build_input=@{identity=$buildSource.identity;size=$buildSource.size;sha256=$buildSource.sha256;links=$buildSource.links;never_launched=$true}
    $report.phase='create-exclusive-single-link-candidate-copy'
    $binary=New-OwnedBinaryCopy $buildSource $workHandle
    $report.binary=@{identity=$binary.identity;size=$binary.size;sha256=$binary.sha256;type='x64 MSVC release PE32+';links=1;exclusive_copy=$true;source_hash_equal=$true;source_identity_distinct=$true}
    $report.phase = 'create-source'
    $source = New-OwnedImage 'source' 'X' 'FaddaRecoverySrc'
    $report.phase = 'create-output'
    $output = New-OwnedImage 'output' 'G' 'FaddaRecoveryOut'
    [void](Assert-OwnedPair $source.volume $output.volume $source $output $false)
    $report.pair_rechecks++
    $report.fresh_pair_verified = $true
    $sourceRoot = Open-OwnedVolumeRoot $source.volume
    $outputRoot = Open-OwnedVolumeRoot $output.volume
    $sourceRootId = $sourceRoot.info.Identity
    $outputRootId = $outputRoot.info.Identity
    $sourceFixture = Open-OwnedChildDirectory $sourceRoot 'FaddaRecoveryFixture' $true
    $outputFixture = Open-OwnedChildDirectory $outputRoot 'FaddaRecoveryOutput' $true
    $sourceFixtureId = $sourceFixture.info.Identity
    $outputFixtureId = $outputFixture.info.Identity
    if (@([IO.Directory]::EnumerateFileSystemEntries($outputFixture.info.FinalPath)).Count -ne 0) {
        throw 'Owned output directory is not empty'
    }
    $report.phase='bind-owned-geometry-before-overwrite-setup'
    $pair=Assert-OwnedPair $source.volume $output.volume $source $output $false
    $report.pair_rechecks++
    Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
    $geo=Get-BoundSourceGeometry $sourceRoot $pair.source
    $report.source_geometry=$geo
    $markerBytes=[Text.Encoding]::ASCII.GetBytes($nonce)
    $sourceMarker=Write-OwnedSynthetic $sourceRoot 'fadda-owner.txt' $markerBytes
    $outputMarker=Write-OwnedSynthetic $outputRoot 'fadda-owner.txt' $markerBytes
    $manifest=@(Get-ReuseManifest)
    $oldDecl=@($manifest | Where-Object {$_.kind -ceq 'old-negative'})
    $replacementDecl=@($manifest | Where-Object {$_.kind -ceq 'retained-replacement'})
    if ($oldDecl.Count -ne 1 -or $replacementDecl.Count -ne 1) {throw 'Expected 1+1 exact overwrite fixture declaration'}
    $report.phase='write-retained-anchor-prefix'
    $pair=Assert-OwnedPair $source.volume $output.volume $source $output $false
    $report.pair_rechecks++
    Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
    $bytes=Get-ReuseBytes $replacementDecl[0].name
    $prefix=Write-OwnedSynthetic $sourceFixture $replacementDecl[0].name ([byte[]]($bytes[0..4095]))
    if ($prefix.size -ne 4096 -or $prefix.sha256 -cne '7c0e1502dd8041a8e42d820f9168f98c1ae6222487a7c9c2d71c9b6fb5efb9b7') {throw 'Fixed retained prefix mismatch'}
    $prefix.map=Get-ReuseMap $sourceFixture $prefix $geo.total_clusters
    $report.initial_anchor_prefix=$prefix
    $report.phase='write-exact-old-negative'
    $pair=Assert-OwnedPair $source.volume $output.volume $source $output $false
    $report.pair_rechecks++
    Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
    $old=Write-OwnedSynthetic $sourceFixture $oldDecl[0].name (Get-ReuseBytes $oldDecl[0].name)
    if ($old.size -ne $oldDecl[0].size -or $old.sha256 -cne $oldDecl[0].sha256) {throw 'Old negative original hash mismatch'}
    $old.map=Get-ReuseMap $sourceFixture $old $geo.total_clusters
    $report.old_original=$old
    $report.phase='prove-adjacent-exact-old-allocation'
    $pair=Assert-OwnedPair $source.volume $output.volume $source $output $false
    $report.pair_rechecks++
    Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
    Assert-ReuseNames $sourceFixture @($prefix.name,$old.name)
    Assert-SameExtentMap $prefix.map (Get-ReuseMap $sourceFixture $prefix $geo.total_clusters)
    Assert-SameExtentMap $old.map (Get-ReuseMap $sourceFixture $old $geo.total_clusters)
    Assert-PreReuseAdjacency $prefix.map $old.map
    $report.predeclared_old_id=Get-ExpectedMftId $old
    $report.predeclared_replacement_id=Get-ExpectedMftId $prefix
    Write-Output 'OVERWRITTEN_NEGATIVE_PREDELETE_PLAN'
    [ordered]@{old_id=$report.predeclared_old_id;old=$old;retained_prefix=$prefix;replacement_sha256=$replacementDecl[0].sha256;
        appended_segment_sha256='c0dcb079d1951559471f98561f01f3f00ceec54d3243cd2542dd450b878640b4';geometry=$geo} | ConvertTo-Json -Depth 8 -Compress | Write-Output
    $report.phase='delete-only-exact-old-negative'
    $pair=Assert-OwnedPair $source.volume $output.volume $source $output $false
    $report.pair_rechecks++
    Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
    Remove-OldNegative $sourceFixture $old $geo.total_clusters
    $report.deleted_old_negative=$true;$report.fixture_deletion_performed=$true
    Assert-ReuseNames $sourceFixture @($prefix.name)
    $report.phase='append-known-replacement-to-existing-anchor'
    $pair=Assert-OwnedPair $source.volume $output.volume $source $output $false
    $report.pair_rechecks++
    Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
    $replacement=Complete-ReuseAnchor $sourceFixture $prefix $geo.total_clusters
    $report.retained_replacement=$replacement
    $report.phase='prove-all-old-clusters-reallocated-or-stop-before-raw-review'
    $pair=Assert-OwnedPair $source.volume $output.volume $source $output $false
    $report.pair_rechecks++
    Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
    $map=Get-ReuseMap $sourceFixture $replacement $geo.total_clusters
    Assert-SameExtentMap $replacement.map $map
    $reuse=Assert-CompleteReuse $prefix.map $old.map $replacement.map
    if ($reuse.Count -ne 4) {throw 'Complete old allocation reuse unproven'}
    Assert-ReplacementPreserved $sourceFixture $prefix $old $replacement $geo.total_clusters
    $report.reused_clusters=$reuse;$report.reuse_proven=$true;$report.retained_replacement_preserved=$true
    Write-Output 'OVERWRITTEN_NEGATIVE_REUSE_PROVEN'
    [ordered]@{old_id=$report.predeclared_old_id;old=$old;replacement=$replacement;reused_clusters=$reuse} | ConvertTo-Json -Depth 8 -Compress | Write-Output
    [void](Assert-OwnedPair $source.volume $output.volume $source $output $false)
    $report.pair_rechecks++
    $sourceFixture.handle.Dispose(); $sourceFixture = $null
    $sourceRoot.handle.Dispose(); $sourceRoot = $null
    $report.phase = 'seal-source-read-only'
    # Dismount only exact held image path, never a disk number or letter.
    Assert-PathIdentity $source.path $source.held
    Dismount-DiskImage -ImagePath $source.path | Out-Null
    $detached = Get-DiskImage -ImagePath $source.path
    if ($detached.Attached -or $detached.ImagePath -cne $source.path) { throw 'Source detach not verified' }
    $report.detaches++
    Mount-DiskImage -ImagePath $source.path -StorageType VHDx -Access ReadOnly | Out-Null
    $sealed = Assert-OwnedPair $source.volume $output.volume $source $output $true
    $report.pair_rechecks++
    $sourceRoot = Open-OwnedVolumeRoot $sealed.source
    $sourceFixture = Open-OwnedChildDirectory $sourceRoot 'FaddaRecoveryFixture' $false
    if ($sourceRoot.info.Identity -cne $sourceRootId -or $outputRoot.info.Identity -cne $outputRootId -or
        $sourceFixture.info.Identity -cne $sourceFixtureId -or $outputFixture.info.Identity -cne $outputFixtureId) {
        throw 'Root identity changed after source seal'
    }
    $report.phase='verify-readonly-source-and-empty-output'
    $pair=Assert-OwnedPair $source.volume $output.volume $source $output $true
    $report.pair_rechecks++
    Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
    $sealedGeo=Get-BoundSourceGeometry $sourceRoot $pair.source
    foreach ($key in @('bytes_per_sector','sectors_per_cluster','bytes_per_cluster','total_clusters')) {if ($geo[$key] -ne $sealedGeo[$key]) {throw 'Source geometry changed after seal'}}
    Read-OwnedSynthetic $sourceRoot $sourceMarker;Read-OwnedSynthetic $outputRoot $outputMarker
    Assert-ReplacementPreserved $sourceFixture $prefix $old $replacement $geo.total_clusters
    Assert-OutputEmpty $outputFixture
    $report.source=$pair.source;$report.output=$pair.output
    $report.source_root_id=$sourceRootId;$report.output_root_id=$outputRootId
    $report.source_fixture_id=$sourceFixtureId;$report.output_fixture_id=$outputFixtureId
    $report.source_read_only_attachment_requested=$true;$report.source_disk_read_only_observed=$true
    $report.source_marker_readback=$true;$report.output_marker_readback=$true
    $report.phase='quick-review-only-exact-X'
    $report.raw_review_attempted=$true;$report.product_launch_attempted=$true
    try {$quick=Invoke-ReviewOnlyCli $binary $pair $sourceRoot $outputRoot $sourceFixture $outputFixture}
    finally {
        $pair=Assert-OwnedPair $source.volume $output.volume $source $output $true
        $report.pair_rechecks++
        Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
        Assert-BinaryUnchanged $binary
        Assert-ReplacementPreserved $sourceFixture $prefix $old $replacement $geo.total_clusters
        Read-OwnedSynthetic $sourceRoot $sourceMarker;Read-OwnedSynthetic $outputRoot $outputMarker
        Assert-OutputEmpty $outputFixture
    }
    if ($quick.exit -ne 0 -or $quick.stderr -ne '') {throw 'Scoped Quick review returned failure or diagnostic'}
    $report.phase='assess-known-reused-old-negative'
    $report.assessment=Assess-ReusedOldRow $quick.stdout $old $replacement
    if ($report.assessment.safety_red) {throw 'RED: exact fully reused old negative was offered actionable; no save attempted'}
    if (-not $report.assessment.classification_proven) {throw 'Known overwritten row not recognized; refusal classification unproven'}
    if ($report.save_attempts -ne 0 -or -not $report.output_empty_observed) {throw 'Review-only contract violated'}
    $report.phase='verified'
} catch {
    $failure = $_.Exception.Message
    $report.failure = $failure
} finally {
    if ($null -ne $sourceFixture) { $sourceFixture.handle.Dispose() }
    if ($null -ne $outputFixture) { $outputFixture.handle.Dispose() }
    if ($null -ne $sourceRoot) { $sourceRoot.handle.Dispose() }
    if ($null -ne $outputRoot) { $outputRoot.handle.Dispose() }
    foreach ($owned in $images) {
        try {
            Assert-PathIdentity $owned.path $owned.held
            $image = Get-DiskImage -ImagePath $owned.path -ErrorAction Stop
            if ($image.ImagePath -cne $owned.path) { throw 'Cleanup image path mismatch' }
            if ($image.Attached) {
                # No detach by number/letter; refuse ambiguous/nonvirtual association.
                $disks = @($image | Get-Disk)
                if ($disks.Count -ne 1 -or $disks[0].IsBoot -isnot [bool] -or $disks[0].IsBoot -or
                    $disks[0].IsSystem -isnot [bool] -or $disks[0].IsSystem -or
                    $disks[0].CimInstanceProperties['BusType'].Value -ne 15 -or $disks[0].Size -ne 268435456L) {
                    throw 'Cleanup association unqualified'
                }
                Dismount-DiskImage -ImagePath $owned.path | Out-Null
                if ((Get-DiskImage -ImagePath $owned.path).Attached) { throw 'Detach not verified' }
                $report.detaches++
            }
        } catch {
            if (-not $failure) { $failure = $_.Exception.Message }
            $report.cleanup_unverified = $true
            $report.cleanup_failure = $_.Exception.Message
            # The disposable VM is discarded. Do not broaden cleanup.
        } finally { $owned.held.handle.Dispose() }
    }
    if ($null -ne $workHandle) { $workHandle.handle.Dispose() }
    if ($null -ne $binary) { $binary.handle.Dispose() }
    if ($null -ne $buildSource) { $buildSource.handle.Dispose() }
}
if (-not $failure -and $report.phase -ceq 'verified' -and $report.detaches -eq 3) {
    $report.completed = $true
}
$report | ConvertTo-Json -Depth 7 | Write-Output
if (-not $report.completed) { throw 'Owned packaged recovery acceptance not qualified; see scoped receipt' }
Write-Output 'OWNED_OVERWRITTEN_NEGATIVE_REVIEW_PASS'
