#Requires -Version 7.3
<#
.SYNOPSIS
    Reusable AUD-20 / AUD-30 extended performance benchmark for R1-B Version D.
.DESCRIPTION
    Verifies the target EXE SHA-256 and atomically creates a new anonymized CSV
    (refusing to overwrite any existing file) before launching any process.
    Runs two isolated synthetic sessions against the verified EXE:
      Session 1 (Idle):
        - t=3s fixed snapshot + 30s settle snapshot
        - 60s idle CPU (1-core & all-logical-cores) and 60 individual 1s GPU samples
          (\GPU Engine(pid_<PID>_*)\Utilization Percentage), all 60 recorded in CSV
      Session 2 (Interactive workload):
        - Long-text paste (13,091 B, 120 lines synthetic Japanese with LF, combining
          marks, surrogate pair, emoji) via Ctrl+A -> Ctrl+V, verified byte-exact
          against draft-{a,b}.txt at revision 1 (AUD-32 Test-DraftRecordBytes)
        - Undo (Ctrl+Z) back to initial SAMPLE, verified byte-exact at revision 2
        - Edit ('Z' at offset 0, verified at revision 3) + Save As ('別名で保存…')
          to temp dir edited.html via native #32770 dialog; verifies original.html
          SHA-256 unchanged, edited.html created & non-empty, and records post-save
          timestamp, WorkingSetMiB, PrivateMiB, and Handles
        - 100-iteration loop (explicit loop_100_start and loop_100_end timestamps
          matching the CSV): each iteration performs:
            1) Profile edit ('基本設定'): insert 'a'..'z' at offset 0 (verified byte-exact
               at rev N) + Backspace (verified byte-exact at rev N+1)
            2) Search filter ('場所を検索'): type 'a' + Backspace (UI filter cycle)
            3) Sort ('下へ' / '上へ' button click pair on places list, alternating order)
            4) Main-window character preview image remains continuously rendered
               (compare window is NOT opened/closed inside the 100-iteration loop)
        - 30s post-loop re-idle snapshot + clean exit
#>
param(
    [string]$ExePath = '',
    [string]$ExpectedSha256 = '',
    [string]$OutputCsv = '',
    [int]$SettleSec = 30,
    [int]$IdleSec = 60,
    [int]$LoopIterations = 100,
    [int]$PostLoopIdleSec = 30,
    [int]$TimeoutMs = 15000
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
. "$PSScriptRoot/stage8-lib.ps1"

Add-Type -AssemblyName System.Windows.Forms
if (-not ([System.Management.Automation.PSTypeName]'Aud20Probe').Type) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Aud20Probe {
    public struct Point { public int x, y; }
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool ScreenToClient(IntPtr h, ref Point p);
    [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetLastActivePopup(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, int op);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, int m, int w, int l);
}
'@
}

$verified = Assert-VerifiedExe -Path $ExePath -ExpectedHash $ExpectedSha256
$exe = $verified.Path
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$runDir = New-Item -ItemType Directory -Force -Path "$root/work/r1b/stage8/aud20-$stamp-$([guid]::NewGuid().ToString('N').Substring(0,8))"
$targetCsv = if ([string]::IsNullOrWhiteSpace($OutputCsv)) { Join-Path $runDir.FullName 'aud20-extended.csv' } else { $OutputCsv }
$csvPath = Initialize-ExclusiveCsvFile -Path $targetCsv

$utf8 = [Text.UTF8Encoding]::new($false, $true)
$initialSample = Get-Stage8InitialSample
$expectedOriginalSha256 = 'CA06854F49EEB6A03E4D8FBDFA1EDD079283A3EF984C2619F4A09372B331F9A0'

function New-Aud20LongText {
    $lines = [System.Collections.Generic.List[string]]::new()
    for ($n = 1; $n -le 120; $n++) {
        $lines.Add(("{0:D3} 合成プロフィール長文テスト：日本語・かな・ｶﾅ・か$([char]0x3099)・$([char]::ConvertFromUtf32(0x20BB7))・$([char]::ConvertFromUtf32(0x1F642))・行" -f $n))
    }
    $text = $lines -join "`n"
    $len = $utf8.GetByteCount($text)
    if ($len -lt 13091) {
        $text += ('a' * (13091 - $len))
    } elseif ($len -gt 13091) {
        throw "Synthetic long text exceeded 13091 bytes: $len"
    }
    if ($utf8.GetByteCount($text) -ne 13091) { throw "Long text byte length mismatch" }
    return $text
}

