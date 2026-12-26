#Requires -Version 7.3
# Run on an interactive Windows desktop. Never send global input or touch the clipboard.
$ErrorActionPreference = 'Stop'
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
if ([Security.Principal.WindowsPrincipal]::new($identity).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Use a standard, non-elevated shell.'
}
$root = (Resolve-Path "$PSScriptRoot/../../work/r1a").Path
$source = "$root/gpui-static/x86_64-pc-windows-msvc/release/examples/r1a.exe"
$case = New-Item -ItemType Directory "$root/dialog-$([guid]::NewGuid())"
Copy-Item -LiteralPath $source -Destination $case.FullName
$start = [Diagnostics.ProcessStartInfo]::new("$case/r1a.exe")
$start.WorkingDirectory = $case.FullName
$start.UseShellExecute = $false
$start.Environment['TMP'] = $start.Environment['TEMP'] = $case.FullName
$worker = $null
$p = [Diagnostics.Process]::Start($start)
try {
    # Keep UI Automation calls outside the watchdog. A stopped UI thread may block them.
    $worker = Start-Job -ArgumentList $p.Id,$start.FileName -ScriptBlock {
        param($appId,$exe)
        $ErrorActionPreference = 'Stop'
        Add-Type -AssemblyName UIAutomationClient
        Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class DialogProbe {
    public struct Point { public int x,y; }
    [DllImport("user32.dll")] public static extern bool ScreenToClient(IntPtr h,ref Point p);
    [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetLastActivePopup(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h,int op);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,int m,int w,int l);
}
'@
        $app = Get-Process -Id $appId
        if ($app.Path -ne [IO.Path]::GetFullPath($exe)) { throw 'Wrong process' }
        while (!$app.MainWindowHandle) { Start-Sleep -Milliseconds 100; $app.Refresh() }
        $h = $app.MainWindowHandle
        function Read-Controls {
            $w = [System.Windows.Automation.AutomationElement]::FromHandle($h)
            if ($app.HasExited -or $w.Current.ProcessId -ne $appId) { throw 'Wrong owner' }
            $w.FindAll([System.Windows.Automation.TreeScope]::Descendants,
                [System.Windows.Automation.Condition]::TrueCondition)
        }
        function Invoke-TrialClick($label) {
            # InvokePattern alone bypasses the input callback that held the App borrow.
            $b = @(Read-Controls | Where-Object { $_.Current.Name -eq $label })
            if ($b.Count -ne 1) { throw "Missing or ambiguous button $label" }
            $r = $b[0].Current.BoundingRectangle
            $pt = [DialogProbe+Point]::new()
            $pt.x = $r.X + $r.Width/2
            $pt.y = $r.Y + $r.Height/2
            if (![DialogProbe]::ScreenToClient($h,[ref]$pt)) { throw 'No coordinates' }
            $pos = $pt.x + 65536*$pt.y
            foreach ($message in 0x200,0x201,0x202) {
                if ($app.HasExited -or ![DialogProbe]::PostMessage($h,$message,[int]($message -eq 0x201),$pos)) {
                    throw 'Mouse message failed'
                }
                Start-Sleep -Milliseconds 100
            }
        }
        Start-Sleep -Milliseconds 900
        $edit = @(Read-Controls | Where-Object { $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Edit })
        if ($edit.Count -ne 1) { throw 'Expected one editor' }
        $edit[0].SetFocus()
        Start-Sleep -Milliseconds 350
        Invoke-TrialClick '文字を確認'
        Start-Sleep -Milliseconds 450
        if ('全文一致' -notin (Read-Controls).Current.Name) { throw 'Check did not run' }
        foreach ($label in '名前を付けて保存','開く','名前を付けて保存') {
            Invoke-TrialClick $label
            Start-Sleep -Milliseconds 1800
            $dlg = [DialogProbe]::GetLastActivePopup($h)
            if ($app.HasExited -or $dlg -eq $h -or [DialogProbe]::GetWindow($dlg,4) -ne $h -or
                [DialogProbe]::IsWindowEnabled($h)) { throw "Missing owned modal for $label" }
            $modal = [System.Windows.Automation.AutomationElement]::FromHandle($dlg)
            if ($modal.Current.ProcessId -ne $appId -or $modal.Current.ClassName -ne '#32770' -or
                ![DialogProbe]::PostMessage($dlg,0x10,0,0)) { throw 'Cannot cancel trial dialog' }
            Start-Sleep -Milliseconds 700
            if (![DialogProbe]::IsWindowEnabled($h) -or '取消' -notin (Read-Controls).Current.Name) {
                throw 'Owner did not recover'
            }
            "$label OK"
        }
    }
    if (!(Wait-Job $worker -Timeout 30)) { throw 'Dialog timeout' }
    Receive-Job $worker -ErrorAction Stop
    if ($worker.State -ne 'Completed' -or $p.HasExited -or !$p.CloseMainWindow() -or
        !$p.WaitForExit(5000) -or $p.ExitCode -ne 0) { throw 'Trial exit failed' }
} finally {
    if (!$p.HasExited) { $p.Kill() }
    $p.Dispose()
    if ($worker) { Remove-Job $worker -Force }
}
