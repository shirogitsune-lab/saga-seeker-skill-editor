#Requires -Version 7.3
$ErrorActionPreference = 'Stop'

# AUD-23: Verify dot-sourcing stage8-lib.ps1 does NOT overwrite caller's custom $TimeoutMs
$TimeoutMs = 4321
. "$PSScriptRoot/stage8-lib.ps1"
if ($TimeoutMs -ne 4321) { throw "Dot-sourcing overwrote caller TimeoutMs: $TimeoutMs" }

# 1. Zero valid samples -> null
if ($null -ne (Get-Stage8Stats -Values @())) { throw 'Expected null stats for empty sample list' }

# 2. Ceiling-rank p95 and median check
$s = Get-Stage8Stats -Values @(10, 20, 30, 40, 50, 60, 70, 80, 90, 100)
if ($s.Count -ne 10 -or $s.Median -ne 55 -or $s.Min -ne 10 -or $s.Max -ne 100 -or $s.P95 -ne 100) {
    throw "Unexpected stats: $($s | ConvertTo-Json -Compress)"
}

# 3. Profile edit selection
if ($null -ne (Select-ProfileEditControl -EditControls @())) { throw 'Empty edits must return null' }
$searchOnly = @([pscustomobject]@{ Name = '場所を検索'; Element = 's' })
if ($null -ne (Select-ProfileEditControl -EditControls $searchOnly)) { throw 'Search-only edit must return null' }
$ambiguous = @([pscustomobject]@{ Name = '基本設定'; Element = 'a' }, [pscustomobject]@{ Name = '基本設定'; Element = 'b' })
if ($null -ne (Select-ProfileEditControl -EditControls $ambiguous)) { throw 'Ambiguous profile edits must return null' }
$both = @([pscustomobject]@{ Name = '場所を検索'; Element = 's' }, [pscustomobject]@{ Name = '基本設定'; Element = 'p' })
if ((Select-ProfileEditControl -EditControls $both).Element -ne 'p') { throw 'Failed to select profile edit' }

# 4. IO counters failure -> null + error reason
$ioFail = Convert-IoCountersResult -Succeeded $false -WriteOps 99 -WriteBytes 999 -Win32Error 5
if ($null -ne $ioFail.WriteIoOps -or $null -ne $ioFail.WriteIoBytes -or $ioFail.IoCounterError -ne 'win32:5') {
    throw 'Failed IO counter must return null and error reason'
}
$ioOk = Convert-IoCountersResult -Succeeded $true -WriteOps 12 -WriteBytes 2048
if ($ioOk.WriteIoOps -ne 12 -or $ioOk.WriteIoBytes -ne 2048 -or $ioOk.IoCounterError -ne '') {
    throw 'Valid IO counter mismatch'
}

# 5. AUD-27: Full-body, generation, byte-length, and strict UTF-8 draft verification
$utf8 = [Text.UTF8Encoding]::new($false, $true)
$sample = Get-Stage8InitialSample
$expected = "Z$sample`n2行目"
$expBytes = $utf8.GetByteCount($expected)

function New-DraftBytes([uint64]$Rev, [int]$Decl, [string]$Body) {
    return $utf8.GetBytes("$Rev $Decl`n$Body")
}

# 5a. Valid full multiline record
$rOk = Test-DraftRecordBytes -RawBytes (New-DraftBytes 2 $expBytes $expected) -ExpectedRevision 2 -ExpectedBody $expected
if ($rOk.Status -ne 'Match' -or $rOk.Retryable) { throw "Expected Match, got $($rOk | ConvertTo-Json -Compress)" }
$multi3 = "Z$sample`n2行目`n3行目"
$rMulti3 = Test-DraftRecordBytes -RawBytes (New-DraftBytes 2 ($utf8.GetByteCount($multi3)) $multi3) -ExpectedRevision 2 -ExpectedBody $multi3
if ($rMulti3.Status -ne 'Match' -or $rMulti3.Retryable) { throw "Expected Match for 3-line multiline, got $($rMulti3 | ConvertTo-Json -Compress)" }

# 5b. Old generation -> Retryable OldRevision
$rOld = Test-DraftRecordBytes -RawBytes (New-DraftBytes 1 $expBytes $expected) -ExpectedRevision 2 -ExpectedBody $expected
if ($rOld.Status -ne 'OldRevision' -or -not $rOld.Retryable) { throw "Expected Retryable OldRevision, got $($rOld | ConvertTo-Json -Compress)" }

