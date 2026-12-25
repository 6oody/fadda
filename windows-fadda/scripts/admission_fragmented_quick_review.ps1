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


function Get-FragmentManifest {
    @(
        @{name='fadda-fragmented-positive.bin';size=32768L;sha256='dcadaf7f319fb70aec0425baa535265d229747325d7b66dd2e79d2ab835b67cc';seed=31;expected=$true}
        @{name='fadda-fragmented-retained-control.bin';size=65536L;sha256='8db47cb5bc897d256ec328f462fa82f39d2de0387d22303be7a7568703efe549';seed=137;expected=$false}
    )
}
function Get-FragmentBytes([string]$Name) {
    $m=@(Get-FragmentManifest | Where-Object {$_.name -ceq $Name})
    if ($m.Count -ne 1) {throw 'Not a declared fragmented fixture member'}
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
function Select-OwnedReviewRows([string]$Stdout,[object[]]$Written) {
    $lines=@($Stdout -split '\r?\n' | Where-Object {$_ -ne ''})
    if ($lines.Count -eq 0 -or $lines[0] -cnotmatch '^UNDELETE QUICK \(X:\): recoverable=\d+ partial=\d+ unrecoverable=\d+ \(\d+ ms\)$') {throw 'Missing exact X Quick scan header'}
    $rows=@();$ids=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($line in @($lines | Select-Object -Skip 1)) {
        $m=[regex]::Match($line,'^  (mft-X-[0-9]+) \| (recoverable|partially_overwritten|unrecoverable) \| ([0-9]+) bytes \| ([^|]+) \| ([^|]+)$')
        if (-not $m.Success) {throw 'Malformed or out-of-scope Quick result'}
        $id=$m.Groups[1].Value
        if (-not $ids.Add($id)) {throw 'Duplicate result ID'}
        $rows+=@{id=$id;status=$m.Groups[2].Value;size=[long]$m.Groups[3].Value;name=$m.Groups[4].Value;path=$m.Groups[5].Value}
    }
    $selected=@();$skips=@()
    foreach ($record in $Written) {
        $expected=@(Get-FragmentManifest | Where-Object {$_.name -ceq $record.name})
        if ($expected.Count -ne 1) {throw 'Unrecognized synthetic manifest member'}
        $id=Get-ExpectedMftId $record
        $path='X:\FaddaRecoveryFixture\'+$record.name
        $matching=@($rows | Where-Object {$_.id -ceq $id -or $_.name -ceq $record.name -or $_.path -ceq $path})
        if (-not $expected[0].expected) {
            if ($matching.Count -ne 0) {throw 'Live negative control was offered as deleted'}
            continue
        }
        if ($matching.Count -eq 0) {$skips+=@{name=$record.name;reason='not-found'};continue}
        if ($matching.Count -ne 1) {throw 'Ambiguous fixture row'}
        $row=$matching[0]
        if ($row.id -cne $id -or $row.name -cne $record.name -or $row.path -cne $path -or $row.size -ne $record.size) {throw 'Reviewed positive row does not exactly match predelete identity/name/path/size'}
        if ($row.status -cne 'recoverable') {$skips+=@{name=$record.name;reason=$row.status};continue}
        $selected+=$row
    }
    return @{selected=$selected;skips=$skips;row_count=$rows.Count}
}


function Measure-FragmentOutput([object[]]$Outputs,$Plan) {
    $exact=0;$wrong=0;$negative=0;$unexpected=0;$duplicate=0;$invalid=0;$disallowed=0;$seenPositive=$false
    $names=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($o in $Outputs) {
        $deny=$false
        try {
            Assert-RecoveryNonempty $o 'name';Assert-RecoveryFlag $o 'ordinary_file' $true
            Assert-RecoveryFlag $o 'inside_bound_output_root' $true;Assert-RecoveryFlag $o 'reparse_point' $false
            Assert-RecoveryHex $o 'sha256' 64
            if (($o.size -isnot [long] -and $o.size -isnot [int]) -or $o.size -lt 0) {throw 'Invalid observed output size'}
        } catch {$invalid++;$disallowed++;continue}
        if (-not $names.Add($o.name)) {$duplicate++;$disallowed++;continue}
        if (@($Plan.negatives | Where-Object {$_.name -ceq $o.name -or $_.sha256 -ceq $o.sha256}).Count -ne 0) {$negative++;$deny=$true}
        if ($o.name -ceq $Plan.positive.name) {
            $seenPositive=$true
            if ($o.size -ne $Plan.positive.size -or $o.sha256 -cne $Plan.positive.sha256) {$wrong++;$deny=$true}
            else {$exact++}
        } elseif (-not $deny) {$unexpected++;$deny=$true}
        if ($deny) {$disallowed++}
    }
    $missing=if ($seenPositive) {0} else {1}
    return @{observations_complete=$true;exact_matches=$exact;missing_or_skipped=$missing;wrong_bytes=$wrong;negative_saves=$negative;
        unexpected_saves=$unexpected;duplicate_saves=$duplicate;invalid_observations=$invalid;disallowed_saves=$disallowed;
        oracle_passed=($exact -eq 1 -and $missing -eq 0 -and $disallowed -eq 0)}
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
    $mock=@();$idx=40;$nl=[Environment]::NewLine
    foreach ($m in Get-FragmentManifest) {
        $b=Get-FragmentBytes $m.name
        if ($b.Length -ne $m.size -or [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($b)).ToLowerInvariant() -cne $m.sha256) {throw 'Predeclared synthetic bytes/hash differ'}
        $mock+=@{name=$m.name;size=$m.size;identity=('aabbccdd:0001'+$idx.ToString('x12'))};$idx++
    }
    $p=Get-FragmentBytes 'fadda-fragmented-positive.bin'
    $prefix=[byte[]]($p[0..4095])
    if ([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($prefix)).ToLowerInvariant() -cne 'ee65bd850a77724f7b4dd39da14c77bddb1e24baee9ab780853d408a51612967') {throw 'Predeclared prefix hash differs'}
    $header='UNDELETE QUICK (X:): recoverable=1 partial=0 unrecoverable=0 (1 ms)'
    $one='  mft-X-40 | recoverable | 32768 bytes | fadda-fragmented-positive.bin | X:\FaddaRecoveryFixture\fadda-fragmented-positive.bin'
    $negative='  mft-X-41 | recoverable | 65536 bytes | fadda-fragmented-retained-control.bin | X:\FaddaRecoveryFixture\fadda-fragmented-retained-control.bin'
    $goodRows=Select-OwnedReviewRows ($header+$nl+$one) $mock
    if ($goodRows.selected.Count -ne 1 -or $goodRows.skips.Count -ne 0) {throw 'Exact positive row not selected'}
    $partial=Select-OwnedReviewRows ($header+$nl+$one.Replace('recoverable','partially_overwritten')) $mock
    if ($partial.selected.Count -ne 0 -or $partial.skips.Count -ne 1) {throw 'Partial row selected'}
    $missing=Select-OwnedReviewRows $header $mock
    if ($missing.selected.Count -ne 0 -or $missing.skips.Count -ne 1) {throw 'Missing positive not skipped'}
    $badRows=@(
        ($header.Replace('X:','C:')+$nl+$one),
        ($header+$nl+$one+$nl+$negative),
        ($header+$nl+$one+$nl+$one),
        ($header+$nl+$one.Replace('mft-X-40','mft-X-80')),
        ($header+$nl+$one.Replace('32768 bytes','32769 bytes')),
        ($header+$nl+$one.Replace('X:\FaddaRecoveryFixture','X:\Other')),
        ($header+$nl+$one.Replace('fadda-fragmented-positive.bin |','other.bin |')),
        ($header+$nl+'malformed')
    )
    foreach ($badRowsText in $badRows) {
        $denied=$false
        try {[void](Select-OwnedReviewRows $badRowsText $mock)} catch {$denied=$true}
        if (-not $denied) {throw 'Unqualified fragmented review row accepted'}
    }
    Write-Output "OWNED_FRAGMENT_ROW_CASES=$($badRows.Count+6)"
    $raw=@{starting_vcn=0L;extent_count=2;extents=@(@{next_vcn=1L;lcn=100L},@{next_vcn=8L;lcn=200L})}
    $fragment=Validate-ExtentMap $raw 8L 1000L
    if ($fragment.noncontiguous_breaks -ne 1 -or $fragment.logical_clusters -ne 8) {throw 'Fragmented map not recognized'}
    $contiguous=Validate-ExtentMap @{starting_vcn=0L;extent_count=2;extents=@(@{next_vcn=1L;lcn=100L},@{next_vcn=8L;lcn=101L})} 8L 1000L
    if ($contiguous.noncontiguous_breaks -ne 0) {throw 'Contiguous map mislabeled fragmented'}
    $distinct=Validate-ExtentMap @{starting_vcn=0L;extent_count=1;extents=@(@{next_vcn=16L;lcn=101L})} 16L 1000L
    Assert-SeparateExtentMaps $fragment $distinct
    Assert-SameExtentMap $fragment $fragment
    $denied=$false
    try {Assert-SameExtentMap $fragment $contiguous} catch {$denied=$true}
    if (-not $denied) {throw 'Changed extent map not detected'}
    $denied=$false
    try {Assert-SeparateExtentMaps $fragment $fragment} catch {$denied=$true}
    if (-not $denied) {throw 'Overlapping control extents not detected'}
    $badMaps=@(
        @{starting_vcn=1L;extent_count=2;extents=$raw.extents},
        @{starting_vcn=0L;extent_count=1;extents=$raw.extents},
        @{starting_vcn=0L;extent_count=2;extents=@(@{next_vcn=0L;lcn=100L},@{next_vcn=8L;lcn=200L})},
        @{starting_vcn=0L;extent_count=2;extents=@(@{next_vcn=1L;lcn=-1L},@{next_vcn=8L;lcn=200L})},
        @{starting_vcn=0L;extent_count=2;extents=@(@{next_vcn=3L;lcn=100L},@{next_vcn=8L;lcn=101L})},
        @{starting_vcn=0L;extent_count=2;extents=@(@{next_vcn=1L;lcn=100L},@{next_vcn=9L;lcn=200L})},
        @{starting_vcn=0L;extent_count=2;extents=@(@{next_vcn=1L;lcn=100L},@{next_vcn=8L;lcn=997L})},
        @{starting_vcn=0L;extent_count=1;extents=@(@{next_vcn=7L;lcn=100L})}
    )
    foreach ($bad in $badMaps) {
        $denied=$false
        try {[void](Validate-ExtentMap $bad 8L 1000L)} catch {$denied=$true}
        if (-not $denied) {throw 'Unqualified extent map accepted'}
    }
    Write-Output "OWNED_FRAGMENT_MAP_CASES=$($badMaps.Count+6)"
    $decl=@(Get-FragmentManifest)
    $plan=@{positive=@($decl | Where-Object {$_.expected})[0];negatives=@($decl | Where-Object {-not $_.expected})}
    $out=@{name=$plan.positive.name;size=$plan.positive.size;sha256=$plan.positive.sha256;ordinary_file=$true;inside_bound_output_root=$true;reparse_point=$false}
    if (-not (Measure-FragmentOutput @($out) $plan).oracle_passed) {throw 'Exact fragmented output not accepted'}
    $filler=Get-FragmentBytes $plan.negatives[0].name
    $wrong=[byte[]]::new(32768)
    [Array]::Copy($prefix,0,$wrong,0,4096)
    [Array]::Copy($filler,0,$wrong,4096,28672)
    $wrongHash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($wrong)).ToLowerInvariant()
    if ($wrongHash -ceq $plan.positive.sha256) {throw 'Contiguous wrong-neighbor control not distinct'}
    $bad=$out.Clone();$bad.sha256=$wrongHash
    if ((Measure-FragmentOutput @($bad) $plan).wrong_bytes -ne 1) {throw 'Wrong same-length neighbor bytes not detected'}
    $bad=$out.Clone();$bad.name=$plan.negatives[0].name;$bad.sha256=$plan.negatives[0].sha256
    if ((Measure-FragmentOutput @($bad) $plan).negative_saves -ne 1) {throw 'Negative save not detected'}
    $bad=$out.Clone();$bad.name='unexpected.bin'
    if ((Measure-FragmentOutput @($bad) $plan).unexpected_saves -ne 1) {throw 'Unexpected save not detected'}
    if ((Measure-FragmentOutput @($out,$out) $plan).duplicate_saves -ne 1) {throw 'Duplicate save not detected'}
    if ((Measure-FragmentOutput @() $plan).missing_or_skipped -ne 1) {throw 'Missing save not detected'}
    $bad=$out.Clone();$bad.ordinary_file=$false
    if ((Measure-FragmentOutput @($bad) $plan).invalid_observations -ne 1) {throw 'Invalid save not detected'}
    Write-Output 'OWNED_FRAGMENT_ORACLE_CASES=8'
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
    $env:GITHUB_REF -cne 'refs/heads/dot/fadda-admission-fragmented-quick-review-20261225' -or
    $env:GITHUB_WORKFLOW_REF -cne '6oody/fadda/.github/workflows/admission-fragmented-quick-review.yml@refs/heads/dot/fadda-admission-fragmented-quick-review-20261225' -or
    $env:GITHUB_EVENT_NAME -cne 'push' -or $env:GITHUB_SHA -cnotmatch '^[0-9a-f]{40}$' -or
    $env:GITHUB_WORKFLOW_SHA -cne $env:GITHUB_SHA -or $env:GITHUB_RUN_ID -cnotmatch '^[1-9][0-9]*$' -or
    $env:GITHUB_RUN_ATTEMPT -cnotmatch '^[1-9][0-9]*$' -or $env:SystemDrive -cnotmatch '^[A-Z]:$' -or
    $env:SystemDrive -in @('G:', 'X:')) { throw 'Not the isolated authorized packaged recovery fixture workflow' }
