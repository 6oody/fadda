param([Parameter(Mandatory)][string]$RunnerEnvironment)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$fixtureStartShortcut = 'فضّي — نضّف جهازك بأمان.lnk'

if ($RunnerEnvironment -ne 'github-hosted' -or $env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_OS -ne 'Windows') {
    throw 'Installer smoke test is restricted to a disposable GitHub-hosted Windows runner'
}
$drive = [IO.DriveInfo]::new('G:\')
if (-not $drive.IsReady -or $drive.DriveFormat -ne 'NTFS' -or $drive.VolumeLabel -ne 'FaddaG') {
    throw 'Expected the provisioned FaddaG NTFS fixture volume'
}

function Invoke-Bounded([string]$Exe, [string[]]$Arguments, [int]$Seconds) {
    $start = [Diagnostics.ProcessStartInfo]::new($Exe)
    $start.UseShellExecute = $false
    $start.WorkingDirectory = $env:RUNNER_TEMP
    foreach ($argument in $Arguments) { $start.ArgumentList.Add($argument) }
    $p = [Diagnostics.Process]::Start($start)
    try {
        if (-not $p.WaitForExit($Seconds * 1000)) {
            try { $p.Kill($true) } catch { Write-Warning "Could not stop timed-out process: $_" }
            throw "Timed out after $Seconds seconds: $Exe"
        }
        return $p.ExitCode
    } finally { $p.Dispose() }
}

function Get-StartShortcutMismatch([string]$ExpectedTarget, [string]$ActualTarget, [string]$ActualArguments) {
    $issues = @(
        if ($ActualTarget -ine $ExpectedTarget) {
            $expected = ConvertTo-Json -InputObject $ExpectedTarget -Compress
            $actual = ConvertTo-Json -InputObject $ActualTarget -Compress
            "target mismatch: expected $expected; COM returned $actual"
        }
        if ($ActualArguments.Length -ne 0) {
            "arguments mismatch: expected empty; COM returned $($ActualArguments.Length) characters"
        }
    )
    return ($issues -join '; ')
}

function Read-FixtureStartShortcutMismatch([string]$Group, [string]$Installed) {
    $groupInfo = Get-Item -LiteralPath $Group -Force
    if (-not $groupInfo.PSIsContainer -or ($groupInfo.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Installer did not create a plain fixture Start menu group'
    }
    $linkInfo = Get-Item -LiteralPath (Join-Path $Group $fixtureStartShortcut) -Force
    if ($linkInfo.PSIsContainer -or ($linkInfo.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Expected one plain fixture Start menu shortcut'
    }
    if (-not ('FaddaCiNativeShortcut' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;
using System.Threading;

public static class FaddaCiNativeShortcut
{
    private const uint SlgpRawPath = 4;
    private const int StgmRead = 0;

    [DllImport("ole32.dll")]
    private static extern int CoInitializeEx(IntPtr reserved, uint apartment);

    [DllImport("ole32.dll")]
    private static extern void CoUninitialize();

    [ComImport, Guid("000214F9-0000-0000-C000-000000000046"),
     InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IShellLinkW
    {
        [PreserveSig] int GetPath(IntPtr path, int chars, IntPtr findData, uint flags);
        [PreserveSig] int GetIDList(out IntPtr idList);
        [PreserveSig] int SetIDList(IntPtr idList);
        [PreserveSig] int GetDescription(IntPtr description, int chars);
        [PreserveSig] int SetDescription([MarshalAs(UnmanagedType.LPWStr)] string description);
        [PreserveSig] int GetWorkingDirectory(IntPtr directory, int chars);
        [PreserveSig] int SetWorkingDirectory([MarshalAs(UnmanagedType.LPWStr)] string directory);
        [PreserveSig] int GetArguments(IntPtr arguments, int chars);
    }

    private static string ReadText(Func<IntPtr, int, int> read, int capacity, string field)
    {
        IntPtr buffer = Marshal.AllocHGlobal(checked(capacity * sizeof(char)));
        try
        {
            for (int i = 0; i < capacity; ++i)
                Marshal.WriteInt16(buffer, i * sizeof(char), -1);
            int hr = read(buffer, capacity);
            // S_FALSE from GetPath is not success: no valid path was retrieved.
            if (hr != 0)
                throw new COMException(field + " failed (HRESULT 0x" + hr.ToString("X8") + ")", hr);
            for (int i = 0; i < capacity - 1; ++i)
                if (Marshal.ReadInt16(buffer, i * sizeof(char)) == 0)
                    return Marshal.PtrToStringUni(buffer, i);
            throw new InvalidOperationException(field + " was not terminated within the bounded buffer");
        }
        finally
        {
            Marshal.FreeHGlobal(buffer);
        }
    }

    private static string[] ReadOnSta(string path)
    {
        int hr = CoInitializeEx(IntPtr.Zero, 2); // COINIT_APARTMENTTHREADED
        if (hr < 0) Marshal.ThrowExceptionForHR(hr);
        object instance = null;
        try
        {
            var clsid = new Guid("00021401-0000-0000-C000-000000000046");
            instance = Activator.CreateInstance(Type.GetTypeFromCLSID(clsid, true));
            ((IPersistFile)instance).Load(path, StgmRead);
            var link = (IShellLinkW)instance;
            string target = ReadText((buffer, chars) =>
                link.GetPath(buffer, chars, IntPtr.Zero, SlgpRawPath), 260, "GetPath(SLGP_RAWPATH)");
            if (String.IsNullOrEmpty(target))
                throw new InvalidOperationException("Native Shell Link returned an empty raw target");
            string arguments = ReadText(link.GetArguments, 32768, "GetArguments");
            return new[] { target, arguments };
        }
        finally
        {
            try
            {
                if (instance != null) Marshal.FinalReleaseComObject(instance);
            }
            finally
            {
                CoUninitialize();
            }
        }
    }

    public static string[] Read(string path)
    {
        string[] result = null;
        ExceptionDispatchInfo failure = null;
        var thread = new Thread(() =>
        {
            try { result = ReadOnSta(path); }
            catch (Exception e) { failure = ExceptionDispatchInfo.Capture(e); }
        });
        thread.IsBackground = true;
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
        if (!thread.Join(TimeSpan.FromSeconds(10)))
            throw new TimeoutException("Native shortcut metadata read did not finish");
        if (failure != null) failure.Throw();
        return result;
    }
}
'@
    }
    try {
        # Read only the exact verified file. Never resolve, save, or launch the shortcut.
        $fields = [FaddaCiNativeShortcut]::Read($linkInfo.FullName)
    } catch {
        return "native metadata unavailable: $($_.Exception.Message)"
    }
    return (Get-StartShortcutMismatch $Installed $fields[0] $fields[1])
}

function Test-FixtureStartShortcutPresent([string]$Group) {
    try {
        $groupInfo = Get-Item -LiteralPath $Group -Force -ErrorAction Stop
        if (-not $groupInfo.PSIsContainer -or ($groupInfo.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Refusing to inspect a changed fixture Start menu group after uninstall'
        }
        # Check the exact directory entry, not whether its target can be resolved.
        return (@(Get-ChildItem -LiteralPath $Group -Filter $fixtureStartShortcut -Name -Force -ErrorAction Stop |
            Where-Object { $_ -ieq $fixtureStartShortcut }).Count -ne 0)
    } catch [System.Management.Automation.ItemNotFoundException] {
        return $false
    }
}

$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).ProviderPath
$setup = @(Get-ChildItem -LiteralPath (Join-Path $root 'installer\Output') -Filter 'Fadda-Setup-*-UNSIGNED.exe' -File)
if ($setup.Count -ne 1) { throw 'Expected one compiled unsigned installer' }
$release = Join-Path $root 'target\release\fadda.exe'
$id = [guid]::NewGuid().ToString('N')
$fixture = "G:\FaddaInstallerCi-$id"
$app = Join-Path $fixture 'app'
$programs = [Environment]::GetFolderPath([Environment+SpecialFolder]::Programs)
if ($programs -notmatch '^[A-Za-z]:\\') { throw 'Expected a local per-user Programs folder' }
$programsInfo = Get-Item -LiteralPath $programs -Force
if (-not $programsInfo.PSIsContainer -or ($programsInfo.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'Expected a plain per-user Programs folder'
}
$group = "FaddaInstallerCi-$id"
$startGroup = Join-Path $programs $group
if (Test-Path -LiteralPath $startGroup) { throw 'Fixture Start menu group already exists' }
$reject = "C:\FaddaInstallerCi-Rejected-$id"
$logs = Join-Path $env:RUNNER_TEMP 'fadda-installer-ci-logs'
if ((Test-Path -LiteralPath $fixture) -or (Test-Path -LiteralPath $reject)) { throw 'Fixture collision' }
[void][IO.Directory]::CreateDirectory($fixture)
[void][IO.Directory]::CreateDirectory($logs)
$rejectLog = Join-Path $logs 'reject-c.log'
$installLog = Join-Path $logs 'install-g.log'
$uninstallLog = Join-Path $logs 'uninstall-g.log'
$flags = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', '/NOCLOSEAPPLICATIONS', '/NORESTARTAPPLICATIONS')

$code = Invoke-Bounded $setup[0].FullName ($flags + @("/DIR=$reject", "/LOG=$rejectLog")) 45
if ($code -eq 0 -or (Test-Path -LiteralPath $reject) -or
    -not (Select-String -LiteralPath $rejectLog -SimpleMatch 'Choose a writable local drive other than C: for Fadda.' -Quiet)) {
    throw "Installer did not prove rejection of the C: destination (exit $code)"
}
$code = Invoke-Bounded $setup[0].FullName ($flags + @("/DIR=$app", "/GROUP=$group", "/LOG=$installLog")) 60
if ($code -ne 0) { throw "G: install failed (exit $code)" }
$installed = Join-Path $app 'fadda.exe'
if ((Get-FileHash -LiteralPath $release).Hash -ne (Get-FileHash -LiteralPath $installed).Hash) {
    throw 'Installed binary does not match the MSVC release build'
}

$shortcutMismatch = Read-FixtureStartShortcutMismatch $startGroup $installed
if ($shortcutMismatch) {
    Write-Warning "Fixture Start menu shortcut $shortcutMismatch (not launched)"
} else {
    Write-Output 'Fixture Start menu shortcut metadata passed: exact installed EXE, no arguments (not launched)'
}

$env:FADDA_DATA_DIR = Join-Path $fixture 'data'
$previews = Join-Path $fixture 'previews'
$code = Invoke-Bounded $installed @('--render-preview', $previews, '--demo') 60
if ($code -ne 0 -or @(Get-ChildItem -LiteralPath $previews -Filter 'native-*.png' -File | Where-Object Length -gt 0).Count -lt 4) {
    throw "Installed native binary failed its render smoke test (exit $code)"
}

# Invoke only the fresh fixture uninstaller; never recursively remove paths.
if ($app -notmatch '^G:\\FaddaInstallerCi-[0-9a-f]{32}\\app$') { throw 'Unexpected uninstall path' }
$uninstaller = @(Get-ChildItem -LiteralPath $app -Filter 'unins*.exe' -File)
if ($uninstaller.Count -ne 1) { throw 'Expected one fixture uninstaller' }
foreach ($path in @($fixture, $app, $uninstaller[0].FullName)) {
    if ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw "Refusing to uninstall through a reparse point: $path"
    }
}
$uninstallExe = $uninstaller[0].FullName
$code = Invoke-Bounded $uninstallExe @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=$uninstallLog") 60
if ($code -ne 0) { throw "Fixture uninstall failed (exit $code)" }
for ($i = 0; $i -lt 40 -and ((Test-Path -LiteralPath $installed) -or
    (Test-Path -LiteralPath $uninstallExe) -or (Test-FixtureStartShortcutPresent $startGroup)); $i++) {
    Start-Sleep -Milliseconds 250
}
if ((Test-Path -LiteralPath $installed) -or (Test-Path -LiteralPath $uninstallExe)) {
    throw 'Fixture uninstaller left the executable or uninstaller in place'
}
if (Test-FixtureStartShortcutPresent $startGroup) {
    throw 'Fixture uninstaller left its Start menu shortcut in place'
}
Write-Output 'Fixture Start menu shortcut removal passed: exact shortcut entry absent'
if ($shortcutMismatch) {
    throw "C: rejection, G: install, offscreen render and uninstall passed; Start menu shortcut $shortcutMismatch"
}
Write-Output 'Installer smoke passed: C: blocked, G: install, Start shortcut metadata and removal, offscreen installed render and uninstall'
