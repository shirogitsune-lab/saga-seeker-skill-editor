# R3-S3 要件・試験 ID 対応表および画像コーデック主要依存の評価

作成日: 2026-12-26（R3-S2 正式合格基点 `39490bc6633f46a27cf6faae9a425c38f998338a`、監査基点 `fc04c0f22fca5ff2fbe0084eec561a64e0ec8379`、互換性基準 Python v2.3.0 `27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd`）。

本書は R3-S3 の初期移管項目（AUD-70・71・73）、非 GUI の 3 カタログ（デフォルトスキル 96 件・性格キーワード 150 件・ボイス CSV）、画像展開前検査・`icon`/`voiceId`/`subIcons` 局所パッチ（AUD-74・75 修正含む）、および開発者により案 A 採用が承認された 512×512 WebP 品質 90 実画素デコード・変換（`S3-09`）の対応表を定める。

## 1. R3-S3 要件・試験 ID・合格条件対応表

| 試験 ID | 要件・対象 | 対応する主な試験関数 / スクリプト | 合格条件 | 状態 |
|---|---|---|---|---|
| `S3-01` | AUD-70 固定版 Python v2.3.0 比較の拡張 | `s3_01_aud70_v230_diff_skills_personalities_and_memory_boundary` | `skills`・`personalities`・`memories` の 6↔7 双方向移動を固定 SHA `27b38bf9` と比較し、差異の有無と理由を記録する | `fc04c0f` CI #17・#18 合格（回帰維持） |
| `S3-02` | AUD-71 Vault 双方向整合性検査の S2 拡張 | `scripts/check_vault_consistency.py` (`--self-test`) | 正本と Vault の `S2-01`〜`S2-15` を双方向検査し、片側目的変更・欠落・重複・取り違えを自己試験で検出する（`S2-13` 複数関数・`S2-15` S1 回帰群に対応。S2/S3 関数名機械照合は AUD-76 として R3-S4 初期移管） | `fc04c0f` 監査確認済み（回帰維持） |
| `S3-03` | AUD-73 `null`・重複スキル ID と保存後 Undo 連続拒否 | `aud_73_null_and_duplicate_skill_id_repair_and_repeated_undo` | `null`・重複 ID の片方修復でもう一方の分類が再読込後に `Original` へ揃うこと、未編集バイト保持、および保存後 Undo 拒否後の再 Undo で履歴・世代・現在値・`dirty`・`recovery_retained` が変化しないことを確認する | `fc04c0f` CI #17・#18 合格（回帰維持） |
| `S3-04` | デフォルトスキル 96 件・性格キーワード 150 件カタログ | `s3_04_default_skills_and_personality_catalogs` | `default_skills.csv`（96 件・3 種別各 32 件・ID `"1".."96"`・5 項目不可分）と `personality_keywords.csv`（150 件・4 項目厳密一致）の読込・検証・検索・絞り込み・選択値照合を確認し、未知値を改変しない | `fc04c0f` CI #17・#18 合格（回帰維持） |
| `S3-05` | ボイス CSV カタログ（1 MiB 上限・8 列厳格） | `s3_05_voice_catalog_csv_bounds_and_validation`（`voiceId` 設定・解除の局所 JSON パッチは `S3-08` の `s3_08_main_icon_png_preservation_and_webp_replacement_and_voice_patch` で検証） | UTF-8/UTF-8-SIG・NUL 禁止・厳格引用・8 列・許容列挙値・重複 ID 拒否・1 MiB 境界（ちょうど 1 MiB 許容／1 MiB+1 拒否）・欠損時の既存 `voiceId` 保持を確認する | `fc04c0f` CI #17・#18 合格（回帰維持） |
| `S3-06` | 画像展開前セキュリティ検査（PNG/JPEG/WebP・EXIF・正方形切抜計算） | `s3_06_image_pre_decode_bounds_exif_and_crop_validation` | 符号化 ≤64 MiB、各辺 1..16,384 px、≤6,400 万画素、推定ピーク ≤256 MiB、乗算オーバーフロー、破損、形式偽装、外部 URL、SVG 拒否、EXIF Orientation（1..8）解析、および正方形切抜座標検証を確認する | `fc04c0f` CI #17・#18 合格（回帰維持） |
| `S3-07` | 追加アイコン（`subIcons` 最大 8 件・読込時検証・未知キー保持・`voiceId` 同時削除） | `s3_07_sub_icons_validation_and_local_patch`, `aud_74_simultaneous_voice_and_sub_icons_removal`, `aud_75_sub_icons_load_validation_and_unknown_key_preservation` | 読込時 Base64・RIFF/WEBP 検証（非展開）、新規・変更時の 20 UTF-16 単位・空白のみ禁止・サロゲート禁止、専用編集 API による外側/内側未知キー保持、最後 1 件削除および `voiceId` 同時削除時のコンマ重複回避と未編集区間保持を確認する | `e3e25ea` 独立監査確認済み（回帰維持） |
| `S3-08` | メイン画像（`icon`）の非展開保持・既成 1×1 WebP 差替・`voiceId` 局所パッチ（`T-SURVEY-08`） | `s3_08_main_icon_png_preservation_and_webp_replacement_and_voice_patch` | 既存未編集 PNG を読込時に展開・再符号化せず保持し、既成 1×1 WebP 差替および `voiceId` 設定・解除で `data.icon.{mime,dataUri}`・`img#icon-value[src]`・`data.voiceId` が局所更新され未編集区間が保持されることを確認する | `fc04c0f` CI #17・#18 合格（回帰維持） |
| `S3-09` | PNG/JPEG/WebP 実画素デコード・EXIF 回転 1..8・切抜・512×512 WebP 品質 90 変換・段階別 256 MiB 上限整合（AUD-77） | `s3_09_real_image_decode_exif_crop_and_512_webp_q90`, `aud_77_stage_peak_memory_and_16bit_pre_decode_rejection` | デコード前色深度取得（未対応は 8 bpp 安全側）＋段階別最大ピーク（256 MiB・オーバーフロー検出）と実確保バッファ（`apply_orientation` による 1..4 in-place、全面切抜のゼロコピー移動、部分切抜後の早期解放、`into_rgba8` ゼロコピー、`resize` の `Rgba32FImage` 中間バッファ考慮）の一致、透過 RGBA PNG・16 bit PNG・EXIF 1..8 JPEG・明示切抜 WebP の 512×512 WebP 品質 90 変換とシート反映・未編集画像保持を確認する | 変換経路は `e3e25ea` 確認済み・AUD-77 修正ローカル検証済み（独立再監査待ち） |

