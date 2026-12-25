# One isolated hosted Windows FAT/exFAT metadata-only acceptance. No payload extraction, save or preview.
# Exact newly created synthetic source/output VHDX pair only; no real/user/system disk.
param([switch]$SelfTest, [switch]$Acceptance, [string]$RunnerEnvironment)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
. (Join-Path $PSScriptRoot 'recovery_owned_fixture_guard.ps1')

$FixtureFs = 'exFAT'
$FixtureLabel = 'FADDAEXF'
$FixtureCluster = 4096
$FixturePositive = 'تقرير.txt'
$FixtureAlias = 'تقرير.txt'
$FixtureExfat = $FixtureFs -ceq 'exFAT'
$FixtureSize = 7600L
$FixtureHash = 'c00b5fa21ba109ef30f7c06c2244fda8d87cc39c4610396cc1dec0c66a021c14'
$NegativeHash = 'ddeb278275163054e0360b9bdb41f9316859b5b75b001b84ba388480eabb6b12'
$ProvenanceNote = "NOTE: '-' in the original-path field means unverified or unavailable. Names on those rows are residual or generated labels, not confirmed originals."
Add-Type -TypeDefinition @'

using System;
using System.Text;
using System.Runtime.InteropServices;
using System.ComponentModel;
using System.Text.RegularExpressions;
using Microsoft.Win32.SafeHandles;

