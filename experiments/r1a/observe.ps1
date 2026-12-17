# Developer-host evidence only. Never treat UI Automation as a Narrator test.
#Requires -Version 7.3
param(
    [Parameter(Mandatory)][ValidateSet('gpui', 'egui')][string]$Candidate,
    [Parameter(Mandatory)][ValidateSet('static', 'dynamic')][string]$Crt
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
if (-not ('TrialDpi' -as [type])) {
    Add-Type 'public static class TrialDpi {
        [System.Runtime.InteropServices.DllImport("user32.dll")]
        public static extern uint GetDpiForWindow(System.IntPtr hwnd);
    }'
}
$root = (Resolve-Path "$PSScriptRoot/../../work/r1a").Path
$dir = New-Item -ItemType Directory -Force -Path "$root/dialog"
$exe = Get-Item -LiteralPath "$root/$Candidate-$Crt/x86_64-pc-windows-msvc/release/examples/r1a.exe"
$hash = (Get-FileHash -LiteralPath $exe.FullName).Hash
foreach ($trial in 1..3) {
    $id = "$Candidate-$Crt-$trial-$([DateTime]::UtcNow.Ticks)"
    $clock = [Diagnostics.Stopwatch]::StartNew()
    # Test the interactive GUI with normal Windows show semantics.
    $p = Start-Process -FilePath $exe.FullName -WorkingDirectory $dir.FullName -PassThru -RedirectStandardError "$root/$id.stderr"
    try {
        do {
            Start-Sleep -Milliseconds 100
            $p.Refresh()
            if ($p.HasExited) { throw "Exited before window: $($p.ExitCode)" }
            if ($clock.Elapsed.TotalSeconds -ge 30) { throw 'Window timeout' }
        } until ($p.MainWindowHandle -ne 0 -and $p.Responding)
        $elapsed = $clock.ElapsedMilliseconds
        Start-Sleep -Seconds 2
        $p.Refresh()
        if ($p.HasExited -or !$p.Responding -or !$p.MainWindowHandle) { throw 'Lost window' }
        $hwnd = $p.MainWindowHandle
        $dpi = [TrialDpi]::GetDpiForWindow($hwnd)
        $window = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
        if ($window.Current.ProcessId -ne $p.Id) { throw 'Unexpected window owner' }
        $class = $window.Current.ClassName
        $framework = $window.Current.FrameworkId
        Start-Sleep -Milliseconds 800
        # AccessKit may publish its first tree only after a client connects.
        foreach ($attempt in 1..5) {
            $window = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
            if ($window.Current.ProcessId -ne $p.Id) { throw 'Window owner changed' }
            $controls = $window.FindAll([System.Windows.Automation.TreeScope]::Descendants,
                [System.Windows.Automation.Condition]::TrueCondition)
            if ($controls.Count -gt 0) { break }
            Start-Sleep -Milliseconds 300
        }
        $roles = foreach ($item in $controls) {
            if ($item.Current.ProcessId -eq $p.Id) {
                $type = $item.Current.ControlType.ProgrammaticName
                if ($type -in 'ControlType.Edit','ControlType.Button','ControlType.Document') {
                    "$type named=$([bool]$item.Current.Name)"
                } else { $type }
            }
        }
        $p.Refresh()
        $modules = @($p.Modules | ForEach-Object ModuleName | Sort-Object -Unique)
        if (!$p.CloseMainWindow() -or !$p.WaitForExit(10000)) { throw 'Close failed' }
        if ($p.ExitCode -ne 0) { throw "Exit $($p.ExitCode)" }
        $row = [pscustomobject]@{
            Candidate=$Candidate; Crt=$Crt; Trial=$trial; Dpi=$dpi; WindowMs=$elapsed
            ExitCode=$p.ExitCode; Sha256=$hash; Class=$class; Framework=$framework; Roles=@($roles); Modules=$modules
        }
        $row | ConvertTo-Json | Set-Content -LiteralPath "$root/$id.json"
        $row | Select-Object Candidate,Crt,Trial,Dpi,WindowMs,ExitCode,
            @{n='Controls';e={$_.Roles.Count}},
            @{n='Runtime';e={($_.Modules -match '^(vcruntime|msvcp\d)') -join ','}}
    } finally {
        if (!$p.HasExited) {
            if (!$p.CloseMainWindow() -or !$p.WaitForExit(5000)) {
                if (!$p.HasExited) { $p.Kill() }
            }
        }
        $p.Dispose()
    }
}
