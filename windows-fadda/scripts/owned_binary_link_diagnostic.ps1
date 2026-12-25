# Read-only ordinary metadata of the one exact integrated build output.
# No Fadda launch, no mount, no file deletion, no raw disk or other data.
$ErrorActionPreference='Stop'
if ($env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:RUNNER_OS -cne 'Windows' -or $env:RUNNER_ARCH -cne 'X64' -or
    $env:GITHUB_ACTIONS -cne 'true' -or $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or
    $env:GITHUB_REF -cne 'refs/heads/dot/fadda-owned-binary-link-diagnostic-20261225' -or
    $env:GITHUB_WORKFLOW_REF -cne '6oody/fadda/.github/workflows/owned-binary-link-diagnostic.yml@refs/heads/dot/fadda-owned-binary-link-diagnostic-20261225' -or
    $env:GITHUB_EVENT_NAME -cne 'push' -or $env:GITHUB_WORKFLOW_SHA -cne $env:GITHUB_SHA) {throw 'Diagnostic scope not exact'}
$root=Split-Path -Parent $PSScriptRoot
if ((git -C $root rev-parse HEAD).Trim() -cne $env:GITHUB_SHA -or
    (git -C $root rev-parse HEAD^).Trim() -cne '6c4ccc9ab42fda1df45318bcf605897c03e6c1d3') {throw 'Exact integrated source required'}
$allow=@('.github/workflows/owned-binary-link-diagnostic.yml','windows-fadda/scripts/owned_binary_link_diagnostic.ps1')
$changed=@(git -C $root diff --name-only HEAD^ HEAD)
if ($LASTEXITCODE -ne 0 -or $changed.Count -ne $allow.Count) {throw 'Unexpected diagnostic changes'}
foreach ($item in $changed) {if ($item -cnotin $allow) {throw 'Product source changed'}}
if (@(git -C $root status --porcelain --untracked-files=no).Count -ne 0) {throw 'Tracked snapshot not clean'}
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
$receipt=[ordered]@{ordinary_ancestors=$false;provider_file=$false;provider_directory=$null;provider_reparse=$null
    handle_directory=$null;handle_reparse=$null;link_count=$null;same_reopened_identity=$false;same_reopened_path=$false
    same_reopened_flags=$false;same_reopened_size=$false;guid_path_form=$false;expected_path_suffix=$false
    ordinary_hardlink_proven=$false;launch_attempted=$false;mount_attempted=$false}
$one=$null;$two=$null;$three=$null
try {
    $path=$root+'\target\x86_64-pc-windows-msvc\release\fadda.exe'
    $ancestor=Get-Item -LiteralPath (Split-Path -Parent $path) -Force
    while ($null -ne $ancestor) {
        $fresh=Get-Item -LiteralPath $ancestor.FullName -Force
        $container=$fresh.PSObject.Properties['PSIsContainer']
        if ($fresh.FullName -cne $ancestor.FullName -or $fresh -isnot [IO.DirectoryInfo] -or
            ($fresh.Attributes -band [IO.FileAttributes]::Directory) -eq 0 -or
            ($fresh.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0 -or
            $null -eq $container -or $container.Value -isnot [bool] -or -not $container.Value) {throw 'Unqualified parent'}
        $ancestor=$fresh.Parent
    }
    $receipt.ordinary_ancestors=$true
    $provider=Get-Item -LiteralPath $path -Force
    $receipt.provider_file=($provider -is [IO.FileInfo] -and $provider.FullName -ceq $path)
    $receipt.provider_directory=(($provider.Attributes -band [IO.FileAttributes]::Directory) -ne 0)
    $receipt.provider_reparse=(($provider.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0)
    if (-not $receipt.provider_file -or $receipt.provider_directory -or $receipt.provider_reparse) {throw 'Provider object not ordinary'}
    $one=[FaddaOwnedIdentity]::Open($path)
    $a=[FaddaOwnedIdentity]::Read($one)
    $receipt.handle_directory=$a.Directory;$receipt.handle_reparse=$a.Reparse;$receipt.link_count=$a.Links
    $receipt.guid_path_form=($a.FinalPath -cmatch '^\\\\\?\\Volume\{[0-9a-fA-F-]{36}\}\\')
    $receipt.expected_path_suffix=$a.FinalPath.EndsWith('\windows-fadda\target\x86_64-pc-windows-msvc\release\fadda.exe',[StringComparison]::OrdinalIgnoreCase)
    if ($a.Directory -or $a.Reparse -or -not $receipt.guid_path_form -or -not $receipt.expected_path_suffix) {throw 'Handle not ordinary expected file'}
    $two=[FaddaOwnedIdentity]::Open($path)
    $b=[FaddaOwnedIdentity]::Read($two)
    $three=[FaddaOwnedIdentity]::Open($a.FinalPath)
    $c=[FaddaOwnedIdentity]::Read($three)
    $receipt.same_reopened_identity=($a.Identity -ceq $b.Identity -and $a.Identity -ceq $c.Identity)
    $receipt.same_reopened_path=($a.FinalPath -ceq $b.FinalPath -and $a.FinalPath -ceq $c.FinalPath)
    $receipt.same_reopened_flags=($a.Directory -eq $b.Directory -and $a.Directory -eq $c.Directory -and
        $a.Reparse -eq $b.Reparse -and $a.Reparse -eq $c.Reparse -and $a.Links -eq $b.Links -and $a.Links -eq $c.Links)
    $receipt.same_reopened_size=($a.Size -eq $b.Size -and $a.Size -eq $c.Size)
    $receipt.ordinary_hardlink_proven=($a.Links -gt 1 -and $receipt.same_reopened_identity -and $receipt.same_reopened_path -and
        $receipt.same_reopened_flags -and $receipt.same_reopened_size)
} catch { $receipt.unqualified=$true }
finally {foreach ($h in @($one,$two,$three)) {if ($null -ne $h) {$h.Dispose()}}}
$receipt | ConvertTo-Json -Compress | Write-Output
if (-not $receipt.ordinary_hardlink_proven) {throw 'Ordinary multiply-linked exact build output not proven'}
Write-Output 'OWNED_BINARY_ORDINARY_HARDLINK_PROVEN'
