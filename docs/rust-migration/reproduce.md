# 実験の再現手順

## 2026-12-26　現行の基本情報代表画面（版D `162C9370…`）の起動・照合手順

v2.3.0配色継承・保存CTA分離・補助領域分離を反映した現行代表画面（版D、コミット `4e7510d`）は `work/r1b/profile-d/r1b.exe`（SHA-256 `162C9370B0485381B04E21B30BC7CEDDB72FCFC4CB294EDC8419E5B0E888A13B`、25,077,248 B）である。AUD-26対応後の [trial.ps1](../../experiments/r1b/trial.ps1) は `-ExePath` と `-ExpectedSha256` を必須とし、照合に成功した絶対パスのみを起動・記録する。

```powershell
pwsh -NoProfile -File ./experiments/r1b/trial.ps1 `
    -ExePath 'work/r1b/profile-d/r1b.exe' `
    -ExpectedSha256 '162C9370B0485381B04E21B30BC7CEDDB72FCFC4CB294EDC8419E5B0E888A13B'
```

採取時刻統一（3,000 ms固定・許容差250 ms）の交互測定、AUD-30拡張性能試験（静止60s＋全60 GPU標本・長文貼付・Undo・保存直後・100回反復＋30s再静止）、およびAUD-32対応済みの測定器自己試験の再現コマンド（既存CSVの上書きを防ぐため毎回新しい `-OutputCsv` を指定する）:

```powershell
pwsh -NoProfile -File ./experiments/r1b/test-bench-stage8.ps1
pwsh -NoProfile -File ./experiments/r1b/compare-profile-perf.ps1 `
    -BeforeExe 'work/r1b/profile-c/r1b.exe' `
    -BeforeSha256 '34760756C3425649336004844F5477F26A6E3F6173A79B0D532747840B8F1965' `
    -AfterExe 'work/r1b/profile-d/r1b.exe' `
    -AfterSha256 '162C9370B0485381B04E21B30BC7CEDDB72FCFC4CB294EDC8419E5B0E888A13B' `
    -BeforeLabel 'ver_c' -AfterLabel 'ver_d' `
    -OutputCsv "work/r1b/stage8/cd-$(Get-Date -Format 'yyyyMMdd-HHmmss').csv" `
    -Runs 30 -FixedSampleTargetMs 3000 -FixedSampleToleranceMs 250
pwsh -NoProfile -File ./experiments/r1b/bench-aud20.ps1 `
    -ExePath 'work/r1b/profile-d/r1b.exe' `
    -ExpectedSha256 '162C9370B0485381B04E21B30BC7CEDDB72FCFC4CB294EDC8419E5B0E888A13B' `
    -OutputCsv "work/r1b/stage8/aud20-$(Get-Date -Format 'yyyyMMdd-HHmmss').csv"
```

## 2026-12-24　代表画面（版C `34760756…`）の履歴手順

外観調整後の代表画面（版C、コミット `ccc29f8e39aab96cf7b17d15b94b4db9db98e721`、正式合格版）は `work/r1b/profile-c/r1b.exe` に保全している。版A（`EF17CD06…`）と版B（`91119459…`）も別保管している。

```powershell
pwsh -NoProfile -File ./experiments/r1b/trial.ps1 `
    -ExePath 'work/r1b/profile-c/r1b.exe' `
    -ExpectedSha256 '34760756C3425649336004844F5477F26A6E3F6173A79B0D532747840B8F1965'
```

交互測定および自己試験の再現コマンド（既存CSVの上書きを防ぐため毎回新しい `-OutputCsv` を指定する）:

```powershell
pwsh -NoProfile -File ./experiments/r1b/test-bench-stage8.ps1
pwsh -NoProfile -File ./experiments/r1b/compare-profile-perf.ps1 `
    -BeforeExe 'work/r1b/profile-after/r1b.exe' `
    -BeforeSha256 '91119459B89444FF5F535C21F5506D63CFAE4DE075B819D93D67723064B03FAB' `
    -AfterExe 'work/r1b/profile-c/r1b.exe' `
    -AfterSha256 '34760756C3425649336004844F5477F26A6E3F6173A79B0D532747840B8F1965' `
    -BeforeLabel 'B' -AfterLabel 'C' `
    -OutputCsv "work/r1b/stage8/bc-$(Get-Date -Format 'yyyyMMdd-HHmmss').csv" -Runs 30
```

