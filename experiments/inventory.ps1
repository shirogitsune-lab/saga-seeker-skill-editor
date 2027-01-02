# Run from a probe directory with the pinned cargo subcommands on PATH.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$target = 'x86_64-pc-windows-msvc'
$name = Split-Path $PWD -Leaf
$dir = New-Item -Force -ItemType Directory -Path "$PSScriptRoot/../work/$name"
$notice = Join-Path $dir.FullName 'notices.txt'
$meta = cargo metadata --locked --format-version 1 --filter-platform $target | ConvertFrom-Json
cargo tree --locked -e features --target $target > "$dir/features.txt"
cargo tree --locked -d --target $target > "$dir/duplicates.txt"
cargo about generate --locked --fail --config ../about.toml -o $notice ../notices.hbs
if (!(Get-Item $notice).Length) { throw 'Empty notice' }
if ($name -eq 'slint') {
    # cargo-about cannot locate this custom license automatically.
    $slint = $meta.packages | Where-Object name -eq slint
    $terms = Join-Path (Split-Path $slint.manifest_path) 'LICENSES/LicenseRef-Slint-Royalty-free-2.0.md'
    if ((Get-FileHash $terms).Hash -ne '5167F5056E850419106AB6265EFBDCA7CBA4D99C849D1445CA0BBF6A1E2315FE') {
        throw 'Review changed Slint terms'
    }
    $meta.packages | Where-Object license -Match 'LicenseRef-Slint-Royalty-free-2.0' |
        ForEach-Object { "$($_.name) $($_.version)" } | Add-Content $notice
    Get-Content $terms -Raw | Add-Content $notice
}
cargo cyclonedx --format json --spec-version 1.5 --target $target
$bom = Get-Content "r0-$name.cdx.json" -Raw | ConvertFrom-Json
if ($bom.metadata.component.name -ne "r0-$name" -or !$bom.components.Count) {
    throw 'Missing or unexpected SBOM root'
}
Get-FileHash "target/debug/r0-$name.exe", "r0-$name.cdx.json", $notice, 'Cargo.lock' |
    Select-Object Hash, @{Name='File'; Expression={Split-Path $_.Path -Leaf}} |
    Export-Csv "$dir/hashes.csv"
