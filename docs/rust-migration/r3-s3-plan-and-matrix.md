# R3-S3 要件・試験 ID 対応表および画像コーデック主要依存の評価

作成日: 2026-12-26（R3-S2 正式合格基点 `39490bc6633f46a27cf6faae9a425c38f998338a`、互換性基準 Python v2.3.0 `27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd`）。

本書は R3-S3 の初期移管項目（AUD-70・71・73）、非 GUI の 3 カタログ（デフォルトスキル 96 件・性格キーワード 150 件・ボイス CSV）、画像展開前検査・`icon`/`voiceId`/`subIcons` 局所パッチ、および主要依存追加の承認待ち項目（512×512 WebP 品質 90 への実画素デコード・変換）の対応表を定める。

## 1. R3-S3 要件・試験 ID・合格条件対応表

| 試験 ID | 要件・対象 | 対応する主な試験関数 / スクリプト | 合格条件 | 状態 |
|---|---|---|---|---|
| `S3-01` | AUD-70 固定版 Python v2.3.0 比較の拡張 | `s2_12_differential_comparison_all_sections_against_v230` | `name`・`profile`・`status`・`memories` に加え、`skills`・`personalities`・`memories` の 6↔7 双方向移動を固定 SHA `27b38bf9` と比較し、差異の有無と理由を記録する | 今回実装・検証 |
| `S3-02` | AUD-71 Vault 双方向整合性検査の S2 拡張 | `scripts/check_vault_consistency.py` (`--self-test`) | 正本と Vault の `S2-01`〜`S2-15` を双方向検査し、片側目的変更・欠落・重複・取り違えを自己試験で検出する（`S2-13` 複数関数・`S2-15` S1 回帰群に対応） | 今回実装・検証 |
| `S3-03` | AUD-73 `null`・重複スキル ID と保存後 Undo 連続拒否 | `aud_73_null_and_duplicate_skill_id_repair_and_repeated_undo` | `null`・重複 ID の片方修復でもう一方の分類が再読込後に `Original` へ揃うこと、未編集バイト保持、および保存後 Undo 拒否後の再 Undo で履歴・世代・現在値・`dirty`・`recovery_retained` が変化しないことを確認する | 今回実装・検証 |
| `S3-04` | デフォルトスキル 96 件・性格キーワード 150 件カタログ | `s3_04_default_skills_and_personality_catalogs` | `default_skills.csv`（96 件・3 種別各 32 件・ID `"1".."96"`・5 項目不可分）と `personality_keywords.csv`（150 件・4 項目厳密一致）の読込・検証・検索・絞り込み・選択値照合を確認し、未知値を改変しない | 今回実装・検証 |
| `S3-05` | ボイス CSV カタログ（1 MiB 上限・8 列厳格）と `voiceId` パッチ | `s3_05_voice_catalog_csv_bounds_and_voice_id_patch` | UTF-8/UTF-8-SIG・NUL 禁止・厳格引用・8 列・許容列挙値・重複 ID 拒否・1 MiB 境界（ちょうど 1 MiB 許容／1 MiB+1 拒否）・欠損時の既存 `voiceId` 保持、および `voiceId` 設定・解除の局所 JSON パッチを確認する | 今回実装・検証 |
| `S3-06` | 画像展開前セキュリティ検査（PNG/JPEG/WebP・EXIF・正方形切抜計算） | `s3_06_image_pre_decode_bounds_exif_and_crop_validation` | 符号化 ≤64 MiB、各辺 1..16,384 px、≤6,400 万画素、推定ピーク ≤256 MiB、乗算オーバーフロー、破損、形式偽装、外部 URL、SVG 拒否、EXIF Orientation（1..8）解析、および正方形切抜座標検証を確認する | 今回実装・検証 |
| `S3-07` | 追加アイコン（`subIcons` 最大 8 件・WebP 検証・用途規則・最後 1 件削除） | `s3_07_sub_icons_validation_and_local_patch` | RIFF/WEBP コンテナ検証、新規・変更時の 20 UTF-16 単位・空白のみ禁止・サロゲート禁止、既存未編集 20 コードポイント保持、最大 8 件上限、最後 1 件削除時の `subIcons` メンバーとコンマ除去、未編集区間保持を確認する | 今回実装・検証 |
| `S3-08` | メイン画像（`icon`）の非展開保持と WebP 差替出力（`T-SURVEY-08`） | `s3_08_main_icon_png_preservation_and_webp_replacement` | 既存未編集 PNG を読込時に展開・再符号化せず保持し、検証済み WebP での差替後に `data.icon.{mime,dataUri}` と `img#icon-value[src]` が更新され未編集区間が保持されることを確認する | 今回実装・検証 |
| `S3-09` | PNG/JPEG/WebP 実画素デコード・EXIF 回転適用・512×512 WebP 品質 90 変換 | （主要依存承認後に追加） | 透過・EXIF 回転 1..8・境界サイズ・512×512 WebP 品質 90 出力と再読込を検証する | **主要依存の承認待ち**（下記 2 節参照） |

## 2. 主要依存追加の承認申請（512×512 WebP 品質 90 エンコード）

現行の `rust/Cargo.lock`（29 クレート）には画像デコーダおよび WebP エンコーダが含まれていない。展開前ヘッダー検証・EXIF 解析・RIFF/WEBP コンテナ検証・局所パッチは依存追加なしで実装済みだが、PNG/JPEG/WebP の実画素デコード・EXIF 回転/切抜・512×512 **非可逆 WebP 品質 90** エンコードには主要依存の追加が必要である。

| 候補 | 構成クレート | 採用理由・機能適合 | ライセンス | ネイティブ依存 | 配布・保守への影響 |
|---|---|---|---|---|---|
| **案 A（推奨）** | `image`（`default-features = false`, `png`/`jpeg`/`webp`）＋ `webp`（`libwebp-sys`） | PNG/JPEG/WebP デコード、Lanczos3 縮小、**WebP 品質 90 非可逆エンコード**を v2.3.0 と同等に満たす | `image`: MIT OR Apache-2.0、`webp`: MIT、`libwebp`: BSD-3-Clause | あり（`cc` クレートによる MSVC での `libwebp` 静的コンパイル） | ビルド時間増（初回のみ数秒〜十数秒）、単一 EXE に静的リンク（追加 DLL なし）。`cargo audit`/`deny`/NOTICE へ収録 |
| **案 B（純 Rust・品質 90 不可）** | `image`（`default-features = false`, `png`/`jpeg`/`webp`）＋ `image-webp` | C 依存なしで PNG/JPEG/WebP デコードと可逆 WebP 出力が可能 | MIT OR Apache-2.0 | なし（純 Rust） | `image-webp` は**可逆 WebP 出力のみ**で非可逆品質 90 に対応しないため、写真・イラスト系アイコンでファイル容量が大幅に増大する（v2.3.0 仕様と差分あり） |
| **案 C（純 Rust 非可逆）** | `image` ＋ `zenwebp` 等 | 純 Rust で非可逆 WebP を試みる案 | クレート別に要監査 | なし | 成熟度・画質・監査実績が `libwebp` より浅く、R3-S3 段階での供給網審査負荷が高い |

開発者の承認（案 A の採用、または案 B への仕様変更）を得るまで、`rust/Cargo.lock` への画像クレート追加は保留し、上記 `S3-01`〜`S3-08` の独立作業を完了して引き渡す。
