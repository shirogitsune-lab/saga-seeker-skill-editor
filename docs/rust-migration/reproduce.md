# R1-Aの再現手順

[再開案内](README.md)で担当と実行許可を確認し、[結果](r1a.md)にない証跡を優先する。自動実行で手動の合格を代替しない。R1-Bの性能測定や製品の配布は含めない。

## 再構築が必要な場合

MSVCのx64開発環境を有効にした新しいPowerShell 7.3以降で、リポジトリ直下から実行する。既存ログがあれば先にローカルで区別して保全する。R0のツール導入済み環境を使い、グローバル設定は変更しない。通常CRTをdynamic、静的をstaticとする。

```powershell
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = (Get-Location).Path
$logs = "$root/work/r1a"
New-Item -ItemType Directory -Force -Path $logs | Out-Null
$env:Path = "$root/work/tools/bin;$env:Path"
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_PROFILE_RELEASE_LTO = 'thin'
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '1'
$env:CARGO_PROFILE_RELEASE_STRIP = 'symbols'
$target = 'x86_64-pc-windows-msvc'
foreach ($c in 'gpui','egui') {
    Push-Location "experiments/$c"
    try {
        rustc -Vv
        cargo -V
        "$env:VCToolsVersion $env:WindowsSDKVersion"
        cargo fetch --locked --target $target
        cargo fmt --all -- --check
        cargo clippy --offline --locked --all-targets --all-features -- -D warnings
        cargo test --offline --locked --example r1a
        cargo deny --locked --offline --config ../deny.toml check licenses bans sources
        cargo audit --no-fetch --stale --json > "$logs/$c-audit.json"
        foreach ($mode in 'static','dynamic') {
            $stem = "$logs/$c-$mode"
            $env:CARGO_TARGET_DIR = $stem
            $env:CARGO_BUILD_JOBS = '5'
            $sign = if ($mode -eq 'static') { '+' } else { '-' }
            $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = "-C target-feature=${sign}crt-static"
            cargo rustc --locked --offline --release --target $target --example r1a -- --print link-args *> "$stem.log"
            $exe = "$stem/$target/release/examples/r1a.exe"
            Get-FileHash -LiteralPath $exe
            dumpbin /imports $exe > "$stem-imports.txt"
            dumpbin /headers $exe | Select-String 'Delay Import'
        }
    } finally {
        $env:CARGO_TARGET_DIR = $null
        $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = $null
        Pop-Location
    }
}
```

保存DBでの監査は履歴の再現用。更新したDBでの判定は別記録にする。releaseのopt-levelは既定の3。最終リンク引数、通常・遅延インポート、同伴資材、実ロードを照合する。開発機での観測には次を使う。対話窓を起動し各3回閉じるため、手動入力と並行しない。観測スクリプトは異常時に自分が起動した合成試験プロセスだけを終了する。

```powershell
foreach ($c in 'gpui','egui') {
    foreach ($mode in 'static','dynamic') {
        ./experiments/r1a/observe.ps1 -Candidate $c -Crt $mode
    }
}
```

## 開発者の実機確認

1. [試験票](trial.md)の時間枠、各行の中止条件、記録欄を先に確認する。標準権限のWindows 11とMicrosoft IMEを使う。100%と150%それぞれで両候補同じ手順を3回。表示設定や支援技術の変更は開発者が行う。実シート・実設定・私用のクリップボード履歴は使用しない。
2. 試験ごとに空の `work/r1a/<試行ID>/r1a/dialog` を作る。そこを作業ディレクトリにして `work/r1a/<候補>-static/x86_64-pc-windows-msvc/release/examples/r1a.exe` を絶対パスで起動する。既存の個人ファイルのある場所は使わない。各行の初めに窓を開き直す。
3. 描画は入力欄の幅を狭めて折り返し、全選択・コピー・消去・貼付後に「文字を確認」で「全文一致」を確認する。結合濁点や補助漢字も目視する。「日本語のみ一致」は全文試験の失敗。IMEはメモ帳対照を先に行い、試験票の行頭・末尾操作と取消を確認する。「日本語」だけを残す試験では「日本語のみ一致」を期待する。
4. ダイアログは空の試験場所で「名前を付けて保存」から日本語.txtを選び「選択」とファイル未作成を確認する。その後に空の日本語.txtを新規作成して「開く」でも同様に確認する。両方で取消、再表示、所有窓、焦点、本文の不変を確認する。Narratorは入力を空にして「文字を確認」で「入力してください」を発生させ、順方向・逆方向の読み上げと訂正後の結果を確認する。
5. クリーン試験は別の復元可能な環境とドライバーを確保できた場合だけ行う。静的版のEXEだけを渡し、試行ごとに初期状態へ戻す。100%で各3回、オフライン起動から入力まで30秒、終了まで10秒の上限を守る。観測スクリプトや開発ツールを導入しない。全項目で試験票の証跡が揃うまで総合合格を出さない。