// This private fixture adapter is only enabled behind the hosted owned-pair gate.
// It cannot write a device or inspect payload bytes. The only device reads are
// exact 512-byte boot metadata and the complete first root cluster.
public static class FaddaFatRootProof {
    public sealed class Geometry {
        public long RootOffset, VolumeBytes;
        public int RootBytes;
        public uint RootCluster, ClusterCount;
    }
    public sealed class Evidence {
        public Geometry Geometry;
        public int Slot;
        public uint FirstCluster;
        public ulong Size, ValidSize;
        public string Name;
        public bool Deleted;
    }
    static void Need(bool v) { if (!v) throw new InvalidOperationException("Unqualified exact synthetic root metadata"); }
    static ushort U16(byte[] b,int p) {return BitConverter.ToUInt16(b,p);}
    static uint U32(byte[] b,int p) {return BitConverter.ToUInt32(b,p);}
    static ulong U64(byte[] b,int p) {return BitConverter.ToUInt64(b,p);}
    static string Ascii(byte[] b,int p,int n) {return Encoding.ASCII.GetString(b,p,n);}
    static bool Same(byte[] b,int p,string s) {
        for(int i=0;i<s.Length;i++) if(b[p+i]!=(byte)s[i]) return false;
        return true;
    }
    public static Geometry ParseBoot(byte[] b, bool exfat, long partitionBytes, long partitionOffset) {
        Need(b.Length==512 && b[510]==0x55 && b[511]==0xaa);
        Need(partitionBytes>0 && partitionBytes<=268435456 && (partitionBytes%512)==0 &&
            partitionOffset>0 && partitionOffset<268435456 && partitionOffset%512==0 &&
            partitionOffset+partitionBytes<=268435456);
        checked {
            ulong sectors, firstData; uint root, clusters; int spc;
            if (exfat) {
                Need(Same(b,3,"EXFAT   ") && b[108]==9 && b[109]==3 && b[110]==1);
                Need(U64(b,64)==(ulong)partitionOffset/512);
                sectors=U64(b,72);firstData=U32(b,88);
                clusters=U32(b,92);root=U32(b,96);spc=8;
                Need(firstData>0 && clusters>0 && firstData+(ulong)clusters*(ulong)spc<=sectors);
            } else {
                Need(Same(b,82,"FAT32   ") && U16(b,11)==512 && b[13]==4 &&
                    U16(b,14)>0 && b[16]>0 && U16(b,17)==0 && U16(b,19)==0 &&
                    U16(b,22)==0 && U32(b,36)>0);
                sectors=U32(b,32);
                firstData=(ulong)U16(b,14)+(ulong)b[16]*U32(b,36);
                Need(sectors>firstData);
                clusters=(uint)((sectors-firstData)/4);root=U32(b,44);spc=4;
                Need(clusters>=65527);
            }
            Need(sectors>0 && sectors<=(ulong)partitionBytes/512 && root>=2 && root<=((ulong)clusters+1));
            ulong off=(firstData+(root-2)*(ulong)spc)*512;
            int len=spc*512;
            Need(off>=512 && off%512==0 && off+(ulong)len<=sectors*512 &&
                 off+(ulong)len<=33554432 && off+(ulong)len<=(ulong)partitionBytes);
            return new Geometry{RootOffset=(long)off,RootBytes=len,VolumeBytes=(long)(sectors*512),
                 RootCluster=root,ClusterCount=clusters};
        }
    }
    public static Evidence ParseRoot(byte[] b, Geometry g, bool exfat, bool deleted) {
        Need(g!=null && b.Length==g.RootBytes && b.Length==(exfat?4096:2048));
        Evidence found=null;
        int deletedEntries=0;
        for(int i=0;i<b.Length/32;i++) {
            int p=i*32; byte type=b[p];
            if(type==0) break;
            if(!exfat) {
                if(type==0xe5) deletedEntries++;
                bool nameMatch=deleted
                  ? type==0xe5 && Same(b,p+1,"ROP    TXT")
                  : Same(b,p,"DROP    TXT");
                if(!nameMatch) continue;
                Need(found==null && (b[p+11]&0x18)==0 && b[p+11]!=0x0f && b[p+12]==0);
                uint c=((uint)U16(b,p+20)<<16)|U16(b,p+26);
                uint size=U32(b,p+28);
                Need(c>=2 && c<=(ulong)g.ClusterCount+1 && size==7600 && size>g.RootBytes);
                found=new Evidence{Geometry=g,Slot=i,FirstCluster=c,Size=size,ValidSize=size,
                    Name=deleted?"_ROP.txt":"DROP.TXT",Deleted=deleted};
            } else {
                if(type==0x05) deletedEntries++;
                if(type!=0x85 && type!=0x05) {
                    // Active filesystem metadata entries are allowed; a stray
                    // deleted secondary is not accepted as part of another set.
                    Need((type&0x80)!=0);
                    continue;
                }
                int n=b[p+1]; Need(n>=2 && i+n<b.Length/32);
                int stream=p+32, name=p+64;
                bool thisDeleted=type==0x05;
                Need(b[stream]==(thisDeleted?0x40:0xc0));
                int nameLen=b[stream+3];
                if(n==2 && nameLen==9 && b[name]==(thisDeleted?0x41:0xc1)) {
                    string value=new UnicodeEncoding(false,false,true).GetString(b,name+2,nameLen*2);
                    if(value=="تقرير.txt" && thisDeleted==deleted) {
                        Need(found==null && (U16(b,p+4)&0x10)==0);
                        uint c=U32(b,stream+20);
                        ulong size=U64(b,stream+24), valid=U64(b,stream+8);
                        Need(c>=2 && c<=(ulong)g.ClusterCount+1 && size==7600 && valid==size && size>(ulong)g.RootBytes);
                        found=new Evidence{Geometry=g,Slot=i,FirstCluster=c,Size=size,ValidSize=valid,
                            Name=value,Deleted=deleted};
                    }
                }
                i+=n;
            }
        }
        Need(found!=null && deletedEntries==(deleted?1:0));
        return found;
    }
    public static void AssertTransition(Evidence before,Evidence after,bool exfat) {
        Need(before!=null && after!=null && !before.Deleted && after.Deleted &&
            before.Geometry.RootOffset==after.Geometry.RootOffset && before.Geometry.RootBytes==after.Geometry.RootBytes &&
            before.Geometry.VolumeBytes==after.Geometry.VolumeBytes && before.Geometry.RootCluster==after.Geometry.RootCluster &&
            before.Geometry.ClusterCount==after.Geometry.ClusterCount &&
            before.Slot==after.Slot && before.FirstCluster==after.FirstCluster &&
            before.Size==7600 && before.Size==after.Size && before.ValidSize==after.ValidSize &&
            before.Name==(exfat?"تقرير.txt":"DROP.TXT") &&
            after.Name==(exfat?"تقرير.txt":"_ROP.txt"));
    }
    [DllImport("kernel32.dll",CharSet=CharSet.Unicode,ExactSpelling=true,SetLastError=true)]
    static extern SafeFileHandle CreateFileW(string path,uint access,uint share,IntPtr sa,uint creation,uint flags,IntPtr template);
    [DllImport("kernel32.dll",SetLastError=true)]
    static extern bool DeviceIoControl(SafeFileHandle h,uint code,IntPtr input,uint inSize,[Out] byte[] output,uint outSize,out uint done,IntPtr ov);
    [DllImport("kernel32.dll",SetLastError=true)]
    static extern bool SetFilePointerEx(SafeFileHandle h,long distance,out long position,uint method);
    [DllImport("kernel32.dll",SetLastError=true)]
    static extern bool ReadFile(SafeFileHandle h,IntPtr buffer,uint length,out uint done,IntPtr ov);
    [DllImport("kernel32.dll",SetLastError=true)]
    static extern IntPtr VirtualAlloc(IntPtr addr,UIntPtr size,uint type,uint protection);
    [DllImport("kernel32.dll",SetLastError=true)]
    static extern bool VirtualFree(IntPtr addr,UIntPtr size,uint type);
    static void Win(bool ok) {if(!ok) throw new Win32Exception(Marshal.GetLastWin32Error(),"Exact owned metadata observation failed");}
    static void CheckExtent(SafeFileHandle h,uint disk,long offset,long length) {
        byte[] ext=new byte[32];uint done;
        Win(DeviceIoControl(h,0x00560000,IntPtr.Zero,0,ext,(uint)ext.Length,out done,IntPtr.Zero));
        // The Windows x64 VOLUME_DISK_EXTENTS layout: count + aligned DISK_EXTENT.
        Need(done==32 && U32(ext,0)==1 && U32(ext,8)==disk &&
             BitConverter.ToInt64(ext,16)==offset && BitConverter.ToInt64(ext,24)==length);
    }
    static byte[] ExactMetadataRead(SafeFileHandle h,long offset,int length) {
        Need(offset>=0 && offset%512==0 && (length==512 || length==2048 || length==4096) &&
            offset+length<=33554432);
        IntPtr aligned=VirtualAlloc(IntPtr.Zero,new UIntPtr((uint)length),0x3000,4);
        Win(aligned!=IntPtr.Zero);
        try {
            long pos;uint done;
            Win(SetFilePointerEx(h,offset,out pos,0));Need(pos==offset);
            Win(ReadFile(h,aligned,(uint)length,out done,IntPtr.Zero));Need(done==length);
            byte[] data=new byte[length];Marshal.Copy(aligned,data,0,length);
            return data;
        } finally {VirtualFree(aligned,UIntPtr.Zero,0x8000);}
    }
    public static Evidence Observe(string ownedGuid,uint disk,long offset,long length,bool exfat,bool deleted) {
        Need(Regex.IsMatch(ownedGuid,@"^\\\\\?\\Volume\{[0-9a-fA-F-]{36}\}\\$"));
        Need(offset>0 && offset%512==0 && length>0 && length%512==0 &&
             offset<=268435456 && length<=268435456 && offset+length<=268435456);
        // Read-only volume GUID (NOT a physical disk or arbitrary supplied path).
        using(var h=CreateFileW(ownedGuid.TrimEnd('\\'),0x80000000,3,IntPtr.Zero,3,0,IntPtr.Zero)) {
            Win(!h.IsInvalid);
            CheckExtent(h,disk,offset,length);
            Geometry g=ParseBoot(ExactMetadataRead(h,0,512),exfat,length,offset);
            Evidence e=ParseRoot(ExactMetadataRead(h,g.RootOffset,g.RootBytes),g,exfat,deleted);
            CheckExtent(h,disk,offset,length);
            return e;
        }
    }
}

