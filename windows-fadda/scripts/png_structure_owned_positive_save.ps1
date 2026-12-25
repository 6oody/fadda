# ONE isolated hosted Windows known synthetic Deep PNG positive save fixture.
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
        @{name='fadda-deep-positive.png';kind='positive';size=1820L;sha256='70cdb78cdb9a1d872674651e89fc7051f02e107eecfaa0a8be72e303d61f11d3';base64='iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAGyHRFWHRDb21tZW50AElFTkQtaW5zaWRlLWRhdGFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUeclUBcAAAAPSURBVHgBAQQA+/8AESIzAK4AZ3g7LqoAAAAASUVORK5CYII='}
        @{name='fadda-deep-allocated-control.png';kind='allocated-negative';size=1820L;sha256='c616640a177f3f0d33cd4c3e4267d5a5f168d348710df4cf0984560cc5c01bf1';base64='iVBORw0KGgoAAAANSUhEUgAAABgAAAAYCAIAAABvFaqvAAAG40lEQVR4AQHYBif5ADWfCUC+DEvdD1b8EmEbFWw6GHdZG4J4Ho2XIZi2JKPVJ670KrkTLcQyMM9RM9pwNuWPOfCuPPvNPwbsQhELRRwqSCdJSzJoTgBIpiBTxSNe5CZpAyl0Iix/QS+KYDKVfzWgnjirvTu23D7B+0HMGkTXOUfiWErtd034llADtVMO1FYZ81kkElwvMV86UGJFb2UAW603Zsw6ces9fApAhylDkkhGnWdJqIZMs6VPvsRSyeNV1AJY3yFb6kBe9V9hAH5kC51nFrxqIdttLPpwNxlzQjh2TVd5WHZ8AG60TnnTUYTyVI8RV5owWqVPXbBuYLuNY8asZtHLadzqbOcJb/Iocv1HdQhmeBOFex6kfinDgTTihD8Bh0ogilU/jWBekGt9kwCBu2WM2miX+WuiGG6tN3G4VnTDdXfOlHrZs33k0oDv8YP6EIYFL4kQTowbbY8mjJIxq5U8yphH6ZtSCJ5dJ6FoRqRzZad+hKoAlMJ8n+F/qgCCtR+FwD6Iy12L1nyO4ZuR7LqU99mXAviaDRedGDagI1WjLnSmOZOpRLKsT9GvWvCyZQ+1cC64e027hmy+kYvBAKfJk7Lolr0HmcgmnNNFn95koumDpfSiqP/BqwrgrhX/sSAetCs9tzZcukF7vUyawFe5w2LYxm33yXgWzIM1z45U0plz1aSS2AC60KrF763QDrDbLbPmTLbxa7n8irwHqb8SyMId58UoBsgzJcs+RM5JY9FUgtRfoddqwNp1392A/uCLHeOWPOahW+mseuy3me8AzdfB2PbE4xXH7jTK+VPNBHLQD5HTGrDWJc/ZMO7cOw3fRiziUUvlXGroZ4nrcqjufcfxiOb0kwX3niT6qUP9tGIAv4EDyqAGAODe2Ov92/Yc3gE74Qxa5Bd55yKY6i237TjW8EP1804U9lkz+WRS/G9x/3qQAoWvBZDOCJvtC6YMDrErEbxKFMdpF9KIGt2nHQDz5e/+BPIJI/UUQvgfYfsqgP41nwFAvgRL3QdW/AphGw1sOhB3WROCeBaNlxmYthyj1R+u9CK5EyXEMijPUSvacC7ljzHwrjQABuwGEQsJHCoMJ0kPMmgSPYcVSKYYU8UbXuQeaQMhdCIkf0EnimAqlX8toJ4wq70zttw2wfs5zBo81zk/4lhC7XdF+JZIA7VLABnzHSQSIC8xIzpQJkVvKVCOLFutL2bMMnHrNXwKOIcpO5JIPp1nQaiGRLOlR77ESsnjTdQCUN8hU+pAVvVfWQB+XAudXxa8YgAs+jQ3GTdCODpNVz1YdkBjlUNutEZ500mE8kyPEU+aMFKlT1Wwbli7jVvGrF7Ry2Hc6mTnCWfyKGr9R20IZnAThXMepHYpw3kAPwFLSiBOVT9RYF5Ua31XdpxagbtdjNpgl/ljohhmrTdpuFZsw3VvzpRy2bN15NJ47/F7+hB+BS+BEE6EG22HJoyKMauNPMqQAFIIYl0nZWhGaHNla36EbomjcZTCdJ/hd6oAerUffcA+gMtdg9Z8huGbiey6jPfZjwL4kg0XlRg2mCNVmy50njmToUSypE/RpwBlD3lwLnx7TX+GbIKRi4WcqoinyYuy6I69B5HIJpTTRZfeZJrpg530oqD/waMK4KYV/6kgHqwrPa82XLJBe7VMmrhXubti2L4AeBaQgzWTjlSWmXOZpJKcr7GfutCixe+l0A6o2y2r5kyu8Wux/Iq0B6m3Esi6Hee9KAbAMyXDPkTGSWPJVILMX6HPasDSdd/VAIsdp5Y8qqFbrax6sLeZs8K4ts3Xudj2vOMVv+40wvlTxQRyyA+RyxqwziXP0TDu1DsN10Ys2lFL3Vxq4GeJ43Ko5n3H6Yjm7ACeJL6pQ8G0YsS/gcfKoMrVv83g3tDr/dP2HNYBO9kMWtwXed8imOItt+U41uhD9etOFO5ZM/FkUvRvcfd6kPqFr/2QzgCb7QMAsSvVvErYx2nb0oje3afh6Mbk8+Xn/gTqCSPtFELwH2HzKoD2NZ/5QL78S93/VvwCYRsFbDoId1kLgngOjZcRmLYUo9UXrvQaAMQy7M9R79pw8uWP9fCu+PvN+wbs/hELARwqBCdJBzJoCj2HDUimEFPFE17kFmkDGXQiHH9BH4pgIpV/JaCeKKu9K7bcLsH7MQDXOQPiWAbtdwn4lgwDtQ8O1BIZ8xUkEhgvMRs6UB5FbyFQjiRbrSdmzCpx6y18CjCHKTOSSDadZzmohjyzpT++xELJ40XUAkgA6kAa9V8dAH4gC50jFrwmIdspLPosNxkvQjgyTVc1WHY4Y5U7brQ+edNBhPJEjxFHmjBKpU9NsG5Qu41TxqxW0ctZ3Opc5wlftr5Nrnw3qR4AAAAASUVORK5CYII='}
        @{name='fadda-deep-deleted-control.bin';kind='deleted-negative';size=1820L;sha256='0cd8549e5ec1a8fda3fccd9a4e67ab9d979e2fcba89d9a6ea7f614b801f9a019';base64='iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAGyHRFWHRDb21tZW50AElFTkQtaW5zaWRlLWRhdGFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUeclUBcAAAAPSURBVHgBAQQA+/8AESIzAK4AZ3g7LqoAAAAASUVORK5CYIM='}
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
function Assert-ReviewOutputCount($Count) {
    # Review only: no output leaf may exist. Do not open or hash unexpected output.
    Assert-RecoveryInteger @{entry_count=$Count} 'entry_count' 0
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

# Inert exact range/extent/hash models and one guarded native QA observation.
# The native method is called only after exact owned-pair, review and RO gates.
Add-Type -TypeDefinition @'
using System;
using System.Text.RegularExpressions;
using System.Runtime.InteropServices;
using System.ComponentModel;
using System.Security.Cryptography;
using Microsoft.Win32.SafeHandles;

public static class FaddaKnownPngProof {
    const string KnownSha="70cdb78cdb9a1d872674651e89fc7051f02e107eecfaa0a8be72e303d61f11d3";
    const int KnownBytes=1820;
    const long ImageBytes=268435456L;
    static void Need(bool value) {
        if(!value) throw new InvalidOperationException("Unqualified exact known PNG fixture proof");
    }
    static void Win(bool value) {
        if(!value) throw new Win32Exception(Marshal.GetLastWin32Error(), "Owned known PNG observation failed");
    }
    public sealed class ReadPlan {
        public long Offset;
        public int TransferBytes, HashedBytes;
    }
    public sealed class DigestEvidence {
        public long Offset;
        public int TransferBytes, HashedBytes;
        public string Sha256;
        public bool MatchesDeclaredHash;
    }
    public sealed class OutputEvidence {
        public string Sha256;
        public bool FullGeneratedBytesEqual;
    }
    public static ReadPlan Plan(long positive, long allocatedNegative, long deletedNegative,
                                long horizon, long total, int sector, int cluster,
                                long partitionOffset, long partitionBytes) {
        Need(cluster==4096 && (sector==512 || sector==4096) &&
             total>=1 && total<=65536 &&
             positive>=1 && allocatedNegative>=1 && deletedNegative>=1 &&
             positive<total && allocatedNegative<total && deletedNegative<total &&
             positive!=allocatedNegative && positive!=deletedNegative && allocatedNegative!=deletedNegative &&
             horizon==Math.Max(positive,Math.Max(allocatedNegative,deletedNegative))+1 &&
             horizon>=1 && horizon<=total &&
             partitionOffset>0 && partitionOffset<ImageBytes && partitionOffset%sector==0 &&
             partitionBytes>0 && partitionBytes<=ImageBytes && partitionBytes%sector==0 &&
             partitionBytes<=ImageBytes-partitionOffset);
        checked {
            long volumeBytes=total*cluster;
            long rangeEnd=horizon*cluster;
            long start=positive*cluster;
            int len=((KnownBytes+sector-1)/sector)*sector;
            Need(volumeBytes<=partitionBytes && start%sector==0 &&
                 len>=KnownBytes && len<=cluster &&
                 start+len<=start+cluster && start+len<=rangeEnd &&
                 start+len<=volumeBytes && start+len<=partitionBytes);
            return new ReadPlan{Offset=start,TransferBytes=len,HashedBytes=KnownBytes};
        }
    }
    public static void AssertExtentModel(byte[] ext,uint done,uint disk,long offset,long length) {
        Need(ext!=null && ext.Length==32 && done==32 &&
             BitConverter.ToUInt32(ext,0)==1 && BitConverter.ToUInt32(ext,8)==disk &&
             BitConverter.ToInt64(ext,16)==offset && BitConverter.ToInt64(ext,24)==length);
    }
    public static DigestEvidence ModelDigest(byte[] bytes,ReadPlan plan) {
        Need(plan!=null && plan.HashedBytes==KnownBytes &&
             (plan.TransferBytes==2048 || plan.TransferBytes==4096) &&
             plan.Offset>=4096 && plan.Offset%4096==0 &&
             bytes!=null && bytes.Length==plan.TransferBytes);
        string digest;
        using(var sha=SHA256.Create()) {
            digest=Convert.ToHexString(sha.ComputeHash(bytes,0,KnownBytes)).ToLowerInvariant();
        }
        return new DigestEvidence{Offset=plan.Offset,TransferBytes=plan.TransferBytes,
          HashedBytes=KnownBytes,Sha256=digest,MatchesDeclaredHash=digest==KnownSha};
    }
    public static OutputEvidence ModelOutput(byte[] actual,byte[] expected) {
        Need(actual!=null && expected!=null && actual.Length==KnownBytes && expected.Length==KnownBytes);
        string actualSha, expectedSha;
        using(var sha=SHA256.Create()) {
            expectedSha=Convert.ToHexString(sha.ComputeHash(expected)).ToLowerInvariant();
            actualSha=Convert.ToHexString(sha.ComputeHash(actual)).ToLowerInvariant();
        }
        Need(expectedSha==KnownSha);
        int different=0;
        for(int i=0;i<KnownBytes;i++) different |= actual[i]^expected[i];
        return new OutputEvidence{Sha256=actualSha,FullGeneratedBytesEqual=different==0};
    }

    [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true,ExactSpelling=true)]
    static extern SafeFileHandle CreateFileW(string path,uint access,uint share,IntPtr sa,uint creation,uint flags,IntPtr template);
    [DllImport("kernel32.dll",SetLastError=true)]
    static extern bool DeviceIoControl(SafeFileHandle h,uint code,IntPtr input,uint inSize,[Out] byte[] output,uint outSize,out uint done,IntPtr ov);
    [DllImport("kernel32.dll",SetLastError=true)]
    static extern bool SetFilePointerEx(SafeFileHandle h,long distance,out long position,uint method);
    [DllImport("kernel32.dll",SetLastError=true)]
    static extern bool ReadFile(SafeFileHandle h,IntPtr buffer,uint length,out uint done,IntPtr ov);
    [DllImport("kernel32.dll",SetLastError=true)]
    static extern IntPtr VirtualAlloc(IntPtr address,UIntPtr size,uint type,uint protection);
    [DllImport("kernel32.dll",SetLastError=true)]
    static extern bool VirtualFree(IntPtr address,UIntPtr size,uint type);
    static void CheckNativeExtent(SafeFileHandle h,uint disk,long offset,long length) {
        byte[] ext=new byte[32];uint done;
        Win(DeviceIoControl(h,0x00560000,IntPtr.Zero,0,ext,32,out done,IntPtr.Zero));
        AssertExtentModel(ext,done,disk,offset,length);
    }
    // No arbitrary requested content or generic raw reader: one predeclared
    // owned volume, one reviewed positive LCN, one sector-aligned transfer,
    // SHA-256 of its first fixed 1820 bytes only. No bytes leave this method.
    public static bool IsExactGuidRoot(string guidRoot) {
        return guidRoot!=null && Regex.IsMatch(guidRoot,@"^\\\\\?\\Volume\{[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\}\\$");
    }
    public static DigestEvidence Observe(string guidRoot,uint disk,long partitionOffset,long partitionBytes,
                                         long positive,long allocatedNegative,long deletedNegative,
                                         long horizon,long total,int sector,int cluster) {
        Need(IsExactGuidRoot(guidRoot));
        ReadPlan plan=Plan(positive,allocatedNegative,deletedNegative,horizon,total,sector,cluster,partitionOffset,partitionBytes);
        using(var h=CreateFileW(guidRoot.TrimEnd('\\'),0x80000000,3,IntPtr.Zero,3,0,IntPtr.Zero)) {
            Win(!h.IsInvalid);
            CheckNativeExtent(h,disk,partitionOffset,partitionBytes);
            byte[] bytes=new byte[plan.TransferBytes];
            IntPtr aligned=VirtualAlloc(IntPtr.Zero,new UIntPtr((uint)plan.TransferBytes),0x3000,4);
            Win(aligned!=IntPtr.Zero);
            try {
                long pos;uint done;
                Win(SetFilePointerEx(h,plan.Offset,out pos,0));
                Need(pos==plan.Offset);
                Win(ReadFile(h,aligned,(uint)plan.TransferBytes,out done,IntPtr.Zero));
                Need(done==plan.TransferBytes);
                Marshal.Copy(aligned,bytes,0,bytes.Length);
                DigestEvidence result=ModelDigest(bytes,plan);
                CheckNativeExtent(h,disk,partitionOffset,partitionBytes);
                return result;
            } finally {
                Array.Clear(bytes,0,bytes.Length);
                try { Marshal.Copy(bytes,0,aligned,bytes.Length); }
                finally { Win(VirtualFree(aligned,UIntPtr.Zero,0x8000)); }
            }
        }
    }
}
'@

