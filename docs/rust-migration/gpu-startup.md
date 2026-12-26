# R1-A　描画を開始できない場合の通知と終了

2026-12-20、基準 e25bedc。[前回の模擬失敗](r1a-diagnostics.md)を再利用した。実機版は変更していない。**両診断版で起動失敗を画面に通知し、終了値1を返せた。編集中のデバイス喪失には効かない。**

## どこで失敗するか

- [GPUI Kit 1.0.0](https://github.com/longbridge/gpui-kit/blob/9c586e3a6ee147841a75aed97a33dcc8f47a870f/crates/kit/src/lib.rs#L225) が公開する [application](https://github.com/zed-industries/gpui/blob/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui_platform/src/gpui_platform.rs#L16) は通常のプラットフォームを作る。[Windows実装 0.3.0](https://github.com/zed-industries/gpui/blob/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui_platform_windows/src/platform.rs#L409-L428) の run はアプリのコールバックより先に connect_initially を呼ぶ。画面を使えない環境と判定した場合は接続を見送る。一方、接続可能と判定後に GraphicsSession::new などから attach_gpu に返った Err は unwrap_or_else で panic になる。Kit の init やウィンドウ生成側では間に合わない。
- [GPUIの公開API](https://github.com/zed-industries/gpui/blob/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui/src/app.rs#L307) で初回接続だけを延期できる。[Windowsの明示接続](https://github.com/zed-industries/gpui/blob/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui_platform_windows/src/platform.rs#L638-L659) は同じエラーを Task の Result で返す。専用の headless プラットフォームは切替不可。上流では既定接続の失敗自体を呼び出し側に返す変更が望ましい。
- [調査時の上流](https://github.com/zed-industries/gpui/blob/b3503fcd910f715554969a4750b737d0d81e1654/crates/gpui_platform_windows/src/platform.rs#L358) にも同じ panic が残る。12月15日マージの [#605](https://github.com/zed-industries/gpui/pull/605) は非表示テスト、[#629](https://github.com/zed-industries/gpui/pull/629) は描画復旧の整理。[#64](https://github.com/zed-industries/gpui/issues/64) はデバイス喪失の未解決課題。両リポジトリの公開Issue・履歴から今回の起動条件に一致する修正は確認できなかった。
- [eframe 0.38.0](https://github.com/emilk/egui/blob/21a8dcf42b84f2e8cbdcfd8b2b414488535d0d67/crates/eframe/src/native/glow_integration.rs#L1296) は GL コンテキスト作成の代替経路も失敗すると Glutin エラーを返す。起動関数の戻り値をアプリ側で処理できる。

## 診断コードと再現方法

[ビルド環境](README.md)の Windows 11 x64、i7-13700F、RTX 3060 Ti、MSVC 14.51.36231、SDK 10.0.28000.0、Rust/Cargo 1.100.1。専用の未追跡領域 `work/r1a/phase2/` にソース、target、ログと画像を分離した。以下は再構成の手順。既存の証跡は上書きしない。

1. [前回の手順](r1a-diagnostics.md)どおり依存コピーだけに模擬失敗を入れる。GPUI は attach_gpu 冒頭、egui は create_first_context の create_context 呼び出し直前で毎回 InitializationFailed を返す。prepare.ps1 で元試作とハッシュが一致する before.rs と次の after.rs を各 examples に作る。機能と feature は[GPUI Kit](../../experiments/gpui/Cargo.toml) と [egui](../../experiments/egui/Cargo.toml) を維持。
2. GPUI Kit は main を ExitCode 戻りにする。成功フラグは Rc<Cell<bool>> で初期値 false。次の順序で接続し、成功箇所へ既存の Kit 初期化、最終窓の終了監視、窓生成をそのまま移す。run 復帰後にフラグが false なら通知する。

```rust
gpui_kit::application()
    .with_windowing(WindowingRequest::Headless)
    .run(move |cx| {
        let init = cx.request_windowing(WindowingRequest::Windowed(
            GraphicalEnvironment::detect(),
        ));
        cx.spawn(async move |cx| {
            let result = init.await;
            cx.update(move |cx| {
                if let Err(error) = result {
                    eprintln!("描画の初期化に失敗しました。{error}");
                    cx.quit();
                    return;
                }
                report.set(true);
                // ここで既存の初期化と窓生成を行う
            });
        }).detach();
    });
```

3. egui は元の main を launch に改名し、Ok で終了0、Err で標準エラーに理由を出して通知する。両者とも既存の [rfd 0.18.0](https://github.com/PolyMeilex/rfd/blob/2d35d7d07ab4d021ca92e5378ae0e6ed5fbf8d01/src/backend/win_cid/message_dialog.rs) の MessageDialog を Error 指定で同期表示し、閉じた後に ExitCode::FAILURE を返す。描画ループの外で Windows に表示を任せる。
4. build.ps1 で静的CRT、release（opt-level 3、thin LTO、codegen-units 1、strip symbols）、共用の診断専用targetを指定。各コピーで `cargo build --offline --locked --release --target x86_64-pc-windows-msvc --examples`。候補ごとに出力を退避。check.ps1 の rustfmt、同条件の clippy --example after -- -D warnings と test --example after は両者とも成功（共通処理各3件）。
5. 標準権限の一時デスクトップで `python -B work/r1a/phase2/run.py proof`。変更後の失敗各1回だけ子の環境に `R1A_FAIL_GPU=1` を設定。通常対照4構成では削除。対象PIDの可視窓を確認して1.1秒後に PrintWindow で記録、WM_CLOSE を送った。窓待ち12秒、終了待ち8秒。超過時の終了対象は作成したプロセスハンドルのみ。前回の panic 経路は再実行しない。

PrintWindow は同期呼び出しで、上記の窓待ち・終了待ちの制限は撮影中に効かない。今回は撮影が完了した。停止が疑われる試験にはこのまま転用せず、撮影を別プロセスで監視する。

AIのGPU診断は初回のビルド・測定と再開後の追加撮影で概算約12分（両候補合計、並行作業あり）。中断、文書化、レビュー・CI待ちを除く。開発者の実機作業とは分けた。

## 観測結果

| 条件 | GPUI Kit | egui |
|---|---|---|
| 変更後の失敗 | 接続エラーを取得、quit 後に通知、終了1 | GL作成3回失敗後に Glutin エラーを取得、通知、終了1 |
| 通常対照の変更前後 | 本文・3ボタン表示、終了0 | 可視窓、終了0。本文の取得は下記参照 |

両者の通知画像で「画面の描画を開始できませんでした。アプリを再起動してください。繰り返す場合は、グラフィックスの動作環境を確認してください。」と OK を確認した。今回の試行で panic 出力、時間超過、対象プロセスの残留はなかった。通知の読み上げや人が OK を押す操作は未確認。

egui は変更前後とも PrintWindow の本文が白かった。別コピーで初回の部品配置時に一度だけ request_screenshot と再描画を要求し、GL の描画結果を取得した（screen.ps1、run-screen.py）。両方で試験文と3ボタンを確認し、800×600のPPMは同一（SHA-256 `0994783361AA1EF5D9E145FC5502C80E4286C14921C8493C31355E44CB3367A3`）。取得方法に依存する可能性がある。計測版での最終表示は未判定。追加コピーは計測に含めていない。

### 通常起動の計測

run.py timing で各構成を1回予熱後、4構成の先頭を順にずらして各30回測定した。CreateProcessW 直前から対象PIDの可視主窓検出まで約5 ms間隔で調べ、250 ms後に閉じた。全124回終了0、除外なし。単位はms、p95は昇順29番目。デバッガーなし。初回描画や入力可能時刻は測っていない。

| 候補 | 変更 | 最小 | 中央値 | p95 | 最大 | ソース行数 |
|---|---|---:|---:|---:|---:|---:|
| GPUI Kit | 前 | 217.13 | 267.12 | 333.78 | 379.64 | 99 |
| GPUI Kit | 後 | 217.20 | 268.67 | 347.14 | 367.67 | 131 |
| egui | 前 | 161.77 | 175.79 | 199.31 | 209.13 | 56 |
| egui | 後 | 166.75 | 176.38 | 188.30 | 215.00 | 73 |

診断用EXEのSHA-256（実機票には使わない）。

| 対象 | 前 | 後 |
|---|---|---|
| GPUI Kit | `809112BE4518F47FC7E707213424B7462109BB4F33082E6E56436F2B99144750` | `76ED323FA4C2171119E046CF0BE6141147E5F9893F71D39FFF285D7203A899D0` |
| egui | `3B1A15047F8CE957E068740BE6ECC955C2B79CB630CC11A8AEB3585A6EBADE00` | `9E7D6C0FD622DD3556B8F7685ABBAA1A5E19AAD0A4645E484FA53CD18F993A8B` |

## 判断と残るリスク

[採点表](scoring.md)の安全性にはエラー伝播と通知、性能には上記分布を使う。中央値差は両者とも監視間隔より小さく、無影響とは断定できない。追加依存・自作unsafeなし。GPUI Kit は32行増で接続順、非同期処理と終了判定の保守が増える。egui は17行増で戻り値の処理に収まる。いずれも総合点・順位は保留する。

**現行の実機試験は同じEXEで続ける。** 次回更新時は両者に通知を推奨する。GPUI Kit の成功フラグは窓生成完了前に立ち、後続の生成失敗はログにとどまる。egui は描画以外の Err まで同じ理由を示す。反映前に窓生成までの成否とエラー種別を分け、通知自体が使えない場合も失敗を返す。上流更新時は通常プラットフォームの接続順と終了処理を再確認する。

別途承認後、模擬分岐を含まない新SHAごとに起動・最後の窓の終了、IME、標準ダイアログの取消・再表示、本文保持・焦点復帰、キーボードでの移動とエラー訂正を再確認する。イベントループと窓の生成順が入力先や所有関係に影響し得るため。旧SHAの実機票は履歴として保ち、未変更の共通処理の仕様と原因調査は再利用できる。新SHAの合格には転記しない。

**編集時は未保存の変更を失うおそれがある。** [監視処理](https://github.com/zed-industries/gpui/blob/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui_platform_windows/src/platform.rs#L482) には復旧失敗時の panic が残る。起動時の処置では防げない。将来は合成入力の編集中に監視・再生成の失敗をコピー内で注入し、編集状態の保持、二重保存の防止、復旧後の再描画と別名保存、復旧不能時の通知と原本不変を検証する。プロセス終了前に状態を回収できない場合は上流対応か事前の復旧用記録の安全設計が必要。実GPU・ドライバー障害、デバイス喪失、通知不能は模擬の対象外で、環境変更や製品用復旧は実施していない。
