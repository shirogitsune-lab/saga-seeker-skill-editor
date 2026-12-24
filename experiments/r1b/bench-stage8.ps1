#Requires -Version 7.3
param(
    [string]$ExePath = '',
    [string]$ExpectedSha256 = '',
    [string]$OutputDir = '',
    [string]$Label = 'r1b',
    [int]$WarmRuns = 30,
    [int]$CloseRuns = 30,
    [int]$TimeoutMs = 15000,
    [switch]$SkipIdle,
    [switch]$SkipPythonSyncRef,
    [switch]$LoadFunctionsOnly
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

Add-Type -AssemblyName UIAutomationClient
if (-not ([System.Management.Automation.PSTypeName]'Stage8Probe').Type) {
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
    [DllImport("user32.dll")]
    public static extern bool PostMessage(IntPtr h, int m, int w, int l);
}
'@
}

function Get-Stage8Stats {
    param([double[]]$Values)
    $clean = @($Values | Where-Object { $null -ne $_ -and -not [double]::IsNaN($_) } | Sort-Object)
    $n = $clean.Count
    if ($n -eq 0) { return $null }
    $mid = [math]::Floor($n / 2)
    $median = if ($n % 2 -eq 1) { $clean[$mid] } else { ($clean[$mid - 1] + $clean[$mid]) / 2.0 }
    $p95Idx = [math]::Min($n - 1, [math]::Max(0, [int][math]::Ceiling(0.95 * $n) - 1))
    [pscustomobject]@{
        Count  = $n
        Median = [math]::Round($median, 3)
        Min    = [math]::Round($clean[0], 3)
        Max    = [math]::Round($clean[$n - 1], 3)
        P95    = [math]::Round($clean[$p95Idx], 3)
    }
}

function Select-ProfileEditControl {
    param([object[]]$EditControls)
    $matches = @($EditControls | Where-Object { $_.Name -eq '基本設定' })
    if ($matches.Count -ne 1) { return $null }
    return $matches[0]
}

function Convert-IoCountersResult {
    param(
        [bool]$Succeeded,
        [ulong]$WriteOps,
        [ulong]$WriteBytes
    )
    if (-not $Succeeded) {
        return [pscustomobject]@{ WriteIoOps = $null; WriteIoBytes = $null }
    }
    return [pscustomobject]@{ WriteIoOps = $WriteOps; WriteIoBytes = $WriteBytes }
}

function New-Stage8SampleRow {
    param(
        [string]$Series,
        [int]$Run,
        [bool]$Warmup,
        [bool]$Ok,
        [string]$FailureReason,
        [Nullable[double]]$WindowMs,
        [Nullable[double]]$ProfileEditMs,
        [Nullable[double]]$InputReflectedMs,
        [Nullable[double]]$UneditedCloseMs,
        [Nullable[double]]$WorkingSetMiB,
        [Nullable[double]]$PrivateMiB,
        [Nullable[int]]$Handles,
        [Nullable[uint64]]$WriteIoOps,
        [Nullable[uint64]]$WriteIoBytes,
        [Nullable[int]]$ResidualFiles,
        [Nullable[int64]]$ResidualBytes,
        [Nullable[int]]$ExitCode,
        [bool]$ForcedKill
    )
    [pscustomobject]@{
        Series           = $Series
        Run              = $Run
        Warmup           = $Warmup
        Ok               = $Ok
        FailureReason    = $FailureReason
        WindowMs         = $WindowMs
        ProfileEditMs    = $ProfileEditMs
        InputReflectedMs = $InputReflectedMs
        UneditedCloseMs  = $UneditedCloseMs
        WorkingSetMiB    = $WorkingSetMiB
        PrivateMiB       = $PrivateMiB
        Handles          = $Handles
        WriteIoOps       = $WriteIoOps
        WriteIoBytes     = $WriteIoBytes
        ResidualFiles    = $ResidualFiles
        ResidualBytes    = $ResidualBytes
        ExitCode         = $ExitCode
        ForcedKill       = $ForcedKill
    }
}