'@
function Assert-ExpectedReview([string]$Stdout,[string]$Stderr,[int]$Exit,$Expected) {
    if ($Exit -ne 0 -or $Stderr.TrimEnd([char]13,[char]10) -cne $ProvenanceNote) {throw 'Wrong exact review provenance/exit receipt'}
    $lines=@($Stdout.TrimEnd([char]13,[char]10) -split '\r?\n')
    if ($lines.Count -ne 2 -or $lines[0] -cnotmatch '^UNDELETE QUICK \(X:\): recoverable=0 partial=0 unrecoverable=1 \(\d+ ms\)$') {throw 'Not exactly one unavailable owned metadata row'}
    $expectedId=if ($FixtureExfat) {"exfat-$($Expected.Slot)-$($Expected.FirstCluster)"} else {"fat32-$($Expected.Slot)-$($Expected.FirstCluster)"}
    if ($lines[1] -cne "  $expectedId | unrecoverable | 7600 bytes | $FixtureAlias | -") {throw 'Row mismatch, not exact independent metadata proof'}
    return @{id=$expectedId;status='unrecoverable';size=7600;name=$FixtureAlias;path='-';eligible=0;rows=1}
}
function Set-U16([byte[]]$B,[int]$P,[uint16]$V) {[BitConverter]::GetBytes($V).CopyTo($B,$P)}
function Set-U32([byte[]]$B,[int]$P,[uint32]$V) {[BitConverter]::GetBytes($V).CopyTo($B,$P)}
function Set-U64([byte[]]$B,[int]$P,[uint64]$V) {[BitConverter]::GetBytes($V).CopyTo($B,$P)}
function Test-FixedMetadataModel {
    $checks=0
    foreach ($ex in @($false,$true)) {
        $b=[byte[]]::new(512);$b[510]=0x55;$b[511]=0xaa
        if ($ex) {
            [Text.Encoding]::ASCII.GetBytes('EXFAT   ').CopyTo($b,3)
            Set-U64 $b 64 2048;Set-U64 $b 72 500000;Set-U32 $b 88 2048;Set-U32 $b 92 62000;Set-U32 $b 96 2
            $b[108]=9;$b[109]=3;$b[110]=1
        } else {
            [Text.Encoding]::ASCII.GetBytes('FAT32   ').CopyTo($b,82)
            Set-U16 $b 11 512;$b[13]=4;Set-U16 $b 14 32;$b[16]=2;Set-U32 $b 32 500000;Set-U32 $b 36 1024;Set-U32 $b 44 2
        }
        $g=[FaddaFatRootProof]::ParseBoot($b,$ex,260000256L,1048576L)
        $r=[byte[]]::new($g.RootBytes)
        if ($ex) {
            $r[0]=0x85;$r[1]=2;Set-U16 $r 4 0x20
            $r[32]=0xc0;$r[35]=9;Set-U64 $r 40 7600;Set-U32 $r 52 20;Set-U64 $r 56 7600
            $r[64]=0xc1;[Text.Encoding]::Unicode.GetBytes('تقرير.txt').CopyTo($r,66)
        } else {
            [Text.Encoding]::ASCII.GetBytes('DROP    TXT').CopyTo($r,0);$r[11]=0x20
            Set-U16 $r 26 20;Set-U32 $r 28 7600
        }
        $live=[FaddaFatRootProof]::ParseRoot($r,$g,$ex,$false)
        $d=[byte[]]$r.Clone();if ($ex) {$d[0]=0x05;$d[32]=0x40;$d[64]=0x41} else {$d[0]=0xe5}
        $gone=[FaddaFatRootProof]::ParseRoot($d,$g,$ex,$true)
        [FaddaFatRootProof]::AssertTransition($live,$gone,$ex);$checks+=3
        foreach ($fault in @('wrong-geometry','unsealed-metadata','clipped','wrong-name','wrong-size','wrong-cluster','extra-deletion','moved-cluster')) {
            $denied=$false;$bad=[byte[]]$d.Clone();$bb=[byte[]]$b.Clone()
            switch ($fault) {
                'wrong-geometry' {$bb[510]=0}
                'clipped' {$bad=[byte[]]::new(32)}
                'wrong-name' {if ($ex) {$bad[66]=0x41;$bad[67]=0} else {$bad[1]=0x41}}
                'wrong-size' {if ($ex) {Set-U64 $bad 56 7601} else {Set-U32 $bad 28 7601}}
                'wrong-cluster' {if ($ex) {Set-U32 $bad 52 0} else {Set-U16 $bad 26 0}}
                'extra-deletion' {if ($ex) {[Array]::Copy($d,0,$bad,96,96)} else {[Array]::Copy($d,0,$bad,32,32)}}
                'moved-cluster' {if ($ex) {Set-U32 $bad 52 21} else {Set-U16 $bad 26 21}}
            }
            try {
                switch ($fault) {
                    'wrong-geometry' {[void][FaddaFatRootProof]::ParseBoot($bb,$ex,260000256L,1048576L)}
                    'unsealed-metadata' {[void][FaddaFatRootProof]::ParseRoot($r,$g,$ex,$true)}
                    'moved-cluster' {$m=[FaddaFatRootProof]::ParseRoot($bad,$g,$ex,$true);[FaddaFatRootProof]::AssertTransition($live,$m,$ex)}
                    default {[void][FaddaFatRootProof]::ParseRoot($bad,$g,$ex,$true)}
                }
            } catch {$denied=$true}
            if (-not $denied) {throw "Inert metadata fault admitted: $fault"}
            $checks++
        }
    }
    $e=@{Slot=5;FirstCluster=20}
    $id=if ($FixtureExfat) {'exfat-5-20'} else {'fat32-5-20'}
    $header='UNDELETE QUICK (X:): recoverable=0 partial=0 unrecoverable=1 (1 ms)'
    $line="  $id | unrecoverable | 7600 bytes | $FixtureAlias | -"
    $nl=[Environment]::NewLine;$valid=$header+$nl+$line
    [void](Assert-ExpectedReview $valid ($ProvenanceNote+$nl) 0 $e);$checks++
    foreach ($bad in @($header,($valid+$nl+$line),$valid.Replace('X:','G:'),$valid.Replace('7600 bytes','7601 bytes'),$valid.Replace($id,$id+'1'),$valid.Replace('unrecoverable |','recoverable |'),$valid.Replace(' | -',' | X:\Other'))) {
        $denied=$false;try {[void](Assert-ExpectedReview $bad $ProvenanceNote 0 $e)} catch {$denied=$true}
        if (-not $denied) {throw 'Bad synthetic review admitted'};$checks++
    }
    foreach ($err in @('',($ProvenanceNote+$nl+'ERR: any failure'))) {
        $denied=$false;try {[void](Assert-ExpectedReview $valid $err 0 $e)} catch {$denied=$true}
        if (-not $denied) {throw 'Different synthetic diagnostic admitted'};$checks++
    }
    Write-Output "OWNED_FAT_METADATA_MODEL_CASES=$checks"
}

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
    if ($null -eq $Expected -or $null -eq $Observed -or $SystemDrive -cnotmatch '^[A-Z]:$') {throw 'Missing volume identity'}
    foreach ($v in @($Expected, $Observed)) {
        if ($v.letter -cnotin @('X','G') -or ($v.letter + ':') -eq $SystemDrive -or
            -not $v.image_file_id -or -not $v.disk_id -or -not $v.partition_id -or -not $v.volume_id -or -not $v.label) {
            throw 'Unqualified owned volume identity'
        }
        if (($v.letter -ceq 'X' -and ($v.filesystem -cne $FixtureFs -or $v.label -cne $FixtureLabel -or $v.allocation -ne $FixtureCluster -or $v.logical_sector -ne 512)) -or
            ($v.letter -ceq 'G' -and ($v.filesystem -cne 'NTFS' -or $v.label -cne 'FaddaRecoveryOut'))) {throw 'Unqualified exact role filesystem/geometry'}
        foreach ($k in @('logical_sector','partition_offset','partition_size','allocation','volume_size')) {
            if (($v[$k] -isnot [int] -and $v[$k] -isnot [long]) -or $v[$k] -le 0) {throw 'Unmeasured role geometry'}
        }
        if ($v.partition_offset -gt 268435456L -or $v.partition_size -gt 268435456L -or
            $v.partition_offset + $v.partition_size -gt 268435456L -or
            $v.partition_offset % 512 -ne 0 -or $v.partition_size % 512 -ne 0 -or
            $v.volume_size -gt $v.partition_size) {throw 'Unqualified owned role bounds'}
    }
    foreach ($key in @('letter','image_file_id','disk_id','partition_id','volume_id','label','filesystem','logical_sector','partition_offset','partition_size','allocation','volume_size')) {
        if ($Expected[$key] -cne $Observed[$key]) {throw "Owned volume identity changed: $key"}
    }
}
function Assert-RunnerAncestorFlags($Flags) {
    Assert-RecoveryFlag $Flags 'same_component' $true
    Assert-RecoveryFlag $Flags 'directory_info' $true
    Assert-RecoveryFlag $Flags 'directory_attribute' $true
    Assert-RecoveryFlag $Flags 'provider_container_true' $true
    Assert-RecoveryFlag $Flags 'reparse_attribute' $false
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
        label = $FixtureLabel; filesystem = $FixtureFs; logical_sector = 512L; partition_offset = 1048576L; partition_size = 260000256L; allocation = [long]$FixtureCluster; volume_size=250000000L }
    Assert-OwnedVolumeReceipt $v $v 'C:'
    foreach ($field in @('letter','image_file_id','disk_id','partition_id','volume_id','label','filesystem','logical_sector','partition_offset','partition_size','allocation','volume_size')) {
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
    Write-Output "OWNED_PROVISION_GUARD_CASES=$($cases.Count + 14 + $ancestorCases.Count + 2)"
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
    Test-FixedMetadataModel
    return
}

