#Requires -Version 7.3
param(
    [Parameter(Mandatory)][string]$BeforeExe,
    [Parameter(Mandatory)][string]$BeforeSha256,
    [Parameter(Mandatory)][string]$AfterExe,
    [Parameter(Mandatory)][string]$AfterSha256,
    [string]$BeforeLabel = 'before',
    [string]$AfterLabel = 'after',
    [string]$OutputCsv = '',
    [int]$Runs = 30,
    [int]$TimeoutMs = 15000,
    [double]$FixedSampleTargetMs = 3000,
    [double]$FixedSampleToleranceMs = 250
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
. "$PSScriptRoot/stage8-lib.ps1"

$before = Assert-VerifiedExe -Path $BeforeExe -ExpectedHash $BeforeSha256
$after = Assert-VerifiedExe -Path $AfterExe -ExpectedHash $AfterSha256
$expectedBody = 'Z' + (Get-Stage8InitialSample)

$root = (Resolve-Path "$PSScriptRoot/../..").Path
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$runDir = New-Item -ItemType Directory -Force -Path "$root/work/r1b/stage8/compare-$stamp-$([guid]::NewGuid().ToString('N').Substring(0,8))"
$targetCsv = if ([string]::IsNullOrWhiteSpace($OutputCsv)) { Join-Path $runDir.FullName 'alternating-samples.csv' } else { $OutputCsv }
# AUD-22: Never delete or overwrite an existing CSV; reserve atomically before launching any EXE.
$csvPath = Initialize-ExclusiveCsvFile -Path $targetCsv

Write-Output "BEFORE($BeforeLabel)=$($before.SHA256) BYTES=$($before.Bytes)"
Write-Output "AFTER($AfterLabel)=$($after.SHA256) BYTES=$($after.Bytes)"
Write-Output "CSV_PATH=$csvPath TIMEOUT_MS=$TimeoutMs FIXED_TARGET_MS=$FixedSampleTargetMs TOLERANCE_MS=$FixedSampleToleranceMs"

function Invoke-OneStartupInput {
    param([string]$Variant, [string]$Exe, [int]$RunIdx, [bool]$Warmup)
    $case = New-Item -ItemType Directory -Force -Path (Join-Path $runDir.FullName "in-$Variant-$RunIdx")
    $psi = [Diagnostics.ProcessStartInfo]::new($Exe)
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
        Remove-Item -Recurse -Force $case -ErrorAction SilentlyContinue
    }
    return (New-Stage8SampleRow -Series "${Variant}_startup_input" -Run $RunIdx -Warmup $Warmup -Ok $ok -FailureReason $reason `
        -TerminationKind $termKind -WindowMs $winMs -ProfileEditMs $profileMs -FocusDoneMs $focusMs `
        -PostMsgMs $postMs -InputReflectedMs $inputMs -KeyToDraftMs $keyToDraftMs -UneditedCloseMs $null `
        -PostInputSampleAtMs $postSampleAtMs -PostInputSinceInputMs $postSinceInputMs `
        -WorkingSetMiB $wsMiB -PrivateMiB $privMiB -Handles $handles `
        -FixedSampleTargetMs $FixedSampleTargetMs -FixedSampleAtMs $fixedAtMs -FixedSampleDelayed $fixedDelayed `
        -FixedWorkingSetMiB $fixedWsMiB -FixedPrivateMiB $fixedPrivMiB -FixedHandles $fixedHandles `
        -WriteIoOps $writeIoOps -WriteIoBytes $writeIoBytes -IoCounterError $ioErr `
        -UiaRetries $uiaRetries -UiaLastError $uiaLastErr -DraftRetries $draftRetries -DraftLastError $draftLastErr `
        -ResidualFiles $null -ResidualBytes $null -ExitCode $exitCode -ForcedKill $forcedKill)
}

function Invoke-OneUneditedClose {
    param([string]$Variant, [string]$Exe, [int]$RunIdx, [bool]$Warmup)
    $case = New-Item -ItemType Directory -Force -Path (Join-Path $runDir.FullName "cl-$Variant-$RunIdx")
    $psi = [Diagnostics.ProcessStartInfo]::new($Exe)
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
        $ready = $false
        while (!$p.HasExited -and $sw.ElapsedMilliseconds -lt $TimeoutMs) {
            try {
                $el = [System.Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
                $edits = @($el.FindAll([System.Windows.Automation.TreeScope]::Descendants,
                    [System.Windows.Automation.PropertyCondition]::new(
                        [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
                        [System.Windows.Automation.ControlType]::Edit)))
                $wrapped = @($edits | ForEach-Object { [pscustomobject]@{ Name = $_.Current.Name; Element = $_ } })
                if ($null -ne (Select-ProfileEditControl -EditControls $wrapped)) { $ready = $true; break }
            } catch {
                $uiaRetries++
                $uiaLastErr = $_.Exception.GetType().Name
            }
            Start-Sleep -Milliseconds 15; $p.Refresh()
        }
        if (!$ready) { $termKind = 'timeout'; throw 'timeout_close_ready' }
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
        Remove-Item -Recurse -Force $case -ErrorAction SilentlyContinue
    }
    return (New-Stage8SampleRow -Series "${Variant}_unedited_close" -Run $RunIdx -Warmup $Warmup -Ok $ok -FailureReason $reason `
        -TerminationKind $termKind -WindowMs $null -ProfileEditMs $null -FocusDoneMs $null `
        -PostMsgMs $null -InputReflectedMs $null -KeyToDraftMs $null -UneditedCloseMs $closeMs `
        -PostInputSampleAtMs $null -PostInputSinceInputMs $null `
        -WorkingSetMiB $null -PrivateMiB $null -Handles $null `
        -FixedSampleTargetMs $null -FixedSampleAtMs $null -FixedSampleDelayed $null `
        -FixedWorkingSetMiB $null -FixedPrivateMiB $null -FixedHandles $null `
        -WriteIoOps $null -WriteIoBytes $null -IoCounterError '' `
        -UiaRetries $uiaRetries -UiaLastError $uiaLastErr -DraftRetries 0 -DraftLastError '' `
        -ResidualFiles $resFiles -ResidualBytes $resBytes -ExitCode $exitCode -ForcedKill $forcedKill)
}

