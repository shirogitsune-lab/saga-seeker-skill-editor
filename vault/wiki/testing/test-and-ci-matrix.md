---
title: "試験ID・再現手順・CI対象SHAマトリクス"
type: concept
status: active
generated: 2026-12-26
tags:
  - testing/matrix
  - ci/github-actions
  - r3/s1-tests
  - aud/47-52
sources:
  - id: reproduce-md
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/8ecb4a4ad865cfef1a7012de5327a13ab36a9692/docs/rust-migration/reproduce.md"
  - id: r2-ui-and-plan
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/8ecb4a4ad865cfef1a7012de5327a13ab36a9692/docs/rust-migration/r2-ui-and-plan.md#L77-L86"
  - id: rust-ci-27
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51903973040"
  - id: rust-ci-20750f8
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51910577203"
---

# 試験ID・再現手順・CI対象SHAマトリクス

確認日: 2027-01-01（R4-G2 `022bb07`・R4-G3a `139885d`・R4-G3b `5212645`・**R4-G3c 正式合格基点 `991891b38baf10509c448920de91988967f57bca`、`AUD-119`〜`129` 全件解決**・**`R4-G3d` ローカル検証完了 `b72d2d7`＋`782b47a`／CI・GPT 独立監査待ち**）。

## 1. 現行の実行済み試験スイート（合成データ）

