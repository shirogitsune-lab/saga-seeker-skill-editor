#Requires -Version 7.3
# Launch one interactive trial, retaining private evidence in ignored work/.
param(
    [Parameter(Mandatory)][ValidateSet('gpui','egui')][string]$Candidate,
    [Parameter(Mandatory)][ValidateSet(100,150)][int]$Scale,
    [Parameter(Mandatory)][ValidateSet('normal','contrast')][string]$Theme,
    [Parameter(Mandatory)][ValidateRange(1,3)][int]$Trial,
    [switch]$Trace
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
if ([Security.Principal.WindowsPrincipal]::new($identity).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Use a standard, non-elevated shell.'
}
$root = (Resolve-Path "$PSScriptRoot/../../work/r1a").Path
$exe = Get-Item -LiteralPath "$root/$Candidate-static/x86_64-pc-windows-msvc/release/examples/r1a.exe"
$case = New-Item -ItemType Directory -Path "$root/manual-$Candidate-$Scale-$Theme-$Trial-$([DateTime]::UtcNow.Ticks)"
$bin = New-Item -ItemType Directory -Path "$case/bin"
$cwd = New-Item -ItemType Directory -Path "$case/other"
$temp = New-Item -ItemType Directory -Path "$case/tmp"
$fixture = New-Item -ItemType Directory -Path "$temp/saga-r1a"
# Leave the destination absent until Save As has been tested.
$sample = Join-Path $fixture.FullName '日本語.txt'
$dest = Join-Path $bin.FullName 'r1a.exe'
Copy-Item -LiteralPath $exe.FullName -Destination $dest
$hash = (Get-FileHash -LiteralPath $dest).Hash
if ($hash -ne (Get-FileHash -LiteralPath $exe.FullName).Hash) { throw 'Copy mismatch' }
if ($Trial -eq 1) { $cwd = $bin }
$launcher = $dest
$arguments = @{}
if ($Trace) {
    $launcher = (Get-Item "${env:ProgramFiles(x86)}/Windows Kits/10/Debuggers/x64/cdb.exe").FullName
    # Continue past the initial breakpoint. At any later debugger stop, record
    # the exception and stacks before quitting this debug session only.
    'g', '.echo R1A_DEBUG_STOP', '.exr -1', '~* k 65', 'q' |
        Set-Content -LiteralPath "$case/debug.txt" -Encoding ascii
    $arguments.ArgumentList = "-sins -y `"$case`" -logo `"$case/modules.log`" -cf `"$case/debug.txt`" -G `"$dest`""
    $arguments.RedirectStandardOutput = "$case/debug-output.txt"
}
$path = Join-Path $case.FullName 'results.csv'
$rows = foreach ($item in '描画・選択・コピー・貼付','IME','Narrator・キーボード','DPI・表示・焦点','標準ダイアログ','単体動作') {
    [pscustomobject]@{
        Candidate=$Candidate; SHA256=$hash; RequestedScale=$Scale; RequestedTheme=$Theme
        Trial=$Trial; Trace=$Trace.IsPresent; Item=$item; ActualEnvironment=''
        Expected='trial.md'; Observed=''; Evidence=''; Minutes=''; Result='未判定'; Reason=''
    }
}
$rows | Export-Csv -LiteralPath $path -Encoding utf8BOM
"結果票 $path"
"保存先選択 → 取消 → 再表示を先に確認してください。実際の保存はありません。"
$oldTmp = $env:TMP
$oldTemp = $env:TEMP
try {
    $p = $null
    $env:TMP = $env:TEMP = $temp.FullName
    $p = Start-Process -FilePath $launcher -WorkingDirectory $cwd.FullName -PassThru -RedirectStandardError "$case/stderr.txt" @arguments
    [void]$p.Handle
    $answer = Read-Host '保存先の確認後は open で「日本語.txt」を用意。中止は stop。Enterのみなら画面を閉じるまで待ちます'
    if ($answer -eq 'open' -and !$p.HasExited) {
        [IO.File]::Open($sample, [IO.FileMode]::CreateNew).Dispose()
        '「開く」で日本語.txtを選択してください。'
    }
    if (!$p.HasExited -and ($answer -eq 'stop' -or !$p.WaitForExit(600000))) {
        "Interrupted or timed out" | Set-Content -LiteralPath "$case/exit.txt"
        throw 'Trial interrupted or timed out.'
    }
    "Launcher exit $($p.ExitCode)" | Set-Content -LiteralPath "$case/exit.txt"
    if ($Trace -and (Select-String -LiteralPath "$case/modules.log" -Pattern '^R1A_DEBUG_STOP\s*$' -Quiet)) {
        'Debugger stopped' | Add-Content -LiteralPath "$case/exit.txt"
        throw 'Debugger stopped. Check modules.log and stderr.txt.'
    }
    if ($p.ExitCode -ne 0) { throw "Launcher exit $($p.ExitCode)" }
} finally {
    $env:TMP = $oldTmp
    $env:TEMP = $oldTemp
    if ($p) {
        if (!$p.HasExited) { $p.Kill() }
        $p.Dispose()
    }
}
