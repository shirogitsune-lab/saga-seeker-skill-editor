#Requires -Version 7.3
param(
    [string]$ExePath = '',
    [string]$ExpectedSha256 = '',
    [string]$OutputDir = '',
    [string]$Label = 'r1b',
    [int]$WarmRuns = 30,
    [int]$CloseRuns = 30,
    [int]$TimeoutMs = 15000,
    [double]$FixedSampleTargetMs = 3000,
    [double]$FixedSampleToleranceMs = 250,
    [switch]$SkipIdle,
    [switch]$SkipPythonSyncRef,
    [switch]$LoadFunctionsOnly
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
. "$PSScriptRoot/stage8-lib.ps1"

if ($LoadFunctionsOnly) { return }

$root = (Resolve-Path "$PSScriptRoot/../..").Path
$verified = Assert-VerifiedExe -Path $ExePath -ExpectedHash $ExpectedSha256
$exe = $verified.Path
$expectedBody = 'Z' + (Get-Stage8InitialSample)

$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$baseOut = if ([string]::IsNullOrWhiteSpace($OutputDir)) { "$root/work/r1b/stage8" } else { $OutputDir }
$runDir = New-Item -ItemType Directory -Force -Path (Join-Path $baseOut "$Label-$stamp-$([guid]::NewGuid().ToString('N').Substring(0,8))")
$csvPath = Initialize-ExclusiveCsvFile -Path (Join-Path $runDir.FullName 'samples.csv')

$exeHash = $verified.SHA256
$exeBytes = $verified.Bytes
$lockHash = (Get-FileHash -Algorithm SHA256 -LiteralPath "$root/experiments/gpui/Cargo.lock").Hash
Write-Output "RUN_DIR=$($runDir.FullName)"
Write-Output "LABEL=$Label EXE_SHA256=$exeHash EXE_BYTES=$exeBytes LOCK_SHA256=$lockHash FIXED_TARGET_MS=$FixedSampleTargetMs TOLERANCE_MS=$FixedSampleToleranceMs"

$samples = [System.Collections.Generic.List[object]]::new()

for ($i = 0; $i -le $WarmRuns; $i++) {
    $isWarmup = ($i -eq 0)
    $case = New-Item -ItemType Directory -Force -Path (Join-Path $runDir.FullName "trial-input-$i")
    $psi = [Diagnostics.ProcessStartInfo]::new($exe)
    $psi.WorkingDirectory = $case.FullName
    $psi.UseShellExecute = $false
    $psi.Environment['TMP'] = $psi.Environment['TEMP'] = $case.FullName

    $winMs = $null; $profileMs = $null; $focusMs = $null; $postMs = $null; $inputMs = $null; $keyToDraftMs = $null
    $postSampleAtMs = $null; $postSinceInputMs = $null
    $wsMiB = $null; $privMiB = $null; $handles = $null
    $fixedAtMs = $null; $fixedDelayed = $null
    $fixedWsMiB = $null; $fixedPrivMiB = $null; $fixedHandles = $null
    $writeIoOps = $null; $writeIoBytes = $null; $ioErr = ''
    $uiaRetries = 0; $uiaLastErr = ''; $draftRetries = 0; $draftLastErr = ''
    $exitCode = $null; $forcedKill = $false; $ok = $false; $reason = ''; $termKind = 'error'

    $p = $null
    try {
        $sw = [Diagnostics.Stopwatch]::StartNew()
        $p = [Diagnostics.Process]::Start($psi)
        while (!$p.MainWindowHandle -and !$p.HasExited -and $sw.ElapsedMilliseconds -lt $TimeoutMs) {
            Start-Sleep -Milliseconds 10; $p.Refresh()
        }
        if ($p.HasExited) { $exitCode = $p.ExitCode; $termKind = 'abnormal_exit'; throw "exited_before_window:$exitCode" }
        if (!$p.MainWindowHandle) { $termKind = 'timeout'; throw 'timeout_window' }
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
            } catch {
                $uiaRetries++
                $uiaLastErr = $_.Exception.GetType().Name
            }
            Start-Sleep -Milliseconds 15; $p.Refresh()
        }
        if ($null -eq $profileEl) { $termKind = 'timeout'; throw 'timeout_profile_edit' }

        # Note (AUD-28): UIA SetFocus() latency is recorded separately as FocusDoneMs - ProfileEditMs.
        $profileEl.SetFocus()
        $focusMs = [math]::Round($sw.Elapsed.TotalMilliseconds, 3)
        # AUD-27: Pin caret to offset 0 (VK_HOME) with no selection before inserting 'Z'.
        [void][Stage8Probe]::PostMessage($p.MainWindowHandle, 0x0100, 0x24, 1)
        [void][Stage8Probe]::PostMessage($p.MainWindowHandle, 0x0101, 0x24, 1)
        Start-Sleep -Milliseconds 50
        if (![Stage8Probe]::PostMessage($p.MainWindowHandle, 0x0102, 0x5A, 1)) { throw 'post_message_failed' }
        $postMs = [math]::Round($sw.Elapsed.TotalMilliseconds, 3)

        $reflected = $false
        $sub = $null
        while (!$p.HasExited -and $sw.ElapsedMilliseconds -lt $TimeoutMs) {
            if ($null -eq $sub) {
                $sub = Get-ChildItem -LiteralPath $case.FullName -Directory -Filter 'r1b-*' -ErrorAction SilentlyContinue | Select-Object -First 1
            }
            if ($null -ne $sub) {
                foreach ($name in 'draft-a.txt', 'draft-b.txt') {
                    $fp = Join-Path $sub.FullName $name
                    if (Test-Path -LiteralPath $fp) {
                        try {
                            $chk = Read-DraftFileDirect -FilePath $fp -ExpectedRevision 1 -ExpectedBody $expectedBody
                            if ($chk.Status -eq 'Match') {
                                $inputMs = [math]::Round($sw.Elapsed.TotalMilliseconds, 3)
                                $keyToDraftMs = [math]::Round($inputMs - $postMs, 3)
                                $reflected = $true
                                break
                            } elseif (-not $chk.Retryable) {
                                $termKind = 'content_mismatch'
                                throw "draft_$($chk.Status):rev=$($chk.Revision):decl=$($chk.DeclaredBytes):actual=$($chk.ActualBytes)"
                            } else {
                                $draftRetries++
                                $draftLastErr = $chk.Status
                            }
                        } catch {
                            if ($_.Exception.Message -like 'draft_*') { throw }
                            $draftRetries++
                            $draftLastErr = $_.Exception.GetType().Name
                        }
                    }
                }
            }
            if ($reflected) { break }
            Start-Sleep -Milliseconds 10; $p.Refresh()
        }
        if (!$reflected) { $termKind = 'timeout'; throw 'timeout_input_reflection' }

        # Operation-immediate resource sample (AUD-28)
        $p.Refresh()
        $postSampleAtMs = [math]::Round($sw.Elapsed.TotalMilliseconds, 3)
        $postSinceInputMs = [math]::Round($postSampleAtMs - $inputMs, 3)
        $wsMiB = [math]::Round($p.WorkingSet64 / 1MB, 3)
        $privMiB = [math]::Round($p.PrivateMemorySize64 / 1MB, 3)
        $handles = $p.HandleCount
        $io = [Stage8Probe+IO_COUNTERS]::new()
        $ioOk = [Stage8Probe]::GetProcessIoCounters($p.Handle, [ref]$io)
        $ioErrCode = if ($ioOk) { 0 } else { [Runtime.InteropServices.Marshal]::GetLastWin32Error() }
        $ioRes = Convert-IoCountersResult -Succeeded $ioOk -WriteOps $io.WriteOperationCount -WriteBytes $io.WriteTransferCount -Win32Error $ioErrCode
        $writeIoOps = $ioRes.WriteIoOps; $writeIoBytes = $ioRes.WriteIoBytes; $ioErr = $ioRes.IoCounterError

        # Fixed-time resource sample aligned to FixedSampleTargetMs from process start (AUD-28)
        $remMs = [int][math]::Ceiling($FixedSampleTargetMs - $sw.Elapsed.TotalMilliseconds)
        if ($remMs -gt 0 -and !$p.HasExited) {
            Start-Sleep -Milliseconds $remMs
        }
        if (!$p.HasExited) {
            $p.Refresh()
            $fixedAtMs = [math]::Round($sw.Elapsed.TotalMilliseconds, 3)
            $fixedDelayed = ($fixedAtMs - $FixedSampleTargetMs) -gt $FixedSampleToleranceMs
            $fixedWsMiB = [math]::Round($p.WorkingSet64 / 1MB, 3)
            $fixedPrivMiB = [math]::Round($p.PrivateMemorySize64 / 1MB, 3)
            $fixedHandles = $p.HandleCount
        }

        $p.Kill(); $forcedKill = $true; [void]$p.WaitForExit(5000); $exitCode = $p.ExitCode
        $termKind = 'intentional_kill_after_input'
        $ok = ($null -ne $winMs -and $null -ne $profileMs -and $null -ne $inputMs)
    } catch {
        $reason = $_.Exception.Message
        if ($null -ne $p -and !$p.HasExited) {
            try { $p.Kill(); $forcedKill = $true; [void]$p.WaitForExit(5000); $exitCode = $p.ExitCode } catch {}
        }
    } finally {
        if ($null -ne $p) { $p.Dispose() }
        $row = New-Stage8SampleRow -Series 'startup_input' -Run $i -Warmup $isWarmup -Ok $ok -FailureReason $reason `
            -TerminationKind $termKind -WindowMs $winMs -ProfileEditMs $profileMs -FocusDoneMs $focusMs `
            -PostMsgMs $postMs -InputReflectedMs $inputMs -KeyToDraftMs $keyToDraftMs -UneditedCloseMs $null `
            -PostInputSampleAtMs $postSampleAtMs -PostInputSinceInputMs $postSinceInputMs `
            -WorkingSetMiB $wsMiB -PrivateMiB $privMiB -Handles $handles `
            -FixedSampleTargetMs $FixedSampleTargetMs -FixedSampleAtMs $fixedAtMs -FixedSampleDelayed $fixedDelayed `
            -FixedWorkingSetMiB $fixedWsMiB -FixedPrivateMiB $fixedPrivMiB -FixedHandles $fixedHandles `
            -WriteIoOps $writeIoOps -WriteIoBytes $writeIoBytes -IoCounterError $ioErr `
            -UiaRetries $uiaRetries -UiaLastError $uiaLastErr -DraftRetries $draftRetries -DraftLastError $draftLastErr `
            -ResidualFiles $null -ResidualBytes $null -ExitCode $exitCode -ForcedKill $forcedKill
        $samples.Add($row)
        $row | Export-Csv -LiteralPath $csvPath -Append
        Remove-Item -Recurse -Force $case -ErrorAction SilentlyContinue
    }
}

for ($i = 0; $i -le $CloseRuns; $i++) {
    $isWarmup = ($i -eq 0)
    $case = New-Item -ItemType Directory -Force -Path (Join-Path $runDir.FullName "trial-close-$i")
    $psi = [Diagnostics.ProcessStartInfo]::new($exe)
    $psi.WorkingDirectory = $case.FullName
    $psi.UseShellExecute = $false
    $psi.Environment['TMP'] = $psi.Environment['TEMP'] = $case.FullName
    $closeMs = $null; $resFiles = $null; $resBytes = $null
    $uiaRetries = 0; $uiaLastErr = ''
    $exitCode = $null; $forcedKill = $false; $ok = $false; $reason = ''; $termKind = 'error'
    $p = $null
    try {
        $sw = [Diagnostics.Stopwatch]::StartNew()
        $p = [Diagnostics.Process]::Start($psi)
        while (!$p.MainWindowHandle -and !$p.HasExited -and $sw.ElapsedMilliseconds -lt $TimeoutMs) {
            Start-Sleep -Milliseconds 10; $p.Refresh()
        }
        if ($p.HasExited -or !$p.MainWindowHandle) { $termKind = 'abnormal_exit'; throw 'window_open_failed' }
        $readyForClose = $false
        while (!$p.HasExited -and $sw.ElapsedMilliseconds -lt $TimeoutMs) {
            try {
                $el = [System.Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
                $edits = @($el.FindAll([System.Windows.Automation.TreeScope]::Descendants,
                    [System.Windows.Automation.PropertyCondition]::new(
                        [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
                        [System.Windows.Automation.ControlType]::Edit)))
                $wrapped = @($edits | ForEach-Object { [pscustomobject]@{ Name = $_.Current.Name; Element = $_ } })
                if ($null -ne (Select-ProfileEditControl -EditControls $wrapped)) { $readyForClose = $true; break }
            } catch {
                $uiaRetries++
                $uiaLastErr = $_.Exception.GetType().Name
            }
            Start-Sleep -Milliseconds 15; $p.Refresh()
        }
        if (!$readyForClose) { $termKind = 'timeout'; throw 'timeout_close_ready' }
        $csw = [Diagnostics.Stopwatch]::StartNew()
        [void]$p.CloseMainWindow()
        if (!$p.WaitForExit($TimeoutMs)) { $p.Kill(); $forcedKill = $true; $termKind = 'timeout'; throw 'timeout_close' }
        $closeMs = [math]::Round($csw.Elapsed.TotalMilliseconds, 3)
        $exitCode = $p.ExitCode
        $residuals = @(Get-ChildItem -LiteralPath $case.FullName -Recurse -File)
        $resFiles = $residuals.Count
        $sum = ($residuals | Measure-Object -Property Length -Sum).Sum
        $resBytes = if ($null -eq $sum) { 0 } else { [int64]$sum }
        $ok = ($exitCode -eq 0 -and !$forcedKill)
        $termKind = if ($ok) { 'clean_exit' } else { 'abnormal_exit' }
        if (!$ok) { $reason = "nonzero_exit:$exitCode" }
    } catch {
        $reason = $_.Exception.Message
        if ($null -ne $p -and !$p.HasExited) {
            try { $p.Kill(); $forcedKill = $true; [void]$p.WaitForExit(5000); $exitCode = $p.ExitCode } catch {}
        }
    } finally {
        if ($null -ne $p) { $p.Dispose() }
        $row = New-Stage8SampleRow -Series 'unedited_close' -Run $i -Warmup $isWarmup -Ok $ok -FailureReason $reason `
            -TerminationKind $termKind -WindowMs $null -ProfileEditMs $null -FocusDoneMs $null `
            -PostMsgMs $null -InputReflectedMs $null -KeyToDraftMs $null -UneditedCloseMs $closeMs `
            -PostInputSampleAtMs $null -PostInputSinceInputMs $null `
            -WorkingSetMiB $null -PrivateMiB $null -Handles $null `
            -FixedSampleTargetMs $null -FixedSampleAtMs $null -FixedSampleDelayed $null `
            -FixedWorkingSetMiB $null -FixedPrivateMiB $null -FixedHandles $null `
            -WriteIoOps $null -WriteIoBytes $null -IoCounterError '' `
            -UiaRetries $uiaRetries -UiaLastError $uiaLastErr -DraftRetries 0 -DraftLastError '' `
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
    Write-Output ("FOCUS_DONE_MS=" + ((Get-Stage8Stats ($validInput.FocusDoneMs)) | ConvertTo-Json -Compress))
    Write-Output ("INPUT_REFLECTED_MS=" + ((Get-Stage8Stats ($validInput.InputReflectedMs)) | ConvertTo-Json -Compress))
    Write-Output ("KEY_TO_DRAFT_MS=" + ((Get-Stage8Stats ($validInput.KeyToDraftMs)) | ConvertTo-Json -Compress))
    Write-Output ("WS_MIB=" + ((Get-Stage8Stats ($validInput.WorkingSetMiB)) | ConvertTo-Json -Compress))
    Write-Output ("PRIV_MIB=" + ((Get-Stage8Stats ($validInput.PrivateMiB)) | ConvertTo-Json -Compress))
    Write-Output ("HANDLES=" + ((Get-Stage8Stats ($validInput.Handles)) | ConvertTo-Json -Compress))
    $delayedCnt = @($validInput | Where-Object { $_.FixedSampleDelayed -eq $true }).Count
    Write-Output ("FIXED_WS_MIB=" + ((Get-Stage8Stats ($validInput.FixedWorkingSetMiB)) | ConvertTo-Json -Compress) + " DELAYED=$delayedCnt")
    Write-Output ("FIXED_PRIV_MIB=" + ((Get-Stage8Stats ($validInput.FixedPrivateMiB)) | ConvertTo-Json -Compress))
    Write-Output ("FIXED_HANDLES=" + ((Get-Stage8Stats ($validInput.FixedHandles)) | ConvertTo-Json -Compress))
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
    $resSum = Summarize-ResidualSamples -Rows $validClose
    Write-Output ("RESIDUAL_SUMMARY=" + ($resSum | ConvertTo-Json -Compress))
}

