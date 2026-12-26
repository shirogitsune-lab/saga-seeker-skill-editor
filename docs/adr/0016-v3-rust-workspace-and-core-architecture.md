# 0016　v3 の Rust ワークスペース構成とコア・安全設計（R2 設計）

- ステータス: **提案中（R2 製品設計、開発者承認待ち）**
- 作成日: 2026-12-26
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

### 2. R2 の新規提案（設計案）

#### 2.1 `rust/` ワークスペースの 3-crate 構成

将来の `rust/` ワークスペースについて、従来の 2-crate 案（ライブラリ＋実行ファイル）に代わり、以下の **3-crate 構成** を提案する。

- **`sheet-core`（lib, `#![forbid(unsafe_code)]`）**: GUI・OS・ファイルシステム・時刻/UUID に依存しない純粋コア。HTML/JSON スパン解析、9 区画診断、局所パッチと未編集区間照合、カタログ、AI Markdown v2、画像展開前検査・512 角 WebP 変換、新規シート生成を担う。
- **`sheet-app`（lib, `#![deny(unsafe_code)]`、Win32 FFI のみ局所許可）**: シート単位の `Session`、原本ハンドル同一性確認、`ReplaceFileW` による原子的保存、2 世代復旧控え、v2.3.0 HKCU 設定の読取専用移行、有界ワーカーによる非同期 I/O 調停を担う。GPUI に依存しない。
- **`sheet-desktop`（bin: `SagaSeekerSkillEditor`, `#![forbid(unsafe_code)]`）**: GPUI Kit 1.0.0 および `rfd`（通常依存へ正規化）による 6 タブ・比較別窓・3 テーマ・画像切抜 UI・狐アイコン埋め込みを担う。

**検討した代替案**:
- *2-crate 案（`sheet-core`＋`sheet-desktop`）*: 構成は単純だが、Windows 保存・障害注入・`Session` 試験のたびに GPUI の再リンク（1 行差分約 50 秒）が必要になり、`sheet-desktop` 内で `unsafe` を許可せざるを得ないため不採用とした。
- *4-crate 以上への細分化（Markdown や画像を別クレート化）*: 現時点で独立再利用する外部呼び出し元がなく、インターフェースとマニフェスト管理のオーバーヘッドが増すだけのため見送る。

#### 2.2 状態の 6 層分離と非同期・エラー設計

- 原本バイト列・編集可能区間・基準診断・疎な編集差分・保存済み基準・画面一時状態の 6 層を型で分離し、画面操作や IME 未確定文字列を編集差分へ混入させない。
- ライブラリ層は `thiserror` による構造化 `Result` を返し、本番経路の `unwrap()`/`expect()` および外部入力に対する `debug_assert!` を禁止する。
- 重い I/O・画像変換は `SessionGeneration` 付きで有界ワーカーへ委譲し、旧世代の結果を破棄する。`SaveUncertain`（置換後再読込失敗）では自動再試行を禁止する。

#### 2.3 依存クレートとアプリアイコン・UI 設計

- `chrono`・`kuchiki` を不採用とし、`serde`/`serde_json`（`unbounded_depth`/`RawValue` 禁止）、`image`（`png`/`jpeg`/`webp` のみ）、`base64`（`alloc` のみ、`simd-unsafe` 除外）、`thiserror`、`tracing`、`tempfile`、`windows`、`uuid`、`time`、`rfd`（通常依存）を候補とする。`html5ever` および `pulldown-cmark` は R3 開始時に自前バイト走査／行パーサーで代替可能か確認し、不要なら削減する。
- v3 アプリアイコンは `assets/app_icon_v3.png`（白と青の狐）を製品要件とし、権利確定まで標準ビルド・CI の必須入力にしない。
- R3 の最初の実装単位を「合成 HTML 読込→プロフィール 1 項目編集→Windows 保護経路での別名保存→未編集区間・再読込・v2.3.0 差分照合」の垂直スライス（R3-S1）とする。

### 3. 開発者承認待ち事項

以下の 6 項目は、R3 の実装着手前に開発者の明示的な判断を要する。

| # | 判断事項 | 選択肢・提案内容 | 未承認時の扱い |
|---|---|---|---|
| 1 | 3-crate 構成と依存方針の採否 | `sheet-core` / `sheet-app` / `sheet-desktop` の 3-crate 構成と、上記依存方針の承認 | 製品 `rust/` ワークスペースの作成を保留 |
| 2 | v2.3.0 固有挙動の整理（3 点） | (a) 性格キーワード編集可否をスキル読取専用から分離し区画独立へ統一<br>(b) 重複 JSON キー検出を全 9 区画へ統一拡大<br>(c) プロフィール比較の主窓・別窓間で `Session` 単位の Undo 履歴を共有 | 承認がない項目は v2.3.0 の現行挙動をそのまま維持 |
| 3 | `assets/app_icon_v3.png` の公開・再配布条件 | 権利者・許諾範囲・クレジット表記を確定し、製品ビルドへの正式組み込みを許可するか | 確定するまで原画・派生 ICO をローカル限定とし、標準ビルドはフォールバックを維持 |
| 4 | 非公開ボイスカタログ（`voice_presets.csv`）の配布方針（U05） | 公開ビルドでは引き続き除外し、承認済みローカルビルドの同梱方針を維持するか | 現行どおり公開リポジトリ・CI へ含めず、欠落時保持の動作を維持 |
| 5 | `AGPL-3.0-only` 公開前境界の確定 | [AGPL 公開前チェックリスト](../rust-migration/r2-ui-and-plan.md#r3-agpl-30-only-公開前チェックリスト) の対象パス・著作権表示・MIT 転用元・対応ソース提供手順の確定 | ルート `LICENSE` 非変更を維持し、R3 製品コードの GitHub 公開を保留 |
| 6 | R3-S1（最初の垂直スライス）の着手と予算承認 | R3（30–55 人日＋手動 3–6＋レビュー 5–10）または R3-S1 先行枠の着手承認 | R2 設計完了時点で停止し、実装へ進まない |

## 影響

- R3 の実装担当者は、GPUI ビルドを伴わずに `sheet-core` と `sheet-app` の全単体・統合・障害注入・変異試験を高速に反復できる。
- `sheet-core` の `#![forbid(unsafe_code)]` と `sheet-app::platform::windows` への FFI 隔離により、独立安全性レビューの対象範囲が明確になる。
- R2 の承認だけでは R3 実装・AGPL 発効・配布操作の許可にはならない。各項目の承認と GPT による GitHub 上の独立再監査を経て次工程へ進む。
