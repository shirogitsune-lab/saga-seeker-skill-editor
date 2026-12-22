#Requires -Version 7.3
param([switch]$DeviceLoss)
$ErrorActionPreference = 'Stop'
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
if ([Security.Principal.WindowsPrincipal]::new($identity).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw '標準権限で実行してください。'
}
$root = (Resolve-Path "$PSScriptRoot/../../work/r1b").Path
$source = "$root/target/x86_64-pc-windows-msvc/release/examples/r1b.exe"
if ($DeviceLoss) {
    $source = (Resolve-Path -LiteralPath (Get-Content "$root/test-path.txt")).Path
    if (!$source.StartsWith("$root\target\") -or (Split-Path $source -Leaf) -notmatch '^r1b-[0-9a-f]+\.exe$') {
        throw 'Unexpected diagnostic executable'
    }
}
$case = New-Item -ItemType Directory "$root/trial-$([guid]::NewGuid())"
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
$log = "$case/session.txt"
"SHA256 $((Get-FileHash $source).Hash) / start $(Get-Date -Format o)" | Tee-Object -FilePath $log
"試験用フォルダー $case"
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
    foreach ($file in Get-ChildItem "$case/r1b-*/draft-?.txt" -File) {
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
        $original = @(Get-ChildItem "$case/r1b-*/original.html" -File)
        if ($p.ExitCode -ne 73 -or !$lost -or $best.Text -cne '未保存🙂' -or $original.Count -ne 1 -or
            (Get-FileHash $original[0].FullName).Hash -ne 'ca06854f49eeb6a03e4d8fbdfa1edd079283a3ef984c2619f4a09372b331f9a0') {
            throw 'Device loss or recovery mismatch'
        }
        'Device loss recovery OK'
    } else { exit $p.ExitCode }
} finally {
    $p.Dispose()
}
