# One isolated hosted Windows FAT/exFAT exact known single-cluster positive QA only. No preview or unrelated recovery.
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
$FixtureSize = 24L
$FixtureHash = '6b0b47b3633a81c48df52f9b7ed00f07b82386cac607ef100239357f2d279220'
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
                Need(c>=2 && c<=(ulong)g.ClusterCount+1 && size==24 && size<=g.RootBytes);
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
                        Need(c>=2 && c<=(ulong)g.ClusterCount+1 && size==24 && valid==size && size<=(ulong)g.RootBytes);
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
            before.Size==24 && before.Size==after.Size && before.ValidSize==after.ValidSize &&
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

    const string KnownSmallSha="6b0b47b3633a81c48df52f9b7ed00f07b82386cac607ef100239357f2d279220";
    public sealed class DigestEvidence {
        public long ClusterOffset;
        public int ClusterBytes,HashedBytes;
        public string Sha256;
        public bool MatchesDeclaredHash;
    }
    static long PositiveClusterOffset(Geometry g,uint firstCluster,long partitionBytes) {
        Need(g!=null && (g.RootBytes==2048 || g.RootBytes==4096) && g.RootOffset>=512 && g.RootOffset%512==0 &&
            g.RootCluster>=2 && g.RootCluster<=(ulong)g.ClusterCount+1 && g.VolumeBytes>=g.RootBytes &&
            firstCluster>=2 && firstCluster<=(ulong)g.ClusterCount+1 && firstCluster!=g.RootCluster &&
            partitionBytes>0 && partitionBytes<=268435456 && g.VolumeBytes<=partitionBytes);
        checked {
            long off=g.RootOffset+((long)firstCluster-g.RootCluster)*g.RootBytes;
            long end=off+g.RootBytes;
            Need(off>=512 && off%512==0 && end<=33554432 && end<=g.VolumeBytes && end<=partitionBytes);
            Need(end<=g.RootOffset || off>=g.RootOffset+g.RootBytes);
            return off;
        }
    }
    // Hash exactly the declared 24 bytes, from the full aligned known cluster.
    // No raw bytes leave the helper; the caller discards this private array.
    public static string HashDeclaredSmallBytes(byte[] cluster,int clusterSize) {
        Need(cluster!=null && (clusterSize==2048 || clusterSize==4096) && cluster.Length==clusterSize);
        using(var sha=System.Security.Cryptography.SHA256.Create()) {
            return Convert.ToHexString(sha.ComputeHash(cluster,0,24)).ToLowerInvariant();
        }
    }
    public static DigestEvidence ModelDigest(byte[] cluster,Geometry g,uint firstCluster,long partitionBytes) {
        long off=PositiveClusterOffset(g,firstCluster,partitionBytes);
        string digest=HashDeclaredSmallBytes(cluster,g.RootBytes);
        return new DigestEvidence{ClusterOffset=off,ClusterBytes=g.RootBytes,HashedBytes=24,Sha256=digest,MatchesDeclaredHash=digest==KnownSmallSha};
    }
    // Authorized independent SHA-only observation of the one bound synthetic
    // positive, ONLY after the existing pre/post root transition and RO seal.
    // Retain no content or neighboring byte output. No boot/root reread here;
    // use the already independently proven geometry/slot after sealing.
    public static DigestEvidence VerifyKnownPositiveDigest(string ownedGuid,uint disk,long offset,long length,
            bool exfat,Evidence before,Evidence after) {
        AssertTransition(before,after,exfat);
        Need(after.Size==24 && after.ValidSize==24 && after.Deleted);
        Need(Regex.IsMatch(ownedGuid,@"^\\\\\?\\Volume\{[0-9a-fA-F-]{36}\}\\$"));
        Need(offset>0 && offset%512==0 && length>0 && length%512==0 &&
            offset<=268435456 && length<=268435456 && offset+length<=268435456);
        long target=PositiveClusterOffset(after.Geometry,after.FirstCluster,length);
        using(var h=CreateFileW(ownedGuid.TrimEnd('\\'),0x80000000,3,IntPtr.Zero,3,0,IntPtr.Zero)) {
            Win(!h.IsInvalid);
            CheckExtent(h,disk,offset,length);
            byte[] cluster=ExactMetadataRead(h,target,after.Geometry.RootBytes);
            try {
                var e=ModelDigest(cluster,after.Geometry,after.FirstCluster,length);
                Need(e.ClusterOffset==target);
                CheckExtent(h,disk,offset,length);
                return e;
            } finally {Array.Clear(cluster,0,cluster.Length);}
        }
    }
}

'@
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


