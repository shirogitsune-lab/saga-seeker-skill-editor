#Requires -Version 7.3
param(
    [switch]$DeviceLoss,
    [string]$ExePath = '',
    [string]$ExpectedSha256 = '',
    [string]$WorkDir = ''
)
$ErrorActionPreference = 'Stop'
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
if ([Security.Principal.WindowsPrincipal]::new($identity).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw '標準権限で実行してください。'
}

$rootBase = if ([string]::IsNullOrWhiteSpace($WorkDir)) {
    Join-Path $PSScriptRoot '../../work/r1b'
} else {
    $WorkDir
}
if (!(Test-Path -LiteralPath $rootBase)) {
    New-Item -ItemType Directory -Force -Path $rootBase | Out-Null
}
$root = (Resolve-Path -LiteralPath $rootBase).Path

if ($DeviceLoss) {
    $testPathFile = Join-Path $root 'test-path.txt'
    if (!(Test-Path -LiteralPath $testPathFile -PathType Leaf)) {
        throw "Diagnostic test path file not found: $testPathFile"
    }
    $source = (Resolve-Path -LiteralPath (Get-Content -LiteralPath $testPathFile -Raw).Trim()).Path
    if (!$source.StartsWith("$root\target\") -or (Split-Path $source -Leaf) -notmatch '^r1b-[0-9a-f]+\.exe$') {
        throw 'Unexpected diagnostic executable'
    }
    $actualHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $source).Hash
    if (![string]::IsNullOrWhiteSpace($ExpectedSha256)) {
        if ($ExpectedSha256 -notmatch '^[0-9A-Fa-f]{64}$') {
            throw "Invalid ExpectedSha256 format: $ExpectedSha256"
        }
        if ($actualHash -ine $ExpectedSha256) {
            throw "Diagnostic EXE SHA-256 mismatch: expected=$ExpectedSha256 actual=$actualHash"
        }
    }
} else {
    # AUD-26: Require explicit EXE path and build-confirmed SHA-256; launch the exact verified path.
    if ([string]::IsNullOrWhiteSpace($ExePath)) {
        throw 'ExePath is required for normal launch (pass -ExePath and -ExpectedSha256).'
    }
    if ([string]::IsNullOrWhiteSpace($ExpectedSha256)) {
        throw 'ExpectedSha256 is required for normal launch (pass -ExePath and -ExpectedSha256).'
    }
    if ($ExpectedSha256 -notmatch '^[0-9A-Fa-f]{64}$') {
        throw "Invalid ExpectedSha256 format: $ExpectedSha256"
    }
    if (!(Test-Path -LiteralPath $ExePath -PathType Leaf)) {
        throw "Target EXE not found: $ExePath"
    }
    $source = (Resolve-Path -LiteralPath $ExePath).Path
    $actualHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $source).Hash
    if ($actualHash -ine $ExpectedSha256) {
        throw "Target EXE SHA-256 mismatch: expected=$ExpectedSha256 actual=$actualHash"
    }
}

$case = New-Item -ItemType Directory (Join-Path $root "trial-$([guid]::NewGuid())")
$start = [Diagnostics.ProcessStartInfo]::new($source)
$start.UseShellExecute = $false
$start.WorkingDirectory = $case.FullName
$start.Environment['TMP'] = $start.Environment['TEMP'] = $case.FullName
$start.RedirectStandardError = $true
$start.CreateNoWindow = $true
if ($DeviceLoss) {
    $start.Environment['R1B_DISPOSABLE'] = '1'
    $start.Arguments = '--ignored --exact keyboard::terminal_device_loss --nocapture'
}
$log = Join-Path $case.FullName 'session.txt'
"EXE $source / SHA256 $actualHash / start $(Get-Date -Format o)" | Tee-Object -FilePath $log
"試験用フォルダー $($case.FullName)"
$p = [Diagnostics.Process]::Start($start)
try {
    $errors = $p.StandardError.ReadToEndAsync()
    if ($DeviceLoss -and !$p.WaitForExit(30000)) { $p.Kill(); throw 'Diagnostic timeout' }
    $p.WaitForExit()
    "exit $($p.ExitCode) / end $(Get-Date -Format o)" | Tee-Object -FilePath $log -Append
    if ($p.ExitCode -eq 0) {
        if ($DeviceLoss) { throw 'Injection missing' }
        return
    }
    $lost = $errors.GetAwaiter().GetResult().Contains('Device lost:')
    if ($lost) { '描画を復旧できず終了しました。再起動前に入力の控えを確認してください。' }
    elseif ($p.ExitCode -ne 1) { '予期せず終了しました。再起動前に入力の控えを確認してください。' }
    # Only consider complete UTF-8 records from the new process directory.
    $utf8 = [Text.UTF8Encoding]::new($false,$true)
    $best = $null
    foreach ($file in Get-ChildItem "$($case.FullName)/r1b-*/draft-?.txt" -File) {
        if ($file.Length -gt 1048608 -or $file.LinkType) { continue }
        try { $record = [IO.File]::ReadAllText($file.FullName,$utf8) } catch { continue }
        if ($record -cmatch '\A([0-9]{1,19}) ([0-9]{1,7})\n([\s\S]*)\z' -and
            $utf8.GetByteCount($Matches[3]) -eq [int]$Matches[2] -and
            (!$best -or [uint64]$Matches[1] -gt $best.Id)) {
            $best = @{Id=[uint64]$Matches[1]; Path=$file.FullName; Text=$Matches[3]}
        }
    }
    if ($best) { "控えの2行目以降を開いてコピーしてください。 $($best.Path)" }
    elseif ($p.ExitCode -ne 1) { '完全な控えがありません。試験用フォルダーを保全してください。' }
    if ($DeviceLoss) {
        $original = @(Get-ChildItem "$($case.FullName)/r1b-*/original.html" -File)
        if ($p.ExitCode -ne 73 -or !$lost -or $best.Text -cne '未保存🙂' -or $original.Count -ne 1 -or
            (Get-FileHash $original[0].FullName).Hash -ne 'ca06854f49eeb6a03e4d8fbdfa1edd079283a3ef984c2619f4a09372b331f9a0') {
            throw 'Device loss or recovery mismatch'
        }
        'Device loss recovery OK'
    } else { exit $p.ExitCode }
} finally {
    $p.Dispose()
}
