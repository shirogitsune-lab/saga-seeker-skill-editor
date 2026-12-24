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
        [ulong]$WriteBytes,
        [int]$Win32Error = 0
    )
    if (-not $Succeeded) {
        return [pscustomobject]@{
            WriteIoOps    = $null
            WriteIoBytes  = $null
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

function Test-ValidDraftRecord {
    param(
        [string]$RawText,
        [string]$ExpectedSubstring
    )
    if ([string]::IsNullOrEmpty($RawText)) { return $false }
    $utf8 = [Text.UTF8Encoding]::new($false, $true)
    if ($RawText -cmatch '\A([0-9]{1,19}) ([0-9]{1,7})\n([\s\S]*)\z') {
        $rev = [uint64]$Matches[1]
        $declared = [int]$Matches[2]
        $body = $Matches[3]
        if ($rev -ge 1 -and $utf8.GetByteCount($body) -eq $declared -and $body.Contains($ExpectedSubstring)) {
            return $true
        }
    }
    return $false
}

function Read-DraftFileDirect {
    param(
        [string]$FilePath,
        [string]$ExpectedSubstring
    )
    $utf8 = [Text.UTF8Encoding]::new($false, $true)
    $fs = [IO.FileStream]::new($FilePath, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
    try {
        $sr = [IO.StreamReader]::new($fs, $utf8)
        $txt = $sr.ReadToEnd()
    } finally {
        $fs.Dispose()
    }
    return (Test-ValidDraftRecord -RawText $txt -ExpectedSubstring $ExpectedSubstring)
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
        [Nullable[double]]$WorkingSetMiB,
        [Nullable[double]]$PrivateMiB,
        [Nullable[int]]$Handles,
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
        Series           = $Series
        Run              = $Run
        Warmup           = $Warmup
        Ok               = $Ok
        FailureReason    = $FailureReason
        TerminationKind  = $TerminationKind
        WindowMs         = $WindowMs
        ProfileEditMs    = $ProfileEditMs
        FocusDoneMs      = $FocusDoneMs
        PostMsgMs        = $PostMsgMs
        InputReflectedMs = $InputReflectedMs
        KeyToDraftMs     = $KeyToDraftMs
        UneditedCloseMs  = $UneditedCloseMs
        WorkingSetMiB    = $WorkingSetMiB
        PrivateMiB       = $PrivateMiB
        Handles          = $Handles
        WriteIoOps       = $WriteIoOps
        WriteIoBytes     = $WriteIoBytes
        IoCounterError   = $IoCounterError
        UiaRetries       = $UiaRetries
        UiaLastError     = $UiaLastError
        DraftRetries     = $DraftRetries
        DraftLastError   = $DraftLastError
        ResidualFiles    = $ResidualFiles
        ResidualBytes    = $ResidualBytes
        ExitCode         = $ExitCode
        ForcedKill       = $ForcedKill
    }
}
