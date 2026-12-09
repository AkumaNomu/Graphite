param(
    [Parameter(Mandatory)][ValidateSet('inspect','capture','click','key','text')][string]$Action,
    [Parameter(Mandatory)][int]$ProcessId,
    [string]$OutputPath,
    [int]$X,
    [int]$Y,
    [string]$Value
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class GraphiteAuditNative {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
        [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr p);
    [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool attach);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int command);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
    public static bool Focus(IntPtr h) {
        uint foreground = GetWindowThreadProcessId(GetForegroundWindow(), IntPtr.Zero);
        uint current = GetCurrentThreadId();
        bool attached = foreground != 0 && foreground != current && AttachThreadInput(current, foreground, true);
        if (IsIconic(h)) ShowWindow(h, 9);
        bool result = SetForegroundWindow(h);
        if (attached) AttachThreadInput(current, foreground, false);
        return result || GetForegroundWindow() == h;
    }
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint x, uint y, uint data, UIntPtr extra);
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
}
"@
$process = Get-Process -Id $ProcessId
if ($process.ProcessName -ne 'graphite' -or $process.MainWindowHandle -eq [IntPtr]::Zero) { throw 'The specified process must be a Graphite process with a visible main window.' }
$handle = $process.MainWindowHandle
if ($Action -ne 'inspect' -and -not [GraphiteAuditNative]::Focus($handle)) { throw 'Could not bring Graphite to the foreground.' }
$rect = [GraphiteAuditNative+RECT]::new()
$origin = [GraphiteAuditNative+POINT]::new()
if (-not [GraphiteAuditNative]::GetClientRect($handle, [ref]$rect) -or -not [GraphiteAuditNative]::ClientToScreen($handle, [ref]$origin)) { throw 'Could not get Graphite client bounds.' }
$width = $rect.Right - $rect.Left
$height = $rect.Bottom - $rect.Top
switch ($Action) {
    'inspect' {
        $root = [System.Windows.Automation.AutomationElement]::FromHandle($handle)
        $elements = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
        $items = foreach ($element in $elements) {
            $current = $element.Current
            if ($current.Name -or $current.AutomationId) {
                [pscustomobject]@{ name = $current.Name; id = $current.AutomationId; role = $current.ControlType.ProgrammaticName; bounds = $current.BoundingRectangle.ToString() }
            }
        }
        [pscustomobject]@{ processId = $ProcessId; clientWidth = $width; clientHeight = $height; elements = @($items) } | ConvertTo-Json -Depth 5
    }
    'capture' {
        if (-not $OutputPath) { throw 'OutputPath is required for capture.' }
        if ($width -le 0 -or $height -le 0) { throw 'Graphite client area is empty.' }
        if (-not [GraphiteAuditNative]::Focus($handle)) { throw 'Could not bring Graphite to the foreground.' }
        Start-Sleep -Milliseconds 400
        $bitmap = [System.Drawing.Bitmap]::new($width, $height)
        $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
        try {
            $graphics.CopyFromScreen($origin.X, $origin.Y, 0, 0, $bitmap.Size)
            $path = [IO.Path]::GetFullPath($OutputPath)
            $bitmap.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
            Write-Output $path
        } finally { $graphics.Dispose(); $bitmap.Dispose() }
    }
    'click' {
        if ($X -lt 0 -or $Y -lt 0 -or $X -ge $width -or $Y -ge $height) { throw 'Click coordinates must be inside the client area.' }
        if (-not [GraphiteAuditNative]::Focus($handle)) { throw 'Could not bring Graphite to the foreground.' }
        [GraphiteAuditNative]::SetCursorPos($origin.X + $X, $origin.Y + $Y) | Out-Null
        [GraphiteAuditNative]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
        [GraphiteAuditNative]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    }
    'key' {
        if (-not $Value) { throw 'Value must be a SendKeys expression.' }
        if (-not [GraphiteAuditNative]::Focus($handle)) { throw 'Could not bring Graphite to the foreground.' }
        [System.Windows.Forms.SendKeys]::SendWait($Value)
    }
    'text' {
        if ($null -eq $Value) { throw 'Value is required.' }
        if (-not [GraphiteAuditNative]::Focus($handle)) { throw 'Could not bring Graphite to the foreground.' }
        $escaped = [regex]::Replace($Value, '[+^%~(){}\[\]]', { param($m) '{' + $m.Value + '}' })
        [System.Windows.Forms.SendKeys]::SendWait($escaped)
    }
}