# 5b2. AUD-32: Newer generation with identical body -> Non-retryable NewerRevision (must NOT Match)
$rNewer = Test-DraftRecordBytes -RawBytes (New-DraftBytes 3 $expBytes $expected) -ExpectedRevision 2 -ExpectedBody $expected
if ($rNewer.Status -ne 'NewerRevision' -or $rNewer.Retryable) { throw "Newer generation must be non-retryable NewerRevision, got $($rNewer | ConvertTo-Json -Compress)" }

# 5c. Wrong insertion position -> Non-retryable BodyMismatch
$wrongPos = "${sample}Z`n2行目"
$rPos = Test-DraftRecordBytes -RawBytes (New-DraftBytes 2 ($utf8.GetByteCount($wrongPos)) $wrongPos) -ExpectedRevision 2 -ExpectedBody $expected
if ($rPos.Status -ne 'BodyMismatch' -or $rPos.Retryable) { throw "Wrong insertion pos must be BodyMismatch: $($rPos | ConvertTo-Json -Compress)" }

# 5d. Missing character -> BodyMismatch
$missing = "$sample`n2行目"
$rMiss = Test-DraftRecordBytes -RawBytes (New-DraftBytes 2 ($utf8.GetByteCount($missing)) $missing) -ExpectedRevision 2 -ExpectedBody $expected
if ($rMiss.Status -ne 'BodyMismatch' -or $rMiss.Retryable) { throw "Missing char must be BodyMismatch" }

# 5e. Extra character -> BodyMismatch
$extra = "ZZ$sample`n2行目"
$rExtra = Test-DraftRecordBytes -RawBytes (New-DraftBytes 2 ($utf8.GetByteCount($extra)) $extra) -ExpectedRevision 2 -ExpectedBody $expected
if ($rExtra.Status -ne 'BodyMismatch' -or $rExtra.Retryable) { throw "Extra char must be BodyMismatch" }

# 5e2. AUD-32: Trailing space -> BodyMismatch
$trailingSpace = "$expected "
$rTrail = Test-DraftRecordBytes -RawBytes (New-DraftBytes 2 ($utf8.GetByteCount($trailingSpace)) $trailingSpace) -ExpectedRevision 2 -ExpectedBody $expected
if ($rTrail.Status -ne 'BodyMismatch' -or $rTrail.Retryable) { throw "Trailing space must be BodyMismatch" }

# 5e3. AUD-32: NFC vs NFD (composed vs decomposed) -> BodyMismatch (byte-exact, no normalization)
$nfc = "が"
$nfd = "か$([char]0x3099)"
$rNfcVsNfd = Test-DraftRecordBytes -RawBytes (New-DraftBytes 2 ($utf8.GetByteCount($nfc)) $nfc) -ExpectedRevision 2 -ExpectedBody $nfd
if ($rNfcVsNfd.Status -ne 'BodyMismatch' -or $rNfcVsNfd.Retryable) { throw "NFC vs NFD must be BodyMismatch, got $($rNfcVsNfd | ConvertTo-Json -Compress)" }
$rNfdVsNfc = Test-DraftRecordBytes -RawBytes (New-DraftBytes 2 ($utf8.GetByteCount($nfd)) $nfd) -ExpectedRevision 2 -ExpectedBody $nfc
if ($rNfdVsNfc.Status -ne 'BodyMismatch' -or $rNfdVsNfc.Retryable) { throw "NFD vs NFC must be BodyMismatch, got $($rNfdVsNfc | ConvertTo-Json -Compress)" }

# 5e4. AUD-32: UTF-8 BOM in body -> BodyMismatch
$bomBodyBytes = [byte[]]@(0xEF, 0xBB, 0xBF) + $utf8.GetBytes($expected)
$bomRecord = $utf8.GetBytes("2 $($bomBodyBytes.Length)`n") + $bomBodyBytes
$rBom = Test-DraftRecordBytes -RawBytes $bomRecord -ExpectedRevision 2 -ExpectedBody $expected
if ($rBom.Status -ne 'BodyMismatch' -or $rBom.Retryable) { throw "UTF-8 BOM in body must be BodyMismatch, got $($rBom | ConvertTo-Json -Compress)" }

# 5f. Newline difference (CRLF vs LF) -> BodyMismatch
$crlf = "Z$sample`r`n2行目"
$rNl = Test-DraftRecordBytes -RawBytes (New-DraftBytes 2 ($utf8.GetByteCount($crlf)) $crlf) -ExpectedRevision 2 -ExpectedBody $expected
if ($rNl.Status -ne 'BodyMismatch' -or $rNl.Retryable) { throw "CRLF vs LF must be BodyMismatch" }

