#Requires -Version 7.3
# Shared helper library for R1-B Stage 8 benchmarks. No top-level param() block so
# dot-sourcing never overwrites caller parameters (AUD-23).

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

# Canonical initial synthetic profile text from experiments/r1a/check.rs (SAMPLE).
$script:Stage8InitialSample = "日本語・かな・ｶﾅ・か$([char]0x3099)・$([char]::ConvertFromUtf32(0x20BB7))・$([char]::ConvertFromUtf32(0x1F642))"

function Get-Stage8InitialSample {
    return $script:Stage8InitialSample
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

# AUD-41: Deterministic session-start status classifier.
# Distinguishes process exit from control/window timeout with fixed priority
# (process exit takes precedence over timeout when both hold).
function Resolve-SessionStartStatus {
    param(
        [bool]$HasWindow,
        [bool]$HasExited,
        [bool]$ControlsFound,
        [bool]$TimedOut,
        [double]$ElapsedMs = 0
    )
    $elapsedRounded = [math]::Round($ElapsedMs, 1)
    if ($ControlsFound) {
        return [pscustomobject]@{
            Ok            = $true
            Reason        = 'ok'
            HasWindow     = $HasWindow
            HasExited     = $HasExited
            ControlsFound = $true
            TimedOut      = $TimedOut
            ElapsedMs     = $elapsedRounded
            Detail        = "ok:window=$HasWindow;exited=$HasExited;timed_out=$TimedOut;elapsed_ms=$elapsedRounded"
        }
    }
    if (-not $HasWindow) {
        $reason = if ($HasExited) {
            'process_exited_before_window'
        } elseif ($TimedOut) {
            'timeout_window'
        } else {
            'window_open_failed'
        }
    } else {
        $reason = if ($HasExited) {
            'process_exited_before_controls'
        } elseif ($TimedOut) {
            'timeout_controls'
        } else {
            'controls_not_found'
        }
    }
    return [pscustomobject]@{
        Ok            = $false
        Reason        = $reason
        HasWindow     = $HasWindow
        HasExited     = $HasExited
        ControlsFound = $false
        TimedOut      = $TimedOut
        ElapsedMs     = $elapsedRounded
        Detail        = "${reason}:window=$HasWindow;exited=$HasExited;timed_out=$TimedOut;elapsed_ms=$elapsedRounded"
    }
}

function Convert-IoCountersResult {
    param(
        [bool]$Succeeded,
        [ulong]$WriteOps,
        [ulong]$WriteBytes,
        [int]$Win32Error = 0
    )
    if (-not $Succeeded) {
        return [pscustomobject]@{
            WriteIoOps     = $null
            WriteIoBytes   = $null
            IoCounterError = if ($Win32Error -ne 0) { "win32:$Win32Error" } else { 'failed' }
        }
    }
    return [pscustomobject]@{
        WriteIoOps     = $WriteOps
        WriteIoBytes   = $WriteBytes
        IoCounterError = ''
    }
}

function Assert-VerifiedExe {
    param(
        [string]$Path,
        [string]$ExpectedHash
    )
    if ([string]::IsNullOrWhiteSpace($Path)) { throw 'ExePath is required' }
    if ([string]::IsNullOrWhiteSpace($ExpectedHash)) { throw 'ExpectedSha256 is required' }
    if ($ExpectedHash -notmatch '^[0-9A-Fa-f]{64}$') { throw "Invalid ExpectedSha256 format: $ExpectedHash" }
    if (!(Test-Path -LiteralPath $Path -PathType Leaf)) { throw "Target EXE not found: $Path" }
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

function Initialize-ExclusiveCsvFile {
    param([string]$Path)
    if ([string]::IsNullOrWhiteSpace($Path)) { throw 'CsvPath is required' }
    if (Test-Path -LiteralPath $Path) {
        throw "Refusing to overwrite existing CSV: $Path"
    }
    $dir = Split-Path -Parent $Path
    if ($dir -and !(Test-Path -LiteralPath $dir)) {
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
    }
    # Atomic CreateNew prevents concurrent overwrite races (AUD-22).
    $fs = [IO.FileStream]::new($Path, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
    $fs.Dispose()
    return (Resolve-Path -LiteralPath $Path).Path
}

# AUD-27 / AUD-32: Exact-generation, byte-exact body, declared-length, and strict UTF-8 draft verification.
# Distinguishes retryable transient states (Empty, InvalidHeader, Incomplete, OldRevision)
# from non-retryable mismatches (NewerRevision, InvalidUtf8, BodyMismatch).
function Test-DraftRecordBytes {
    param(
        [AllowEmptyCollection()][byte[]]$RawBytes,
        [uint64]$ExpectedRevision,
        [AllowEmptyString()][string]$ExpectedBody
    )
    if ($null -eq $RawBytes -or $RawBytes.Length -eq 0) {
        return [pscustomobject]@{ Status = 'Empty'; Retryable = $true; Revision = $null; DeclaredBytes = $null; ActualBytes = 0 }
    }
    $nlIdx = [Array]::IndexOf($RawBytes, [byte]0x0A)
    if ($nlIdx -lt 0) {
        return [pscustomobject]@{ Status = 'InvalidHeader'; Retryable = $true; Revision = $null; DeclaredBytes = $null; ActualBytes = $RawBytes.Length }
    }
    $utf8 = [Text.UTF8Encoding]::new($false, $true)
    try {
        $headerText = $utf8.GetString($RawBytes, 0, $nlIdx)
    } catch [System.Text.DecoderFallbackException] {
        return [pscustomobject]@{ Status = 'InvalidHeader'; Retryable = $true; Revision = $null; DeclaredBytes = $null; ActualBytes = $RawBytes.Length }
    }
    if ($headerText -cnotmatch '\A([0-9]{1,19}) ([0-9]{1,7})\z') {
        return [pscustomobject]@{ Status = 'InvalidHeader'; Retryable = $true; Revision = $null; DeclaredBytes = $null; ActualBytes = $RawBytes.Length }
    }
    $rev = [uint64]$Matches[1]
    $declared = [int]$Matches[2]
    $bodyStart = $nlIdx + 1
    $actualBodyBytes = $RawBytes.Length - $bodyStart
    # Check byte length BEFORE UTF-8 decoding so a mid-multibyte partial write stays Retryable Incomplete.
    if ($actualBodyBytes -ne $declared) {
        return [pscustomobject]@{ Status = 'Incomplete'; Retryable = $true; Revision = $rev; DeclaredBytes = $declared; ActualBytes = $actualBodyBytes }
    }
    $bodyBytes = [byte[]]::new($actualBodyBytes)
    if ($actualBodyBytes -gt 0) {
        [Buffer]::BlockCopy($RawBytes, $bodyStart, $bodyBytes, 0, $actualBodyBytes)
    }
    try {
        [void]$utf8.GetString($bodyBytes)
    } catch [System.Text.DecoderFallbackException] {
        return [pscustomobject]@{ Status = 'InvalidUtf8'; Retryable = $false; Revision = $rev; DeclaredBytes = $declared; ActualBytes = $actualBodyBytes }
    }
    if ($rev -lt $ExpectedRevision) {
        return [pscustomobject]@{ Status = 'OldRevision'; Retryable = $true; Revision = $rev; DeclaredBytes = $declared; ActualBytes = $actualBodyBytes }
    }
    if ($rev -gt $ExpectedRevision) {
        return [pscustomobject]@{ Status = 'NewerRevision'; Retryable = $false; Revision = $rev; DeclaredBytes = $declared; ActualBytes = $actualBodyBytes }
    }
    $expectedBytes = $utf8.GetBytes($ExpectedBody)
    if (-not [System.Linq.Enumerable]::SequenceEqual([byte[]]$bodyBytes, [byte[]]$expectedBytes)) {
        return [pscustomobject]@{ Status = 'BodyMismatch'; Retryable = $false; Revision = $rev; DeclaredBytes = $declared; ActualBytes = $actualBodyBytes }
    }
    return [pscustomobject]@{ Status = 'Match'; Retryable = $false; Revision = $rev; DeclaredBytes = $declared; ActualBytes = $actualBodyBytes }
}

function Read-DraftFileDirect {
    param(
        [string]$FilePath,
        [uint64]$ExpectedRevision,
        [AllowEmptyString()][string]$ExpectedBody
    )
    $fs = [IO.FileStream]::new($FilePath, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
    try {
        $ms = [IO.MemoryStream]::new()
        $fs.CopyTo($ms)
        $bytes = $ms.ToArray()
    } finally {
        $fs.Dispose()
    }
    return (Test-DraftRecordBytes -RawBytes $bytes -ExpectedRevision $ExpectedRevision -ExpectedBody $ExpectedBody)
}

# AUD-34: Verify saved HTML against original bytes, re-parsed JSON, edited HTML value, and untouched byte regions.
function Test-SavedHtmlIntegrity {
    param(
        [byte[]]$OriginalBytes,
        [byte[]]$SavedBytes,
        [string]$ExpectedOriginalSha256,
        [string]$ExpectedProfile
    )
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $origHash = ([BitConverter]::ToString($sha.ComputeHash($OriginalBytes)) -replace '-', '')
    } finally {
        $sha.Dispose()
    }
    if ($origHash -ine $ExpectedOriginalSha256) {
        return [pscustomobject]@{ Ok = $false; Reason = "original_sha256_mismatch:$origHash" }
    }
    $utf8 = [Text.UTF8Encoding]::new($false, $true)
    try {
        $origText = $utf8.GetString($OriginalBytes)
        $savedText = $utf8.GetString($SavedBytes)
    } catch {
        return [pscustomobject]@{ Ok = $false; Reason = 'invalid_utf8_html' }
    }
    $sample = Get-Stage8InitialSample
    $sampleHtml = $sample.Replace('&', '&amp;').Replace('<', '&lt;').Replace('>', '&gt;').Replace("`n", '<br>')
    $sampleJson = '"' + $sample + '"'
    $idxHtml = $origText.IndexOf($sampleHtml, [StringComparison]::Ordinal)
    if ($idxHtml -lt 0) { return [pscustomobject]@{ Ok = $false; Reason = 'original_html_marker_missing' } }
    $idxJson = $origText.IndexOf($sampleJson, $idxHtml + $sampleHtml.Length, [StringComparison]::Ordinal)
    if ($idxJson -lt 0) { return [pscustomobject]@{ Ok = $false; Reason = 'original_json_marker_missing' } }

    $headBytes = $utf8.GetBytes($origText.Substring(0, $idxHtml))
    $betweenBytes = $utf8.GetBytes($origText.Substring($idxHtml + $sampleHtml.Length, $idxJson - ($idxHtml + $sampleHtml.Length)))
    $tailBytes = $utf8.GetBytes($origText.Substring($idxJson + $sampleJson.Length))

    $expHtml = $ExpectedProfile.Replace("`r`n", "`n").Replace("`r", "`n").Replace('&', '&amp;').Replace('<', '&lt;').Replace('>', '&gt;').Replace("`n", '<br>')
    $expHtmlBytes = $utf8.GetBytes($expHtml)

    if ($SavedBytes.Length -lt ($headBytes.Length + $expHtmlBytes.Length + $betweenBytes.Length + $tailBytes.Length + 2)) {
        return [pscustomobject]@{ Ok = $false; Reason = 'saved_too_short' }
    }
    # 1. Prefix (HEAD) exact byte match
    $savedHead = $SavedBytes[0..($headBytes.Length - 1)]
    if (-not [System.Linq.Enumerable]::SequenceEqual([byte[]]$savedHead, [byte[]]$headBytes)) {
        return [pscustomobject]@{ Ok = $false; Reason = 'untouched_head_modified' }
    }
    # 2. Edited HTML value exact byte match
    $htmlStart = $headBytes.Length
    $savedHtmlSlice = $SavedBytes[$htmlStart..($htmlStart + $expHtmlBytes.Length - 1)]
    if (-not [System.Linq.Enumerable]::SequenceEqual([byte[]]$savedHtmlSlice, [byte[]]$expHtmlBytes)) {
        return [pscustomobject]@{ Ok = $false; Reason = 'edited_html_value_mismatch' }
    }
    # 3. Middle (BETWEEN) exact byte match
    $betweenStart = $htmlStart + $expHtmlBytes.Length
    $savedBetween = $SavedBytes[$betweenStart..($betweenStart + $betweenBytes.Length - 1)]
    if (-not [System.Linq.Enumerable]::SequenceEqual([byte[]]$savedBetween, [byte[]]$betweenBytes)) {
        return [pscustomobject]@{ Ok = $false; Reason = 'untouched_between_modified' }
    }
    # 4. Suffix (TAIL) exact byte match
    $tailStart = $SavedBytes.Length - $tailBytes.Length
    $savedTail = $SavedBytes[$tailStart..($SavedBytes.Length - 1)]
    if (-not [System.Linq.Enumerable]::SequenceEqual([byte[]]$savedTail, [byte[]]$tailBytes)) {
        return [pscustomobject]@{ Ok = $false; Reason = 'untouched_tail_modified' }
    }
    # 5. Re-parse embedded <script id="character-sheet-data"> JSON and check edited value
    if ($savedText -cnotmatch '<script id="character-sheet-data" type="application/json">([\s\S]*?)</script>') {
        return [pscustomobject]@{ Ok = $false; Reason = 'json_script_missing' }
    }
    try {
        $parsed = $Matches[1] | ConvertFrom-Json -Depth 10
    } catch {
        return [pscustomobject]@{ Ok = $false; Reason = 'json_reparse_failed' }
    }
    if ($parsed.data.profile.basicSettings -cne $ExpectedProfile) {
        return [pscustomobject]@{ Ok = $false; Reason = 'json_profile_value_mismatch' }
    }
    return [pscustomobject]@{ Ok = $true; Reason = '' }
}

function Summarize-ResidualSamples {
    param([object[]]$Rows)
    $valid = @($Rows | Where-Object { $null -ne $_.ResidualFiles -and $null -ne $_.ResidualBytes })
    if ($valid.Count -eq 0) {
        return [pscustomobject]@{ Count = 0; Consistent = $false; FilesMin = $null; FilesMax = $null; BytesMin = $null; BytesMax = $null; MismatchRuns = @() }
    }
    $refFiles = [int]$valid[0].ResidualFiles
    $refBytes = [int64]$valid[0].ResidualBytes
    $mismatches = @($valid | Where-Object { [int]$_.ResidualFiles -ne $refFiles -or [int64]$_.ResidualBytes -ne $refBytes } | ForEach-Object { $_.Run })
    $filesStats = $valid | Measure-Object -Property ResidualFiles -Minimum -Maximum
    $bytesStats = $valid | Measure-Object -Property ResidualBytes -Minimum -Maximum
    return [pscustomobject]@{
        Count        = $valid.Count
        Consistent   = ($mismatches.Count -eq 0)
        FilesMin     = [int]$filesStats.Minimum
        FilesMax     = [int]$filesStats.Maximum
        BytesMin     = [int64]$bytesStats.Minimum
        BytesMax     = [int64]$bytesStats.Maximum
        MismatchRuns = $mismatches
    }
}

function New-Stage8SampleRow {
    param(
        [string]$Series,
        [int]$Run,
        [bool]$Warmup,
        [bool]$Ok,
        [string]$FailureReason,
        [string]$TerminationKind,
        [Nullable[double]]$WindowMs,
        [Nullable[double]]$ProfileEditMs,
        [Nullable[double]]$FocusDoneMs,
        [Nullable[double]]$PostMsgMs,
        [Nullable[double]]$InputReflectedMs,
        [Nullable[double]]$KeyToDraftMs,
        [Nullable[double]]$UneditedCloseMs,
        [Nullable[double]]$PostInputSampleAtMs,
        [Nullable[double]]$PostInputSinceInputMs,
        [Nullable[double]]$WorkingSetMiB,
        [Nullable[double]]$PrivateMiB,
        [Nullable[int]]$Handles,
        [Nullable[double]]$FixedSampleTargetMs,
        [Nullable[double]]$FixedSampleAtMs,
        [Nullable[bool]]$FixedSampleDelayed,
        [Nullable[double]]$FixedWorkingSetMiB,
        [Nullable[double]]$FixedPrivateMiB,
        [Nullable[int]]$FixedHandles,
        [Nullable[uint64]]$WriteIoOps,
        [Nullable[uint64]]$WriteIoBytes,
        [string]$IoCounterError,
        [int]$UiaRetries,
        [string]$UiaLastError,
        [int]$DraftRetries,
        [string]$DraftLastError,
        [Nullable[int]]$ResidualFiles,
        [Nullable[int64]]$ResidualBytes,
        [Nullable[int]]$ExitCode,
        [bool]$ForcedKill
    )
    [pscustomobject]@{
        Series                = $Series
        Run                   = $Run
        Warmup                = $Warmup
        Ok                    = $Ok
        FailureReason         = $FailureReason
        TerminationKind       = $TerminationKind
        WindowMs              = $WindowMs
        ProfileEditMs         = $ProfileEditMs
        FocusDoneMs           = $FocusDoneMs
        PostMsgMs             = $PostMsgMs
        InputReflectedMs      = $InputReflectedMs
        KeyToDraftMs          = $KeyToDraftMs
        UneditedCloseMs       = $UneditedCloseMs
        PostInputSampleAtMs   = $PostInputSampleAtMs
        PostInputSinceInputMs = $PostInputSinceInputMs
        WorkingSetMiB         = $WorkingSetMiB
        PrivateMiB            = $PrivateMiB
        Handles               = $Handles
        FixedSampleTargetMs   = $FixedSampleTargetMs
        FixedSampleAtMs       = $FixedSampleAtMs
        FixedSampleDelayed    = $FixedSampleDelayed
        FixedWorkingSetMiB    = $FixedWorkingSetMiB
        FixedPrivateMiB       = $FixedPrivateMiB
        FixedHandles          = $FixedHandles
        WriteIoOps            = $WriteIoOps
        WriteIoBytes          = $WriteIoBytes
        IoCounterError        = $IoCounterError
        UiaRetries            = $UiaRetries
        UiaLastError          = $UiaLastError
        DraftRetries          = $DraftRetries
        DraftLastError        = $DraftLastError
        ResidualFiles         = $ResidualFiles
        ResidualBytes         = $ResidualBytes
        ExitCode              = $ExitCode
        ForcedKill            = $ForcedKill
    }
}