| スイート | 実行起点・再現コマンド | 直近の確認結果 | 除外・未判定の範囲 |
|---|---|---|---|
| Python v2.3.0 公開試験 | リポジトリ直下: `uv run pytest -q --basetemp=work\pytest-agent -o cache_dir=work\.pytest-agent-cache` | [CI #94 (`51932473056`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51932473056)（`190f35b`）成功（Python 3.11・3.13 各 498 件成功＝計 996 件・各 5 件除外、Windows 配布ビルドはスキップ）。新規 Rust 製品コードの CI ではない | 非公開実シート統合試験（`SAGA_SEEKER_PRIVATE_FIXTURES`）はローカル専用 |
| Rust 製品版 R3〜R4-G3 初期・`V3-NR` 試験 | `rust/`: `cargo test --workspace --locked` | **R3 (`23c3c8b`)・R4-G1 (`24692b7`)・R4-G2 (`022bb07`)・`V3-NR` (`46c66fc`、92/92) 正式合格済み**。R4-G3 初期対応（`AUD-94`・`AUD-95`・表示文言整理）後はローカル Windows 11 x64 NTFS で **96/96 合格（必須 93＋`compile_fail` doctest 3）・0 除外**＋実窓 GPUI 試験（`aud_94_95_real_window_*`・`aud_91_92_93_*`・`r4_g1_gpui_action_*`）＋`wasm32-unknown-unknown` 互換チェック合格（**push 後 CI・独立再監査待ち**） | 物理日本語 IME・実窓手動 `×`/OS `Alt+F4`・マウス/Tab 目視・ライト 100%・ダーク 150%・200%・HC 目視は未判定。`cargo-nextest` はローカル未導入のため未実施。Web 版物理日本語 IME・全角記号フォント解消は未判定 |
| GPUI Kit Wasm 試作検証（案 1・非公開） | `rust/`: `cargo run -p sheet-app --example generate_wasm_fixture --locked -- ../work/wasm-verify`、`experiments/wasm-gpui/`: `cargo build --release --target wasm32-unknown-unknown --locked`＋`verify_browsers.mjs`・`verify_firefox.mjs`、`scripts/package_wasm_audit.py`、`scripts/test_wasm_audit_negative.py` | **基点 `46c66fc` CI（#47 `52513321078`・#48 `52513326650`［PR マージ SHA `d21f6afb`］）成功、`AUD-96`〜`103` 従来判定維持・`AUD-104`・`AUD-105` 独立監査合格**。Chrome 17/17（`1,063 / 1,134 ms`）・Edge 17/17（`657 / 1,032 ms`）・Firefox 16/16（`2,999 / 3,682 ms`）、API `7,817 B`・Chrome/Edge 画面入力 `7,613 B` 一致。ZIP 6/6・内部 SHA-256 合計 34/34 一致。`package_wasm_audit.py`（既存 `5/5`・`aud102=16/16`・`aud103=13/13`・`aud105=14/14`）＋`test_wasm_audit_negative.py`（`baseline=8/8`・`ctrl=1/1`・`aud102_cli=8/8`・`aud103_cli=8/8`・`aud104_reg=3/3`・`aud105_cli=14/14`・ID 同期 `1/1`・WF 検査 `1/1`） | 過去の `6f883c3` 18 件失敗の根本原因は未確定、`cc9529c` の Case 7 CI 失敗は履歴として保持。全角スラッシュ `／` 豆腐、物理日本語 IME、標準プロファイル・実窓/200% ズーム/HC 目視、Safari は未判定。API `7,817 B`・UI `7,613 B` は現行合成 fixture 実測値であり将来の固定仕様ではない。Pages 公開なし |
| Rust R1-A 通常試験 | `experiments/gpui`: `cargo test --locked --example r1a` | 3 件成功（[Rust R0 #28 (`51910577203`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51910577203) 組み込み済み） | 対話・描画系は対象外 |
| Rust R1-B 通常試験 | `experiments/gpui`: `cargo test --locked --example r1b` | 18 件成功・10 件除外（[Rust R0 #28 (`51910577203`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51910577203)） | 対話型デスクトップ・模擬異常終了（終了値 73）は個別実行 |
| R1-B ハーネス自己試験 | リポジトリ直下から `pwsh -NoProfile` で `$ErrorActionPreference = 'Stop'`, `$PSNativeCommandUseErrorActionPreference = $true`, `$env:CARGO_PROFILE_DEV_DEBUG = '0'`, `$env:CARGO_INCREMENTAL = '0'` を設定し `experiments/gpui` へ移動して `../r1b/test-bench-stage8.ps1` を実行（本体: `experiments/r1b/test-bench-stage8.ps1`・`experiments/r1b/bench-aud20.ps1`・`experiments/r1b/stage8-lib.ps1`） | 修正後（`20750f8`）でローカル 5/5 回合格および [Rust R0 #28 (`51910577203`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51910577203) 全 4 ジョブ成功（`TEST_BENCH_STAGE8_OK`、AUD-41 解決済み） | 過去の Rust #26・#27 失敗は履歴として保持 |
| Vault・監査スクリプト検査 | リポジトリ直下: `python scripts/check_vault_consistency.py --self-test`、`check_cargo_audit.py --self-test`、`sanitize_rust_audit.py --self-test`、`verify_rust_test_results.py --self-test`、`run_r3_s5_mutation_audit.py --self-test`、`package_wasm_audit.py --self-test`、`test_wasm_audit_negative.py` | `check_cargo_audit.py`（AUD-96 合格・5/5）、`package_wasm_audit.py`（既存 5/5・`aud102=16/16`・`aud103=13/13`・`aud105=14/14`）、`test_wasm_audit_negative.py`（`baseline=8/8`・`ctrl=1/1`・`aud102_cli=8/8`・`aud103_cli=8/8`・`aud104_reg=3/3`・`aud105_cli=14/14`・ID 同期 1/1・WF 検査 1/1）ほか全検査スクリプト合格（`AUD-104`・`AUD-105` は `46c66fc` で独立監査合格） | Wasm 監査基盤の一連の修正は完了済み |

## 2. R3-S1 受け入れ試験 ID（正式合格済み `d31748e`・R3-S2 回帰確認済み）

正本は [r2-ui-and-plan.md](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/64bb3a60dcb07fbcddcbeba30b6035f8b6248f0e/docs/rust-migration/r2-ui-and-plan.md#L77-L86)（AUD-52 追記済み）。基点 `d31748e` の 31 試験は Rust Product CI #9・#10 および GPT 独立監査に合格し、2026-12-26 に R3-S1 正式合格が確定した。R3-S2 実装後も全 31 試験のローカル回帰合格を確認済みである。復旧直後の再障害は R3-S5 の `T-SAFE-07b` へ割り当てる。

| 試験 ID | 正本の試験目的 | 対応する監査 ID | 状態 |
|---|---|---|---|
| `S1-01` | 合成 HTML の読込、診断、異常区画の保護 | AUD-40 | 正式合格済み（`d31748e`・R3-S2 回帰合格） |
| `S1-02` | プロフィール編集、別名保存、未編集区間の保持 | AUD-40 | 正式合格済み（`d31748e`・R3-S2 回帰合格） |
| `S1-03a` | B から C への無編集連続保存（全バイト一致） | AUD-35・46 | 正式合格済み（`d31748e`・R3-S2 回帰合格） |
| `S1-03b` | B 保存後に同一項目を再編集して C へ保存（B・原本不変） | AUD-35・46 | 正式合格済み（`d31748e`・R3-S2 回帰合格） |
| `S1-03c` | B 保存直後の保存基準（B）に対する Undo・Redo と未保存判定 | AUD-35・46 | 正式合格済み（`d31748e`・R3-S2 回帰合格） |
| `S1-03d` | C 保存直後の保存基準（C）に対する Undo・Redo と未保存判定 | AUD-35・46 | 正式合格済み（`d31748e`・R3-S2 回帰合格） |
| `S1-04` | v2.3.0 とのバイト差分・診断差分の比較 | ADR 0016・AUD-40・60 | 正式合格済み（`27b38bf9` 固定隔離比較 0 差分・R3-S2 回帰合格） |
| `S1-05` | 原本・既存宛先の保護、DACL（`dwReplaceFlags = 0`）、公開前の外部変更 | AUD-37・43・44・57・65 | 正式合格済み（`d31748e`・R3-S2 回帰合格） |
| `S1-06` | 置換の部分失敗（`1175`/`1176`/`1177`）、退避内容の照合（8-1〜8-4）、結果不明時の再保存禁止 | AUD-36・42・43・44・52・59 | 正式合格済み（`d31748e`・R3-S2 回帰合格） |
| `S1-07` | 非同期保存中の世代変更、後続編集の保護 | AUD-39・52・58・63・64 | 正式合格済み（`d31748e`・R3-S2 回帰合格） |

## 2.5. R3-S2 受け入れ試験 ID（ローカル 15 項目検証済み・GPT 独立監査待ち）

正本は `docs/rust-migration/r3-s2-compatibility-matrix.md`。R3-S2 の新規 14 試験および R3-S1 全 31 試験の回帰検証はローカル Windows 11 x64 NTFS で全件合格している（GPT 独立監査・正式合格待ち）。

| 試験 ID | 正本の試験目的 | 対応する試験関数 | 状態 |
|---|---|---|---|
| `S2-01` | 全 9 区画の正常解析 | `s2_01_parse_all_nine_sections_and_accessors` | ローカル合格（GPT 独立監査待ち） |
| `S2-02` | 区画ごとの構造不一致と編集可否 | `s2_02_per_section_mismatch_and_readonly_isolation` | ローカル合格（GPT 独立監査待ち） |
| `S2-03` | 全 9 区画の重複 JSON キー検出 | `s2_03_duplicate_json_key_detection_all_nine_sections` | ローカル合格（GPT 独立監査待ち） |
| `S2-04` | HTML・JSON 局所パッチと未編集区間保持 | `s2_04_local_patch_preserves_unedited_bytes_and_escapes` | ローカル合格（GPT 独立監査待ち） |
| `S2-05` | 名前・プロフィールの複数項目編集と連続保存 | `s2_05_name_and_profile_multi_edit_and_continuous_save` | ローカル合格（GPT 独立監査待ち） |
| `S2-06` | スキルの枠、ID、分類、並び順 | `s2_06_skills_classification_id_repair_and_reorder` | ローカル合格（GPT 独立監査待ち） |
| `S2-07` | 性格キーワードとスキルの独立判定 | `s2_07_personalities_independent_of_skills_and_patching` | ローカル合格（GPT 独立監査待ち） |
| `S2-08` | 思い出の表示境界・件数・タグ | `s2_08_memories_display_boundary_limits_and_tags` | ローカル合格（GPT 独立監査待ち） |
| `S2-09` | ステータスの構造と編集契約 | `s2_09_status_structure_and_local_patch` | ローカル合格（GPT 独立監査待ち） |
| `S2-10` | 画像・追加アイコン・ボイスの既存値保持 | `s2_10_icon_subicons_voice_preservation` | ローカル合格（GPT 独立監査待ち） |
| `S2-11` | 319 件由来の合成回帰試験（`T-SURVEY-01`〜`08`） | `s2_11_survey_319_synthetic_regression_suite` | ローカル合格（GPT 独立監査待ち） |
| `S2-12` | Python v2.3.0 との差分比較（固定 SHA `27b38bf9`） | `s2_12_differential_comparison_all_sections_against_v230` | **R3-S2 正式合格済み（`39490bc`）**（`5225813` 時点の履歴: 合成入力 1 件の 9 区画診断・名前/プロフィール/ステータス/思い出タイトルとタグ編集で 0 差分。スキル・性格・思い出 6↔7 移動拡張は AUD-70 として R3-S3 `S3-01` で実装済み） |
| `S2-13` | 複数区画編集と Undo/Redo | `s2_13_multi_section_session_undo_redo_dirty_and_stale_save`, `aud_69_post_save_undo_redo_and_delayed_skill_save`, `aud_72_skill_id_repair_history_and_post_save_undo` | **R3-S2 正式合格済み（`39490bc`）**（履歴: `7271e01` 時点で AUD-69 確認・AUD-72 分離、`39490bc` で AUD-72 正式採用。AUD-73 は R3-S3 `S3-03` で実施済み） |
| `S2-14` | 不正入力・上限値・パッチ競合 | `s2_14_invalid_inputs_bounds_and_patch_conflicts` | ローカル合格（GPT 独立監査待ち） |
| `S2-15` | R3-S1 保存基盤の回帰検証 | R3-S1 全 31 試験（結合/単体 28＋doctest 3） | ローカル合格（GPT 独立監査待ち） |

## 2.6. R3-S3 受け入れ試験 ID（正式合格済み `cfd9de3`）

正本は `docs/rust-migration/r3-s3-plan-and-matrix.md`。基点 `cfd9de3` の 58 試験は Rust Product CI #21・#22 および GPT 独立監査に合格し、2026-12-26 に R3-S3 正式合格が確定した。

| 試験 ID | 正本の試験目的 | 対応する試験関数 / スクリプト | 状態 |
|---|---|---|---|
| `S3-01` | AUD-70 固定版 Python v2.3.0 比較の拡張 | `s3_01_aud70_v230_diff_skills_personalities_and_memory_boundary` | 正式合格済み（`cfd9de3`） |
| `S3-02` | AUD-71 Vault 双方向整合性検査の S2 拡張 | `scripts/check_vault_consistency.py` (`--self-test`) | 正式合格済み（`cfd9de3`） |
| `S3-03` | AUD-73 `null`・重複スキル ID と保存後 Undo 連続拒否 | `aud_73_null_and_duplicate_skill_id_repair_and_repeated_undo` | 正式合格済み（`cfd9de3`） |
| `S3-04` | デフォルトスキル 96 件・性格キーワード 150 件カタログ | `s3_04_default_skills_and_personality_catalogs` | 正式合格済み（`cfd9de3`） |
| `S3-05` | ボイス CSV カタログ（1 MiB 上限・8 列厳格） | `s3_05_voice_catalog_csv_bounds_and_validation`（`voiceId` パッチは `S3-08` で検証） | 正式合格済み（`cfd9de3`） |
| `S3-06` | 画像展開前セキュリティ検査（PNG/JPEG/WebP・EXIF・正方形切抜計算） | `s3_06_image_pre_decode_bounds_exif_and_crop_validation` | 正式合格済み（`cfd9de3`） |
| `S3-07` | 追加アイコン（`subIcons` 最大 8 件・読込時検証・未知キー保持・`voiceId` 同時削除） | `s3_07_sub_icons_validation_and_local_patch`, `aud_74_simultaneous_voice_and_sub_icons_removal`, `aud_75_sub_icons_load_validation_and_unknown_key_preservation` | 正式合格済み（`cfd9de3`） |
| `S3-08` | メイン画像（`icon`）の非展開保持・既成 1×1 WebP 差替・`voiceId` 局所パッチ（`T-SURVEY-08`） | `s3_08_main_icon_png_preservation_and_webp_replacement_and_voice_patch` | 正式合格済み（`cfd9de3`） |
| `S3-09` | PNG/JPEG/WebP 実画素デコード・EXIF 回転 1..8・切抜・512×512 WebP 品質 90 変換・段階別 256 MiB 上限整合（AUD-77） | `s3_09_real_image_decode_exif_crop_and_512_webp_q90`, `aud_77_stage_peak_memory_and_16bit_pre_decode_rejection` | 正式合格済み（`cfd9de3`・AUD-79 補強済み） |

## 2.7. R3-S4 受け入れ試験 ID（ローカル 5 項目検証済み・GPT 独立監査待ち）

正本は `docs/rust-migration/r3-s4-plan-and-matrix.md`。

| 試験 ID | 正本の試験目的 | 対応する試験関数 | 状態 |
|---|---|---|---|
| `S4-01` | AI Markdown v2 出力（全思い出・LF・特殊文字往復） | `s4_01_markdown_v2_export_all_memories_and_special_chars` | ローカル合格（GPT 独立監査待ち） |
| `S4-02` | AI Markdown 8 分類・8 MiB・UTF-8・旧形式同意・不正拒否・巨大枠番号拒否（AUD-80） | `s4_02_markdown_8_classifications_bounds_utf8_and_legacy_consent`, `aud_80_legacy_personality_slot_overflow_and_bounds` | R3-S4 正式合格済み（`8750dad`）・AUD-80 ローカル合格（独立監査待ち） |
| `S4-03` | 新規空シート・Markdown 由来シート生成と再読込 | `s4_03_new_blank_and_markdown_sheet_generation_and_reload` | 正式合格済み（`8750dad`） |
| `S4-04` | Python v2.3.0（固定 SHA `27b38bf9`）との比較対象ケース全バイト差分比較 | `s4_04_differential_comparison_markdown_and_new_sheet_against_v230` | 正式合格済み（`8750dad`・比較対象ケース 0 差分） |
| `S4-05` | `Session` 未保存出力・失敗/取消時状態保持・新規シート保存 | `s4_05_session_unsaved_markdown_export_preview_failure_and_save_new_sheet` | 正式合格済み（`8750dad`） |

## 2.8. R3-S5 受け入れ試験 ID（正式合格済み `23c3c8b`）

正本は `docs/rust-migration/r3-s5-plan-and-matrix.md`。基点 `23c3c8b` の 69 試験と変異 4 件検出は Rust Product CI #29・#30 および GPT 独立監査に合格し、2026-12-27 に R3 全体の正式合格が確定した。

| 試験 ID | 正本の試験目的 | 対応する試験関数 / スクリプト | 状態 |
|---|---|---|---|
| `S5-01` | Windows 実 NTFS ジャンクション原本同一性保護・保存障害マトリクス | `s5_01_windows_junction_identity_and_save_fault_matrix` | **正式合格済み（`23c3c8b`）** |
| `S5-02` | v3 専用 2 世代交互復旧控え、`Session` 全編集可能区画復旧、`T-SAFE-07b` 3 条件、読取不能スロット保護と上限（AUD-38 / AUD-82 / AUD-83） | `s5_02_two_generation_recovery_and_t_safe_07b`, `aud_82_full_session_edit_recovery_and_baseline_validation`, `aud_83_unreadable_recovery_slot_protection_and_limit` | **正式合格済み（`23c3c8b`）** |
| `S5-03` | v2.3.0 HKCU 3 キー読取専用移行と v3 優先・異常時既定値 | `s5_03_settings_migration_hkcu_readonly_and_fallbacks` | **正式合格済み（`23c3c8b`）** |
| `S5-04` | 重要安全条件の単一変異試験（AUD-81: 無変異 4/4 成功・変異 4/4 killed、AUD-84: ソース位置付き失敗要約） | `scripts/run_r3_s5_mutation_audit.py` | **正式合格済み（`23c3c8b`）**（AUD-84 拡張はローカル検証済み・独立監査待ち） |

## 2.9. R4 初期改善・R4-G1 受け入れ試験 ID（ローカル検証済み・GPT 独立監査待ち）

正本は `docs/rust-migration/r4-g1-plan-and-matrix.md`。

| 試験 ID | 正本の試験目的 | 対応する試験関数 | 状態 |
|---|---|---|---|
| `R4-INIT` | AUD-66 複数セッション配送・結果/取消要求誤配送回収・ワーカー異常終了、AUD-85 同一インスタンス再試行、AUD-86 確保前上限検証・厳格文字列デコード | `aud_66_multi_session_save_dispatch_misdelivery_and_worker_loss`, `aud_66_cancel_request_misdelivery_recovery_and_isolation`, `aud_85_same_store_instance_retry_after_unlock`, `aud_86_recovery_bounds_and_strict_string_decode` | **独立監査確認済み（`24692b7`）** |
| `R4-G1` | GPUI 主窓・起動時表示反映（AUD-87）・背景画像描画と HC 強制非表示/復帰復元（AUD-88）・6 タブ固定順・キー＋アクション定義・3 テーマ・HKCU 読取移行と再起動保持 | `shell::tests::r4_g1_shell_themes_tabs_settings_and_background`, `tests::aud_87_startup_display_maps_to_window_options_and_persists`, `tests::aud_88_background_asset_detection_decode_hc_override_and_restore`, `tests::r4_g1_gpui_action_dispatch_and_focus_traversal` | **通過済み（`24692b7`）**（背景実窓記録は AUD-90 で訂正済み） |
| `R4-G2` | AUD-90 実ぼかし背景・通常起動「開く…」接続（AUD-91）・比較別窓トークン管理と実二窓フォーカス中 `Ctrl+Z`/`Ctrl+Y` 共有（AUD-92）・両窓共有 IME 変換対象ロック（AUD-93）・Tab 1/2 全 7＋6 項目復旧往復 | `tests::aud_90_background_blur_and_real_window_verification`, `g2_editor::tests::r4_g2_shared_session_compare_window_undo_redo_and_isolation`, `g2_editor::tests::r4_g2_profile_status_readonly_ime_and_recovery_roundtrip`, `g2_editor::tests::aud_92_detached_compare_token_lifecycle_and_failure_rollback`, `g2_editor::tests::aud_93_ime_target_lock_and_cancel_commit_semantics`, `tests::aud_91_92_93_normal_startup_two_window_and_ime_integration` | **正式合格済み（`022bb07`）**（物理 IME/マウス/Tab/4 条件目視は未判定） |
| `V3-NR` | v3 正式改名と旧互換保持、および任意の読み仮名 `data.nameReading`（`NR-01`〜`NR-08`: 保持・独立編集・特殊文字・不正読取専用・GUI IME・`SSSE-DRAFT-2` 復旧・Markdown/新規・Windows↔Web 往復全バイト一致） | `tests::v3_rename_identity_and_legacy_data_preservation`, `nr_01_preserve_absent_empty_and_existing_name_reading`, `nr_02_add_update_name_independence_and_held_deletion`, `nr_03_special_characters_escaping_and_unchanged_bytes`, `nr_04_duplicate_null_number_and_readonly_rejection`, `g2_editor::tests::nr_05_name_reading_ime_composition_undo_redo_and_guard`, `nr_06_name_reading_recovery_crash_and_legacy_draft2_compat`, `nr_07_new_sheet_and_markdown_roundtrip_with_and_without_name_reading`, `nr_08_windows_web_roundtrip_and_fixture_parity` | **独立監査確認済み（`46c66fc`、Rust 92/92・必須 89/89）** |
| `R4-G3-INIT` | `AUD-94`（比較別窓ライフサイクル・遅延イベント拒否・OS/`Alt+F4` 再表示・主窓閉窓カスケード）、`AUD-95`（主窓 IME/未保存閉窓保護・再入抑止）、別件（Tab 3〜6 未接続表記・文言整合） | `g2_editor::tests::aud_94_compare_window_lifecycle_stale_events_and_rapid_toggle`, `g2_editor::tests::aud_95_main_close_guard_ime_unsaved_and_reentrancy`, `tests::aud_94_95_real_window_compare_lifecycle_and_ime_close_guard`, `shell::tests::r4_g3_init_unconnected_tab_labels_and_copy_consistency` | **コード・CI 自動試験範囲で独立監査合格（`c385f9e`、CI #49/#50 96/96・必須 93/93・自己試験 42/42・新規 4 試験欠落検出 8/8。`10ea70f` で CI 対実窓出力明示・`QuitApp` IME 配送試験補強済み。実窓手動確認・物理日本語 IME は未判定）** |
| `R4-G3A` | `AUD-106`〜`AUD-114`（`sheet-core` 全 10 スキル操作＋否定 12 条件、`sheet-app` コマンド・pending・可変長 Undo/Redo・`AUD-72`/`73` 維持・後方互換 `SSSE-DRAFT-2` 13 経路復旧往復＋破損否定、`slot_uid` 全 24 順列並替 Undo・重複意味情報並替 Undo） | `g3a_01_default_catalog_apply_and_exact_validation`, `g3a_02_empty_slot_vacant_append_and_contiguous_multi_add`, `g3a_03_middle_and_tail_deletion_and_variable_reorder`, `g3a_04_protected_default_replacement_and_id_repair`, `g3a_05_negative_and_boundary_rejections`, `g3a_06_session_skill_commands_and_pending_default_lifecycle`, `g3a_07_variable_count_undo_redo_and_post_save_rebuild`, `g3a_08_ssse_draft2_recovery_roundtrip_all_13_scenarios`, `g3a_09_ssse_draft2_legacy_compat_and_corruption_negative_tests`, `aud_111_unedited_vacant_li_byte_preservation`, `aud_112_rejected_operations_preserve_draft_invariance`, `aud_108_readonly_skills_does_not_block_other_section_recovery`, `aud_109_pending_confirm_composite_recovery_and_saved_default_protection`, `aud_110_post_save_undo_redo_recovery_roundtrip_and_meta_sync`, `aud_113_post_save_undo_reorder_all_24_permutations_and_repair_guard`, `aud_114_post_save_undo_duplicate_semantic_reorder_preserves_unknown_fields` | **正式合格済み（`139885d`、CI #55/#56 成功、必須 109＋doctest 3＝112/112、自己試験 58/58、変異 4/4 killed、`AUD-113`/`114` 欠落検出 4/4）** |
| `R4-G3B` | Tab 4 性格キーワード編集画面（`T-G3-03`/`04`/`05`/`07`/`08`/`09` の Tab 4 範囲: 150 件独立フィルタ・検索・6 枠連続制御・自動詰め・並替・混在スキル＋性格 Undo/Redo/復旧・境界/重複/自由入力/非連続/異常ドロップ拒否不変性・読取専用隔離/`Unknown` スキル/旧新 HTML バイト保持・検索欄 IME 保護・比較窓同期・`Alt+Up/Down`・3 テーマ、`AUD-115` キーボード候補/枠選択と IME 確定 `Enter` 抑止・`AUD-116` GUI イベント通貫/選択済み候補 IME 実窓試験・`AUD-117` 空き枠 DnD 仕様明確化・`AUD-118` スクロール階層フラット化と実表示境界検証） | `g3b_personalities::tests::g3b_01_catalog_filters_search_and_contiguous_edit_flow`, `g3b_personalities::tests::g3b_02_bounds_duplicates_invalid_drops_and_invariance`, `g3b_personalities::tests::g3b_03_readonly_isolation_unknown_skill_and_byte_preservation`, `g3b_personalities::tests::g3b_04_ime_search_guard_and_compare_window_sync`, `tests::g3b_05_keyboard_actions_dnd_themes_and_real_window_tab4`, `g3b_personalities::tests::aud_115_keyboard_navigation_filter_reconcile_and_ime_enter_guard`, `g3b_personalities::tests::aud_117_dnd_occupied_insert_empty_append_and_rejection_contract`, `g3b_personalities_view::tests::aud_115_keybindings_and_focus_contexts`, `g3b_personalities_view::tests::aud_116_real_window_gui_event_flow_and_negative_cases`, `g3b_personalities_view::tests::aud_118_real_window_catalog_scroll_tracking_and_bounds`, `g3b_personalities_view::tests::aud_116_real_window_ime_commit_enter_with_selected_candidate` | **正式合格済み（`5212645`、CI #61/#62 成功、必須 120＋doctest 3＝123/123、`R4-G3B` 11/11、自己試験 69/69、変異 4/4 killed、新規 2 試験欠落検出 push/PR 計 4/4）** |
| `R4-G3C` | Tab 3 スキル編集画面（`T-G3-01`/`02`/`04`/`05`/`06`/`07`/`08`/`09` の Tab 3 範囲: 位置対応マスター一覧・未反映バッファ UID 隔離・96 件カタログ検索/種別フィルタ/pending ライフサイクル・保護デフォルト段階的開示＋2 段階確認置換［`ProtectedReplaceTarget`＋Step 2 入力保持］・ID 修復同意/`AUD-72` Undo 不可案内・中間空スロット/末尾未使用枠削除/重複 ID 並替復旧・読取専用隔離・IME ガード・`AUD-118` 準拠直下フラット `ScrollHandle` 実境界/追従無効化否定対照・`AUD-128` 同一 UID 種別/`is_pending` 変化ガードと保護置換競合保留） | `g3c_skills::tests::g3c_01_master_list_detail_edit_vacant_multi_add_and_uncommitted_isolation`, `g3c_skills::tests::g3c_02_catalog_search_filter_pending_lifecycle_and_generation_invariance`, `g3c_skills::tests::g3c_03_protected_default_two_step_replace_and_id_repair_consent_and_aud72`, `g3c_skills::tests::g3c_04_delete_middle_tail_reorder_readonly_and_composite_recovery`, `g3c_skills::tests::g3c_05_ime_guards_across_skill_inputs_catalog_and_confirm_flows`, `g3c_skills_view::tests::g3c_06_keybindings_focus_contexts_and_copy_consistency`, `g3c_skills_view::tests::g3c_07_real_window_tab3_gui_event_flow_and_catalog_scroll_bounds`, `g3c_skills_view::tests::g3c_08_real_window_tab3_ime_protected_replace_and_id_repair`, `g3c_skills::tests::aud_119_uncommitted_drafts_preserved_across_edits_reorder_delete_and_undo`, `g3c_skills::tests::aud_120_gui_uncommitted_blocks_close_switch_and_export_distinct_from_session_dirty`, `g3c_skills::tests::aud_121_pending_confirm_commits_latest_uncommitted_text_atomically`, `g3c_skills::tests::aud_122_id_repair_consent_invalidates_on_change_and_matches_committed_values`, `g3c_skills_view::tests::aud_123_real_window_ime_inputs_stay_mounted_across_rerender`, `g3c_skills_view::tests::aud_124_real_window_gui_event_buttons_and_true_scroll_negative_control`, `g3c_skills::tests::aud_125_protected_replace_target_uid_and_content_identity_guard`, `g3c_skills::tests::aud_126_protected_replace_step2_draft_preserved_against_competing_ops`, `g3c_skills_view::tests::aud_125_126_real_window_protected_replace_gui_events_and_compare_undo`, `g3c_skills::tests::aud_128_same_uid_kind_transition_and_uncommitted_draft_guard` | **部分合格継続（`758220b`、CI #67/#68 成功、140/140＝必須 137＋doctest 3、`R4-G3C` 17、自己試験 86/86、欠落否定 6/6 検出、`AUD-125`〜`127` 合格）。`2c0d960` ローカル修正後 141/141（必須 138＋doctest 3、`R4-G3C` 18 件、自己試験 87/87、push 後 CI・再監査待ち）** |

## 3. 直近の GitHub Actions 実行マトリクス

| ワークフロー / 実行 | 対象 SHA | イベント | 結果 | 補足 |
|---|---|---|---|---|
| [Rust R0 #26](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51889471526) | `49ab59a` | push | **失敗**（GPUI） | `experiments/r1b/test-bench-stage8.ps1:244` で `NativeCommandExitException`（`AUD-41` 発端、履歴） |
| [Rust R0 #27](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51903973040) | `fc59dc3` | push | **失敗**（[GPUI #160473694592](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51903973040/job/160473694592)） | `experiments/r1b/test-bench-stage8.ps1:285` で `timeout_controls` 不一致（履歴） |
| [CI #87](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51904258560) | `18c410a` | pull_request | **成功** | Python 公開テストのみ（文書変更のため Rust R0 は起動対象外） |
| [CI (`51906935023`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51906935023) | `8ecb4a4` | pull_request | **成功** | Vault 初期構築・`AGENTS.md`/`GEMINI.md` 追加（文書変更のため Rust R0 は起動対象外） |
| [Rust R0 #28 (`51910577203`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51910577203) | `20750f8` | push | **成功**（全 4 ジョブ） | GPUI 通常試験 3 件合格、R1-B 回帰 18 件合格・10 件除外、`TEST_BENCH_STAGE8_OK`（AUD-41 解決済み） |
| [CI #90 (`51911010966`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51911010966) | `64bb3a6` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格・5 件除外、Windows 配布ビルドスキップ（新規 Rust 製品コードの CI ではない） |
| Rust Product #1〜#4 | `553f55f`・`0290fe5` | push / pull_request | **失敗**（履歴） | `windows-2025` 上で `Get-Acl` 失敗およびサニタイザ初回調整（`11fd35a` で `icacls` 直接比較へ修正済み） |
| [Rust Product #5 (`51929023087`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51929023087) | `11fd35a` | push | **成功** | 18/18 合格、成果物 20 件 SHA-256 一致（GPT 独立監査確認済み） |
| [Rust Product #6 (`51929030644`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51929030644) | `11fd35a` | pull_request | **成功** | 18/18 合格、成果物 20 件 SHA-256 一致（GPT 独立監査確認済み） |
| [CI #93 (`51929030596`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51929030596) | `11fd35a` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格・5 件除外（GPT 独立監査確認済み） |
| [Rust Product #7 (`51932467169`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51932467169) | `190f35b` | push | **成功** | 必須 25/25 合格、成果物 20 件 SHA-256 一致（GPT 独立再監査確認済み） |
| [Rust Product #8 (`51932473147`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51932473147) | `190f35b` | pull_request | **成功** | 必須 25/25 合格、成果物 20 件 SHA-256 一致（GPT 独立再監査確認済み） |
| [CI #94 (`51932473056`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51932473056) | `190f35b` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格＝計 996 件（GPT 独立再監査確認済み） |
| [Rust Product #9 (`51935448534`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51935448534) | `d31748e` | push | **成功** | 31/31 合格（必須 28＋`compile_fail` doctest 3）、成果物 20 件 SHA-256 一致（R3-S1 正式合格） |
| [Rust Product #10 (`51935455549`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51935455549) | `d31748e` | pull_request | **成功** | 31/31 合格（必須 28＋`compile_fail` doctest 3）、成果物 20 件 SHA-256 一致（R3-S1 正式合格） |
| [CI #95 (`51935455557`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51935455557) | `d31748e` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格＝計 996 件（R3-S1 正式合格） |
| [Rust Product #11 (`51945797202`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51945797202) | `5225813` | push | **成功** | 45/45 合格（AUD-69 修正前の結果、AUD-68 Actions 更新・成果物取得確認済み） |
| [Rust Product #12 (`51945803857`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51945803857) | `5225813` | pull_request | **成功** | 45/45 合格（AUD-69 修正前の結果、AUD-68 Actions 更新・成果物取得確認済み） |
| [CI #96 (`51945803913`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51945803913) | `5225813` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格＝計 996 件（AUD-69 修正前の結果） |
| [Rust Product #13 (`51947874430`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51947874430) | `7271e01` | push | **成功** | 46/46 合格（AUD-72 修正前の結果、AUD-69 通常経路確認済み） |
| [Rust Product #14 (`51947879938`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51947879938) | `2c4a312d`（PR マージ SHA） | pull_request | **成功** | 46/46 合格（AUD-72 修正前の結果） |
| [CI #97 (`51947879926`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51947879926) | `7271e01` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格＝計 996 件（AUD-72 修正前の結果） |
| [Rust Product #15 (`51949513226`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51949513226) | `39490bc` | push | **成功** | 47/47 合格（必須 44＋`compile_fail` 3）、成果物 20 件 SHA 一致（**R3-S2 正式合格**） |
| [Rust Product #16 (`51949519703`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51949519703) | `3320eb8e`（PR マージ SHA） | pull_request | **成功** | 47/47 合格（必須 44＋`compile_fail` 3）、成果物 20 件 SHA 一致（**R3-S2 正式合格**） |
| [CI #98 (`51949519717`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51949519717) | `39490bc` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格・各 5 件対象外、Windows 配布ビルドスキップ（**R3-S2 正式合格**） |
| [Rust Product #17 (`51952778593`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51952778593) | `fc04c0f` | push | **成功** | 54/54 合格（S3-09・AUD-74・75 修正前の結果） |
| [Rust Product #18 (`51952783240`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51952783240) | `507380c3`（PR マージ SHA） | pull_request | **成功** | 54/54 合格（S3-09・AUD-74・75 修正前の結果） |
| [CI #99 (`51952783225`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51952783225) | `fc04c0f` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格・各 5 件対象外、Windows 配布ビルドスキップ（S3-09 実装前の結果） |
| [Rust Product #19 (`51956173092`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51956173092) | `e3e25ea` | push | **成功** | 57/57 合格（必須 54＋doctest 3、AUD-77 修正前の結果） |
| [Rust Product #20 (`51956177404`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51956177404) | `342cfc3b`（PR マージ SHA） | pull_request | **成功** | 57/57 合格、成果物 20 件 SHA 一致（AUD-77 修正前の結果、AUD-74・75・S3-09 経路確認済み） |
| [CI #100 (`51956177420`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51956177420) | `e3e25ea` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格・各 5 件対象外、Windows 配布ビルドスキップ（AUD-77 修正前の結果） |
| [Rust Product #21 (`51957908814`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51957908814) | `cfd9de3` | push | **成功** | 58/58 合格（必須 55＋doctest 3）、成果物 20 件 SHA 一致（**R3-S3 正式合格**） |
| [Rust Product #22 (`51957913235`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51957913235) | `6ca7ea82`（PR マージ SHA） | pull_request | **成功** | 58/58 合格、成果物 20 件 SHA 一致（**R3-S3 正式合格**） |
| [CI #101 (`51957913274`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51957913274) | `cfd9de3` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格・各 5 件対象外、Windows 配布ビルドスキップ（**R3-S3 正式合格**） |
| [Rust Product #23 (`51960442720`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51960442720) | `8750dad` | push | **成功** | 63/63 合格（必須 60＋doctest 3）、成果物 22 件 SHA 一致（**R3-S4 正式合格**） |
| [Rust Product #24 (`51960446655`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51960446655) | `15e7c971`（PR マージ SHA） | pull_request | **成功** | 63/63 合格、成果物 22 件 SHA 一致（**R3-S4 正式合格**） |
| [CI #102 (`51960446711`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51960446711) | `8750dad` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格・各 5 件対象外、Windows 配布ビルドスキップ（**R3-S4 正式合格**） |
| [Rust R0 #29 (`51960442706`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51960442706) | `8750dad` | push | **成功**（全 4 ジョブ） | R0/R1-B 回帰確認済み（**R3-S4 正式合格**） |
| [Rust Product #25 (`52033803838`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52033803838) | `a218bdb` | push | **成功**（AUD-81〜83 修正前） | 通常 Rust 試験 67/67（必須 64＋doctest 3）、成果物 24 件 SHA 一致。変異レポートは全件終了コード 101（AUD-81 により旧 4/4 は合格根拠から除外） |
| [Rust Product #26 (`52033807679`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52033807679) | `454625ac`（PR マージ SHA） | pull_request | **成功**（AUD-81〜83 修正前） | 通常 Rust 試験 67/67、成果物 24 件 SHA 一致。AUD-80・`S5-01`・`S5-03` 確認済み、変異レポートは全件終了コード 101（AUD-81 修正対象） |
| [CI #103 (`52033807681`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52033807681) | `a218bdb` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格・各 5 件対象外、Windows 配布ビルドスキップ（AUD-81〜83 修正前） |
| [Rust Product #27 (`52036432136`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52036432136) | `5a80588` | push | **成功**（AUD-82 残件修正前） | 68/68 合格（必須 65＋doctest 3）、成果物 24 件 SHA 一致。AUD-81・AUD-83・AUD-82 名前/プロフィール経路を確認済み |
| [Rust Product #28 (`52036438356`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52036438356) | `f52caf43`（PR マージ SHA） | pull_request | **成功**（AUD-82 残件修正前） | 68/68 合格、成果物 24 件 SHA 一致（AUD-82 名前/プロフィール以外の編集復旧は残件として修正対象） |
| [CI #104 (`52036438347`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52036438347) | `5a80588` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格・各 5 件対象外、Windows 配布ビルドスキップ（AUD-82 残件修正前） |
| [Rust Product #29 (`52038830706`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52038830706) | `23c3c8b` | push | **成功** | 69/69 合格（必須 66＋doctest 3）、変異 4 件検出、成果物 24 件 SHA 一致（**R3 全体正式合格**） |
| [Rust Product #30 (`52038837211`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52038837211) | `b5cae5e`（PR マージ SHA） | pull_request | **成功** | 69/69 合格、変異 4 件検出、成果物 24 件 SHA 一致（**R3 全体正式合格**） |
| [CI #105 (`52038837116`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52038837116) | `23c3c8b` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格・各 5 件対象外、Windows 配布ビルドスキップ（**R3 全体正式合格**） |
| [Rust Product #31 (`52041856476`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52041856476) | `4bb977b` | push | **成功**（R4-G1 修正前） | 73/73 合格（必須 70＋doctest 3）、変異 4 件検出、成果物 26 件 SHA 一致。AUD-84〜86 確認済み、AUD-66 残件・AUD-87・88 により保留 |
| [Rust Product #32 (`52041862212`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52041862212) | `6bf38a5`（PR マージ SHA） | pull_request | **成功**（R4-G1 修正前） | 73/73 合格、成果物 26 件 SHA 一致、追加 4 試験欠落検出 8 ケース確認済み |
| [CI #106 (`52041862122`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52041862122) | `4bb977b` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格・各 5 件対象外、Windows 配布ビルドスキップ（R4-G1 修正前） |
| [Rust Product #33 (`52044380778`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52044380778) | `24692b7` | push | **成功** | 77/77 合格（必須 74＋doctest 3）、変異 4 件検出、成果物 26 件 SHA 一致（**R4-G1 通過・AUD-66/87/88 確認済み**） |
| [Rust Product #34 (`52044385909`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52044385909) | `542a8dd`（PR マージ SHA） | pull_request | **成功** | 77/77 合格、成果物 26 件 SHA 一致、新規 4 試験欠落検出 8 ケース確認済み |
| [CI #107 (`52044386065`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52044386065) | `24692b7` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格・各 5 件対象外、Windows 配布ビルドスキップ（**R4-G1 通過**） |
| [Rust Product #35 (`52091386961`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52091386961) | `1a8a455` | push | **成功**（AUD-91〜93 修正前） | 80/80 合格（必須 77＋doctest 3）、変異 4 件検出、成果物 26 件 SHA 一致（AUD-89/90 確認済み、AUD-91〜93 により R4-G2 保留） |
| [Rust Product #36 (`52091390652`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52091390652) | `ed22f60`（PR マージ SHA） | pull_request | **成功**（AUD-91〜93 修正前） | 80/80 合格、成果物 26 件 SHA 一致、新規 3 試験欠落検出 6 ケース確認済み |
| [CI #108 (`52091390703`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52091390703) | `1a8a455` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格・各 5 件対象外、Windows 配布ビルドスキップ（AUD-91〜93 修正前） |
| [Rust Product #37 (`52095119362`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52095119362) | `022bb07` | push | **成功** | 83/83 合格（必須 80＋doctest 3）、変異 4 件検出、成果物 26 件 SHA 一致（**R4-G2 正式合格・AUD-91〜93 確認済み**） |
| [Rust Product #38 (`52095126087`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52095126087) | `022bb07`（PR マージ検証） | pull_request | **成功** | 83/83 合格、成果物 26 件 SHA 一致（**R4-G2 正式合格**） |
| [CI #109 (`52095126078`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52095126078) | `022bb07` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格・各 5 件対象外、Windows 配布ビルドスキップ（**R4-G2 正式合格**） |
| [Rust Product #39 (`52456025343`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52456025343) / [#40 (`52456032597`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52456032597) | `e146d35` | push / pull_request | **失敗**（AUD-96 修正前） | `RUSTSEC-2026-0724`（`zbus 5.19.0`）により `cargo audit --json` が終了コード 1（AUD-96 で修正対象） |
| [Rust R0 #30 (`52456025234`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52456025234) | `e146d35` | push | **失敗**（AUD-96 修正前） | `gpui`（`zbus 5.19.0`・`6.6.0`）・`egui`（`5.19.0`）・`slint`（`5.19.0`）で `RUSTSEC-2026-0724` 検出（AUD-96 で修正済み） |
| [Rust Product push (`52462212185`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52462212185) / [PR (`52462219413`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52462219413) | `6f883c3` | push / pull_request | **失敗**（Wasm Firefox・Artifact 未保存） | Windows 製品・Vault（Rust 92/92、必須 89/89、R4 必須 23/23、変異 4/4、`cargo audit` 0 脆弱性/5 警告、製品 Artifact 13/13 SHA 一致）と Wasm Chrome/Edge 合格。**`AUD-96`・`AUD-98` 正式合格**。Wasm Firefox が 25 秒起動タイムアウトで 18 件失敗・Wasm Artifact 未保存（`AUD-97` 継続・`AUD-99`/`100` で修正中） |
| [Rust R0 (`52462212163`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52462212163) | `6f883c3` | push | **成功**（全 4 候補） | `gpui`・`egui`・`slint`・`iced` すべて合格（`AUD-96` 正式合格）。後続 `AUD-101` で `workflow_dispatch` 限定化済み（既定ブランチ未反映のため手動起動未確認） |
| [CI (`52462219423`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52462219423) | `6f883c3` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格（`AUD-96`・`AUD-98` 確認基点） |
| [Rust Product push (`52470818212`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52470818212) | `1effdda` | push | **成功** | Rust 92/92（必須 89/89・変異 4/4・`cargo audit` 0 脆弱性/5 警告）、Chrome 17/17（`1,637 ms`）・Edge 17/17（`765 ms`）・Firefox 16/16（`2,943 ms`）、API `7,817 B`/UI `7,613 B` 一致、製品 ZIP 13 件＋Wasm ZIP 4 件 SHA-256 一致（**`AUD-97`/`99`/`101` 合格、`AUD-100` 前回範囲合格**） |
| [Rust Product PR (`52470827454`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52470827454) | `e4b0acc7`（PR 検証 SHA） | pull_request | **成功** | Rust 92/92（必須 89/89・変異 4/4・`cargo audit` 0 脆弱性/5 警告）、Chrome 17/17（`1,168 ms`）・Edge 17/17（`658 ms`）・Firefox 16/16（`2,626 ms`）、製品 ZIP 13 件＋Wasm ZIP 4 件 SHA-256 一致（計 34 件一致） |
| [CI (`52470827476`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52470827476) | `1effdda` | pull_request | **成功** | Python 3.11・3.13 各 498 件成功、Windows 配布ビルドスキップ。Rust R0 は自動起動なし（既定ブランチ未反映のため手動起動未確認） |
| [Rust Product #45 (`52505461904`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52505461904) | `cc9529c` | push | **不合格**（Case 7） | Windows 製品側 92/92（必須 89/89・変異 4/4・0 脆弱性/5 警告・`cargo deny`/Vault 合格）。Wasm 初回/最新起動 ms: Chrome `1,541/1,261`・Edge `849/931`・Firefox `4,139/2,840`（17/17・17/17・16/16、API `7,817 B`/UI `7,613 B` 一致）。**Step 9 否定試験 Case 7 失敗**（Step 10〜12 Artifact 保存・Summary 成功、Step 13 失敗伝播）。`AUD-102`/`103` 当初要求範囲合格、`AUD-104`/`105` 新規起票 |
| [Rust Product #46 (`52505470997`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52505470997) | `2486c5fd`（PR マージ SHA） | pull_request | **不合格**（Case 7） | Windows 製品側 92/92。Wasm 初回/最新起動 ms: Chrome `1,396/1,929`・Edge `838/1,038`・Firefox `2,940/3,588`。全 8 ZIP ダイジェスト一致・内部 42/42 件ハッシュ一致。**Step 9 Case 7 失敗**（Step 10〜12 Artifact 保存成功、Step 13 失敗伝播） |
| [CI #113 (`52505470984`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52505470984) | `cc9529c` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格（JUnit XML 2 個検証済み）、Windows 配布ビルドスキップ |
| [Rust Product #47 (`52513321078`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52513321078) | `46c66fc` | push | **成功** | Windows 製品側 92/92（必須 89/89・変異 4/4・0 脆弱性/5 警告・`cargo deny`/Vault 合格）。Wasm Chrome 17/17（`1,063 ms`）・Edge 17/17（`657 ms`）・Firefox 16/16（`2,999 ms`）、API `7,817 B`/UI `7,613 B` 一致。ZIP 6/6・内部 34/34 一致。**`AUD-104`・`AUD-105` 独立監査合格** |
| [Rust Product #48 (`52513326650`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52513326650) | `d21f6afb`（PR マージ SHA） | pull_request | **成功** | Windows 製品側 92/92（必須 89/89・変異 4/4・0 脆弱性/5 警告・`cargo deny`/Vault 合格）。Wasm Chrome 17/17（`1,134 ms`）・Edge 17/17（`1,032 ms`）・Firefox 16/16（`3,682 ms`）、API `7,817 B`/UI `7,613 B` 一致。**`AUD-104`・`AUD-105` 独立監査合格**（Rust R0 自動起動なし） |
| [CI #114 (`52513326777`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52513326777) | `46c66fc` | pull_request | **成功** | Python 3.11・3.13 各 498 件成功（JUnit XML 2 個検証済み）、Windows 配布ビルドスキップ |
| [Rust Product #49 (`52519710253`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52519710253) | `c385f9e` | push | **成功** | Rust 96/96（必須 93/93・自己試験 42/42・変異 4/4・0 脆弱性/5 警告・`cargo deny`/Vault 合格）。Wasm Chrome 17/17（`1,404 ms`）・Edge 17/17（`1,141 ms`）・Firefox 16/16（`4,129 ms`）、API `7,817 B`/UI `7,613 B` 一致。ZIP 6/6・内部 34/34 一致。新規 4 試験欠落検出確認済み。**`AUD-94`/`95` コード・CI 自動試験範囲合格、`AUD-106`/`107` 新規登録** |
| [Rust Product #50 (`52519715981`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52519715981) | `235b3eb8`（PR マージ SHA） | pull_request | **成功** | Rust 96/96（必須 93/93・変異 4/4・0 脆弱性/5 警告・`cargo deny`/Vault 合格）。Wasm Chrome 17/17（`1,501 ms`）・Edge 17/17（`894 ms`）・Firefox 16/16（`3,426 ms`）、API `7,817 B`/UI `7,613 B` 一致。新規 4 試験欠落検出確認済み（両 Artifact 計 8/8） |
| [CI #115 (`52519715932`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52519715932) | `c385f9e` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格（JUnit XML 2 件正常）、Windows 配布ビルドスキップ |
| [Rust Product #51 (`52527259518`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52527259518) | `9ec34eb` | push | **成功** | Rust 105/105（必須 102/102・自己試験 51/51・変異 4/4・0 脆弱性/5 警告・`cargo deny`/Vault 合格）。Wasm Job `15m21s`（Chrome 17/17 `1,575 ms`・Edge 17/17 `1,027 ms`・Firefox 16/16 `4,301 ms`、API `7,817 B`/UI `7,613 B` 一致）。ZIP 6/6・内部 34/34 一致。G3a 追加 9 試験欠落検出確認。**`AUD-106`/`107` 部分合格、`AUD-108`〜`112`・`PERF-CI-01` 新規登録** |
| [Rust Product #52 (`52527267244`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52527267244) | `e3b4562a`（PR マージ SHA） | pull_request | **成功** | Rust 105/105（必須 102/102・変異 4/4・0 脆弱性/5 警告・`cargo deny`/Vault 合格）。Wasm Job `16m53s`（Chrome 17/17 `1,591 ms`・Edge 17/17 `1,220 ms`・Firefox 16/16 `4,460 ms`、API `7,817 B`/UI `7,613 B` 一致）。G3a 追加 9 試験欠落検出（両 Artifact 計 18/18） |
| [CI #116 (`52527267155`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52527267155) | `9ec34eb` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格（JUnit XML 正常）、Windows 配布ビルドスキップ。Rust R0 自動起動なし |
| [Rust Product #53 (`52535673833`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52535673833) | `da900cb` | push | **成功** | Rust 110/110（必須 107＋doctest 3、自己試験 56/56、変異 4/4 killed、0 脆弱性/5 警告、`cargo-deny`/Vault 合格）。Wasm 約 `10m17s`（Chrome 17・Edge 17・Firefox 16 成功、新設キャッシュ未命中・約 900 MB 初回保存）。ZIP 6 件・内部 34 件一致。**`AUD-108`/`109`/`111`/`112` 正式合格、`AUD-106` 合格相当、`AUD-110` 部分合格、`AUD-113`/`114` 新規登録** |
| [Rust Product #54 (`52535680599`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52535680599) | `177f2d89`（PR マージ SHA） | pull_request | **成功** | Rust 110/110（必須 107＋doctest 3、変異 4/4 killed、0 脆弱性/5 警告、`cargo-deny` 合格）。Wasm 約 `11m57s`（Chrome 17・Edge 17・Firefox 16 成功、新設キャッシュ未命中・約 900 MB 初回保存）。新規必須 5 試験の個別欠落検出（push/PR 計 10/10） |
| [CI #117 (`52535680551`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52535680551) | `da900cb` | pull_request | **成功** | Python 3.11・3.13 各 498 件成功（Windows 配布ビルドスキップ）。Rust R0 自動起動なし |
| [Rust Product #55 (`52543102863`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52543102863) | `139885d` | push | **成功** | Rust 112/112（必須 109＋doctest 3、R4-G3a 16、自己試験 58/58、変異 4/4 killed、0 脆弱性/5 警告、`cargo-deny`/Vault 合格）。Wasm **`7m02s`**（`registry`/`deps-target` 命中、復元 `899,560,057 B`、Chrome 17/Edge 17/Firefox 16）。ZIP 6/6・内部 34/34 一致。**`R4-G3a` 正式合格・`PERF-CI-01` 完了** |
| [Rust Product #56 (`52543119159`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52543119159) | `87ba4069`（PR マージ SHA） | pull_request | **成功** | Rust 112/112（必須 109＋doctest 3、変異 4/4 killed、0 脆弱性/5 警告、`cargo-deny` 合格）。Wasm **`5m38s`**（`registry`/`deps-target` 命中、復元 `899,986,686 B`、Chrome 17/Edge 17/Firefox 16）。`AUD-113`/`114` 個別欠落検出 push/PR 計 4/4 |
| [CI #118 (`52543119104`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52543119104) | `139885d` | pull_request | **成功** | Python 3.11・3.13 各 498 件成功（Windows 配布ビルドスキップ） |
| [Rust Product #57 (`52666695147`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52666695147) | `fae1e40` | push | **成功** | Rust 117/117（必須 114＋doctest 3、自己試験 63/63、変異 4/4 killed、0 脆弱性/5 警告、`cargo-deny`/Vault 合格）。Wasm `~16m03s`（`493aabb` ロック変更による未命中・新規保存成功、Chrome 17/Edge 17/Firefox 16）。ZIP 6/6・内部 34/34 一致。**`DOC-01`/`493aabb` 合格、`R4-G3b` 部分合格、`AUD-115`〜`117` 新規登録** |
| [Rust Product #58 (`52666700357`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52666700357) | `abedf37a`（PR 検証 SHA） | pull_request | **成功** | Rust 117/117（必須 114＋doctest 3、変異 4/4 killed、0 脆弱性/5 警告、`cargo-deny` 合格）。Wasm `~10m41s`（Chrome 17/Edge 17/Firefox 16）。G3b 必須 5 試験の個別欠落検出 push/PR 計 10/10 |
| [CI #119 (`52666700393`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52666700393) | `fae1e40` | pull_request | **成功** | Python 3.11・3.13 各 498 件成功（Windows 配布ビルドスキップ） |
| [Rust Product #59 (`52671900097`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52671900097) | `466f4f2` | push | **成功** | Rust 121/121（必須 118＋doctest 3、`R4-G3B` 9、自己試験 67/67、変異 4/4 killed、0 脆弱性/5 警告、`cargo-deny`/Vault 合格）。Wasm 約 `4m56s`（両キャッシュ命中復帰、Chrome 17/Edge 17/Firefox 16）。ZIP 6/6・内部 34/34 一致。**`AUD-117` 正式合格、`AUD-115` スクロール除く合格、`AUD-116` 概ね合格、`AUD-118` 新規登録、`R4-G3b` 部分合格維持** |
| [Rust Product #60 (`52671906935`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52671906935) | `d38b1d58`（PR 検証 SHA） | pull_request | **成功** | Rust 121/121（必須 118＋doctest 3、変異 4/4 killed、0 脆弱性/5 警告、`cargo-deny` 合格）。Wasm 約 `6m33s`（両キャッシュ命中復帰、Chrome 17/Edge 17/Firefox 16）。新規必須 4 試験の個別欠落検出 push/PR 計 8/8 |
| [CI #120 (`52671906939`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52671906939) | `466f4f2` | pull_request | **成功** | Python 3.11・3.13 各 498 件成功（Windows 配布ビルドスキップ） |
| [Rust Product #61 (`52878659727`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52878659727) | `5212645` | push | **成功** | Rust 123/123（必須 120＋doctest 3、`R4-G3B` 11、自己試験 69/69、変異 4/4 killed、0 脆弱性/5 警告、`cargo-deny`/Vault 合格）。Wasm 約 `5m27s`（両キャッシュ命中、Chrome 17/Edge 17/Firefox 16）。ZIP 6/6・内部 34/34 一致。**`AUD-115`〜`118`・`R4-G3b` 正式合格** |
| [Rust Product #62 (`52878665517`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52878665517) | `4ed63d93`（PR 検証 SHA） | pull_request | **成功** | Rust 123/123（必須 120＋doctest 3、変異 4/4 killed、0 脆弱性/5 警告、`cargo-deny` 合格）。Wasm 約 `6m07s`（両キャッシュ命中、Chrome 17/Edge 17/Firefox 16）。新規必須 2 試験の個別欠落検出 push/PR 計 4/4 |
| [CI #121 (`52878665527`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52878665527) | `5212645` | pull_request | **成功** | Python 3.11・3.13 各 498 件成功（Windows 配布ビルドスキップ） |
| [Rust Product #63 (`52884601445`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52884601445) | `f0d04e3` | push | **成功** | Rust 131/131（必須 128＋doctest 3、`R4-G3C` 8、自己試験 77/77、変異 4/4 killed、0 脆弱性/5 警告、`cargo-deny`/Vault 合格）。Wasm 約 `5m52s`（両キャッシュ命中、Chrome 17/Edge 17/Firefox 16）。ZIP 6/6・内部 34/34 一致。**`R4-G3c` 部分合格、`AUD-119`〜`124` 新規登録** |
| [Rust Product #64 (`52884606767`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52884606767) | `3a346bbe`（PR 検証 SHA） | pull_request | **成功** | Rust 131/131（必須 128＋doctest 3、変異 4/4 killed、0 脆弱性/5 警告、`cargo-deny` 合格）。Wasm 約 `4m19s`（両キャッシュ命中、Chrome 17/Edge 17/Firefox 16）。新規必須 8 試験の個別欠落検出 push/PR 計 16/16 |
| [CI #122 (`52884606803`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52884606803) | `f0d04e3` | pull_request | **成功** | Python 3.11・3.13 各 498 件成功（Windows 配布ビルドスキップ） |
| ローカル検証（`a9cb346`、`AUD-119`〜`124` 修正後・履歴） | `a9cb346` | local (Windows 11 x64) | **ローカル合格（下記 `b66f160` で再監査済み）** | Rust **137/137**（必須 **134/134**＋doctest **3/3**、`R4-G3C` **14** 件）、自己試験 **83/83**、`nextest` **134/134**、`doc` **3/3**、`build`、実窓 9 試験、`wasm32` 両系、`cargo-audit` **0/5**、`cargo-deny`、変異 **6/6** 自己試験・**4/4 killed**、`package_wasm_audit --self-test`、`test_wasm_audit_negative`、`f0d04e3` 比 lock/toml/license 無差分 |
| [Rust Product #65 (`52888409849`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52888409849) | `b66f160` | push | **成功** | Rust **137/137**（必須 134＋doctest 3、`R4-G3C` 14）、自己試験 **83/83**、変異 **4/4 killed**、0 脆弱性/5 警告、`cargo-deny`/Vault 合格、Wasm Chrome **17**/Edge **17**/Firefox **16**、ZIP **6/6**・内部 **34/34** SHA-256 一致、欠落否定 **12/12** 検出。**`AUD-119` 通常編集合格・`AUD-120`〜`124` 合格、`R4-G3c` 部分合格継続、`AUD-125`〜`127` 新規登録**（実窓 9 試験はローカル合格報告として区別） |
| [Rust Product #66 (`52888416273`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52888416273) | `b66f160`（PR 検証） | pull_request | **成功** | Rust **137/137**・変異 **4/4 killed**・0 脆弱性/5 警告・`cargo-deny`・Wasm Chrome **17**/Edge **17**/Firefox **16** 合格（所要 `7m47s`） |
| [CI #123 (`52888416269`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52888416269) | `b66f160` | pull_request | **成功** | Python 3.11・3.13 成功（所要 `4m35s`、Windows 配布ビルドスキップ） |
| ローカル検証（`a6d84a9`、`AUD-125`〜`127` 修正後・履歴） | `a6d84a9` | local (Windows 11 x64) | **ローカル合格（下記 `758220b` で再監査済み）** | Rust **140/140**（必須 **137/137**＋doctest **3/3**、`R4-G3C` **17** 件）、自己試験 **86/86**、`nextest` **137/137**、`doc` **3/3**、`build`、実窓 **10 試験**、`wasm32` 両系、`cargo-audit` **0/5**、`cargo-deny`、変異 **6/6** 自己試験・**4/4 killed**、`package_wasm_audit --self-test`、`test_wasm_audit_negative`、`git diff --check`、`b66f160` 比 lock/toml/license 無差分 |
| [Rust Product #67 (`52892496554`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52892496554) | `758220b` | push | **成功** | Rust **140/140**（必須 137＋doctest 3、`R4-G3C` 17）、自己試験 **86/86**、変異 **4/4 killed**、0 脆弱性/5 警告、`cargo-deny`/Vault 合格、Wasm Chrome **17**/Edge **17**/Firefox **16**・両キャッシュ命中、ZIP **6/6**・内部 **34/34** SHA-256 一致、欠落否定 **6/6** 検出。**`AUD-125`・`126`・`127` 合格、`R4-G3c` 部分合格継続、`R4-G3d` 未着手/未承認維持**（Windows 実窓 10 試験はローカル合格記録として CI/GPT 独立再現と区別） |
| [Rust Product #68 (`52892503712`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52892503712) | `758220b`（PR 検証） | pull_request | **成功** | Rust **140/140**・変異 **4/4 killed**・0 脆弱性/5 警告・`cargo-deny`・Wasm Chrome **17**/Edge **17**/Firefox **16**・両キャッシュ命中合格 |
| [CI #124 (`52892503747`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52892503747) | `758220b` | pull_request | **成功** | Python 3.11・3.13 各 **498** 件成功（Windows 配布ビルドスキップ） |
| ローカル検証（`2c0d960`、`AUD-128` 修正後・履歴） | `2c0d960` | local (Windows 11 x64) | **ローカル合格（下記 `991891b` で正式合格）** | Rust **141/141**（必須 **138/138**＋doctest **3/3**、`R4-G3C` **18** 件）、自己試験 **87/87**、`nextest` **138/138**（`3.019s`）、`doc` **3/3**（`0.07s`）、`build`、実窓 **10 試験**、`wasm32` 両系、`cargo-audit` **0/5**、`cargo-deny`、変異 **6/6** 自己試験・**4/4 killed**、`package_wasm_audit --self-test`、`test_wasm_audit_negative`、`git diff --check`、`758220b` 比 lock/toml/license 無差分 |
| [Rust Product #69 (`52895840221`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52895840221) | `991891b` | push | **成功** | Rust **141/141**（必須 138＋doctest 3、`R4-G3C` 18）、自己試験 **87/87**、変異 **4/4 killed**、0 脆弱性/5 警告、`cargo-deny`/Vault 合格、Wasm Chrome **17**/Edge **17**/Firefox **16**・両キャッシュ命中、ZIP **6/6**・内部 **34/34** SHA-256 一致、GPT 独立欠落否定 **20/20** 検出。**`AUD-128`・`129` 合格、`AUD-119`〜`129` 全件解決、`R4-G3c` 正式合格**（実窓 10 試験はローカル合格記録として区別） |
| [Rust Product #70 (`52895845778`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52895845778) | `885e85c6`（PR 検証 SHA） | pull_request | **成功** | Rust **141/141**・変異 **4/4 killed**・0 脆弱性/5 警告・`cargo-deny`・Wasm Chrome **17**/Edge **17**/Firefox **16**・両キャッシュ命中合格 |
| [CI #125 (`52895845595`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52895845595) | `991891b` | pull_request | **成功** | Python 3.11・3.13 各 **498** 件成功（Windows 配布ビルドスキップ） |
| ローカル検証（`b72d2d7`＋`782b47a`、`R4-G3d` 統合検証） | `b72d2d7`・`782b47a` | local (Windows 11 x64) | **ローカル合格（CI/独立監査待ち）** | Rust **144/144**（必須 **141/141**＋doctest **3/3**、`R4-G3D` **3** 件）、自己試験 **90/90**、`nextest` **141/141**（`2.904s`）、`doc` **3/3**（`0.07s`）、`build`、実窓 **13/13**（G3 11＋G2 2）、`wasm32` 両系、Chrome **17**（`723 ms`）/Edge **17**（`638 ms`）/Firefox **16**（`1,477 ms`）、`package_wasm_audit --self-test`、`test_wasm_audit_negative`、`RUSTSEC-2026-0751`/`0752` ロック更新後 `cargo-audit` 両ロック **0/5**、`cargo-deny` 合格、変異 **6/6**・**4/4 killed** ※ローカル `.venv` に `pytest`/PySide6 未導入のため Python 回帰は CI で確認 |

## 4. 性能測定系列（v1 / v2 / v3）の条件分離

異なるビルド版・計測手順・入力条件の標本を混在させない。

- **v1（段階8基準）**: 初回 release 構成による起動・保存・同期書込の基準値。
- **v2（AUD-20〜25 補完・代表画面 A/B/C 比較）**: 逐次 CSV 追記・EXE ハッシュ照合・30 回交互比較（版C正式合格・版D参照版）。
- **v3（AUD-34 補完）**: `experiments/r1b/bench-aud20.ps1`・`experiments/r1b/stage8-lib.ps1` による反復結果・保存後整合性・失敗時非ゼロ終了検証を組み込んだ `49ab59a` 以降の標本（`docs/rust-migration/data/r1b-d-aud20-extended-v3.csv`）。
- **未判定のまま維持する実機条件**: 実 IME 全条件、代表 4 表示条件（ライト 100%、ダーク 150%、200%、ハイコントラスト）、実ドライバー障害、実フォント欠落代替表示、過去の保存取消後 300ms 表示未取得・先頭空白の 2 事象（原因未確定）。

## 関連ノート

- [AUD-41〜46 監査記録](../audits/AUD-41-46.md) / [AUD-47〜52 監査記録](../audits/AUD-47-52.md) / [AUD-53〜54 監査記録](../audits/AUD-53-54.md) / [AUD-57〜62 監査記録](../audits/AUD-57-62.md) / [AUD-63〜65 監査記録](../audits/AUD-63-65.md) / [AUD-69〜71 監査記録・移管台帳](../audits/AUD-69-71.md) / [AUD-72 監査記録](../audits/AUD-72.md) / [AUD-74〜76 監査記録](../audits/AUD-74-76.md) / [AUD-77〜78 監査記録](../audits/AUD-77-78.md)
- [障害・トラブルシュート](../troubleshooting/ci-self-test-and-windows-save.md)
- [移行状況と R3-S1 計画](../roadmap/migration-status-and-r3-s1.md)