$all = [System.Collections.Generic.List[object]]::new()
for ($i = 0; $i -le $Runs; $i++) {
    $w = ($i -eq 0)
    foreach ($pair in @(@{V=$BeforeLabel; E=$before.Path}, @{V=$AfterLabel; E=$after.Path})) {
        $r = Invoke-OneStartupInput -Variant $pair.V -Exe $pair.E -RunIdx $i -Warmup $w
        $all.Add($r); $r | Export-Csv -LiteralPath $csvPath -Append
    }
}
for ($i = 0; $i -le $Runs; $i++) {
    $w = ($i -eq 0)
    foreach ($pair in @(@{V=$BeforeLabel; E=$before.Path}, @{V=$AfterLabel; E=$after.Path})) {
        $r = Invoke-OneUneditedClose -Variant $pair.V -Exe $pair.E -RunIdx $i -Warmup $w
        $all.Add($r); $r | Export-Csv -LiteralPath $csvPath -Append
    }
}

foreach ($v in $BeforeLabel, $AfterLabel) {
    $inOk = @($all | Where-Object { $_.Series -eq "${v}_startup_input" -and !$_.Warmup -and $_.Ok })
    $clOk = @($all | Where-Object { $_.Series -eq "${v}_unedited_close" -and !$_.Warmup -and $_.Ok })
    Write-Output "=== $v : startup_input=$($inOk.Count)/$Runs unedited_close=$($clOk.Count)/$Runs ==="
    if ($inOk.Count -gt 0) {
        Write-Output ("  WINDOW_MS=" + ((Get-Stage8Stats ($inOk.WindowMs)) | ConvertTo-Json -Compress))
        Write-Output ("  PROFILE_EDIT_MS=" + ((Get-Stage8Stats ($inOk.ProfileEditMs)) | ConvertTo-Json -Compress))
        Write-Output ("  FOCUS_DONE_MS=" + ((Get-Stage8Stats ($inOk.FocusDoneMs)) | ConvertTo-Json -Compress))
        Write-Output ("  INPUT_REFLECTED_MS=" + ((Get-Stage8Stats ($inOk.InputReflectedMs)) | ConvertTo-Json -Compress))
        Write-Output ("  KEY_TO_DRAFT_MS=" + ((Get-Stage8Stats ($inOk.KeyToDraftMs)) | ConvertTo-Json -Compress))
        Write-Output ("  WS_MIB=" + ((Get-Stage8Stats ($inOk.WorkingSetMiB)) | ConvertTo-Json -Compress))
        Write-Output ("  PRIV_MIB=" + ((Get-Stage8Stats ($inOk.PrivateMiB)) | ConvertTo-Json -Compress))
        Write-Output ("  HANDLES=" + ((Get-Stage8Stats ($inOk.Handles)) | ConvertTo-Json -Compress))
        $delayedCnt = @($inOk | Where-Object { $_.FixedSampleDelayed -eq $true }).Count
        Write-Output ("  FIXED_WS_MIB=" + ((Get-Stage8Stats ($inOk.FixedWorkingSetMiB)) | ConvertTo-Json -Compress) + " DELAYED=$delayedCnt")
        Write-Output ("  FIXED_PRIV_MIB=" + ((Get-Stage8Stats ($inOk.FixedPrivateMiB)) | ConvertTo-Json -Compress))
        Write-Output ("  FIXED_HANDLES=" + ((Get-Stage8Stats ($inOk.FixedHandles)) | ConvertTo-Json -Compress))
        $ioOps = @($inOk | Where-Object { $null -ne $_.WriteIoOps } | ForEach-Object { [double]$_.WriteIoOps })
        $ioBytes = @($inOk | Where-Object { $null -ne $_.WriteIoBytes } | ForEach-Object { [double]$_.WriteIoBytes })
        Write-Output ("  WRITE_IO_OPS=" + ((Get-Stage8Stats $ioOps) | ConvertTo-Json -Compress))
        Write-Output ("  WRITE_IO_BYTES=" + ((Get-Stage8Stats $ioBytes) | ConvertTo-Json -Compress))
    }
    if ($clOk.Count -gt 0) {
        Write-Output ("  UNEDITED_CLOSE_MS=" + ((Get-Stage8Stats ($clOk.UneditedCloseMs)) | ConvertTo-Json -Compress))
        Write-Output ("  RESIDUAL_SUMMARY=" + ((Summarize-ResidualSamples -Rows $clOk) | ConvertTo-Json -Compress))
    }
}
