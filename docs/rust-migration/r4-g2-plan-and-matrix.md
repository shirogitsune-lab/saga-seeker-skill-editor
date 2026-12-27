# R4-G2 実装・初期改善（AUD-89・AUD-90）および T-UI-01/02/02b/03 対応表

作成日: 2026-12-27（R4-G1 合格基点 `24692b749ac307fa4e5babbd06f8c9e75ccf7187`、互換性基準 Python v2.3.0 `27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd`）。

## 1. R4-G1 監査結果の確定記録

- **監査基点**: `24692b749ac307fa4e5babbd06f8c9e75ccf7187`（[差分 `4bb977b...24692b7`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/compare/4bb977b...24692b7)、3 コミット・15 ファイル）。
- **確定した CI・独立監査結果**:
  - [Rust Product #33 (`52044380778`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52044380778)（push `24692b7`）・[#34 (`52044385909`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52044385909)（PR マージ検証 SHA `542a8dd`）で各 77 件合格（必須 74＋doctest 3）、変異 4 件検出、Rust 成果物 26 件 SHA-256 一致、新規 4 試験の欠落検出 8 ケース確認済み。
  - 通常 [CI #107 (`52044386065`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52044386065) は Python 3.11・3.13 各 498 件合格・各 5 件対象外、Windows 配布ビルドスキップ。
  - `AUD-66`（取消要求誤配送・未登録時所有権返却）、`AUD-87`（起動設定と `WindowOptions` 接続）、`AUD-88`（背景画像検出と描画層接続）を確認済み。実窓の最大化・キー配送はローカル実測記録であり、CI 通常経路の検証対象とは厳密に区別する。

## 2. G2 初期移管事項（AUD-89・AUD-90）

- **AUD-89（依存関係保守終了警告の追跡、R6 配布前再確認）**:
  - `cargo audit` 脆弱性 **0 件**、保守終了警告 5 件（警告一括抑制・無関係更新は禁止）。
  - Windows `features.txt` 有効（優先監視）: `paste v1.0.15`（`RUSTSEC-2024-0436`、`gpui-component v1.1.0` 由来、上流移行待ち・proc-macro のみ）、`ttf-parser v0.25.1`（`RUSTSEC-2026-0192`、`gpui v0.3.0` 由来、上流移行待ち）。
  - 非 Windows（`Cargo.lock` Linux/Unix D-Bus のみ）: `zbus_names v4.3.5`（`RUSTSEC-2026-0371`）、`zvariant v5.15.1`（`RUSTSEC-2026-0370`）、`zvariant_derive v5.15.1`（`RUSTSEC-2026-0372`）。
- **AUD-90（背景ぼかし処理・実窓試験と記録の訂正、`9530105` / `3476010`）**:
  - `background.rs` で通常画像を `image::imageops::fast_blur(..., 12.0)` で実ぼかしし、`tests::aud_90_background_blur_and_real_window_verification` で合成 2 色 PNG の境界平滑化と `BackgroundMode::Image` での `Light → Dark → HighContrast → Light` 復帰を検証した。
  - `tests::r4_g1_gpui_action_dispatch_and_focus_traversal` の CI 経路では 12 件すべての `(keystroke, action_name)` 組合せを照合し、ローカル Windows 11 実窓経路（`SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1`）では `BackgroundMode::Image` と実ぼかし合成 PNG を明示設定して `Light=true, Dark=true, HC=false, Light=true` および `Ctrl+Shift+P` インライン比較切替を実測確認した（0.31 秒・合格）。

## 3. R4-G2 要件・実装・試験・証跡対応表

| UI 試験 ID | 要件・対象（R2 §4.5 / ADR 0016） | 実装箇所 | 試験名 | 期待値・証跡区分 | 状態 |
|---|---|---|---|---|---|
| `T-UI-01` | 6 タブ固定順・Tab 1/2 実編集接続・Tab 3〜6 無効維持 | `sheet-desktop/src/{shell.rs,main.rs}` | `shell::tests::r4_g1_shell_themes_tabs_settings_and_background`, `tests::r4_g1_gpui_action_dispatch_and_focus_traversal` | CI 自動（キー＋アクション 12 件）＋ローカル実窓 | **ローカル検証済み（独立監査待ち）** |
| `T-UI-02` | 基本情報タブ（名前・プロフィール 7 項目・アコーディオン・`Ctrl+Shift+P` インライン 3 ペイン比較）・ステータスタブ（能力値 6 項目）・読取専用保護・復旧と再保存往復 | `sheet-desktop/src/{g2_editor.rs,main.rs}` | `g2_editor::tests::r4_g2_profile_status_readonly_ime_and_recovery_roundtrip` | 長文日本語/改行 7 項目・能力値 6 項目・読取専用エラー・復旧控え→再起動復元→別名保存→再読込 HTML/JSON 一致・原本 SHA 不変（CI 自動） | **ローカル検証済み（独立監査待ち）** |
| `T-UI-02b` | 主窓と非モーダル比較別窓の `Session`/ドラフト/Undo/Redo 共有、閉窓・再表示後の履歴保持、表示同期の無履歴化、別シート隔離 | `sheet-desktop/src/{g2_editor.rs,main.rs}` (`SheetWorkspace` / `CompareWindow`) | `g2_editor::tests::r4_g2_shared_session_compare_window_undo_redo_and_isolation` | 主窓編集→別窓 Undo、別窓編集→主窓 Redo、閉窓/再表示後履歴保持、表示同期で世代不変、別シート B 非伝播、基準復帰で `dirty == false`（CI 自動） | **ローカル検証済み（独立監査待ち）** |
| `T-UI-03` | IME 未確定入力保護（未確定文字列を `Session` へ入れない・Enter/Esc/閉窓/切替抑止・二重確定防止）、キー配送、マウス/Tab 巡回 | `sheet-desktop/src/{g2_editor.rs,main.rs}` | `r4_g2_profile_status_readonly_ime_and_recovery_roundtrip`, `r4_g1_gpui_action_dispatch_and_focus_traversal` | IME 状態ガードは CI 自動、キー配送はローカル実窓。**物理日本語 IME・マウス操作・Tab/Shift+Tab 視覚フォーカス・無効ボタン除外の目視は未実施（未判定・R4 全体合格前必須）** | 自動合格・**実機目視未判定** |
| `T-UI-04` / `05` / `06` | 3 テーマ・実ぼかし背景（HC 強制非表示/復帰復元）・折り返し・状態バッジ（色＋文字） | `sheet-desktop/src/{background.rs,theme.rs,main.rs}` | `tests::aud_87_*`, `tests::aud_88_*`, `tests::aud_90_*` | ぼかし/テーマ遷移/起動設定は CI 自動＋ローカル実窓。**ライト 100%・ダーク 150%・200%・高コントラストでの折り返し・文字切れ・比較別窓の実機目視は未実施（未判定・R4 全体合格前必須）** | 自動合格・**実機目視未判定** |
