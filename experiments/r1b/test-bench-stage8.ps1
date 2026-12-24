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

# 5. AUD-21: Draft header & byte-length validation rejects truncated/empty/unmatched drafts
if (Test-ValidDraftRecord -RawText '' -ExpectedSubstring 'Z') { throw 'Empty draft must fail' }
if (Test-ValidDraftRecord -RawText "1 10`nZ" -ExpectedSubstring 'Z') { throw 'Truncated draft must fail' }
if (Test-ValidDraftRecord -RawText "0 1`nZ" -ExpectedSubstring 'Z') { throw 'Rev 0 must fail' }
if (Test-ValidDraftRecord -RawText "1 3`nabc" -ExpectedSubstring 'Z') { throw 'Missing Z must fail' }
if (!(Test-ValidDraftRecord -RawText "1 4`nZabc" -ExpectedSubstring 'Z')) { throw 'Valid draft must pass' }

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

# 7. AUD-19 & AUD-22: Target EXE verification + existing CSV protection (never overwrite!)
$tmpDir = New-Item -ItemType Directory -Force -Path (Join-Path ([IO.Path]::GetTempPath()) "stage8-aud22-$([guid]::NewGuid().ToString('N'))")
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

    # CLI compare-profile-perf.ps1 must fail non-zero and preserve existing CSV
    $proc = Start-Process -NoNewWindow -PassThru -Wait -FilePath 'pwsh' -ArgumentList @(
        '-NoProfile', '-File', "$PSScriptRoot/compare-profile-perf.ps1",
        '-BeforeExe', $dummyExe, '-BeforeSha256', $goodHash,
        '-AfterExe', $dummyExe, '-AfterSha256', $goodHash,
        '-OutputCsv', $existingCsv, '-Runs', '1'
    )
    if ($proc.ExitCode -eq 0) { throw 'compare-profile-perf.ps1 must fail on existing CSV' }
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $existingCsv).Hash -ne $origHash) {
        throw 'compare-profile-perf.ps1 modified existing CSV!'
    }
} finally {
    Remove-Item -Recurse -Force -LiteralPath $tmpDir.FullName -ErrorAction SilentlyContinue
}

Write-Output 'TEST_BENCH_STAGE8_OK'
