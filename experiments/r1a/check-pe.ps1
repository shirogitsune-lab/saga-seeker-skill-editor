#Requires -Version 7.3
param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][string]$LinkLog
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$path = (Get-Item -LiteralPath $Exe).FullName
$log = Get-Content -Raw -LiteralPath $LinkLog
if (!$log -or $log -notmatch '/defaultlib:libcmt\b' -or $log -match '/defaultlib:msvcrt\b') {
    throw 'Expected an MSVC static CRT link. Check the release link log.'
}
$dumpbin = (Get-Command dumpbin.exe -ErrorAction SilentlyContinue).Source
if (!$dumpbin) {
    $finder = "${env:ProgramFiles(x86)}/Microsoft Visual Studio/Installer/vswhere.exe"
    $vs = & $finder -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    $tools = Get-Content -LiteralPath "$vs/VC/Auxiliary/Build/Microsoft.VCToolsVersion.default.txt" -First 1
    $dumpbin = "$vs/VC/Tools/MSVC/$($tools.Trim())/bin/Hostx64/x64/dumpbin.exe"
}
$headers = & $dumpbin /headers $path
if (!($headers -match '^\s*0\s+\[\s*0\]\s+RVA \[size\] of Delay Import Directory')) {
    throw 'Missing or nonempty delay import directory. Inspect before accepting.'
}
# The two Windows x64 probes only. New imports require provenance review.
$allowed = @(
    'advapi32.dll', 'api-ms-win-core-synch-l1-2-0.dll',
    'api-ms-win-core-winrt-error-l1-1-0.dll', 'api-ms-win-core-winrt-l1-1-0.dll',
    'api-ms-win-shcore-scaling-l1-1-1.dll', 'bcryptprimitives.dll', 'combase.dll',
    'comctl32.dll', 'd3d11.dll', 'dcomp.dll', 'dwmapi.dll', 'dwrite.dll', 'dxgi.dll',
    'gdi32.dll', 'gdiplus.dll', 'icuuc.dll', 'imm32.dll', 'kernel32.dll', 'ntdll.dll',
    'ole32.dll', 'oleaut32.dll', 'opengl32.dll', 'shell32.dll', 'uiautomationcore.dll',
    'user32.dll', 'userenv.dll', 'uxtheme.dll', 'winmm.dll'
)
$imports = & $dumpbin /imports $path
$names = @($imports | Where-Object { $_ -match '^    \S.*\.dll\s*$' } |
    ForEach-Object { $_.Trim() } | Sort-Object -Unique)
$descriptors = @($imports -match 'Import Address Table\s*$')
if ($names -notcontains 'kernel32.dll' -or $descriptors.Count -ne @($imports -match '^    \S.*\.dll\s*$').Count) {
    throw 'Unrecognized dumpbin output or missing import names'
}
foreach ($name in $names) {
    if ($name -notin $allowed) { throw "Unreviewed import $name" }
}
[pscustomobject]@{ SHA256=(Get-FileHash -LiteralPath $path).Hash; Imports=$names.Count; DelayImports=0 }