# The source root is a distinct R2 volume-root lease; it is not an ordinary
# file identity, and no fabricated root ID is passed to the leaf guard.
function Assert-SourceLeafIdentity($Root,$Identity) {
    if ($null -eq $Root -or $Root.kind -cne 'volume-root-lease' -or $null -ne $Root.ordinary_file_id -or
        $Root.persistent.volume_serial -isnot [uint32] -or $Root.persistent.volume_serial -eq 0) {throw 'No qualified source root serial lease'}
    Assert-OrdinaryIdentity $Identity
    if ($Identity.Substring(0,8) -cne $Root.persistent.volume_serial.ToString('x8')) {throw 'Ordinary source leaf volume serial differs from root lease'}
}
function Test-SourceLeafIdentity {
    $root=@{kind='volume-root-lease';ordinary_file_id=$null;persistent=@{volume_serial=[uint32]1234}}
    Assert-SourceLeafIdentity $root '000004d2:0000000000000001'
    $checks=1
    foreach ($id in @('000004d2:0000000000000000','000004d3:0000000000000001',$null,'volume-root-lease')) {
        $denied=$false;try {Assert-SourceLeafIdentity $root $id} catch {$denied=$true}
        if (-not $denied) {throw 'Unqualified ordinary source leaf identity admitted'};$checks++
    }
    foreach ($field in @('kind','ordinary_file_id','volume_serial','unknown_serial')) {
        $bad=$root.Clone();$bad.persistent=$root.persistent.Clone()
        switch ($field) {
            'kind' {$bad.kind='ordinary-file'}
            'ordinary_file_id' {$bad.ordinary_file_id='000004d2:0000000000000001'}
            'volume_serial' {$bad.persistent.volume_serial=[uint32]0}
            'unknown_serial' {$bad.persistent.volume_serial=$null}
        }
        $denied=$false;try {Assert-SourceLeafIdentity $bad '000004d2:0000000000000001'} catch {$denied=$true}
        if (-not $denied) {throw 'Unqualified source root token admitted for ordinary leaf'};$checks++
    }
    Write-Output "OWNED_SOURCE_LEAF_ID_CASES=$checks"
}
function Assert-ExpectedReview([string]$Stdout,[string]$Stderr,[int]$Exit,$Expected) {
    if ($Exit -ne 0 -or $Stderr.TrimEnd([char]13,[char]10) -cne $ProvenanceNote) {throw 'Wrong exact review provenance/exit receipt'}
    $lines=@($Stdout.TrimEnd([char]13,[char]10) -split '\r?\n')
    if ($lines.Count -ne 2 -or $lines[0] -cnotmatch '^UNDELETE QUICK \(X:\): recoverable=1 partial=0 unrecoverable=0 \(\d+ ms\)$') {throw 'Not exactly one eligible independently bound synthetic metadata row'}
    $expectedId=if ($FixtureExfat) {"exfat-$($Expected.Slot)-$($Expected.FirstCluster)"} else {"fat32-$($Expected.Slot)-$($Expected.FirstCluster)"}
    if ($lines[1] -cne "  $expectedId | recoverable | 24 bytes | $FixtureAlias | -") {throw 'Row mismatch, not exact independent metadata proof'}
    return @{id=$expectedId;status='recoverable';size=24;name=$FixtureAlias;path='-';eligible=1;rows=1}
}
function Set-U16([byte[]]$B,[int]$P,[uint16]$V) {[BitConverter]::GetBytes($V).CopyTo($B,$P)}
function Set-U32([byte[]]$B,[int]$P,[uint32]$V) {[BitConverter]::GetBytes($V).CopyTo($B,$P)}
function Set-U64([byte[]]$B,[int]$P,[uint64]$V) {[BitConverter]::GetBytes($V).CopyTo($B,$P)}

