# R3-S2 全 9 区画互換性対応表・受け入れ試験仕様（S2-01〜S2-15）

作成日: 2026-12-26（R3-S1 正式合格基点 `d31748e3d74488603ecb9f7620480ed7c174eebc`、互換性基準 Python v2.3.0 `27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd`）。

本書は R3-S2 の実装前互換性調査（指示書 9 節）および受け入れ試験管理単位 `S2-01`〜`S2-15`（指示書 13 節）を定義する正本である。

## 1. 承認済み挙動差（ADR 0016）

Python 版 v2.3.0 との間で ADR 0016 により正式承認されている挙動差は以下の 3 件のみである。これ以外の未説明な差分は許容しない。

1. **性格とスキルの編集可否判定の分離**: `skills` が読取専用でも `personalities` が正常なら編集可能とし、逆も独立判定する。
2. **重複 JSON キー検出の全 9 区画への拡大**: ルート／`data` 直下の未割当重複は全シート読取専用、区画内の重複キーは該当区画のみ `duplicate-key` で読取専用とする。
3. **プロフィールの Undo 履歴共有**: 単一の `Session` 内で Undo/Redo 履歴を共有する（複数窓の共有は R4 GUI で接続）。

## 2. 全 9 区画 互換性対応表（Python v2.3.0 対 Rust `sheet-core`）

| 区画 | Python 参照実装 | Rust 実装（R3-S2 対象） | 読込・診断条件 | 編集・局所パッチ条件 | 保存時不変条件 | R3-S2 試験 / 後続移管 |
|---|---|---|---|---|---|---|
| `name` | `character_sheet.py` (`load_character_sheet`, `render_character_sheet`) | `sheet-core::sheet` (`diagnose_name`, `set_name`) | `data.name` 文字列かつ `#name-value` プレーンテキスト一致（空は `（未入力）` 許容） | JSON 文字列トークン＋`#name-value` 内部テキストを局所置換 | 未編集区間・改行・未知キー保持 | `S2-01`, `S2-04`, `S2-05`, `S2-12` |
| `profile` | `character_sheet.py` (`_load_profile_html`, `set_profile`) | `sheet-core::sheet` (`diagnose_profile`, `set_profile_field`) | 7 項目文字列＋`#detail` 配下 `div.tab-content[data-tab-key]` 一致、属性なし `<br>` 意味改行 | 変更項目のみ JSON 文字列＋HTML 内容置換（空は `（未入力）`） | 未編集 6 項目・混在改行保持 | `S1-01..04`, `S2-05`, `S2-11` |
| `status` | `character_sheet.py` (`_load_status_html`, `set_status`) | `sheet-core::models::StatusField/Rank`, `sheet-core::sheet` | 可視 6 能力 `E..S`＋`charm` 文字列、`ul#abilities-value > li` 厳密 6 行・ラベル・6 連ゲージ一致 | JSON ランク文字列＋`.parameter-rank`＋6 連ゲージ `li` を局所置換。`charm` は JSON 専用保持 | `charm`・未編集能力・ラベル属性保持 | `S2-01`, `S2-02`, `S2-09`, `S2-12` |
| `icon` | `character_sheet.py` (`_load_icon_html`) | `sheet-core::sheet` (`diagnose_icon`, `IconInfo`) | `data.icon.{mime,dataUri}` 文字列かつ `img#icon-value[src]` 一致（読込時非デコード） | R3-S2 は読込・診断・既存バイト（PNG/WebP）保持。WebP 変換は **R3-S3 移管** | 未編集 Base64・PNG/WebP バイト不変 | `S2-01`, `S2-10`, `T-SURVEY-08`（保持） |
| `skills` | `character_sheet.py`, `skill_classifier.py`, `sheet_editor.py`, `html_li_patcher.py` | `sheet-core::models::Skill*`, `sheet-core::sheet` | `data.skills` オブジェクト配列、`ul#skills-value > li` 直接子、`len(li) >= len(skills)` かつ末尾余剰は安全空き枠。固定順 5 分類 | オリジナル編集（異常 ID は明示同意時のみ未使用 `skN` 修復）、保護デフォルト置換（二重確認必須）、並替（未編集オブジェクト/li を生バイト保持） | 非 `skN` ID・`key` 欠落・未知キー/属性・末尾空き枠保持 | `S2-06`, `T-SURVEY-04..06`, `S2-12`（カタログ選択は **R3-S3**） |
| `personalities` | `character_sheet.py`, `personality_editor.py` | `sheet-core::models::Personality*`, `sheet-core::sheet` | `ul#personality-value > li` 厳密 6 枠、0..6 件連続・重複不可、HTML と `name` 一致。スキルと独立判定 | 変更スロットのみ JSON オブジェクト＋`li` テキスト置換、末尾追加/削除（`&nbsp;`）。カタログ本体は **R3-S3 移管** | 未編集オブジェクト・未知属性保持 | `S2-07`, `S2-12` |
| `memories` | `character_sheet.py` (`_load_memories`, `move_memory` 等), `html_li_patcher.py` | `sheet-core::models::Memory*`, `sheet-core::sheet` | `ul#memories-value > li` 厳密 6 枠、0..5 は HTML 連動・6 以降は JSON 専用、上限 15 件（超過既存は保持）、タグ `PIPE`/`JSON` 一致 | 本文/タグ局所編集（元タグ形式維持）、0..5↔6+ 移動（既存 JSON/HTML 生バイト移動・昇格時新規 `li` 生成）、追加/削除/空白枠変換 | 未編集思い出・未知属性・タグ順序/重複/空文字保持 | `S2-08`, `T-SURVEY-07`, `S2-12` |
| `voiceId` | `character_sheet.py` (`_load_voice_and_icons`) | `sheet-core::sheet` (`diagnose_voice_id`, `voice_id`) | 任意キー（欠落許容）、存在時は非サロゲート文字列、重複キー禁止 | R3-S2 は欠落/空/設定済みの区別と既存値バイト保持。カタログ選択は **R3-S3 移管** | 他区画編集時の `voiceId` バイト不変 | `S2-01`, `S2-10` |
| `subIcons` | `character_sheet.py` (`_load_voice_and_icons`) | `sheet-core::sheet` (`diagnose_sub_icons`, `sub_icons`) | 任意キー（欠落許容）、最大 8 件、`label` ≤20 文字・`image/webp`＋`data:image/webp;base64,`、重複キー禁止 | R3-S2 は欠落/空/設定済みの区別と既存値バイト保持。画像展開・編集は **R3-S3 移管** | 他区画編集時の `subIcons` バイト不変 | `S2-01`, `S2-10` |

