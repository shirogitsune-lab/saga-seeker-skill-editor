# R3-S5 障害注入・2 世代復旧・設定移行・変異試験および R3 全体総合整理

作成日: 2026-12-27（R3-S4 正式合格基点 `8750dad4cc4048fd6240101753b78f2900e821e9`、R3-S5 初回独立監査基点 `a218bdb79ef3fbe8295aebd835a29592b88f646d`、第 2 回独立監査基点 `5a80588a8d25336b54e3b7d3356b9379b78ed217`、互換性基準 Python v2.3.0 `27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd`）。

本書は R3-S5 の初期修正（AUD-80）、Windows 障害試験・2 世代復旧（`T-SAFE-07b`）・HKCU 読取専用設定移行・安全性変異試験の要件対応表、AUD-81〜83 の修正・再検証記録、R4 初期移管（AUD-84・85）、および R3 全体（`T-CORE`・`T-SURVEY`・`T-SAFE`）の総合整理を定める。

## 0. 独立監査の履歴（基点 `a218bdb`・`5a80588`）と保留理由

- **基点 `a218bdb`（AUD-81〜83 修正前）**: [Rust Product #25 (`52033803838`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52033803838)（push 先 `a218bdb`）および [#26 (`52033807679`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52033807679)（PR マージ SHA `454625aceebfad4f3ce391b0aa90ecb8b8724c2b`）で通常の Rust 試験各 67 件成功（必須 64＋doctest 3）、Rust 監査成果物ハッシュ計 24 件一致。通常 [CI #103 (`52033807681`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52033807681) は Python 3.11・3.13 各 498 件成功（各 5 件対象外、Windows 配布ビルドスキップ）。AUD-80・`S5-01`・`S5-03` を確認済み。旧変異レポートは終了コード 101 のみで個々の失敗原因が確定できないため、旧 4/4 は引き続き合格根拠から除外する。
- **基点 `5a80588`（AUD-82 残件修正前）**: [Rust Product #27 (`52036432136`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52036432136)（push 先 `5a80588`）および [#28 (`52036438356`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52036438356)（PR マージ SHA `f52caf430992ec9267945fa895df25aa682cd4ab`）で各 68 件成功（必須 65＋doctest 3）、Rust 監査成果物ハッシュ計 24 件一致。通常 [CI #104 (`52036438347`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52036438347) は Python 3.11・3.13 各 498 件成功（各 5 件対象外、Windows 配布ビルドスキップ）。
  - **確認済み**: AUD-81（無変異 4 件成功・変異 4 件ともビルド成功＋対象 1 試験実行＋失敗、コンパイル失敗模擬入力は `indeterminate`）、AUD-83（読取不能時の書込拒否、書込直前再走査、16 MiB 超過時の旧控え保持）、および AUD-82 の名前・プロフィールでの子プロセス再終了と破損分岐。
  - **保留理由（AUD-82 残件）**: `5a80588` 時点の `save_recovery_checkpoint` / `apply_recovered_checkpoint` は名前とプロフィール 7 項目のみを扱い、能力値・スキル・性格・思い出の編集を失う問題があったため、**R3-S5・R3 全体の正式合格は保留**となった。今回 `SSSE-DRAFT-2` へ拡張し、全 `Session` 編集可能区画の復旧・基準照合・原子的検証・再保存を修正・ローカル再検証した（**独立再監査待ち**）。

## 1. R3-S5 要件・試験 ID・合格条件・実機／模擬区分

| 試験 ID | 要件・対象（原典） | 対応する試験関数 / スクリプト | 実機 / 模擬区分 | 合格条件 | 状態 |
|---|---|---|---|---|---|
| `AUD-80` | 旧形式 Markdown 性格枠番号の `usize` 超過拒否（`S4-02` 補強） | `aud_80_legacy_personality_slot_overflow_and_bounds` | 自動単体＋固定 v2.3.0 比較 | `- 枠18446744073709551616: <実在名称>` を `personality-slot-range` エラー（`can_create == false`）として拒否し、省略・1・1..6・0・7・未同意を検証する（`f3b2b77`） | **独立監査確認済み（`a218bdb`）** |
| `S5-01` | Windows 実 NTFS ジャンクション経由の原本同一性保護と保存障害マトリクス（R2 4.4） | `s5_01_windows_junction_identity_and_save_fault_matrix`（既存 `S1-05`・`S1-06`・`S1-07` と併用） | **実 NTFS**（`mklink /J`・ハードリンク・共有ロック・DACL）＋**模擬**（`ReplaceFileW` 1175/1176/1177・遅延結果） | 実 NTFS ジャンクション経由の原本上書きを `OriginalOverwriteRejected` で拒否し、原本バイト・ドラフト・`dirty` を保持する。既存 S1 障害群と合わせて `SaveUncertain` 永続制限を維持する | **独立監査確認済み（`a218bdb`）** |
| `S5-02` | v3 専用領域の 2 世代交互復旧控え、`Session` 全編集可能区画の復旧、`T-SAFE-07b` 3 条件、読取不能スロット保護と上限（AUD-38 / AUD-82 / AUD-83） | `s5_02_two_generation_recovery_and_t_safe_07b`, `aud_82_full_session_edit_recovery_and_baseline_validation`, `aud_83_unreadable_recovery_slot_protection_and_limit` | **実ファイル I/O・実子プロセス（終了コード 73）・実 Windows 排他ロック（`share_mode(0)`）** | (1) 名前・プロフィール・能力値・スキル（名称/説明/同意済み ID 修復）・性格・思い出（本文/順序）の単独および複合復旧・再保存・再読込一致、(2) 名前/プロフィール未変更ケースを含む子プロセス異常終了（終了 73）後の再回収、(3) 基準 SHA-256 不一致・旧形式 `SSSE-DRAFT-1`・途中不正時の原子的拒否、(4) 4 種個別破損と AUD-38 保持/破棄、(5) 読取不能スロット非上書きと 16 MiB 上限超過時の既存控え保持 | AUD-83 および名前/プロフィール経路は **確認済み（`5a80588`）**。全編集区画復旧（AUD-82 残件）は **ローカル検証済み（独立再監査待ち）** |
| `S5-03` | v2.3.0 HKCU 3 キーの読取専用移行と v3 優先・異常時既定値（R2 Architecture） | `s5_03_settings_migration_hkcu_readonly_and_fallbacks` | **実隔離 HKCU**（`HKCU\Software\SagaSeekerSkillEditorTest\...`、`KEY_READ`）＋**模擬**（アクセス拒否） | v3 未設定時のみ 3 キーを読取専用移行、不正値は既定値へフォールバックし旧 HKCU へ書き戻さない、v3 既存値を優先し再起動後も維持、読取拒否時も既定値で継続 | **独立監査確認済み（`a218bdb`）** |
| `S5-04` | 重要安全条件の単一変異試験（原本照合・世代判定・復旧世代選択・v3 設定優先、AUD-81） | `scripts/run_r3_s5_mutation_audit.py`（`--self-test` 5/5 含む） | 隔離一時コピー（`rust/`＋`src/saga_seeker_skill_editor/data/*.csv`）での自動変異実行（製品コード無変更） | 無変異版で対象 4 試験各 1 件成功後、M1〜M4 が単一置換・ビルド成功・対象 1 試験実行・対象試験 `FAILED` のみ `killed`（4/4 killed）。コンパイル失敗・0 件・別試験失敗は `indeterminate` として CI 失敗 | **独立監査確認済み（`5a80588`）**（旧 `a218bdb` 4/4 は合格根拠から除外継続） |

## 1.5. 復旧控えの外側ファイル形式・内側ドラフト形式・対象範囲・失敗条件（AUD-82 / AUD-83 明記）

- **外側ファイル形式（`rust/crates/sheet-app/src/recovery.rs`）**:
  - ファイル名: `checkpoint-slot-0.v3rec` / `checkpoint-slot-1.v3rec`（v3 専用ローカルディレクトリに交互格納し、原本ディレクトリへは配置しない）。
  - 外側ヘッダー: 1 行目識別子 `SSSE-V3-RECOVERY-1`、続けて `generation=<u64>`、`payload_len=<usize>`、`sha256=<64 hex>`、空行に続けて厳格 UTF-8 本文を格納する。
  - スロット状態の 4 区分: `Uncreated`（未作成）、`Valid`（検証通過）、`Corrupt`（読取済みでヘッダー・宣言長・SHA-256・UTF-8 のいずれかが不正）、`Unreadable`（共有ロック・アクセス拒否等で未確認）。`Unreadable` スロットは自動上書きせず `AppError::RecoverySlotUnreadable` で拒否し、ロック解除後の再走査で世代番号の逆行・重複を防ぐ。
  - 本文サイズ上限の区別: 復旧本文の上限は **`MAX_RECOVERY_PAYLOAD_BYTES = 16 MiB`**（`16 * 1024 * 1024` バイト）であり、HTML 入力全体の上限（`MAX_HTML_BYTES = 64 MiB`、埋め込み画像等を含む）とは意図的に分離している。16 MiB を超える控え書込要求は `AppError::Io` で拒否し、既存の有効な控えを破壊しない。
- **内側ドラフト形式（`rust/crates/sheet-app/src/session.rs`）**:
  - 現行形式 `SSSE-DRAFT-2`: 先頭行 `SSSE-DRAFT-2`、必須の `baseline_sha256=<64 hex>`（`VerifiedBaseline` の SHA-256）、および現行 `Session` の全編集 API 対象（`name`、プロフィール 7 項目、能力値 6 項目、`skills` の名称・説明・同意済み ID 修復結果、`personalities`、`memories` の本文・並び順・タグ）を厳格なエスケープ付きキー値で記録する。
  - 対象外区画の明示: 現行 `Session` に編集 API を持たない区画（`icon`・`subIcons`・`voiceId`・スキル並べ替え・保護済みデフォルトスキル置換）は今回の復旧対象外とし、R4 GUI 接続と合わせて扱う。
  - 旧形式 `SSSE-DRAFT-1` の扱い: 旧形式は `baseline_sha256` を持たず `name` と `profile.*` のみを記録していたため、`apply_recovered_checkpoint` は未記録項目を復元済みと誤認するリスクや別シート上書きを防ぐ目的で明示エラーにより拒否する。
  - 失敗・拒否条件の原子性: `baseline_sha256` 不一致（別シート・外部更新後の原本）、未知キー・重複キー・不正値・範囲外インデックス・描画検証失敗のいずれかを検出した場合、すべての検証を完了する前に現在値・Undo/Redo 履歴・`VerifiedBaseline`・`generation`・ディスク上の有効控えを変更せず拒否する。

## 2. R3 全体総合整理（`T-CORE`・`T-SURVEY`・`T-SAFE`）

| 区分 | 試験 ID / 対象 | 現在の状態 | 根拠・後続移管 |
|---|---|---|---|
| `T-CORE` | 全 9 区画解析・局所パッチ・重複キー・3 カタログ・画像展開前検査・512×512 WebP q90（`T-CORE-09`）・AI Markdown v2（`T-CORE-11`）・新規シート生成 | **R3 コア範囲合格（合成＋固定 v2.3.0 比較）** | `S1-01`〜`S4-05`（R3-S1〜S4 正式合格、AUD-80 独立監査確認済み）。GUI 接続（6 タブ・切抜 UI・プレビュー UI・追加アイコン専用 API）は **R4 移管** |
| `T-SURVEY` | 319 件匿名構造集計由来 `T-SURVEY-01`〜`08`（混在改行・非 `skN` ID・`key` 欠落・6/7 思い出境界・PNG 非再符号化と WebP 差替） | **合成回帰合格（`S2-11`・`S3-08`・`S3-09`）** | 実非公開キャラクターシート群を用いた回帰検証は **R5 移管**（ローカル専用） |
| `T-SAFE` | 原本保護・ハードリンク・ジャンクション・DACL・`ReplaceFileW` 1175/1176/1177・退避照合・`SaveUncertain`・世代管理・2 世代復旧（`T-SAFE-07b`）・読取不能スロット保護・HKCU 読取専用移行・変異試験 | **ローカル検証済み（独立再監査待ち、`S1-05`〜`07`, `S5-01`〜`04`）** | `S1-05`〜`07` 正式合格済み、`S5-01`・`S5-03`・`S5-04`（AUD-81）・AUD-83 確認済み、`S5-02` 全編集区画復旧（AUD-82 残件）は独立再監査待ち。**R4 初期移管**: **AUD-84**（変異レポート `failure_summary` への具体的な検査箇所・識別子追加）、**AUD-85**（ロック解除後に `RecoveryStore` を再オープンせず同一インスタンスで再試行する回帰試験）、復旧候補提示/選択 UI、読取不能スロット案内 UI、保存済み ID 修復の GUI 案内、追加アイコン専用 API 使用規約、および **AUD-66**（複数ウィンドウ・非同期処理実装前）。最終製品バイナリの PE/DLL・同梱権利表示は **R6/配布前再確認** |