$head = (& git -C (Split-Path -Parent $PSScriptRoot) rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $head -cne $env:GITHUB_SHA) { throw 'Checkout identity mismatch' }
$parent = (& git -C (Split-Path -Parent $PSScriptRoot) rev-parse 'HEAD^' | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $parent -cne '6b6b43610b72e5f04d32a4d008cf22f5c51255d0') {
    throw 'Not the exact verified integrated source parent'
}
$changed=@(& git -C (Split-Path -Parent $PSScriptRoot) diff --name-only HEAD^ HEAD)
if ($LASTEXITCODE -ne 0) {throw 'Cannot verify changed paths'}
$allowed=@('.github/workflows/admission-fragmented-quick-review.yml','docs/wayfinder/admission-fragmented-quick-review.md',
    'windows-fadda/scripts/recovery_owned_fixture_guard.ps1','windows-fadda/scripts/admission_fragmented_quick_review.ps1')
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
$work = $env:RUNNER_TEMP + '\fadda-fragmented-acceptance-' + $nonce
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
function Get-FragmentMap($Root,$Record,[long]$TotalClusters) {
    # Only the positive prefix/full or retained predeclared ordinary synthetic file.
    $declared=@(Get-FragmentManifest | Where-Object {$_.name -ceq $Record.name -and $_.sha256 -ceq $Record.sha256 -and $_.size -eq $Record.size})
    $prefix=($Record.name -ceq 'fadda-fragmented-positive.bin' -and $Record.size -eq 4096L -and $Record.sha256 -ceq 'ee65bd850a77724f7b4dd39da14c77bddb1e24baee9ab780853d408a51612967')
    if ($declared.Count -ne 1 -and -not $prefix) {throw 'Extent query outside exact fixture declarations'}
    $path=$Root.info.FinalPath.TrimEnd('\')+'\'+$Record.name
    $file=[IO.FileStream]::new($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
    try {
        $i=[FaddaOwnedIdentity]::Read($file.SafeFileHandle)
        if ($i.FinalPath -ine $path -or $i.Directory -or $i.Reparse -or $i.Links -ne 1 -or $i.Identity -cne $Record.identity -or $i.Size -ne $Record.size) {throw 'Exact ordinary map file changed'}
        $h=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($file)).ToLowerInvariant()
        if ($h -cne $Record.sha256) {throw 'Extent file bytes changed'}
        return (Read-MapFromVerifiedHandle $file.SafeFileHandle $Record.size $TotalClusters)
    } finally {$file.Dispose()}
}
function Complete-FragmentPositive($Root,$Prefix,[long]$TotalClusters) {
    $declared=@(Get-FragmentManifest | Where-Object {$_.expected})
    if ($declared.Count -ne 1 -or $Prefix.name -cne $declared[0].name -or $Prefix.size -ne 4096 -or
        $Prefix.sha256 -cne 'ee65bd850a77724f7b4dd39da14c77bddb1e24baee9ab780853d408a51612967') {throw 'Unexpected initial exact prefix'}
    $full=Get-FragmentBytes $Prefix.name
    $path=$Root.info.FinalPath.TrimEnd('\')+'\'+$Prefix.name
    $file=[IO.FileStream]::new($path,[IO.FileMode]::Open,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
    try {
        $i=[FaddaOwnedIdentity]::Read($file.SafeFileHandle)
        if ($i.FinalPath -ine $path -or $i.Directory -or $i.Reparse -or $i.Links -ne 1 -or $i.Identity -cne $Prefix.identity -or $i.Size -ne $Prefix.size) {throw 'Initial exact prefix identity changed'}
        $h=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($file)).ToLowerInvariant()
        if ($h -cne $Prefix.sha256) {throw 'Initial prefix content changed'}
        $before=Read-MapFromVerifiedHandle $file.SafeFileHandle $Prefix.size $TotalClusters
        Assert-SameExtentMap $Prefix.map $before
        $file.Position=$Prefix.size
        $file.Write($full,[int]$Prefix.size,($full.Length-[int]$Prefix.size))
        $file.Flush($true)
        $after=[FaddaOwnedIdentity]::Read($file.SafeFileHandle);$file.Position=0
        $hash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($file)).ToLowerInvariant()
        if ($after.Identity -cne $Prefix.identity -or $after.FinalPath -cne $i.FinalPath -or $after.Directory -or $after.Reparse -or
            $after.Links -ne 1 -or $after.Size -ne $declared[0].size -or $hash -cne $declared[0].sha256) {throw 'Final predeclared positive identity/bytes changed'}
        $map=Read-MapFromVerifiedHandle $file.SafeFileHandle $declared[0].size $TotalClusters
        if ($map.extents[0].lcn -ne $Prefix.map.extents[0].lcn) {throw 'Initial cluster relocated during staged ordinary writes'}
        return @{name=$Prefix.name;identity=$Prefix.identity;size=$declared[0].size;sha256=$hash;map=$map}
    } finally {$file.Dispose()}
}
function Remove-OwnedPositive($Root,$Record,[long]$TotalClusters) {
    $declared=@(Get-FragmentManifest | Where-Object {$_.name -ceq $Record.name -and $_.expected})
    if ($declared.Count -ne 1 -or $declared[0].size -ne $Record.size -or $declared[0].sha256 -cne $Record.sha256 -or $Record.map.noncontiguous_breaks -lt 1) {throw 'Refusing deletion outside exact known fragmented positive'}
    $path=$Root.info.FinalPath.TrimEnd('\')+'\'+$Record.name
    $h=[FaddaOwnedIdentity]::OpenOwnedDelete($path);$f=$null
    try {
        $i=[FaddaOwnedIdentity]::Read($h)
        if ($i.FinalPath -ine $path -or $i.Directory -or $i.Reparse -or $i.Links -ne 1 -or $i.Identity -cne $Record.identity -or $i.Size -ne $Record.size) {throw 'Fragmented positive deletion identity not exact'}
        $f=[IO.FileStream]::new($h,[IO.FileAccess]::Read)
        $hash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($f)).ToLowerInvariant()
        if ($hash -cne $Record.sha256) {throw 'Positive deletion hash mismatch'}
        $map=Read-MapFromVerifiedHandle $h $Record.size $TotalClusters
        Assert-SameExtentMap $Record.map $map
        if ($map.noncontiguous_breaks -lt 1) {throw 'Fragmentation no longer verified'}
        [FaddaOwnedIdentity]::DeleteExactOnClose($h)
    } finally {if ($null -ne $f) {$f.Dispose()};$h.Dispose()}
}
function Assert-SourceInventory($Fixture,$Negative,[bool]$Deleted,[long]$TotalClusters) {
    $actual=@([IO.Directory]::EnumerateFileSystemEntries($Fixture.info.FinalPath) | ForEach-Object {[IO.Path]::GetFileName($_)})
    $expected=@((Get-FragmentManifest | Where-Object {-not $Deleted -or -not $_.expected}).name)
    if ($actual.Count -ne $expected.Count) {throw 'Fragment fixture source inventory count differs'}
    foreach ($n in $actual) {if ($n -cnotin $expected) {throw 'Unexpected fragment fixture inventory member'}}
    Read-OwnedSynthetic $Fixture $Negative
    $map=Get-FragmentMap $Fixture $Negative $TotalClusters
    Assert-SameExtentMap $Negative.map $map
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
function Get-IndependentOutputInventory($Fixture) {
    $records=@()
    foreach ($path in @([IO.Directory]::EnumerateFileSystemEntries($Fixture.info.FinalPath))) {
        $name=[IO.Path]::GetFileName($path)
        $meta=$null
        try {
            $meta=Open-OwnedMetadata $path $false
            $f=[IO.FileStream]::new($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
            try {
                $i=[FaddaOwnedIdentity]::Read($f.SafeFileHandle)
                $exact=$Fixture.info.FinalPath.TrimEnd('\')+'\'+$name
                if ($i.FinalPath -ine $exact -or $i.Identity -cne $meta.info.Identity -or $i.Directory -or $i.Reparse -or $i.Links -ne 1) {throw 'Output not an ordinary exact bound leaf'}
                $hash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($f)).ToLowerInvariant()
                $records+=@{name=$name;ordinary_file=$true;inside_bound_output_root=$true;reparse_point=$false;size=[long]$i.Size;sha256=$hash}
            } finally {$f.Dispose()}
        } catch {
            # Never follow a reparse point or read an unbound object. Mark it invalid.
            $records+=@{name=$name;ordinary_file=$null;inside_bound_output_root=$null;reparse_point=$null;size=$null;sha256=$null}
        } finally {if ($null -ne $meta) {$meta.handle.Dispose()}}
    }
    return ,$records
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
function Invoke-ReviewedCli($Binary,[string]$Action,$Row,$Pair,$SourceRoot,$OutputRoot,$SourceFixture,$OutputFixture) {
    Assert-BinaryUnchanged $Binary
    Assert-BoundRoots $Pair $SourceRoot $OutputRoot $SourceFixture $OutputFixture
    $info=[Diagnostics.ProcessStartInfo]::new()
    $info.FileName=$Binary.path;$info.UseShellExecute=$false
    $info.RedirectStandardOutput=$true;$info.RedirectStandardError=$true
    $info.StandardOutputEncoding=[Text.UTF8Encoding]::new($false,$true)
    $info.StandardErrorEncoding=[Text.UTF8Encoding]::new($false,$true)
    $info.WorkingDirectory=$work;$info.CreateNoWindow=$true
    if ($Action -ceq 'review' -and $null -eq $Row) {
        foreach ($arg in @('--undelete-quick','X')) {$info.ArgumentList.Add($arg)}
    } elseif ($Action -ceq 'save' -and $null -ne $Row -and $Row.id -cmatch '^mft-X-[0-9]+$' -and $Row.status -ceq 'recoverable' -and
        $report.fragmentation_proven -eq $true -and $Row.id -ceq $positiveId -and $Row.name -ceq $positive.name -and
        $Row.path -ceq ('X:\FaddaRecoveryFixture\'+$positive.name) -and $Row.size -eq $positive.size) {
        foreach ($arg in @('--undelete-recover','X',$Row.id,'G:\FaddaRecoveryOutput')) {$info.ArgumentList.Add($arg)}
    } else {throw 'Unreviewed action or row'}
    $p=[Diagnostics.Process]::new()
    try {
        $p.StartInfo=$info
        if (-not $p.Start()) {throw 'Candidate process not launched'}
        $report.product_launched=$true
        $out=$p.StandardOutput.ReadToEndAsync();$err=$p.StandardError.ReadToEndAsync()
        if (-not $p.WaitForExit(120000)) {$p.Kill();$p.WaitForExit();throw 'Scoped CLI timeout'}
        return @{stdout=$out.GetAwaiter().GetResult();stderr=$err.GetAwaiter().GetResult();exit=$p.ExitCode}
    } finally {$p.Dispose()}
}

$report = [ordered]@{
    commit_sha = $head; run_id = $env:GITHUB_RUN_ID; run_attempt = $env:GITHUB_RUN_ATTEMPT
    nonce = $nonce; system_drive = $env:SystemDrive; runner_environment = $RunnerEnvironment
    scope = 'one verified fragmented nonresident NTFS Quick synthetic fixture; no other source/output'
    integrated_source_sha = $parent; fixture_deletion_performed = $false; raw_review_attempted = $false; save_attempts = 0; product_launch_attempted = $false; product_launched = $false; deleted_positives = @(); scanned_rows = $null; selected = @(); skips = @(); oracle = $null; fragmentation_proven = $false; retained_negative_preserved = $false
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
    $report.phase='bind-owned-geometry-before-fragment-construction'
    $pair=Assert-OwnedPair $source.volume $output.volume $source $output $false
    $report.pair_rechecks++
    Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
    $geo=Get-BoundSourceGeometry $sourceRoot $pair.source
    $report.source_geometry=$geo
    $markerBytes=[Text.Encoding]::ASCII.GetBytes($nonce)
    $sourceMarker=Write-OwnedSynthetic $sourceRoot 'fadda-owner.txt' $markerBytes
    $outputMarker=Write-OwnedSynthetic $outputRoot 'fadda-owner.txt' $markerBytes
    $manifest=@(Get-FragmentManifest)
    $declaredPositive=@($manifest | Where-Object {$_.expected})
    $declaredNegative=@($manifest | Where-Object {-not $_.expected})
    if ($declaredPositive.Count -ne 1 -or $declaredNegative.Count -ne 1) {throw 'Expected 1+1 manifest'}
    $report.phase='write-and-close-exact-positive-prefix'
    $pair=Assert-OwnedPair $source.volume $output.volume $source $output $false
    $report.pair_rechecks++
    Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
    $bytes=Get-FragmentBytes $declaredPositive[0].name
    $prefix=Write-OwnedSynthetic $sourceFixture $declaredPositive[0].name ([byte[]]($bytes[0..4095]))
    if ($prefix.size -ne 4096 -or $prefix.sha256 -cne 'ee65bd850a77724f7b4dd39da14c77bddb1e24baee9ab780853d408a51612967') {throw 'Fixed prefix mismatch'}
    $prefix.map=Get-FragmentMap $sourceFixture $prefix $geo.total_clusters
    if ($prefix.map.logical_clusters -ne 1 -or $prefix.map.extent_count -ne 1) {throw 'Not a one-cluster initial prefix'}
    $report.initial_prefix=$prefix
    $report.phase='write-and-close-exact-retained-filler-control'
    $pair=Assert-OwnedPair $source.volume $output.volume $source $output $false
    $report.pair_rechecks++
    Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
    $negative=Write-OwnedSynthetic $sourceFixture $declaredNegative[0].name (Get-FragmentBytes $declaredNegative[0].name)
    if ($negative.size -ne $declaredNegative[0].size -or $negative.sha256 -cne $declaredNegative[0].sha256) {throw 'Retained filler hash mismatch'}
    $negative.map=Get-FragmentMap $sourceFixture $negative $geo.total_clusters
    Assert-SeparateExtentMaps $prefix.map $negative.map
    $report.retained_before_append=$negative
    $report.phase='append-fixed-remaining-positive-bytes'
    $pair=Assert-OwnedPair $source.volume $output.volume $source $output $false
    $report.pair_rechecks++
    Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
    $positive=Complete-FragmentPositive $sourceFixture $prefix $geo.total_clusters
    $report.synthetic_files=@($positive,$negative)
    $report.phase='prove-complete-fragmentation-or-stop-before-deletion'
    $pair=Assert-OwnedPair $source.volume $output.volume $source $output $false
    $report.pair_rechecks++
    Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
    $map=Get-FragmentMap $sourceFixture $positive $geo.total_clusters
    Assert-SameExtentMap $positive.map $map
    Assert-SourceInventory $sourceFixture $negative $false $geo.total_clusters
    Assert-SeparateExtentMaps $positive.map $negative.map
    if ($positive.map.noncontiguous_breaks -lt 1 -or $positive.map.extent_count -lt 2) {throw 'Natural allocation did not produce proven fragmentation; no deletion/recovery'}
    $report.fragmentation_proven=$true
    $positiveId=Get-ExpectedMftId $positive
    $report.predeclared_positive_id=$positiveId
    $report.predeclared_negative_id=Get-ExpectedMftId $negative
    $written=@($positive,$negative)
    $plan=@{positive=$positive;negatives=@($negative)}
    # Complete extent/name/digest receipt emitted before deletion or raw scan.
    Write-Output 'FRAGMENTED_QUICK_PREDECLARED_PLAN'
    [ordered]@{id=$positiveId;positive=$positive;negative=$negative;geometry=$geo} | ConvertTo-Json -Depth 8 -Compress | Write-Output
    $report.phase='delete-exact-proven-fragmented-positive-only'
    $pair=Assert-OwnedPair $source.volume $output.volume $source $output $false
    $report.pair_rechecks++
    Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
    Remove-OwnedPositive $sourceFixture $positive $geo.total_clusters
    $report.deleted_positives+= $positive.name
    Assert-SourceInventory $sourceFixture $negative $true $geo.total_clusters
    $report.fixture_deletion_performed=$true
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
    Read-OwnedSynthetic $sourceRoot $sourceMarker
    Read-OwnedSynthetic $outputRoot $outputMarker
    Assert-SourceInventory $sourceFixture $negative $true $geo.total_clusters
    if (@([IO.Directory]::EnumerateFileSystemEntries($outputFixture.info.FinalPath)).Count -ne 0) {throw 'Output not initially empty'}
    $report.source=$pair.source;$report.output=$pair.output
    $report.source_root_id=$sourceRootId;$report.output_root_id=$outputRootId
    $report.source_fixture_id=$sourceFixtureId;$report.output_fixture_id=$outputFixtureId
    $report.source_read_only_attachment_requested=$true;$report.source_disk_read_only_observed=$true
    $report.synthetic_files=$written;$report.source_marker_readback=$true;$report.output_marker_readback=$true;$report.retained_negative_preserved=$true
    $report.phase='quick-review-exact-X'
    $report.raw_review_attempted=$true;$report.product_launch_attempted=$true
    try {$quick=Invoke-ReviewedCli $binary 'review' $null $pair $sourceRoot $outputRoot $sourceFixture $outputFixture}
    finally {
        $pair=Assert-OwnedPair $source.volume $output.volume $source $output $true
        $report.pair_rechecks++
        Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
        Assert-BinaryUnchanged $binary
        Assert-SourceInventory $sourceFixture $negative $true $geo.total_clusters
        Read-OwnedSynthetic $sourceRoot $sourceMarker;Read-OwnedSynthetic $outputRoot $outputMarker
        $inventory=Get-IndependentOutputInventory $outputFixture
        $report.output_inventory=$inventory
        $report.oracle=Measure-FragmentOutput $inventory $plan
        if ($inventory.Count -ne 0) {throw 'Read-only review wrote output'}
    }
    if ($quick.exit -ne 0 -or $quick.stderr -ne '') {throw 'Quick CLI returned failure or diagnostic'}
    $review=Select-OwnedReviewRows $quick.stdout $written
    $report.scanned_rows=$review.row_count;$report.selected=$review.selected;$report.skips=$review.skips
    if (@([IO.Directory]::EnumerateFileSystemEntries($outputFixture.info.FinalPath)).Count -ne 0) {throw 'Read-only review wrote output'}
    foreach ($row in $review.selected) {
        $report.phase='save-one-exact-reviewed-row'
        $pair=Assert-OwnedPair $source.volume $output.volume $source $output $true
        $report.pair_rechecks++
        Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
        Assert-SourceInventory $sourceFixture $negative $true $geo.total_clusters
        $report.save_attempts++
        try {$save=Invoke-ReviewedCli $binary 'save' $row $pair $sourceRoot $outputRoot $sourceFixture $outputFixture}
        finally {
            $pair=Assert-OwnedPair $source.volume $output.volume $source $output $true
            $report.pair_rechecks++
            Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
            Assert-BinaryUnchanged $binary
            Assert-SourceInventory $sourceFixture $negative $true $geo.total_clusters
            Read-OwnedSynthetic $sourceRoot $sourceMarker;Read-OwnedSynthetic $outputRoot $outputMarker
            $inventory=Get-IndependentOutputInventory $outputFixture
            $report.output_inventory=$inventory
            $report.oracle=Measure-FragmentOutput $inventory $plan
            if ($report.oracle.disallowed_saves -ne 0) {throw 'Wrong/negative/unexpected/invalid save; stop immediately'}
        }
        $expect=@(Get-FragmentManifest | Where-Object {$_.name -ceq $row.name -and $_.expected})
        $saved=@($inventory | Where-Object {$_.name -ceq $row.name})
        if ($expect.Count -ne 1 -or $save.exit -ne 0 -or $save.stderr -ne '' -or $saved.Count -ne 1) {throw 'Exact reviewed save not independently observed'}
        $expectedReceipt='OK: G:\FaddaRecoveryOutput\'+$row.name+' | '+$expect[0].size+' bytes | sha256='+$expect[0].sha256
        if ($save.stdout.TrimEnd([char]13,[char]10) -cne $expectedReceipt) {throw 'CLI receipt mismatches independently verified output'}
    }
    $final=Assert-OwnedPair $source.volume $output.volume $source $output $true
    $report.pair_rechecks++
    Assert-BoundRoots $final $sourceRoot $outputRoot $sourceFixture $outputFixture
    Assert-BinaryUnchanged $binary
    Assert-SourceInventory $sourceFixture $negative $true $geo.total_clusters
    Read-OwnedSynthetic $sourceRoot $sourceMarker;Read-OwnedSynthetic $outputRoot $outputMarker
    $inventory=Get-IndependentOutputInventory $outputFixture
    $report.output_inventory=$inventory
    $report.oracle=Measure-FragmentOutput $inventory $plan
    if (-not $report.oracle.oracle_passed -or $report.save_attempts -ne 1 -or $report.skips.Count -ne 0) {throw 'Owned fixture did not recover proven fragmented positive exactly'}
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
Write-Output 'OWNED_FRAGMENTED_QUICK_ACCEPTANCE_PASS'
