# Exact integrated no-G no-argument native information route, disposable hosted runner only.
# No G mount, no Engine/scan/capture startup, no user/device, installer, signing, publish, upload.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$candidate = '7f528b1f7a804b47fdabebfacb7e50d1cf7a4026'
$branch = 'refs/heads/dot/fadda-integrated-no-g-startup-20261225'
$target = 'x86_64-pc-windows-msvc'
$lockBlob = 'f3fb8c045820e8485ea12449016668944ee365ef'
if ($env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_OS -cne 'Windows' -or $env:RUNNER_ARCH -cne 'X64' -or
    $env:QA_RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:GITHUB_REF -cne $branch -or
    $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or $env:GITHUB_SHA -notmatch '\A[0-9a-f]{40}\z') { throw 'Invalid hosted QA identity.' }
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
    $rust -notmatch '(?m)^rustc 1\.101\.0 \(4fe83d837 2026-12-22\)\r?$') { throw 'Expected pinned Rust 1.101.0 x64 MSVC.' }
function Hash([string]$Path) { (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() }
$lockHash = Hash (Join-Path $PWD.Path 'Cargo.lock')
$runnerTemp = Get-Item -LiteralPath $env:RUNNER_TEMP
if (-not $runnerTemp.PSIsContainer -or $runnerTemp.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or
    $runnerTemp.FullName -notmatch '^[A-Za-z]:\\') { throw 'Expected ordinary owned runner temp folder.' }
$fixture = Join-Path $runnerTemp.FullName ('fadda-no-g-qa-' + [guid]::NewGuid().ToString('N'))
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
    [DllImport("user32.dll", EntryPoint="SendMessageTimeoutW", SetLastError=true)]
    static extern IntPtr SendClick(IntPtr hwnd, uint msg, IntPtr w, IntPtr l, uint flags, uint timeout, out UIntPtr result);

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
    static bool Owned(IntPtr window,int pid) {
        uint p; return window!=IntPtr.Zero && GetWindowThreadProcessId(window,out p)!=0 && p==(uint)pid;
    }
    static string Class(IntPtr hwnd) {
        StringBuilder s=new StringBuilder(128);
        return GetClassNameW(hwnd,s,s.Capacity)>0 ? s.ToString() : null;
    }
    static string Text(IntPtr hwnd) {
        StringBuilder s=new StringBuilder(4096); UIntPtr count;
        IntPtr ok=SendText(hwnd,0x000d,new IntPtr(s.Capacity),s,3,500,out count);
        if (ok==IntPtr.Zero || count.ToUInt64()>=(ulong)(s.Capacity-1)) return null;
        return s.ToString();
    }
    public sealed class WindowInfo {
        public long Handle; public string ClassName; public string Text; public int ControlId; public bool Enabled;
    }
    static WindowInfo ReadWindow(IntPtr hwnd) {
        return new WindowInfo{Handle=hwnd.ToInt64(),ClassName=Class(hwnd),Text=Text(hwnd),ControlId=GetDlgCtrlID(hwnd),Enabled=IsWindowEnabled(hwnd)};
    }
    // Enumerate only the exact owned child's threads. Never enumerate/interact with unrelated process windows.
    public static WindowInfo[] TopWindows(int pid, int[] threads) {
        List<WindowInfo> result=new List<WindowInfo>();
        HashSet<long> seen=new HashSet<long>();
        foreach (int thread in threads) {
            EnumProc proc=(hwnd,arg)=> {
                if (Owned(hwnd,pid) && IsWindowVisible(hwnd) && seen.Add(hwnd.ToInt64()))
                    result.Add(ReadWindow(hwnd));
                return true;
            };
            EnumThreadWindows((uint)thread,proc,IntPtr.Zero);
        }
        return result.ToArray();
    }
    public static WindowInfo[] Controls(int pid,long dialog) {
        IntPtr root=new IntPtr(dialog);
        if (!Owned(root,pid) || Class(root)!="#32770" || !IsWindowVisible(root)) return new WindowInfo[0];
        List<WindowInfo> result=new List<WindowInfo>();
        EnumProc proc=(hwnd,arg)=> {
            if (Owned(hwnd,pid) && IsWindowVisible(hwnd)) result.Add(ReadWindow(hwnd));
            return true;
        };
        EnumChildWindows(root,proc,IntPtr.Zero);
        return result.ToArray();
    }
    // Only the already observed exact owned dialog's single enabled IDOK button.
    public static bool CloseByOk(int pid,long dialog,long button,string expectedCaption) {
        IntPtr d=new IntPtr(dialog), b=new IntPtr(button);
        if (!Owned(d,pid) || !Owned(b,pid) || GetParent(b)!=d || Class(d)!="#32770" ||
            Class(b)!="Button" || GetDlgCtrlID(b)!=1 || !IsWindowVisible(d) ||
            !IsWindowVisible(b) || !IsWindowEnabled(b) || Text(d)!=expectedCaption) return false;
        UIntPtr result;
        return SendClick(b,0x00f5,IntPtr.Zero,IntPtr.Zero,3,1000,out result)!=IntPtr.Zero;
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
    only_enabled_ok=$false; exact_ok_close_sent=$false; child_exit_code=$null; exact_child_terminated_on_timeout=$false
    child_stdout_length=$null; child_stderr_length=$null; initial_drive=$initialDrive; final_drive=$finalDrive
    initial_overrides=$initialOverride; final_overrides=$finalOverride; initial_session=$initialSession; final_session=$finalSession
    dialog_caption=$null; close_route=$null; owned_scope_unchanged=$null; owned_scope_entry_count_before=$before.Count; owned_scope_entry_count_after=$null
    exact_caption_control_observations=@(); exact_caption_observation_attempts=0
}
if (-not $initialDrive.consistent -or -not $initialDrive.g_unassigned -or -not $finalDrive.consistent -or -not $finalDrive.g_unassigned) {
    $receipt.status='blocked_g_present_or_drive_mask_unknown_without_launch'
} elseif (-not $initialOverride.all_absent -or -not $finalOverride.all_absent) {
    $receipt.status='blocked_explicit_override_without_launch'
} elseif (-not $initialSession.Suitable -or -not $finalSession.Suitable) {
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
    $receipt['prelaunch_drive'] = $lastDrive
    if (-not $lastDrive.consistent -or -not $lastDrive.g_unassigned -or -not (Read-OverrideAdmission).all_absent -or
        -not ([FaddaOwnedNoGProbe]::Session()).Suitable) {
        $receipt.status='blocked_admission_changed_without_launch'
    } else {
        $p = [Diagnostics.Process]::Start($psi)
        if ($null -eq $p) { throw 'Exact owned child did not start.' }
        $receipt.app_launch_attempted=$true
        $stdout = $p.StandardOutput.ReadToEndAsync()
        $stderr = $p.StandardError.ReadToEndAsync()
        $receipt.status='live_dialog_not_observed'
        $watch = [Diagnostics.Stopwatch]::StartNew()
        try {
            while (-not $p.HasExited -and $watch.Elapsed.TotalSeconds -lt 15) {
                try {
                    $p.Refresh()
                    $threads = @($p.Threads | ForEach-Object {[int]$_.Id})
                } catch {
                    if ($p.HasExited) { break }
                    throw
                }
                $windows = @([FaddaOwnedNoGProbe]::TopWindows($p.Id,[int[]]$threads))
                if ($windows.Count -eq 0) { Start-Sleep -Milliseconds 150; continue }
                if ($windows.Count -ne 1 -or $windows[0].ClassName -cne '#32770' -or $windows[0].Text -cne $caption) {
                    $receipt.status='live_unexpected_owned_window'
                    break
                }
                $receipt.expected_dialog_observed=$true
                $receipt.dialog_caption=$windows[0].Text
                $controls = @([FaddaOwnedNoGProbe]::Controls($p.Id,$windows[0].Handle))
                $receipt.exact_caption_observation_attempts++
                # Diagnostic only: controls of the exact already observed owned static dialog, no other process content.
                # Record bounded raw text because normalization must not hide missing or changed Arabic copy.
                $receipt.exact_caption_control_observations=@($controls | ForEach-Object {
                    $raw=$_.Text
                    $normal = if ($null -ne $raw) { $raw.Replace([string][char]13 + [string][char]10,[string][char]10) } else { $null }
                    $prefix = if ($null -ne $raw) { @($raw.ToCharArray() | Select-Object -First 8 | ForEach-Object { 'U+{0:X4}' -f [int]$_ }) } else { @() }
                    [ordered]@{class=$_.ClassName; id=$_.ControlId; enabled=$_.Enabled; raw_text=$raw
                        length=if ($null -ne $raw) {$raw.Length} else {$null}; prefix_codepoints=$prefix; normalized_exact=($normal -ceq $expectedText)}
                })

                $static = @($controls | Where-Object {$_.ClassName -ceq 'Static' -and $null -ne $_.Text -and
                    $_.Text.Replace([string][char]13 + [string][char]10,[string][char]10) -ceq $expectedText})
                $buttons = @($controls | Where-Object {$_.ClassName -ceq 'Button'})
                if ($static.Count -ne 1 -or $buttons.Count -ne 1 -or $buttons[0].ControlId -ne 1 -or -not $buttons[0].Enabled -or
                    @($controls | Where-Object {$_.ClassName -cnotin @('Static','Button')}).Count) {
                    $receipt.status='live_dialog_content_or_ok_not_observed'
                    Start-Sleep -Milliseconds 150
                    continue
                }
                $receipt.exact_text_observed=$true
                $receipt.only_enabled_ok=$true
                $receipt.close_route='verified_owned_IDOK_button_BM_CLICK'
                $receipt.exact_ok_close_sent=[FaddaOwnedNoGProbe]::CloseByOk($p.Id,$windows[0].Handle,$buttons[0].Handle,$caption)
                if (-not $receipt.exact_ok_close_sent) { $receipt.status='live_exact_ok_click_not_confirmed'; break }
                if (-not $p.WaitForExit(5000)) { $receipt.status='live_ok_close_timeout'; break }
                $receipt.child_exit_code=$p.ExitCode
                if ($p.ExitCode -eq 0) { $receipt.status='live_exact_information_dialog_and_ok_exit_pass' }
                else { $receipt.status='live_child_nonzero_exit' }
                break
            }
            if ($p.HasExited -and $null -eq $receipt.child_exit_code) { $receipt.child_exit_code=$p.ExitCode }
        } finally {
            if (-not $p.HasExited) {
                # Kill only the exact Process instance started above, no process name/tree/system actions.
                $p.Kill()
                if (-not $p.WaitForExit(5000)) { throw 'Exact owned child timeout termination not confirmed.' }
                $receipt.exact_child_terminated_on_timeout=$true
            }
            if ($stdout.Wait(2000) -and $stderr.Wait(2000)) {
                $receipt.child_stdout_length=$stdout.GetAwaiter().GetResult().Length
                $receipt.child_stderr_length=$stderr.GetAwaiter().GetResult().Length
            } else {
                $receipt.status='owned_child_output_pipe_not_closed'
            }
            $p.Dispose()
        }
        if ($receipt.status -ceq 'live_exact_information_dialog_and_ok_exit_pass' -and
            ($receipt.child_stdout_length -ne 0 -or $receipt.child_stderr_length -ne 0)) {
            $receipt.status='live_unexpected_child_output'
        }
    }
}
$after = @(Snapshot-Owned)
$receipt.owned_scope_unchanged=(ConvertTo-Json -InputObject $before -Depth 4 -Compress) -ceq (ConvertTo-Json -InputObject $after -Depth 4 -Compress)
$receipt.owned_scope_entry_count_after=$after.Count
$receipt['postcheck_drive'] = Read-DriveAdmission
if (-not $receipt.owned_scope_unchanged) { $receipt.status='owned_scope_changed_unexpectedly' }
if ($receipt.app_launch_attempted -and (-not $receipt.postcheck_drive.consistent -or -not $receipt.postcheck_drive.g_unassigned)) { $receipt.status='drive_assignment_changed_during_launch' }
[ordered]@{
    schema_version=1; product_commit=$head; gate_commit=$gateHead; run_id=$env:GITHUB_RUN_ID; run_attempt=$env:GITHUB_RUN_ATTEMPT
    lock_blob=$lockBlob; lock_sha256=$lockHash; rustc_verbose=$rust; pure_tests=$names; pure_passed=$names.Count
    native_exe_sha256=$nativeHash; native_exe_bytes=$exe.Length; owned_copy_sha256=(Hash $ownedExe); build_ledger_sha256=(Hash $buildLog)
    live=$receipt; scope='exact child no args on disposable hosted Windows only; owned directory evidence, not global OS telemetry'
    exclusions=@('absolute zero OS writes or network','global worker/process telemetry','real client compatibility','actual Engine operations','owner device or data','publish or release')
} | ConvertTo-Json -Depth 10 -Compress | Write-Output
Write-Output ('NO_G_LIVE_STATUS=' + $receipt.status)
if ($receipt.status -notlike 'blocked_*' -and $receipt.status -cne 'live_exact_information_dialog_and_ok_exit_pass') {
    throw 'Live no-G acceptance not verified; see exact receipt.'
}