$rows = [System.Collections.Generic.List[object]]::new()
function Add-Aud20Row {
    param(
        [string]$Phase,
        [int]$Step,
        [bool]$Ok,
        [Nullable[double]]$ElapsedMs,
        [Nullable[double]]$DurationMs,
        [Nullable[double]]$WorkingSetMiB,
        [Nullable[double]]$PrivateMiB,
        [Nullable[int]]$Handles,
        [Nullable[double]]$CpuPct1Core = $null,
        [Nullable[double]]$CpuPctAllCores = $null,
        [Nullable[double]]$GpuPct = $null,
        [string]$Note = ''
    )
    $row = [pscustomobject]@{
        Phase          = $Phase
        Step           = $Step
        Ok             = $Ok
        ElapsedMs      = $ElapsedMs
        DurationMs     = $DurationMs
        WorkingSetMiB  = $WorkingSetMiB
        PrivateMiB     = $PrivateMiB
        Handles        = $Handles
        CpuPct1Core    = $CpuPct1Core
        CpuPctAllCores = $CpuPctAllCores
        GpuPct         = $GpuPct
        Note           = $Note
    }
    $rows.Add($row)
    $row | Export-Csv -LiteralPath $csvPath -Append
}

function Start-R1bSession {
    param([string]$CaseDir)
    $psi = [Diagnostics.ProcessStartInfo]::new($exe)
    $psi.WorkingDirectory = $CaseDir
    $psi.UseShellExecute = $false
    $psi.Environment['TMP'] = $psi.Environment['TEMP'] = $CaseDir
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $p = [Diagnostics.Process]::Start($psi)
    while (!$p.MainWindowHandle -and !$p.HasExited -and $sw.ElapsedMilliseconds -lt $TimeoutMs) {
        Start-Sleep -Milliseconds 10; $p.Refresh()
    }
    if ($p.HasExited -or !$p.MainWindowHandle) { throw "Failed to open main window (exited=$($p.HasExited))" }
    $profileEl = $null
    $searchEl = $null
    while (!$p.HasExited -and $sw.ElapsedMilliseconds -lt $TimeoutMs) {
        try {
            $el = [System.Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
            $edits = @($el.FindAll([System.Windows.Automation.TreeScope]::Descendants,
                [System.Windows.Automation.PropertyCondition]::new(
                    [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
                    [System.Windows.Automation.ControlType]::Edit)))
            $wrapped = @($edits | ForEach-Object { [pscustomobject]@{ Name = $_.Current.Name; Element = $_ } })
            $picked = Select-ProfileEditControl -EditControls $wrapped
            $sPicked = @($wrapped | Where-Object { $_.Name -eq '場所を検索' })
            if ($null -ne $picked -and $sPicked.Count -eq 1) {
                $profileEl = $picked.Element
                $searchEl = $sPicked[0].Element
                break
            }
        } catch {}
        Start-Sleep -Milliseconds 15; $p.Refresh()
    }
    if ($null -eq $profileEl) { throw 'Timed out waiting for profile/search controls' }
    $sub = $null
    $dl = [Diagnostics.Stopwatch]::StartNew()
    while ($null -eq $sub -and $dl.ElapsedMilliseconds -lt $TimeoutMs) {
        $sub = Get-ChildItem -LiteralPath $CaseDir -Directory -Filter "r1b-$($p.Id)-*" -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($null -eq $sub) { Start-Sleep -Milliseconds 15 }
    }
    if ($null -eq $sub) { throw 'Timed out waiting for r1b session directory' }
    return [pscustomobject]@{
        Process   = $p
        Stopwatch = $sw
        ProfileEl = $profileEl
        SearchEl  = $searchEl
        SubDir    = $sub.FullName
        SubName   = $sub.Name
    }
}

function Wait-DraftMatch {
    param(
        [string]$SubDir,
        [uint64]$ExpectedRevision,
        [string]$ExpectedBody,
        [Diagnostics.Process]$Process,
        [int]$DeadlineMs = 10000
    )
    $w = [Diagnostics.Stopwatch]::StartNew()
    $lastStatus = 'None'
    while (!$Process.HasExited -and $w.ElapsedMilliseconds -lt $DeadlineMs) {
        foreach ($name in 'draft-a.txt', 'draft-b.txt') {
            $fp = Join-Path $SubDir $name
            if (Test-Path -LiteralPath $fp) {
                try {
                    $chk = Read-DraftFileDirect -FilePath $fp -ExpectedRevision $ExpectedRevision -ExpectedBody $ExpectedBody
                    if ($chk.Status -eq 'Match') {
                        return $chk
                    } elseif (-not $chk.Retryable) {
                        throw "draft_$($chk.Status):rev=$($chk.Revision):decl=$($chk.DeclaredBytes):actual=$($chk.ActualBytes)"
                    } else {
                        $lastStatus = $chk.Status
                    }
                } catch {
                    if ($_.Exception.Message -like 'draft_*') { throw }
                    $lastStatus = $_.Exception.GetType().Name
                }
            }
        }
        Start-Sleep -Milliseconds 5
        $Process.Refresh()
    }
    throw "timeout_draft_rev_${ExpectedRevision}:last=$lastStatus"
}

function Invoke-UiClickByName {
    param(
        [IntPtr]$Hwnd,
        [Diagnostics.Process]$Process,
        [string]$Name,
        [int]$Index = 0
    )
    $w = [System.Windows.Automation.AutomationElement]::FromHandle($Hwnd)
    $all = $w.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    $matches = @($all | Where-Object { $_.Current.Name -eq $Name -and $_.Current.IsEnabled })
    if ($matches.Count -le $Index) { throw "Enabled control '$Name' (index $Index) not found (found $($matches.Count))" }
    $r = $matches[$Index].Current.BoundingRectangle
    $pt = [Aud20Probe+Point]::new()
    $pt.x = [int]($r.X + $r.Width / 2)
    $pt.y = [int]($r.Y + $r.Height / 2)
    if (![Aud20Probe]::ScreenToClient($Hwnd, [ref]$pt)) { throw "ScreenToClient failed for '$Name'" }
    $pos = $pt.x + 65536 * $pt.y
    foreach ($msg in 0x200, 0x201, 0x202) {
        if ($Process.HasExited -or ![Aud20Probe]::PostMessage($Hwnd, $msg, [int]($msg -eq 0x201), $pos)) {
            throw "Mouse message 0x$($msg.ToString('X')) failed for '$Name'"
        }
        Start-Sleep -Milliseconds 15
    }
}

Write-Output "EXE_SHA256=$($verified.SHA256) EXE_BYTES=$($verified.Bytes) CSV_PATH=$csvPath"

# ============================================================================
# SESSION 1: 3s fixed -> 30s settle -> 60s idle CPU & 60 individual 1s GPU samples
# ============================================================================
$idleDir = New-Item -ItemType Directory -Force -Path (Join-Path $runDir.FullName 'session-idle')
$s1 = $null
try {
    $s1 = Start-R1bSession -CaseDir $idleDir.FullName
    $p1 = $s1.Process; $sw1 = $s1.Stopwatch

    $rem3 = [int][math]::Ceiling(3000 - $sw1.Elapsed.TotalMilliseconds)
    if ($rem3 -gt 0) { Start-Sleep -Milliseconds $rem3 }
    $p1.Refresh()
    Add-Aud20Row -Phase 'idle_timeline' -Step 0 -Ok $true `
        -ElapsedMs ([math]::Round($sw1.Elapsed.TotalMilliseconds, 3)) -DurationMs $null `
        -WorkingSetMiB ([math]::Round($p1.WorkingSet64 / 1MB, 3)) `
        -PrivateMiB ([math]::Round($p1.PrivateMemorySize64 / 1MB, 3)) `
        -Handles $p1.HandleCount -Note 't=3s_fixed'

    $remSettle = [int][math]::Ceiling(($SettleSec * 1000) - $sw1.Elapsed.TotalMilliseconds)
    if ($remSettle -gt 0) { Start-Sleep -Milliseconds $remSettle }
    $p1.Refresh()
    Add-Aud20Row -Phase 'idle_timeline' -Step 1 -Ok $true `
        -ElapsedMs ([math]::Round($sw1.Elapsed.TotalMilliseconds, 3)) -DurationMs $null `
        -WorkingSetMiB ([math]::Round($p1.WorkingSet64 / 1MB, 3)) `
        -PrivateMiB ([math]::Round($p1.PrivateMemorySize64 / 1MB, 3)) `
        -Handles $p1.HandleCount -Note "t=${SettleSec}s_settle"

    $cpuStart = $p1.TotalProcessorTime.TotalSeconds
    $idleSw = [Diagnostics.Stopwatch]::StartNew()
    $gpuCounterPath = "\GPU Engine(pid_$($p1.Id)_*)\Utilization Percentage"
    $gpuSamples = [System.Collections.Generic.List[double]]::new()
    $gpuFailed = 0
    for ($sec = 1; $sec -le $IdleSec; $sec++) {
        $gVal = $null
        $gOk = $false
        $gNote = 'gpu_engine_pid_sum'
        try {
            $c = Get-Counter -Counter $gpuCounterPath -SampleInterval 1 -MaxSamples 1 -ErrorAction Stop
            $sum = ($c.CounterSamples | Measure-Object -Property CookedValue -Sum).Sum
            $gVal = [math]::Round([double]$sum, 4)
            $gpuSamples.Add($gVal)
            $gOk = $true
        } catch {
            $gpuFailed++
            $gNote = 'gpu_counter_missing'
            Start-Sleep -Seconds 1
        }
        $p1.Refresh()
        Add-Aud20Row -Phase 'idle_gpu_sample' -Step $sec -Ok $gOk `
            -ElapsedMs ([math]::Round($sw1.Elapsed.TotalMilliseconds, 3)) `
            -DurationMs ([math]::Round($idleSw.Elapsed.TotalMilliseconds, 3)) `
            -WorkingSetMiB ([math]::Round($p1.WorkingSet64 / 1MB, 3)) `
            -PrivateMiB ([math]::Round($p1.PrivateMemorySize64 / 1MB, 3)) `
            -Handles $p1.HandleCount -GpuPct $gVal -Note $gNote
    }
    $idleDurMs = [math]::Round($idleSw.Elapsed.TotalMilliseconds, 3)
    $p1.Refresh()
    $cpuEnd = $p1.TotalProcessorTime.TotalSeconds
    $cpuPct1 = [math]::Round((($cpuEnd - $cpuStart) / ($idleDurMs / 1000.0)) * 100.0, 4)
    $cores = [Environment]::ProcessorCount
    $cpuPctAll = [math]::Round($cpuPct1 / $cores, 4)
    $gpuAvg = if ($gpuSamples.Count -gt 0) { [math]::Round((($gpuSamples | Measure-Object -Average).Average), 4) } else { $null }
    $gpuStats = Get-Stage8Stats -Values $gpuSamples.ToArray()
    $gpuNote = if ($null -ne $gpuStats) {
        "cores=$cores;gpu_ok=$($gpuSamples.Count)/$IdleSec;gpu_failed=$gpuFailed;gpu_min=$($gpuStats.Min);gpu_median=$($gpuStats.Median);gpu_p95=$($gpuStats.P95);gpu_max=$($gpuStats.Max);engine=pid_eng_sum"
    } else {
        "cores=$cores;gpu_ok=0/$IdleSec;gpu_failed=$gpuFailed;engine=unavailable"
    }
    Add-Aud20Row -Phase 'idle_60s_avg' -Step $IdleSec -Ok ($gpuSamples.Count -eq $IdleSec) `
        -ElapsedMs ([math]::Round($sw1.Elapsed.TotalMilliseconds, 3)) -DurationMs $idleDurMs `
        -WorkingSetMiB ([math]::Round($p1.WorkingSet64 / 1MB, 3)) `
        -PrivateMiB ([math]::Round($p1.PrivateMemorySize64 / 1MB, 3)) `
        -Handles $p1.HandleCount -CpuPct1Core $cpuPct1 -CpuPctAllCores $cpuPctAll `
        -GpuPct $gpuAvg -Note $gpuNote

    Write-Output "IDLE_SUMMARY: cpu1=$cpuPct1% cpuAll=$cpuPctAll% gpuAvg=$gpuAvg% ($gpuNote)"
    [void]$p1.CloseMainWindow()
    if (!$p1.WaitForExit(5000)) { $p1.Kill(); [void]$p1.WaitForExit(5000) }
} finally {
    if ($null -ne $s1 -and !$s1.Process.HasExited) { try { $s1.Process.Kill(); [void]$s1.Process.WaitForExit(5000) } catch {} }
    if ($null -ne $s1) { $s1.Process.Dispose() }
    Remove-Item -Recurse -Force $idleDir -ErrorAction SilentlyContinue
}

# ============================================================================
# SESSION 2: Long paste (13,091 B) -> Undo -> Edit + Save As -> 100-iter loop -> 30s re-idle
# ============================================================================
$workDir = New-Item -ItemType Directory -Force -Path (Join-Path $runDir.FullName 'session-work')
$s2 = $null
$savedClip = $null
$hadClip = $false
try {
    try {
        if ([Windows.Forms.Clipboard]::ContainsText()) {
            $savedClip = [Windows.Forms.Clipboard]::GetText()
            $hadClip = $true
        }
    } catch {}

    $s2 = Start-R1bSession -CaseDir $workDir.FullName
    $p2 = $s2.Process; $sw2 = $s2.Stopwatch; $h2 = $p2.MainWindowHandle

    # 2a. Long-text paste (13,091 B, 120 lines)
    $longText = New-Aud20LongText
    [Windows.Forms.Clipboard]::SetText($longText)
    [void][Aud20Probe]::SetForegroundWindow($h2)
    $s2.ProfileEl.SetFocus()
    Start-Sleep -Milliseconds 100
    $pasteSw = [Diagnostics.Stopwatch]::StartNew()
    [Windows.Forms.SendKeys]::SendWait('^a')
    [Windows.Forms.SendKeys]::SendWait('^v')
    [void](Wait-DraftMatch -SubDir $s2.SubDir -ExpectedRevision 1 -ExpectedBody $longText -Process $p2 -DeadlineMs $TimeoutMs)
    $pasteDurMs = [math]::Round($pasteSw.Elapsed.TotalMilliseconds, 3)
    $p2.Refresh()
    Add-Aud20Row -Phase 'long_paste' -Step 1 -Ok $true `
        -ElapsedMs ([math]::Round($sw2.Elapsed.TotalMilliseconds, 3)) -DurationMs $pasteDurMs `
        -WorkingSetMiB ([math]::Round($p2.WorkingSet64 / 1MB, 3)) `
        -PrivateMiB ([math]::Round($p2.PrivateMemorySize64 / 1MB, 3)) `
        -Handles $p2.HandleCount -Note 'bytes=13091;lines=120;rev=1;exact_byte_match=true'
    Write-Output "LONG_PASTE: ${pasteDurMs}ms (13091 B, rev=1 exact match)"

    # 2b. Undo (Ctrl+Z) back to initial SAMPLE (rev=2)
    $undoSw = [Diagnostics.Stopwatch]::StartNew()
    [Windows.Forms.SendKeys]::SendWait('^z')
    [void](Wait-DraftMatch -SubDir $s2.SubDir -ExpectedRevision 2 -ExpectedBody $initialSample -Process $p2 -DeadlineMs $TimeoutMs)
    $undoDurMs = [math]::Round($undoSw.Elapsed.TotalMilliseconds, 3)
    $p2.Refresh()
    Add-Aud20Row -Phase 'long_paste_undo' -Step 2 -Ok $true `
        -ElapsedMs ([math]::Round($sw2.Elapsed.TotalMilliseconds, 3)) -DurationMs $undoDurMs `
        -WorkingSetMiB ([math]::Round($p2.WorkingSet64 / 1MB, 3)) `
        -PrivateMiB ([math]::Round($p2.PrivateMemorySize64 / 1MB, 3)) `
        -Handles $p2.HandleCount -Note 'rev=2;exact_byte_match=true'
    Write-Output "LONG_PASTE_UNDO: ${undoDurMs}ms (rev=2 exact match)"

    # 2c. Edit 'Z' at offset 0 (rev=3) + Save As ('別名で保存…') to edited.html + post-save memory/handles
    $editedText = 'Z' + $initialSample
    [void][Aud20Probe]::PostMessage($h2, 0x0100, 0x24, 1) # VK_HOME
    [void][Aud20Probe]::PostMessage($h2, 0x0101, 0x24, 1)
    Start-Sleep -Milliseconds 30
    if (![Aud20Probe]::PostMessage($h2, 0x0102, 0x5A, 1)) { throw 'PostMessage Z failed' }
    [void](Wait-DraftMatch -SubDir $s2.SubDir -ExpectedRevision 3 -ExpectedBody $editedText -Process $p2 -DeadlineMs $TimeoutMs)

    $origFile = Join-Path $s2.SubDir 'original.html'
    $editedFile = Join-Path $s2.SubDir 'edited.html'
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $origFile).Hash -ine $expectedOriginalSha256) {
        throw 'Unexpected initial original.html SHA-256'
    }

    $saveSw = [Diagnostics.Stopwatch]::StartNew()
    Invoke-UiClickByName -Hwnd $h2 -Process $p2 -Name '別名で保存…'
    $dlgWait = [Diagnostics.Stopwatch]::StartNew()
    $pickerHwnd = [IntPtr]::Zero
    while ($dlgWait.ElapsedMilliseconds -lt $TimeoutMs) {
        $cand = [Aud20Probe]::GetLastActivePopup($h2)
        if ($cand -ne [IntPtr]::Zero -and $cand -ne $h2 -and ![Aud20Probe]::IsWindowEnabled($h2)) {
            $elDlg = [System.Windows.Automation.AutomationElement]::FromHandle($cand)
            if ($elDlg.Current.ProcessId -eq $p2.Id -and $elDlg.Current.ClassName -eq '#32770') {
                $pickerHwnd = $cand
                break
            }
        }
        Start-Sleep -Milliseconds 50
    }
    if ($pickerHwnd -eq [IntPtr]::Zero) { throw 'Timed out waiting for Save As #32770 dialog' }
    $saveBtn = [Aud20Probe]::GetDlgItem($pickerHwnd, 1)
    if ($saveBtn -eq [IntPtr]::Zero) { throw 'Save button (ID=1) not found in #32770 dialog' }
    if (![Aud20Probe]::PostMessage($saveBtn, 0x00F5, 0, 0)) { throw 'BM_CLICK on Save button failed' }

    # Wait until main window re-enables AND edited.html exists with non-zero bytes
    $saveDoneWait = [Diagnostics.Stopwatch]::StartNew()
    $saveCompleted = $false
    while ($saveDoneWait.ElapsedMilliseconds -lt $TimeoutMs) {
        if ([Aud20Probe]::IsWindowEnabled($h2) -and (Test-Path -LiteralPath $editedFile -PathType Leaf)) {
            $fi = Get-Item -LiteralPath $editedFile -ErrorAction SilentlyContinue
            if ($null -ne $fi -and $fi.Length -gt 0) {
                $saveCompleted = $true
                break
            }
        }
        Start-Sleep -Milliseconds 25
    }
    if (!$saveCompleted) { throw 'Timed out waiting for Save As completion' }
    $saveDurMs = [math]::Round($saveSw.Elapsed.TotalMilliseconds, 3)
    $origAfterHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $origFile).Hash
    $editedBytes = (Get-Item -LiteralPath $editedFile).Length
    $editedHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $editedFile).Hash
    $origUnchanged = ($origAfterHash -ieq $expectedOriginalSha256)
    $editedChanged = ($editedHash -ine $expectedOriginalSha256)
    $p2.Refresh()
    Add-Aud20Row -Phase 'post_save' -Step 1 -Ok ($origUnchanged -and $editedChanged) `
        -ElapsedMs ([math]::Round($sw2.Elapsed.TotalMilliseconds, 3)) -DurationMs $saveDurMs `
        -WorkingSetMiB ([math]::Round($p2.WorkingSet64 / 1MB, 3)) `
        -PrivateMiB ([math]::Round($p2.PrivateMemorySize64 / 1MB, 3)) `
        -Handles $p2.HandleCount `
        -Note "method=ui_save_as_edited_html;original_unchanged=$origUnchanged;edited_changed=$editedChanged;edited_bytes=$editedBytes"
    Write-Output "POST_SAVE: ${saveDurMs}ms WS=$([math]::Round($p2.WorkingSet64 / 1MB, 3))MiB Priv=$([math]::Round($p2.PrivateMemorySize64 / 1MB, 3))MiB Handles=$($p2.HandleCount)"

    # 2d. 100-iteration loop (explicit start & end timestamps matching CSV)
    # Operations per iteration:
    #   (1) Profile edit ('基本設定'): insert char at offset 0 (draft rev verified byte-exact)
    #       + Backspace (draft rev verified byte-exact back to $editedText)
    #   (2) Search ('場所を検索'): type 'a' + Backspace
    #   (3) Sort ('下へ' / '上へ' button click pair on places list)
    #   (4) Image display: main-window preview image rendered continuously
    $curRev = [uint64]3
    $okIters = 0
    $failedIters = 0

    $p2.Refresh()
    $loopSw = [Diagnostics.Stopwatch]::StartNew()
    Add-Aud20Row -Phase 'loop_100_start' -Step 0 -Ok $true `
        -ElapsedMs ([math]::Round($sw2.Elapsed.TotalMilliseconds, 3)) -DurationMs 0 `
        -WorkingSetMiB ([math]::Round($p2.WorkingSet64 / 1MB, 3)) `
        -PrivateMiB ([math]::Round($p2.PrivateMemorySize64 / 1MB, 3)) `
        -Handles $p2.HandleCount `
        -Note "ops_per_iter=profile_edit_insert_and_backspace+search_filter_cycle+sort_down_up;image=main_preview_continuous;compare_window=not_toggled"

    for ($iter = 1; $iter -le $LoopIterations; $iter++) {
        $chCode = 0x61 + (($iter - 1) % 26)
        $ch = [char]$chCode
        $s2.ProfileEl.SetFocus()
        Start-Sleep -Milliseconds 15
        [void][Aud20Probe]::PostMessage($h2, 0x0100, 0x24, 1) # VK_HOME
        [void][Aud20Probe]::PostMessage($h2, 0x0101, 0x24, 1)
        Start-Sleep -Milliseconds 15
        if (![Aud20Probe]::PostMessage($h2, 0x0102, $chCode, 1)) { throw "iter $iter WM_CHAR failed" }
        $curRev++
        [void](Wait-DraftMatch -SubDir $s2.SubDir -ExpectedRevision $curRev -ExpectedBody ("$ch$editedText") -Process $p2 -DeadlineMs $TimeoutMs)

        if (![Aud20Probe]::PostMessage($h2, 0x0100, 0x08, 1)) { throw "iter $iter VK_BACK down failed" }
        [void][Aud20Probe]::PostMessage($h2, 0x0101, 0x08, 1)
        $curRev++
        [void](Wait-DraftMatch -SubDir $s2.SubDir -ExpectedRevision $curRev -ExpectedBody $editedText -Process $p2 -DeadlineMs $TimeoutMs)

        # Search filter cycle
        $s2.SearchEl.SetFocus()
        Start-Sleep -Milliseconds 15
        [void][Aud20Probe]::PostMessage($h2, 0x0102, 0x61, 1) # 'a'
        Start-Sleep -Milliseconds 10
        [void][Aud20Probe]::PostMessage($h2, 0x0100, 0x08, 1) # VK_BACK
        [void][Aud20Probe]::PostMessage($h2, 0x0101, 0x08, 1)

        # Sort toggle (move first item down, then move second item up)
        Invoke-UiClickByName -Hwnd $h2 -Process $p2 -Name '下へ' -Index 0
        Invoke-UiClickByName -Hwnd $h2 -Process $p2 -Name '上へ' -Index 0

        $okIters++
        if (($iter % 10) -eq 0) {
            $p2.Refresh()
            Add-Aud20Row -Phase 'loop_100' -Step $iter -Ok $true `
                -ElapsedMs ([math]::Round($sw2.Elapsed.TotalMilliseconds, 3)) `
                -DurationMs ([math]::Round($loopSw.Elapsed.TotalMilliseconds, 3)) `
                -WorkingSetMiB ([math]::Round($p2.WorkingSet64 / 1MB, 3)) `
                -PrivateMiB ([math]::Round($p2.PrivateMemorySize64 / 1MB, 3)) `
                -Handles $p2.HandleCount -Note "iter=$iter;ok_iters=$okIters;rev=$curRev"
        }
    }
    $loopEndDurMs = [math]::Round($loopSw.Elapsed.TotalMilliseconds, 3)
    $p2.Refresh()
    Add-Aud20Row -Phase 'loop_100_end' -Step $LoopIterations -Ok ($okIters -eq $LoopIterations -and $failedIters -eq 0) `
        -ElapsedMs ([math]::Round($sw2.Elapsed.TotalMilliseconds, 3)) -DurationMs $loopEndDurMs `
        -WorkingSetMiB ([math]::Round($p2.WorkingSet64 / 1MB, 3)) `
        -PrivateMiB ([math]::Round($p2.PrivateMemorySize64 / 1MB, 3)) `
        -Handles $p2.HandleCount `
        -Note "total_iters=$LoopIterations;ok_iters=$okIters;failed_iters=$failedIters;final_rev=$curRev"
    Write-Output "LOOP_100_END: ${loopEndDurMs}ms ($okIters/$LoopIterations ok, final_rev=$curRev)"

    # 2e. 30s post-loop re-idle
    $reIdleSw = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds $PostLoopIdleSec
    $reIdleDurMs = [math]::Round($reIdleSw.Elapsed.TotalMilliseconds, 3)
    $p2.Refresh()
    Add-Aud20Row -Phase 'post_loop_idle_30s' -Step ($LoopIterations + 1) -Ok $true `
        -ElapsedMs ([math]::Round($sw2.Elapsed.TotalMilliseconds, 3)) -DurationMs $reIdleDurMs `
        -WorkingSetMiB ([math]::Round($p2.WorkingSet64 / 1MB, 3)) `
        -PrivateMiB ([math]::Round($p2.PrivateMemorySize64 / 1MB, 3)) `
        -Handles $p2.HandleCount -Note "re_idle_${PostLoopIdleSec}s"
    Write-Output "POST_LOOP_IDLE: WS=$([math]::Round($p2.WorkingSet64 / 1MB, 3))MiB Priv=$([math]::Round($p2.PrivateMemorySize64 / 1MB, 3))MiB Handles=$($p2.HandleCount)"

    # Clean exit (unedited relative to saved baseline $editedText!)
    [void]$p2.CloseMainWindow()
    if (!$p2.WaitForExit(5000)) { $p2.Kill(); [void]$p2.WaitForExit(5000) }
} finally {
    if ($hadClip) {
        try { [Windows.Forms.Clipboard]::SetText($savedClip) } catch {}
    }
    if ($null -ne $s2 -and !$s2.Process.HasExited) { try { $s2.Process.Kill(); [void]$s2.Process.WaitForExit(5000) } catch {} }
    if ($null -ne $s2) { $s2.Process.Dispose() }
    Remove-Item -Recurse -Force $workDir -ErrorAction SilentlyContinue
}

Write-Output "BENCH_AUD20_OK CSV=$csvPath ROWS=$($rows.Count)"