## 2. 主要依存追加の承認結果と検証（案 A 正式採用・2026-12-26）

2026-12-26 の開発者決定により、以下の条件付きで **案 A（`image`＋`webp`＋`libwebp-sys` および必要な推移的依存）の採用が正式承認** された。

- **分離条件**: `libwebp` への依存は `sheet-core/src/image_pipeline.rs` の `WebpEncoder` トレイト実装（`LibwebpEncoder`）に限定し、将来的に純 Rust 製エンコーダへ差し替え可能な構造を維持する。`sheet-core` の `#![forbid(unsafe_code)]` を維持する。
- **導入したクレートと機能制限**:
  - `image = { version = "0.25", default-features = false, features = ["png", "jpeg", "webp"] }`（解決版 `0.25.10`、ライセンス `MIT OR Apache-2.0`）
  - `webp = { version = "0.3", default-features = false }`（解決版 `0.3.1`、ライセンス `MIT OR Apache-2.0`）
  - `libwebp-sys`（解決版 `0.9.6`、クレート宣言 `MIT`・内包する上流 `libwebp` C ソースは `BSD-3-Clause`、`cc` クレートによる MSVC 静的コンパイル）
  - ロック総数: `rust/Cargo.lock` 29 → 57 クレート（＋28 クレート。`flate2 1.1.8` 固定により未コンパイルの弱依存 `zlib-rs` と `miniz_oxide` 重複版を排除し、SBOM・NOTICE・`cargo deny` の全集合が完全一致）
- **供給網・実行時 DLL・容量検証結果（ローカル Windows 11 x64 MSVC）**:
  - `cargo audit`: 57 クレート中 脆弱性 0 件
  - `cargo deny --locked --config deny.toml check licenses bans sources`: `bans ok, licenses ok, sources ok`（重複警告 0 件）
  - `cargo about generate --locked --fail`: NOTICE 生成成功
  - Windows 実行時 DLL（PE インポート表検査）: `SagaSeekerSkillEditor.exe`（release 123,904 B）および `libwebp` を実リンクした `s3_image_pipeline` 試験バイナリ（6,279,680 B）ともに追加サードパーティ DLL 依存なし（標準 Windows / MSVC UCRT DLL のみ。`libwebp` は完全静的リンク）
  - 生成 512×512 非可逆 WebP（品質 90）実測サイズ: 4 象限非対称 RGBA PNG（半透過含む）→ `1,322 bytes`、明示切抜 WebP → `828 bytes`

| 候補 | 構成クレート | 判定 | ライセンス・ネイティブ依存 |
|---|---|---|---|
| **案 A（正式採用）** | `image`（`png`/`jpeg`/`webp` のみ）＋ `webp`（`libwebp-sys`） | **2026-12-26 承認・実装済み** | `MIT`/`Apache-2.0`（上流 `libwebp` は `BSD-3-Clause`）。`cc` による静的リンク・追加 DLL なし。`WebpEncoder` で隔離 |
| 案 B（不採用） | `image` ＋ `image-webp` | 不採用 | 純 Rust だが可逆 WebP のみで品質 90 非可逆仕様を満たせない |
| 案 C（不採用） | `image` ＋ `zenwebp` 等 | 不採用 | 成熟度・監査実績が `libwebp` より浅く現時点の供給網審査負荷が高い |

## 3. 後続工程への移管事項（AUD-76・AUD-78・R4 GUI 接続規約）

- **AUD-76（R3-S4 初期へ移管）**: `scripts/check_vault_consistency.py` による `S2`・`S3` の試験 ID と試験関数名の機械照合（目的欄を残したまま関数名だけを交換した変異を自己試験で検出する。`S2-15` の S1 回帰群および `S3-02` の Python スクリプト例外を明示的に扱う）。
- **AUD-78（R3-S4 初期の依存関係記録整備へ移管）**: `notices.txt` に `libwebp-sys`（MIT）だけでなく同梱 C ライブラリの上流 `libwebp` の著作権表示・BSD-3-Clause ライセンス本文を採用版ソースに照らして収録し、CI 成果物で検証する。また、Windows PE インポート表および生成 WebP 容量はローカル測定値として扱い、再現コマンドと匿名化した結果を CI 成果物へ追加し、配布前に製品バイナリで再確認する。
- **R4 GUI 接続規約（追加アイコン）**: R4 で追加アイコンの用途変更・並替・削除を接続する際は、元の項目を識別して未知キーを保持できる専用 API（`edit_sub_icon_label`・`reorder_sub_icons`・`remove_sub_icon`）を使用すること。`set_sub_icons` は完全一致しない項目を新規として扱うため、既存項目の用途変更には使用しない。
