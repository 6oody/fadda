# Hosted owned FAT/exFAT root-only metadata diagnostic. No synthetic leaf writes/deletes or product launch.
param([switch]$SelfTest, [switch]$Acceptance, [string]$RunnerEnvironment)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
. (Join-Path $PSScriptRoot 'recovery_owned_fixture_guard.ps1')
$FixtureFs='FAT32'
$FixtureLabel='FADDAFAT'
$FixtureCluster=2048
Add-Type -TypeDefinition @'

using System;
using System.Text;
using System.Collections.Generic;
using System.Text.RegularExpressions;
using System.Runtime.InteropServices;
using System.ComponentModel;
using Microsoft.Win32.SafeHandles;

// Distinct predeclared R2 root-only metadata diagnostic, not a failed-Tag fallback.
// No ordinary file identity, raw content I/O or mutation methods.
public sealed class FaddaFatRootLeaseR2 : IDisposable {
    [StructLayout(LayoutKind.Sequential)]
    struct ByHandle {
        public uint Attributes,CreationLow,CreationHigh,AccessLow,AccessHigh,
            WriteLow,WriteHigh,Serial,SizeHigh,SizeLow,Links,IndexHigh,IndexLow;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct BasicInfo {public long CreationTime,LastAccessTime,LastWriteTime,ChangeTime;public uint Attributes;}
    [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true,ExactSpelling=true)]
    static extern SafeFileHandle CreateFileW(string path,uint access,uint share,IntPtr security,uint creation,uint flags,IntPtr template);
    [DllImport("kernel32.dll",SetLastError=true)]
    static extern bool GetFileInformationByHandle(SafeFileHandle h,out ByHandle info);
    [DllImport("kernel32.dll",SetLastError=true)]
    static extern bool GetFileInformationByHandleEx(SafeFileHandle h,int cls,out BasicInfo info,uint size);
    [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true,ExactSpelling=true)]
    static extern uint GetFinalPathNameByHandleW(SafeFileHandle h,StringBuilder path,uint length,uint flags);
    [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true,ExactSpelling=true)]
    static extern bool GetVolumeInformationByHandleW(SafeFileHandle h,StringBuilder label,uint labelSize,out uint serial,out uint maxComponent,out uint flags,StringBuilder fs,uint fsSize);
    [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true,ExactSpelling=true)]
    static extern bool GetVolumeNameForVolumeMountPointW(string root,StringBuilder volume,uint capacity);
    [DllImport("kernel32.dll",SetLastError=true)]
    static extern bool DeviceIoControl(SafeFileHandle h,uint code,IntPtr input,uint inSize,[Out] byte[] output,uint outSize,out uint done,IntPtr ov);
    public sealed class NativeStep {
        public string Api,Role;
        public bool Success;
        public int? Win32Error;
        public object Facts;
    }
    readonly List<object> trace;
    readonly string guid;
    SafeFileHandle letterRoot,guidRoot,volume;
    FaddaFatRootLeaseR2(string ownedGuid,List<object> receipt){guid=ownedGuid;trace=receipt;}
    static void Need(bool value,string failure){if(!value)throw new InvalidOperationException("Contract: "+failure);}
    void Record(string api,string role,bool ok,int error,object facts=null){
        trace.Add(new NativeStep{Api=api,Role=role,Success=ok,Win32Error=ok?(int?)null:error,Facts=facts});
        if(!ok)throw new Win32Exception(error,api+" ["+role+"] failed; Win32="+error);
    }
    static bool GuidRoot(string s){return s!=null&&Regex.IsMatch(s,@"^\\\\\?\\Volume\{[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\}\\$");}
    static bool Same(string a,string b){return GuidRoot(a)&&GuidRoot(b)&&String.Equals(a,b,StringComparison.OrdinalIgnoreCase);}
    static bool Live(SafeFileHandle h){return h!=null&&!h.IsClosed&&!h.IsInvalid;}
    string MountGuid(string role){
        var b=new StringBuilder(128);
        bool ok=GetVolumeNameForVolumeMountPointW(@"X:\",b,(uint)b.Capacity);
        int err=ok?0:Marshal.GetLastWin32Error();
        Record("GetVolumeNameForVolumeMountPointW",role,ok,err,ok?new{WholeGuid=GuidRoot(b.ToString()),MatchesExpected=Same(b.ToString(),guid)}:null);
        string g=b.ToString();Need(Same(g,guid),"X root mount GUID differs from exact owned GUID");return g;
    }
    SafeFileHandle OpenRoot(string path,string role){
        Need(path==@"X:\"||Same(path,guid),"Only exact bound root path accepted");
        // Metadata only; FILE_READ_ATTRIBUTES, no delete sharing.
        var h=CreateFileW(path,0x80,3,IntPtr.Zero,3,0x02200000,IntPtr.Zero);
        bool ok=Live(h);int err=ok?0:Marshal.GetLastWin32Error();
        try{Record("CreateFileW(root metadata)",role,ok,err);}catch{if(h!=null)h.Dispose();throw;}
        return h;
    }
    public sealed class RootFacts {
        public string FinalPath,FileSystem,Label;
        public uint Serial,ByHandleSerial;
        public bool Directory,Reparse,BasicDirectory,BasicReparse,FileIdZero,SupportsReparse,ReadOnlyVolume;
    }
    public sealed class ExtentFacts {public uint Count,DiskNumber,ResponseBytes;public long Offset,Length;}
    public sealed class Snapshot {public string MountBefore,MountAfter,Guid;public RootFacts LetterRoot,GuidRoot;public ExtentFacts Extent;}
    RootFacts ReadRoot(SafeFileHandle h,string role,string expectedFs,string expectedLabel,bool expectedReadOnly){
        Need(Live(h),"Root metadata handle not live");
        ByHandle i;
        bool ok=GetFileInformationByHandle(h,out i);
        int err=ok?0:Marshal.GetLastWin32Error();
        Record("GetFileInformationByHandle",role,ok,err,ok?new{Attributes=i.Attributes,Serial=i.Serial,FileIdZero=i.IndexHigh==0&&i.IndexLow==0}:null);
        Need((i.Attributes&0x10)!=0&&(i.Attributes&0x400)==0,"BY_HANDLE not ordinary directory");
        var final=new StringBuilder(128);
        uint n=GetFinalPathNameByHandleW(h,final,(uint)final.Capacity,1);
        err=n!=0?0:Marshal.GetLastWin32Error();
        Record("GetFinalPathNameByHandleW(normalized GUID)",role,n!=0,err,new{CharactersReturned=n,Capacity=final.Capacity,WholeGuid=GuidRoot(final.ToString()),MatchesExpected=Same(final.ToString(),guid)});
        Need(n<(uint)final.Capacity&&n==final.Length&&Same(final.ToString(),guid),"Root final path unknown, truncated or not exact whole GUID root");
        var fs=new StringBuilder(261);var label=new StringBuilder(261);
        uint serial,maxComponent,flags;
        ok=GetVolumeInformationByHandleW(h,label,(uint)label.Capacity,out serial,out maxComponent,out flags,fs,(uint)fs.Capacity);
        err=ok?0:Marshal.GetLastWin32Error();
        Record("GetVolumeInformationByHandleW",role,ok,err,ok?new{FileSystem=fs.ToString(),Label=label.ToString(),Serial=serial,Flags=flags,MaxComponent=maxComponent}:null);
        Need(fs.Length>0&&fs.Length<fs.Capacity-1&&label.Length>0&&label.Length<label.Capacity-1&&
            fs.ToString()==expectedFs&&label.ToString()==expectedLabel&&serial!=0&&serial==i.Serial&&(flags&0x80)==0&&
            ((flags&0x80000)!=0)==expectedReadOnly,"Unknown/disagreeing FAT root volume facts");
        // New predeclared independent BasicInfo attribute result; not a Tag query,
        // not conditional on any failed API, and no fallback if it fails.
        BasicInfo basic;uint size=(uint)Marshal.SizeOf<BasicInfo>();
        Need(size==40,"Unexpected x64 FILE_BASIC_INFO layout");
        ok=GetFileInformationByHandleEx(h,0,out basic,size);
        err=ok?0:Marshal.GetLastWin32Error();
        Record("GetFileInformationByHandleEx(FileBasicInfo)",role,ok,err,ok?new{Attributes=basic.Attributes,StructureBytes=size}:null);
        Need((basic.Attributes&0x10)!=0&&(basic.Attributes&0x400)==0,"FileBasicInfo not ordinary directory");
        return new RootFacts{FinalPath=final.ToString(),FileSystem=fs.ToString(),Label=label.ToString(),Serial=serial,ByHandleSerial=i.Serial,
          Directory=(i.Attributes&0x10)!=0,Reparse=(i.Attributes&0x400)!=0,BasicDirectory=(basic.Attributes&0x10)!=0,
          BasicReparse=(basic.Attributes&0x400)!=0,FileIdZero=i.IndexHigh==0&&i.IndexLow==0,
          SupportsReparse=(flags&0x80)!=0,ReadOnlyVolume=(flags&0x80000)!=0};
    }
    ExtentFacts ReadExtent(uint expectedDisk,long expectedOffset,long expectedLength) {
        Need(volume==null,"Extent handle already opened in this fresh session");
        // No content access: only the exact GUID volume metadata handle access=0.
        volume=CreateFileW(guid.TrimEnd('\\'),0,3,IntPtr.Zero,3,0,IntPtr.Zero);
        bool opened=Live(volume);int err=opened?0:Marshal.GetLastWin32Error();
        Record("CreateFileW(volume metadata, access=0)","extent",opened,err);
        uint done;byte[] b=new byte[32];
        bool ok=DeviceIoControl(volume,0x00560000,IntPtr.Zero,0,b,(uint)b.Length,out done,IntPtr.Zero);
        err=ok?0:Marshal.GetLastWin32Error();
        Record("IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS","extent",ok,err,new{ResponseBytes=done,ExtentCount=done>=4?BitConverter.ToUInt32(b,0):(uint?)null});
        Need(done==32&&BitConverter.ToUInt32(b,0)==1,"Unknown/multiple/truncated volume extent");
        var e=new ExtentFacts{ResponseBytes=done,Count=BitConverter.ToUInt32(b,0),DiskNumber=BitConverter.ToUInt32(b,8),Offset=BitConverter.ToInt64(b,16),Length=BitConverter.ToInt64(b,24)};
        trace.Add(new NativeStep{Api="ExtentIdentityContract",Role="extent",Success=e.DiskNumber==expectedDisk&&e.Offset==expectedOffset&&e.Length==expectedLength,Facts=e});
        Need(e.DiskNumber==expectedDisk&&e.Offset==expectedOffset&&e.Length==expectedLength,"Extent does not match current exact owned partition");
        return e;
    }
    public static FaddaFatRootLeaseR2 Open(string ownedGuid,List<object> receipt){
        Need(GuidRoot(ownedGuid)&&receipt!=null,"Missing exact owned GUID or diagnostic ledger");
        var p=new FaddaFatRootLeaseR2(ownedGuid,receipt);
        try{p.MountGuid("before-open");p.letterRoot=p.OpenRoot(@"X:\","letter-root");p.guidRoot=p.OpenRoot(ownedGuid,"guid-root");p.MountGuid("after-open");return p;}
        catch{p.Dispose();throw;}
    }
    public Snapshot Observe(string expectedFs,string expectedLabel,bool expectedReadOnly,uint expectedDisk,long expectedOffset,long expectedLength) {
        Need(Live(letterRoot)&&Live(guidRoot),"Root lease handles not live");
        Need((expectedFs=="FAT32"&&expectedLabel=="FADDAFAT")||(expectedFs=="exFAT"&&expectedLabel=="FADDAEXF"),"Unqualified declared FAT role");
        Need(expectedOffset>0&&expectedLength>0&&expectedOffset%512==0&&expectedLength%512==0&&
            expectedOffset<=268435456&&expectedLength<=268435456&&expectedOffset+expectedLength<=268435456,"Unqualified exact owned partition extent");
        string before=MountGuid("before-root-queries");
        var l=ReadRoot(letterRoot,"letter-root",expectedFs,expectedLabel,expectedReadOnly);
        var d=ReadRoot(guidRoot,"guid-root",expectedFs,expectedLabel,expectedReadOnly);
        Need(l.Serial==d.Serial,"Letter and direct GUID root serials disagree");
        var e=ReadExtent(expectedDisk,expectedOffset,expectedLength);
        string after=MountGuid("after-extent-query");
        return new Snapshot{MountBefore=before,MountAfter=after,Guid=guid,LetterRoot=l,GuidRoot=d,Extent=e};
    }
    public void Dispose(){if(letterRoot!=null)letterRoot.Dispose();if(guidRoot!=null)guidRoot.Dispose();if(volume!=null)volume.Dispose();}
}
'@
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


function Test-GuidRoot($Value) {
    return ($Value -is [string] -and $Value -cmatch '^\\\\\?\\Volume\{[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\}\\$')
}
function Assert-SameGuidRoot($Actual,$Expected) {
    if (-not (Test-GuidRoot $Actual) -or -not (Test-GuidRoot $Expected) -or $Actual -ine $Expected) {throw 'Whole normalized GUID root mismatch'}
}
function Assert-OrdinaryIdentity($Identity) {
    if ($Identity -isnot [string] -or $Identity -cnotmatch '^[0-9a-f]{8}:[0-9a-f]{16}$' -or
        $Identity.Substring(9) -ceq '0000000000000000') {throw 'Missing nonzero ordinary file identity'}
}
function Assert-RootLeaseObservation($Pair,$O,[bool]$ReadOnly,[int]$Session,$OutputRootId,$Prior) {
    if ($null -eq $Pair -or $null -eq $O -or $Session -lt 1) {throw 'Missing owned pair/root observation'}
    $s=$Pair.source;$g=$Pair.output
    if ($null -eq $s -or $null -eq $g) {throw 'Missing exact roles'}
    Assert-OwnedVolumeReceipt $s $s 'C:'
    Assert-OwnedVolumeReceipt $g $g 'C:'
    if ($s.letter -cne 'X' -or $g.letter -cne 'G' -or $s.filesystem -cne $FixtureFs -or $g.filesystem -cne 'NTFS') {throw 'Wrong role'}
    Assert-OrdinaryIdentity $s.image_file_id;Assert-OrdinaryIdentity $g.image_file_id;Assert-OrdinaryIdentity $OutputRootId
    if (-not (Test-GuidRoot $s.volume_id) -or -not (Test-GuidRoot $g.volume_id)) {throw 'Unknown role GUID'}
    Assert-RecoveryFlag $s 'read_only' $ReadOnly;Assert-RecoveryFlag $g 'read_only' $false
    foreach ($k in @('image_file_id','disk_id','partition_id','volume_id','disk_number')) {
        if ($null -eq $s[$k] -or $null -eq $g[$k] -or $s[$k] -eq $g[$k]) {throw 'Owned pair alias or missing identity'}
    }
    foreach ($k in @('source_owner_verified','output_owner_verified','mount_calls_succeeded','same_live_session')) {Assert-RecoveryFlag $O $k $true}
    Assert-RecoveryInteger $O 'session' $Session
    foreach ($path in @($O.mount_before,$O.mount_after,$O.guid)) {Assert-SameGuidRoot $path $s.volume_id}
    $l=$O.letter_root;$d=$O.guid_root
    foreach ($r in @($l,$d)) {
        if ($null -eq $r) {throw 'Missing root handle evidence'}
        foreach ($k in @('live','metadata_only','by_handle_ok','basic_info_ok','final_path_ok','volume_info_ok','directory','basic_directory')) {
            Assert-RecoveryFlag $r $k $true
        }
        foreach ($k in @('reparse','basic_reparse','supports_reparse','tag_attempted')) {Assert-RecoveryFlag $r $k $false}
        Assert-RecoveryFlag $r 'read_only_volume' $ReadOnly
        Assert-RecoveryText $r 'filesystem' $FixtureFs;Assert-RecoveryText $r 'label' $FixtureLabel
        Assert-SameGuidRoot $r.final_path $s.volume_id
        if ($r.serial -isnot [uint32] -or $r.serial -eq 0 -or $r.by_handle_serial -isnot [uint32] -or $r.by_handle_serial -ne $r.serial) {
            throw 'Missing or inconsistent root volume serial'
        }
        # Record real observation only; never use zero as ordinary file identity.
        if ($r.file_id_zero -isnot [bool]) {throw 'Unknown root ID diagnostic'}
    }
    if ($l.serial -ne $d.serial) {throw 'Root volume serial mismatch across two handles'}
    $e=$O.extent
    if ($null -eq $e) {throw 'No exact volume extent observation'}
    foreach ($k in @('live','metadata_only','query_ok')) {Assert-RecoveryFlag $e $k $true}
    Assert-RecoveryInteger $e 'response_bytes' 32
    Assert-RecoveryInteger $e 'count' 1
    Assert-SameGuidRoot $e.guid $s.volume_id
    Assert-RecoveryInteger $e 'disk_number' ([long]$s.disk_number)
    Assert-RecoveryInteger $e 'offset' $s.partition_offset
    Assert-RecoveryInteger $e 'length' $s.partition_size
    $persistent=[ordered]@{image_file_id=$s.image_file_id;disk_id=$s.disk_id;partition_id=$s.partition_id
        volume_id=$s.volume_id.ToLowerInvariant();filesystem=$s.filesystem;label=$s.label;allocation=$s.allocation
        logical_sector=$s.logical_sector;partition_offset=$s.partition_offset;partition_size=$s.partition_size
        volume_size=$s.volume_size;volume_serial=$l.serial;output_image_id=$g.image_file_id;output_disk_id=$g.disk_id
        output_partition_id=$g.partition_id;output_volume_id=$g.volume_id.ToLowerInvariant();output_root_id=$OutputRootId}
    if ($null -ne $Prior) {
        foreach ($k in $persistent.Keys) {if ($persistent[$k] -cne $Prior.persistent[$k]) {throw "Persistent owned root changed: $k"}}
        if ($Prior.session -eq $Session) {
            if ($Prior.disk_number -ne $s.disk_number -or $Prior.read_only -ne $ReadOnly) {throw 'Root current session changed'}
        } elseif ($Session -ne $Prior.session + 1 -or $Prior.read_only -or -not $ReadOnly) {throw 'Unexpected new root session'}
    }
    return @{kind='volume-root-lease';persistent=$persistent;session=$Session;disk_number=$s.disk_number;read_only=$ReadOnly
        letter_root_id_zero=$l.file_id_zero;guid_root_id_zero=$d.file_id_zero;ordinary_file_id=$null}
}
function Convert-RootObservedFacts($R) {
    return @{live=$true;metadata_only=$true;by_handle_ok=$true;basic_info_ok=$true;final_path_ok=$true;volume_info_ok=$true
        final_path=$R.FinalPath;filesystem=$R.FileSystem;label=$R.Label;serial=[uint32]$R.Serial;by_handle_serial=[uint32]$R.ByHandleSerial
        directory=$R.Directory;reparse=$R.Reparse;basic_directory=$R.BasicDirectory;basic_reparse=$R.BasicReparse
        supports_reparse=$R.SupportsReparse;read_only_volume=$R.ReadOnlyVolume;file_id_zero=$R.FileIdZero;tag_attempted=$false}
}
function Test-OwnedRootModel {
    $guid='\\?\Volume{11111111-1111-1111-1111-111111111111}\'
    $other='\\?\Volume{22222222-2222-2222-2222-222222222222}\'
    $s=@{letter='X';image_file_id='aabbccdd:0000000000000001';disk_id='owned-source';partition_id='owned-partition';volume_id=$guid
        label=$FixtureLabel;filesystem=$FixtureFs;logical_sector=512L;partition_offset=16777216L;partition_size=251592704L
        allocation=[long]$FixtureCluster;volume_size=247398400L;disk_number=2;read_only=$false}
    $g=@{letter='G';image_file_id='aabbccdd:0000000000000002';disk_id='owned-output';partition_id='output-partition';volume_id=$other
        label='FaddaRecoveryOut';filesystem='NTFS';logical_sector=512L;partition_offset=16777216L;partition_size=251592704L
        allocation=4096L;volume_size=251588608L;disk_number=3;read_only=$false}
    $p=@{source=$s;output=$g};$id='aabbccdd:0000000000000003'
    $r=@{live=$true;metadata_only=$true;by_handle_ok=$true;basic_info_ok=$true;final_path_ok=$true;volume_info_ok=$true
        final_path=$guid;filesystem=$FixtureFs;label=$FixtureLabel;serial=[uint32]1234;by_handle_serial=[uint32]1234
        directory=$true;reparse=$false;basic_directory=$true;basic_reparse=$false;supports_reparse=$false;read_only_volume=$false;file_id_zero=$true;tag_attempted=$false}
    $e=@{live=$true;metadata_only=$true;query_ok=$true;guid=$guid;response_bytes=32;count=1;disk_number=2;offset=16777216L;length=251592704L}
    $o=@{source_owner_verified=$true;output_owner_verified=$true;mount_calls_succeeded=$true;same_live_session=$true;session=1
        mount_before=$guid;mount_after=$guid;guid=$guid;letter_root=$r.Clone();guid_root=$r.Clone();extent=$e}
    $lease=Assert-RootLeaseObservation $p $o $false 1 $id $null
    if ($lease.kind -cne 'volume-root-lease' -or $null -ne $lease.ordinary_file_id -or -not $lease.letter_root_id_zero -or -not $lease.guid_root_id_zero) {throw 'Root proof invented ordinary identity'}
    $count=1
    $rs=@($o.letter_root.Clone(),$o.guid_root.Clone())
    foreach ($part in @('letter_root','guid_root')) {
        $bad=$o.Clone();$bad[$part]=$o[$part].Clone();$bad[$part].file_id_zero=$false
        [void](Assert-RootLeaseObservation $p $bad $false 1 $id $null);$count++
        foreach ($key in @('live','metadata_only','by_handle_ok','basic_info_ok','final_path_ok','volume_info_ok','directory','basic_directory','reparse','basic_reparse','supports_reparse','read_only_volume','tag_attempted')) {
            $bad=$o.Clone();$bad[$part]=$o[$part].Clone();$bad[$part][$key]=-not $bad[$part][$key]
            $denied=$false;try {[void](Assert-RootLeaseObservation $p $bad $false 1 $id $null)} catch {$denied=$true}
            if (-not $denied) {throw "Root evidence fault admitted: $part/$key"};$count++
        }
        foreach ($fault in @(@('serial',[uint32]0),@('serial',[uint32]77),@('serial','1234'),@('by_handle_serial',[uint32]77),
            @('filesystem','NTFS'),@('label','other'),@('final_path',$other),@('final_path',($guid+'nested')),
            @('final_path',$guid.TrimEnd('\')),@('file_id_zero',$null))) {
            $bad=$o.Clone();$bad[$part]=$o[$part].Clone();$bad[$part][$fault[0]]=$fault[1]
            $denied=$false;try {[void](Assert-RootLeaseObservation $p $bad $false 1 $id $null)} catch {$denied=$true}
            if (-not $denied) {throw "Root value fault admitted: $part/$($fault[0])"};$count++
        }
    }
    foreach ($k in @('source_owner_verified','output_owner_verified','mount_calls_succeeded','same_live_session','mount_before','mount_after','guid','session')) {
        $bad=$o.Clone();$bad[$k]=$null
        $denied=$false;try {[void](Assert-RootLeaseObservation $p $bad $false 1 $id $null)} catch {$denied=$true}
        if (-not $denied) {throw "Root context fault admitted: $k"};$count++
    }
    foreach ($fault in @(@('live',$false),@('metadata_only',$false),@('query_ok',$false),@('guid',$other),
        @('response_bytes',28),@('count',2),@('disk_number',3),@('offset',16777728L),@('length',251592192L))) {
        $bad=$o.Clone();$bad.extent=$e.Clone();$bad.extent[$fault[0]]=$fault[1]
        $denied=$false;try {[void](Assert-RootLeaseObservation $p $bad $false 1 $id $null)} catch {$denied=$true}
        if (-not $denied) {throw "Extent fault admitted: $($fault[0])"};$count++
    }
    foreach ($k in @('image_file_id','disk_id','partition_id','volume_id','disk_number')) {
        $badPair=$p.Clone();$badPair.output=$g.Clone();$badPair.output[$k]=$s[$k]
        $denied=$false;try {[void](Assert-RootLeaseObservation $badPair $o $false 1 $id $null)} catch {$denied=$true}
        if (-not $denied) {throw "Pair alias admitted: $k"};$count++
    }
    foreach ($badId in @('aabbccdd:0000000000000000',$null,'volume-root-lease')) {
        $denied=$false;try {[void](Assert-RootLeaseObservation $p $o $false 1 $badId $null)} catch {$denied=$true}
        if (-not $denied) {throw 'Root lease replaced ordinary output ID'};$count++
    }
    $sealed=$o.Clone();$sealed.letter_root=$r.Clone();$sealed.guid_root=$r.Clone();$sealed.extent=$e.Clone()
    $sealed.letter_root.read_only_volume=$true;$sealed.guid_root.read_only_volume=$true;$sealed.session=2;$sealed.extent.disk_number=4
    $sp=$p.Clone();$sp.source=$s.Clone();$sp.source.read_only=$true;$sp.source.disk_number=4
    [void](Assert-RootLeaseObservation $sp $sealed $true 2 $id $lease);$count++
    foreach ($k in @('image_file_id','disk_id','partition_id','volume_size')) {
        $badPair=$sp.Clone();$badPair.source=$sp.source.Clone()
        if ($k -ceq 'volume_size') {$badPair.source[$k]=247398912L} elseif ($k -ceq 'image_file_id') {$badPair.source[$k]='eeeeffff:0000000000000007'} else {$badPair.source[$k]='new-owner'}
        $denied=$false;try {[void](Assert-RootLeaseObservation $badPair $sealed $true 2 $id $lease)} catch {$denied=$true}
        if (-not $denied) {throw "Seal owner change admitted: $k"};$count++
    }
    $bad=$sealed.Clone();$bad.letter_root=$sealed.letter_root.Clone();$bad.guid_root=$sealed.guid_root.Clone()
    foreach ($part in @('letter_root','guid_root')) {$bad[$part].serial=[uint32]999;$bad[$part].by_handle_serial=[uint32]999}
    $denied=$false;try {[void](Assert-RootLeaseObservation $sp $bad $true 2 $id $lease)} catch {$denied=$true}
    if (-not $denied) {throw 'Changed serial after seal admitted'};$count++
    $denied=$false;try {[void](Assert-RootLeaseObservation $sp $sealed $true 2 'aabbccdd:0000000000000004' $lease)} catch {$denied=$true}
    if (-not $denied) {throw 'Changed output root after seal admitted'};$count++
    Write-Output "OWNED_ROOT_LEASE_CASES=$count"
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
    Test-OwnedRootModel
    return
}
if (-not $Acceptance -or -not $IsWindows -or $RunnerEnvironment -cne 'github-hosted' -or
    $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:RUNNER_OS -cne 'Windows' -or
    $env:RUNNER_ARCH -cne 'X64' -or $env:GITHUB_ACTIONS -cne 'true' -or
    $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or
    $env:GITHUB_REF -cne 'refs/heads/dot/fadda-fat32-root-lease-r2-diagnostic-20261225' -or
    $env:GITHUB_WORKFLOW_REF -cne '6oody/fadda/.github/workflows/fat32-root-lease-r2-diagnostic.yml@refs/heads/dot/fadda-fat32-root-lease-r2-diagnostic-20261225' -or
    $env:GITHUB_EVENT_NAME -cne 'push' -or $env:GITHUB_SHA -cnotmatch '^[0-9a-f]{40}$' -or
    $env:GITHUB_WORKFLOW_SHA -cne $env:GITHUB_SHA -or $env:GITHUB_RUN_ID -cnotmatch '^[1-9][0-9]*$' -or
    $env:GITHUB_RUN_ATTEMPT -cnotmatch '^[1-9][0-9]*$' -or $env:SystemDrive -cnotmatch '^[A-Z]:$' -or
    $env:SystemDrive -in @('G:', 'X:')) { throw 'Not the isolated authorized root-only metadata diagnostic workflow' }
$head = (& git -C (Split-Path -Parent $PSScriptRoot) rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $head -cne $env:GITHUB_SHA) { throw 'Checkout identity mismatch' }
$parent = (& git -C (Split-Path -Parent $PSScriptRoot) rev-parse 'HEAD^' | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $parent -cne '4a104bc7364480fa0094164af42084ca6fdccee0') {
    throw 'Not the exact verified integrated source parent'
}
$changed=@(& git -C (Split-Path -Parent $PSScriptRoot) diff --name-only HEAD^ HEAD)
if ($LASTEXITCODE -ne 0) {throw 'Cannot verify changed paths'}
$allowed=@('.github/workflows/fat32-root-lease-r2-diagnostic.yml','docs/wayfinder/fat32-root-lease-r2-diagnostic.md',
    'windows-fadda/scripts/recovery_owned_fixture_guard.ps1','windows-fadda/scripts/fat32_root_lease_r2_diagnostic.ps1')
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
$work = $env:RUNNER_TEMP + '\fadda-root-lease-diagnostic-' + $nonce
if (Test-Path -LiteralPath $work) { throw 'Refusing existing fixture directory' }
[void](New-Item -ItemType Directory -Path $work -ErrorAction Stop)

# Ordinary nonzero file identities remain unchanged for owned VHDs and G root. The independent X root lease is separate.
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
        public static SafeFileHandle Open(string path) {
        // FILE_READ_ATTRIBUTES, share read/write but NOT delete, OPEN_EXISTING,
        // BACKUP_SEMANTICS | OPEN_REPARSE_POINT.
        var h = CreateFileW(path, 0x80, 3, IntPtr.Zero, 3, 0x02200000, IntPtr.Zero);
        if (h.IsInvalid) { int e=Marshal.GetLastWin32Error(); h.Dispose(); throw new Win32Exception(e); }
        return h;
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
function Open-OwnedOutputRoot($Volume) {
    if ($Volume.letter -cne 'G' -or $Volume.filesystem -cne 'NTFS') {throw 'Only ordinary G root uses the old file-ID guard'}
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

function Assert-OutputRootUnchanged($Pair) {
    $again=Open-OwnedOutputRoot $Pair.output
    try {
        if ($again.info.Identity -cne $outputRoot.info.Identity -or $again.info.FinalPath -ine $outputRoot.info.FinalPath) {throw 'Ordinary output root changed'}
    } finally {$again.handle.Dispose()}
}
function Get-DiagnosticPair([bool]$ReadOnly) {
    $pair=Assert-OwnedPair $source.volume $output.volume $source $output $ReadOnly
    $report.pair_rechecks++
    Assert-OutputRootUnchanged $pair
    return $pair
}
function Observe-OwnedRootLease([bool]$ReadOnly,[int]$Session,$Prior) {
    $pair=Get-DiagnosticPair $ReadOnly
    if ($pair.source.letter -cne 'X' -or $pair.source.filesystem -cne $FixtureFs -or
        $pair.source.read_only -ne $ReadOnly -or $pair.source.disk_number -eq $pair.output.disk_number) {throw 'Exact source role not proven'}
    $report.metadata_observation_attempts++
    $native=$sourceLease.Observe($FixtureFs,$FixtureLabel,$ReadOnly,[uint32]$pair.source.disk_number,[long]$pair.source.partition_offset,[long]$pair.source.partition_size)
    $again=Get-DiagnosticPair $ReadOnly
    if ($again.source.disk_number -ne $pair.source.disk_number) {throw 'Source association changed during root metadata observation'}
    # All native functions succeeded or Observe threw; only these actual
    # observations reach the pure validator. Never synthesize a root file ID.
    $o=@{source_owner_verified=$true;output_owner_verified=$true;mount_calls_succeeded=$true;same_live_session=$true;session=$Session
        mount_before=$native.MountBefore;mount_after=$native.MountAfter;guid=$native.Guid
        letter_root=(Convert-RootObservedFacts $native.LetterRoot);guid_root=(Convert-RootObservedFacts $native.GuidRoot)
        extent=@{live=$true;metadata_only=$true;query_ok=$true;guid=$native.Guid;response_bytes=[long]$native.Extent.ResponseBytes
         count=[long]$native.Extent.Count;disk_number=[long]$native.Extent.DiskNumber
         offset=[long]$native.Extent.Offset;length=[long]$native.Extent.Length}}
    $report.last_root_metadata=$o
    $proof=Assert-RootLeaseObservation $again $o $ReadOnly $Session $outputRoot.info.Identity $Prior
    return @{proof=$proof;observation=$o}
}
$report=[ordered]@{
    commit_sha=$head;integrated_source_sha=$parent;run_id=$env:GITHUB_RUN_ID;run_attempt=$env:GITHUB_RUN_ATTEMPT
    nonce=$nonce;runner_environment=$RunnerEnvironment;system_drive=$env:SystemDrive
    scope="predeclared R2 owned $FixtureFs root ownership metadata diagnostic only; no source/output fixture files or deleted data"
    expected_cluster=$FixtureCluster;filesystem=$FixtureFs;phase='new-work';completed=$false
    pair_rechecks=0;detaches=0;metadata_observation_attempts=0;source_leaf_writes=0;output_leaf_writes=0
    fixture_deletion_performed=$false;raw_content_reads=0;product_launch_attempted=$false;save_attempts=0
}
$images=[Collections.Generic.List[object]]::new()
$workHandle=$null;$sourceLease=$null;$outputRoot=$null;$failure=$null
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
    $workHandle=Open-OwnedMetadata $work $true
    $report.phase='create-source'
    $source=New-OwnedImage 'source' 'X' $FixtureLabel
    $report.phase='create-output'
    $output=New-OwnedImage 'output' 'G' 'FaddaRecoveryOut'
    $report.phase='bind-fresh-owned-pair'
    $pair=Assert-OwnedPair $source.volume $output.volume $source $output $false
    $report.pair_rechecks++
    $report.fresh_pair_verified=$true;$report.source_pre=$pair.source;$report.output=$pair.output
    $report.phase='open-ordinary-G-root'
    $outputRoot=Open-OwnedOutputRoot $pair.output
    Assert-OrdinaryIdentity $outputRoot.info.Identity
    $report.ordinary_output_root_id=$outputRoot.info.Identity
    $report.phase='open-source-X-root-lease-metadata-only'
    $pair=Get-DiagnosticPair $false
    $preTrace=[System.Collections.Generic.List[object]]::new();$report.pre_native_steps=$preTrace
    $sourceLease=[FaddaFatRootLeaseR2]::Open($pair.source.volume_id,$preTrace)
    $report.phase='verify-live-source-root-lease-metadata-only'
    $pre=Observe-OwnedRootLease $false 1 $null
    $report.pre_readwrite=$pre.observation;$report.pre_proof=$pre.proof
    # No files are created on either volume. Release only our exact root and
    # metadata handles prior to the owned source detach and read-only mount.
    $sourceLease.Dispose();$sourceLease=$null
    $report.phase='detach-exact-source-for-read-only'
    Assert-PathIdentity $source.path $source.held
    Dismount-DiskImage -ImagePath $source.path | Out-Null
    $detached=Get-DiskImage -ImagePath $source.path
    if ($detached.Attached -or $detached.ImagePath -cne $source.path) {throw 'Source detach not verified'}
    $report.detaches++
    $report.phase='mount-exact-source-read-only'
    Mount-DiskImage -ImagePath $source.path -StorageType VHDx -Access ReadOnly |Out-Null
    $pair=Get-DiagnosticPair $true
    $report.source_post=$pair.source;$report.read_only_attachment_requested=$true;$report.disk_read_only_observed=$true
    $report.phase='open-fresh-readonly-source-root-lease'
    $postTrace=[System.Collections.Generic.List[object]]::new();$report.post_native_steps=$postTrace
    $sourceLease=[FaddaFatRootLeaseR2]::Open($pair.source.volume_id,$postTrace)
    $report.phase='verify-fresh-readonly-source-root-lease'
    $post=Observe-OwnedRootLease $true 2 $pre.proof
    $report.post_readonly=$post.observation;$report.post_proof=$post.proof
    [void](Get-DiagnosticPair $true)
    $report.root_lease_transition_verified=$true
    if ($report.metadata_observation_attempts -ne 2 -or $report.raw_content_reads -ne 0 -or $report.source_leaf_writes -ne 0 -or
        $report.output_leaf_writes -ne 0 -or $report.product_launch_attempted -or $report.fixture_deletion_performed -or $report.save_attempts -ne 0) {throw 'Diagnostic scope/observation count mismatch'}
    $report.phase='verified'
} catch {
    $failure = $_.Exception.Message
    $report.failure = $failure
} finally {
    if ($null -ne $sourceLease) { $sourceLease.Dispose() }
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
}
if (-not $failure -and $report.phase -ceq 'verified' -and $report.detaches -eq 3) {$report.completed=$true}
$report | ConvertTo-Json -Depth 10 | Write-Output
if (-not $report.completed) {throw 'Owned root-only metadata diagnostic not qualified; see receipt'}
Write-Output 'OWNED_ROOT_LEASE_R2_DIAGNOSTIC_PASS'
