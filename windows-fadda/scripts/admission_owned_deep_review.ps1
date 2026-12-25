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


function Get-DeepFixtureManifest {
    @(
        @{name='fadda-deep-positive.png';kind='positive';size=1820L;sha256='dcef7a00d06baac8b81bc3c317abf3484d25b68786c9727344d3ea813436a630';base64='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'}
        @{name='fadda-deep-allocated-control.png';kind='allocated-negative';size=1820L;sha256='c616640a177f3f0d33cd4c3e4267d5a5f168d348710df4cf0984560cc5c01bf1';base64='iVBORw0KGgoAAAANSUhEUgAAABgAAAAYCAIAAABvFaqvAAAG40lEQVR4AQHYBif5ADWfCUC+DEvdD1b8EmEbFWw6GHdZG4J4Ho2XIZi2JKPVJ670KrkTLcQyMM9RM9pwNuWPOfCuPPvNPwbsQhELRRwqSCdJSzJoTgBIpiBTxSNe5CZpAyl0Iix/QS+KYDKVfzWgnjirvTu23D7B+0HMGkTXOUfiWErtd034llADtVMO1FYZ81kkElwvMV86UGJFb2UAW603Zsw6ces9fApAhylDkkhGnWdJqIZMs6VPvsRSyeNV1AJY3yFb6kBe9V9hAH5kC51nFrxqIdttLPpwNxlzQjh2TVd5WHZ8AG60TnnTUYTyVI8RV5owWqVPXbBuYLuNY8asZtHLadzqbOcJb/Iocv1HdQhmeBOFex6kfinDgTTihD8Bh0ogilU/jWBekGt9kwCBu2WM2miX+WuiGG6tN3G4VnTDdXfOlHrZs33k0oDv8YP6EIYFL4kQTowbbY8mjJIxq5U8yphH6ZtSCJ5dJ6FoRqRzZad+hKoAlMJ8n+F/qgCCtR+FwD6Iy12L1nyO4ZuR7LqU99mXAviaDRedGDagI1WjLnSmOZOpRLKsT9GvWvCyZQ+1cC64e027hmy+kYvBAKfJk7Lolr0HmcgmnNNFn95koumDpfSiqP/BqwrgrhX/sSAetCs9tzZcukF7vUyawFe5w2LYxm33yXgWzIM1z45U0plz1aSS2AC60KrF763QDrDbLbPmTLbxa7n8irwHqb8SyMId58UoBsgzJcs+RM5JY9FUgtRfoddqwNp1392A/uCLHeOWPOahW+mseuy3me8AzdfB2PbE4xXH7jTK+VPNBHLQD5HTGrDWJc/ZMO7cOw3fRiziUUvlXGroZ4nrcqjufcfxiOb0kwX3niT6qUP9tGIAv4EDyqAGAODe2Ov92/Yc3gE74Qxa5Bd55yKY6i237TjW8EP1804U9lkz+WRS/G9x/3qQAoWvBZDOCJvtC6YMDrErEbxKFMdpF9KIGt2nHQDz5e/+BPIJI/UUQvgfYfsqgP41nwFAvgRL3QdW/AphGw1sOhB3WROCeBaNlxmYthyj1R+u9CK5EyXEMijPUSvacC7ljzHwrjQABuwGEQsJHCoMJ0kPMmgSPYcVSKYYU8UbXuQeaQMhdCIkf0EnimAqlX8toJ4wq70zttw2wfs5zBo81zk/4lhC7XdF+JZIA7VLABnzHSQSIC8xIzpQJkVvKVCOLFutL2bMMnHrNXwKOIcpO5JIPp1nQaiGRLOlR77ESsnjTdQCUN8hU+pAVvVfWQB+XAudXxa8YgAs+jQ3GTdCODpNVz1YdkBjlUNutEZ500mE8kyPEU+aMFKlT1Wwbli7jVvGrF7Ry2Hc6mTnCWfyKGr9R20IZnAThXMepHYpw3kAPwFLSiBOVT9RYF5Ua31XdpxagbtdjNpgl/ljohhmrTdpuFZsw3VvzpRy2bN15NJ47/F7+hB+BS+BEE6EG22HJoyKMauNPMqQAFIIYl0nZWhGaHNla36EbomjcZTCdJ/hd6oAerUffcA+gMtdg9Z8huGbiey6jPfZjwL4kg0XlRg2mCNVmy50njmToUSypE/RpwBlD3lwLnx7TX+GbIKRi4WcqoinyYuy6I69B5HIJpTTRZfeZJrpg530oqD/waMK4KYV/6kgHqwrPa82XLJBe7VMmrhXubti2L4AeBaQgzWTjlSWmXOZpJKcr7GfutCixe+l0A6o2y2r5kyu8Wux/Iq0B6m3Esi6Hee9KAbAMyXDPkTGSWPJVILMX6HPasDSdd/VAIsdp5Y8qqFbrax6sLeZs8K4ts3Xudj2vOMVv+40wvlTxQRyyA+RyxqwziXP0TDu1DsN10Ys2lFL3Vxq4GeJ43Ko5n3H6Yjm7ACeJL6pQ8G0YsS/gcfKoMrVv83g3tDr/dP2HNYBO9kMWtwXed8imOItt+U41uhD9etOFO5ZM/FkUvRvcfd6kPqFr/2QzgCb7QMAsSvVvErYx2nb0oje3afh6Mbk8+Xn/gTqCSPtFELwH2HzKoD2NZ/5QL78S93/VvwCYRsFbDoId1kLgngOjZcRmLYUo9UXrvQaAMQy7M9R79pw8uWP9fCu+PvN+wbs/hELARwqBCdJBzJoCj2HDUimEFPFE17kFmkDGXQiHH9BH4pgIpV/JaCeKKu9K7bcLsH7MQDXOQPiWAbtdwn4lgwDtQ8O1BIZ8xUkEhgvMRs6UB5FbyFQjiRbrSdmzCpx6y18CjCHKTOSSDadZzmohjyzpT++xELJ40XUAkgA6kAa9V8dAH4gC50jFrwmIdspLPosNxkvQjgyTVc1WHY4Y5U7brQ+edNBhPJEjxFHmjBKpU9NsG5Qu41TxqxW0ctZ3Opc5wlftr5Nrnw3qR4AAAAASUVORK5CYII='}
        @{name='fadda-deep-deleted-control.bin';kind='deleted-negative';size=1820L;sha256='c6a188f06c2979727b499b663c123932b86d3e72cc525281b3a9e39d6ba6267f';base64='RkFEREEtREVFUC1OT05TSUdOQVRVUkUtU1lOVEhFVElDLU9OTEZBRERBLURFRVAtTk9OU0lHTkFUVVJFLVNZTlRIRVRJQy1PTkxGQUREQS1ERUVQLU5PTlNJR05BVFVSRS1TWU5USEVUSUMtT05MRkFEREEtREVFUC1OT05TSUdOQVRVUkUtU1lOVEhFVElDLU9OTEZBRERBLURFRVAtTk9OU0lHTkFUVVJFLVNZTlRIRVRJQy1PTkxGQUREQS1ERUVQLU5PTlNJR05BVFVSRS1TWU5USEVUSUMtT05MRkFEREEtREVFUC1OT05TSUdOQVRVUkUtU1lOVEhFVElDLU9OTEZBRERBLURFRVAtTk9OU0lHTkFUVVJFLVNZTlRIRVRJQy1PTkxGQUREQS1ERUVQLU5PTlNJR05BVFVSRS1TWU5USEVUSUMtT05MRkFEREEtREVFUC1OT05TSUdOQVRVUkUtU1lOVEhFVElDLU9OTEZBRERBLURFRVAtTk9OU0lHTkFUVVJFLVNZTlRIRVRJQy1PTkxGQUREQS1ERUVQLU5PTlNJR05BVFVSRS1TWU5USEVUSUMtT05MRkFEREEtREVFUC1OT05TSUdOQVRVUkUtU1lOVEhFVElDLU9OTEZBRERBLURFRVAtTk9OU0lHTkFUVVJFLVNZTlRIRVRJQy1PTkxGQUREQS1ERUVQLU5PTlNJR05BVFVSRS1TWU5USEVUSUMtT05MRkFEREEtREVFUC1OT05TSUdOQVRVUkUtU1lOVEhFVElDLU9OTEZBRERBLURFRVAtTk9OU0lHTkFUVVJFLVNZTlRIRVRJQy1PTkxGQUREQS1ERUVQLU5PTlNJR05BVFVSRS1TWU5USEVUSUMtT05MRkFEREEtREVFUC1OT05TSUdOQVRVUkUtU1lOVEhFVElDLU9OTEZBRERBLURFRVAtTk9OU0lHTkFUVVJFLVNZTlRIRVRJQy1PTkxGQUREQS1ERUVQLU5PTlNJR05BVFVSRS1TWU5USEVUSUMtT05MRkFEREEtREVFUC1OT05TSUdOQVRVUkUtU1lOVEhFVElDLU9OTEZBRERBLURFRVAtTk9OU0lHTkFUVVJFLVNZTlRIRVRJQy1PTkxGQUREQS1ERUVQLU5PTlNJR05BVFVSRS1TWU5USEVUSUMtT05MRkFEREEtREVFUC1OT05TSUdOQVRVUkUtU1lOVEhFVElDLU9OTEZBRERBLURFRVAtTk9OU0lHTkFUVVJFLVNZTlRIRVRJQy1PTkxGQUREQS1ERUVQLU5PTlNJR05BVFVSRS1TWU5USEVUSUMtT05MRkFEREEtREVFUC1OT05TSUdOQVRVUkUtU1lOVEhFVElDLU9OTEZBRERBLURFRVAtTk9OU0lHTkFUVVJFLVNZTlRIRVRJQy1PTkxGQUREQS1ERUVQLU5PTlNJR05BVFVSRS1TWU5USEVUSUMtT05MRkFEREEtREVFUC1OT05TSUdOQVRVUkUtU1lOVEhFVElDLU9OTEZBRERBLURFRVAtTk9OU0lHTkFUVVJFLVNZTlRIRVRJQy1PTkxGQUREQS1ERUVQLU5PTlNJR05BVFVSRS1TWU5USEVUSUMtT05MRkFEREEtREVFUC1OT05TSUdOQVRVUkUtU1lOVEhFVElDLU9OTEZBRERBLURFRVAtTk9OU0lHTkFUVVJFLVNZTlRIRVRJQy1PTkxGQUREQS1ERUVQLU5PTlNJR05BVFVSRS1TWU5USEVUSUMtT05MRkFEREEtREVFUC1OT05TSUdOQVRVUkUtU1lOVEhFVElDLU9OTEZBRERBLURFRVAtTk9OU0lHTkFUVVJFLVNZTlRIRVRJQy1PTkxGQUREQS1ERUVQLU5PTlNJR05BVFVSRS1TWU5USEVUSUMtT05MRkFEREEtREVFUC1OT05TSUdOQVRVUkUtU1lOVEhFVElDLU9OTEZBRERBLURFRVAtTk9OU0lHTkFUVVJFLVNZTlRIRVRJQy1PTkxGQUREQS1ERUVQLU5PTlNJR05BVFVSRS1TWU5USEVUSUMtT05MRkFEREEtREVFUC1OT05TSUdOQVRVUkUtU1lOVEhFVElDLU9OTEZBRERBLURFRVAtTk9OU0lHTkFUVVJFLVNZTlRIRVRJQy1PTkxGQUREQS1ERUVQLU5PTlNJR05BVFVSRS1TWU5USEVUSUMtT05MRkFEREEtREVFUC1OT05TSUdOQVRVUkUtU1lOVEhFVElDLU9OTEZBRERBLURFRVAtTk9OU0lHTkFUVVJFLVNZTlRIRVRJQy1PTkxGQUREQS1ERUVQLU5PTlNJR05BVFVSRS1TWU5USEVUSUMtT05MRkFEREEtREVFUC1OT05TSUdOQVRVUkUtU1lOVEhFVElDLU9OTEZBRERBLUQ='}
    )
}
function Get-DeepBytes([string]$Name) {
    $m=@(Get-DeepFixtureManifest | Where-Object {$_.name -ceq $Name})
    if ($m.Count -ne 1) {throw 'Not a declared Deep fixture member'}
    return ,([Convert]::FromBase64String($m[0].base64))
}
function Assert-DeepExtent($Evidence,[long]$TotalClusters) {
    Assert-RecoveryInteger $Evidence 'extent_count' 1
    Assert-RecoveryInteger $Evidence 'starting_vcn' 0
    Assert-RecoveryInteger $Evidence 'next_vcn' 1
    if (($Evidence.lcn -isnot [long] -and $Evidence.lcn -isnot [int]) -or $Evidence.lcn -lt 1 -or
        $TotalClusters -lt 1 -or $TotalClusters -gt 65536 -or $Evidence.lcn -ge $TotalClusters) {
        throw 'Extent cannot establish exactly one bounded allocated cluster'
    }
}
function Get-DeepPlan([object[]]$Written,[long]$TotalClusters) {
    $seen=[Collections.Generic.HashSet[long]]::new()
    $rows=@()
    foreach ($m in Get-DeepFixtureManifest) {
        $record=@($Written | Where-Object {$_.name -ceq $m.name})
        if ($record.Count -ne 1 -or $record[0].size -ne $m.size -or $record[0].sha256 -cne $m.sha256) {throw 'Not exact fixed fixture record'}
        Assert-DeepExtent $record[0].extent $TotalClusters
        $lcn=[long]$record[0].extent.lcn
        if (-not $seen.Add($lcn)) {throw 'Synthetic extents overlap'}
        $id='carve-X-'+$lcn.ToString([Globalization.CultureInfo]::InvariantCulture)
        $name='carved_cluster_'+$lcn.ToString('D8',[Globalization.CultureInfo]::InvariantCulture)+'.png'
        $rows+=@{id=$id;lcn=$lcn;name=$name;source_name=$m.name;kind=$m.kind;size=$m.size;sha256=$m.sha256;extension='png'}
    }
    if ($Written.Count -ne 3 -or $rows.Count -ne 3) {throw 'Expected exact one positive and two negatives'}
    $max=[long](($rows | ForEach-Object {$_.lcn} | Measure-Object -Maximum).Maximum)
    $horizon=$max+1L
    if ($horizon -gt $TotalClusters -or $horizon -gt 65536) {throw 'Scan exceeds proven fixture horizon'}
    return @{positive=@($rows | Where-Object {$_.kind -ceq 'positive'})[0]; negatives=@($rows | Where-Object {$_.kind -cne 'positive'}); horizon=$horizon}
}
function Select-DeepRow([string]$Stdout,$Plan) {
    $lines=@($Stdout -split '\r?\n' | Where-Object {$_ -ne ''})
    if ($lines.Count -eq 0) {throw 'Missing Deep scan header'}
    $header=[regex]::Match($lines[0],'^UNDELETE DEEP \(X:\): carved=([0-9]+) clusters_scanned=([0-9]+) \([0-9]+ ms\)$')
    if (-not $header.Success -or [long]$header.Groups[2].Value -ne $Plan.horizon -or [long]$header.Groups[1].Value -ne ($lines.Count-1)) {
        throw 'Unknown or incomplete bounded X Deep scan'
    }
    $rows=@();$ids=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($line in @($lines | Select-Object -Skip 1)) {
        $m=[regex]::Match($line,'^  (carve-X-[0-9]+) \| ([a-z0-9]+) \| ([0-9]+) bytes \| (carved_cluster_[0-9]+\.[a-z0-9]+)$')
        if (-not $m.Success -or -not $ids.Add($m.Groups[1].Value)) {throw 'Malformed or duplicate Deep row'}
        $rows+=@{id=$m.Groups[1].Value;extension=$m.Groups[2].Value;size=[long]$m.Groups[3].Value;name=$m.Groups[4].Value}
    }
    foreach ($negative in $Plan.negatives) {
        if (@($rows | Where-Object {$_.id -ceq $negative.id -or $_.name -ceq $negative.name}).Count -ne 0) {throw 'Negative control LCN appeared in Deep results'}
    }
    $p=$Plan.positive
    $matches=@($rows | Where-Object {$_.id -ceq $p.id -or $_.name -ceq $p.name})
    if ($matches.Count -eq 0) {return @{selected=@();skips=@(@{name=$p.source_name;reason='known-LCN-not-found'});row_count=$rows.Count;ignored_unknown=$rows.Count}}
    if ($matches.Count -ne 1 -or $matches[0].id -cne $p.id -or $matches[0].name -cne $p.name -or
        $matches[0].extension -cne 'png' -or $matches[0].size -ne $p.size) {throw 'Known Deep row did not match predeclared LCN/name/type/length'}
    return @{selected=@($matches[0]);skips=@();row_count=$rows.Count;ignored_unknown=($rows.Count-1)}
}
function Measure-DeepOutput([object[]]$Outputs,$Plan) {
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
    $mock=@();$lcn=100L;$nl=[Environment]::NewLine
    foreach ($m in Get-DeepFixtureManifest) {
        $b=Get-DeepBytes $m.name
        $hash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($b)).ToLowerInvariant()
        if ($b.Length -ne $m.size -or $hash -cne $m.sha256) {throw 'Fixed Deep synthetic bytes/hash differ'}
        $mock+=@{name=$m.name;size=$m.size;sha256=$m.sha256;extent=@{extent_count=1;starting_vcn=0L;next_vcn=1L;lcn=$lcn}}
        $lcn++
    }
    $plan=Get-DeepPlan $mock 4096L
    if ($plan.horizon -ne 103 -or $plan.positive.id -cne 'carve-X-100') {throw 'Wrong expected extent-derived ID/horizon'}
    $header='UNDELETE DEEP (X:): carved=1 clusters_scanned=103 (1 ms)'
    $one='  carve-X-100 | png | 1820 bytes | carved_cluster_00000100.png'
    $allocated='  carve-X-101 | png | 1820 bytes | carved_cluster_00000101.png'
    $deleted='  carve-X-102 | png | 1820 bytes | carved_cluster_00000102.png'
    $ok=Select-DeepRow ($header+$nl+$one) $plan
    if ($ok.selected.Count -ne 1 -or $ok.skips.Count -ne 0) {throw 'Exact positive not selected'}
    $missing=Select-DeepRow ($header.Replace('carved=1','carved=0')) $plan
    if ($missing.selected.Count -ne 0 -or $missing.skips.Count -ne 1) {throw 'Missing known LCN not skipped'}
    $unknown=Select-DeepRow ($header+$nl+$one.Replace('100','99')) $plan
    if ($unknown.selected.Count -ne 0 -or $unknown.ignored_unknown -ne 1) {throw 'Unknown row selected'}
    $badRows=@(
        ($header.Replace('X:','C:')+$nl+$one),
        ($header.Replace('103','102')+$nl+$one),
        ($header.Replace('carved=1','carved=2')+$nl+$one+$nl+$allocated),
        ($header.Replace('carved=1','carved=2')+$nl+$one+$nl+$deleted),
        ($header.Replace('carved=1','carved=2')+$nl+$one+$nl+$one),
        ($header+$nl+$one.Replace('1820','1821')),
        ($header+$nl+$one.Replace('| png |','| jpg |')),
        ($header+$nl+$one.Replace('00000100.png','00000999.png')),
        ($header+$nl+'malformed')
    )
    foreach ($badRowsText in $badRows) {
        $denied=$false
        try {[void](Select-DeepRow $badRowsText $plan)} catch {$denied=$true}
        if (-not $denied) {throw 'Invalid or negative Deep row accepted'}
    }
    $extentCases=@(@{field='extent_count';value=2},@{field='starting_vcn';value=1L},@{field='next_vcn';value=2L},
        @{field='lcn';value=-1L},@{field='lcn';value=4096L},@{field='lcn';value='100'})
    foreach ($case in $extentCases) {
        $bad=$mock[0].extent.Clone();$bad[$case.field]=$case.value;$denied=$false
        try {Assert-DeepExtent $bad 4096L} catch {$denied=$true}
        if (-not $denied) {throw 'Unqualified single-cluster extent accepted'}
    }
    $out=@{name=$plan.positive.name;size=1820L;sha256=$plan.positive.sha256;ordinary_file=$true;inside_bound_output_root=$true;reparse_point=$false}
    if (-not (Measure-DeepOutput @($out) $plan).oracle_passed) {throw 'Exact output not accepted'}
    $bad=$out.Clone();$bad.sha256=('0'*64)
    if ((Measure-DeepOutput @($bad) $plan).wrong_bytes -ne 1) {throw 'Wrong content not detected'}
    $bad=$out.Clone();$bad.name=$plan.negatives[0].name;$bad.sha256=$plan.negatives[0].sha256
    if ((Measure-DeepOutput @($bad) $plan).negative_saves -ne 1) {throw 'Negative save not detected'}
    $bad=$out.Clone();$bad.name='unexpected.png'
    if ((Measure-DeepOutput @($bad) $plan).unexpected_saves -ne 1) {throw 'Unexpected save not detected'}
    if ((Measure-DeepOutput @($out,$out) $plan).duplicate_saves -ne 1) {throw 'Duplicate not detected'}
    if ((Measure-DeepOutput @() $plan).missing_or_skipped -ne 1) {throw 'Missing save not detected'}
    Write-Output "OWNED_DEEP_FIXTURE_CASES=$($badRows.Count+$extentCases.Count+13)"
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
    $env:GITHUB_REF -cne 'refs/heads/dot/fadda-admission-owned-deep-review-20261225' -or
    $env:GITHUB_WORKFLOW_REF -cne '6oody/fadda/.github/workflows/admission-owned-deep-review.yml@refs/heads/dot/fadda-admission-owned-deep-review-20261225' -or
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
$allowed=@('.github/workflows/admission-owned-deep-review.yml','docs/wayfinder/admission-owned-deep-review.md',
    'windows-fadda/scripts/recovery_owned_fixture_guard.ps1','windows-fadda/scripts/admission_owned_deep_review.ps1')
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
$work = $env:RUNNER_TEMP + '\fadda-deep-acceptance-' + $nonce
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
    static extern bool DeviceIoControl(SafeFileHandle h, uint code, ref long input, uint inSize, [Out] byte[] output, uint outSize, out uint returned, IntPtr overlapped);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true, ExactSpelling=true)]
    static extern bool GetDiskFreeSpaceW(string root, out uint spc, out uint bps, out uint free, out uint total);
    public sealed class ExtentResult {
        public int Count; public long StartingVcn,NextVcn,Lcn;
    }
    public static ExtentResult OneAllocatedFileExtent(SafeFileHandle verifiedOrdinaryFile) {
        // FSCTL_GET_RETRIEVAL_POINTERS on a known ordinary synthetic FILE handle only.
        // One VCN0 extent; insufficient buffer/more-data/resident/sparse/error -> refuse.
        long starting=0; byte[] output=new byte[32]; uint returned;
        if(!DeviceIoControl(verifiedOrdinaryFile,0x00090073,ref starting,8,output,32,out returned,IntPtr.Zero))
            throw new Win32Exception(Marshal.GetLastWin32Error());
        if(returned!=32) throw new InvalidOperationException("Not exactly one retrieval extent receipt");
        return new ExtentResult{Count=BitConverter.ToInt32(output,0),StartingVcn=BitConverter.ToInt64(output,8),
            NextVcn=BitConverter.ToInt64(output,16),Lcn=BitConverter.ToInt64(output,24)};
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
function Read-ExtentFromVerifiedHandle($Handle,[long]$TotalClusters) {
    $e=[FaddaOwnedIdentity]::OneAllocatedFileExtent($Handle)
    $receipt=@{extent_count=[int]$e.Count;starting_vcn=[long]$e.StartingVcn;next_vcn=[long]$e.NextVcn;lcn=[long]$e.Lcn}
    Assert-DeepExtent $receipt $TotalClusters
    return $receipt
}
function Get-DeepExtent($Root,$Record,[long]$TotalClusters) {
    $m=@(Get-DeepFixtureManifest | Where-Object {$_.name -ceq $Record.name -and $_.sha256 -ceq $Record.sha256 -and $_.size -eq $Record.size})
    if ($m.Count -ne 1) {throw 'Extent requested outside declared fixture'}
    $path=$Root.info.FinalPath.TrimEnd('\')+'\'+$Record.name
    $file=[IO.FileStream]::new($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
    try {
        $i=[FaddaOwnedIdentity]::Read($file.SafeFileHandle)
        if ($i.FinalPath -ine $path -or $i.Directory -or $i.Reparse -or $i.Links -ne 1 -or $i.Identity -cne $Record.identity -or $i.Size -ne $Record.size) {throw 'Exact ordinary synthetic extent file changed'}
        $h=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($file)).ToLowerInvariant()
        if ($h -cne $Record.sha256) {throw 'Synthetic extent file content changed'}
        return (Read-ExtentFromVerifiedHandle $file.SafeFileHandle $TotalClusters)
    } finally {$file.Dispose()}
}
function Remove-DeepDeclaredDeleted($Root,$Record,[long]$TotalClusters) {
    $declared=@(Get-DeepFixtureManifest | Where-Object {$_.name -ceq $Record.name -and $_.kind -cin @('positive','deleted-negative')})
    if ($declared.Count -ne 1 -or $declared[0].size -ne $Record.size -or $declared[0].sha256 -cne $Record.sha256) {throw 'Refusing deletion outside exact Deep declarations'}
    $path=$Root.info.FinalPath.TrimEnd('\')+'\'+$Record.name
    $h=[FaddaOwnedIdentity]::OpenOwnedDelete($path);$f=$null
    try {
        $i=[FaddaOwnedIdentity]::Read($h)
        if ($i.FinalPath -ine $path -or $i.Directory -or $i.Reparse -or $i.Links -ne 1 -or $i.Identity -cne $Record.identity -or $i.Size -ne $Record.size) {throw 'Deep deletion identity not exact'}
        $f=[IO.FileStream]::new($h,[IO.FileAccess]::Read)
        $hash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($f)).ToLowerInvariant()
        if ($hash -cne $Record.sha256) {throw 'Deep deletion hash mismatch'}
        $e=Read-ExtentFromVerifiedHandle $h $TotalClusters
        foreach ($field in @('extent_count','starting_vcn','next_vcn','lcn')) {if ($e[$field] -ne $Record.extent[$field]) {throw 'Deep extent changed before deletion'}}
        [FaddaOwnedIdentity]::DeleteExactOnClose($h)
    } finally {if ($null -ne $f) {$f.Dispose()};$h.Dispose()}
}
function Assert-DeepSourceInventory($Fixture,$Retained,[bool]$Deleted,[long]$TotalClusters) {
    $actual=@([IO.Directory]::EnumerateFileSystemEntries($Fixture.info.FinalPath) | ForEach-Object {[IO.Path]::GetFileName($_)})
    $expected=@(Get-DeepFixtureManifest | Where-Object {-not $Deleted -or $_.kind -ceq 'allocated-negative'} | ForEach-Object {$_.name})
    if ($actual.Count -ne $expected.Count) {throw 'Deep source inventory count differs'}
    foreach ($n in $actual) {if ($n -cnotin $expected) {throw 'Unexpected Deep source inventory member'}}
    Read-OwnedSynthetic $Fixture $Retained
    $extent=Get-DeepExtent $Fixture $Retained $TotalClusters
    foreach ($field in @('extent_count','starting_vcn','next_vcn','lcn')) {if ($extent[$field] -ne $Retained.extent[$field]) {throw 'Allocated negative extent changed'}}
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
function Invoke-ReviewedCli($Binary,[string]$Action,$Row,$Plan,$Pair,$SourceRoot,$OutputRoot,$SourceFixture,$OutputFixture) {
    Assert-BinaryUnchanged $Binary
    Assert-BoundRoots $Pair $SourceRoot $OutputRoot $SourceFixture $OutputFixture
    $info=[Diagnostics.ProcessStartInfo]::new()
    $info.FileName=$Binary.path;$info.UseShellExecute=$false
    $info.RedirectStandardOutput=$true;$info.RedirectStandardError=$true
    $info.StandardOutputEncoding=[Text.UTF8Encoding]::new($false,$true)
    $info.StandardErrorEncoding=[Text.UTF8Encoding]::new($false,$true)
    $info.WorkingDirectory=$work;$info.CreateNoWindow=$true
    if ($Action -ceq 'review' -and $null -eq $Row -and $Plan.horizon -gt 0 -and $Plan.horizon -le 65536) {
        foreach ($arg in @('--undelete-deep','X',$Plan.horizon.ToString([Globalization.CultureInfo]::InvariantCulture))) {$info.ArgumentList.Add($arg)}
    } elseif ($Action -ceq 'save' -and $null -ne $Row -and $Row.id -cmatch '^carve-X-[0-9]+$' -and
        $Row.id -ceq $Plan.positive.id -and $Row.name -ceq $Plan.positive.name -and
        $Row.extension -ceq 'png' -and $Row.size -eq $Plan.positive.size) {
        # Fixed product save re-scans only the same explicit owned X (its existing 250000 cap).
        foreach ($arg in @('--undelete-recover','X',$Row.id,'G:\FaddaRecoveryOutput')) {$info.ArgumentList.Add($arg)}
    } else {throw 'Unreviewed Deep action or row'}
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
    scope = 'one owned NTFS Deep-only recovery fixture; no other source/output'
    integrated_source_sha = $parent; fixture_deletion_performed = $false; raw_review_attempted = $false; save_attempts = 0; product_launch_attempted = $false; product_launched = $false; deleted_declared = @(); scanned_rows = $null; selected = @(); skips = @(); oracle = $null; allocated_negative_preserved = $false; deleted_negative_not_selected = $false; scan_horizon = $null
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
    $report.phase='write-deep-synthetic-only'
    $markerBytes=[Text.Encoding]::ASCII.GetBytes($nonce)
    $sourceMarker=Write-OwnedSynthetic $sourceRoot 'fadda-owner.txt' $markerBytes
    $outputMarker=Write-OwnedSynthetic $outputRoot 'fadda-owner.txt' $markerBytes
    $written=@()
    foreach ($item in @(Get-DeepFixtureManifest)) {
        [void](Assert-OwnedPair $source.volume $output.volume $source $output $false)
        $report.pair_rechecks++
        $record=Write-OwnedSynthetic $sourceFixture $item.name (Get-DeepBytes $item.name)
        if ($record.size -ne $item.size -or $record.sha256 -cne $item.sha256) {throw 'Fixed Deep synthetic hash mismatch'}
        $record.kind=$item.kind
        $written+=$record
    }
    $report.phase='bind-known-synthetic-extents-before-deletion'
    $pair=Assert-OwnedPair $source.volume $output.volume $source $output $false
    $report.pair_rechecks++
    Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
    $geo=Get-BoundSourceGeometry $sourceRoot $pair.source
    foreach ($rec in $written) {
        $rec.extent=Get-DeepExtent $sourceFixture $rec $geo.total_clusters
    }
    $plan=Get-DeepPlan $written $geo.total_clusters
    $retained=@($written | Where-Object {$_.kind -ceq 'allocated-negative'})
    if ($retained.Count -ne 1 -or $written.Count -ne 3) {throw 'Deep synthetic manifest lacks exact inventory'}
    Assert-DeepSourceInventory $sourceFixture $retained[0] $false $geo.total_clusters
    $report.synthetic_files=$written
    $report.source_geometry=$geo
    $report.scan_horizon=$plan.horizon
    $report.predeclared_plan=$plan
    # Record exact allocated VCN0-derived LCN/name/hash/scan horizon before any deletion/raw scan.
    Write-Output 'DEEP_PREDECLARED_PLAN'
    $plan | ConvertTo-Json -Depth 5 -Compress | Write-Output
    $report.phase='delete-exact-positive-and-deleted-negative-only'
    foreach ($rec in @($written | Where-Object {$_.kind -cin @('positive','deleted-negative')})) {
        $pair=Assert-OwnedPair $source.volume $output.volume $source $output $false
        $report.pair_rechecks++
        Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
        Remove-DeepDeclaredDeleted $sourceFixture $rec $geo.total_clusters
        $report.deleted_declared+=$rec.name
    }
    if ($report.deleted_declared.Count -ne 2) {throw 'Expected exactly one positive and one deleted negative deletion'}
    Assert-DeepSourceInventory $sourceFixture $retained[0] $true $geo.total_clusters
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
    $report.phase='verify-readonly-source-empty-output-deep'
    $pair=Assert-OwnedPair $source.volume $output.volume $source $output $true
    $report.pair_rechecks++
    Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
    $sealedGeo=Get-BoundSourceGeometry $sourceRoot $pair.source
    foreach ($key in @('bytes_per_sector','sectors_per_cluster','bytes_per_cluster','total_clusters')) {
        if ($geo[$key] -ne $sealedGeo[$key]) {throw 'Source geometry changed after seal'}
    }
    Read-OwnedSynthetic $sourceRoot $sourceMarker;Read-OwnedSynthetic $outputRoot $outputMarker
    Assert-DeepSourceInventory $sourceFixture $retained[0] $true $geo.total_clusters
    $report.allocated_negative_preserved=$true
    if (@([IO.Directory]::EnumerateFileSystemEntries($outputFixture.info.FinalPath)).Count -ne 0) {throw 'Output not initially empty'}
    $report.source=$pair.source;$report.output=$pair.output
    $report.source_root_id=$sourceRootId;$report.output_root_id=$outputRootId
    $report.source_fixture_id=$sourceFixtureId;$report.output_fixture_id=$outputFixtureId
    $report.source_read_only_attachment_requested=$true;$report.source_disk_read_only_observed=$true
    $report.source_marker_readback=$true;$report.output_marker_readback=$true
    $report.phase='bounded-deep-review-exact-X'
    $report.raw_review_attempted=$true;$report.product_launch_attempted=$true
    try {$deep=Invoke-ReviewedCli $binary 'review' $null $plan $pair $sourceRoot $outputRoot $sourceFixture $outputFixture}
    finally {
        $pair=Assert-OwnedPair $source.volume $output.volume $source $output $true
        $report.pair_rechecks++
        Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
        Assert-BinaryUnchanged $binary
        Assert-DeepSourceInventory $sourceFixture $retained[0] $true $geo.total_clusters
        Read-OwnedSynthetic $sourceRoot $sourceMarker;Read-OwnedSynthetic $outputRoot $outputMarker
        $inventory=Get-IndependentOutputInventory $outputFixture
        $report.output_inventory=$inventory
        $report.oracle=Measure-DeepOutput $inventory $plan
        if ($inventory.Count -ne 0) {throw 'Read-only Deep review wrote output'}
    }
    if ($deep.exit -ne 0 -or $deep.stderr -ne '') {throw 'Deep CLI returned failure or diagnostic'}
    $review=Select-DeepRow $deep.stdout $plan
    $report.scanned_rows=$review.row_count;$report.selected=$review.selected;$report.skips=$review.skips
    $report.unknown_rows_not_selected=$review.ignored_unknown
    $report.deleted_negative_not_selected=$true
    $report.allocated_negative_not_selected=$true
    foreach ($row in $review.selected) {
        $report.phase='save-one-exact-deep-reviewed-row'
        $pair=Assert-OwnedPair $source.volume $output.volume $source $output $true
        $report.pair_rechecks++
        Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
        Assert-DeepSourceInventory $sourceFixture $retained[0] $true $geo.total_clusters
        $report.save_attempts++
        try {$save=Invoke-ReviewedCli $binary 'save' $row $plan $pair $sourceRoot $outputRoot $sourceFixture $outputFixture}
        finally {
            $pair=Assert-OwnedPair $source.volume $output.volume $source $output $true
            $report.pair_rechecks++
            Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
            Assert-BinaryUnchanged $binary
            Assert-DeepSourceInventory $sourceFixture $retained[0] $true $geo.total_clusters
            Read-OwnedSynthetic $sourceRoot $sourceMarker;Read-OwnedSynthetic $outputRoot $outputMarker
            $inventory=Get-IndependentOutputInventory $outputFixture
            $report.output_inventory=$inventory
            $report.oracle=Measure-DeepOutput $inventory $plan
            if ($report.oracle.disallowed_saves -ne 0) {throw 'Wrong/negative/unexpected/invalid Deep save; stop immediately'}
        }
        $saved=@($inventory | Where-Object {$_.name -ceq $row.name})
        if ($save.exit -ne 0 -or $save.stderr -ne '' -or $saved.Count -ne 1) {throw 'Exact Deep save not independently observed'}
        $expectedReceipt='OK: G:\FaddaRecoveryOutput\'+$row.name+' | '+$plan.positive.size+' bytes | sha256='+$plan.positive.sha256
        if ($save.stdout.TrimEnd([char]13,[char]10) -cne $expectedReceipt) {throw 'Deep CLI receipt mismatches independently verified output'}
    }
    $final=Assert-OwnedPair $source.volume $output.volume $source $output $true
    $report.pair_rechecks++
    Assert-BoundRoots $final $sourceRoot $outputRoot $sourceFixture $outputFixture
    Assert-BinaryUnchanged $binary
    Assert-DeepSourceInventory $sourceFixture $retained[0] $true $geo.total_clusters
    Read-OwnedSynthetic $sourceRoot $sourceMarker;Read-OwnedSynthetic $outputRoot $outputMarker
    $inventory=Get-IndependentOutputInventory $outputFixture
    $report.output_inventory=$inventory
    $report.oracle=Measure-DeepOutput $inventory $plan
    if (-not $report.oracle.oracle_passed -or $report.save_attempts -ne 1 -or $report.skips.Count -ne 0) {throw 'Owned Deep fixture did not recover the predeclared positive exactly'}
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
Write-Output 'OWNED_PACKAGED_DEEP_ACCEPTANCE_PASS'
