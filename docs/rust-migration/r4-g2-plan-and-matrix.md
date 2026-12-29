# R4-G2 実装・初期改善（AUD-89・AUD-90）・再監査対応（AUD-91〜93）および T-UI-01/02/02b/03 対応表

作成日: 2026-12-27（R4-G1 合格基点 `24692b749ac307fa4e5babbd06f8c9e75ccf7187`、R4-G2 初回監査基点 `1a8a455e2ff65e3774e5c5e6d10e4c85851842a9`、互換性基準 Python v2.3.0 `27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd`）。

## 1. 過去の確定した独立監査結果（時点明示）

### 1.1 R4-G1 通過基点（`24692b749ac307fa4e5babbd06f8c9e75ccf7187`）

- [差分 `4bb977b...24692b7`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/compare/4bb977b...24692b7)（3 コミット・15 ファイル）。
- [Rust Product #33 (`52044380778`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52044380778)（push `24692b7`）・[#34 (`52044385909`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52044385909)（PR マージ検証 SHA `542a8dd`）各 77 件合格（必須 74＋doctest 3）、変異 4 件検出、Rust 成果物 26 件 SHA-256 一致、新規 4 試験欠落検出 8 ケース確認済み。
- 通常 [CI #107 (`52044386065`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52044386065) は Python 3.11・3.13 各 498 件合格・各 5 件対象外、Windows 配布ビルドスキップ。`AUD-66`・`AUD-87`・`AUD-88` 確認済み。

### 1.2 R4-G2 初回独立監査基点（`1a8a455e2ff65e3774e5c5e6d10e4c85851842a9`、AUD-91〜93 修正前）

- [差分 `24692b7...1a8a455`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/compare/24692b7...1a8a455)（3 コミット・19 ファイル）。
- [Rust Product #35 (`52091386961`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52091386961)（push `1a8a455`）・[#36 (`52091390652`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52091390652)（PR マージ検証 SHA `ed22f60`）各 80 件合格（必須 77＋doctest 3）、変異 4 件検出、Rust 成果物 26 件 SHA-256 一致、新規 3 試験欠落検出 6 ケース確認済み。
- 通常 [CI #108 (`52091390703`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52091390703) は Python 3.11・3.13 各 498 件合格・各 5 件対象外、Windows 配布ビルドスキップ。
- **独立監査確認済み**: `AUD-89`（脆弱性 0 件・保守終了警告 5 件の追跡開始、Windows 有効 `paste` / `ttf-parser` 優先、R6 配布前再確認）、`AUD-90`（実ぼかし・`BackgroundMode::Image` 明示・背景選択と復帰・キー＋アクション対応・G1 §3 訂正。描画対象確認と画面目視は厳密に区別する）。
- **保留指摘（今回修正対象）**: `AUD-91`（通常起動から「開く…」で編集画面へ接続）・`AUD-92`（比較別窓の世代トークン管理と実二窓同期・入力フォーカス時 `Ctrl+Z`/`Ctrl+Y`）・`AUD-93`（両窓共有 IME 変換対象ロックと取消・単一確定）。R4-G2 正式合格は保留、G3 は未着手。

### 1.3 R4-G2 正式合格基点（`022bb0781b7a36fca910a61f9331eb4ca7b3f45a`、2026-12-29 確定）

- [Rust Product #37 (`52095119362`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52095119362)（push `022bb07`）・[#38 (`52095126087`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52095126087)（PR マージ検証 SHA）各 83 件合格（必須 80＋doctest 3）、変異 4 件検出、Rust 成果物 26 件 SHA-256 一致。
- 通常 [CI #109 (`52095126078`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52095126078) は Python 3.11・3.13 各 498 件合格・各 5 件対象外、Windows 配布ビルドスキップ。
- **独立監査確認・正式合格**: `AUD-91`・`AUD-92`・`AUD-93` の修正を独立監査で確認し、2026-12-29 付で **R4-G2 を正式合格**とした。R4-G3 は着手前に一時保留とし、`AUD-94`（比較別窓を OS の閉じるボタンや Alt+F4 で閉じた後の再表示と古いハンドルの扱い）および `AUD-95`（CI と実窓試験の実行区分、IME 変換中のメインウィンドウ閉窓保護）を R4-G3 初期の未対応事項として移管維持する（軽微な表示文言整理と未接続タブ表記統一は別件として分離管理）。後続の v3 改名・`nameReading`・GPUI Kit Wasm 試作計画は [v3-wasm-plan-and-report.md](v3-wasm-plan-and-report.md) を参照する。

## 2. G2 初期移管事項（AUD-89・AUD-90）および G3 初期移管事項（AUD-94・AUD-95・別件整理）

- **AUD-89（依存関係保守終了警告の追跡、R6 配布前再確認）**:
  - `cargo audit` 脆弱性 **0 件**、保守終了警告 5 件（警告一括抑制・無関係更新は禁止）。
  - Windows `features.txt` 有効（優先監視）: `paste v1.0.15`（`RUSTSEC-2024-0436`、`gpui-component v1.1.0` 由来）、`ttf-parser v0.25.1`（`RUSTSEC-2026-0192`、`gpui v0.3.0` 由来）。
  - 非 Windows（`Cargo.lock` Linux/Unix D-Bus のみ）: `zbus_names v4.3.5`、`zvariant v5.15.1`、`zvariant_derive v5.15.1`。
- **AUD-90（確認済み）**: `background.rs` で `image::imageops::fast_blur(..., 12.0)` を適用。描画対象選択（`BackgroundRenderTarget::Image` / `SolidCanvas`）の検証と画面の目視結果（未判定）を分離して管理する。
- **G3 初期への移管事項（AUD-94・AUD-95・別件整理、2026-12-29 基点 `c385f9e` でコード・CI 自動試験範囲合格）**:
  - `AUD-94`（コード・CI 自動試験範囲で独立監査合格、Windows 実窓自動はローカル合格報告、実窓手動確認は `未判定`）: 比較別窓を OS の閉じるボタンや `Alt+F4` で閉じた後の再表示と、古いハンドルの扱い（強参照リークを `WeakEntity`＋`detached_compare_mirror`＋`cx.defer` で解消し、全イベントを世代トークン検証化、主窓閉窓時の別窓カスケードを追加。詳細は [r4-g3-plan-and-matrix.md](r4-g3-plan-and-matrix.md)）。
  - `AUD-95`（コード・CI 自動試験範囲で独立監査合格、物理日本語 IME は `未判定`）: CI と実窓試験の実行区分、および IME 変換中のメインウィンドウ閉窓保護（非再入 `MainCloseGuardState`・`window.on_window_should_close`・`alt-f4` `CloseWindow`/`QuitApp` を実装）。
  - 別件（表示文言・未接続タブ表記、`b3764eb`・基点 `c385f9e` で確認済み）: 未接続タブ（Tab 3〜6）へ `[未接続・編集不可]` バッジと `（未接続）` ラベルを付与し、上部サブタイトル・下部ステータス・未読込説明文を実際の操作可否と一致させた（旧記録 `e146d35` での誤記は `AUD-98` で原典どおり分離・訂正し、**基点 `6f883c3` の独立再監査で `AUD-98` 正式合格確定**）。

## 3. AUD-91〜93 修正内容と実窓検証証跡（匿名化ログ）

### 3.1 修正前後の整理

- **AUD-91（通常起動からの読込接続）**: 修正前は `main.rs` が `workspace: None` で起動し「開く…」が常に無効だった。今回 `shell.rs` で `open_html_enabled()` を単独有効化し（新規作成・保存・Markdown 入出力は無効維持）、`MainWindow::request_open_html` / `handle_open_dialog_result` / `open_sheet_from_path` を接続した。取消・読込失敗・未保存時切替拒否（破棄確認は R4-G5 接続予定）で現行シートと履歴を保護し、正常切替時は旧比較別窓を閉窓・旧監視を破棄して干渉を防ぐ。
- **AUD-92（比較別窓のライフサイクルと実二窓共有履歴）**: 修正前は `toggle_inline_compare` が実別窓を開いたまま `Hidden` へ戻せ、生成失敗時にも `DetachedWindow` が残る経路があった。今回、単調増加トークン（`begin_open_detached_compare` / `finish_open_detached_compare` / `abort_open_detached_compare` / `on_detached_compare_closed`）で連打・重複・生成失敗ロールバック・古い閉窓通知無視を実装し、実別窓表示中の `Ctrl+Shift+P` で実別窓を閉窓して `Hidden` と同期する。さらに `shared_undo_input` / `ime_safe_textarea` で `gpui_kit::component::input::{Undo, Redo}` を `.capture_action` 捕捉して共有 `SheetWorkspace` へ転送し、入力欄フォーカス時の `Ctrl+Z` / `Ctrl+Y` が部品のローカル履歴だけを変えない構造とした。
- **AUD-93（IME 変換対象の共有ロック）**: `MainWindow`（名前・プロフィール・インライン比較）および `CompareWindow`（左右ペイン）の全入力部品に `cx.observe_in` を接続し、`is_composing()` 開始時点で `ImeEditTarget`（`Name` / `Profile(field)`）と送信元を共有 `SheetWorkspace` にロックする。変換中は両窓の項目切替・比較切替・Undo/Redo・閉窓・別シート読込を抑止し、未確定文字列を `Session`・`RecoveryStore` へ混入させず、取消時は履歴 0 増、確定時は開始時の対象項目へ 1 回だけ反映する。

### 3.2 ローカル Windows 11 実窓試験の再現コマンドと匿名化実測記録

CI（`windows-latest`）では GPU 実窓を開かないため、ローカル Windows 11 x64 実機で以下を実行し全件合格を確認した（合成データのみ、個人パス・私有シートなし）。

```powershell
Push-Location rust
$env:SAGA_SEEKER_RUN_REAL_GPUI_WINDOW = "1"
cargo test -p sheet-desktop --locked tests::aud_91_92_93_normal_startup_two_window_and_ime_integration -- --nocapture
cargo test -p sheet-desktop --locked tests::r4_g1_gpui_action_dispatch_and_focus_traversal -- --nocapture
Remove-Item Env:SAGA_SEEKER_RUN_REAL_GPUI_WINDOW
Pop-Location
```

| 対象 | 実行手順（実窓操作） | 期待値 | 実測結果（Windows 11 ローカル） |
|---|---|---|---|
| `AUD-91` | `workspace=None` の通常起動 → 取消 → 不正パス失敗 → `handle_open_dialog_result` で合成 `sheet_a.html` を読込 → 名前・プロフィール全 7 項目・能力値全 6 項目を編集 → `sheet_b.html` 切替試行 → 復旧控え保存→再起動復旧→別名保存→再読込 | 取消・失敗時は未読込維持、未保存時切替はエラー拒否で現行シート保持、再読込で全 7＋6 項目と名前一致・原本 SHA-256 不変 | **合格**（`[AUD-91] ... PASS`、所要 0.47 秒内） |
| `AUD-92` | `open_compare_window` 連打 → 主窓 `profile_area` 編集 → 別窓 `left_area` 同期確認（世代不変）→ 別窓 `left_area` フォーカスで実 `Ctrl+Z` → 主窓 `profile_area` フォーカスで実 `Ctrl+Y` → 別窓 `right_area` 編集 → 主窓 `Ctrl+Z` → 別窓 `Ctrl+Y` → 主窓 `Ctrl+Shift+P` → 履歴確認 → `sheet_b` 切替 | 別窓重複なし、表示同期で世代不変、両窓のフォーカス中 `Ctrl+Z`/`Ctrl+Y` が共有 `Session` と `dirty` を往復、`Ctrl+Shift+P` で実別窓閉窓・`Hidden` 同期・履歴保持 | **合格**（`[AUD-92] ... PASS`、所要 0.47 秒内） |
| `AUD-93` | 別窓 `left_area` で `replace_and_mark_text_in_range("へんかんちゅう")` → 主窓側で共有変換フラグ・項目切替拒否・閉窓不可・別シート読込拒否・復旧控え非混入を確認 → `unmark_text` で取消 → 再変換後 `replace_text_in_range("別窓IME確定")` で確定 → 単一 Undo | 変換中は両窓抑止・未確定文字列非混入、取消で世代/dirty 不変、確定で開始時項目 `BasicSettings` へ 1 回のみ反映（単一 Undo で基準復帰） | **合格**（`[AUD-93] ... PASS`、所要 0.47 秒内） |
| `AUD-90` | `BackgroundMode::Image`＋実ぼかし合成 PNG で `Light → Dark → HC → Light` 切替および実 `Ctrl+Shift+P` インライン比較切替 | 描画対象 `[true, true, false, true]`・比較モード `[InlineThreePane, Hidden]` | **合格**（所要 0.35 秒） |

## 4. R4-G2 要件・実装・試験・証跡区分対応表

| UI 試験 ID | 要件・対象（R2 §4.5 / ADR 0016） | モデル試験（CI 常時） | 通常起動からの操作・実窓試験（ローカル Windows 11） | 目視未判定（R4 全体合格前必須） |
|---|---|---|---|---|
| `T-UI-01` | 6 タブ固定順・通常起動「開く…」単独有効・未実装操作無効維持・キー＋アクション 12 件 | `r4_g1_shell_themes_tabs_settings_and_background`, `r4_g1_gpui_action_dispatch_and_focus_traversal`（CI 経路） | `aud_91_92_93_normal_startup_two_window_and_ime_integration`（`workspace=None` 通常起動から読込） | 実機フォーカス枠・無効ボタン除外の目視 |
| `T-UI-02` | 基本情報（名前・プロフィール全 7 項目・アコーディオン・インライン比較）・ステータス全 6 項目・読取専用保護・復旧と再保存往復 | `r4_g2_profile_status_readonly_ime_and_recovery_roundtrip`（全 7＋6 項目再読込照合） | `aud_91_92_93_normal_startup_two_window_and_ime_integration`（通常起動→実入力欄編集→復旧→再保存→全項目再読込） | 4 表示条件での折り返し・文字切れ目視 |
| `T-UI-02b` | 主窓と非モーダル比較別窓の `Session`/Undo/Redo 共有、生成失敗/連打/古い閉窓通知対策、フォーカス中 `Ctrl+Z`/`Ctrl+Y`、閉窓後履歴保持、別シート隔離 | `r4_g2_shared_session_compare_window_undo_redo_and_isolation`, `aud_92_detached_compare_token_lifecycle_and_failure_rollback` | `aud_91_92_93_normal_startup_two_window_and_ime_integration`（実二窓の編集・`Ctrl+Z`/`Ctrl+Y`・`Ctrl+Shift+P` 閉窓・別シート切替） | 比較別窓レイアウトの目視確認 |
| `T-UI-03` | IME 変換中の対象ロック（両窓共有）、未確定文字列非混入、取消無履歴、単一確定、キー配送 | `aud_93_ime_target_lock_and_cancel_commit_semantics` | `aud_91_92_93_normal_startup_two_window_and_ime_integration`（`EntityInputHandler` 実変換イベント→両窓抑止→取消/単一確定） | **物理日本語 IME 全条件・マウス操作・Tab/Shift+Tab 目視** |
| `T-UI-04`〜`06` | 3 テーマ・実ぼかし背景（HC 強制非表示/復帰復元）・状態バッジ（色＋文字） | `aud_87_*`, `aud_88_*`, `aud_90_*`（CI 確認済み） | `r4_g1_gpui_action_dispatch_and_focus_traversal`（描画対象切替実窓確認） | **ライト 100%・ダーク 150%・200%・高コントラストの画面目視** |
