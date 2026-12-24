#Requires -Version 7.3
param(
    [int]$WarmRuns = 30,
    [switch]$SkipIdle
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$root = (Resolve-Path "$PSScriptRoot/../..").Path
$exe = "$root/work/r1b/target/x86_64-pc-windows-msvc/release/examples/r1b.exe"
if (!(Test-Path -LiteralPath $exe)) { throw "Missing release EXE: $exe" }
$s8 = New-Item -ItemType Directory -Force -Path "$root/work/r1b/stage8"

Add-Type -AssemblyName UIAutomationClient
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Stage8Probe {
    [StructLayout(LayoutKind.Sequential)]
    public struct IO_COUNTERS {
        public ulong ReadOperationCount;
        public ulong WriteOperationCount;
        public ulong OtherOperationCount;
        public ulong ReadTransferCount;
        public ulong WriteTransferCount;
        public ulong OtherTransferCount;
    }
    [DllImport("kernel32.dll", SetLastError = true)]
    public static extern bool GetProcessIoCounters(IntPtr hProcess, out IO_COUNTERS lpIoCounters);
}
'@

function Get-Stats([double[]]$Values) {
    $sorted = @($Values | Sort-Object)
    $n = $sorted.Count
    if ($n -eq 0) { return $null }
    $mid = [math]::Floor($n / 2)
    $median = if ($n % 2 -eq 1) { $sorted[$mid] } else { ($sorted[$mid - 1] + $sorted[$mid]) / 2.0 }
    $p95Idx = [math]::Min($n - 1, [math]::Max(0, [int][math]::Ceiling(0.95 * $n) - 1))
    [pscustomobject]@{
        Count  = $n
        Median = [math]::Round($median, 3)
        Min    = [math]::Round($sorted[0], 3)
        Max    = [math]::Round($sorted[$n - 1], 3)
        P95    = [math]::Round($sorted[$p95Idx], 3)
    }
}

$exeHash = (Get-FileHash -LiteralPath $exe).Hash
$exeBytes = (Get-Item -LiteralPath $exe).Length
$lockHash = (Get-FileHash -LiteralPath "$root/experiments/gpui/Cargo.lock").Hash
Write-Output "EXE_SHA256=$exeHash EXE_BYTES=$exeBytes LOCK_SHA256=$lockHash"

# 1. Warm startup, memory, handle, I/O, and clean-exit residual check (1 warmup + N runs)
$samples = [System.Collections.Generic.List[object]]::new()
for ($i = 0; $i -le $WarmRuns; $i++) {
    $isWarmup = ($i -eq 0)
    $case = New-Item -ItemType Directory -Force -Path "$s8/run-$i-$([guid]::NewGuid())"
    $psi = [Diagnostics.ProcessStartInfo]::new($exe)
    $psi.WorkingDirectory = $case.FullName
    $psi.UseShellExecute = $false
    $psi.Environment['TMP'] = $psi.Environment['TEMP'] = $case.FullName
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $p = [Diagnostics.Process]::Start($psi)
    $ok = $false
    try {
        while (!$p.MainWindowHandle -and !$p.HasExited -and $sw.ElapsedMilliseconds -lt 15000) {
            Start-Sleep -Milliseconds 10
            $p.Refresh()
        }
        $winMs = $sw.Elapsed.TotalMilliseconds
        if ($p.HasExited -or !$p.MainWindowHandle) { throw "Window open failed at run $i" }
        $readyMs = $winMs
        while ($sw.ElapsedMilliseconds -lt 15000) {
            try {
                $el = [System.Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
                $edits = @($el.FindAll([System.Windows.Automation.TreeScope]::Descendants,
                    [System.Windows.Automation.PropertyCondition]::new(
                        [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
                        [System.Windows.Automation.ControlType]::Edit)))
                if ($edits.Count -ge 1) {
                    $readyMs = $sw.Elapsed.TotalMilliseconds
                    break
                }
            } catch {}
            Start-Sleep -Milliseconds 10
        }
        $p.Refresh()
        $wsMiB = $p.WorkingSet64 / 1MB
        $privMiB = $p.PrivateMemorySize64 / 1MB
        $handles = $p.HandleCount
        $io = [Stage8Probe+IO_COUNTERS]::new()
        [void][Stage8Probe]::GetProcessIoCounters($p.Handle, [ref]$io)
        $closeSw = [Diagnostics.Stopwatch]::StartNew()
        [void]$p.CloseMainWindow()
        if (!$p.WaitForExit(10000)) { $p.Kill(); throw "Close timeout at run $i" }
        $closeMs = $closeSw.Elapsed.TotalMilliseconds
        $exitCode = $p.ExitCode
        $residuals = @(Get-ChildItem -LiteralPath $case.FullName -Recurse -File)
        $residualBytes = ($residuals | Measure-Object -Property Length -Sum).Sum
        if ($null -eq $residualBytes) { $residualBytes = 0 }
        $ok = ($exitCode -eq 0)
        $samples.Add([pscustomobject]@{
            Run           = $i
            Warmup        = $isWarmup
            Ok            = $ok
            WindowMs      = [math]::Round($winMs, 3)
            ReadyMs       = [math]::Round($readyMs, 3)
            CloseMs       = [math]::Round($closeMs, 3)
            WorkingSetMiB = [math]::Round($wsMiB, 3)
            PrivateMiB    = [math]::Round($privMiB, 3)
            Handles       = $handles
            WriteOps      = $io.WriteOperationCount
            WriteBytes    = $io.WriteTransferCount
            ResidualFiles = $residuals.Count
            ResidualBytes = $residualBytes
            ExitCode      = $exitCode
        })
    } finally {
        if (!$p.HasExited) { $p.Kill() }
        $p.Dispose()
        Remove-Item -Recurse -Force $case -ErrorAction SilentlyContinue
    }
}
$samples | Export-Csv "$s8/warm-startup.csv"
$measured = @($samples | Where-Object { !$_.Warmup -and $_.Ok })
Write-Output ("WARM_OK=$($measured.Count)/$WarmRuns")
Write-Output ("WINDOW_MS=" + ((Get-Stats ($measured.WindowMs)) | ConvertTo-Json -Compress))
Write-Output ("READY_MS=" + ((Get-Stats ($measured.ReadyMs)) | ConvertTo-Json -Compress))
Write-Output ("CLOSE_MS=" + ((Get-Stats ($measured.CloseMs)) | ConvertTo-Json -Compress))
Write-Output ("WS_MIB=" + ((Get-Stats ($measured.WorkingSetMiB)) | ConvertTo-Json -Compress))
Write-Output ("PRIV_MIB=" + ((Get-Stats ($measured.PrivateMiB)) | ConvertTo-Json -Compress))
Write-Output ("HANDLES=" + ((Get-Stats ($measured.Handles)) | ConvertTo-Json -Compress))
Write-Output ("WRITE_OPS=" + ((Get-Stats ($measured.WriteOps)) | ConvertTo-Json -Compress))
Write-Output ("WRITE_BYTES=" + ((Get-Stats ($measured.WriteBytes)) | ConvertTo-Json -Compress))
Write-Output ("RESIDUAL_FILES=" + ($measured[0].ResidualFiles) + " RESIDUAL_BYTES=" + ($measured[0].ResidualBytes))

# 2. Idle CPU/Memory (30s settle + 60s sample)
if (!$SkipIdle) {
    $case = New-Item -ItemType Directory -Force -Path "$s8/idle-$([guid]::NewGuid())"
    $psi = [Diagnostics.ProcessStartInfo]::new($exe)
    $psi.WorkingDirectory = $case.FullName
    $psi.UseShellExecute = $false
    $psi.Environment['TMP'] = $psi.Environment['TEMP'] = $case.FullName
    $p = [Diagnostics.Process]::Start($psi)
    try {
        while (!$p.MainWindowHandle -and !$p.HasExited) { Start-Sleep -Milliseconds 20; $p.Refresh() }
        Start-Sleep -Seconds 30
        $p.Refresh()
        $cpu0 = $p.TotalProcessorTime.TotalSeconds
        $ws0 = $p.WorkingSet64 / 1MB
        $priv0 = $p.PrivateMemorySize64 / 1MB
        $h0 = $p.HandleCount
        $t0 = [Diagnostics.Stopwatch]::StartNew()
        Start-Sleep -Seconds 60
        $elapsed = $t0.Elapsed.TotalSeconds
        $p.Refresh()
        $cpu1 = $p.TotalProcessorTime.TotalSeconds
        $ws1 = $p.WorkingSet64 / 1MB
        $priv1 = $p.PrivateMemorySize64 / 1MB
        $h1 = $p.HandleCount
        $cpuPctTotal = (($cpu1 - $cpu0) / $elapsed) * 100.0
        $cpuPctNorm = $cpuPctTotal / [Environment]::ProcessorCount
        Write-Output ("IDLE_60S: CpuSec=" + [math]::Round($cpu1 - $cpu0, 4) +
            " CpuPct1Core=" + [math]::Round($cpuPctTotal, 3) +
            " CpuPctAllCores=" + [math]::Round($cpuPctNorm, 4) +
            " WS_Start=" + [math]::Round($ws0, 2) + " WS_End=" + [math]::Round($ws1, 2) +
            " Priv_Start=" + [math]::Round($priv0, 2) + " Priv_End=" + [math]::Round($priv1, 2) +
            " Handles_Start=$h0 Handles_End=$h1")
        [void]$p.CloseMainWindow()
        if (!$p.WaitForExit(10000)) { $p.Kill() }
    } finally {
        if (!$p.HasExited) { $p.Kill() }
        $p.Dispose()
        Remove-Item -Recurse -Force $case -ErrorAction SilentlyContinue
    }
}

# 3. Sync checkpoint I/O latency (write_all + flush + FlushFileBuffers) for 30B / 12KiB / 64KiB (1 warmup + 30 runs)
$syncScript = @'
import os, sys, time, tempfile, statistics
sizes = [("30B", 30), ("12KiB", 12288), ("64KiB", 65536)]
runs = int(sys.argv[1])
with tempfile.TemporaryDirectory(dir=sys.argv[2]) as d:
    p = os.path.join(d, "draft-a.txt")
    with open(p, "wb") as f:
        for label, sz in sizes:
            payload = ("1 " + str(sz) + "\n").encode() + (b"a" * sz)
            w_ms, fl_ms, fs_ms, tot_ms = [], [], [], []
            for i in range(runs + 1):
                t0 = time.perf_counter()
                f.seek(0)
                f.truncate(0)
                f.write(payload)
                t1 = time.perf_counter()
                f.flush()
                t2 = time.perf_counter()
                os.fsync(f.fileno())
                t3 = time.perf_counter()
                if i > 0:
                    w_ms.append((t1 - t0) * 1000.0)
                    fl_ms.append((t2 - t1) * 1000.0)
                    fs_ms.append((t3 - t2) * 1000.0)
                    tot_ms.append((t3 - t0) * 1000.0)
            def st(a):
                s = sorted(a)
                p95 = s[min(len(s)-1, int(-(-0.95*len(s)//1))-1)]
                return f"med={statistics.median(s):.3f} min={s[0]:.3f} max={s[-1]:.3f} p95={p95:.3f}"
            print(f"SYNC_{label}: total({st(tot_ms)}) write({st(w_ms)}) flush({st(fl_ms)}) fsync({st(fs_ms)})")
'@
$py = "$root/work/python-reference/Scripts/python.exe"
if (Test-Path -LiteralPath $py) {
    & $py -I -B -c $syncScript $WarmRuns $s8.FullName
}