if (-not $Acceptance -or -not $IsWindows -or $RunnerEnvironment -cne 'github-hosted' -or
    $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:RUNNER_OS -cne 'Windows' -or
    $env:RUNNER_ARCH -cne 'X64' -or $env:GITHUB_ACTIONS -cne 'true' -or
    $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or
    $env:GITHUB_REF -cne 'refs/heads/dot/fadda-exfat-owned-root-review-20261225' -or
    $env:GITHUB_WORKFLOW_REF -cne '6oody/fadda/.github/workflows/exfat-owned-root-review.yml@refs/heads/dot/fadda-exfat-owned-root-review-20261225' -or
    $env:GITHUB_EVENT_NAME -cne 'push' -or $env:GITHUB_SHA -cnotmatch '^[0-9a-f]{40}$' -or
    $env:GITHUB_WORKFLOW_SHA -cne $env:GITHUB_SHA -or $env:GITHUB_RUN_ID -cnotmatch '^[1-9][0-9]*$' -or
    $env:GITHUB_RUN_ATTEMPT -cnotmatch '^[1-9][0-9]*$' -or $env:SystemDrive -cnotmatch '^[A-Z]:$' -or
    $env:SystemDrive -in @('G:', 'X:')) { throw 'Not the isolated authorized packaged recovery fixture workflow' }
