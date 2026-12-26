# 0016　v3 の Rust ワークスペース構成とコア・安全設計（R2 設計）

- ステータス: **R2正式合格・R3-S1実装および新規Rust製品コードAGPL-3.0-only適用承認済み（2026-12-26 開発者決定）／R3-S1正式合格・素材公開・R3-S2以降は承認待ち**
- 作成日: 2026-12-26（最終更新: 2026-12-26）
- 関連 ADR: [0001](0001-preserve-source-bytes.md)–[0013](0013-generate-standalone-distribution-guide.md)（v2.3.0 互換・安全契約）、[0015](0015-v3-gpui-agpl.md)（GPUI Kit・Windows 11 x64・`AGPL-3.0-only` 方針）
- 詳細設計文書: [R2 製品設計インデックス](../rust-migration/r2-design.md)、[アーキテクチャと互換性](../rust-migration/r2-architecture.md)、[ドメインとファイル保護](../rust-migration/r2-domain-and-safety.md)、[UI/UX と実装計画](../rust-migration/r2-ui-and-plan.md)

## 背景

2026-12-26 に開発者は R1-B（GPUI Kit による合成シート 1 枚・1 項目編集/保存・代表画面版D）を技術検証の範囲で正式合格とし、R2 の製品設計開始を承認した。一方で、R1-B での計測により以下の制約と要件が明らかになった。

1. GPUI Kit 1.0.0（`gpui-pre`＋`component`）を含むリリースビルドはクリーンで約 195 秒、1 行差分で約 50 秒を要する。非 GUI の編集コアおよび Windows 原子的保存の試験を GUI クレートと同居させると、R3 の反復開発と障害注入試験の負荷が高くなる。
2. 純粋な HTML/JSON バイト編集処理では `#![forbid(unsafe_code)]` を強制したい一方、Windows のファイル同一性確認（`GetFileInformationByHandle`）、原子的置換（`ReplaceFileW`）、および旧 `QSettings`（HKCU）の読取専用参照には Win32 FFI が必要である。
3. 実シート 319 件の匿名構造集計および v2.3.0 実装の精査により、混在改行（275/319 件）、未知キー（`nameReading` 4 件）、`key` 欠落スキル（6/1,741 件）、未使用枠を含む `ul#skills-value > li`（51 件）、および v2.3.0 実装内のわずかな非対称（性格編集とスキル読取専用の結合、重複 JSON キー検出の範囲、未編集区間検証の本番未接続）が確認された。

本 ADR は、R3 着手前に確定すべき構成・責務・安全契約の判断を記録し、**既存の決定**・**R2 の新規提案**・**開発者承認待ち事項**を明確に区別する。

## 判断の区分

### 1. 既存の決定（変更なし・継承）

以下は既存 ADR および合意済み計画で確定しており、R2 設計の前提として維持する。

- **GUI・対象 OS・配布形態・ライセンス方針（[ADR 0015](0015-v3-gpui-agpl.md)）**: Rust＋GPUI Kit 1.0.0（`default-features = false`, `gpui-pre`, `component`）、サポート期間内の Windows 11 x64 のみ正式保証、単一 EXE 配布、新規自作部分への `AGPL-3.0-only` 採用方針（発効は R3 公開前）。現行 MIT と第三者資材の条件は変更しない。
- **原本保護とバイト保全（[ADR 0001](0001-preserve-source-bytes.md)–[0004](0004-validate-and-save-atomically.md)、[ADR 0007](0007-define-the-v2-character-sheet-contract.md)、[ADR 0009](0009-treat-profile-br-as-semantic-newlines.md)、[ADR 0012](0012-accept-game-memory-tag-encoding.md)）**: 原本上書き禁止、バイト列ベースの局所パッチ、配列順と直接子 `li` の位置対応、安全側の読取専用フォールバック、同一ディレクトリ一時ファイル＋`sync_all`＋再読込検証＋原子的置換、本番経路での未編集区間バイト照合（[plan.md](../rust-migration/plan.md)）。
- **AI 向け Markdown 形式 v2（[ADR 0008](0008-add-lossy-markdown-interchange-and-profile-comparison.md)、[ADR 0010](0010-define-ai-markdown-format-v2.md)）**: 損失ありの変換形式、不透明テキストブロック、8 分類の字句判定、旧形式の明示同意必須、思い出非復元。
- **任意声明の分離**: 作者からのお願い（[REQUESTS.md](../../REQUESTS.md)）は任意であり、適用ライセンスの条件・追加制限にしない。
- **R1-B の最適化見送り**: 小規模最適化は見送り、同期チェックポイント（`Run::checkpoint()`）の復旧境界を維持する（2026-12-26 開発者決定）。

### 2. 今回正式採用した判断（2026-12-26 開発者承認）

開発者は 2026-12-26 に以下の 4 項目を R2 の設計決定として正式採用した。旧版（v2.3.0）との比較試験から除外できる差分は、ここで承認された 3 つの挙動差のみとする。