function Assert-VerifiedExe {
    param(
        [string]$Path,
        [string]$ExpectedHash
    )
    if ([string]::IsNullOrWhiteSpace($Path)) {
        throw 'ExePath is required'
    }
    if ([string]::IsNullOrWhiteSpace($ExpectedHash)) {
        throw 'ExpectedSha256 is required'
    }
    if ($ExpectedHash -notmatch '^[0-9A-Fa-f]{64}$') {
        throw "Invalid ExpectedSha256 format: $ExpectedHash"
    }
    if (!(Test-Path -LiteralPath $Path -PathType Leaf)) {
        throw "Target EXE not found: $Path"
    }
    $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash
    if ($actual -ine $ExpectedHash) {
        throw "Target EXE SHA-256 mismatch: expected=$ExpectedHash actual=$actual"
    }
    return [pscustomobject]@{
        Path   = (Resolve-Path -LiteralPath $Path).Path
        SHA256 = $actual
        Bytes  = (Get-Item -LiteralPath $Path).Length
    }
}

if ($LoadFunctionsOnly) { return }

$root = (Resolve-Path "$PSScriptRoot/../..").Path
$verified = Assert-VerifiedExe -Path $ExePath -ExpectedHash $ExpectedSha256
$exe = $verified.Path

$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$baseOut = if ([string]::IsNullOrWhiteSpace($OutputDir)) { "$root/work/r1b/stage8" } else { $OutputDir }
$runDir = New-Item -ItemType Directory -Force -Path (Join-Path $baseOut "$Label-$stamp-$([guid]::NewGuid().ToString('N').Substring(0,8))")
$csvPath = Join-Path $runDir.FullName 'samples.csv'

$exeHash = $verified.SHA256
$exeBytes = $verified.Bytes
$lockHash = (Get-FileHash -Algorithm SHA256 -LiteralPath "$root/experiments/gpui/Cargo.lock").Hash
Write-Output "RUN_DIR=$($runDir.FullName)"
Write-Output "LABEL=$Label EXE_SHA256=$exeHash EXE_BYTES=$exeBytes LOCK_SHA256=$lockHash"

$samples = [System.Collections.Generic.List[object]]::new()