$head = (& git -C (Split-Path -Parent $PSScriptRoot) rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $head -cne $env:GITHUB_SHA) { throw 'Checkout identity mismatch' }
$parent = (& git -C (Split-Path -Parent $PSScriptRoot) rev-parse 'HEAD^' | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $parent -cne '4a104bc7364480fa0094164af42084ca6fdccee0') {
    throw 'Not the exact verified integrated source parent'
}
$changed=@(& git -C (Split-Path -Parent $PSScriptRoot) diff --name-only HEAD^ HEAD)
if ($LASTEXITCODE -ne 0) {throw 'Cannot verify changed paths'}
$allowed=@('.github/workflows/exfat-owned-root-review.yml','docs/wayfinder/exfat-owned-root-review.md',
    'windows-fadda/scripts/recovery_owned_fixture_guard.ps1','windows-fadda/scripts/exfat_owned_root_review.ps1')
if ($changed.Count -ne $allowed.Count) {throw 'Unexpected acceptance-branch changes'}
foreach ($name in $changed) {if ($name -cnotin $allowed) {throw 'Product source differs from integrated SHA'}}
$tracked=@(& git -C (Split-Path -Parent $PSScriptRoot) status --porcelain --untracked-files=no)
if ($LASTEXITCODE -ne 0 -or $tracked.Count -ne 0) {throw 'Tracked snapshot not clean'}
$pins=@{
    'windows-fadda/crates/fadda-undelete/src/fat.rs'='de4b4b284f52395872313fbeafedd0e9f1219917'
    'windows-fadda/crates/fadda-undelete/src/lib.rs'='98620accc37cb6da524bb0f22824bde1e2b11592'
    'windows-fadda/crates/fadda-undelete/src/mft_stream.rs'='1763fce3981e8fa32d1f207ef4807af6fe323e62'
    'windows-fadda/crates/fadda-cli/src/main.rs'='1204091acc71ce8fe337f9a7b41791864d39c518'
    'windows-fadda/scripts/recovery_owned_fixture_guard.ps1'='fd7047f9214ce965e2120dcbb0edc4bef72bd800'
}
foreach ($path in $pins.Keys) {
    $blob=(& git -C (Split-Path -Parent $PSScriptRoot) rev-parse ("HEAD:"+$path) | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $blob -cne $pins[$path]) {throw 'Pinned source/guard blob mismatch'}
}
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
$work = $env:RUNNER_TEMP + '\fadda-recovery-acceptance-' + $nonce
if (Test-Path -LiteralPath $work) { throw 'Refusing existing fixture directory' }
[void](New-Item -ItemType Directory -Path $work -ErrorAction Stop)