| 採用事項 | 採用日・理由 | 設計と検証条件 |
|---|---|---|
| **3-crate 構成**（`sheet-core` / `sheet-app` / `sheet-desktop`） | 2026-12-26 採用。GPUI の再リンク負荷（1行差分約50秒）から非GUI試験・障害注入を分離し、Win32 FFI と `unsafe` を `sheet-app` のみに隔離するため | `sheet-desktop` が GPUI と表示、`sheet-app` がセッション・保存・復旧と Windows 固有処理、`sheet-core` が解析・編集・検証を担当。依存方向は `sheet-desktop -> sheet-app -> sheet-core`（および `sheet-desktop -> sheet-core`）に固定し、`sheet-core` から GUI / Windows API への依存と `sheet-core` 内の `unsafe`（`#![forbid(unsafe_code)]`）を禁止する |
| **性格とスキルの編集可否を分離** | 2026-12-26 採用。ADR 0007 の区画独立原則を貫徹し、無関係な異常区画で正常区画の編集を妨げないため | スキル区画だけに異常がある合成シートで正常な性格区画を編集でき、保存後にスキル区画のバイト列が不変であることを検証する。逆（性格異常・スキル正常）も検証する（`T-CORE-04b`） |
| **重複 JSON キーの検出を全 9 区画へ拡大** | 2026-12-26 採用。v2.3.0 の一部区画限定（ルート・`voiceId`・`subIcons`）を安全側へ統一するため | 全 9 区画それぞれに重複キーを含む合成入力を用意し、診断コード・保護範囲・正常他区画の編集可否・未編集バイト保持を検証する。所属区画を特定できない重複キー（ルートや `data` 直下の構造破壊等）は全シート読取専用（`whole_sheet_read_only`）とする（`T-CORE-02b`） |
| **プロフィールの Undo 履歴を共有** | 2026-12-26 採用。Qt `setPlainText` 起因の受信側履歴消去を解消し、主窓と比較別窓の操作一貫性を高めるため | 主窓と比較別窓で同一 `Session` のフィールド履歴を共有する。交互編集、反対側の窓からの Undo・Redo、別窓を閉じた後の履歴保持、別シート切替時の履歴分離を検証する（`T-UI-02b`） |

#### 2.1 検討したワークスペース代替案と設計補足

- *2-crate 案（`sheet-core`＋`sheet-desktop`）*: 構成は単純だが、Windows 保存・障害注入・`Session` 試験のたびに GPUI の再リンクが必要になり、`sheet-desktop` 内で `unsafe` を許可せざるを得ないため不採用とした。
- *4-crate 以上への細分化（Markdown や画像を別クレート化）*: 現時点で独立再利用する外部呼び出し元がなく、管理負荷が増すため見送る。
- **状態の 6 層分離・保存基準・非同期境界**: 原本バイト列（`load_character_sheet` 入口で `Vec<u8>` から `Arc<[u8]>` へ 1 度だけ変換）・編集可能区間・基準診断・疎な編集差分・検証済み保存基準（初回原本保護とは分離）・画面一時状態を型で分離する。`SaveUncertain` は同一実行中永続とし、自動再試行・再保存を遮断する（詳細は [r2-domain-and-safety.md](../rust-migration/r2-domain-and-safety.md)）。
- **依存方針**: `chrono`・`kuchiki` は不採用。`serde`/`serde_json`（`unbounded_depth`/`RawValue` 禁止）、`image`（`png`/`jpeg`/`webp` のみ）、`base64`（`alloc` のみ）、`thiserror`、`tracing`、`tempfile`、`windows`、`uuid`、`time`、`rfd`（通常依存）を候補とし、`html5ever`・`pulldown-cmark` は R3 開始時に自前実装での削減可否を確認する。

### 3. 今後判断する事項（開発者承認待ち）

上記 4 項目の設計採用は、以下の素材公開条件・ライセンス発効・実装着手の承認を兼ねない。

| # | 判断事項 | 確認・提案内容 | 未承認時の扱い |
|---|---|---|---|
| 1 | `assets/app_icon_v3.png` の公開・再配布条件 | 白と青の狐アイコンの権利者・許諾範囲・クレジット表記を確定し、製品ビルドへの正式組み込みを許可するか | 確定するまで原画・派生 ICO をローカル限定とし、標準ビルド・CI は非必須フォールバックを維持 |
| 2 | 非公開ボイスカタログ（`voice_presets.csv`）の配布方針（U05） | 公開ビルドでは引き続き除外し、承認済みローカルビルドの同梱方針を維持するか | 公開リポジトリ・CI へ含めず、欠落時保持の動作を維持 |
| 3 | `AGPL-3.0-only` の適用承認とルート `LICENSE` 方針 | **2026-12-26 承認済み（新規 Rust 製品コード `rust/crates/{sheet-core,sheet-app,sheet-desktop}` に `AGPL-3.0-only`・`rust/LICENSE-AGPL-3.0`・`Copyright (c) 2026 shirogitsune-lab` を適用、ルート `LICENSE` は現行 MIT を維持）** | 承認範囲を超えるライセンス変更（ルート `LICENSE` 変更等）は個別承認待ち |
| 4 | R3-S1 の正式合格と R3-S2 以降への移行 | **R2 正式合格・R3-S1 実装/CI/実験ブランチ継続 commit・push は 2026-12-26 承認済み**。R3-S1 正式合格および R3-S2 以降（R3 全体 40.0–74.0 人日）は GPT 独立監査後に開発者が判断 | R3-S1 承認範囲で停止し、個別承認なく R3-S2 以降・設計変更・`main` 統合へ進まない |

## 影響

- R3 の実装担当者は、GPUI ビルドを伴わずに `sheet-core` と `sheet-app` の全単体・統合・障害注入・変異試験を高速に反復できる。
- `sheet-core` の `#![forbid(unsafe_code)]` と `sheet-app::platform::windows` への FFI 隔離により、独立安全性レビューの対象範囲が明確になる。
- R2 の承認だけでは R3 実装・AGPL 発効・配布操作の許可にはならない。各項目の承認と GPT による GitHub 上の独立再監査を経て次工程へ進む。
