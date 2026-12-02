param([Parameter(Mandatory=$true)][string]$Dll)
$ErrorActionPreference = 'Stop'
$source = (Resolve-Path $Dll).Path
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class DxgiSmoke {
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    public static extern IntPtr LoadLibraryW(string path);
    [DllImport("kernel32.dll", CharSet=CharSet.Ansi, ExactSpelling=true, SetLastError=true)]
    public static extern IntPtr GetProcAddress(IntPtr module, string name);
    [DllImport("kernel32.dll")]
    public static extern bool FreeLibrary(IntPtr module);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    public static extern IntPtr GetModuleHandleW(string path);
    [UnmanagedFunctionPointer(CallingConvention.Winapi)]
    public delegate int Factory(ref Guid iid, out IntPtr factory);
    public static void CheckFactory(IntPtr address) {
        var call = (Factory)Marshal.GetDelegateForFunctionPointer(address, typeof(Factory));
        var iid = new Guid("770aae78-f26f-4dba-a829-253c83d1b387");
        IntPtr factory;
        int hr = call(ref iid, out factory);
        if (hr < 0 || factory == IntPtr.Zero)
            throw new Exception("CreateDXGIFactory1 failed: " + hr.ToString("X8"));
        Marshal.Release(factory);
    }
}
'@
$temp = Join-Path ([System.IO.Path]::GetTempPath()) ('vc-menu-vi-smoke-' + [Guid]::NewGuid().ToString('N'))
[void](New-Item -ItemType Directory -Path $temp)
try {
    $path = Join-Path $temp 'dxgi.dll'
    Copy-Item -LiteralPath $source -Destination $path
    Set-Content -LiteralPath (Join-Path $temp 'vc-menu-vi.ini') -Encoding ascii -Value @('[menu]', 'enabled = false', 'capture_keys = false')
    $module = [DxgiSmoke]::LoadLibraryW($path)
    if ($module -eq [IntPtr]::Zero) {
        throw "LoadLibraryW failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
    }
    try {
        $exports = @(
            'CreateDXGIFactory', 'CreateDXGIFactory1', 'CreateDXGIFactory2',
            'ApplyCompatResolutionQuirking', 'CompatString', 'CompatValue',
            'DXGID3D10CreateDevice', 'DXGID3D10CreateLayeredDevice', 'DXGID3D10GetLayeredDeviceSize',
            'DXGID3D10RegisterLayers', 'DXGIDeclareAdapterRemovalSupport', 'DXGIDumpJournal',
            'DXGIGetDebugInterface1', 'DXGIReportAdapterConfiguration', 'PIXBeginCapture',
            'PIXEndCapture', 'PIXGetCaptureState', 'SetAppCompatStringPointer', 'UpdateHMDEmulationStatus'
        )
        foreach ($symbol in $exports) {
            if ([DxgiSmoke]::GetProcAddress($module, $symbol) -eq [IntPtr]::Zero) {
                throw "Missing export: $symbol"
            }
        }
        [DxgiSmoke]::CheckFactory([DxgiSmoke]::GetProcAddress($module, 'CreateDXGIFactory1'))
    } finally {
        if (-not [DxgiSmoke]::FreeLibrary($module)) { throw 'FreeLibrary failed' }
    }
    if ([DxgiSmoke]::GetModuleHandleW($path) -ne [IntPtr]::Zero) {
        throw 'Forwarding-only INI did not prevent the proxy from being pinned.'
    }
    Write-Host "All 19 exports found; System32 factory forwarding succeeded; trainer disabled via INI."
} finally {
    Remove-Item -LiteralPath $temp -Recurse -Force
}