# Ordinary owned file/directory handles. The separately bounded metadata adapter has read-only exact volume scope.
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
    $fs=if ($Owned.letter -ceq 'X' -and $Owned.label -ceq $FixtureLabel) {$FixtureFs} elseif ($Owned.letter -ceq 'G' -and $Owned.label -ceq 'FaddaRecoveryOut') {'NTFS'} else {throw 'Unknown exact role'}
    if ($v.FileSystemLabel -cne $Owned.label -or $v.FileSystem -cne $fs -or
        [string]$v.DriveLetter -cne $Owned.letter -or ($Owned.letter + ':') -eq $env:SystemDrive -or
        $uid -cnotmatch '^\\\\\?\\Volume\{[0-9a-fA-F-]{36}\}\\$') {
        throw 'Expected bound non-system exact role volume GUID unavailable'
    }
    $snapshot=@{ letter = $Owned.letter; label = $Owned.label; filesystem = $fs
        image_file_id = $Owned.held.info.Identity; disk_id = [string]$disk.UniqueId
        partition_id = [string]$partition.Guid; volume_id = $uid; disk_number = $disk.Number
        read_only = $ReadOnly; logical_sector=[long]$disk.LogicalSectorSize
        partition_offset=[long]$partition.Offset;partition_size=[long]$partition.Size
        allocation=[long]$v.AllocationUnitSize;volume_size=[long]$v.Size }
    Assert-OwnedVolumeReceipt $snapshot $snapshot $env:SystemDrive
    return $snapshot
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
    if ($Leaf -cne 'FaddaRecoveryOutput') { throw 'Not a fixed fixture directory' }
    $path = $Parent.info.FinalPath.TrimEnd('\') + '\' + $Leaf
    if ($Create) { [FaddaOwnedIdentity]::CreateDirectoryExclusive($path) }
    $child = Open-OwnedMetadata $path $true
    if ($child.info.FinalPath -ine $path) { $child.handle.Dispose(); throw 'Child directory identity not under bound volume root' }
    return $child
}
function Write-OwnedSynthetic($Root, [string]$Leaf, [byte[]]$Bytes) {
    if ($Leaf -cnotin @($FixturePositive,'KEEP.DAT','FADDAOWN.TXT','fadda-owner.txt')) {throw 'Not a predeclared fixed fixture leaf'}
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


function Remove-OwnedPositive($Root,$Record) {
    if ($Record.name -cne $FixturePositive -or $Record.size -ne $FixtureSize -or $Record.sha256 -cne $FixtureHash -or $Root.info.FinalPath -ine $source.volume.volume_id) {throw 'Refusing deletion outside exact owned single positive declaration'}
    $path=$Root.info.FinalPath.TrimEnd('\')+'\'+$Record.name
    $h=[FaddaOwnedIdentity]::OpenOwnedDelete($path)
    $f=$null
    try {
        $i=[FaddaOwnedIdentity]::Read($h)
        if ($i.FinalPath -ine $path -or $i.Directory -or $i.Reparse -or $i.Links -ne 1 -or $i.Identity -cne $Record.identity -or $i.Size -ne $Record.size) {throw 'Positive deletion identity not exact'}
        $f=[IO.FileStream]::new($h,[IO.FileAccess]::Read)
        $hash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($f)).ToLowerInvariant()
        if ($hash -cne $Record.sha256) {throw 'Positive deletion hash mismatch'}
        [FaddaOwnedIdentity]::DeleteExactOnClose($h)
    } finally {if ($null -ne $f) {$f.Dispose()};$h.Dispose()}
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

function Get-RootLeafNames($Root) {
    return ,@([IO.Directory]::EnumerateFileSystemEntries($Root.info.FinalPath) | ForEach-Object {[IO.Path]::GetFileName($_)})
}
function Assert-InitialRootNames($Root) {
    $actual=Get-RootLeafNames $Root
    # Only the standard ordinary-volume housekeeping name may be present; no
    # inspection of its children/contents, and it is never deleted or modified.
    if ($actual.Count -gt 1 -or ($actual.Count -eq 1 -and $actual[0] -cne 'System Volume Information')) {throw 'Unexpected prefixture root inventory'}
    return ,$actual
}
function Assert-RootNames($Root,[string[]]$Expected) {
    $actual=Get-RootLeafNames $Root
    if ($actual.Count -ne $Expected.Count) {throw 'Root inventory count changed'}
    foreach ($n in $actual) {if ($n -cnotin $Expected) {throw 'Unexpected root inventory member'}}
    foreach ($n in $Expected) {if ($n -cnotin $actual) {throw 'Expected root inventory member missing'}}
}
function Assert-EmptyOutput {
    Assert-RootNames $outputRoot @($outputBaseline+@('fadda-owner.txt','FaddaRecoveryOutput'))
    if (@([IO.Directory]::EnumerateFileSystemEntries($outputFixture.info.FinalPath)).Count -ne 0) {throw 'Owned output directory not empty'}
}
function Assert-BoundRoots($Pair,$SourceRoot,$OutputRoot,$OutputFixture) {
    foreach ($role in @('source','output')) {
        $root=if ($role -ceq 'source') {$SourceRoot} else {$OutputRoot}
        $fresh=Open-OwnedVolumeRoot $Pair[$role]
        try {
            if ($fresh.info.Identity -cne $root.info.Identity -or $fresh.info.FinalPath -ine $root.info.FinalPath) {throw 'Letter root identity changed'}
            if ($role -ceq 'output') {
                $child=Open-OwnedMetadata 'G:\FaddaRecoveryOutput' $true
                try {
                    if ($child.info.Identity -cne $OutputFixture.info.Identity -or $child.info.FinalPath -ine $OutputFixture.info.FinalPath) {throw 'Output child not bound to retained root'}
                } finally {$child.handle.Dispose()}
            }
        } finally {$fresh.handle.Dispose()}
    }
}
function Assert-CurrentPair([bool]$ReadOnly) {
    $p=Assert-OwnedPair $source.volume $output.volume $source $output $ReadOnly
    $report.pair_rechecks++
    Assert-BoundRoots $p $sourceRoot $outputRoot $outputFixture
    return $p
}
function Observe-ExactSourceRoot([bool]$Deleted) {
    $p=Assert-CurrentPair $Deleted
    if ($p.source.letter -cne 'X' -or $p.source.filesystem -cne $FixtureFs -or $p.source.allocation -ne $FixtureCluster -or
        $p.source.volume_id -ine $sourceRoot.info.FinalPath -or $p.source.read_only -ne $Deleted -or
        $p.source.logical_sector -ne 512 -or $p.source.disk_number -eq $p.output.disk_number) {throw 'Exact synthetic source role not proven'}
    $report.metadata_read_attempts++
    # The independently constrained adapter admits only the exact synthetic
    # volume GUID and checks its single disk extent before/after boot/root reads.
    $e=[FaddaFatRootProof]::Observe($p.source.volume_id,[uint32]$p.source.disk_number,
        [long]$p.source.partition_offset,[long]$p.source.partition_size,$FixtureExfat,$Deleted)
    $again=Assert-CurrentPair $Deleted
    if ($again.source.disk_number -ne $p.source.disk_number -or
        $e.Geometry.RootBytes -ne $FixtureCluster -or $e.Geometry.RootOffset + $e.Geometry.RootBytes -gt 33554432) {throw 'Source changed or root metadata not within capped prefix'}
    return $e
}
function Invoke-ExactMetadataReview {
    Assert-BinaryUnchanged $binary
    $pair=Assert-CurrentPair $true
    if (-not $report.metadata_transition_verified -or $report.product_launch_attempted -or
        $pair.source.letter -cne 'X' -or -not $pair.source.read_only) {throw 'Missing exact sealed source authority or repeated launch'}
    $info=[Diagnostics.ProcessStartInfo]::new()
    $info.FileName=$binary.path;$info.UseShellExecute=$false
    $info.RedirectStandardOutput=$true;$info.RedirectStandardError=$true
    $info.StandardOutputEncoding=[Text.UTF8Encoding]::new($false,$true)
    $info.StandardErrorEncoding=[Text.UTF8Encoding]::new($false,$true)
    $info.WorkingDirectory=$work;$info.CreateNoWindow=$true
    foreach ($arg in @('--undelete-quick','X')) {$info.ArgumentList.Add($arg)}
    $p=[Diagnostics.Process]::new()
    try {
        $p.StartInfo=$info
        $report.product_launch_attempted=$true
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
    scope = "one owned $FixtureFs metadata-only first-root-cluster fixture; no saves, no preview"
    integrated_source_sha = $parent; filesystem=$FixtureFs; expected_cluster=$FixtureCluster
    fixture_deletion_performed = $false; metadata_read_attempts=0; metadata_transition_verified=$false
    save_attempts = 0; product_launch_attempted = $false; product_launched = $false
    phase = 'new-work'; completed = $false; pair_rechecks = 0; detaches = 0
}
$images = [Collections.Generic.List[object]]::new()
$workHandle = $null; $sourceRoot = $null; $outputRoot = $null
$outputFixture = $null
$failure = $null; $binary = $null; $buildSource = $null
function New-OwnedImage([string]$Role, [string]$Letter, [string]$Label) {
    if (($Role -ceq 'source' -and $Letter -ceq 'X' -and $Label -ceq $FixtureLabel) -or ($Role -ceq 'output' -and $Letter -ceq 'G' -and $Label -ceq 'FaddaRecoveryOut')) {} else {throw 'Unqualified fixed image role'}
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
    if ($Role -ceq 'source' -and $Letter -ceq 'X' -and $Label -ceq $FixtureLabel) {
        if ([long]$liveDisk.LogicalSectorSize -ne 512 -or [long]$partition.Offset -le 0 -or
            [long]$partition.Offset % 512 -ne 0 -or [long]$partition.Size % 512 -ne 0 -or
            [long]$partition.Offset + [long]$partition.Size -gt 268435456L) {throw 'Nonmatching source geometry before format'}
        [void](Format-Volume -Partition $partition -FileSystem $FixtureFs -AllocationUnitSize $FixtureCluster -NewFileSystemLabel $Label -Confirm:$false)
    } elseif ($Role -ceq 'output' -and $Letter -ceq 'G' -and $Label -ceq 'FaddaRecoveryOut') {
        [void](Format-Volume -Partition $partition -FileSystem NTFS -NewFileSystemLabel $Label -Confirm:$false)
    } else {throw 'Unknown fixed role before format'}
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
    $source = New-OwnedImage 'source' 'X' $FixtureLabel
    $report.phase = 'create-output'
    $output = New-OwnedImage 'output' 'G' 'FaddaRecoveryOut'
    $pair=Assert-OwnedPair $source.volume $output.volume $source $output $false
    $report.pair_rechecks++;$report.fresh_pair_verified=$true
    $report.source_before=$pair.source;$report.output=$pair.output
    $sourceRoot=Open-OwnedVolumeRoot $pair.source
    $outputRoot=Open-OwnedVolumeRoot $pair.output
    $sourceRootId=$sourceRoot.info.Identity;$outputRootId=$outputRoot.info.Identity
    $sourceBaseline=Assert-InitialRootNames $sourceRoot
    $outputBaseline=Assert-InitialRootNames $outputRoot
    $outputFixture=Open-OwnedChildDirectory $outputRoot 'FaddaRecoveryOutput' $true
    $outputFixtureId=$outputFixture.info.Identity
    $report.phase='write-owned-fixed-synthetic-only'
    [void](Assert-CurrentPair $false)
    $markerBytes=[Text.Encoding]::ASCII.GetBytes($nonce)
    $sourceMarker=Write-OwnedSynthetic $sourceRoot 'FADDAOWN.TXT' $markerBytes
    $outputMarker=Write-OwnedSynthetic $outputRoot 'fadda-owner.txt' $markerBytes
    [void](Assert-CurrentPair $false)
    $positive=Write-OwnedSynthetic $sourceRoot $FixturePositive (Get-FaddaSyntheticRecoveryBytes 'فضّي-اختبار.txt')
    if ($positive.size -ne $FixtureSize -or $positive.sha256 -cne $FixtureHash) {throw 'Synthetic fixed positive hash mismatch'}
    $negative=Write-OwnedSynthetic $sourceRoot 'KEEP.DAT' (Get-FaddaSyntheticRecoveryBytes 'not-deleted-control.txt')
    if ($negative.size -ne 39 -or $negative.sha256 -cne $NegativeHash) {throw 'Synthetic fixed negative hash mismatch'}
    $report.positive=$positive;$report.negative=$negative
    $report.phase='independently-observe-live-root-slot'
    Assert-RootNames $sourceRoot @($sourceBaseline+@('FADDAOWN.TXT',$FixturePositive,'KEEP.DAT'))
    Read-OwnedSynthetic $sourceRoot $sourceMarker;Read-OwnedSynthetic $outputRoot $outputMarker
    Read-OwnedSynthetic $sourceRoot $positive;Read-OwnedSynthetic $sourceRoot $negative
    Assert-EmptyOutput
    $before=Observe-ExactSourceRoot $false
    $report.predelete_metadata=$before
    [void](Assert-CurrentPair $false)
    Read-OwnedSynthetic $sourceRoot $positive;Read-OwnedSynthetic $sourceRoot $negative
    $report.phase='delete-exact-one-declared-synthetic-leaf'
    Remove-OwnedPositive $sourceRoot $positive
    $report.fixture_deletion_performed=$true
    Assert-RootNames $sourceRoot @($sourceBaseline+@('FADDAOWN.TXT','KEEP.DAT'))
    Read-OwnedSynthetic $sourceRoot $negative;Read-OwnedSynthetic $sourceRoot $sourceMarker
    [void](Assert-CurrentPair $false)
    $sourceRoot.handle.Dispose();$sourceRoot=$null
    $report.phase='seal-source-read-only'
    Assert-PathIdentity $source.path $source.held
    Dismount-DiskImage -ImagePath $source.path | Out-Null
    $detached=Get-DiskImage -ImagePath $source.path
    if ($detached.Attached -or $detached.ImagePath -cne $source.path) {throw 'Source exact detach not verified'}
    $report.detaches++
    Mount-DiskImage -ImagePath $source.path -StorageType VHDx -Access ReadOnly | Out-Null
    $sealed=Assert-OwnedPair $source.volume $output.volume $source $output $true
    $report.pair_rechecks++
    $sourceRoot=Open-OwnedVolumeRoot $sealed.source
    if ($sourceRoot.info.Identity -cne $sourceRootId -or $outputRoot.info.Identity -cne $outputRootId -or $outputFixture.info.Identity -cne $outputFixtureId) {throw 'Bound root identity changed after sealing'}
    [void](Assert-CurrentPair $true)
    $report.source=$sealed.source;$report.source_read_only_attachment_requested=$true;$report.source_disk_read_only_observed=$true
    $report.source_root_id=$sourceRootId;$report.output_root_id=$outputRootId;$report.output_fixture_id=$outputFixtureId
    $report.phase='prove-same-deleted-root-slot-on-sealed-source'
    Assert-RootNames $sourceRoot @($sourceBaseline+@('FADDAOWN.TXT','KEEP.DAT'))
    Read-OwnedSynthetic $sourceRoot $sourceMarker;Read-OwnedSynthetic $sourceRoot $negative;Read-OwnedSynthetic $outputRoot $outputMarker
    Assert-EmptyOutput
    $after=Observe-ExactSourceRoot $true
    $report.postdelete_metadata=$after
    [FaddaFatRootProof]::AssertTransition($before,$after,$FixtureExfat)
    $report.metadata_transition_verified=$true
    $report.phase='one-exact-packaged-quick-review-no-save'
    try {$quick=Invoke-ExactMetadataReview}
    finally {
        [void](Assert-CurrentPair $true)
        Assert-BinaryUnchanged $binary
        Assert-RootNames $sourceRoot @($sourceBaseline+@('FADDAOWN.TXT','KEEP.DAT'))
        Read-OwnedSynthetic $sourceRoot $negative;Read-OwnedSynthetic $sourceRoot $sourceMarker;Read-OwnedSynthetic $outputRoot $outputMarker
        Assert-EmptyOutput
        $report.source_marker_readback=$true;$report.output_marker_readback=$true;$report.negative_preserved=$true;$report.output_empty=$true
    }
    $report.review_exit=$quick.exit
    $review=Assert-ExpectedReview $quick.stdout $quick.stderr $quick.exit $after
    $report.review=$review;$report.exact_provenance_note=$true
    if ($report.metadata_read_attempts -ne 2 -or $report.save_attempts -ne 0 -or $review.eligible -ne 0 -or $review.rows -ne 1) {throw 'Unexpected review-only acceptance counters'}
    $report.phase='verified'
} catch {
    $failure = $_.Exception.Message
    $report.failure = $failure
} finally {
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
$report | ConvertTo-Json -Depth 8 | Write-Output
if (-not $report.completed) { throw 'Owned FAT metadata-only acceptance not qualified; see scoped receipt' }
Write-Output 'OWNED_FAT_METADATA_REVIEW_PASS'