段階8の予備測定スクリプトおよび自己試験は以下を使用する。`R1B_STAGE8_RUST_CSV` は毎回新しい出力先を指定し、実行後に元の値へ戻す。

```powershell
pwsh -NoProfile -File ./experiments/r1b/test-bench-stage8.ps1
pwsh -NoProfile -File ./experiments/r1b/bench-stage8.ps1 `
    -ExePath 'work/r1b/profile-before/r1b.exe' `
    -ExpectedSha256 'EF17CD061FCBC66AAB041BC7F2905217707FB36FD982ADE66E5E6F639E901890' `
    -Label 'before' -WarmRuns 30 -CloseRuns 30

$prevCsv = $env:R1B_STAGE8_RUST_CSV
$outDir = New-Item -ItemType Directory -Force -Path "work/r1b/stage8/rust-$(Get-Date -Format 'yyyyMMdd-HHmmss')"
try {
    $env:R1B_STAGE8_RUST_CSV = Join-Path $outDir.FullName 'rust-bench.csv'
    Push-Location experiments/gpui
    try {
        cargo test --locked --offline --example r1b -- --ignored --exact save::faults::bench_checkpoint_and_save --nocapture
    } finally { Pop-Location }
} finally {
    if ($null -eq $prevCsv) { Remove-Item Env:R1B_STAGE8_RUST_CSV -ErrorAction SilentlyContinue }
    else { $env:R1B_STAGE8_RUST_CSV = $prevCsv }
}
```

<a id="manual-ad"></a>

## 2026-12-23　過去の実機確認用（A修正版 `42658AD9…` の履歴）

**注意**: 以下は2026-12-23のA修正版（コミット `0cbb32e`、SHA-256 `42658AD9…`）による12月24日実機確認の記録をたどるための履歴手順であり、現行の段階6～8検証には上節の `EF17CD06…` を使用する。[試験結果](trial.md#current-ad)を参照する。Windows 11 x64・標準権限・PowerShell 7.3以降で専用worktree直下から開始した。対象は旧 `r1b.exe`（`work/r1b/stage5-release/r1b.exe` へ退避済み）。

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

過去の試験版と段階6～8用の試験版を区別するため、以下の表でSHA-256を管理する。古い値を上書きせず、再現時は対象区分のEXEを照合する。

| 区分 | 用途 | 対象SHA-256 | 備考 |
|---|---|---|---|
| 2026-12-22 基準版（`748e68c`） | 旧release版（退避済み） | `899B3D164F2A4BA2EE4A1B5F09802D666968A1C1183A95F7185D3532EB329F56` | `work/r1b/ad/before/` に退避 |
| 2026-12-22 基準版（`748e68c`） | 旧診断用テストEXE | `319651005844ECBEE7D5E880F69DB1156D801AEB4BB5E9C2D58E4B4E9507CD91` | 同上 |
| 2026-12-23 A修正版（`0cbb32e`） | 12/24実機確認用release版 | `42658AD9C939A01E7BF539557776444B36A31C949A0E8A9145A2AD264CF82F24` | 12/24の起動記録3件の対象 |
| 2026-12-23 A修正版（`0cbb32e`） | 診断用テストEXE | `7B9A04EAA040A56A0351C4D43C5D60E3D480AE73750E25F0426BCAD48F51560E` | A修正後の初期診断版 |
| 2026-12-24 監査修正版（`3f5aedb`） | 診断用テストEXE | `D31C881BEBF954CF519AE478FE9F89A6DAC0AB857F348C581D1D33A9ECB00E45` | AUD-02～05修正後 |
| 段階6～8 検証対象（`4e43940` / 変更前基準） | release版（静的CRT） | `EF17CD061FCBC66AAB041BC7F2905217707FB36FD982ADE66E5E6F639E901890` | 24,884,736 B。`work/r1b/profile-before/r1b.exe` に保全 |
| 段階6～8 検証対象（`4e43940` / AUD-09反映後） | 診断用テストEXE | `E02C6CA2614C5AEA4E4AB758E8EF11E2B8DC8C95F6CF3B79B8E6A8B813DE0436` | 通常16件＋個別8件＋模擬終了73を確認 |
| 基本情報 代表画面（`3a458e2` / 版B・調整前） | release版（静的CRT） | `91119459B89444FF5F535C21F5506D63CFAE4DE075B819D93D67723064B03FAB` | 25,006,080 B。`work/r1b/profile-after/r1b.exe` に保全 |
| 基本情報 代表画面（`3a458e2` / 版B・調整前） | 診断用テストEXE | `A856A55C176B7505D96594E3222AE73485E6FB9EA835210ED2784E88CEB46982` | 通常18件＋個別8件＋模擬終了73を確認 |
| 基本情報 代表画面（`ccc29f8` / 版C・調整後） | release版（静的CRT） | `34760756C3425649336004844F5477F26A6E3F6173A79B0D532747840B8F1965` | 25,042,944 B。`work/r1b/profile-c/r1b.exe` に保全（正式合格版） |
| 基本情報 代表画面（`ccc29f8` / 版C・調整後） | 診断用テストEXE | `6DD92CB5EF9DDF5F47F1359F35E894CB00CBA6C85A29C098B4FCFFB8BD0CFF23` | 通常18件＋個別8件＋模擬終了73を確認 |
| 基本情報 代表画面（`4e7510d` / 版D・UI/UX改善） | release版（静的CRT） | `162C9370B0485381B04E21B30BC7CEDDB72FCFC4CB294EDC8419E5B0E888A13B` | 25,077,248 B。`work/r1b/profile-d/r1b.exe` に保全（R2参照版） |
| 基本情報 代表画面（`4e7510d` / 版D・UI/UX改善） | 診断用テストEXE | `56722DEF…`（`work/r1b/test-path.txt` 参照） | 通常18件＋個別7件＋`compare_v230`＋模擬終了73を確認 |

再構築前に既存のEXE、試験記録、test-path.txtを保全する。今回の自動試験は下記のうち依存監査を除く。既存の監査記録は段階7の監査と区別する。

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
$r1bOut = cargo test --locked --offline --example r1b
$r1bOut
$r1bSummary = @($r1bOut | Select-String -Pattern '^test result: ok\. (\d+) passed; 0 failed;')
if ($r1bSummary.Count -ne 1 -or [int]$r1bSummary[0].Matches[0].Groups[1].Value -le 0) {
    throw 'R1-B通常テストの実行件数が0件または不正です'
}
$cmpOut = cargo test --locked --offline --example r1b -- --ignored --exact save::tests::compare_v230 --nocapture
$cmpOut
if (!($cmpOut -match '^test result: ok\. 1 passed; 0 failed;')) { throw 'compare_v230が1件実行されていません' }
# 過去の監査コマンド（段階7で別途実施）
# cargo deny --locked --offline --config ../deny.toml check licenses bans sources
# cargo audit --no-fetch --stale --json > "$logs/audit.json"
cargo test --locked --offline --example r1b --no-run --message-format=json |
    ForEach-Object { $j = $_ | ConvertFrom-Json; if ($j.executable) { $j.executable } } |
    Select-Object -Last 1 |
    Set-Content "$logs/test-path.txt"
$exe = (Resolve-Path -LiteralPath (Get-Content "$logs/test-path.txt")).Path
foreach ($test in 'keyboard_round_trip','shared_history','unsaved_close','uncertain_save_ui_guard','compare_window_lifecycle','graphics_failure','window_failure') {
    $outFile = "$logs/$test.out"
    $p = Start-Process -WindowStyle Hidden -PassThru -FilePath $exe `
        -ArgumentList "--ignored --exact keyboard::$test --nocapture" `
        -RedirectStandardOutput $outFile
    if (!$p.WaitForExit(30000)) { $p.Kill(); throw "timeout: $test" }
    if ($p.ExitCode) { throw $test }
    if (!((Get-Content -LiteralPath $outFile) -match '^test result: ok\. 1 passed; 0 failed;')) {
        throw "0件実行または結果不一致: $test"
    }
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

実窓試験は別プロセスで `--exact` 指定により1件ずつ実行し、標準出力に `1 passed; 0 failed;` が含まれることを照合して試験名の誤記による0件成功を防ぐ。全ignored試験の一括実行は避ける。描画喪失の模擬では診断プロセスだけを終了値73で止め、起動元が控えと原本を照合する。ダイアログ試験は専用コピーの親窓だけを撮影し、所有関係を確認して取り消す。実データやシステム設定を使わない。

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
