# Stage2 no-G exact owned top-level information dialog graceful shutdown, a distinct QA gate.
# Prior IDOK-click result remains RED; no child button action, alternate close mechanism, or retry.
# No G mount, no Engine/scan/capture startup, no user/device, installer, signing, publish, upload.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$candidate = '4443411554e0c5ff28fd9e9597713753fcdc8829'
$branch = 'refs/heads/dot/fadda-stage2-no-g-graceful-dialog-close-20261225'
$target = 'x86_64-pc-windows-msvc'
$lockBlob = 'f3fb8c045820e8485ea12449016668944ee365ef'
if ($env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_OS -cne 'Windows' -or $env:RUNNER_ARCH -cne 'X64' -or
    $env:QA_RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:GITHUB_REF -cne $branch -or
    $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or $env:GITHUB_SHA -notmatch '\A[0-9a-f]{40}\z' -or
    $env:GITHUB_RUN_ID -notmatch '\A[1-9][0-9]*\z' -or $env:GITHUB_RUN_ATTEMPT -cne '1') { throw 'Invalid hosted QA identity.' }
$head = (& git rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $head -cne $candidate) { throw 'Wrong exact product checkout.' }
$gateHead = (& git -C $PSScriptRoot rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $gateHead -cne $env:GITHUB_SHA -or $gateHead -ceq $head) { throw 'Separate gate identity mismatch.' }
$actualLock = (& git rev-parse HEAD:windows-fadda/Cargo.lock | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $actualLock -cne $lockBlob) { throw 'Pinned lock changed.' }
if ((& git status --porcelain --untracked-files=all | Out-String).Trim()) { throw 'Expected clean candidate.' }
foreach ($source in @(
    [ordered]@{path='windows-fadda/crates/fadda-cli/src/main.rs';sha='cdd3a22ab1944c8db8efbe5e6eec4d414270fb4f'},
    [ordered]@{path='windows-fadda/crates/fadda-cli/src/no_g_home.rs';sha='134238574e47e3ef734192870eda4da50031fa87'}
)) {
    $actual = (& git rev-parse "HEAD:$($source.path)" | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $actual -cne $source.sha) { throw 'Pinned no-G startup source changed.' }
}
if (Test-Path -LiteralPath (Join-Path (Resolve-Path '..').Path 'artifacts\fadda\dist\public')) { throw 'Unexpected developer asset tree.' }

$rust = (& rustc -vV | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or ($rust -split '\r?\n') -cnotcontains 'host: x86_64-pc-windows-msvc' -or
    $rust -notmatch '(?m)^rustc 1\.100\.1 \(20ddd0171 2026-11-25\)\r?$') { throw 'Expected pinned Rust 1.100.1 x64 MSVC.' }