function Assert-KnownDigest($Digest) {
    if ($null -eq $Digest -or $Digest.MatchesDeclaredHash -isnot [bool] -or -not $Digest.MatchesDeclaredHash -or
        $Digest.Sha256 -cne $FixtureHash -or $Digest.HashedBytes -ne 24 -or $Digest.ClusterBytes -ne $FixtureCluster -or
        $Digest.ClusterOffset -lt 512 -or $Digest.ClusterOffset % 512 -ne 0 -or
        $Digest.ClusterOffset + $Digest.ClusterBytes -gt 33554432) {throw 'Known synthetic SHA-only digest not exactly verified'}
}
function Assert-PositiveSaveAdmission($Review,$Expected,$Digest) {
    Assert-KnownDigest $Digest
    $id=if ($FixtureExfat) {"exfat-$($Expected.Slot)-$($Expected.FirstCluster)"} else {"fat32-$($Expected.Slot)-$($Expected.FirstCluster)"}
    if ($null -eq $Review -or $Review.rows -ne 1 -or $Review.eligible -ne 1 -or $Review.id -cne $id -or
        $Review.status -cne 'recoverable' -or $Review.size -ne 24 -or $Review.name -cne $FixtureAlias -or
        $Review.path -cne '-' -or $Expected.Deleted -isnot [bool] -or -not $Expected.Deleted -or $Expected.Size -ne 24 -or $Expected.ValidSize -ne 24) {
        throw 'Only the independently verified known single positive row may be saved'
    }
}
function Assert-ExactSaveReceipt($Save,$Observation) {
    if ($null -eq $Save -or $null -eq $Observation -or $Save.exit -ne 0 -or $Save.stderr -ne '' -or
        $Observation.count -ne 1 -or $Observation.exact_path -isnot [bool] -or -not $Observation.exact_path -or
        $Observation.ordinary_file -isnot [bool] -or -not $Observation.ordinary_file -or
        $Observation.name -cne $FixtureAlias -or $Observation.size -ne 24 -or $Observation.sha256 -cne $FixtureHash -or
        $Observation.links -ne 1) {throw 'Exact independent known positive output not confirmed'}
    Assert-OrdinaryIdentity $Observation.identity
    $expected='OK: G:\FaddaRecoveryOutput\'+$FixtureAlias+' | 24 bytes | sha256='+$FixtureHash
    if ($Save.stdout.TrimEnd([char]13,[char]10) -cne $expected) {throw 'Actual save CLI receipt differs from independently reread single known output'}
}
function Test-KnownDigestAndSaveReceipt {
    $model=[FaddaFatRootProof+Geometry]::new()
    $model.RootOffset=1024;$model.RootBytes=$FixtureCluster;$model.RootCluster=2;$model.ClusterCount=3
    $model.VolumeBytes=1024+3*$FixtureCluster
    $bytes=[byte[]]::new($FixtureCluster)
    [Text.Encoding]::ASCII.GetBytes('FADDA-RECOVERY-ASCII-V1'+[char]10).CopyTo($bytes,0)
    $d=[FaddaFatRootProof]::ModelDigest($bytes,$model,3,$model.VolumeBytes)
    Assert-KnownDigest $d
    $expected=@{Slot=5;FirstCluster=3;Deleted=$true;Size=24;ValidSize=24}
    $id=if ($FixtureExfat) {'exfat-5-3'} else {'fat32-5-3'}
    $r=@{id=$id;status='recoverable';size=24;name=$FixtureAlias;path='-';eligible=1;rows=1}
    Assert-PositiveSaveAdmission $r $expected $d
    $count=2
    $wrong=[byte[]]$bytes.Clone();$wrong[0]=0x4e
    $wrongDigest=[FaddaFatRootProof]::ModelDigest($wrong,$model,3,$model.VolumeBytes)
    if ($wrongDigest.MatchesDeclaredHash -or $wrongDigest.Sha256 -ceq $FixtureHash) {throw 'Wrong same-length synthetic bytes admitted to known digest'}
    $denied=$false;try {Assert-PositiveSaveAdmission $r $expected $wrongDigest} catch {$denied=$true}
    if (-not $denied) {throw 'Wrong known synthetic digest admitted to save'};$count++
    foreach ($cluster in @(2,1,6)) {
        $denied=$false;try {[void][FaddaFatRootProof]::ModelDigest($bytes,$model,[uint32]$cluster,$model.VolumeBytes)} catch {$denied=$true}
        if (-not $denied) {throw 'Unqualified target cluster admitted'};$count++
    }
    $denied=$false;try {[void][FaddaFatRootProof]::ModelDigest([byte[]]::new(24),$model,3,$model.VolumeBytes)} catch {$denied=$true}
    if (-not $denied) {throw 'Clipped digest input admitted'};$count++
    foreach ($fault in @(@('rows',2),@('eligible',0),@('id','other'),@('status','unrecoverable'),@('size',25),@('name','KEEP.DAT'),@('path','X:\Unknown'))) {
        $bad=$r.Clone();$bad[$fault[0]]=$fault[1]
        $denied=$false;try {Assert-PositiveSaveAdmission $bad $expected $d} catch {$denied=$true}
        if (-not $denied) {throw 'Unqualified save row admitted'};$count++
    }
    $badExpected=$expected.Clone();$badExpected.ValidSize=23
    $denied=$false;try {Assert-PositiveSaveAdmission $r $badExpected $d} catch {$denied=$true}
    if (-not $denied) {throw 'Uninitialized logical tail admitted'};$count++
    $o=@{count=1;exact_path=$true;ordinary_file=$true;name=$FixtureAlias;size=24;sha256=$FixtureHash;identity='aabbccdd:0000000000004321';links=1}
    $s=@{exit=0;stderr='';stdout=('OK: G:\FaddaRecoveryOutput\'+$FixtureAlias+' | 24 bytes | sha256='+$FixtureHash)}
    Assert-ExactSaveReceipt $s $o;$count++
    foreach ($fault in @(@('count',2),@('exact_path',$false),@('ordinary_file',$false),@('size',23),@('name','KEEP.DAT'),@('sha256',('0'*64)),@('identity','aabbccdd:0000000000000000'),@('links',2))) {
        $bad=$o.Clone();$bad[$fault[0]]=$fault[1]
        $denied=$false;try {Assert-ExactSaveReceipt $s $bad} catch {$denied=$true}
        if (-not $denied) {throw 'Unqualified output observation admitted'};$count++
    }
    foreach ($fault in @(@('exit',1),@('stderr','ERR: synthetic'),@('stdout',$s.stdout.Replace('24 bytes','25 bytes')),@('stdout',$s.stdout.Replace('G:\','X:\')))) {
        $bad=$s.Clone();$bad[$fault[0]]=$fault[1]
        $denied=$false;try {Assert-ExactSaveReceipt $bad $o} catch {$denied=$true}
        if (-not $denied) {throw 'Unqualified save receipt admitted'};$count++
    }
    Write-Output "OWNED_KNOWN_SINGLE_SAVE_MODEL_CASES=$count"
}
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
            $r[32]=0xc0;$r[35]=9;Set-U64 $r 40 24;Set-U32 $r 52 20;Set-U64 $r 56 24
            $r[64]=0xc1;[Text.Encoding]::Unicode.GetBytes('تقرير.txt').CopyTo($r,66)
        } else {
            [Text.Encoding]::ASCII.GetBytes('DROP    TXT').CopyTo($r,0);$r[11]=0x20
            Set-U16 $r 26 20;Set-U32 $r 28 24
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
                'wrong-size' {if ($ex) {Set-U64 $bad 56 25} else {Set-U32 $bad 28 25}}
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
    $header='UNDELETE QUICK (X:): recoverable=1 partial=0 unrecoverable=0 (1 ms)'
    $line="  $id | recoverable | 24 bytes | $FixtureAlias | -"
    $nl=[Environment]::NewLine;$valid=$header+$nl+$line
    [void](Assert-ExpectedReview $valid ($ProvenanceNote+$nl) 0 $e);$checks++
    foreach ($bad in @($header,($valid+$nl+$line),$valid.Replace('X:','G:'),$valid.Replace('24 bytes','25 bytes'),$valid.Replace($id,$id+'1'),$valid.Replace('recoverable |','unrecoverable |'),$valid.Replace(' | -',' | X:\Other'))) {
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
    Test-OwnedRootModel
    Test-SourceLeafIdentity
    Test-KnownDigestAndSaveReceipt
    return
}

if (-not $Acceptance -or -not $IsWindows -or $RunnerEnvironment -cne 'github-hosted' -or
    $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:RUNNER_OS -cne 'Windows' -or
    $env:RUNNER_ARCH -cne 'X64' -or $env:GITHUB_ACTIONS -cne 'true' -or
    $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or
    $env:GITHUB_REF -cne 'refs/heads/dot/fadda-exfat-owned-single-cluster-positive-20261225' -or
    $env:GITHUB_WORKFLOW_REF -cne '6oody/fadda/.github/workflows/exfat-owned-single-cluster-positive.yml@refs/heads/dot/fadda-exfat-owned-single-cluster-positive-20261225' -or
    $env:GITHUB_EVENT_NAME -cne 'push' -or $env:GITHUB_SHA -cnotmatch '^[0-9a-f]{40}$' -or
    $env:GITHUB_WORKFLOW_SHA -cne $env:GITHUB_SHA -or $env:GITHUB_RUN_ID -cnotmatch '^[1-9][0-9]*$' -or
    $env:GITHUB_RUN_ATTEMPT -cnotmatch '^[1-9][0-9]*$' -or $env:SystemDrive -cnotmatch '^[A-Z]:$' -or
    $env:SystemDrive -in @('G:', 'X:')) { throw 'Not the isolated authorized packaged recovery fixture workflow' }
$head = (& git -C (Split-Path -Parent $PSScriptRoot) rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $head -cne $env:GITHUB_SHA) { throw 'Checkout identity mismatch' }
$parent = (& git -C (Split-Path -Parent $PSScriptRoot) rev-parse 'HEAD^' | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $parent -cne '3c647f4a2604c3e206ecabbfc871a0d5fe1d87b7') {
    throw 'Not the exact verified integrated source parent'
}
$changed=@(& git -C (Split-Path -Parent $PSScriptRoot) diff --name-only HEAD^ HEAD)
if ($LASTEXITCODE -ne 0) {throw 'Cannot verify changed paths'}
$allowed=@('.github/workflows/exfat-owned-single-cluster-positive.yml','docs/wayfinder/exfat-owned-single-cluster-positive.md',
    'windows-fadda/scripts/recovery_owned_fixture_guard.ps1','windows-fadda/scripts/exfat_owned_single_cluster_positive.ps1')
if ($changed.Count -ne $allowed.Count) {throw 'Unexpected acceptance-branch changes'}
foreach ($name in $changed) {if ($name -cnotin $allowed) {throw 'Product source differs from integrated SHA'}}
$tracked=@(& git -C (Split-Path -Parent $PSScriptRoot) status --porcelain --untracked-files=no)
if ($LASTEXITCODE -ne 0 -or $tracked.Count -ne 0) {throw 'Tracked snapshot not clean'}
$pins=@{
    'windows-fadda/crates/fadda-undelete/src/fat.rs'='de4b4b284f52395872313fbeafedd0e9f1219917'
    'windows-fadda/crates/fadda-undelete/src/lib.rs'='98620accc37cb6da524bb0f22824bde1e2b11592'
    'windows-fadda/crates/fadda-undelete/src/mft_stream.rs'='1763fce3981e8fa32d1f207ef4807af6fe323e62'
    'windows-fadda/crates/fadda-cli/src/main.rs'='7c64d1807f73d4705e822fbfaa1637ead3f49660'
    'windows-fadda/crates/fadda-ui/src/layout.rs'='c7f04c0621f46723c4de2ca13de240c938db6b74'
    'windows-fadda/crates/fadda-ui/src/state.rs'='22463559cc49df85d18158d605f93d528ef6690a'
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
    if ($Volume.letter -cne 'G' -or $Volume.filesystem -cne 'NTFS') {throw 'Only G ordinary root uses old nonzero file-ID proof'}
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
    $isSource=$Root.kind -ceq 'volume-root-lease'
    if ($isSource) {
        if ($Root.read_only -or $Leaf -cnotin @($FixturePositive,'KEEP.DAT','FADDAOWN.TXT')) {throw 'Not exact writable preseal synthetic source leaf'}
    } elseif (-not [object]::ReferenceEquals($Root,$script:outputRoot) -or $Leaf -cne 'fadda-owner.txt') {throw 'Not exact output marker leaf'}
    if ($Leaf -notmatch '^[^\\/:*?"<>|\x00-\x1F]+$' -or $Leaf -in @('.','..')) {throw 'Invalid fixed synthetic leaf'}
    $rootPath=Get-ExactFixtureRootPath $Root
    $path=$rootPath.TrimEnd('\')+'\'+$Leaf
    if ($isSource) {$report.source_leaf_create_attempts++} else {$report.output_marker_create_attempts++}
    $file=[IO.FileStream]::new($path,[IO.FileMode]::CreateNew,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
    try {
        $info=[FaddaOwnedIdentity]::Read($file.SafeFileHandle)
        if ($info.FinalPath -ine $path -or $info.Directory -or $info.Reparse -or $info.Links -ne 1 -or $info.Size -ne 0) {throw 'New ordinary synthetic leaf not bound to exact owned root'}
        if ($isSource) {Assert-SourceLeafIdentity $Root $info.Identity} else {Assert-OrdinaryIdentity $info.Identity}
        $file.Write($Bytes,0,$Bytes.Length)
        $file.Flush($true);$file.Position=0
        if ($isSource) {$report.source_leaf_content_writes++} else {$report.output_marker_content_writes++}
        $hash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($file)).ToLowerInvariant()
        $after=[FaddaOwnedIdentity]::Read($file.SafeFileHandle)
        if ($after.FinalPath -ine $path -or $after.Directory -or $after.Reparse -or $after.Links -ne 1 -or
            $after.Identity -cne $info.Identity -or $after.Size -ne $Bytes.Length) {throw 'Synthetic ordinary leaf identity/size changed while written'}
        if ($isSource) {Assert-SourceLeafIdentity $Root $after.Identity} else {Assert-OrdinaryIdentity $after.Identity}
        return @{name=$Leaf;identity=$after.Identity;size=[long]$after.Size;sha256=$hash}
    } finally {$file.Dispose()}
}
function Read-OwnedSynthetic($Root,$Expected) {
    $isSource=$Root.kind -ceq 'volume-root-lease'
    if ($isSource) {
        if ($Expected.name -cnotin @($FixturePositive,'KEEP.DAT','FADDAOWN.TXT')) {throw 'Not a declared source synthetic leaf'}
    } elseif (-not [object]::ReferenceEquals($Root,$script:outputRoot) -or $Expected.name -cne 'fadda-owner.txt') {throw 'Not declared output marker'}
    $rootPath=Get-ExactFixtureRootPath $Root
    $path=$rootPath.TrimEnd('\')+'\'+$Expected.name
    $file=[IO.FileStream]::new($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
    try {
        $info=[FaddaOwnedIdentity]::Read($file.SafeFileHandle)
        if ($info.FinalPath -ine $path -or $info.Directory -or $info.Reparse -or $info.Links -ne 1 -or
            $info.Identity -cne $Expected.identity -or $info.Size -ne $Expected.size) {throw 'Synthetic ordinary leaf identity or size changed'}
        if ($isSource) {Assert-SourceLeafIdentity $Root $info.Identity} else {Assert-OrdinaryIdentity $info.Identity}
        $hash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($file)).ToLowerInvariant()
        if ($hash -cne $Expected.sha256) {throw 'Synthetic leaf hash changed'}
    } finally {$file.Dispose()}
}
function Remove-OwnedPositive($Root,$Record) {
    if ($Root.kind -cne 'volume-root-lease' -or $Root.read_only -or $Record.name -cne $FixturePositive -or
        $Record.size -ne $FixtureSize -or $Record.sha256 -cne $FixtureHash -or
        $Root.persistent.volume_id -ine $source.volume.volume_id -or $report.deletion_attempts -ne 0) {throw 'Refusing deletion outside exact owned single positive declaration'}
    Assert-SourceLeafIdentity $Root $Record.identity
    $rootPath=Get-ExactFixtureRootPath $Root
    $path=$rootPath.TrimEnd('\')+'\'+$Record.name
    $h=[FaddaOwnedIdentity]::OpenOwnedDelete($path)
    $f=$null
    try {
        $i=[FaddaOwnedIdentity]::Read($h)
        if ($i.FinalPath -ine $path -or $i.Directory -or $i.Reparse -or $i.Links -ne 1 -or $i.Identity -cne $Record.identity -or $i.Size -ne $Record.size) {throw 'Positive deletion identity not exact'}
        Assert-SourceLeafIdentity $Root $i.Identity
        $f=[IO.FileStream]::new($h,[IO.FileAccess]::Read)
        $hash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($f)).ToLowerInvariant()
        if ($hash -cne $Record.sha256) {throw 'Positive deletion hash mismatch'}
        $report.deletion_attempts++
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
    $rootPath=Get-ExactFixtureRootPath $Root
    return ,@([IO.Directory]::EnumerateFileSystemEntries($rootPath) | ForEach-Object {[IO.Path]::GetFileName($_)})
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
function Assert-BoundOutputRoot($Pair,$OutputRoot,$OutputFixture) {
    $fresh=Open-OwnedVolumeRoot $Pair.output
    try {
        if ($fresh.info.Identity -cne $OutputRoot.info.Identity -or $fresh.info.FinalPath -ine $OutputRoot.info.FinalPath) {throw 'Ordinary G root binding changed'}
        Assert-OrdinaryIdentity $fresh.info.Identity
        if ($null -ne $OutputFixture) {
            $child=Open-OwnedMetadata 'G:\FaddaRecoveryOutput' $true
            try {if ($child.info.Identity -cne $OutputFixture.info.Identity -or $child.info.FinalPath -ine $OutputFixture.info.FinalPath) {throw 'G output child binding changed'}}
            finally {$child.handle.Dispose()}
        }
    } finally {$fresh.handle.Dispose()}
}
function New-QualifiedR2Root($Pair,[bool]$ReadOnly,[int]$Session,$Prior) {
    $p=Assert-OwnedPair $source.volume $output.volume $source $output $ReadOnly
    $report.pair_rechecks++
    if ($p.source.disk_number -ne $Pair.source.disk_number -or $p.source.volume_id -ine $Pair.source.volume_id -or
        $p.source.letter -cne 'X' -or $p.source.read_only -ne $ReadOnly -or $p.source.disk_number -eq $p.output.disk_number) {throw 'Fresh source binding mismatches requested exact role'}
    Assert-BoundOutputRoot $p $outputRoot $outputFixture
    $trace=[System.Collections.Generic.List[object]]::new();$report.latest_root_native_steps=$trace
    $report.r2_root_observation_attempts++
    $native=$null
    try {
        $native=[FaddaFatRootLeaseR2]::Open($p.source.volume_id,$trace)
        $facts=$native.Observe($FixtureFs,$FixtureLabel,$ReadOnly,[uint32]$p.source.disk_number,[long]$p.source.partition_offset,[long]$p.source.partition_size)
        $again=Assert-OwnedPair $source.volume $output.volume $source $output $ReadOnly
        $report.pair_rechecks++
        if ($again.source.disk_number -ne $p.source.disk_number -or $again.source.volume_id -ine $p.source.volume_id) {throw 'Source changed during R2 root observation'}
        Assert-BoundOutputRoot $again $outputRoot $outputFixture
        $o=@{source_owner_verified=$true;output_owner_verified=$true;mount_calls_succeeded=$true;same_live_session=$true;session=$Session
            mount_before=$facts.MountBefore;mount_after=$facts.MountAfter;guid=$facts.Guid
            letter_root=(Convert-RootObservedFacts $facts.LetterRoot);guid_root=(Convert-RootObservedFacts $facts.GuidRoot)
            extent=@{live=$true;metadata_only=$true;query_ok=$true;guid=$facts.Guid;response_bytes=[long]$facts.Extent.ResponseBytes
                count=[long]$facts.Extent.Count;disk_number=[long]$facts.Extent.DiskNumber
                offset=[long]$facts.Extent.Offset;length=[long]$facts.Extent.Length}}
        $report.latest_root_metadata=$o
        $proof=Assert-RootLeaseObservation $again $o $ReadOnly $Session $outputRoot.info.Identity $Prior
        if ($trace.Count -ne 17 -or @($trace | Where-Object {-not $_.Success -or $null -ne $_.Win32Error}).Count -ne 0) {throw 'R2 root native observation ledger incomplete'}
        $report.r2_root_observations_verified++
        return @{native=$native;proof=$proof;observation=$o;trace=$trace}
    } catch {if ($null -ne $native) {$native.Dispose()};throw}
}
function Get-ExactFixtureRootPath($Root) {
    if ($null -eq $Root) {throw 'Missing fixture root'}
    if ($Root.kind -ceq 'volume-root-lease') {
        if ($null -eq $script:sourceLease -or -not [object]::ReferenceEquals($Root,$script:sourceRoot) -or $null -ne $Root.ordinary_file_id -or
            $Root.persistent.volume_id -ine $source.volume.volume_id) {throw 'Stale/noncurrent source volume-root lease'}
        return $source.volume.volume_id # exact original measured GUID spelling; persistent lowercased key is comparison only
    }
    if (-not [object]::ReferenceEquals($Root,$script:outputRoot) -and
        ($null -eq $script:outputFixture -or -not [object]::ReferenceEquals($Root,$script:outputFixture))) {throw 'Neither exact ordinary output root nor current source root capability'}
    Assert-OrdinaryIdentity $Root.info.Identity
    return $Root.info.FinalPath
}
function Assert-BoundRoots($Pair,$SourceRoot,$OutputRoot,$OutputFixture) {
    if ($null -eq $script:sourceLease -or -not [object]::ReferenceEquals($SourceRoot,$script:sourceRoot) -or
        $SourceRoot.kind -cne 'volume-root-lease' -or $SourceRoot.persistent.volume_id -ine $Pair.source.volume_id -or
        $SourceRoot.read_only -ne $Pair.source.read_only) {throw 'Missing current retained R2 root lease'}
    Assert-BoundOutputRoot $Pair $OutputRoot $OutputFixture
    $fresh=New-QualifiedR2Root $Pair $Pair.source.read_only $SourceRoot.session $SourceRoot
    try {
        if ($fresh.proof.kind -cne 'volume-root-lease' -or $null -ne $fresh.proof.ordinary_file_id) {throw 'Unexpected ordinary root identity'}
        $report.r2_root_rechecks++
    } finally {$fresh.native.Dispose()}
    Assert-BoundOutputRoot $Pair $OutputRoot $OutputFixture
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
        $p.source.volume_id -ine $sourceRoot.persistent.volume_id -or $p.source.read_only -ne $Deleted -or
        $p.source.logical_sector -ne 512 -or $p.source.disk_number -eq $p.output.disk_number) {throw 'Exact synthetic source role not proven'}
    if ($report.metadata_read_attempts -ge 2) {throw 'No repeat raw metadata observation'}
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

function Observe-KnownPositiveDigest($Before,$After) {
    $p=Assert-CurrentPair $true
    if (-not $report.metadata_transition_verified -or -not $report.product_launched -or
        $report.digest_read_attempts -ne 0 -or -not $p.source.read_only -or
        $p.source.letter -cne 'X' -or $p.source.volume_id -ine $sourceRoot.persistent.volume_id -or
        $p.source.disk_number -eq $p.output.disk_number) {throw 'No authority for exact known-positive SHA-only observation'}
    $report.digest_read_attempts++
    try {
        $digest=[FaddaFatRootProof]::VerifyKnownPositiveDigest($p.source.volume_id,[uint32]$p.source.disk_number,
            [long]$p.source.partition_offset,[long]$p.source.partition_size,$FixtureExfat,$Before,$After)
        $report.known_positive_digest=$digest
    } finally {
        $again=Assert-CurrentPair $true
        if ($again.source.disk_number -ne $p.source.disk_number) {throw 'Sealed source changed during exact digest observation'}
    }
    Assert-KnownDigest $digest
    $report.known_positive_digest_verified=$true
    return $digest
}
function Invoke-ExactSinglePositiveSave($Review,$Expected,$Digest) {
    Assert-BinaryUnchanged $binary
    $pair=Assert-CurrentPair $true
    Assert-EmptyOutput
    Assert-PositiveSaveAdmission $Review $Expected $Digest
    if (-not $report.known_positive_digest_verified -or -not $report.metadata_transition_verified -or
        -not $report.product_launched -or $report.save_attempts -ne 0 -or $pair.source.letter -cne 'X' -or
        -not $pair.source.read_only -or $pair.output.letter -cne 'G' -or
        $pair.source.disk_number -eq $pair.output.disk_number) {throw 'Known positive save scope not proven or repeated'}
    $info=[Diagnostics.ProcessStartInfo]::new()
    $info.FileName=$binary.path;$info.UseShellExecute=$false
    $info.RedirectStandardOutput=$true;$info.RedirectStandardError=$true
    $info.StandardOutputEncoding=[Text.UTF8Encoding]::new($false,$true)
    $info.StandardErrorEncoding=[Text.UTF8Encoding]::new($false,$true)
    $info.WorkingDirectory=$work;$info.CreateNoWindow=$true
    # One exact independently bound positive ID; product internally rescans X
    # Quick prefix and uses the eligible Resident path. No other action/row.
    foreach ($arg in @('--undelete-recover','X',$Review.id,'G:\FaddaRecoveryOutput')) {$info.ArgumentList.Add($arg)}
    $p=[Diagnostics.Process]::new()
    try {
        $p.StartInfo=$info;$report.save_attempts++;$report.product_save_launch_attempted=$true
        if (-not $p.Start()) {throw 'Known positive save process not launched'}
        $report.product_save_launched=$true
        $out=$p.StandardOutput.ReadToEndAsync();$err=$p.StandardError.ReadToEndAsync()
        if (-not $p.WaitForExit(120000)) {$p.Kill();$p.WaitForExit();throw 'Scoped save CLI timeout'}
        return @{stdout=$out.GetAwaiter().GetResult();stderr=$err.GetAwaiter().GetResult();exit=$p.ExitCode}
    } finally {$p.Dispose()}
}
function Get-IndependentKnownOutputObservation {
    Assert-RootNames $outputRoot @($outputBaseline+@('fadda-owner.txt','FaddaRecoveryOutput'))
    $entries=@([IO.Directory]::EnumerateFileSystemEntries($outputFixture.info.FinalPath))
    $o=@{count=$entries.Count;exact_path=$false;ordinary_file=$false;name=$null;size=$null;sha256=$null;links=$null;identity=$null}
    if ($entries.Count -ne 1) {return $o} # no unknown file content inspected
    $name=[IO.Path]::GetFileName($entries[0]);$o.name=$name
    if ($name -cne $FixtureAlias) {return $o} # no negative/unexpected file opened
    $path=$outputFixture.info.FinalPath.TrimEnd('\')+'\'+$FixtureAlias
    $meta=Open-OwnedMetadata $path $false
    try {
        if ($meta.info.FinalPath -ine $path -or $meta.info.Directory -or $meta.info.Reparse -or $meta.info.Links -ne 1) {return $o}
        $f=[IO.FileStream]::new($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
        try {
            $i=[FaddaOwnedIdentity]::Read($f.SafeFileHandle)
            Assert-OrdinaryIdentity $i.Identity
            if ($i.FinalPath -ine $path -or $i.Identity -cne $meta.info.Identity -or $i.Directory -or $i.Reparse -or $i.Links -ne 1 -or
                $i.Identity.Substring(0,8) -cne $outputRoot.info.Identity.Substring(0,8)) {return $o}
            $o.exact_path=$true;$o.ordinary_file=$true;$o.links=[long]$i.Links;$o.identity=$i.Identity;$o.size=[long]$i.Size
            if ($i.Size -ne 24) {return $o} # wrong sized result not read
            $o.sha256=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($f)).ToLowerInvariant()
            return $o
        } finally {$f.Dispose()}
    } finally {$meta.handle.Dispose()}
}
$report = [ordered]@{
    commit_sha = $head; run_id = $env:GITHUB_RUN_ID; run_attempt = $env:GITHUB_RUN_ATTEMPT
    nonce = $nonce; system_drive = $env:SystemDrive; runner_environment = $RunnerEnvironment
    scope = "one owned $FixtureFs exact 24-byte synthetic single-cluster positive QA only; no preview or unrelated recovery"
    integrated_source_sha = $parent; filesystem=$FixtureFs; expected_cluster=$FixtureCluster
    fixture_deletion_performed = $false; metadata_read_attempts=0; metadata_transition_verified=$false
    save_attempts = 0; product_launch_attempted = $false; product_launched = $false
    product_save_launch_attempted=$false;product_save_launched=$false;digest_read_attempts=0;known_positive_digest_verified=$false
    phase = 'new-work'; completed = $false; pair_rechecks = 0; detaches = 0
    r2_root_observation_attempts=0;r2_root_observations_verified=0;r2_root_rechecks=0;source_leaf_create_attempts=0
    source_leaf_content_writes=0;output_marker_create_attempts=0;output_marker_content_writes=0;deletion_attempts=0
}
$images = [Collections.Generic.List[object]]::new()
$workHandle = $null; $sourceRoot = $null; $sourceLease = $null; $outputRoot = $null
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
    $report.phase='qualify-fresh-R2-source-root-before-fixture'
    $outputRoot=Open-OwnedVolumeRoot $pair.output
    $outputRootId=$outputRoot.info.Identity
    $initial=New-QualifiedR2Root $pair $false 1 $null
    $sourceLease=$initial.native;$sourceRoot=$initial.proof
    $report.r2_primary_pre=$initial.proof;$report.r2_primary_pre_metadata=$initial.observation;$report.r2_primary_pre_native_steps=$initial.trace
    $sourceBaseline=Assert-InitialRootNames $sourceRoot
    $outputBaseline=Assert-InitialRootNames $outputRoot
    $outputFixture=Open-OwnedChildDirectory $outputRoot 'FaddaRecoveryOutput' $true
    $outputFixtureId=$outputFixture.info.Identity
    $report.phase='write-owned-fixed-synthetic-only'
    [void](Assert-CurrentPair $false)
    $markerBytes=[Text.Encoding]::ASCII.GetBytes($nonce)
    $sourceMarker=Write-OwnedSynthetic $sourceRoot 'FADDAOWN.TXT' $markerBytes
    [void](Assert-CurrentPair $false)
    $outputMarker=Write-OwnedSynthetic $outputRoot 'fadda-owner.txt' $markerBytes
    [void](Assert-CurrentPair $false)
    $positive=Write-OwnedSynthetic $sourceRoot $FixturePositive (Get-FaddaSyntheticRecoveryBytes 'fadda-ascii.txt')
    if ($positive.size -ne $FixtureSize -or $positive.sha256 -cne $FixtureHash) {throw 'Synthetic fixed positive hash mismatch'}
    [void](Assert-CurrentPair $false)
    $negative=Write-OwnedSynthetic $sourceRoot 'KEEP.DAT' (Get-FaddaSyntheticRecoveryBytes 'not-deleted-control.txt')
    if ($negative.size -ne 39 -or $negative.sha256 -cne $NegativeHash) {throw 'Synthetic fixed negative hash mismatch'}
    $report.positive=$positive;$report.negative=$negative
    [void](Assert-CurrentPair $false)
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
    [void](Assert-CurrentPair $false)
    Remove-OwnedPositive $sourceRoot $positive
    $report.fixture_deletion_performed=$true
    [void](Assert-CurrentPair $false)
    Assert-RootNames $sourceRoot @($sourceBaseline+@('FADDAOWN.TXT','KEEP.DAT'))
    Read-OwnedSynthetic $sourceRoot $negative;Read-OwnedSynthetic $sourceRoot $sourceMarker
    [void](Assert-CurrentPair $false)
    $previousRoot=$sourceRoot
    $sourceLease.Dispose();$sourceLease=$null;$sourceRoot=$null
    $report.phase='seal-source-read-only'
    Assert-PathIdentity $source.path $source.held
    Dismount-DiskImage -ImagePath $source.path | Out-Null
    $detached=Get-DiskImage -ImagePath $source.path
    if ($detached.Attached -or $detached.ImagePath -cne $source.path) {throw 'Source exact detach not verified'}
    $report.detaches++
    Mount-DiskImage -ImagePath $source.path -StorageType VHDx -Access ReadOnly | Out-Null
    $sealed=Assert-OwnedPair $source.volume $output.volume $source $output $true
    $report.pair_rechecks++
    $report.phase='qualify-fresh-readonly-R2-source-root'
    $sealedRoot=New-QualifiedR2Root $sealed $true 2 $previousRoot
    $sourceLease=$sealedRoot.native;$sourceRoot=$sealedRoot.proof
    $report.r2_primary_post=$sealedRoot.proof;$report.r2_primary_post_metadata=$sealedRoot.observation;$report.r2_primary_post_native_steps=$sealedRoot.trace
    if ($outputRoot.info.Identity -cne $outputRootId -or $outputFixture.info.Identity -cne $outputFixtureId) {throw 'Ordinary output root identity changed after sealing'}
    [void](Assert-CurrentPair $true)
    $report.source=$sealed.source;$report.source_read_only_attachment_requested=$true;$report.source_disk_read_only_observed=$true
    $report.source_root_ordinary_file_id=$null;$report.output_root_id=$outputRootId;$report.output_fixture_id=$outputFixtureId
    $report.phase='prove-same-deleted-root-slot-on-sealed-source'
    Assert-RootNames $sourceRoot @($sourceBaseline+@('FADDAOWN.TXT','KEEP.DAT'))
    Read-OwnedSynthetic $sourceRoot $sourceMarker;Read-OwnedSynthetic $sourceRoot $negative;Read-OwnedSynthetic $outputRoot $outputMarker
    Assert-EmptyOutput
    $after=Observe-ExactSourceRoot $true
    $report.postdelete_metadata=$after
    [FaddaFatRootProof]::AssertTransition($before,$after,$FixtureExfat)
    $report.metadata_transition_verified=$true
    $report.phase='one-exact-packaged-quick-review-before-SHA-gate'
    try {$quick=Invoke-ExactMetadataReview}
    finally {
        [void](Assert-CurrentPair $true)
        Assert-BinaryUnchanged $binary
        Assert-RootNames $sourceRoot @($sourceBaseline+@('FADDAOWN.TXT','KEEP.DAT'))
        Read-OwnedSynthetic $sourceRoot $negative;Read-OwnedSynthetic $sourceRoot $sourceMarker;Read-OwnedSynthetic $outputRoot $outputMarker
        Assert-EmptyOutput
        $report.source_marker_readback=$true;$report.output_marker_readback=$true;$report.negative_preserved=$true;$report.output_empty_after_review=$true
    }
    $report.review_exit=$quick.exit
    $review=Assert-ExpectedReview $quick.stdout $quick.stderr $quick.exit $after
    $report.review=$review;$report.exact_provenance_note=$true
    if ($report.metadata_read_attempts -ne 2 -or $report.save_attempts -ne 0 -or $review.eligible -ne 1 -or $review.rows -ne 1) {throw 'Unexpected exact single-cluster review counters'}
    $report.phase='independent-SHA-only-known-source-cluster-on-sealed-X'
    $digest=Observe-KnownPositiveDigest $before $after
    $report.phase='save-one-exact-known-positive-to-owned-G'
    try {
        $save=Invoke-ExactSinglePositiveSave $review $after $digest
    } finally {
        [void](Assert-CurrentPair $true)
        Assert-BinaryUnchanged $binary
        Assert-RootNames $sourceRoot @($sourceBaseline+@('FADDAOWN.TXT','KEEP.DAT'))
        Read-OwnedSynthetic $sourceRoot $negative;Read-OwnedSynthetic $sourceRoot $sourceMarker;Read-OwnedSynthetic $outputRoot $outputMarker
        $report.negative_preserved_after_save=$true;$report.source_marker_after_save=$true;$report.output_marker_after_save=$true
        $report.output_observation=Get-IndependentKnownOutputObservation
        [void](Assert-CurrentPair $true)
        Assert-BinaryUnchanged $binary
    }
    $report.save_exit=$save.exit
    Assert-ExactSaveReceipt $save $report.output_observation
    $report.exact_save_receipt=$true
    if ($report.metadata_read_attempts -ne 2 -or $report.digest_read_attempts -ne 1 -or
        -not $report.known_positive_digest_verified -or $report.save_attempts -ne 1 -or -not $report.product_save_launched -or
        $report.r2_root_observations_verified -ne $report.r2_root_observation_attempts -or $report.r2_root_rechecks -lt 1 -or
        $report.source_leaf_content_writes -ne 3 -or $report.output_marker_content_writes -ne 1 -or $report.deletion_attempts -ne 1) {throw 'Unexpected exact single known positive acceptance counters'}
    $report.oracle=@{exact_matches=1;wrong_bytes=0;negative_saves=0;unexpected_saves=0;duplicate_saves=0;disallowed_saves=0}
    $report.phase='verified'
} catch {
    $failure = $_.Exception.Message
    $report.failure = $failure
} finally {
    if ($null -ne $outputFixture) { $outputFixture.handle.Dispose() }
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
    if ($null -ne $binary) { $binary.handle.Dispose() }
    if ($null -ne $buildSource) { $buildSource.handle.Dispose() }
}
if (-not $failure -and $report.phase -ceq 'verified' -and $report.detaches -eq 3) {
    $report.completed = $true
}
$report | ConvertTo-Json -Depth 8 | Write-Output
if (-not $report.completed) { throw 'Owned exact single-cluster positive not qualified; see scoped receipt' }
Write-Output 'OWNED_FAT_SINGLE_POSITIVE_PASS'