$KnownPngSha='70cdb78cdb9a1d872674651e89fc7051f02e107eecfaa0a8be72e303d61f11d3'
function Assert-ExactPngReview($Review,$Plan) {
    if ($null -eq $Review -or $null -eq $Plan -or $Review.row_count -ne 1 -or
        $Review.selected.Count -ne 1 -or $Review.skips.Count -ne 0 -or $Review.ignored_unknown -ne 0 -or
        $Plan.positive.kind -cne 'positive' -or $Plan.positive.sha256 -cne $KnownPngSha -or
        $Plan.positive.size -ne 1820 -or $Plan.positive.extension -cne 'png') {
        throw 'Exact positive-only Deep review not qualified'
    }
    $row=$Review.selected[0]
    foreach ($field in @('id','name','extension','size')) {
        if ($row[$field] -cne $Plan.positive[$field]) {throw 'Review row differs from known extent-derived positive'}
    }
    if ($row.id -cnotmatch '^carve-X-[0-9]+$' -or
        $row.name -cnotmatch '^carved_cluster_[0-9]+\.png$' -or $row.size -ne 1820) {throw 'Not exact known positive row'}
}
function Assert-ExactKnownPngDigest($Digest,$ReadPlan) {
    if ($null -eq $Digest -or $null -eq $ReadPlan -or
        $Digest.MatchesDeclaredHash -isnot [bool] -or -not $Digest.MatchesDeclaredHash -or
        $Digest.Sha256 -cne $KnownPngSha -or $Digest.HashedBytes -ne 1820 -or
        $Digest.Offset -ne $ReadPlan.Offset -or $Digest.TransferBytes -ne $ReadPlan.TransferBytes -or
        $Digest.TransferBytes -notin @(2048,4096)) {
        throw 'Exact reviewed positive SHA-only evidence not qualified'
    }
}
function Assert-KnownPngSaveAdmission($Review,$Plan,$Digest,$ReadPlan,$Gate) {
    Assert-ExactPngReview $Review $Plan
    Assert-ExactKnownPngDigest $Digest $ReadPlan
    Assert-RecoveryText $Gate 'source' 'X'
    Assert-RecoveryText $Gate 'output' 'G'
    foreach ($f in @('source_read_only','distinct_owned_roles','binary_verified','root_binding_verified','partition_extent_verified','source_inventory_verified','output_empty','digest_verified')) {
        Assert-RecoveryFlag $Gate $f $true
    }
    Assert-RecoveryInteger $Gate 'review_launch_attempts' 1
    Assert-RecoveryInteger $Gate 'digest_read_attempts' 1
    Assert-RecoveryInteger $Gate 'save_attempts' 0
    if ($Gate.total_clusters -isnot [long] -and $Gate.total_clusters -isnot [int]) {throw 'Unknown bounded source total'}
    if ($Gate.total_clusters -lt $Plan.horizon -or $Gate.total_clusters -gt 65536) {throw 'Internal exact owned rescan outside scope'}
}
function Assert-ExactPngSaveReceipt($Save,$Observation,$Plan) {
    if ($null -eq $Save -or $null -eq $Observation -or $Save.exit -ne 0 -or $Save.stderr -cne '' -or
        $Observation.count -ne 1 -or $Observation.name -cne $Plan.positive.name -or
        $Observation.size -ne 1820 -or $Observation.sha256 -cne $KnownPngSha -or
        $Observation.links -ne 1 -or $Observation.identity -cnotmatch '^[0-9a-f]{8}:[0-9a-f]{16}$' -or
        $Observation.identity.EndsWith(':0000000000000000')) {throw 'Exact one ordinary generated PNG output not verified'}
    foreach ($f in @('exact_path','ordinary_file','volume_serial_match','eof','full_generated_bytes_equal','post_read_identity_verified')) {
        Assert-RecoveryFlag $Observation $f $true
    }
    $expected='OK: G:\FaddaRecoveryOutput\'+$Plan.positive.name+' | 1820 bytes | sha256='+$KnownPngSha
    if ($Save.stdout.TrimEnd([char]13,[char]10) -cne $expected) {throw 'Actual save receipt differs from exact independent known output'}
}
function Test-KnownPngPositiveScope($Review,$Plan) {
    $cases=0
    if (-not [FaddaKnownPngProof]::IsExactGuidRoot('\\?\Volume{12345678-1234-1234-1234-123456789abc}\')) {throw 'Canonical volume GUID model rejected'};$cases++
    foreach ($badPath in @('X:','\\.\PhysicalDrive0','\\?\Volume{12345678-1234-1234-1234-123456789abc}','\\?\Volume{not-a-guid}\')) {
        if ([FaddaKnownPngProof]::IsExactGuidRoot($badPath)) {throw 'Non-volume-GUID path model accepted'};$cases++
    }
    $read=[FaddaKnownPngProof]::Plan(100L,101L,102L,103L,4096L,512,4096,16777216L,16777216L)
    if ($read.Offset -ne 409600 -or $read.TransferBytes -ne 2048 -or $read.HashedBytes -ne 1820) {throw 'Minimal 512B read not exact'};$cases++
    $four=[FaddaKnownPngProof]::Plan(100L,101L,102L,103L,4096L,4096,4096,16777216L,16777216L)
    if ($four.TransferBytes -ne 4096 -or $four.HashedBytes -ne 1820) {throw 'Minimal 4096B read not exact'};$cases++
    $rangeCases=@(
        @(0L,101L,102L,103L,4096L,512,4096,16777216L,16777216L),
        @(101L,101L,102L,103L,4096L,512,4096,16777216L,16777216L),
        @(102L,101L,102L,103L,4096L,512,4096,16777216L,16777216L),
        @(100L,101L,101L,102L,4096L,512,4096,16777216L,16777216L),
        @(4096L,101L,102L,4097L,4096L,512,4096,16777216L,16777216L),
        @(100L,101L,102L,102L,4096L,512,4096,16777216L,16777216L),
        @(100L,101L,102L,104L,4096L,512,4096,16777216L,16777216L),
        @(100L,101L,102L,103L,65537L,512,4096,16777216L,16777216L),
        @(100L,101L,102L,103L,4096L,1024,4096,16777216L,16777216L),
        @(100L,101L,102L,103L,4096L,512,2048,16777216L,16777216L),
        @(100L,101L,102L,103L,4096L,512,4096,0L,16777216L),
        @(100L,101L,102L,103L,4096L,512,4096,16777217L,16777216L),
        @(100L,101L,102L,103L,4096L,512,4096,16777216L,409600L),
        @(100L,101L,102L,103L,4096L,512,4096,267386880L,16777216L)
    )
    foreach ($argsCase in $rangeCases) {
        $denied=$false
        try {[void][FaddaKnownPngProof]::Plan($argsCase[0],$argsCase[1],$argsCase[2],$argsCase[3],$argsCase[4],$argsCase[5],$argsCase[6],$argsCase[7],$argsCase[8])}
        catch {$denied=$true}
        if (-not $denied) {throw 'Unqualified range admitted'};$cases++
    }
    $extent=[byte[]]::new(32)
    [BitConverter]::GetBytes([uint32]1).CopyTo($extent,0)
    [BitConverter]::GetBytes([uint32]2).CopyTo($extent,8)
    [BitConverter]::GetBytes(16777216L).CopyTo($extent,16)
    [BitConverter]::GetBytes(16777216L).CopyTo($extent,24)
    [FaddaKnownPngProof]::AssertExtentModel($extent,32,2,16777216L,16777216L);$cases++
    $extentCases=@(
        @{bytes=$extent;done=31;disk=2;offset=16777216L;length=16777216L},
        @{bytes=$extent;done=32;disk=3;offset=16777216L;length=16777216L},
        @{bytes=$extent;done=32;disk=2;offset=16777217L;length=16777216L},
        @{bytes=$extent;done=32;disk=2;offset=16777216L;length=16777217L},
        @{bytes=[byte[]]::new(31);done=32;disk=2;offset=16777216L;length=16777216L}
    )
    $multiple=[byte[]]$extent.Clone()
    [BitConverter]::GetBytes([uint32]2).CopyTo($multiple,0)
    $extentCases+=@{bytes=$multiple;done=32;disk=2;offset=16777216L;length=16777216L}
    foreach ($e in $extentCases) {
        $denied=$false
        try {[FaddaKnownPngProof]::AssertExtentModel($e.bytes,$e.done,$e.disk,$e.offset,$e.length)} catch {$denied=$true}
        if (-not $denied) {throw 'Unqualified extent evidence admitted'};$cases++
    }
    $expected=Get-DeepBytes 'fadda-deep-positive.png'
    $buf=[byte[]]::new($read.TransferBytes)
    $expected.CopyTo($buf,0)
    for ($i=1820;$i -lt $buf.Length;$i++) {$buf[$i]=0x9d}
    $digest=[FaddaKnownPngProof]::ModelDigest($buf,$read)
    Assert-ExactKnownPngDigest $digest $read;$cases++
    $wrong=[byte[]]$buf.Clone();$wrong[0]=$wrong[0] -bxor 1
    $badDigest=[FaddaKnownPngProof]::ModelDigest($wrong,$read)
    if ($badDigest.MatchesDeclaredHash -or $badDigest.Sha256 -ceq $KnownPngSha) {throw 'Same-length wrong source admitted'}
    $denied=$false;try {Assert-ExactKnownPngDigest $badDigest $read} catch {$denied=$true}
    if (-not $denied) {throw 'Wrong source digest gate accepted'};$cases++
    $denied=$false;try {[void][FaddaKnownPngProof]::ModelDigest([byte[]]::new(1820),$read)} catch {$denied=$true}
    if (-not $denied) {throw 'Short transfer admitted'};$cases++
    $goodOut=[FaddaKnownPngProof]::ModelOutput($expected,$expected)
    if (-not $goodOut.FullGeneratedBytesEqual -or $goodOut.Sha256 -cne $KnownPngSha) {throw 'Independent known output oracle failed'};$cases++
    $wrongOut=[byte[]]$expected.Clone();$wrongOut[1819]=$wrongOut[1819] -bxor 1
    $badOut=[FaddaKnownPngProof]::ModelOutput($wrongOut,$expected)
    if ($badOut.FullGeneratedBytesEqual -or $badOut.Sha256 -ceq $KnownPngSha) {throw 'Wrong equal-length output oracle admitted'};$cases++
    $denied=$false;try {[void][FaddaKnownPngProof]::ModelOutput([byte[]]::new(1819),$expected)} catch {$denied=$true}
    if (-not $denied) {throw 'Wrong output size admitted'};$cases++
    Assert-ExactPngReview $Review $Plan;$cases++
    foreach ($field in @('row_count','ignored_unknown')) {
        $bad=$Review.Clone();$bad[$field]=2
        $denied=$false;try {Assert-ExactPngReview $bad $Plan} catch {$denied=$true}
        if (-not $denied) {throw 'Extra/unknown review rows admitted'};$cases++
    }
    foreach ($fault in @(@('id','carve-X-101'),@('name','carved_cluster_00000102.png'),@('extension','jpg'),@('size',1821))) {
        $bad=$Review.Clone();$row=$Review.selected[0].Clone();$row[$fault[0]]=$fault[1];$bad.selected=@($row)
        $denied=$false;try {Assert-ExactPngReview $bad $Plan} catch {$denied=$true}
        if (-not $denied) {throw 'Wrong reviewed row admitted'};$cases++
    }
    $gate=@{source='X';output='G';source_read_only=$true;distinct_owned_roles=$true;binary_verified=$true;root_binding_verified=$true;partition_extent_verified=$true;source_inventory_verified=$true;output_empty=$true;digest_verified=$true;review_launch_attempts=1;digest_read_attempts=1;save_attempts=0;total_clusters=4096L}
    Assert-KnownPngSaveAdmission $Review $Plan $digest $read $gate;$cases++
    foreach ($field in @('source_read_only','distinct_owned_roles','binary_verified','root_binding_verified','partition_extent_verified','source_inventory_verified','output_empty','digest_verified')) {
        $bad=$gate.Clone();$bad[$field]=$false
        $denied=$false;try {Assert-KnownPngSaveAdmission $Review $Plan $digest $read $bad} catch {$denied=$true}
        if (-not $denied) {throw 'Unqualified save gate admitted'};$cases++
    }
    foreach ($fault in @(@('source','C'),@('output','X'),@('review_launch_attempts',2),@('digest_read_attempts',2),@('save_attempts',1),@('total_clusters',65537L))) {
        $bad=$gate.Clone();$bad[$fault[0]]=$fault[1]
        $denied=$false;try {Assert-KnownPngSaveAdmission $Review $Plan $digest $read $bad} catch {$denied=$true}
        if (-not $denied) {throw 'Repeat/wrong-scope save admitted'};$cases++
    }
    $observation=@{count=1;name=$Plan.positive.name;size=1820;sha256=$KnownPngSha;links=1;identity='aabbccdd:0001000000000032';exact_path=$true;ordinary_file=$true;volume_serial_match=$true;eof=$true;full_generated_bytes_equal=$true;post_read_identity_verified=$true}
    $save=@{exit=0;stderr='';stdout=('OK: G:\FaddaRecoveryOutput\'+$Plan.positive.name+' | 1820 bytes | sha256='+$KnownPngSha)}
    Assert-ExactPngSaveReceipt $save $observation $Plan;$cases++
    foreach ($fault in @(@('count',2),@('name','other.png'),@('size',1821),@('sha256',('0'*64)),@('links',2),
        @('identity','aabbccdd:0000000000000000'),@('exact_path',$false),@('ordinary_file',$false),
        @('volume_serial_match',$false),@('eof',$false),@('full_generated_bytes_equal',$false),@('post_read_identity_verified',$false))) {
        $bad=$observation.Clone();$bad[$fault[0]]=$fault[1]
        $denied=$false;try {Assert-ExactPngSaveReceipt $save $bad $Plan} catch {$denied=$true}
        if (-not $denied) {throw 'Bad output observation admitted'};$cases++
    }
    foreach ($fault in @(@('exit',1),@('stderr','ERR: synthetic'),@('stdout','wrong receipt'))) {
        $bad=$save.Clone();$bad[$fault[0]]=$fault[1]
        $denied=$false;try {Assert-ExactPngSaveReceipt $bad $observation $Plan} catch {$denied=$true}
        if (-not $denied) {throw 'Bad save receipt admitted'};$cases++
    }
    [Array]::Clear($buf,0,$buf.Length);[Array]::Clear($wrong,0,$wrong.Length)
    [Array]::Clear($wrongOut,0,$wrongOut.Length)
    Write-Output "OWNED_PNG_EXACT_SAVE_GUARD_CASES=$cases"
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
    Assert-ReviewOutputCount 0L
    $reviewCountTests=1
    foreach ($badCount in @(1L,2L,-1L,'0',$null)) {
        $denied=$false
        try {Assert-ReviewOutputCount $badCount} catch {$denied=$true}
        if (-not $denied) {throw 'Nonempty or unknown output count accepted'}
        $reviewCountTests++
    }
    if ($reviewCountTests -ne 6) {throw 'Incomplete output-count tests'}
    Write-Output "OWNED_REVIEW_NO_OUTPUT_CASES=$reviewCountTests"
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
    Test-KnownPngPositiveScope $ok $plan
    return
}

if (-not $Acceptance -or -not $IsWindows -or $RunnerEnvironment -cne 'github-hosted' -or
    $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:RUNNER_OS -cne 'Windows' -or
    $env:RUNNER_ARCH -cne 'X64' -or $env:GITHUB_ACTIONS -cne 'true' -or
    $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or
    $env:GITHUB_REF -cne 'refs/heads/dot/fadda-png-structure-owned-positive-save-20261225' -or
    $env:GITHUB_WORKFLOW_REF -cne '6oody/fadda/.github/workflows/png-structure-owned-positive-save.yml@refs/heads/dot/fadda-png-structure-owned-positive-save-20261225' -or
    $env:GITHUB_EVENT_NAME -cne 'push' -or $env:GITHUB_SHA -cnotmatch '^[0-9a-f]{40}$' -or
    $env:GITHUB_WORKFLOW_SHA -cne $env:GITHUB_SHA -or $env:GITHUB_RUN_ID -cnotmatch '^[1-9][0-9]*$' -or
    $env:GITHUB_RUN_ATTEMPT -cne '1' -or $env:SystemDrive -cnotmatch '^[A-Z]:$' -or
    $env:SystemDrive -in @('G:', 'X:')) { throw 'Not the isolated authorized packaged recovery fixture workflow' }
$head = (& git -C (Split-Path -Parent $PSScriptRoot) rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $head -cne $env:GITHUB_SHA) { throw 'Checkout identity mismatch' }
$parent = (& git -C (Split-Path -Parent $PSScriptRoot) rev-parse 'HEAD^' | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $parent -cne 'a7f55c7eb99ba75f20b8ce65678e965a9210d021') {
    throw 'Not the exact verified integrated source parent'
}
$changed=@(& git -C (Split-Path -Parent $PSScriptRoot) diff --name-only HEAD^ HEAD)
if ($LASTEXITCODE -ne 0) {throw 'Cannot verify changed paths'}
$allowed=@('.github/workflows/png-structure-owned-positive-save.yml','docs/wayfinder/png-structure-owned-positive-save.md',
    'windows-fadda/scripts/recovery_owned_fixture_guard.ps1','windows-fadda/scripts/png_structure_owned_positive_save.ps1')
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

# Ordinary owned file/dir handles; one separately gated known-positive SHA-only volume observation and fixed packaged CLI.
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
function Get-BoundReviewOutputCount($Fixture) {
    # A nonempty result is a stop, never open/read/hash any unexpected leaves.
    return @([IO.Directory]::EnumerateFileSystemEntries($Fixture.info.FinalPath)).Count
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
function Invoke-BoundedDeepReview($Binary,$Plan,$Pair,$SourceRoot,$OutputRoot,$SourceFixture,$OutputFixture) {
    Assert-BinaryUnchanged $Binary
    Assert-BoundRoots $Pair $SourceRoot $OutputRoot $SourceFixture $OutputFixture
    if ($report.review_launch_attempts -ne 0) {throw 'Review-only fixture permits exactly one product launch'}
    $rows=@($Plan.positive)+@($Plan.negatives)
    if ($rows.Count -ne 3 -or ($Plan.horizon -isnot [long] -and $Plan.horizon -isnot [int]) -or
        $Plan.horizon -lt 1 -or $Plan.horizon -gt 65536 -or
        $Plan.horizon -ne (1L+[long](($rows | ForEach-Object {$_.lcn} | Measure-Object -Maximum).Maximum))) {
        throw 'Unqualified exact known review horizon'
    }
    $info=[Diagnostics.ProcessStartInfo]::new()
    $info.FileName=$Binary.path;$info.UseShellExecute=$false
    $info.RedirectStandardOutput=$true;$info.RedirectStandardError=$true
    $info.StandardOutputEncoding=[Text.UTF8Encoding]::new($false,$true)
    $info.StandardErrorEncoding=[Text.UTF8Encoding]::new($false,$true)
    $info.WorkingDirectory=$work;$info.CreateNoWindow=$true
    foreach ($arg in @('--undelete-deep','X',$Plan.horizon.ToString([Globalization.CultureInfo]::InvariantCulture))) {$info.ArgumentList.Add($arg)}
    $p=[Diagnostics.Process]::new()
    try {
        $p.StartInfo=$info
        $report.review_launch_attempts++
        if (-not $p.Start()) {throw 'Candidate process not launched'}
        $report.product_launched=$true
        $out=$p.StandardOutput.ReadToEndAsync();$err=$p.StandardError.ReadToEndAsync()
        if (-not $p.WaitForExit(120000)) {$p.Kill();$p.WaitForExit();throw 'Scoped CLI timeout'}
        return @{stdout=$out.GetAwaiter().GetResult();stderr=$err.GetAwaiter().GetResult();exit=$p.ExitCode}
    } finally {$p.Dispose()}
}


function Get-ExactRootLeafNames($Root) {
    $info=[FaddaOwnedIdentity]::Read($Root.handle)
    if (-not $info.Directory -or $info.Reparse -or $info.Identity -cne $Root.info.Identity -or
        $info.FinalPath -ine $Root.info.FinalPath -or -not [FaddaKnownPngProof]::IsExactGuidRoot($info.FinalPath)) {
        throw 'Root name inventory not bound to retained ordinary volume GUID root'
    }
    return ,@([IO.Directory]::EnumerateFileSystemEntries($info.FinalPath) | ForEach-Object {[IO.Path]::GetFileName($_)})
}
function Assert-InitialPngRootNames($Root) {
    $actual=Get-ExactRootLeafNames $Root
    if ($actual.Count -gt 1 -or ($actual.Count -eq 1 -and $actual[0] -cne 'System Volume Information')) {
        throw 'Unexpected fresh fixture root inventory'
    }
    return ,$actual
}
function Assert-PngRootNames($Root,[string[]]$Expected) {
    $actual=Get-ExactRootLeafNames $Root
    if ($actual.Count -ne $Expected.Count) {throw 'Owned root inventory count changed'}
    foreach ($n in $actual) {if ($n -cnotin $Expected) {throw 'Unexpected owned root name'}}
    foreach ($n in $Expected) {if ($n -cnotin $actual) {throw 'Expected owned root name absent'}}
}
function Get-ExactSourcePartitionReceipt($Owned,$Pair,$Geo,[bool]$ReadOnly) {
    if ($Pair.source.letter -cne 'X' -or $Pair.source.filesystem -cne 'NTFS' -or
        $Pair.source.read_only -isnot [bool] -or $Pair.source.read_only -ne $ReadOnly -or
        $Pair.output.letter -cne 'G' -or $Pair.source.disk_number -eq $Pair.output.disk_number) {throw 'Source role/phase not independently qualified'}
    $disk=Get-OwnedDisk $Owned 'GPT' $ReadOnly
    $part=Get-OwnedPartition $Owned $disk
    if ($disk.Number -ne $Pair.source.disk_number -or [string]$disk.UniqueId -cne $Pair.source.disk_id -or
        [string]$part.Guid -cne $Pair.source.partition_id -or $part.DiskNumber -ne $disk.Number) {
        throw 'Source partition not bound to current exact owned disk/GUID'
    }
    if (($part.Offset -isnot [uint64] -and $part.Offset -isnot [long]) -or
        ($part.Size -isnot [uint64] -and $part.Size -isnot [long])) {throw 'Unknown source partition offset or length'}
    if ($part.Offset -le 0 -or $part.Offset -ge 268435456L -or $part.Size -le 0 -or
        $part.Size -gt (268435456L-[long]$part.Offset) -or
        ([long]$part.Offset % [long]$Geo.bytes_per_sector) -ne 0 -or
        ([long]$part.Size % [long]$Geo.bytes_per_sector) -ne 0 -or
        $Geo.bytes_per_cluster -ne 4096 -or $Geo.total_clusters -lt 1 -or $Geo.total_clusters -gt 65536 -or
        [long]$Geo.total_clusters*4096L -gt [long]$part.Size) {throw 'Exact owned source partition extent/geometry bounds not proven'}
    return @{disk_number=[uint32]$disk.Number;disk_id=[string]$disk.UniqueId;partition_id=[string]$part.Guid;
        volume_id=$Pair.source.volume_id;offset=[long]$part.Offset;size=[long]$part.Size}
}
function Assert-ExactSourcePartitionReceipt($Expected,$Actual) {
    if ($null -eq $Expected -or $null -eq $Actual) {throw 'Missing partition receipt'}
    foreach ($field in @('disk_number','disk_id','partition_id','volume_id','offset','size')) {
        if ($Expected[$field] -cne $Actual[$field]) {throw 'Owned source partition extent changed'}
    }
}
function Get-RecheckedPngPair([bool]$RequireEmpty) {
    $p=Assert-OwnedPair $source.volume $output.volume $source $output $true
    $report.pair_rechecks++
    Assert-BoundRoots $p $sourceRoot $outputRoot $sourceFixture $outputFixture
    Assert-BinaryUnchanged $binary
    $currentGeo=Get-BoundSourceGeometry $sourceRoot $p.source
    foreach ($key in @('bytes_per_sector','sectors_per_cluster','bytes_per_cluster','total_clusters')) {
        if ($geo[$key] -ne $currentGeo[$key]) {throw 'Sealed source geometry changed'}
    }
    $part=Get-ExactSourcePartitionReceipt $source $p $currentGeo $true
    Assert-ExactSourcePartitionReceipt $partitionBefore $part
    Assert-PngRootNames $sourceRoot @($sourceBaseline+@('fadda-owner.txt','FaddaRecoveryFixture'))
    Assert-PngRootNames $outputRoot @($outputBaseline+@('fadda-owner.txt','FaddaRecoveryOutput'))
    Read-OwnedSynthetic $sourceRoot $sourceMarker;Read-OwnedSynthetic $outputRoot $outputMarker
    Assert-DeepSourceInventory $sourceFixture $retained[0] $true $geo.total_clusters
    if ($RequireEmpty) {Assert-ReviewOutputCount (Get-BoundReviewOutputCount $outputFixture)}
    return @{pair=$p;partition=$part;geometry=$currentGeo}
}
function Observe-ExactReviewedPngDigest($Review,$Plan) {
    Assert-ExactPngReview $Review $Plan
    $verified=Get-RecheckedPngPair $true
    $p=$verified.pair;$part=$verified.partition
    if (-not $report.positive_review_verified -or -not $report.fixture_deletion_performed -or
        $report.review_launch_attempts -ne 1 -or $report.digest_read_attempts -ne 0 -or $report.save_attempts -ne 0 -or
        -not $p.source.read_only -or $p.source.letter -cne 'X' -or
        $p.source.volume_id -ine $sourceRoot.info.FinalPath -or $p.source.disk_number -eq $p.output.disk_number) {
        throw 'No authority for exact reviewed known-positive SHA-only observation'
    }
    $a=@($Plan.negatives | Where-Object {$_.kind -ceq 'allocated-negative'})
    $d=@($Plan.negatives | Where-Object {$_.kind -ceq 'deleted-negative'})
    if ($a.Count -ne 1 -or $d.Count -ne 1) {throw 'Exact known negative extents unavailable'}
    $readPlan=[FaddaKnownPngProof]::Plan($Plan.positive.lcn,$a[0].lcn,$d[0].lcn,$Plan.horizon,
        $geo.total_clusters,$geo.bytes_per_sector,$geo.bytes_per_cluster,$part.offset,$part.size)
    $report.independent_digest_read_plan=$readPlan
    $report.digest_read_attempts++
    try {
        $digest=[FaddaKnownPngProof]::Observe($p.source.volume_id,$part.disk_number,$part.offset,$part.size,
            $Plan.positive.lcn,$a[0].lcn,$d[0].lcn,$Plan.horizon,$geo.total_clusters,$geo.bytes_per_sector,$geo.bytes_per_cluster)
        $report.known_positive_digest=$digest
        $report.independent_digest_observations=1
    } finally {
        $again=Get-RecheckedPngPair $true
        Assert-ExactSourcePartitionReceipt $part $again.partition
    }
    Assert-ExactKnownPngDigest $digest $readPlan
    $report.known_positive_digest_verified=$true
    return @{digest=$digest;read_plan=$readPlan}
}
function Invoke-ExactReviewedPngSave($Review,$Plan,$Observation) {
    $verified=Get-RecheckedPngPair $true
    $p=$verified.pair
    $gate=@{source=$p.source.letter;output=$p.output.letter;source_read_only=$p.source.read_only
        distinct_owned_roles=($p.source.disk_number -ne $p.output.disk_number -and $p.source.volume_id -cne $p.output.volume_id)
        binary_verified=$true;root_binding_verified=$true;partition_extent_verified=$true;source_inventory_verified=$true;output_empty=$true
        digest_verified=$report.known_positive_digest_verified;review_launch_attempts=$report.review_launch_attempts
        digest_read_attempts=$report.digest_read_attempts;save_attempts=$report.save_attempts;total_clusters=$verified.geometry.total_clusters}
    Assert-KnownPngSaveAdmission $Review $Plan $Observation.digest $Observation.read_plan $gate
    if (-not $report.positive_review_verified -or $report.independent_digest_observations -ne 1) {throw 'Known review/digest receipt not complete'}
    $row=$Review.selected[0]
    # The unchanged product's internal Deep rescan is 250000/500, bounded by
    # the same owned X's independently verified total <=65536, never another volume.
    $report.product_internal_deep_scan_cluster_cap=250000
    $report.product_internal_deep_scan_row_cap=500
    $report.product_internal_owned_x_effective_cluster_cap=[Math]::Min(250000L,[long]$verified.geometry.total_clusters)
    $info=[Diagnostics.ProcessStartInfo]::new()
    $info.FileName=$binary.path;$info.UseShellExecute=$false
    $info.RedirectStandardOutput=$true;$info.RedirectStandardError=$true
    $info.StandardOutputEncoding=[Text.UTF8Encoding]::new($false,$true)
    $info.StandardErrorEncoding=[Text.UTF8Encoding]::new($false,$true)
    $info.WorkingDirectory=$work;$info.CreateNoWindow=$true
    foreach ($arg in @('--undelete-recover','X',$row.id,'G:\FaddaRecoveryOutput')) {$info.ArgumentList.Add($arg)}
    $pProcess=[Diagnostics.Process]::new()
    try {
        $pProcess.StartInfo=$info;$report.save_attempts++;$report.product_save_launch_attempted=$true
        if (-not $pProcess.Start()) {throw 'Known exact reviewed positive save not launched'}
        $report.product_save_launched=$true
        $out=$pProcess.StandardOutput.ReadToEndAsync();$err=$pProcess.StandardError.ReadToEndAsync()
        if (-not $pProcess.WaitForExit(120000)) {$pProcess.Kill();$pProcess.WaitForExit();throw 'Scoped exact save CLI timeout'}
        return @{stdout=$out.GetAwaiter().GetResult();stderr=$err.GetAwaiter().GetResult();exit=$pProcess.ExitCode}
    } finally {$pProcess.Dispose()}
}
function Get-IndependentKnownPngOutput($Plan) {
    Assert-PngRootNames $outputRoot @($outputBaseline+@('fadda-owner.txt','FaddaRecoveryOutput'))
    $entries=@([IO.Directory]::EnumerateFileSystemEntries($outputFixture.info.FinalPath))
    $o=@{count=$entries.Count;exact_path=$false;ordinary_file=$false;name=$null;size=$null;sha256=$null;links=$null;identity=$null;
        volume_serial_match=$false;eof=$false;full_generated_bytes_equal=$false;post_read_identity_verified=$false}
    if ($entries.Count -ne 1) {return $o} # never open unexpected/extra leaves
    $name=[IO.Path]::GetFileName($entries[0]);$o.name=$name
    if ($name -cne $Plan.positive.name) {return $o}
    $path=$outputFixture.info.FinalPath.TrimEnd('\')+'\'+$Plan.positive.name
    if ($entries[0] -ine $path) {return $o}
    $meta=Open-OwnedMetadata $path $false
    try {
        if ($meta.info.FinalPath -ine $path -or $meta.info.Directory -or $meta.info.Reparse -or $meta.info.Links -ne 1) {return $o}
        $file=[IO.FileStream]::new($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
        try {
            $i=[FaddaOwnedIdentity]::Read($file.SafeFileHandle)
            if ($i.FinalPath -ine $path -or $i.Identity -cne $meta.info.Identity -or $i.Directory -or $i.Reparse -or $i.Links -ne 1 -or
                $i.Identity.Substring(0,8) -cne $outputRoot.info.Identity.Substring(0,8)) {return $o}
            $o.exact_path=$true;$o.ordinary_file=$true;$o.volume_serial_match=$true
            $o.links=[long]$i.Links;$o.identity=$i.Identity;$o.size=[long]$i.Size
            if ($i.Size -ne 1820) {return $o} # wrong-sized output never read
            $expected=Get-DeepBytes 'fadda-deep-positive.png'
            $bytes=[byte[]]::new(1820)
            try {
                $position=0
                while ($position -lt 1820) {
                    $count=$file.Read($bytes,$position,1820-$position)
                    if ($count -le 0) {throw 'Exact known ordinary output shorter than expected'}
                    $position+=$count
                }
                if ($file.ReadByte() -ne -1) {throw 'Unexpected trailing byte in exact known output'}
                $o.eof=$true
                $oracle=[FaddaKnownPngProof]::ModelOutput($bytes,$expected)
                $o.sha256=$oracle.Sha256;$o.full_generated_bytes_equal=$oracle.FullGeneratedBytesEqual
                $after=[FaddaOwnedIdentity]::Read($file.SafeFileHandle)
                if ($after.Identity -cne $i.Identity -or $after.FinalPath -ine $path -or $after.Size -ne 1820 -or
                    $after.Directory -or $after.Reparse -or $after.Links -ne 1) {throw 'Output changed during independent verification'}
                $o.post_read_identity_verified=$true
                return $o
            } finally {
                [Array]::Clear($bytes,0,$bytes.Length)
                [Array]::Clear($expected,0,$expected.Length)
            }
        } finally {$file.Dispose()}
    } finally {$meta.handle.Dispose()}
}
function Assert-VerifiedPngOutputStillBound($Observation,$Plan) {
    $entries=@([IO.Directory]::EnumerateFileSystemEntries($outputFixture.info.FinalPath))
    if ($entries.Count -ne 1 -or [IO.Path]::GetFileName($entries[0]) -cne $Plan.positive.name) {throw 'Exact output inventory changed'}
    $path=$outputFixture.info.FinalPath.TrimEnd('\')+'\'+$Plan.positive.name
    if ($entries[0] -ine $path) {throw 'Exact output path changed'}
    $m=Open-OwnedMetadata $path $false
    try {
        if ($m.info.Identity -cne $Observation.identity -or $m.info.FinalPath -ine $path -or
            $m.info.Size -ne 1820 -or $m.info.Directory -or $m.info.Reparse -or $m.info.Links -ne 1) {
            throw 'Independently verified output identity changed'
        }
    } finally {$m.handle.Dispose()}
}

$report = [ordered]@{
    commit_sha = $head; run_id = $env:GITHUB_RUN_ID; run_attempt = $env:GITHUB_RUN_ATTEMPT
    nonce = $nonce; system_drive = $env:SystemDrive; runner_environment = $RunnerEnvironment
    scope = 'one owned NTFS Deep exact known 1820-byte synthetic PNG positive save'
    integrated_source_sha = $parent; fixture_deletion_performed = $false; raw_review_attempted = $false; review_launch_attempts = 0; save_attempts = 0; product_launch_attempted = $false; product_launched = $false; deleted_declared = @(); scanned_rows = $null; qualified_review_rows = @(); skips = @(); output_entries_after_review = $null; allocated_negative_preserved = $false; deleted_negative_absent = $false; allocated_negative_absent = $false; positive_review_verified = $false; recovered_bytes_verified = $false; digest_read_attempts = 0; independent_digest_observations = 0; known_positive_digest_verified = $false; other_raw_observations = 0; output_digest = $null; scan_horizon = $null; product_save_launch_attempted = $false; product_save_launched = $false; output_oracle = $null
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
    $sourceBaseline=Assert-InitialPngRootNames $sourceRoot
    $outputBaseline=Assert-InitialPngRootNames $outputRoot
    $report.source_root_baseline=$sourceBaseline
    $report.output_root_baseline=$outputBaseline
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
    $partitionBefore=Get-ExactSourcePartitionReceipt $source $pair $geo $false
    $report.source_partition_extent=$partitionBefore
    Assert-PngRootNames $sourceRoot @($sourceBaseline+@('fadda-owner.txt','FaddaRecoveryFixture'))
    Assert-PngRootNames $outputRoot @($outputBaseline+@('fadda-owner.txt','FaddaRecoveryOutput'))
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
        $currentPart=Get-ExactSourcePartitionReceipt $source $pair $geo $false
        Assert-ExactSourcePartitionReceipt $partitionBefore $currentPart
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
    $partitionSealed=Get-ExactSourcePartitionReceipt $source $pair $sealedGeo $true
    Assert-ExactSourcePartitionReceipt $partitionBefore $partitionSealed
    $report.source_sealed_partition_extent=$partitionSealed
    Assert-PngRootNames $sourceRoot @($sourceBaseline+@('fadda-owner.txt','FaddaRecoveryFixture'))
    Assert-PngRootNames $outputRoot @($outputBaseline+@('fadda-owner.txt','FaddaRecoveryOutput'))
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
    try {$deep=Invoke-BoundedDeepReview $binary $plan $pair $sourceRoot $outputRoot $sourceFixture $outputFixture}
    finally {
        $pair=Assert-OwnedPair $source.volume $output.volume $source $output $true
        $report.pair_rechecks++
        Assert-BoundRoots $pair $sourceRoot $outputRoot $sourceFixture $outputFixture
        Assert-BinaryUnchanged $binary
        Assert-DeepSourceInventory $sourceFixture $retained[0] $true $geo.total_clusters
        Read-OwnedSynthetic $sourceRoot $sourceMarker;Read-OwnedSynthetic $outputRoot $outputMarker
        $report.output_entries_after_review=Get-BoundReviewOutputCount $outputFixture
        Assert-ReviewOutputCount $report.output_entries_after_review
    }
    $report.review_exit=$deep.exit
    $report.review_stderr_empty=($deep.stderr -ceq '')
    if ($deep.exit -ne 0 -or $deep.stderr -ne '') {throw 'Deep CLI returned failure or diagnostic'}
    $review=Select-DeepRow $deep.stdout $plan
    $report.review_header=@($deep.stdout -split '\r?\n' | Where-Object {$_ -ne ''})[0]
    $report.scanned_rows=$review.row_count;$report.qualified_review_rows=$review.selected;$report.skips=$review.skips
    $report.unknown_rows_not_selected=$review.ignored_unknown
    $report.deleted_negative_absent=$true
    $report.allocated_negative_absent=$true
    Assert-ExactPngReview $review $plan
    $report.positive_review_verified=$true
    $report.phase='exact-reviewed-positive-sha-only'
    $digestEvidence=Observe-ExactReviewedPngDigest $review $plan
    $report.phase='one-exact-reviewed-positive-save'
    try {
        $save=Invoke-ExactReviewedPngSave $review $plan $digestEvidence
    } finally {
        $verifiedAfterSave=Get-RecheckedPngPair $false
        $report.output_entries_after_save=Get-BoundReviewOutputCount $outputFixture
    }
    $report.save_exit=$save.exit
    $report.save_stderr_empty=($save.stderr -ceq '')
    $expectedReceipt='OK: G:\FaddaRecoveryOutput\'+$plan.positive.name+' | 1820 bytes | sha256='+$KnownPngSha
    if ($save.exit -ne 0 -or $save.stderr -cne '' -or
        $save.stdout.TrimEnd([char]13,[char]10) -cne $expectedReceipt) {throw 'Exact scoped save CLI receipt did not qualify'}
    $report.save_receipt=$expectedReceipt
    $report.phase='independent-one-known-ordinary-output'
    $observation=Get-IndependentKnownPngOutput $plan
    $report.output_observation=$observation
    Assert-ExactPngSaveReceipt $save $observation $plan
    $final=Get-RecheckedPngPair $false
    Assert-VerifiedPngOutputStillBound $observation $plan
    $report.output_entries_after_final_recheck=Get-BoundReviewOutputCount $outputFixture
    if ($report.output_entries_after_final_recheck -ne 1 -or $report.review_launch_attempts -ne 1 -or
        $report.digest_read_attempts -ne 1 -or $report.independent_digest_observations -ne 1 -or
        -not $report.known_positive_digest_verified -or $report.save_attempts -ne 1 -or
        -not $report.product_save_launched -or $report.other_raw_observations -ne 0) {
        throw 'Scope or receipt inconsistent with one exact known positive save'
    }
    $report.recovered_bytes_verified=$true
    $report.output_digest=$observation.sha256
    $report.output_oracle=@{exact_matches=1;wrong_bytes=0;negative_saves=0;unexpected_saves=0;duplicate_saves=0;disallowed_saves=0;full_generated_bytes_equal=$true}
    $report.phase='verified-exact-known-save'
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
if (-not $failure -and $report.phase -ceq 'verified-exact-known-save' -and $report.detaches -eq 3) {
    $report.completed = $true
}
$report | ConvertTo-Json -Depth 7 | Write-Output
if (-not $report.completed) { throw 'Owned packaged exact known Deep PNG save not qualified; see scoped receipt' }
Write-Output 'OWNED_PACKAGED_DEEP_PNG_EXACT_KNOWN_SAVE_PASS'
