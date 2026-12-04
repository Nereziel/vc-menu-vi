# Windows x64, PowerShell 7. A real LoadLibrary-only test, not a game test.
# Each case has a fresh process (OnceLock/Once are process-local). Never
# FreeLibrary a hosted mod while its bootstrap/UI thread may still run.
param(
    [Parameter(Mandatory=$true)][string]$Dll,
    [switch]$Child,
    [ValidateSet('enabled','disabled')][string]$Mode = 'enabled'
)
$ErrorActionPreference = 'Stop'
$source = (Resolve-Path -LiteralPath $Dll).Path

if ($Child) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class HostedSmoke {
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, ExactSpelling=true, SetLastError=true)]
    public static extern IntPtr LoadLibraryW(string path);
    [DllImport("kernel32.dll", CharSet=CharSet.Ansi, ExactSpelling=true, SetLastError=true)]
    public static extern IntPtr GetProcAddress(IntPtr module, string name);
    [DllImport("kernel32.dll")]
    private static extern uint GetCurrentProcessId();
    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    [DllImport("user32.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
    private static extern int GetClassNameW(IntPtr window, StringBuilder name, int count);
    private delegate bool EnumCallback(IntPtr window, IntPtr context);
    [DllImport("user32.dll")]
    private static extern bool EnumWindows(EnumCallback callback, IntPtr context);
    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(IntPtr window);

    [UnmanagedFunctionPointer(CallingConvention.Winapi)]
    public delegate uint ReadState();

    public static ReadState StateReader(IntPtr module) {
        IntPtr address = GetProcAddress(module, "VCMenuHostedState");
        if (address == IntPtr.Zero)
            throw new Exception("Missing hosted startup state export");
        return (ReadState)Marshal.GetDelegateForFunctionPointer(address, typeof(ReadState));
    }

    // EnumWindows includes hidden top-level windows. Check the owning PID
    // so another trainer or another concurrent smoke case cannot pass us.
    public static int MenuWindows() {
        int count = 0;
        uint self = GetCurrentProcessId();
        EnumWindows((window, context) => {
            uint owner;
            GetWindowThreadProcessId(window, out owner);
            if (owner == self) {
                var name = new StringBuilder(256);
                if (GetClassNameW(window, name, name.Capacity) != 0 &&
                    name.ToString() == "VCMenuVI.Trainer") {
                    if (IsWindowVisible(window))
                        count += 100; // a startup window must remain hidden
                    else
                        count++;
                }
            }
            return true;
        }, IntPtr.Zero);
        return count;
    }
}
'@
    $module = [HostedSmoke]::LoadLibraryW($source)
    if ($module -eq [IntPtr]::Zero) {
        throw "Hosted LoadLibraryW failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
    }
    $reader = [HostedSmoke]::StateReader($module)
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $state = [uint32]0
    while ($clock.ElapsedMilliseconds -lt 10000) {
        $state = $reader.Invoke()
        if ($state -ne 0) { break }
        Start-Sleep -Milliseconds 50
    }
    if ($Mode -eq 'enabled') {
        if ($state -ne 2) { throw "Expected initialized hosted UI, got state $state" }
        if ([HostedSmoke]::MenuWindows() -ne 1) {
            throw 'Expected exactly one hidden trainer window owned by the child process'
        }
    } else {
        if ($state -ne 1) { throw "Expected INI-disabled hosted UI, got state $state" }
        if ([HostedSmoke]::MenuWindows() -ne 0) {
            throw 'Disabled hosted build created a trainer window'
        }
    }
    Write-Host "Hosted smoke ($Mode): state $state, window check passed without DXGI calls."
    # Do not unload the DLL. Process exit is the supported lifetime boundary.
    exit 0
}

$temp = Join-Path ([System.IO.Path]::GetTempPath()) ('vc-menu-vi-hosted-smoke-' + [Guid]::NewGuid().ToString('N'))
[void](New-Item -ItemType Directory -Path $temp)
try {
    foreach ($case in @('enabled','disabled')) {
        $dir = Join-Path $temp $case
        [void](New-Item -ItemType Directory -Path $dir)
        $path = Join-Path $dir 'vc-menu-vi.dll'
        Copy-Item -LiteralPath $source -Destination $path
        $enabled = if ($case -eq 'enabled') { 'true' } else { 'false' }
        $ini = Join-Path $dir 'vc-menu-vi.ini'
        Set-Content -LiteralPath $ini -Encoding ascii -Value @('[menu]', "enabled = $enabled", 'capture_keys = false')
        $original = Get-Content -LiteralPath $ini -Raw

        $start = [Diagnostics.ProcessStartInfo]::new()
        $start.FileName = Join-Path $PSHOME 'pwsh.exe'
        $start.UseShellExecute = $false
        $start.WorkingDirectory = $dir
        foreach ($arg in @('-NoLogo','-NoProfile','-NonInteractive','-File',$PSCommandPath,'-Dll',$path,'-Child','-Mode',$case)) {
            $start.ArgumentList.Add($arg)
        }
        $process = [Diagnostics.Process]::Start($start)
        try {
            if (-not $process.WaitForExit(30000)) {
                $process.Kill()
                $process.WaitForExit()
                throw "Hosted smoke ($case) timed out"
            }
            if ($process.ExitCode -ne 0) {
                throw "Hosted smoke ($case) failed: child exit $($process.ExitCode)"
            }
        } finally {
            $process.Dispose()
        }
        if ((Get-Content -LiteralPath $ini -Raw) -cne $original) {
            throw "Hosted smoke ($case) unexpectedly changed the INI"
        }
    }
} finally {
    Remove-Item -LiteralPath $temp -Recurse -Force
}