# 5g. Partial / truncated write (missing bytes) -> Retryable Incomplete
$rTrunc = Test-DraftRecordBytes -RawBytes (New-DraftBytes 2 $expBytes "Z") -ExpectedRevision 2 -ExpectedBody $expected
if ($rTrunc.Status -ne 'Incomplete' -or -not $rTrunc.Retryable) { throw "Truncated draft must be Retryable Incomplete" }

# 5g2. AUD-32: Mid-multibyte UTF-8 truncation (declared > actual, cut inside 3-byte char) -> Retryable Incomplete (NOT InvalidUtf8)
$midMultibyte = $utf8.GetBytes("2 $expBytes`n") + [byte[]]@(0x5A, 0xE6, 0x97)
$rMidMb = Test-DraftRecordBytes -RawBytes $midMultibyte -ExpectedRevision 2 -ExpectedBody $expected
if ($rMidMb.Status -ne 'Incomplete' -or -not $rMidMb.Retryable) { throw "Mid-multibyte truncation must be Retryable Incomplete, got $($rMidMb | ConvertTo-Json -Compress)" }

# 5g3. AUD-32: Extra trailing bytes beyond declared length -> Retryable Incomplete
$overBytes = $utf8.GetBytes("2 $expBytes`n$expected") + [byte[]]@(0x21)
$rOver = Test-DraftRecordBytes -RawBytes $overBytes -ExpectedRevision 2 -ExpectedBody $expected
if ($rOver.Status -ne 'Incomplete' -or -not $rOver.Retryable) { throw "Extra bytes beyond declared length must be Retryable Incomplete, got $($rOver | ConvertTo-Json -Compress)" }

# 5h. Invalid UTF-8 bytes (when full declared length is present) -> Non-retryable InvalidUtf8
$badUtf8 = [byte[]]@(0x31, 0x20, 0x32, 0x0A, 0xFF, 0xFE)
$rUtf8 = Test-DraftRecordBytes -RawBytes $badUtf8 -ExpectedRevision 1 -ExpectedBody $expected
if ($rUtf8.Status -ne 'InvalidUtf8' -or $rUtf8.Retryable) { throw "Invalid UTF-8 must be InvalidUtf8" }

# 5i. Empty bytes -> Retryable Empty
$rEmpty = Test-DraftRecordBytes -RawBytes ([byte[]]@()) -ExpectedRevision 1 -ExpectedBody $expected
if ($rEmpty.Status -ne 'Empty' -or -not $rEmpty.Retryable) { throw "Empty draft must be Retryable Empty" }

# 6. AUD-23: Residual aggregation across all trials detects mismatched run indices
$resRows = @(
    [pscustomobject]@{ Run = 1; ResidualFiles = 3; ResidualBytes = 1371 },
    [pscustomobject]@{ Run = 2; ResidualFiles = 4; ResidualBytes = 1500 },
    [pscustomobject]@{ Run = 3; ResidualFiles = 3; ResidualBytes = 1371 }
)
$resSum = Summarize-ResidualSamples -Rows $resRows
if ($resSum.Consistent -or $resSum.FilesMax -ne 4 -or $resSum.MismatchRuns -join ',' -ne '2') {
    throw "Residual summary mismatch: $($resSum | ConvertTo-Json -Compress)"
}