if (!$SkipIdle) {
    $case = New-Item -ItemType Directory -Force -Path (Join-Path $runDir.FullName 'trial-idle')
    $psi = [Diagnostics.ProcessStartInfo]::new($exe)
    $psi.WorkingDirectory = $case.FullName
    $psi.UseShellExecute = $false
    $psi.Environment['TMP'] = $psi.Environment['TEMP'] = $case.FullName
    $p = [Diagnostics.Process]::Start($psi)
    $idleExit = $null; $idleKilled = $false
    try {
        $sw = [Diagnostics.Stopwatch]::StartNew()
        while (!$p.MainWindowHandle -and !$p.HasExited -and $sw.ElapsedMilliseconds -lt $TimeoutMs) {
            Start-Sleep -Milliseconds 20; $p.Refresh()
        }
        if ($p.HasExited -or !$p.MainWindowHandle) { throw 'idle_window_timeout' }
        Start-Sleep -Seconds 30
        $p.Refresh()
        $cpu0 = $p.TotalProcessorTime.TotalSeconds
        $ws0 = $p.WorkingSet64 / 1MB; $priv0 = $p.PrivateMemorySize64 / 1MB; $h0 = $p.HandleCount
        $t0 = [Diagnostics.Stopwatch]::StartNew()
        Start-Sleep -Seconds 60
        $elapsed = $t0.Elapsed.TotalSeconds
        $p.Refresh()
        $cpu1 = $p.TotalProcessorTime.TotalSeconds
        $ws1 = $p.WorkingSet64 / 1MB; $priv1 = $p.PrivateMemorySize64 / 1MB; $h1 = $p.HandleCount
        $cpuPctTotal = (($cpu1 - $cpu0) / $elapsed) * 100.0
        $cpuPctNorm = $cpuPctTotal / [Environment]::ProcessorCount
        [void]$p.CloseMainWindow()
        if (!$p.WaitForExit($TimeoutMs)) { $p.Kill(); $idleKilled = $true; [void]$p.WaitForExit(5000) }
        $idleExit = $p.ExitCode
        Write-Output ("IDLE_60S: CpuSec=" + [math]::Round($cpu1 - $cpu0, 4) +
            " CpuPct1Core=" + [math]::Round($cpuPctTotal, 3) +
            " CpuPctAllCores=" + [math]::Round($cpuPctNorm, 4) +
            " LogicalCores=" + [Environment]::ProcessorCount +
            " WS_Start=" + [math]::Round($ws0, 2) + " WS_End=" + [math]::Round($ws1, 2) +
            " Priv_Start=" + [math]::Round($priv0, 2) + " Priv_End=" + [math]::Round($priv1, 2) +
            " Handles_Start=$h0 Handles_End=$h1 ExitCode=$idleExit ForcedKill=$idleKilled")
    } finally {
        if (!$p.HasExited) { $p.Kill() }
        $p.Dispose()
        Remove-Item -Recurse -Force $case -ErrorAction SilentlyContinue
    }
}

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
