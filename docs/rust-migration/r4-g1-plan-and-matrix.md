# R4-G1 実装・R4 初期改善（AUD-84・85・86・66）および T-UI-01〜10 対応表

作成日: 2026-12-27（R3 正式合格基点 `23c3c8bd4936407660d55c930866b755edd77a50`、互換性基準 Python v2.3.0 `27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd`）。

## 1. R3 正式合格の確定記録と後続完了条件

- **R3 正式合格基点**: `23c3c8bd4936407660d55c930866b755edd77a50`（[差分 `5a80588...23c3c8b`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/compare/5a80588...23c3c8b)、2 コミット・11 ファイル）。
- **確定した CI・独立監査結果**:
  - [Rust Product #29 (`52038830706`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52038830706)（push `23c3c8b`）および [#30 (`52038837211`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52038837211)（PR マージ検証 SHA `b5cae5e`）で各 69 件合格（必須 66＋doctest 3）、変異 4 件すべて検出、Rust 監査成果物 24 件の SHA-256 一致。両ログから AUD-82 の試験行を除いた場合に検証器が失敗することも GPT が確認済み。
  - 通常 [CI #105 (`52038837116`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52038837116) は Python 3.11・3.13 各 498 件合格・各 5 件対象外、Windows 配布ビルドスキップ。
  - AUD-82 は現行 `Session` の全編集範囲で解消を確認済み。2026-12-27 付の開発者決定により **R3 全体を正式合格**とし、**R4-G1** への移行を承認した。
- **今後の編集 API 追加時の必須条件**: 画像（`icon`）・追加アイコン（`subIcons`）・ボイス（`voiceId`）・スキル並替・デフォルトスキル置換など今後 `Session` へ追加する編集 API は、**復旧控え（`SSSE-DRAFT-*`）への接続と往復試験を各実装工程の完了条件に含める**。
- **未判定のまま維持する範囲**: R5 の非公開実データ検証、および R6 の配布・供給網最終確認。

## 2. R4 初期改善（AUD-84・85・86・66）の実施記録

| 監査 ID | 修正前の挙動 | 期待結果 | 試験名 / スクリプト | 修正後の結果 |
|---|---|---|---|---|
| `AUD-84` | `run_r3_s5_mutation_audit.py` の `failure_summary` が共通文言 `assertion left == right failed` のみで、同一試験内の失敗箇所を区別できなかった | 失敗した検査のリポジトリ相対ソース位置（`crates/...:<line>:<col>`）を含め、M1〜M4 を識別し、個人環境の絶対パスを除去し、コンパイル失敗は `indeterminate` とする | `scripts/run_r3_s5_mutation_audit.py --self-test`（6/6）＋実変異実行 | M1〜M4 のすべてが個別の `crates/...:<line>:<col>: ...` を記録し、絶対パス除去の自己試験および 4/4 `killed` に合格（**ローカル検証済み・独立監査待ち**） |
| `AUD-85` | ロック解除後に `RecoveryStore` を再オープンする試験のみで、ロック中に開いた同一インスタンスでの再試行が未検証だった | ロック解除後に同一 `RecoveryStore` インスタンスで再試行し、再走査で世代 2 を発見して世代 3 を反対スロットへ書き込み、直前の有効控えを保持する | `aud_85_same_store_instance_retry_after_unlock` | 同一インスタンスで `RecoverySlotUnreadable` 後にロック解除・再試行し、Slot0 へ世代 3 書込・Slot1 世代 2 保持を確認（**ローカル検証済み・独立監査待ち**） |
| `AUD-86` | `session.rs` の復旧処理が `skills.count`/`personalities.count`/`memories.count`/`tags.count` を上限照合前に `Vec::with_capacity` へ渡し、`decode_recovery_json_string` が短い `\u` や未エスケープ引用符・制御文字を通していた | 確保前に原本・仕様上限・実データ量と照合し、不正文字・短い `\u` を拒否する。外側 SHA-256 が一致する合成入力でも異常終了・部分適用せず既存編集・履歴・世代・有効控えを保持する | `aud_86_recovery_bounds_and_strict_string_decode` | 過大件数 4 種・短い `\u12`・未エスケープ引用符・制御文字（すべて有効外側 SHA-256）をエラー拒否し、既存状態・Undo・控え保持を確認（**ローカル検証済み・独立監査待ち**） |
| `AUD-66` | 複数ウィンドウ・非同期保存における誤配送回収、チャネル切断、ワーカー異常終了、正当要求維持の調停機構が未実装だった | `vault/wiki/audits/AUD-66-68.md` の 6 項目を `SaveDispatcher` と `Session::abort_in_flight_on_worker_loss` で設計し、2 セッション同時実行で誤配送回収・不正結果拒否・切断・異常終了を検証する | `aud_66_multi_session_save_dispatch_misdelivery_and_worker_loss` | 誤配送時の所有権返却と発行元再配送、不正結果拒否下の正当要求維持、公開前切断の復旧、公開後ワーカー異常終了の `SaveUncertain` 伝播を確認（**ローカル検証済み・独立監査待ち**） |

## 3. R4-G1 実装内容と `T-UI-01`〜`10` の対象区分

`rust/crates/sheet-desktop` に `gpui-kit = "=1.0.0"`（`default-features = false`, `features = ["gpui-pre", "component"]`）を導入し、R2 §4.5 の G1 骨格（主窓、上部バー、6 タブ骨格、3 テーマ、背景設定、v3 設定保存と v2.3.0 HKCU 読取専用移行）を実装した。未接続のファイル・編集・保存操作は無効とし、偽の成功表示を出さない。状態は色と文字バッジ（`[読取専用]` 等）を併記し、テーマ切替は上段右端、`別名で保存…` は右下端に配置した。

| UI 試験 ID | 対象内容（R2 §4.5） | R4-G1 での扱い | 状態・証跡 |
|---|---|---|---|
| `T-UI-01` | 6 タブ固定順（基本情報・ステータス・スキル・性格キーワード・思い出・ボイス・追加アイコン）と骨格切替 | **G1 対象** | 自動試験 `shell::tests::r4_g1_shell_themes_tabs_settings_and_background` で固定順・前後巡回・直接切替を検証済み（**ローカル検証済み・独立監査待ち**） |
| `T-UI-02` / `02b` | 基本情報アコーディオン・プロフィール比較別窓・Undo 共有 | **R4-G2 移管** | 未着手 |
| `T-UI-03` | キーボード操作・フォーカス・テーマ切替と右下保存 CTA 分離 | **G1 骨格対象**（実保存・IME は G2〜G5） | `Ctrl+Tab` / `Ctrl+Shift+Tab` / `Alt+1〜6` / `Ctrl+,` のアクション接続、上段右端テーマ切替・右下無効保存 CTA を実装し状態遷移を自動検証済み。実機 IME・フォーカス目視は **未判定** |
| `T-UI-04` | 3 テーマ（ライト/ダーク/HC）、背景画像（欠落時フォールバック・HC 強制無効）、設定移行と再起動保持 | **G1 対象** | 自動試験で 3 テーマ・HC 背景強制無効・背景欠落時の単色代替・HKCU 読取移行・再起動後保持を検証済み。**実機表示（ライト 100%・ダーク 150%・200%・高コントラスト）は自動実行環境制約のため未実施（未判定）** |
| `T-UI-05` | 倍率別（100%/150%/200%）折り返し・文字切れ防止 | **G1 骨格＋G2〜G5 実機確認** | `flex_wrap` 基盤を実装。150%/200% の実機目視確認は **未実施（未判定）** |
| `T-UI-06` | 状態バッジ（色＋文字）と警告表示 | **G1 対象** | 全 4 状態（`[準備完了]`・`[未保存]`・`[読取専用]`・`[結果不明]`）の配色と文字併記を実装（**ローカル検証済み**） |
| `T-UI-07`〜`10` | カタログ検索・DnD・思い出境界・Markdown/画像ダイアログ・狐アイコン・終了保護 | **R4-G3〜G5 移管** | 未着手 |