# 7. AUD-19, AUD-22, AUD-26, AUD-29: EXE verification, existing CSV protection, CLI hash-mismatch rejection, trial.ps1
$tmpDir = New-Item -ItemType Directory -Force -Path (Join-Path ([IO.Path]::GetTempPath()) "stage8-aud29-$([guid]::NewGuid().ToString('N'))")
try {
    $dummyExe = Join-Path $tmpDir.FullName 'dummy.exe'
    [IO.File]::WriteAllText($dummyExe, 'synthetic-exe-payload')
    $goodHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $dummyExe).Hash
    $badHash = ('0' * 64)

    if ((Assert-VerifiedExe -Path $dummyExe -ExpectedHash $goodHash).SHA256 -ne $goodHash) { throw 'Expected match' }
    foreach ($case in @(
        @{ Path = ''; Hash = $goodHash; Name = 'missing-path' },
        @{ Path = $dummyExe; Hash = ''; Name = 'missing-hash' },
        @{ Path = $dummyExe; Hash = 'not-a-sha256'; Name = 'invalid-hash' },
        @{ Path = (Join-Path $tmpDir.FullName 'absent.exe'); Hash = $goodHash; Name = 'absent-file' },
        @{ Path = $dummyExe; Hash = $badHash; Name = 'mismatch-hash' }
    )) {
        $threw = $false
        try { [void](Assert-VerifiedExe -Path $case.Path -ExpectedHash $case.Hash) } catch { $threw = $true }
        if (!$threw) { throw "Expected rejection for $($case.Name)" }
    }

    # AUD-29: CLI hash-mismatch must fail non-zero and create NO output files in OutputDir / OutputCsv
    $outBench = Join-Path $tmpDir.FullName 'bench-out'
    $procBench = Start-Process -NoNewWindow -PassThru -Wait -FilePath 'pwsh' -ArgumentList @(
        '-NoProfile', '-File', "$PSScriptRoot/bench-stage8.ps1",
        '-ExePath', $dummyExe, '-ExpectedSha256', $badHash,
        '-OutputDir', $outBench, '-WarmRuns', '1', '-CloseRuns', '1', '-SkipIdle', '-SkipPythonSyncRef'
    )
    if ($procBench.ExitCode -eq 0) { throw 'bench-stage8.ps1 must fail non-zero on SHA-256 mismatch' }
    if (Test-Path -LiteralPath $outBench) { throw 'bench-stage8.ps1 must not create output directory on SHA-256 mismatch' }

    $outCmpCsv = Join-Path $tmpDir.FullName 'cmp-mismatch.csv'
    $procCmpBad = Start-Process -NoNewWindow -PassThru -Wait -FilePath 'pwsh' -ArgumentList @(
        '-NoProfile', '-File', "$PSScriptRoot/compare-profile-perf.ps1",
        '-BeforeExe', $dummyExe, '-BeforeSha256', $badHash,
        '-AfterExe', $dummyExe, '-AfterSha256', $goodHash,
        '-OutputCsv', $outCmpCsv, '-Runs', '1'
    )
    if ($procCmpBad.ExitCode -eq 0) { throw 'compare-profile-perf.ps1 must fail non-zero on SHA-256 mismatch' }
    if (Test-Path -LiteralPath $outCmpCsv) { throw 'compare-profile-perf.ps1 must not create CSV on SHA-256 mismatch' }

    # AUD-30: bench-aud20.ps1 CLI hash-mismatch must fail non-zero and create NO CSV
    $outAud20Csv = Join-Path $tmpDir.FullName 'aud20-mismatch.csv'
    $procAud20Bad = Start-Process -NoNewWindow -PassThru -Wait -FilePath 'pwsh' -ArgumentList @(
        '-NoProfile', '-File', "$PSScriptRoot/bench-aud20.ps1",
        '-ExePath', $dummyExe, '-ExpectedSha256', $badHash,
        '-OutputCsv', $outAud20Csv
    )
    if ($procAud20Bad.ExitCode -eq 0) { throw 'bench-aud20.ps1 must fail non-zero on SHA-256 mismatch' }
    if (Test-Path -LiteralPath $outAud20Csv) { throw 'bench-aud20.ps1 must not create CSV on SHA-256 mismatch' }

    # AUD-22: Existing CSV must be rejected without modifying its content/hash
    $existingCsv = Join-Path $tmpDir.FullName 'existing.csv'
    [IO.File]::WriteAllText($existingCsv, "preserved-content`n")
    $origHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $existingCsv).Hash
    $threwExist = $false
    try { [void](Initialize-ExclusiveCsvFile -Path $existingCsv) } catch { $threwExist = $true }
    if (!$threwExist) { throw 'Initialize-ExclusiveCsvFile must reject existing file' }
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $existingCsv).Hash -ne $origHash) {
        throw 'Existing CSV was modified!'
    }

    $procExist = Start-Process -NoNewWindow -PassThru -Wait -FilePath 'pwsh' -ArgumentList @(
        '-NoProfile', '-File', "$PSScriptRoot/compare-profile-perf.ps1",
        '-BeforeExe', $dummyExe, '-BeforeSha256', $goodHash,
        '-AfterExe', $dummyExe, '-AfterSha256', $goodHash,
        '-OutputCsv', $existingCsv, '-Runs', '1'
    )
    if ($procExist.ExitCode -eq 0) { throw 'compare-profile-perf.ps1 must fail on existing CSV' }
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $existingCsv).Hash -ne $origHash) {
        throw 'compare-profile-perf.ps1 modified existing CSV!'
    }

    $procAud20Exist = Start-Process -NoNewWindow -PassThru -Wait -FilePath 'pwsh' -ArgumentList @(
        '-NoProfile', '-File', "$PSScriptRoot/bench-aud20.ps1",
        '-ExePath', $dummyExe, '-ExpectedSha256', $goodHash,
        '-OutputCsv', $existingCsv
    )
    if ($procAud20Exist.ExitCode -eq 0) { throw 'bench-aud20.ps1 must fail on existing CSV' }
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $existingCsv).Hash -ne $origHash) {
        throw 'bench-aud20.ps1 modified existing CSV!'
    }

    # AUD-34: Test-SavedHtmlIntegrity positive & negative checks (output != original alone is insufficient)
    $origHtml = "<!doctype html>`r`n<html><body><div data-tab-key=`"Basic Settings`">$sample</div><script id=`"character-sheet-data`" type=`"application/json`">{`"data`":{`"profile`":{`"basicSettings`": `"$sample`"}}}</script></body></html>"
    $origHtmlBytes = $utf8.GetBytes($origHtml)
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try { $origHtmlSha = ([BitConverter]::ToString($sha.ComputeHash($origHtmlBytes)) -replace '-', '') } finally { $sha.Dispose() }
    $editedProf = "Z$sample"
    $goodSaved = $origHtml.Replace($sample, $editedProf)
    $goodRes = Test-SavedHtmlIntegrity -OriginalBytes $origHtmlBytes -SavedBytes ($utf8.GetBytes($goodSaved)) -ExpectedOriginalSha256 $origHtmlSha -ExpectedProfile $editedProf
    if (-not $goodRes.Ok) { throw "Test-SavedHtmlIntegrity valid case failed: $($goodRes.Reason)" }
    # Negative 1: wrong original SHA
    if ((Test-SavedHtmlIntegrity -OriginalBytes $origHtmlBytes -SavedBytes ($utf8.GetBytes($goodSaved)) -ExpectedOriginalSha256 $badHash -ExpectedProfile $editedProf).Ok) { throw 'Must reject original SHA mismatch' }
    # Negative 2: untouched prefix altered
    $badHead = $goodSaved.Replace('<!doctype html>', '<!DOCTYPE html>')
    if ((Test-SavedHtmlIntegrity -OriginalBytes $origHtmlBytes -SavedBytes ($utf8.GetBytes($badHead)) -ExpectedOriginalSha256 $origHtmlSha -ExpectedProfile $editedProf).Ok) { throw 'Must reject altered untouched head' }
    # Negative 3: untouched tail altered
    $badTail = $goodSaved.Replace('</html>', '</html> ')
    if ((Test-SavedHtmlIntegrity -OriginalBytes $origHtmlBytes -SavedBytes ($utf8.GetBytes($badTail)) -ExpectedOriginalSha256 $origHtmlSha -ExpectedProfile $editedProf).Ok) { throw 'Must reject altered untouched tail' }
    # Negative 4: JSON disagrees with expected profile even though file != original
    $badJson = $goodSaved.Replace("`"$editedProf`"", "`"WRONG`"")
    if ((Test-SavedHtmlIntegrity -OriginalBytes $origHtmlBytes -SavedBytes ($utf8.GetBytes($badJson)) -ExpectedOriginalSha256 $origHtmlSha -ExpectedProfile $editedProf).Ok) { throw 'Must reject JSON profile mismatch' }

    # AUD-41: Helper using ProcessStartInfo.ArgumentList (preserves spaces, separates stdout/stderr,
    # and never triggers $PSNativeCommandUseErrorActionPreference on expected non-zero child exits).
    function Invoke-PwshChild {
        param([string[]]$ArgsList)
        $psi = [Diagnostics.ProcessStartInfo]::new('pwsh')
        $psi.UseShellExecute = $false
        $psi.CreateNoWindow = $true
        $psi.RedirectStandardOutput = $true
        $psi.RedirectStandardError = $true
        foreach ($a in $ArgsList) { [void]$psi.ArgumentList.Add($a) }
        $p = [Diagnostics.Process]::Start($psi)
        try {
            $outTask = $p.StandardOutput.ReadToEndAsync()
            $errTask = $p.StandardError.ReadToEndAsync()
            $p.WaitForExit()
            return [pscustomobject]@{
                ExitCode = $p.ExitCode
                StdOut   = $outTask.GetAwaiter().GetResult()
                StdErr   = $errTask.GetAwaiter().GetResult()
            }
        } finally {
            $p.Dispose()
        }
    }

    # AUD-41: Unit tests for Resolve-SessionStartStatus (exit vs timeout distinction and fixed priority)
    $stCases = @(
        @{ Name = 'exit-before-window';          W = $false; E = $true;  C = $false; T = $false; Ok = $false; Reason = 'process_exited_before_window' },
        @{ Name = 'timeout-before-window';       W = $false; E = $false; C = $false; T = $true;  Ok = $false; Reason = 'timeout_window' },
        @{ Name = 'exit-and-timeout-no-window';  W = $false; E = $true;  C = $false; T = $true;  Ok = $false; Reason = 'process_exited_before_window' },
        @{ Name = 'exit-after-window';           W = $true;  E = $true;  C = $false; T = $false; Ok = $false; Reason = 'process_exited_before_controls' },
        @{ Name = 'timeout-controls-alive';      W = $true;  E = $false; C = $false; T = $true;  Ok = $false; Reason = 'timeout_controls' },
        @{ Name = 'exit-and-timeout-controls';   W = $true;  E = $true;  C = $false; T = $true;  Ok = $false; Reason = 'process_exited_before_controls' },
        @{ Name = 'controls-acquired';           W = $true;  E = $false; C = $true;  T = $false; Ok = $true;  Reason = 'ok' }
    )
    foreach ($sc in $stCases) {
        $got = Resolve-SessionStartStatus -HasWindow $sc.W -HasExited $sc.E -ControlsFound $sc.C -TimedOut $sc.T -ElapsedMs 12.5
        if ($got.Ok -ne $sc.Ok -or $got.Reason -cne $sc.Reason) {
            throw "Resolve-SessionStartStatus mismatch ($($sc.Name)): expected Ok=$($sc.Ok) Reason=$($sc.Reason), got $($got | ConvertTo-Json -Compress)"
        }
        if ($got.Detail -cnotmatch "^$([regex]::Escape($sc.Reason)):window=$($sc.W);exited=$($sc.E);timed_out=$($sc.T);elapsed_ms=12\.5$") {
            throw "Resolve-SessionStartStatus detail mismatch ($($sc.Name)): $($got.Detail)"
        }
    }

    function Assert-BenchAud20FailureResult {
        param(
            [int]$ExitCode,
            [string]$StdOut,
            [string]$StdErr,
            [string]$DiagCsvPath,
            [string]$ExpectedPhase,
            [string]$ExpectedReasonPattern
        )
        if ($ExitCode -ne 1) { throw "FAIL_CHECK_EXIT: Expected exit code 1, got $ExitCode" }
        if ($StdOut -cmatch 'BENCH_AUD20_OK') {
            throw 'FAIL_CHECK_STDOUT_OK: BENCH_AUD20_OK must not appear in stdout on failure'
        }
        if ($StdErr -cmatch 'BENCH_AUD20_OK') {
            throw 'FAIL_CHECK_STDERR_OK: BENCH_AUD20_OK must not appear in stderr on failure'
        }
        if (!(Test-Path -LiteralPath $DiagCsvPath -PathType Leaf)) {
            throw "FAIL_CHECK_CSV_MISSING: Diagnostic CSV missing: $DiagCsvPath"
        }
        $diagRows = @(Import-Csv -LiteralPath $DiagCsvPath)
        $phaseRows = @($diagRows | Where-Object { $_.Phase -ceq $ExpectedPhase })
        if ($phaseRows.Count -lt 1) {
            throw "FAIL_CHECK_PHASE: Diagnostic CSV missing expected phase ($ExpectedPhase): $($diagRows | ConvertTo-Json -Compress)"
        }
        $okRows = @($phaseRows | Where-Object { $_.Ok -ceq 'False' })
        if ($okRows.Count -lt 1) {
            throw "FAIL_CHECK_OK_FLAG: Diagnostic CSV expected Ok=False for phase ($ExpectedPhase): $($phaseRows | ConvertTo-Json -Compress)"
        }
        $hit = @($okRows | Where-Object { $_.Note -cmatch $ExpectedReasonPattern })
        if ($hit.Count -lt 1) {
            throw "FAIL_CHECK_REASON: Diagnostic CSV missing expected reason ($ExpectedReasonPattern): $($okRows | ConvertTo-Json -Compress)"
        }
    }

    # AUD-41: Single-field negative tests for Assert-BenchAud20FailureResult.
    # Each case mutates exactly one field from a valid failure record and verifies the intended check rejects it.
    $validNote = 'error=process_exited_before_window:window=False;exited=True;timed_out=False;elapsed_ms=10.0'
    $validReasonRegex = '^error=(process_exited_before_window:window=False|process_exited_before_controls:window=True);exited=True;timed_out=(True|False);elapsed_ms=[0-9.]+$'
    $valCsvOk = Join-Path $tmpDir.FullName 'val-ok.csv'
    [IO.File]::WriteAllText($valCsvOk, "Phase,Step,Ok,Note`n`"failure:session1_start`",`"0`",`"False`",`"$validNote`"`n")
    $valCsvBadPhase = Join-Path $tmpDir.FullName 'val-bad-phase.csv'
    [IO.File]::WriteAllText($valCsvBadPhase, "Phase,Step,Ok,Note`n`"failure:other_phase`",`"0`",`"False`",`"$validNote`"`n")
    $valCsvBadOk = Join-Path $tmpDir.FullName 'val-bad-ok.csv'
    [IO.File]::WriteAllText($valCsvBadOk, "Phase,Step,Ok,Note`n`"failure:session1_start`",`"0`",`"True`",`"$validNote`"`n")
    $valCsvBadReason = Join-Path $tmpDir.FullName 'val-bad-reason.csv'
    [IO.File]::WriteAllText($valCsvBadReason, "Phase,Step,Ok,Note`n`"failure:session1_start`",`"0`",`"False`",`"error=timeout_controls:window=True;exited=False;timed_out=True;elapsed_ms=1500.0`"`n")

    # Sanity check: valid record passes
    Assert-BenchAud20FailureResult -ExitCode 1 -StdOut '' -StdErr '' `
        -DiagCsvPath $valCsvOk -ExpectedPhase 'failure:session1_start' -ExpectedReasonPattern $validReasonRegex

    foreach ($neg in @(
        @{ Name = 'phase-only-mismatch';  Code = 1; Out = '';               Err = '';               Csv = $valCsvBadPhase;  ExpectErr = '^FAIL_CHECK_PHASE:' },
        @{ Name = 'reason-only-mismatch'; Code = 1; Out = '';               Err = '';               Csv = $valCsvBadReason; ExpectErr = '^FAIL_CHECK_REASON:' },
        @{ Name = 'ok-flag-wrong';        Code = 1; Out = '';               Err = '';               Csv = $valCsvBadOk;     ExpectErr = '^FAIL_CHECK_OK_FLAG:' },
        @{ Name = 'exit-zero';            Code = 0; Out = '';               Err = '';               Csv = $valCsvOk;        ExpectErr = '^FAIL_CHECK_EXIT:' },
        @{ Name = 'false-ok-stdout';      Code = 1; Out = 'BENCH_AUD20_OK'; Err = '';               Csv = $valCsvOk;        ExpectErr = '^FAIL_CHECK_STDOUT_OK:' },
        @{ Name = 'false-ok-stderr';      Code = 1; Out = '';               Err = 'BENCH_AUD20_OK'; Csv = $valCsvOk;        ExpectErr = '^FAIL_CHECK_STDERR_OK:' },
        @{ Name = 'missing-csv';          Code = 1; Out = '';               Err = '';               Csv = (Join-Path $tmpDir.FullName 'absent.csv'); ExpectErr = '^FAIL_CHECK_CSV_MISSING:' }
    )) {
        $errMsg = $null
        try {
            Assert-BenchAud20FailureResult -ExitCode $neg.Code -StdOut $neg.Out -StdErr $neg.Err `
                -DiagCsvPath $neg.Csv -ExpectedPhase 'failure:session1_start' -ExpectedReasonPattern $validReasonRegex
        } catch {
            $errMsg = $_.Exception.Message
        }
        if ($null -eq $errMsg) { throw "Failure validator failed to reject case: $($neg.Name)" }
        if ($errMsg -cnotmatch $neg.ExpectErr) {
            throw "Failure validator rejected $($neg.Name) with unexpected error: $errMsg (expected $($neg.ExpectErr))"
        }
    }

    # AUD-34 & AUD-41: Real-process integration test (space in path).
    # Exiting non-GUI child (whoami.exe) must exit 1, omit BENCH_AUD20_OK in stdout & stderr,
    # retain diagnostic CSV with failure:session1_start, Ok=False, exited=True, and a reason
    # matching the observed window state (never timeout_controls or timeout_window).
    $failDir = New-Item -ItemType Directory -Force -Path (Join-Path $tmpDir.FullName 'fail target dir')
    $failExe = Join-Path $failDir.FullName 'fail-target.exe'
    Copy-Item -LiteralPath 'C:\Windows\System32\whoami.exe' -Destination $failExe
    $failExeHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $failExe).Hash
    $diagCsv = Join-Path $failDir.FullName 'aud20 diag fail.csv'
    $failRes = Invoke-PwshChild -ArgsList @(
        '-NoProfile', '-File', "$PSScriptRoot/bench-aud20.ps1",
        '-ExePath', $failExe, '-ExpectedSha256', $failExeHash,
        '-OutputCsv', $diagCsv, '-TimeoutMs', '1500'
    )
    Assert-BenchAud20FailureResult -ExitCode $failRes.ExitCode -StdOut $failRes.StdOut -StdErr $failRes.StdErr `
        -DiagCsvPath $diagCsv -ExpectedPhase 'failure:session1_start' -ExpectedReasonPattern $validReasonRegex
    $lingering = @(Get-Process -Name 'fail-target' -ErrorAction SilentlyContinue)
    if ($lingering.Count -gt 0) {
        throw "Lingering child process detected after failure test: $($lingering.Id -join ',')"
    }

    # AUD-26: trial.ps1 path + SHA-256 verification and exact-path launch
    $trialWork = New-Item -ItemType Directory -Force -Path (Join-Path $tmpDir.FullName 'trial-work')
    $isAdmin = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
        [Security.Principal.WindowsBuiltInRole]::Administrator
    )
    # Missing/mismatch must always exit non-zero without creating any trial-* directory
    $procTrialMissing = Start-Process -NoNewWindow -PassThru -Wait -FilePath 'pwsh' -ArgumentList @(
        '-NoProfile', '-File', "$PSScriptRoot/trial.ps1", '-WorkDir', $trialWork.FullName
    )
    if ($procTrialMissing.ExitCode -eq 0) { throw 'trial.ps1 must fail when ExePath/ExpectedSha256 omitted' }
    $procTrialBad = Start-Process -NoNewWindow -PassThru -Wait -FilePath 'pwsh' -ArgumentList @(
        '-NoProfile', '-File', "$PSScriptRoot/trial.ps1",
        '-ExePath', $dummyExe, '-ExpectedSha256', $badHash, '-WorkDir', $trialWork.FullName
    )
    if ($procTrialBad.ExitCode -eq 0) { throw 'trial.ps1 must fail on SHA-256 mismatch' }
    if (@(Get-ChildItem -LiteralPath $trialWork.FullName -Directory -Filter 'trial-*').Count -ne 0) {
        throw 'trial.ps1 must not create trial folder before EXE verification succeeds'
    }

    if (-not $isAdmin) {
        # Place different files in archive dir vs build target dir; verify trial.ps1 launches ONLY archive copy.
        $archiveDir = New-Item -ItemType Directory -Force -Path (Join-Path $tmpDir.FullName 'archive')
        $buildDir = New-Item -ItemType Directory -Force -Path (Join-Path $trialWork.FullName 'target/x86_64-pc-windows-msvc/release/examples')
        $archiveExe = Join-Path $archiveDir.FullName 'r1b.exe'
        $buildExe = Join-Path $buildDir.FullName 'r1b.exe'
        Copy-Item -LiteralPath 'C:\Windows\System32\whoami.exe' -Destination $archiveExe
        [IO.File]::WriteAllText($buildExe, 'different-build-target-file')
        $archiveHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $archiveExe).Hash

        $trialOut = & pwsh -NoProfile -File "$PSScriptRoot/trial.ps1" -ExePath $archiveExe -ExpectedSha256 $archiveHash -WorkDir $trialWork.FullName
        if ($LASTEXITCODE -ne 0) { throw "trial.ps1 valid launch failed with exit $LASTEXITCODE" }
        $headerLine = ($trialOut | Where-Object { $_ -like 'EXE *' } | Select-Object -First 1)
        if ($headerLine -notlike "EXE $archiveExe / SHA256 $archiveHash*") {
            throw "trial.ps1 did not launch exact verified archive EXE: $headerLine"
        }
    }
} finally {
    Remove-Item -Recurse -Force -LiteralPath $tmpDir.FullName -ErrorAction SilentlyContinue
}

Write-Output 'TEST_BENCH_STAGE8_OK'