# Series 1: Startup -> Profile Edit ('基本設定') identified -> synthetic input 'Z' reflected in draft checkpoint
for ($i = 0; $i -le $WarmRuns; $i++) {
    $isWarmup = ($i -eq 0)
    $case = New-Item -ItemType Directory -Force -Path (Join-Path $runDir.FullName "trial-input-$i")
    $psi = [Diagnostics.ProcessStartInfo]::new($exe)
    $psi.WorkingDirectory = $case.FullName
    $psi.UseShellExecute = $false
    $psi.Environment['TMP'] = $psi.Environment['TEMP'] = $case.FullName

    $winMs = $null; $profileMs = $null; $inputMs = $null
    $wsMiB = $null; $privMiB = $null; $handles = $null
    $writeIoOps = $null; $writeIoBytes = $null
    $resFiles = $null; $resBytes = $null
    $exitCode = $null; $forcedKill = $false; $ok = $false; $reason = ''

    $p = $null
    try {
        $sw = [Diagnostics.Stopwatch]::StartNew()
        $p = [Diagnostics.Process]::Start($psi)
        while (!$p.MainWindowHandle -and !$p.HasExited -and $sw.ElapsedMilliseconds -lt $TimeoutMs) {
            Start-Sleep -Milliseconds 10
            $p.Refresh()
        }
        if ($p.HasExited) {
            $exitCode = $p.ExitCode
            throw "exited_before_window:$exitCode"
        }
        if (!$p.MainWindowHandle) { throw 'timeout_window' }
        $winMs = [math]::Round($sw.Elapsed.TotalMilliseconds, 3)

        $profileEl = $null
        while (!$p.HasExited -and $sw.ElapsedMilliseconds -lt $TimeoutMs) {
            try {
                $el = [System.Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
                $edits = @($el.FindAll([System.Windows.Automation.TreeScope]::Descendants,
                    [System.Windows.Automation.PropertyCondition]::new(
                        [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
                        [System.Windows.Automation.ControlType]::Edit)))
                $wrapped = @($edits | ForEach-Object { [pscustomobject]@{ Name = $_.Current.Name; Element = $_ } })
                $picked = Select-ProfileEditControl -EditControls $wrapped
                if ($null -ne $picked) {
                    $profileEl = $picked.Element
                    $profileMs = [math]::Round($sw.Elapsed.TotalMilliseconds, 3)
                    break
                }
            } catch {}
            Start-Sleep -Milliseconds 15
            $p.Refresh()
        }
        if ($null -eq $profileEl) { throw 'timeout_profile_edit' }

        # Focus profile edit and send synthetic 'Z' (0x5A); verify reflection via draft checkpoint file
        $profileEl.SetFocus()
        Start-Sleep -Milliseconds 50
        if (![Stage8Probe]::PostMessage($p.MainWindowHandle, 0x0102, 0x5A, 1)) {
            throw 'post_message_failed'
        }
        $reflected = $false
        while (!$p.HasExited -and $sw.ElapsedMilliseconds -lt $TimeoutMs) {
            $drafts = @(Get-ChildItem -LiteralPath $case.FullName -Filter 'draft-*.txt' -Recurse -File -ErrorAction SilentlyContinue | Where-Object Length -gt 0)
            foreach ($d in $drafts) {
                try {
                    $fs = [IO.FileStream]::new($d.FullName, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
                    try {
                        $sr = [IO.StreamReader]::new($fs, [Text.UTF8Encoding]::new($false, $true))
                        $txt = $sr.ReadToEnd()
                    } finally {
                        $fs.Dispose()
                    }
                    if ($txt.Contains('Z')) {
                        $inputMs = [math]::Round($sw.Elapsed.TotalMilliseconds, 3)
                        $reflected = $true
                        break
                    }
                } catch {}
            }
            if ($reflected) { break }
            Start-Sleep -Milliseconds 15
            $p.Refresh()
        }
        if (!$reflected) { throw 'timeout_input_reflection' }

        $p.Refresh()
        $wsMiB = [math]::Round($p.WorkingSet64 / 1MB, 3)
        $privMiB = [math]::Round($p.PrivateMemorySize64 / 1MB, 3)
        $handles = $p.HandleCount
        $io = [Stage8Probe+IO_COUNTERS]::new()
        $ioOk = [Stage8Probe]::GetProcessIoCounters($p.Handle, [ref]$io)
        $ioRes = Convert-IoCountersResult -Succeeded $ioOk -WriteOps $io.WriteOperationCount -WriteBytes $io.WriteTransferCount
        $writeIoOps = $ioRes.WriteIoOps
        $writeIoBytes = $ioRes.WriteIoBytes

        # Safely terminate the disposable dirty trial process (separate from unedited close time)
        $p.Kill()
        $forcedKill = $true
        [void]$p.WaitForExit(5000)
        $exitCode = $p.ExitCode
        $ok = ($null -ne $winMs -and $null -ne $profileMs -and $null -ne $inputMs)
    } catch {
        $reason = $_.Exception.Message
        if ($null -ne $p -and !$p.HasExited) {
            try { $p.Kill(); $forcedKill = $true; [void]$p.WaitForExit(5000); $exitCode = $p.ExitCode } catch {}
        }
    } finally {
        if ($null -ne $p) { $p.Dispose() }
        $row = New-Stage8SampleRow -Series 'startup_input' -Run $i -Warmup $isWarmup -Ok $ok -FailureReason $reason `
            -WindowMs $winMs -ProfileEditMs $profileMs -InputReflectedMs $inputMs -UneditedCloseMs $null `
            -WorkingSetMiB $wsMiB -PrivateMiB $privMiB -Handles $handles `
            -WriteIoOps $writeIoOps -WriteIoBytes $writeIoBytes `
            -ResidualFiles $resFiles -ResidualBytes $resBytes -ExitCode $exitCode -ForcedKill $forcedKill
        $samples.Add($row)
        $row | Export-Csv -LiteralPath $csvPath -Append
        Remove-Item -Recurse -Force $case -ErrorAction SilentlyContinue
    }
}

# Series 2: Unedited clean close & residual files (1 warmup + CloseRuns, separate from dirty input series)
for ($i = 0; $i -le $CloseRuns; $i++) {
    $isWarmup = ($i -eq 0)
    $case = New-Item -ItemType Directory -Force -Path (Join-Path $runDir.FullName "trial-close-$i")
    $psi = [Diagnostics.ProcessStartInfo]::new($exe)
    $psi.WorkingDirectory = $case.FullName
    $psi.UseShellExecute = $false
    $psi.Environment['TMP'] = $psi.Environment['TEMP'] = $case.FullName
    $closeMs = $null; $resFiles = $null; $resBytes = $null
    $exitCode = $null; $forcedKill = $false; $ok = $false; $reason = ''
    $p = $null
    try {
        $sw = [Diagnostics.Stopwatch]::StartNew()
        $p = [Diagnostics.Process]::Start($psi)
        while (!$p.MainWindowHandle -and !$p.HasExited -and $sw.ElapsedMilliseconds -lt $TimeoutMs) {
            Start-Sleep -Milliseconds 10
            $p.Refresh()
        }
        if ($p.HasExited -or !$p.MainWindowHandle) { throw 'window_open_failed' }
        $readyForClose = $false
        while (!$p.HasExited -and $sw.ElapsedMilliseconds -lt $TimeoutMs) {
            try {
                $el = [System.Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
                $edits = @($el.FindAll([System.Windows.Automation.TreeScope]::Descendants,
                    [System.Windows.Automation.PropertyCondition]::new(
                        [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
                        [System.Windows.Automation.ControlType]::Edit)))
                $wrapped = @($edits | ForEach-Object { [pscustomobject]@{ Name = $_.Current.Name; Element = $_ } })
                if ($null -ne (Select-ProfileEditControl -EditControls $wrapped)) {
                    $readyForClose = $true
                    break
                }
            } catch {}
            Start-Sleep -Milliseconds 15
            $p.Refresh()
        }
        if (!$readyForClose) { throw 'timeout_close_ready' }
        $csw = [Diagnostics.Stopwatch]::StartNew()
        [void]$p.CloseMainWindow()
        if (!$p.WaitForExit($TimeoutMs)) { $p.Kill(); $forcedKill = $true; throw 'timeout_close' }
        $closeMs = [math]::Round($csw.Elapsed.TotalMilliseconds, 3)
        $exitCode = $p.ExitCode
        $residuals = @(Get-ChildItem -LiteralPath $case.FullName -Recurse -File)
        $resFiles = $residuals.Count
        $sum = ($residuals | Measure-Object -Property Length -Sum).Sum
        $resBytes = if ($null -eq $sum) { 0 } else { [int64]$sum }
        $ok = ($exitCode -eq 0 -and !$forcedKill)
        if (!$ok) { $reason = "nonzero_exit:$exitCode" }
    } catch {
        $reason = $_.Exception.Message
        if ($null -ne $p -and !$p.HasExited) {
            try { $p.Kill(); $forcedKill = $true; [void]$p.WaitForExit(5000); $exitCode = $p.ExitCode } catch {}
        }
    } finally {
        if ($null -ne $p) { $p.Dispose() }
        $row = New-Stage8SampleRow -Series 'unedited_close' -Run $i -Warmup $isWarmup -Ok $ok -FailureReason $reason `
            -WindowMs $null -ProfileEditMs $null -InputReflectedMs $null -UneditedCloseMs $closeMs `
            -WorkingSetMiB $null -PrivateMiB $null -Handles $null `
            -WriteIoOps $null -WriteIoBytes $null `
            -ResidualFiles $resFiles -ResidualBytes $resBytes -ExitCode $exitCode -ForcedKill $forcedKill
        $samples.Add($row)
        $row | Export-Csv -LiteralPath $csvPath -Append
        Remove-Item -Recurse -Force $case -ErrorAction SilentlyContinue
    }
}

$validInput = @($samples | Where-Object { $_.Series -eq 'startup_input' -and !$_.Warmup -and $_.Ok })
$failedInput = @($samples | Where-Object { $_.Series -eq 'startup_input' -and !$_.Warmup -and !$_.Ok })
Write-Output ("STARTUP_INPUT_SUMMARY: total=$WarmRuns ok=$($validInput.Count) failed=$($failedInput.Count)")
if ($validInput.Count -gt 0) {
    Write-Output ("WINDOW_MS=" + ((Get-Stage8Stats ($validInput.WindowMs)) | ConvertTo-Json -Compress))
    Write-Output ("PROFILE_EDIT_MS=" + ((Get-Stage8Stats ($validInput.ProfileEditMs)) | ConvertTo-Json -Compress))
    Write-Output ("INPUT_REFLECTED_MS=" + ((Get-Stage8Stats ($validInput.InputReflectedMs)) | ConvertTo-Json -Compress))
    Write-Output ("WS_MIB=" + ((Get-Stage8Stats ($validInput.WorkingSetMiB)) | ConvertTo-Json -Compress))
    Write-Output ("PRIV_MIB=" + ((Get-Stage8Stats ($validInput.PrivateMiB)) | ConvertTo-Json -Compress))
    Write-Output ("HANDLES=" + ((Get-Stage8Stats ($validInput.Handles)) | ConvertTo-Json -Compress))
    $ioOps = @($validInput | Where-Object { $null -ne $_.WriteIoOps } | ForEach-Object { [double]$_.WriteIoOps })
    $ioBytes = @($validInput | Where-Object { $null -ne $_.WriteIoBytes } | ForEach-Object { [double]$_.WriteIoBytes })
    if ($ioOps.Count -gt 0) {
        Write-Output ("WRITE_IO_OPS=" + ((Get-Stage8Stats $ioOps) | ConvertTo-Json -Compress))
        Write-Output ("WRITE_IO_BYTES=" + ((Get-Stage8Stats $ioBytes) | ConvertTo-Json -Compress))
    } else {
        Write-Output 'WRITE_IO_COUNTERS=MISSING'
    }
} else {
    Write-Output 'STARTUP_INPUT_STATS=NO_VALID_SAMPLES'
}

$validClose = @($samples | Where-Object { $_.Series -eq 'unedited_close' -and !$_.Warmup -and $_.Ok })
Write-Output ("UNEDITED_CLOSE_SUMMARY: total=$CloseRuns ok=$($validClose.Count)")
if ($validClose.Count -gt 0) {
    Write-Output ("UNEDITED_CLOSE_MS=" + ((Get-Stage8Stats ($validClose.UneditedCloseMs)) | ConvertTo-Json -Compress))
    Write-Output ("RESIDUAL_FILES=" + ($validClose[0].ResidualFiles) + " RESIDUAL_BYTES=" + ($validClose[0].ResidualBytes))
}

# Series 3: Idle CPU/Memory (30s settle + 60s sample) with strict timeout
if (!$SkipIdle) {
    $case = New-Item -ItemType Directory -Force -Path (Join-Path $runDir.FullName 'trial-idle')
    $psi = [Diagnostics.ProcessStartInfo]::new($exe)
    $psi.WorkingDirectory = $case.FullName
    $psi.UseShellExecute = $false
    $psi.Environment['TMP'] = $psi.Environment['TEMP'] = $case.FullName
    $p = [Diagnostics.Process]::Start($psi)
    try {
        $sw = [Diagnostics.Stopwatch]::StartNew()
        while (!$p.MainWindowHandle -and !$p.HasExited -and $sw.ElapsedMilliseconds -lt $TimeoutMs) {
            Start-Sleep -Milliseconds 20
            $p.Refresh()
        }
        if ($p.HasExited -or !$p.MainWindowHandle) { throw 'idle_window_timeout' }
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
        if (!$p.WaitForExit($TimeoutMs)) { $p.Kill() }
    } finally {
        if (!$p.HasExited) { $p.Kill() }
        $p.Dispose()
        Remove-Item -Recurse -Force $case -ErrorAction SilentlyContinue
    }
}

# Series 4: Python sync I/O reference measurement (distinct from Rust Run::checkpoint)
if (!$SkipPythonSyncRef) {
    $py = "$root/work/python-reference/Scripts/python.exe"
    if (!(Test-Path -LiteralPath $py)) {
        Write-Output 'PY_SYNC_IO_REF=SKIPPED_NO_PYTHON_REFERENCE'
    } else {
        $syncScript = @'
import os, sys, time, tempfile, statistics
sizes = [("30B", 30), ("12KiB", 12288), ("64KiB", 65536)]
runs = int(sys.argv[1])
with tempfile.TemporaryDirectory(dir=sys.argv[2]) as d:
    p = os.path.join(d, "draft-ref.txt")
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
            print(f"PY_SYNC_IO_REF_{label}: total({st(tot_ms)}) write({st(w_ms)}) flush({st(fl_ms)}) fsync({st(fs_ms)})")
'@
        & $py -I -B -c $syncScript $WarmRuns $runDir.FullName
    }
}
