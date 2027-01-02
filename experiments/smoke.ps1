param(
    [Parameter(Mandatory)]
    [ValidateSet('gpui', 'iced', 'egui', 'slint')]
    [string]$Candidate
)
$ErrorActionPreference = 'Stop'
$exe = Get-Item -LiteralPath "$PSScriptRoot/$Candidate/target/debug/r0-$Candidate.exe"
$timer = [Diagnostics.Stopwatch]::StartNew()
$process = Start-Process -FilePath $exe.FullName -WorkingDirectory $exe.DirectoryName -PassThru
try {
    do {
        Start-Sleep -Milliseconds 50
        $process.Refresh()
        if ($process.HasExited) { throw "Exited before showing a window ($($process.ExitCode))" }
        if ($timer.Elapsed.TotalSeconds -ge 30) { throw 'No responsive window within 30 s' }
    } until ($process.MainWindowHandle -ne 0 -and $process.Responding)
    $elapsed = $timer.ElapsedMilliseconds
    Start-Sleep -Seconds 2
    $process.Refresh()
    if ($process.HasExited -or !$process.Responding) { throw 'Window did not stay responsive' }
    $working = $process.WorkingSet64
    $privateBytes = $process.PrivateMemorySize64
    if (!$process.CloseMainWindow() -or !$process.WaitForExit(10000)) { throw 'Close failed' }
    if ($process.ExitCode -ne 0) { throw "Exit code $($process.ExitCode)" }
    [pscustomobject]@{
        Candidate = $Candidate
        WindowMs = $elapsed
        WorkingBytes = $working
        PrivateBytes = $privateBytes
        ExeBytes = $exe.Length
    }
} finally {
    if (!$process.HasExited) { $process.Kill() }
    $process.Dispose()
}