## 3. R3-S2 受け入れ試験 ID（S2-01〜S2-15）

**2026-12-26 正式合格済み（基点 `39490bc6633f46a27cf6faae9a425c38f998338a`、Rust Product CI #15・#16 各 47 件成功、通常 CI #98 Python 498×2 成功）**。以下は各試験 ID の対応表および過去の時点記録である（`T-SURVEY-08` の 512×512 WebP 品質 90 変換および `AUD-70` の比較拡張は [r3-s3-plan-and-matrix.md](r3-s3-plan-and-matrix.md) へ移管・実施済み）。

| 試験 ID | 検証対象 | 対応する主な試験関数 | 状態 |
|---|---|---|---|
| `S2-01` | 全 9 区画の正常解析 | `s2_01_parse_all_nine_sections_and_accessors` | ローカル検証済み（GPT 独立監査待ち） |
| `S2-02` | 区画ごとの構造不一致と編集可否 | `s2_02_per_section_mismatch_and_readonly_isolation` | ローカル検証済み（GPT 独立監査待ち） |
| `S2-03` | 全 9 区画の重複 JSON キー検出 | `s2_03_duplicate_json_key_detection_all_nine_sections` | ローカル検証済み（GPT 独立監査待ち） |
| `S2-04` | HTML・JSON 局所パッチと未編集区間保持 | `s2_04_local_patch_preserves_unedited_bytes_and_escapes` | ローカル検証済み（GPT 独立監査待ち） |
| `S2-05` | 名前・プロフィールの複数項目編集と連続保存 | `s2_05_name_and_profile_multi_edit_and_continuous_save` | ローカル検証済み（GPT 独立監査待ち） |
| `S2-06` | スキルの枠、ID、分類、並び順 | `s2_06_skills_classification_id_repair_and_reorder` | ローカル検証済み（GPT 独立監査待ち） |
| `S2-07` | 性格キーワードとスキルの独立判定 | `s2_07_personalities_independent_of_skills_and_patching` | ローカル検証済み（GPT 独立監査待ち） |
| `S2-08` | 思い出の表示境界・件数・タグ | `s2_08_memories_display_boundary_limits_and_tags` | ローカル検証済み（GPT 独立監査待ち） |
| `S2-09` | ステータスの構造と編集契約 | `s2_09_status_structure_and_local_patch` | ローカル検証済み（GPT 独立監査待ち） |
| `S2-10` | 画像・追加アイコン・ボイスの既存値保持 | `s2_10_icon_subicons_voice_preservation` | ローカル検証済み（GPT 独立監査待ち） |
| `S2-11` | 319 件由来の合成回帰試験（`T-SURVEY-01`〜`08`） | `s2_11_survey_319_synthetic_regression_suite` | ローカル検証済み（GPT 独立監査待ち） |
| `S2-12` | Python v2.3.0 との差分比較（固定 SHA `27b38bf9`） | `s2_12_differential_comparison_all_sections_against_v230` | **R3-S2 正式合格済み（`39490bc`）**（`5225813` 時点の履歴: 合成入力 1 件の 9 区画診断および名前・プロフィール・ステータス・思い出タイトル/タグ編集の出力比較で 0 差分。スキル・性格・思い出 6↔7 移動への比較拡張は AUD-70 として R3-S3 の `S3-01` で実装済み → [r3-s3-plan-and-matrix.md](r3-s3-plan-and-matrix.md)） |
| `S2-13` | 複数区画編集と Undo/Redo | `s2_13_multi_section_session_undo_redo_dirty_and_stale_save`, `aud_69_post_save_undo_redo_and_delayed_skill_save`, `aud_72_skill_id_repair_history_and_post_save_undo` | **R3-S2 正式合格済み（`39490bc`）**（履歴: `7271e01` 時点で AUD-69 確認・AUD-72 分離、`39490bc` で AUD-72 正式採用・CI #15/#16 合格。`null`/重複 ID と連続 Undo 拒否の追加検証は AUD-73 として R3-S3 の `S3-03` で実施 → [r3-s3-plan-and-matrix.md](r3-s3-plan-and-matrix.md)） |
| `S2-14` | 不正入力・上限値・パッチ競合 | `s2_14_invalid_inputs_bounds_and_patch_conflicts` | ローカル検証済み（GPT 独立監査待ち） |
| `S2-15` | R3-S1 保存基盤の回帰検証 | 既存 R3-S1 全 31 試験（結合/単体 28＋`compile_fail` doctest 3） | ローカル回帰合格（GPT 独立監査待ち） |
