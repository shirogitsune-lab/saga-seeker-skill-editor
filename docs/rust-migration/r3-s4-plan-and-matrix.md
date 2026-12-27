# R3-S4 要件・原典・試験 ID 対応表（AI 向け Markdown v2・新規シート生成）

作成日: 2026-12-26（R3-S3 正式合格基点 `cfd9de372b0d5dfe14cc96433c8452bb31fc7bea`、互換性基準 Python v2.3.0 `27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd`）。

本書は R3-S4 の初期移管項目（AUD-76・78・79）、非 GUI の AI 向け Markdown 形式 v2（出力・8 分類判定・保守的取込プレビュー）、および ADR 0007 / Phase 0 確定スキーマに基づく新規シート生成の要件・原典・試験 ID 対応表を定める。

## 1. R3-S4 初期移管項目の対応状況

| 監査 ID | 内容 | 実装・検証箇所 | 状態 |
|---|---|---|---|
| `AUD-76` | S2・S3 の試験 ID と試験関数名の機械照合（正本・Vault・`REQUIRED_TESTS`・Rust 定義） | `scripts/check_vault_consistency.py`（自己試験 12a〜12f 追加）、`vault/wiki/testing/test-and-ci-matrix.md`（`d6ab35e`） | ローカル検証済み・独立監査待ち |
| `AUD-78` | 同梱 `libwebp` 上流著作権表示・BSD-3-Clause 本文の `notices.txt` 収録＋欠落検出、PE インポート表と合成 WebP 容量の Artifacts 化 | `experiments/notices.hbs`、`scripts/sanitize_rust_audit.py`（自己試験 11/11）、`scripts/collect_rust_binary_report.py`、`.github/workflows/rust-product.yml`（`c97d515`） | ローカル検証済み・独立監査待ち（製品バイナリ配布前再確認を継続） |
| `AUD-79` | 画像 256 MiB 上限超過の型付きエラー識別（`CoreError::MemoryLimitExceeded`） | `sheet-core/src/{lib.rs,image_check.rs,image_pipeline.rs}`、`s3_image_pipeline.rs`（`ff5c77b`） | ローカル検証済み・独立監査待ち |

## 2. R3-S4 要件・原典・試験 ID 対応表（S4-01〜S4-05）

| 試験 ID | 要件・対象（原典） | 対応する主な試験関数 | 合格条件 | 状態 |
|---|---|---|---|---|
| `S4-01` | AI Markdown v2 出力（`core/markdown_interchange.py`・ADR 0008・0010） | `s4_01_markdown_v2_export_all_memories_and_special_chars` | 通常の思い出全件（7 件目以降の JSON 専用含む）出力、LF 正規化、本文中の見出し・テキストブロック境界・バックスラッシュ・HTML 特殊文字のエスケープ往復を確認する | ローカル検証済み（独立監査待ち） |
| `S4-02` | AI Markdown 8 分類判定・8 MiB 上限・UTF-8・旧形式同意・不正構造拒否・巨大枠番号拒否（AUD-80） | `s4_02_markdown_8_classifications_bounds_utf8_and_legacy_consent`, `aud_80_legacy_personality_slot_overflow_and_bounds` | 8 分類、8 MiB 直前/一致/超過、不正 UTF-8・NUL 拒否、UTF-8 BOM・CRLF 正規化、旧形式の未同意拒否（`ConsentRequired`）と同意時解析、スキル 7 件以上・重複・未知性格・巨大枠番号 `18446744073709551616` のエラー判定を確認する | R3-S4 正式合格済み（`8750dad`）・AUD-80 ローカル検証済み（独立監査待ち） |
| `S4-03` | 新規空シート・Markdown 由来シート生成と再読込・編集（`core/phase0_candidate_sheet.py`・ADR 0007） | `s4_03_new_blank_and_markdown_sheet_generation_and_reload` | `formatVersion: "1.0.0"`・`charm: "E"`・既定 WebP・CSP・HTML/JSON 一致、スキル `sk1..skN` オリジナル化、非復元項目除外、外部注入 ID/時刻、再読込・編集・再描画の成功を確認する | R3-S4 正式合格済み（`8750dad`） |
| `S4-04` | Python v2.3.0（固定 SHA `27b38bf9`）との差分比較 | `s4_04_differential_comparison_markdown_and_new_sheet_against_v230` | 固定版 Python v2.3.0 隔離ツリーに対し、比較対象合成ケース（同一注入 ID・時刻・既定 WebP）で Markdown v2 出力・空シート HTML・Markdown 由来新規シート HTML の全バイト一致（0 差分）を確認する（適用範囲は比較対象ケースに限定） | R3-S4 正式合格済み（`8750dad`） |
| `S4-05` | `Session` 層の未保存出力・プレビュー失敗/取消時の状態保持・新規シート NTFS 保存 | `s4_05_session_unsaved_markdown_export_preview_failure_and_save_new_sheet` | 未保存編集を反映した v2 出力で保存基準・`dirty`・Undo/Redo・復旧状態・原本が変わらないこと、取込失敗/旧形式取消時に編集状態が保持されること、新規シートの NTFS 読込・編集・別名保存を確認する | ローカル検証済み（独立監査待ち） |
