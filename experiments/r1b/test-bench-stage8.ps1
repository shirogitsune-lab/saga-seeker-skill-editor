#Requires -Version 7.3
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/bench-stage8.ps1" -LoadFunctionsOnly

# 1. Zero valid samples -> null (no stats emitted)
if ($null -ne (Get-Stage8Stats -Values @())) { throw 'Expected null stats for empty sample list' }

# 2. Ceiling-rank p95 and median check
$s = Get-Stage8Stats -Values @(10, 20, 30, 40, 50, 60, 70, 80, 90, 100)
if ($s.Count -ne 10 -or $s.Median -ne 55 -or $s.Min -ne 10 -or $s.Max -ne 100 -or $s.P95 -ne 100) {
    throw "Unexpected stats: $($s | ConvertTo-Json -Compress)"
}

# 3. Missing edit / search-only / ambiguous edits -> must return null (never fallback to WindowMs)
if ($null -ne (Select-ProfileEditControl -EditControls @())) { throw 'Empty edits must return null' }
$searchOnly = @([pscustomobject]@{ Name = '場所を検索'; Element = 's' })
if ($null -ne (Select-ProfileEditControl -EditControls $searchOnly)) { throw 'Search-only edit must return null' }
$ambiguous = @(
    [pscustomobject]@{ Name = '基本設定'; Element = 'a' },
    [pscustomobject]@{ Name = '基本設定'; Element = 'b' }
)
if ($null -ne (Select-ProfileEditControl -EditControls $ambiguous)) { throw 'Ambiguous profile edits must return null' }
$both = @(
    [pscustomobject]@{ Name = '場所を検索'; Element = 's' },
    [pscustomobject]@{ Name = '基本設定'; Element = 'p' }
)
$picked = Select-ProfileEditControl -EditControls $both
if ($null -eq $picked -or $picked.Element -ne 'p') { throw 'Failed to select profile edit' }

# 4. GetProcessIoCounters failure -> missing (null), not 0
$ioFail = Convert-IoCountersResult -Succeeded $false -WriteOps 99 -WriteBytes 999
if ($null -ne $ioFail.WriteIoOps -or $null -ne $ioFail.WriteIoBytes) { throw 'Failed IO counter must be null' }
$ioOk = Convert-IoCountersResult -Succeeded $true -WriteOps 12 -WriteBytes 2048
if ($ioOk.WriteIoOps -ne 12 -or $ioOk.WriteIoBytes -ne 2048) { throw 'Valid IO counter mismatch' }

# 5. Incremental CSV append preserves earlier rows even when a later trial fails
$tmpCsv = Join-Path ([IO.Path]::GetTempPath()) "stage8-selftest-$([guid]::NewGuid()).csv"
try {
    $r1 = New-Stage8SampleRow -Series 'startup_input' -Run 1 -Warmup $false -Ok $true -FailureReason '' `
        -WindowMs 3.0 -ProfileEditMs 120.0 -InputReflectedMs 150.0 -UneditedCloseMs $null `
        -WorkingSetMiB 60.0 -PrivateMiB 78.0 -Handles 560 -WriteIoOps 11 -WriteIoBytes 2000 `
        -ResidualFiles $null -ResidualBytes $null -ExitCode 0 -ForcedKill $false
    $r2 = New-Stage8SampleRow -Series 'startup_input' -Run 2 -Warmup $false -Ok $false -FailureReason 'timeout_input_reflection' `
        -WindowMs 3.2 -ProfileEditMs 125.0 -InputReflectedMs $null -UneditedCloseMs $null `
        -WorkingSetMiB $null -PrivateMiB $null -Handles $null -WriteIoOps $null -WriteIoBytes $null `
        -ResidualFiles $null -ResidualBytes $null -ExitCode 1 -ForcedKill $true
    $r1 | Export-Csv -LiteralPath $tmpCsv -Append
    $r2 | Export-Csv -LiteralPath $tmpCsv -Append
    $loaded = @(Import-Csv -LiteralPath $tmpCsv)
    if ($loaded.Count -ne 2 -or $loaded[0].Ok -ne 'True' -or $loaded[1].Ok -ne 'False' -or $loaded[1].InputReflectedMs -ne '') {
        throw 'Incremental CSV append verification failed'
    }
} finally {
    Remove-Item -LiteralPath $tmpCsv -ErrorAction SilentlyContinue
}

Write-Output 'TEST_BENCH_STAGE8_OK'
