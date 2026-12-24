# 実験の再現手順

<a id="manual-ad"></a>

## 2026-12-23　先行残件の実機確認票

[今回の試験結果](trial.md#current-ad)を参照する。Windows 11 x64・標準権限・PowerShell 7.3以降で専用worktree直下から開始する。対象は `work/r1b/target/x86_64-pc-windows-msvc/release/examples/r1b.exe`。下のSHA-256と一致しない場合は起動せず対象を照合する。

```powershell
$exe = 'work/r1b/target/x86_64-pc-windows-msvc/release/examples/r1b.exe'
if ((Get-FileHash -LiteralPath $exe).Hash -ne '42658AD9C939A01E7BF539557776444B36A31C949A0E8A9145A2AD264CF82F24') { throw '試験版が異なります' }
pwsh -NoProfile -File ./experiments/r1b/trial.ps1
```

合成データだけを使う。確認済みの操作を除き一度の起動にまとめる。正常確認は有効な既存記録を含め原則1回、理由を記録しても合計3回まで。未用意の表示環境は未判定とする。原本の変化、本文消失、二重保存のおそれがあれば該当作業を止め、本文と試験フォルダーを保全する。

| 条件 | 操作と期待結果 | 実測・残件（2026-12-24時点） |
|---|---|---|
| ライト100% | Microsoft IMEで変換・候補選択・確定・取消・再変換。変換中の主窓終了を保留し、TabとShift+TabはIMEを妨げず、確定後は順逆移動する。空欄で「文字を確認」を押し、キーボードだけで訂正。合成長文と `ｶﾅ・が・𠮷・🙂` を貼り付け、選択とコピーで欠落・重複・意図しない合成や空白がない | 未判定（実施有無不明。総合所見では操作範囲に問題なし） |
| 二窓・画像 | 場所をドラッグし表示順を確認。別窓で変換・切替・取消、同一本文とUndo／Redo、拡縮・中央切り抜き・取消を確認する。別窓が開いたまま主窓を閉じても終了しない。別窓を閉じる | 未判定（実施有無不明。総合所見では操作範囲に問題なし） |
| 表示 | ダーク150%は配置、可読性と候補位置、200%は切れ・重なり・はみ出し、ハイコントラストは選択、焦点とエラーの識別だけを確認。日本語や代替字形、回収案内が読めた範囲を記録。未表示の通知を再現するための障害は起こさない | 未判定（実施有無不明。実ドライバー障害の再現は対象外・未実施確定） |
| 取消・失敗後の焦点 | 変更した本文で終了確認から「別名保存」を選び、Escで戻る。本文、焦点、Undo／Redoを確認。専用フォルダー内の未使用名 `other.html` を選ぶと保存を拒否し、本文・履歴を保持し、再度閉じても確認が出る。個人ファイルや既存ファイルは選ばない | 未判定（実施有無不明。総合所見では操作範囲に問題なし） |
| キーだけで保存 | 最後にキーボードで試験用フォルダーの `edited.html` に別名保存し、成功表示、本文、焦点を確認。直後に主窓を閉じて確認が重複せず正常終了する。既に自動確認した上書き・破棄は繰り返さない | 未判定（実施有無不明。総合所見では操作範囲に問題なし） |

2026-12-24の総合所見と起動記録：開発者が実機で操作した範囲では問題は確認されなかった。対象EXE（SHA-256 `42658AD9C939A01E7BF539557776444B36A31C949A0E8A9145A2AD264CF82F24`）の起動記録は `10:12:57`～`10:14:32`（終了値0）、`10:17:28`～`10:17:42`（終了値0）、`10:18:02`～記録なし（終了状態不明）の3件である。終了行のない記録から正常・異常を推定せず、起動回数から手動実施回数や個別合否を算出しない。今回、追加の手動試験は行わない。

記録欄　実施日／OSビルド／IME／倍率・テーマ／EXEのSHA-256／各行の合否・未判定理由／焦点の戻り先／終了値／所要分／再確認の理由と通算回数。失敗は直前の操作と観測事実を記す。個人パス、本文、画像を公開しない。

起動元が `work/r1b/trial-*/session.txt` に開始・終了とハッシュを記録する。控えの先頭行は世代とUTF-8バイト数、2行目以降が本文。新しい完全な控えをコピーし、元のHTMLに上書きしない。結果不明時は再保存せず出力を照合する。実ドライバー障害の再現は対象外。

## 修正前の証跡

R1-Bは[試験票](trial.md)の代表条件と手動回数を使う。後半のR1-A手順は照合専用。egui比較と反復は終了した。

[再開案内](README.md)で担当と実行許可を確認し、[結果](r1a.md)にない証跡を優先する。自動実行で手動の合格を代替しない。R1-Bの性能測定や製品の配布は含めない。

<a id="r1b-evidence"></a>

## R1-B　記録の照合方法（2026-12-23）

[判定と同等性表](trial.md#safety-review)を先に確認する。以下は12月22日の結果をたどるための記録で、再実行の指示を含まない。参照版は `git rev-parse 'v2.3.0^{commit}'` で `27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd`。Rustは `748e68c902d5adf2024c62d35f4f7d41fc8b96d2` に収録したソース。Windows 11 x64、標準権限、Rust/Cargo 1.100.1、MSVC 14.51.36231、SDK 10.0.28000.0、GPUI Kit 1.0.0。PowerShellとx64開発シェルを使用。

- `experiments/gpui/Cargo.lock` の手元のSHA-256は `3BDBFCA33397B3003CAFD2A1DD5628ADAD2B75DB0F4C75D5C4EBC400C5D096A6`。実験の依存・lock差分なし。
- 当時のテストEXEとrelease版を `work/r1b/ad/before/` に退避した。現在の `test-path.txt` は新診断版を指す。SHA-256は `319651005844ECBEE7D5E880F69DB1156D801AEB4BB5E9C2D58E4B4E9507CD91`。release版は `899B3D164F2A4BA2EE4A1B5F09802D666968A1C1183A95F7185D3532EB329F56`。ファイル長24,852,992 Bは識別用の参考値。配布物同士の測定ではない。
- ローカル証跡は以下すべて `work/r1b/` 以下。12月22日のコマンド出力で判定した項目もある。全試験に独立した永続ログが残っているわけではない。生ログ、HTML、画像、EXEは公開しない。

| 実行経路 | 件数と観測 | 照合先 |
|---|---|---|
| `cargo test --offline --locked --example r1b -q` | 通常14件成功、個別6件を除外。共通文字・選択2、ダイアログ1、フォント1、並べ替え1、画像2、保存6、シート1 | [共通試験](../../experiments/r1a/check.rs)と[試作内のテスト](../../experiments/gpui/examples/r1b/)。実行出力と定義を照合 |
| `cargo test --offline --locked --example r1b -q compare_v230 -- --ignored --nocapture` | 個別1件成功。v2.3.0のsrcをgit archiveで隔離し、Pythonの `-I -B` で比較 | [比較スクリプト](../../experiments/r1b/compare.py)と `r1b-4008-1797933591066313700-0/`。original.htmlとedited.htmlのハッシュを試験票と再照合 |
| テストEXEを `--ignored --nocapture` と右記の名前で別々に起動 | 個別4件成功。keyboard_round_trip、shared_history、graphics_failure、window_failure | [実窓と模擬失敗の条件](../../experiments/gpui/examples/r1b/keyboard.rs)。共通の `key.out` と `key.err` は最終のkeyboard_round_tripのみ。ほか3件は実行時の結果を参照 |
| `pwsh -NoProfile -File ./experiments/r1b/trial.ps1 -DeviceLoss` | 個別1件。terminal_device_lossが73で終了し、起動元が原本と控えを検証 | `trial-d06df8f2-9c45-4a56-b8a1-ce9fb771f045/session.txt` と配下の合成原本、draft-b.txt。第2世代、本文13バイトで確定入力と一致 |
| `pwsh -NoProfile -File ./experiments/r1b/dialog-regression.ps1` | Rustの20件とは別の自動試験。release版で保存→原本確認→保存の各ダイアログを計3回取り消し、復帰・本文一致と終了値0を確認 | `dialog-fae9a8e6-7f81-4b4a-8eb5-058a768d389e/` の実行コピーは最終SHAと一致。form.pngは機能検証用画面の操作前画像。復帰判定は試験出力による |

## R1-Bの自動試験を再現する

12月23日の変更後の診断版SHA-256は `7B9A04EAA040A56A0351C4D43C5D60E3D480AE73750E25F0426BCAD48F51560E`。再構築前に既存のEXE、試験記録、test-path.txtを保全する。今回の自動試験は下記のうち依存監査を除く。既存の監査記録は段階7の監査と区別する。

既設のx64 MSVC開発シェルと固定ツールチェーンを使う。既存の `work/python-reference/Scripts/python.exe` とローカルのv2.3.0コミットを比較用に使う。未準備なら比較は未判定とし、製品の作業ツリーを代用しない。

```powershell
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = (Get-Location).Path
$logs = "$root/work/r1b"
New-Item -ItemType Directory -Force -Path $logs | Out-Null
$env:TEMP = $env:TMP = $logs
$env:PATH = "$root/work/tools/bin;$env:PATH"
$env:CARGO_TARGET_DIR = "$logs/target"
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_BUILD_JOBS = '7'
Set-Location experiments/gpui
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
cargo test --locked --offline --example r1b
cargo test --locked --offline --example r1b compare_v230 -- --ignored --nocapture
# 過去の監査コマンド（今回の実行範囲外）
# cargo deny --locked --offline --config ../deny.toml check licenses bans sources
# cargo audit --no-fetch --stale --json > "$logs/audit.json"
cargo test --locked --offline --example r1b --no-run --message-format=json |
    ForEach-Object { $j = $_ | ConvertFrom-Json; if ($j.executable) { $j.executable } } |
    Set-Content "$logs/test-path.txt"
$exe = (Resolve-Path -LiteralPath (Get-Content "$logs/test-path.txt")).Path
foreach ($test in 'keyboard_round_trip','shared_history','unsaved_close','graphics_failure','window_failure') {
    $p = Start-Process -WindowStyle Hidden -PassThru -FilePath $exe -ArgumentList "--ignored --nocapture $test"
    if (!$p.WaitForExit(30000)) { $p.Kill(); throw 'timeout' }
    if ($p.ExitCode) { throw $test }
}
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
$env:CARGO_PROFILE_RELEASE_LTO = 'thin'
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '1'
$env:CARGO_PROFILE_RELEASE_STRIP = 'symbols'
cargo build --locked --offline --release --target x86_64-pc-windows-msvc --example r1b
Set-Location $root
pwsh -NoProfile -File ./experiments/r1b/trial.ps1 -DeviceLoss
pwsh -NoProfile -File ./experiments/r1b/dialog-regression.ps1
Get-FileHash "$logs/target/x86_64-pc-windows-msvc/release/examples/r1b.exe"
```

実窓試験は別プロセスで一つずつ実行する。全ignored試験の一括実行は避ける。描画喪失の模擬では診断プロセスだけを終了値73で止め、起動元が控えと原本を照合する。ダイアログ試験は専用コピーの親窓だけを撮影し、所有関係を確認して取り消す。実データやシステム設定を使わない。

## R1-Aの再構築が必要な場合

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
