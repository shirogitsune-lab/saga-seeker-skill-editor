# 実験の再現手順

R1-Bは[試験票](trial.md)の代表条件と手動回数を使う。以下のR1-A手順は照合専用。egui比較と反復は終了した。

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
            if ($mode -eq 'static') {
                ../r1a/check-pe.ps1 -Exe $exe -LinkLog "$stem.log"
            }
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

## GPUI Kitのダイアログ回帰試験

標準権限の対話デスクトップで静的版をビルド後、他の実機試験とは別に `./experiments/r1a/dialog-regression.ps1` を実行する。対象はGPUI Kitの通常の1行版。入力欄にフォーカスしてからマウスメッセージで文字確認、保存、開く、保存の順に操作し、各回の所有・取消・親の再有効化を検査する。操作は30秒、終了待ちは5秒。異常時は自分で起動した試作と試験ジョブだけを停止する。自動試験は実機操作の合否に使わない。

## 開発者の実機確認

**12月18日15:18の異常は修正後の両条件で再発なし。** [実機記録](r1a.md)を参照し、以後は未確認の個別操作だけを補う。以下は再現が必要な場合の手順。[修正後のSHA](r1a.md)を確認し、GPUI Kitの100%・通常表示で下のコマンドを使う。試験文を編集欄でもう1行繰り返し、マウスで「文字を確認」→「不一致」→「名前を付けて保存」と進む。数秒待ってからダイアログを操作し、取消、本文2行の保持、親への焦点復帰、再表示を記録する。同じ条件で `-Trace` を外した試行も分けて記録する。異常が再発したらそこで止め、既存の試験票は上書きしない。

PowerShellの入力待ちで中止するときは `stop` と入力する。Enterのみでは試作の終了を待つ。回答後の待ち時間は最大10分。Trace中の例外停止ではCDBが例外とスタックを記録して終了する。入力待ちが残る場合はEnterを押し、exit.txt、stderr.txt、Trace時のmodules.logを保全する。Debugger stopped は異常として扱う。

[改訂後の結果](r1a.md)の静的版SHAを照合する。下記はリポジトリ直下の標準権限のPowerShell 7.3以降で、1候補・1条件・1試行を起動する例。画面を閉じてから次を起動する。既存のCDBを利用できる場合は `-Trace` で起動前から終了までのロードを記録する。CDBがない場合はこの引数を外し、ロードの証跡は未取得として扱う。

```powershell
./experiments/r1a/manual.ps1 -Candidate gpui -Scale 100 -Theme normal -Trial 1 -Trace
./experiments/r1a/manual.ps1 -Candidate egui -Scale 100 -Theme normal -Trial 1 -Trace
```

[ランチャー](../../experiments/r1a/manual.ps1)は毎回新しい `work/r1a/manual-*/` にEXEだけのbin、作業場所、試験入力用の一時領域、未判定のresults.csvを用意する。1回目の作業場所はbin、2・3回目は別の空フォルダー。引数は記録用で、OS設定は変更しない。開発者はチャットで「候補、項目別の結果、異常時の操作と現象、所要分」を回答する。担当AIは候補・SHA・条件・試行・Trace・時刻を照合し、該当する行だけをローカルCSVへ転記する。複数記録の対応が曖昧なら断定しない。原票とログを残し、既確認範囲、未判定理由、証跡を分ける。未申告時間は空欄のままにする。生ログや個人パスを公開しない。CDBの終了値とアプリの終了値は区別する。

絵文字も試験文に残す。色や装飾の違いは採点せず、コピー・貼り付け後の符号列、編集していない部分の保持、異常終了の有無を区別して記録する。[Unicode保全の条件](decision.md)を参照する。

### 初回の実機試験

1. [試験票](trial.md)の残り時間と中止条件を確認する。Windows 11のMicrosoft IMEでメモ帳の再変換を先に試す。対照不能ならIME行を止める。両候補で100%・通常テーマ・Trial 1から始める。各項目の案内は一度に一つとし、有効な記録のある操作は繰り返さない。実シート、既存の設定値、私用のクリップボード履歴は使用しない。 半角Aの前と後ろに「にほんご」を手入力する。各位置で未確定表示、Spaceによる候補位置、Enterで「日本語」が1回だけ確定することを確認する。末尾でさらに変換してEscで取り消し、末尾の「日本語」をメモ帳と同じ操作で再変換して「日本語」に戻す。焦点を移して戻した後も「日本語A日本語」を保つ。この本文で「文字を確認」の「不一致」は正常。
2. 描画は入力欄の幅を狭めて折り返し、全選択・コピー・消去・貼付後に「文字を確認」で「全文一致」を確認する。結合濁点や補助漢字も目視する。「日本語のみ一致」は全文試験の失敗。「日本語」だけを残す試験では「日本語のみ一致」を期待する。
3. 標準ダイアログの試験では最初に「名前を付けて保存」で日本語.txtを選択し、「選択」とファイル未作成を確認する。取消・再表示も試す。ランチャーのPowerShellに `open` と入力すると空の日本語.txtが試験場所にできる。「開く」で選択・取消・再表示を試す。どちらも所有窓、焦点復帰、本文の不変を確認する。実際のシート保存は行わない。
4. TabとShift+Tabで編集欄と3ボタンを往復し、現在の焦点を識別する。編集欄でCtrl+A、Deleteを押し、Tabで「文字を確認」へ移ってSpaceで実行する。「入力してください」を確認し、Shift+Tabで欄に戻って「日本語」を入力・確定する。再び同じボタンを実行して「日本語のみ一致」を確認する。マウスに頼った箇所、焦点の欠けや移動不能を記録する。倍率とテーマごとに選択・文字の欠けも確認する。[決定](decision.md)によりナレーターの起動は不要。旧CSVの「Narrator・キーボード」は原票を残し、キーボード操作の証跡だけを照合する。
5. [機械検査と隔離条件](delivery.md)に従い、各経路のmodules.logのModLoadを全件照合する。ファイル名だけの行は実体を別途確認し、実パス、署名、製品情報、配布元が未解明なら保留する。オフライン・GPU障害等は安全に確認できる環境に限る。隔離試験が必要な場合は初期状態を毎回復元し、100%で原則1回、入力まで30秒、終了まで10秒を上限とする。R6では正式候補を改めて検証する。