function Hash([string]$Path) { (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() }
$lockHash = Hash (Join-Path $PWD.Path 'Cargo.lock')
if ($lockHash -cne 'bfc0a214ce87156b8ed62822be1bb2c0140c389a9e68f39f3e4e1e083f9ca7e7') { throw 'Exact lock bytes differ.' }
$runnerTemp = Get-Item -LiteralPath $env:RUNNER_TEMP
if (-not $runnerTemp.PSIsContainer -or $runnerTemp.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or
    $runnerTemp.FullName -notmatch '^[A-Za-z]:\\') { throw 'Expected ordinary owned runner temp folder.' }
$fixture = Join-Path $runnerTemp.FullName ('fadda-stage2-no-g-graceful-qa-' + [guid]::NewGuid().ToString('N'))
if (Test-Path -LiteralPath $fixture) { throw 'Owned fixture path already exists.' }
[void](New-Item -ItemType Directory -Path $fixture)
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;

public static class FaddaOwnedNoGProbe
{
    [DllImport("kernel32.dll")] static extern uint GetLogicalDrives();
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, ExactSpelling=true, SetLastError=true)]
    static extern uint GetLogicalDriveStringsW(uint n, [Out] char[] buffer);
    [DllImport("kernel32.dll")] static extern uint WTSGetActiveConsoleSessionId();
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("kernel32.dll", SetLastError=true)] static extern uint GetProcessId(IntPtr process);
    [DllImport("kernel32.dll", SetLastError=true)] static extern uint WaitForSingleObject(IntPtr handle,uint milliseconds);
    [DllImport("kernel32.dll", SetLastError=true)] static extern bool TerminateProcess(IntPtr process,uint exitCode);
    [DllImport("kernel32.dll")] static extern void SetLastError(uint code);
    [DllImport("user32.dll")] static extern IntPtr GetProcessWindowStation();
    [DllImport("user32.dll")] static extern IntPtr GetThreadDesktop(uint thread);
    [DllImport("user32.dll", SetLastError=true)] static extern IntPtr OpenInputDesktop(uint flags, bool inherit, uint access);
    [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desktop);
    [DllImport("user32.dll", CharSet=CharSet.Unicode, ExactSpelling=true, SetLastError=true)]
    static extern bool GetUserObjectInformationW(IntPtr h, int index, StringBuilder info, uint bytes, out uint needed);
    delegate bool EnumProc(IntPtr hwnd, IntPtr arg);
    [DllImport("user32.dll")] static extern bool EnumThreadWindows(uint thread, EnumProc callback, IntPtr arg);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, EnumProc callback, IntPtr arg);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr hwnd);
    [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr hwnd);
    [DllImport("user32.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
    static extern int GetClassNameW(IntPtr hwnd, StringBuilder text, int cap);
    [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageTimeoutW", ExactSpelling=true, SetLastError=true)]
    static extern IntPtr SendText(IntPtr hwnd, uint msg, IntPtr w, StringBuilder text, uint flags, uint timeout, out UIntPtr result);
    [DllImport("user32.dll", EntryPoint="SendMessageTimeoutW", ExactSpelling=true, SetLastError=true)]
    static extern IntPtr SendCloseMessage(IntPtr hwnd, uint msg, IntPtr w, IntPtr l, uint flags, uint timeout, out UIntPtr result);

    public sealed class DriveAdmission {
        public uint Mask; public uint StringMask; public bool Consistent; public bool MissingG;
    }
    public static DriveAdmission Drives() {
        uint mask = GetLogicalDrives();
        char[] buffer = new char[512];
        uint length = GetLogicalDriveStringsW((uint)buffer.Length, buffer);
        uint strings = 0; bool sane = length > 0 && length < buffer.Length;
        if (sane) {
            foreach (string path in new string(buffer,0,(int)length).Split(new[]{'\0'}, StringSplitOptions.RemoveEmptyEntries)) {
                if (path.Length != 3 || path[1] != ':' || path[2] != '\\') { sane = false; break; }
                char letter = Char.ToUpperInvariant(path[0]);
                if (letter < 'A' || letter > 'Z') { sane = false; break; }
                uint bit = 1u << (letter-'A');
                if ((strings & bit) != 0) { sane = false; break; }
                strings |= bit;
            }
        }
        bool consistent = sane && mask != 0 && strings == mask;
        return new DriveAdmission{Mask=mask,StringMask=strings,Consistent=consistent,MissingG=consistent && (mask & (1u<<6))==0};
    }
    static string ObjectName(IntPtr h) {
        if (h == IntPtr.Zero) return null;
        StringBuilder s = new StringBuilder(256); uint needed;
        return GetUserObjectInformationW(h, 2, s, (uint)(s.Capacity*sizeof(char)), out needed) ? s.ToString() : null;
    }
    public sealed class SessionAdmission {
        public bool UserInteractive; public int SessionId; public uint ActiveConsole;
        public string Station; public string ThreadDesktop; public string InputDesktop; public bool Suitable;
    }
    public static SessionAdmission Session() {
        SessionAdmission r = new SessionAdmission{UserInteractive=Environment.UserInteractive,ActiveConsole=WTSGetActiveConsoleSessionId()};
        using(Process p=Process.GetCurrentProcess()) r.SessionId=p.SessionId;
        r.Station=ObjectName(GetProcessWindowStation());
        r.ThreadDesktop=ObjectName(GetThreadDesktop(GetCurrentThreadId()));
        IntPtr desktop=OpenInputDesktop(0,false,1);
        if(desktop!=IntPtr.Zero) { try { r.InputDesktop=ObjectName(desktop); } finally { CloseDesktop(desktop); } }
        r.Suitable=r.UserInteractive && r.SessionId>0 && (uint)r.SessionId==r.ActiveConsole &&
            r.Station=="WinSta0" && r.ThreadDesktop=="Default" && r.InputDesktop=="Default";
        return r;
    }
    public static bool IsLiveDirectHandle(IntPtr handle,int pid) {
        if(handle==IntPtr.Zero || pid<=0) return false;
        return GetProcessId(handle)==(uint)pid && WaitForSingleObject(handle,0)==258;
    }
    public static bool ExactOwnedCleanup(IntPtr handle,int pid) {
        // On failure only: retained direct creation handle, never a PID lookup or process-name/tree action.
        return IsLiveDirectHandle(handle,pid) && TerminateProcess(handle,0xE0000001u);
    }
    static bool Owner(IntPtr hwnd,int pid,out uint creator) {
        uint actual; creator=GetWindowThreadProcessId(hwnd,out actual);
        return hwnd!=IntPtr.Zero && creator!=0 && actual==(uint)pid;
    }
    static string Class(IntPtr hwnd) {
        StringBuilder s=new StringBuilder(128);
        return GetClassNameW(hwnd,s,s.Capacity)>0 ? s.ToString() : null;
    }
    static string Text(IntPtr hwnd) {
        StringBuilder s=new StringBuilder(4096); UIntPtr count;
        // Read-only, only verified owned window/control: existing bounded WM_GETTEXT observer.
        IntPtr ok=SendText(hwnd,0x000d,new IntPtr(s.Capacity),s,3,500,out count);
        if (ok==IntPtr.Zero || count.ToUInt64()>=(ulong)(s.Capacity-1)) return null;
        return s.ToString();
    }
    public sealed class WindowInfo {
        public long Handle; public string ClassName; public string Text; public int ControlId;
        public bool Enabled; public bool Visible; public uint CreatorThread; public int ProcessId; public long ParentHandle;
    }
    static WindowInfo ReadOwnedWindow(IntPtr hwnd,int pid,bool child) {
        uint creator;
        if(!Owner(hwnd,pid,out creator)) return null;
        IntPtr parent=GetParent(hwnd);
        string type=Class(hwnd), text=Text(hwnd);
        bool enabled=IsWindowEnabled(hwnd), visible=IsWindowVisible(hwnd);
        int id=child?GetDlgCtrlID(hwnd):0; // no meaningful control ID on a top-level window
        uint rechecked;
        if(type==null || text==null || !Owner(hwnd,pid,out rechecked) || rechecked!=creator || GetParent(hwnd)!=parent) return null;
        return new WindowInfo{Handle=hwnd.ToInt64(),ClassName=type,Text=text,ControlId=id,Enabled=enabled,Visible=visible,CreatorThread=creator,ProcessId=pid,ParentHandle=parent.ToInt64()};
    }
    // Only visible windows of the exact directly created process's actual threads.
    public static WindowInfo[] TopWindows(int pid, int[] threads) {
        List<WindowInfo> result=new List<WindowInfo>();
        HashSet<long> seen=new HashSet<long>();
        bool invalid=false;
        foreach(int thread in threads) {
            EnumProc proc=(hwnd,arg)=> {
                uint creator;
                if(!Owner(hwnd,pid,out creator) || creator!=(uint)thread) {invalid=true; return false;}
                if(!IsWindowVisible(hwnd)) return true;
                if(!seen.Add(hwnd.ToInt64())) {invalid=true; return false;}
                WindowInfo item=ReadOwnedWindow(hwnd,pid,false);
                if(item==null || !item.Visible) {invalid=true; return false;}
                result.Add(item);
                return true;
            };
            EnumThreadWindows((uint)thread,proc,IntPtr.Zero);
            if(invalid) break;
        }
        if(invalid) throw new InvalidOperationException("Exact owned thread window observation changed.");
        return result.ToArray();
    }
    public static WindowInfo[] Controls(int pid,long dialog,uint expectedThread) {
        IntPtr root=new IntPtr(dialog);
        uint owner;
        if(!Owner(root,pid,out owner) || owner!=expectedThread || Class(root)!="#32770" || !IsWindowVisible(root)) throw new InvalidOperationException("Exact owned dialog identity missing.");
        List<WindowInfo> result=new List<WindowInfo>();
        bool invalid=false;
        EnumProc proc=(hwnd,arg)=> {
            uint creator;
            // A foreign, hidden, nested, unreadable or changing child is not admitted.
            // Do not read any unrelated child text or send an action to any child.
            if(!Owner(hwnd,pid,out creator) || creator!=expectedThread || GetParent(hwnd)!=root || !IsWindowVisible(hwnd)) {invalid=true; return false;}
            WindowInfo item=ReadOwnedWindow(hwnd,pid,true);
            if(item==null || !item.Visible || item.ParentHandle!=dialog || item.CreatorThread!=expectedThread) {invalid=true; return false;}
            result.Add(item);
            return true;
        };
        EnumChildWindows(root,proc,IntPtr.Zero);
        if(invalid) throw new InvalidOperationException("Exact direct dialog control profile not proven.");
        return result.ToArray();
    }
    static bool Same(WindowInfo a,WindowInfo b) {
        return a!=null && b!=null && a.Handle==b.Handle && a.ClassName==b.ClassName &&
            a.Text==b.Text && a.ControlId==b.ControlId && a.Enabled==b.Enabled && a.Visible==b.Visible &&
            a.CreatorThread==b.CreatorThread && a.ProcessId==b.ProcessId && a.ParentHandle==b.ParentHandle;
    }
    static bool SameControls(WindowInfo[] a,WindowInfo[] b) {
        if(a==null || b==null || a.Length!=3 || b.Length!=3) return false;
        foreach(WindowInfo x in a) {
            int hits=0; foreach(WindowInfo y in b) if(Same(x,y)) hits++;
            if(hits!=1) return false;
        }
        return true;
    }
    public static bool ExactObservedProfile(WindowInfo d,WindowInfo[] cs,int pid,string caption,string expectedBody) {
        if(d==null || d.ProcessId!=pid || d.ParentHandle!=0 || !d.Visible || !d.Enabled || d.ClassName!="#32770" ||
            d.Text!=caption || d.CreatorThread==0 || cs==null || cs.Length!=3) return false;
        int ok=0,icon=0,body=0; HashSet<long> handles=new HashSet<long>();
        foreach(WindowInfo c in cs) {
            if(c==null || !c.Visible || !c.Enabled || c.ParentHandle!=d.Handle || c.CreatorThread!=d.CreatorThread ||
                c.ProcessId!=pid || c.Text==null || !handles.Add(c.Handle)) return false;
            // ID2 is strictly the prior observed profile, NOT an action/control ID contract.
            if(c.ClassName=="Button" && c.ControlId==2 && c.Text=="OK") ok++;
            else if(c.ClassName=="Static" && c.ControlId==20 && c.Text=="") icon++;
            else if(c.ClassName=="Static" && c.ControlId==65535 && c.Text.Replace("\r\n","\n")==expectedBody) body++;
            else return false;
        }
        return ok==1 && icon==1 && body==1;
    }
    static bool OverridesAbsent() {
        foreach(object key in Environment.GetEnvironmentVariables().Keys) {
            string name=key as string;
            if(String.Equals(name,"FADDA_DATA_DIR",StringComparison.OrdinalIgnoreCase) ||
               String.Equals(name,"FADDA_CAPTURE_DIR",StringComparison.OrdinalIgnoreCase) ||
               String.Equals(name,"FADDA_CAPTURE_DEMO",StringComparison.OrdinalIgnoreCase)) return false;
        }
        return true;
    }
    public sealed class CloseReceipt {
        public string Reason="not_admitted"; public bool Reobserved,Admission,Attempted,ApiNonzero;
        public long MessageResult; public int LastError; public long ElapsedMs;
        public long DialogHandle; public uint CreatorThread; public int OwningPid;
        public uint PreCloseDriveMask,PreCloseStringMask; public bool PreCloseOverridesAbsent,PreCloseSessionSuitable;
    }
    public static CloseReceipt RequestOneGracefulClose(Process p,IntPtr retained,int pid,WindowInfo observed,WindowInfo[] observedControls,
        string caption,string expectedBody,uint expectedMask,int sessionId,int remainingMs) {
        CloseReceipt r=new CloseReceipt();
        Stopwatch clock=Stopwatch.StartNew();
        if(remainingMs<1001 || !IsLiveDirectHandle(retained,pid) || p.Id!=pid || p.Handle!=retained ||
            pid==Process.GetCurrentProcess().Id || p.SessionId!=sessionId || !ExactObservedProfile(observed,observedControls,pid,caption,expectedBody)) {
            r.Reason="precheck_direct_handle_or_profile"; return r;
        }
        p.Refresh();
        List<int> threads=new List<int>();
        foreach(ProcessThread thread in p.Threads) threads.Add(thread.Id);
        WindowInfo[] tops=TopWindows(pid,threads.ToArray());
        if(tops.Length!=1 || !Same(observed,tops[0])) {r.Reason="reobserved_top_identity_changed";return r;}
        WindowInfo current=tops[0];
        WindowInfo[] controls=Controls(pid,current.Handle,current.CreatorThread);
        if(!ExactObservedProfile(current,controls,pid,caption,expectedBody) || !SameControls(observedControls,controls)) {
            r.Reason="reobserved_control_profile_changed";return r;
        }
        r.Reobserved=true;
        DriveAdmission drive=Drives(); SessionAdmission session=Session();
        r.PreCloseDriveMask=drive.Mask; r.PreCloseStringMask=drive.StringMask;
        r.PreCloseOverridesAbsent=OverridesAbsent(); r.PreCloseSessionSuitable=session.Suitable && session.SessionId==sessionId;
        // Re-read the full exact top/root and children again, immediately before the only action.
        // All reads are the same scoped, owned-process/window/control observation; no other desktop enumeration.
        if(!drive.Consistent || !drive.MissingG || drive.Mask!=expectedMask || !r.PreCloseOverridesAbsent || !r.PreCloseSessionSuitable ||
            !IsLiveDirectHandle(retained,pid) || current.CreatorThread==GetCurrentThreadId()) {
            r.Reason="preclose_drive_session_or_process_changed";return r;
        }
        WindowInfo finalTop=ReadOwnedWindow(new IntPtr(current.Handle),pid,false);
        WindowInfo[] finalControls=Controls(pid,current.Handle,current.CreatorThread);
        if(!Same(current,finalTop) || !SameControls(controls,finalControls) || !ExactObservedProfile(finalTop,finalControls,pid,caption,expectedBody)) {
            r.Reason="immediate_final_profile_changed";return r;
        }
        uint actualThread;
        IntPtr dialog=new IntPtr(current.Handle);
        if(dialog==IntPtr.Zero || dialog==new IntPtr(0xffff) || !Owner(dialog,pid,out actualThread) || actualThread!=current.CreatorThread ||
            !IsLiveDirectHandle(retained,pid) || clock.ElapsedMilliseconds+1000>remainingMs) {
            r.Reason="immediate_owner_or_deadline_failed";return r;
        }
        r.DialogHandle=current.Handle; r.CreatorThread=actualThread; r.OwningPid=pid; r.Admission=true;
        // The sole action message: documented WM_CLOSE to the exact owned top-level dialog,
        // no button ID, no child click, no keyboard, no broadcast, no attachment, no fallback.
        // BLOCK | ABORTIFHUNG; no NOTIMEOUTIFNOTHUNG or ERRORONEXIT; distinct direct child process/thread.
        UIntPtr messageResult;
        SetLastError(0);
        r.Attempted=true;
        IntPtr api=SendCloseMessage(dialog,0x0010,IntPtr.Zero,IntPtr.Zero,3,1000,out messageResult);
        int error=Marshal.GetLastWin32Error();
        r.ApiNonzero=api!=IntPtr.Zero; r.MessageResult=unchecked((long)messageResult.ToUInt64());
        r.LastError=r.ApiNonzero?0:error; r.ElapsedMs=clock.ElapsedMilliseconds;
        r.Reason=r.ApiNonzero && r.MessageResult==0 && r.ElapsedMs<=remainingMs ? "bounded_documented_signal_processed" : "signal_result_unconfirmed";
        return r;
    }
}
'@
function Read-DriveAdmission {
    $p = [FaddaOwnedNoGProbe]::Drives()
    [ordered]@{mask=('0x{0:X8}' -f $p.Mask); strings_mask=('0x{0:X8}' -f $p.StringMask); consistent=$p.Consistent; g_unassigned=$p.MissingG}
}
function Read-OverrideAdmission {
    $names = @('FADDA_DATA_DIR','FADDA_CAPTURE_DIR','FADDA_CAPTURE_DEMO')
    $environmentKeys = @([Environment]::GetEnvironmentVariables().Keys)
    $present = @($names | Where-Object { $environmentKeys -icontains $_ })
    [ordered]@{all_absent=($present.Count -eq 0); present_names=$present}
}
$initialDrive = Read-DriveAdmission
$initialOverride = Read-OverrideAdmission
$initialSession = [FaddaOwnedNoGProbe]::Session()
Write-Output ('NO_G_INITIAL_ADMISSION=' + (ConvertTo-Json -InputObject ([ordered]@{drive=$initialDrive; overrides=$initialOverride; session=$initialSession}) -Compress -Depth 5))
# Frozen build and pure no-G route tests remain safe even when live admission fails.
$cargoHome = Join-Path $fixture 'cargo-home'
$targetDir = Join-Path $fixture 'target'
[void](New-Item -ItemType Directory -Path $cargoHome,$targetDir)
$env:CARGO_HOME = $cargoHome
$env:CARGO_TARGET_DIR = $targetDir
& cargo fetch --locked --target $target
if ($LASTEXITCODE -ne 0) { throw 'Locked hosted dependency hydration failed.' }
$env:CARGO_NET_OFFLINE = 'true'
$names = @('no_g_home::tests::ordinary_missing_g_is_only_information_route',
    'no_g_home::tests::info_route_never_falls_through_or_rechecks',
    'no_g_home::tests::information_only_copy_discloses_disabled_tasks')
foreach ($name in $names) {
    $lines = @(& cargo test --frozen -p fadda --bin fadda --target $target $name -- --exact 2>&1 | ForEach-Object {[string]$_})
    $exit = $LASTEXITCODE
    $lines | Write-Output
    $txt = $lines -join [Environment]::NewLine
    if ($exit -ne 0 -or $txt -notmatch 'running 1 test' -or $txt -notmatch 'test result: ok\. 1 passed; 0 failed; 0 ignored') {
        throw "Exact pure selector failed: $name"
    }
    Write-Output "PURE_NO_G_TEST_PASS $name"
}
$buildLog = Join-Path $fixture 'native-build.jsonl'
& cargo build --frozen -p fadda --bin fadda --release --target $target --message-format=json |
    Set-Content -LiteralPath $buildLog -Encoding utf8NoBOM
if ($LASTEXITCODE -ne 0 -or (Hash (Join-Path $PWD.Path 'Cargo.lock')) -cne $lockHash) { throw 'Exact frozen release build failed or lock changed.' }
$messages = @(Get-Content -LiteralPath $buildLog | Where-Object {$_.StartsWith('{')} | ForEach-Object {$_ | ConvertFrom-Json})
$finish = @($messages | Where-Object {$_.reason -ceq 'build-finished'})
$native = @($messages | Where-Object {$_.reason -ceq 'compiler-artifact' -and $_.target.name -ceq 'fadda' -and $_.target.kind -contains 'bin' -and $null -ne $_.executable})
$expectedExe = Join-Path $targetDir "$target\release\fadda.exe"
if ($finish.Count -ne 1 -or -not $finish[0].success -or $native.Count -ne 1 -or $native[0].executable -ine $expectedExe) { throw 'Exact native build artifact receipt mismatch.' }
$exe = Get-Item -LiteralPath $expectedExe -Force
if ($exe.PSIsContainer -or $exe.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or $exe.Length -le 0) { throw 'Expected ordinary release executable.' }
$nativeHash = Hash $exe.FullName
if ((& git status --porcelain --untracked-files=all | Out-String).Trim()) { throw 'Frozen build changed product checkout.' }
$owned = Join-Path $fixture 'owned-app-roots'
[void](New-Item -ItemType Directory -Path $owned)
$rootPaths = [ordered]@{}
foreach ($name in @('bin','cwd','home','appdata','localappdata','temp')) {
    $p = Join-Path $owned $name
    [void](New-Item -ItemType Directory -Path $p)
    $rootPaths[$name] = $p
}
$ownedExe = Join-Path $rootPaths.bin 'fadda.exe'
Copy-Item -LiteralPath $exe.FullName -Destination $ownedExe
if ((Hash $ownedExe) -cne $nativeHash -or (Get-Item -LiteralPath $ownedExe -Force).Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { throw 'Owned exact copy mismatch.' }
function Snapshot-Owned {
    $rows = [Collections.Generic.List[object]]::new()
    foreach ($entry in @(Get-ChildItem -LiteralPath $owned -Recurse -Force | Sort-Object FullName)) {
        if ($entry.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { throw 'Unexpected owned-root reparse point.' }
        $relative = $entry.FullName.Substring($owned.Length+1)
        if ($entry.PSIsContainer) { $rows.Add([ordered]@{path=$relative; dir=$true; bytes=$null;sha256=$null}) }
        else { $rows.Add([ordered]@{path=$relative;dir=$false;bytes=$entry.Length;sha256=(Hash $entry.FullName)}) }
    }
    $rows.ToArray()
}
$before = @(Snapshot-Owned)
if ($before.Count -ne 7 -or @($before | Where-Object {-not $_.dir}).Count -ne 1) { throw 'Owned launch scope not empty apart from exact executable.' }
$caption = 'فضّي — الصفحة الرئيسية (عرض فقط)'
$expectedText = @'
قرص G: مش ظاهر حاليًا.
فضّي محتاج مساحة العمل المسموح بها على القرص ده عشان يشغّل المهام.

المهام غير متاحة في وضع العرض فقط:
• فضّي مساحة: ترشيحات للتنظيف.
• استعرض الأقراص: حصر الملفات.
• دوّر على ملفات اتحذفت.
• اعمل نسخة أو استعد منها.
• انقل برنامج لقرص تاني.

الفحص والحذف والاستعادة والنقل وتغيير الإعدادات مش متاحين هنا.
اقفل وافتح فضّي بعد توفر مساحة العمل الصحيحة.
'@
$expectedText = $expectedText.Replace([string][char]13 + [string][char]10,[string][char]10)
$finalDrive = Read-DriveAdmission
$finalOverride = Read-OverrideAdmission
$finalSession = [FaddaOwnedNoGProbe]::Session()
$receipt = [ordered]@{
    status='not_attempted'; app_launch_attempted=$false; expected_dialog_observed=$false; exact_text_observed=$false
    exact_three_control_profile=$false; sole_enabled_ok_label_id2=$false; graceful_close_gate_invocation_count=0; graceful_close_attempt_count=0; graceful_close_receipt=$null
    original_idok_click_gate_remains_red=$true; child_exit_code=$null; natural_exit_confirmed=$false; exact_owned_child_cleanup_attempted=$false; exact_owned_child_forced_cleanup=$false
    direct_process_handle_proven=$false; direct_process_id=$null; child_session_id=$null
    child_stdout_length=$null; child_stderr_length=$null; child_pipes_closed=$false; initial_drive=$initialDrive; final_drive=$finalDrive
    initial_overrides=$initialOverride; final_overrides=$finalOverride; initial_session=$initialSession; final_session=$finalSession
    dialog_caption=$null; close_route=$null; owned_scope_unchanged=$null; owned_scope_entry_count_before=$before.Count; owned_scope_entry_count_after=$null
    exact_caption_control_observations=@(); exact_top_observation=$null; exact_caption_observation_attempts=0
    prelaunch_drive=$null; postcheck_drive=$null; postcheck_session=$null; postcheck_overrides=$null; exception_kind=$null
}
if (-not $initialDrive.consistent -or -not $initialDrive.g_unassigned -or -not $finalDrive.consistent -or -not $finalDrive.g_unassigned -or $initialDrive.mask -cne $finalDrive.mask -or $initialDrive.strings_mask -cne $finalDrive.strings_mask) {
    $receipt.status='blocked_g_present_or_drive_mask_unknown_without_launch'
} elseif (-not $initialOverride.all_absent -or -not $finalOverride.all_absent) {
    $receipt.status='blocked_explicit_override_without_launch'
} elseif (-not $initialSession.Suitable -or -not $finalSession.Suitable -or $initialSession.SessionId -ne $finalSession.SessionId -or $initialSession.ActiveConsole -ne $finalSession.ActiveConsole) {
    $receipt.status='blocked_no_suitable_interactive_desktop_without_launch'
} else {
    $psi = [Diagnostics.ProcessStartInfo]::new($ownedExe)
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $false
    $psi.WorkingDirectory = $rootPaths.cwd
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.Environment.Clear()
    foreach ($key in @('SystemRoot','WINDIR','SystemDrive','ComSpec')) {
        $value = [Environment]::GetEnvironmentVariable($key)
        if (-not [string]::IsNullOrEmpty($value)) { $psi.Environment[$key] = $value }
    }
    if (-not $psi.Environment.ContainsKey('SystemRoot')) { throw 'Controlled environment lacks SystemRoot.' }
    $psi.Environment['PATH'] = (Join-Path $psi.Environment['SystemRoot'] 'System32') + ';' + $psi.Environment['SystemRoot']
    $psi.Environment['USERPROFILE'] = $rootPaths.home
    $psi.Environment['HOME'] = $rootPaths.home
    $psi.Environment['APPDATA'] = $rootPaths.appdata
    $psi.Environment['LOCALAPPDATA'] = $rootPaths.localappdata
    $psi.Environment['TEMP'] = $rootPaths.temp
    $psi.Environment['TMP'] = $rootPaths.temp
    if ($psi.ArgumentList.Count -ne 0 -or $psi.Arguments.Length -ne 0 -or
        @($psi.Environment.Keys | Where-Object {$_ -like 'FADDA_*'}).Count -or (Hash $ownedExe) -cne $nativeHash) {
        throw 'Controlled exact no-argument child admission mismatch.'
    }
    # Independently sample assigned letters immediately before the only process launch.
    $lastDrive = Read-DriveAdmission
    $receipt.prelaunch_drive = $lastDrive
    $lastSession=[FaddaOwnedNoGProbe]::Session()
    if (-not $lastDrive.consistent -or -not $lastDrive.g_unassigned -or $lastDrive.mask -cne $initialDrive.mask -or $lastDrive.strings_mask -cne $initialDrive.strings_mask -or
        -not (Read-OverrideAdmission).all_absent -or -not $lastSession.Suitable -or $lastSession.SessionId -ne $initialSession.SessionId -or $lastSession.ActiveConsole -ne $initialSession.ActiveConsole) {
        $receipt.status='blocked_admission_changed_without_launch'
    } else {
        $p = [Diagnostics.Process]::Start($psi)
        if ($null -eq $p) { throw 'Exact owned child did not start.' }
        $receipt.app_launch_attempted=$true
        $retained=[IntPtr]::Zero
        $stdout=$null; $stderr=$null
        $receipt.status='live_dialog_not_observed'
        $watch=[Diagnostics.Stopwatch]::StartNew()
        try {
            $pidOwned=$p.Id
            $retained=$p.Handle
            $receipt.direct_process_id=$pidOwned
            $receipt.child_session_id=$p.SessionId
            $receipt.direct_process_handle_proven=[FaddaOwnedNoGProbe]::IsLiveDirectHandle($retained,$pidOwned)
            if(-not $receipt.direct_process_handle_proven -or $p.SessionId -ne $initialSession.SessionId) {
                throw 'Exact direct process handle/session not proven.'
            }
            $stdout=$p.StandardOutput.ReadToEndAsync()
            $stderr=$p.StandardError.ReadToEndAsync()
            # Wait only for appearance of the exact directly created child window.
            # Once visible, any identity/profile failure stops immediately; no action retry.
            while(-not $p.HasExited -and $watch.ElapsedMilliseconds -lt 15000) {
                if(-not [FaddaOwnedNoGProbe]::IsLiveDirectHandle($retained,$pidOwned)) { $receipt.status='live_direct_handle_changed'; break }
                $p.Refresh()
                $threads=@($p.Threads | ForEach-Object {[int]$_.Id})
                $windows=@([FaddaOwnedNoGProbe]::TopWindows($pidOwned,[int[]]$threads))
                if($windows.Count -eq 0) { Start-Sleep -Milliseconds 150; continue }
                if($windows.Count -ne 1 -or $windows[0].ClassName -cne '#32770' -or $windows[0].Text -cne $caption) {
                    $receipt.status='live_unexpected_owned_window'; break
                }
                $d=$windows[0]
                $receipt.expected_dialog_observed=$true
                $receipt.dialog_caption=$d.Text
                $receipt.exact_top_observation=[ordered]@{handle=$d.Handle;class=$d.ClassName;creator_thread=$d.CreatorThread;owner_pid=$d.ProcessId;parent=$d.ParentHandle;enabled=$d.Enabled;visible=$d.Visible}
                $controls=@([FaddaOwnedNoGProbe]::Controls($pidOwned,$d.Handle,$d.CreatorThread))
                $receipt.exact_caption_observation_attempts++
                $receipt.exact_caption_control_observations=@($controls | ForEach-Object {
                    $normal=if($null -ne $_.Text) {$_.Text.Replace([string][char]13+[string][char]10,[string][char]10)}else{$null}
                    [ordered]@{class=$_.ClassName;id=$_.ControlId;enabled=$_.Enabled;visible=$_.Visible;raw_text=$_.Text;normalized_exact=($normal -ceq $expectedText);
                        parent=$_.ParentHandle;creator_thread=$_.CreatorThread;owner_pid=$_.ProcessId}
                })
                $bodies=@($controls | Where-Object {$_.ClassName -ceq 'Static' -and $null -ne $_.Text -and $_.Text.Replace([string][char]13+[string][char]10,[string][char]10) -ceq $expectedText})
                $receipt.exact_text_observed=($bodies.Count -eq 1)
                $buttons=@($controls | Where-Object {$_.ClassName -ceq 'Button'})
                $receipt.sole_enabled_ok_label_id2=($buttons.Count -eq 1 -and $buttons[0].ControlId -eq 2 -and $buttons[0].Text -ceq 'OK' -and $buttons[0].Enabled -and $buttons[0].Visible)
                $receipt.exact_three_control_profile=[FaddaOwnedNoGProbe]::ExactObservedProfile($d,$controls,$pidOwned,$caption,$expectedText)
                if(-not $receipt.exact_text_observed -or -not $receipt.sole_enabled_ok_label_id2 -or -not $receipt.exact_three_control_profile) {
                    $receipt.status='live_exact_prior_control_profile_not_observed'; break
                }
                # Parent only authorized this distinct graceful shutdown route, never original IDOK click.
                $remaining=[int](15000-$watch.ElapsedMilliseconds)
                if($remaining -le 1000 -or $receipt.graceful_close_attempt_count -ne 0 -or $receipt.graceful_close_gate_invocation_count -ne 0) {
                    $receipt.status='live_single_signal_deadline_or_count_not_admitted';break
                }
                $mask=[Convert]::ToUInt32($lastDrive.mask.Substring(2),16)
                $receipt.graceful_close_gate_invocation_count=1
                $receipt.graceful_close_attempt_count=$null # unknown until actual method receipt returns
                $r=[FaddaOwnedNoGProbe]::RequestOneGracefulClose($p,$retained,$pidOwned,$d,$controls,$caption,$expectedText,$mask,$initialSession.SessionId,$remaining)
                $receipt.graceful_close_receipt=$r
                $receipt.graceful_close_attempt_count=[int]$r.Attempted
                if(-not $r.Admission -or -not $r.Reobserved -or -not $r.Attempted -or -not $r.ApiNonzero -or $r.MessageResult -ne 0 -or
                    $receipt.graceful_close_attempt_count -ne 1 -or $r.Reason -cne 'bounded_documented_signal_processed') {
                    $receipt.status='live_graceful_close_not_confirmed';break
                }
                $receipt.close_route='verified_owned_top_level_WM_CLOSE_no_button_action'
                if(-not $p.WaitForExit(5000)) { $receipt.status='live_graceful_close_natural_exit_timeout';break }
                $receipt.child_exit_code=$p.ExitCode
                $receipt.natural_exit_confirmed=($p.HasExited -and $p.ExitCode -eq 0)
                if($receipt.natural_exit_confirmed) { $receipt.status='live_exact_information_dialog_graceful_shutdown_pass' }
                else { $receipt.status='live_child_nonzero_exit' }
                break
            }
            if($p.HasExited -and $null -eq $receipt.child_exit_code) {$receipt.child_exit_code=$p.ExitCode}
        } catch {
            $receipt.status='live_owned_observation_or_identity_failure'
            $receipt.exception_kind=$_.Exception.GetType().FullName
            Write-Output ('OWNED_NO_G_OBSERVATION_REJECTED='+$receipt.exception_kind)
        } finally {
            if(-not $p.HasExited) {
                # Only independently verified retained direct creation handle, never name/PID reacquisition.
                if($retained -eq [IntPtr]::Zero -or -not [FaddaOwnedNoGProbe]::IsLiveDirectHandle($retained,$p.Id)) {
                    $receipt.status='live_direct_child_cleanup_identity_unproven'
                } else {
                    $receipt.exact_owned_child_cleanup_attempted=$true
                    if([FaddaOwnedNoGProbe]::ExactOwnedCleanup($retained,$p.Id) -and $p.WaitForExit(5000)) {
                        $receipt.exact_owned_child_forced_cleanup=$true
                    } else { $receipt.status='live_exact_owned_child_cleanup_unconfirmed' }
                }
            }
            if($null -ne $stdout -and $null -ne $stderr -and $stdout.Wait(2000) -and $stderr.Wait(2000)) {
                $receipt.child_stdout_length=$stdout.GetAwaiter().GetResult().Length
                $receipt.child_stderr_length=$stderr.GetAwaiter().GetResult().Length
                $receipt.child_pipes_closed=$true
            } else { $receipt.status='owned_child_output_pipe_not_closed' }
            $p.Dispose()
        }
        if($receipt.status -ceq 'live_exact_information_dialog_graceful_shutdown_pass' -and
            ($receipt.exact_owned_child_cleanup_attempted -or $receipt.exact_owned_child_forced_cleanup -or -not $receipt.child_pipes_closed -or $receipt.child_stdout_length -ne 0 -or $receipt.child_stderr_length -ne 0)) {
            $receipt.status='live_unexpected_child_cleanup_or_output'
        }
    }
}
$after = @(Snapshot-Owned)
$receipt.owned_scope_unchanged=(ConvertTo-Json -InputObject $before -Depth 4 -Compress) -ceq (ConvertTo-Json -InputObject $after -Depth 4 -Compress)
$receipt.owned_scope_entry_count_after=$after.Count
$receipt.postcheck_drive = Read-DriveAdmission
$receipt.postcheck_session = [FaddaOwnedNoGProbe]::Session()
$receipt.postcheck_overrides = Read-OverrideAdmission
if (-not $receipt.owned_scope_unchanged) { $receipt.status='owned_scope_changed_unexpectedly' }
if ($receipt.app_launch_attempted -and (-not $receipt.postcheck_drive.consistent -or -not $receipt.postcheck_drive.g_unassigned -or
     $receipt.postcheck_drive.mask -cne $initialDrive.mask -or $receipt.postcheck_drive.strings_mask -cne $initialDrive.strings_mask)) { $receipt.status='drive_assignment_changed_during_launch' }
if ($receipt.app_launch_attempted -and (-not $receipt.postcheck_session.Suitable -or $receipt.postcheck_session.SessionId -ne $initialSession.SessionId -or
     $receipt.postcheck_session.ActiveConsole -ne $initialSession.ActiveConsole -or -not $receipt.postcheck_overrides.all_absent)) { $receipt.status='session_or_override_changed_during_launch' }
if ($receipt.status -ceq 'live_exact_information_dialog_graceful_shutdown_pass' -and
    ($receipt.graceful_close_gate_invocation_count -ne 1 -or $receipt.graceful_close_attempt_count -ne 1 -or -not $receipt.natural_exit_confirmed -or $receipt.child_exit_code -ne 0 -or -not $receipt.direct_process_handle_proven -or
      -not $receipt.exact_three_control_profile -or -not $receipt.graceful_close_receipt.ApiNonzero -or $receipt.graceful_close_receipt.MessageResult -ne 0 -or
      $receipt.exact_owned_child_cleanup_attempted -or $receipt.exact_owned_child_forced_cleanup -or -not $receipt.owned_scope_unchanged)) { $receipt.status='live_final_graceful_gate_rejected' }
[ordered]@{
    schema_version=2; prior_idok_gate='d7d9aef1e1b29c7c347844e2658f46ad8237df51'; prior_idok_run='51832458372'; prior_idok_status='red_control_id_mismatch_no_idok_action'; product_commit=$head; gate_commit=$gateHead; run_id=$env:GITHUB_RUN_ID; run_attempt=$env:GITHUB_RUN_ATTEMPT
    lock_blob=$lockBlob; lock_sha256=$lockHash; rustc_verbose=$rust; pure_tests=$names; pure_passed=$names.Count
    native_exe_sha256=$nativeHash; native_exe_bytes=$exe.Length; owned_copy_sha256=(Hash $ownedExe); build_ledger_sha256=(Hash $buildLog)
    live=$receipt; scope='exact directly owned no-G top-level dialog graceful shutdown via one documented WM_CLOSE only; not OK click or actual MessageBox return value; no worker, real client or global OS telemetry'
    exclusions=@('absolute zero OS writes or network','global worker/process telemetry','real client compatibility','actual Engine operations','owner device or data','publish or release','actual MessageBox return value, native OK activation or visual RTL')
} | ConvertTo-Json -Depth 10 -Compress | Write-Output
Write-Output ('STAGE2_NO_G_GRACEFUL_CLOSE_STATUS=' + $receipt.status)
if ($receipt.status -cne 'live_exact_information_dialog_graceful_shutdown_pass') {
    throw 'Distinct live no-G graceful closure gate not verified; no retry.'
}
