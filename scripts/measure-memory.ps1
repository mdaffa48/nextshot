# Run on an interactive Windows desktop with nextshot closed. No captures are saved.
param(
    [Parameter(Mandatory)][string]$Exe,
    [ValidateRange(2, 50)][int]$Cycles = 5
)
$ErrorActionPreference = 'Stop'
if (-not [Environment]::Is64BitProcess) { throw 'Use 64-bit PowerShell.' }
if (-not ('NextshotProbe' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class NextshotProbe {
    [DllImport("user32.dll", CharSet=CharSet.Unicode)]
    public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr h, out int pid);
    [DllImport("user32.dll")]
    public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")]
    public static extern bool GetClientRect(IntPtr h, [Out] int[] bounds);
    [DllImport("user32.dll")]
    public static extern uint GetGuiResources(IntPtr process, uint flag);
    [DllImport("psapi.dll", SetLastError=true)]
    static extern bool QueryWorkingSet(IntPtr process, [Out] ulong[] pages, int bytes);
    public static long PrivateResident(IntPtr process) {
        // PSAPI_WORKING_SET_BLOCK bit 8 indicates a shareable page.
        var pages = new ulong[131073];
        if (!QueryWorkingSet(process, pages, pages.Length * 8))
            throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
        long count = 0;
        for (ulong i=1; i<=pages[0]; i++) if ((pages[i] & 0x100)==0) count++;
        return count * Environment.SystemPageSize;
    }
}
'@
}
function Get-AppWindow([string]$Title) {
    [NextshotProbe]::FindWindow('nextshot.TrayWindow.1', $Title)
}
function Wait-AppWindow([string]$Title, [bool]$Visible) {
    for ($i=0; $i -lt 150; $i++) {
        if ($app.HasExited) { throw "App exited during $Title" }
        $h = Get-AppWindow $Title
        if ($h -ne 0) {
            $ownerId = 0
            [void][NextshotProbe]::GetWindowThreadProcessId($h, [ref]$ownerId)
            if ($ownerId -ne $app.Id) { throw 'Unexpected nextshot instance' }
            if ($Visible) { return $h }
        } elseif (-not $Visible) { return }
        Start-Sleep -Milliseconds 40
    }
    throw "Timeout waiting for $Title (present=$Visible). Check for shortcut conflicts."
}
function Send-AppEvent([IntPtr]$Window, [int]$Message, [int]$Key=0, [int]$X=0, [int]$Y=0) {
    if (-not [NextshotProbe]::PostMessage($Window,$Message,$Key,($Y * 65536 + $X))) {
        throw 'Could not post window event'
    }
}
function Get-Sample([string]$Stage) {
    Start-Sleep -Milliseconds 400
    $app.Refresh()
    [pscustomobject]@{
        Stage = $Stage
        PrivateWSKiB = [NextshotProbe]::PrivateResident($app.Handle) / 1KB
        TotalWSKiB = $app.WorkingSet64 / 1KB
        CommitKiB = $app.PrivateMemorySize64 / 1KB
        PeakWSKiB = $app.PeakWorkingSet64 / 1KB
        GDI = [NextshotProbe]::GetGuiResources($app.Handle,0)
    }
}
if ((Get-AppWindow 'nextshot') -ne 0) { throw 'Close nextshot before measuring.' }
$app = Start-Process -FilePath (Resolve-Path -LiteralPath $Exe).Path -PassThru
try {
    $tray = Wait-AppWindow 'nextshot' $true
    Start-Sleep -Milliseconds 900
    Get-Sample 'Idle'
    for ($cycle=1; $cycle -le $Cycles; $cycle++) {
        Send-AppEvent $tray 0x312 # WM_HOTKEY
        $overlay = Wait-AppWindow 'nextshot capture' $true
        Start-Sleep -Milliseconds 250
        $rect = [int[]]::new(4)
        if (-not [NextshotProbe]::GetClientRect($overlay,$rect) -or $rect[2] -lt 480 -or $rect[3] -lt 360) {
            throw 'No usable capture desktop'
        }
        if ($cycle -eq 1) {
            Write-Host "Desktop $($rect[2]) x $($rect[3])"
            Get-Sample 'Open'
        }
        Send-AppEvent $overlay 0x201 1 50 50
        Send-AppEvent $overlay 0x202 0 ($rect[2]-100) ($rect[3]-100)
        Send-AppEvent $overlay 0x100 65 # Arrow
        Send-AppEvent $overlay 0x201 1 110 110
        Send-AppEvent $overlay 0x202 0 230 205
        Get-Sample "Edit$cycle"
        Send-AppEvent $overlay 0x205 # Cancel without exporting
        Wait-AppWindow 'nextshot capture' $false
        Get-Sample "Closed$cycle"
    }
} finally {
    if (-not $app.HasExited) {
        if ($tray) { Send-AppEvent $tray 0x10 }
        if (-not $app.WaitForExit(2500)) { $app.Kill() }
    }
    $app.Dispose()
}
