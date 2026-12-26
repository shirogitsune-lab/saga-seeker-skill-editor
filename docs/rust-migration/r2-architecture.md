# R2 設計: 機能互換性対応表と Rust アーキテクチャ

本書は [R2 製品設計インデックス](r2-design.md) の一部であり、指示書 4.1（機能と互換性の対応表）および 4.2（Rust の構成と責務）を定める。

---

## 4.1 機能と互換性の対応表

互換性の基準は `v2.3.0` タグの実装・公開テスト・ADR（0001–0013）・用語集（[CONTEXT.md](../../CONTEXT.md)）である。各機能について、旧版の根拠、ユーザー操作、入出力契約、保持すべきデータ、エラー時の復帰先、Rust 側の担当クレート、実装工程、試験 ID を対応付ける。

### 6 タブ機能の対応表

| 機能 / タブ | 旧版の根拠（Python / ADR） | ユーザー操作 | 入力と期待結果 | 保持すべきデータ | エラーと復帰先 | Rust 担当 | 工程 | 試験 ID |
|---|---|---|---|---|---|---|---|---|
| **Tab 1: 基本情報** | `gui/character_details_widget.py`, `core/character_sheet.py`, `core/html_locator.py`, ADR 0007, ADR 0009 | 名前入力、7項目アコーディオン開閉（`basicSettings` 初期展開・複数展開可）、プロフィール本文編集、メイン画像プレビュー・差替 | `#name-value` と `#detail div.tab-content[data-tab-key]` を局所パッチ。プロフィールは `<br>`/`<br/>`/`<br />`（属性なし・大小無視）を LF として照合のみし、編集時は HTML を `<br>` へ変換。空文字表示は `（未入力）`。文字数カウンタ（名前>20・プロフィール>1000）は任意警告のみ | 未編集の改行（LF/CRLF/孤立CR）、JSON エスケープ表記、未知キー（例: `nameReading`）、未知属性、開閉状態・スプリッタ位置（非 dirty） | 構造不一致・許可外タグは対象区画のみ読取専用。画像失敗時は旧画像とドラフトを維持 | `sheet-core`（解析/パッチ）<br>`sheet-desktop`（UI） | R3（コア）<br>R4（UI） | `T-CORE-01`<br>`T-CORE-07`<br>`T-UI-01` |
| **プロフィール比較（インライン / 別窓）** | `gui/character_details_widget.py`, `gui/main_window.py` (`Ctrl+Shift+P`), ADR 0008 | 比較表示切替（初期非表示）、異なる2項目の選択・同時編集、非モーダル別窓への分離と再格納、性格キーワード参照の閲覧 | 3ペイン（比較A・比較B・性格参照）が同一ドラフトをライブ共有。別窓と主窓で確定済み内容が一致する。表示/非表示/分離/閉窓/項目切替は非 dirty | 第2ドラフトを生成しない。未確定 IME・選択・スクロールは各窓で独立保持 | 別窓クローズ時は主窓の非表示状態へ戻し、未保存編集を保持 | `sheet-app`（共有 Session）<br>`sheet-desktop`（二窓同期） | R4 | `T-UI-02`<br>`T-UI-03` |
| **Tab 2: ステータス** | `gui/status_editor_widget.py`, `core/character_sheet.py`, ADR 0007 | 可視6項目（筋力・耐久力・知力・精神力・素早さ・運）を順序固定で `E`–`S` から選択 | JSON 値、`span.parameter-rank`、および `ul.parameter-block` の6連 `li.active`（1–6個）を局所パッチ | `data.status.charm`（JSON 必須文字列、新規は `"E"`）は非表示・非編集でバイト保持 | 6項目数・ラベル・ゲージ数・ランク不一致時は `status` 区画のみ読取専用 | `sheet-core`<br>`sheet-desktop` | R3（コア）<br>R4（UI） | `T-CORE-06`<br>`T-UI-01` |
| **Tab 3: スキル** | `gui/skill_list_widget.py`, `skill_editor_widget.py`, `vacant_slot_editor_widget.py`, `core/skill_classifier.py`, `sheet_editor.py`, `default_skill_catalog.py`, `data/default_skills.csv`, ADR 0002, ADR 0003 | 一覧選択、オリジナル編集、96件カタログ検索/種別フィルタ（肉体/精神/社会）によるデフォルト選択、未確定デフォルトの本文編集（オリジナル化）、保存済みデフォルトの保護置換（2段階確認）、削除（途中→空スキル、末尾→未使用枠）、未使用枠への連続追加 | `ul#skills-value > li` 直下のみを配列順で対応付け。96件カタログの5項目（`id,name,description,type,key`）を一括適用し `key` を推論しない。保存時に改行正規化後一致ならデフォルト確定、不一致ならオリジナル化。ID 修復（`ORIGINAL_NEEDS_ID_REPAIR`）は該当編集時の明示同意後のみ未使用正 `skN` を発行 | 任意有効 ID（非 `skN` 含む）、未編集の空/重複 ID、`key` 欠落スキル、未知フィールド・属性、末尾未使用枠 | 飛び越し追加、追加と削除の同時保存は拒否。`UNKNOWN` は読取専用維持。`len(li) < len(skills)` や位置不一致は `skills` 区画を読取専用 | `sheet-core`<br>`sheet-desktop` | R3（コア）<br>R4（UI） | `T-CORE-03`<br>`T-SURVEY-04`<br>`T-SURVEY-05`<br>`T-SURVEY-06` |
| **Tab 4: 性格キーワード** | `gui/personality_editor_widget.py`, `core/personality_catalog.py`, `personality_editor.py`, `data/personality_keywords.csv`, ADR 0005 | 150件カタログの系統（力/知恵/富/愛/法）・傾向（美徳/中庸/悪徳）・部分一致検索、追加（ボタン/Enter/ダブルクリック/DnD）、並替（DnD/上下ボタン）、削除（自動詰め） | `ul#personality-value > li` 厳密6枠。0–6件、重複なし、先頭から連続選択。4項目（`id,name,type,karma`）完全一致のみ許可。自由入力なし | カタログ外・重複・非連続の自動修復を行わない。未編集区画バイトを保持 | カタログ読込失敗・6枠不一致・重複・カタログ外は `personalities` 区画を読取専用（後述の旧版クセ参照） | `sheet-core`<br>`sheet-desktop` | R3（コア）<br>R4（UI） | `T-CORE-04`<br>`T-UI-07` |
| **Tab 5: 思い出** | `gui/memory_editor_widget.py`, `core/character_sheet.py`, `core/html_li_patcher.py`, ADR 0007, ADR 0012 | 一覧選択、通常思い出の5本文＋タグ編集、並替（ボタン/`Alt+Up`/`Alt+Down`）、通常追加・空白補充（15件上限）、空白保持枠↔通常変換（ID 生成）、一覧から削除 | `ul#memories-value > li` 厳密6枠（表示境界）。先頭6枠は HTML 連動、7件目以降は JSON 専用。タグは JSON 配列正本、`data-memory-tags` は `PIPE` または `JSON` 完全一致を許容し元形式維持（新規は JSON）。並替時は既存 JSON/HTML をバイト移動し、7件目以降が先頭6枠へ入る場合のみ HTML 生成 | 7件目以降の JSON 専用思い出、15件超の既存シート、タグの順序・重複・空白・空文字・元表現種別、未知キー・未知属性 | 6枠不一致、不完全プレースホルダー、タグ不一致は `memories` 区画を読取専用。15件以上の追加/補充は拒否（既存超過の編集・変換・削除・並替は可） | `sheet-core`<br>`sheet-desktop` | R3（コア）<br>R4（UI） | `T-CORE-05`<br>`T-SURVEY-07` |
| **Tab 6: ボイス・追加アイコン** | `gui/voice_and_icons_view.py`, `voice_selection_dialog.py`, `additional_icons_editor.py`, `core/voice_catalog.py`, `additional_icons.py` | ボイス（`data.voiceId`）の性別/年齢/雰囲気＋検索による選択・解除（保存前取消可）。追加アイコン（`data.subIcons`）の追加/差替/用途編集/並替/削除（最大8件、最後1件削除は保存前取消可） | どちらも JSON 専用メンバー。解除・最後1件削除時は該当メンバーと必要なコンマのみ除去し前後空白を維持。追加アイコン用途は新規/変更時 20 UTF-16 単位以内・空白のみ不可・サロゲート不可（重複用途は警告のみ保存可） | ボイス CSV 欠落・破損時の既存 `voiceId`、既存未編集の追加アイコン用途（20コードポイント以内）、未編集メンバーの元バイト | 重複キー・型不正・8件超・WebP デコード不正は該当区画のみ読取専用。用途不正時はステータスバーに修正ジャンプを表示 | `sheet-core`<br>`sheet-desktop` | R3（コア）<br>R4（UI） | `T-CORE-08`<br>`T-UI-06` |

### 横断機能の対応表

| 機能 | 旧版の根拠（Python / ADR） | ユーザー操作 | 入力と期待結果 | 保持すべきデータ | エラーと復帰先 | Rust 担当 | 工程 | 試験 ID |
|---|---|---|---|---|---|---|---|---|
| **新規作成** | `core/phase0_candidate_sheet.py`, `gui/main_window.py` (`Ctrl+N`), ADR 0007 | 新規作成ボタン / メニュー / `Ctrl+N` | Phase 0 確定スキーマ（`formatVersion: "1.0.0"`, `charm: "E"`, 既定 WebP アイコン, CSP `default-src 'none'; img-src data:; style-src 'unsafe-inline'`）の空シートを生成 | 未保存変更がある場合は保存/破棄/取消を確認 | 取消時は現シート・ドラフトを維持 | `sheet-core`<br>`sheet-app` | R3（生成）<br>R4（UI） | `T-CORE-12` |
| **開く・再読込・破棄** | `gui/main_window.py` (`Ctrl+O` / DnD / `F5`) | ファイル選択、HTML ドロップ、再読込、変更破棄 | 入力をバイト列として読込・診断し `DiagnosticBaseline` を固定。再読込は原本ファイル情報を維持 | 原本ファイルは無変更。切替前の未保存変更は確認 | 読込失敗時は現シートとドラフトを維持（新規起動時は未読込状態のまま） | `sheet-core`<br>`sheet-app` | R3（読込）<br>R4（UI） | `T-CORE-01`<br>`T-SAFE-01` |
| **別名保存・原本保護** | `core/file_writer.py`, `gui/main_window.py` (`Ctrl+Shift+S`), ADR 0004 | 別名保存実行、初回は親 `output`（無ければ作成）を候補提示、OS ダイアログで保存先決定 | 無編集なら原本バイトをそのまま出力。変更ありは局所パッチ→未編集区間照合→同一ディレクトリ一時ファイル→`sync_all`→再読込検証→原本/宛先同一性再確認→置換→再読込で新基準更新 | 初回原本の保護（上書き絶対禁止）、最後の保存成功ディレクトリ、失敗時のドラフトと基準状態 | 原本一致/判定不能は中止。確定前失敗は一時ファイル削除しドラフト保持。置換後再読込失敗は「結果不明」を通知し自動再試行禁止 | `sheet-core`<br>`sheet-app`（Windows 層） | R3 | `T-SAFE-01`～`T-SAFE-08` |
| **AI 向け Markdown 入出力** | `core/markdown_interchange.py`, `gui/main_window.py` (`Ctrl+Shift+M` / `Ctrl+Alt+M`), ADR 0008, ADR 0010 | 出力（現在ドラフトをメモリ内描画→AI 向け Markdown 形式 v2 出力）、取込（UTF-8 ≤8 MiB、旧形式は明示同意後解析→全文プレビュー→新規シート生成） | 出力は通常思い出全件を含み HTML 基準・dirty を変えない。取込は名前・7プロフィール・6能力・性格・最大6スキル（全て新規 `skN` オリジナル）のみ部分復元 | 出力時の現在 HTML 基準・dirty 状態。取込失敗・プレビュー取消時の現シート・ドラフト | 8分類の字句判定で不正構造を遮断。旧形式は `旧形式として解析する` 同意前には解析しない。思い出・画像・ID・保護属性は復元しない | `sheet-core`<br>`sheet-app`<br>`sheet-desktop` | R3（パーサー/出力）<br>R4（プレビュー UI） | `T-CORE-11` |
| **画像パイプライン** | `gui/image_pipeline.py`, `gui/image_crop_dialog.py`, `core/additional_icons.py` | PNG/JPEG/WebP 選択、正方形切抜（X/Y/辺長・ズーム）、512×512 WebP 品質90変換 | 展開前に符号化 ≤64 MiB、各辺 1..16,384 px、≤6,400 万画素、推定ピーク ≤256 MiB を検査。EXIF 回転適用。外部 URL・SVG 拒否 | 未編集画像は再符号化しない。メイン画像は読込時非デコード | 上限超過・破損・取消時は既存画像とドラフトを不変に保つ | `sheet-core`（検査/変換）<br>`sheet-desktop`（切抜 UI） | R3（パイプライン）<br>R4（UI） | `T-CORE-09`<br>`T-SURVEY-08` |
| **設定・外観・警告・ガイド** | `gui/theme_manager.py`, `gui/window_preferences.py`, `docs/user-guide/`, ADR 0011, ADR 0013 | 3テーマ切替（ライト/ダーク/HC）、背景画像（なし/あり、HC 時は強制非表示）、起動時窓状態（通常/最大化）、構造化エラー表示、オフライン使い方ガイド閲覧 | v3 専用設定ストアへ保存。未設定時のみ v2.3.0 の HKCU 3キーを読取専用で参照し移行。保存前任意警告（最大12件＋ほかN件）を表示 | v2.3.0 の `QSettings` 領域を変更しない（不正値の書き戻し禁止）。HC 時も背景設定値自体は保持 | 設定読取失敗は既定値（ライト/背景なし/通常窓）で起動し編集継続 | `sheet-app`（設定移行）<br>`sheet-desktop`（テーマ/ガイド） | R4 | `T-UI-04`<br>`T-UI-06`<br>`T-UI-08`<br>`T-UI-10` |
| **復旧・終了保護** | R1-B 段階5 (`experiments/gpui/examples/r1b/save.rs`) | 編集中デバイス喪失・異常終了時の確定入力回収、未保存終了時の確認（別名保存/破棄/キャンセル） | 世代番号付き控えから確定入力を回収可能にする。基準一致なら確認なしで終了 | 原本ファイル、直前の確定済み入力（未確定 IME は対象外） | 保存結果不明時は終了確認の文言を切替え、同実行中の再保存を禁止 | `sheet-app`<br>`sheet-desktop` | R3（控え）<br>R4（終了 UI） | `T-SAFE-07`<br>`T-UI-06` |

### 旧版（v2.3.0）からの承認済み挙動差と整理事項

旧版との比較試験から除外できる差分は、2026-12-26 に [ADR 0016](../adr/0016-v3-rust-workspace-and-core-architecture.md) で正式採用された以下の 3 項目のみとする。それ以外の説明不能な差分は回帰不具合として扱う。

| 項目 | v2.3.0 の挙動 | 変更理由 | v3 の期待値 | 試験 ID | 状態 |
|---|---|---|---|---|---|
| 性格キーワードとスキル読取専用の分離 | `personality_editor.py` がスキル由来の `sheet.read_only` でも性格編集を遮断する | ADR 0007 の区画独立原則を貫徹し、無関係な異常区画で正常区画の編集を妨げないため | `whole_sheet_read_only` と `personality_read_only` のみを判定条件とし、スキル異常時も正常な性格区画を編集可（スキルバイト列は不変）。逆も同様に保護 | `T-CORE-04b` | **2026-12-26 正式採用** |
| 重複 JSON キー検出の全 9 区画拡大 | ルート（`data`/`formatVersion`）および `voiceId`/`subIcons` のみ検出 | 重複キーによる解釈の曖昧さを全区画で統一的に防ぐため | 全 9 区画それぞれで重複キーを検出し該当区画を読取専用化（他区画は編集可、未編集バイト保持）。所属を特定できない重複（ルート/`data`直下等）は全シート読取専用 | `T-CORE-02b` | **2026-12-26 正式採用** |
| プロフィール比較の Undo 履歴共有 | 同期時の `setPlainText` により受信側ウィジェットの Qt Undo 履歴が消去される | 主窓・別窓をまたぐ長文編集の一貫性と履歴保全を高めるため | 主窓と比較別窓で同一 `Session` の履歴を共有。交互編集、反対窓からの Undo/Redo、別窓閉鎖後の履歴維持、別シートとの分離を保証 | `T-UI-02b` | **2026-12-26 正式採用** |
| 空スキル判定の非対称整理 | `_json_empty_slot` が `key == "__ce2_empty_slot__"` を含めない一方、HTML 照合が `key` を見ない | 仕様の曖昧さ除去（既存互換は維持） | `sheet-core` の分類規則と照合規則で `key` 判定を明示的に統一 | `T-CORE-03` | R2 整理済み |
| 未編集区間の実行時検証 | `core/invariant_segments.py` が本番保存経路から未接続 | [plan.md](plan.md) の合意に従い本番でバイト不変性を保証するため | 置換予定範囲の整列・重複/オーバーフロー拒否・全未編集区間のバイト照合を本番保存経路で必須化 | `S1-02`, `T-SAFE-01` | 既決 |

---

## 4.2 Rust の構成と責務

### ワークスペース構成の検討と 3-crate 案の採択理由

既存の [移行案](plan.md) では、将来の `rust/` ワークスペースに GUI 非依存のライブラリとデスクトップ実行ファイルの 2 クレートを置く案を起点としていた。R1-B での計測により、GPUI Kit 1.0.0 を含むリリースビルドはクリーンで約 195 秒、1 行差分で約 50 秒を要することが判明した（[trial.md](trial.md)）。

もし `Session`、Windows ハンドル同一性確認、`ReplaceFileW`、復旧控え、障害注入試験をデスクトップ実行ファイル側へ置くと、R3 の非 GUI 開発と回帰試験のたびに GPUI の再リンクが発生する。また、純粋な編集ロジックに `#![forbid(unsafe_code)]` を課しながら Windows FFI を安全に隔離するには、クレート境界で `unsafe` 許可範囲を分ける方が監査しやすい。

したがって、R2 では以下の **3-crate 構成** を正式採用した（2026-12-26 開発者承認、[ADR 0016](../adr/0016-v3-rust-workspace-and-core-architecture.md)）。

```mermaid
flowchart TD
    Desktop["sheet-desktop (bin: SagaSeekerSkillEditor)<br/>GPUI Kit 1.0.0 / rfd 0.18.0 / 6タブ・別窓・3テーマ・アイコン"]
    App["sheet-app (lib)<br/>Session / 原本保護・ReplaceFileW / 復旧控え / 設定移行 / 非同期調停"]
    Core["sheet-core (lib, #![forbid(unsafe_code)])<br/>HTML・JSONスパン解析 / 局所パッチ / ドメイン規則 / カタログ / MD v2 / 画像検査・変換"]
    WinFFI["sheet-app::platform::windows (隔離サブモジュール)<br/>Win32 CreateFileW / GetFileInformationByHandle / ReplaceFileW / HKCU読取専用"]

    Desktop --> App
    Desktop --> Core
    App --> Core
    App --> WinFFI
```

### クレート別責務・メモリプロファイル・unsafe 境界

| クレート | パス案 | 責務 | 依存禁止対象 | メモリプロファイル | `unsafe` 方針 |
|---|---|---|---|---|---|
| `sheet-core` | `rust/crates/sheet-core` | バイト列 HTML/JSON 解析、9区画分類・診断、疎なドラフト適用、局所パッチ生成、未編集区間バイト照合、カタログ（デフォルトスキル96・性格150・ボイスCSV解析）、AI Markdown v2 解析/出力、画像ヘッダー展開前検査と512角 WebP 変換、新規シート生成 | GPUI、`rfd`、`windows`、`std::fs` の実ファイル変更、時刻/UUID の直接取得 | **allocation-conscious**（入力サイズ・JSON 深さ・画像画素/推定ピーク 256 MiB・Markdown 8 MiB・CSV 1 MiB を明示上限とし、超過時は型付きエラーを返す） | `#![forbid(unsafe_code)]`（完全禁止） |
| `sheet-app` | `rust/crates/sheet-app` | シート単位の `Session` 所有（原本識別子・基準状態・ドラフト・処理世代・最後の保存成功先・履歴）、別名保存オーケストレーション、復旧控えの世代管理、v2.3.0 HKCU 設定の読取専用移行と v3 設定永続化、有界ワーカーによる非同期 I/O・画像デコード実行 | GPUI、画面ウィジェット、描画状態（選択範囲・スクロール・未確定 IME） | **allocation-conscious**（同時実行ワーカー数と結果キューを有界化。古い世代の結果は破棄） | クレート冒頭 `#![deny(unsafe_code)]`。`platform::windows::ffi` のみ局所 `#[expect(unsafe_code)]`＋全ブロックに `SAFETY:` 証明を必須化 |
| `sheet-desktop` | `rust/crates/sheet-desktop` | GPUI Kit 1.0.0 による 6 タブ・比較別窓・3テーマ・背景切替・画像切抜ダイアログ・構造化エラー表示、`rfd` によるファイルダイアログ、EXE アイコンリソース埋め込み、`sheet-app` からの診断・表示値の描画 | HTML/JSON の直接解析、ファイル直接書込、Win32 FFI の直接呼出 | **allocation-conscious**（画像プレビューキャッシュはシート単位で管理し、シート切替時に旧キャッシュを解放） | `#![forbid(unsafe_code)]`（リソース埋込は `build.rs` / リンカー引数のみ） |

### 深いモジュール設計と公開インターフェース案

`codebase-design` の原則に従い、呼び出し側と試験が同じシーム（Interface）を通る深いモジュール（Deep Module）として設計する。単なるパススルー層は設けない。以下は文書内の設計例であり、R3 実装時に細部を確定する。

```rust
// sheet-core 公開インターフェース案（設計例・抜粋）

/// オーバーフローと範囲外を型で防ぐバイト範囲
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteSpan {
    start: usize,
    end: usize, // 不変条件: start <= end <= source.len()
}

/// 原本バイト列を一度だけ所有し、スパン解析と基準診断を保持する
pub struct CharacterSheet { /* private fields */ }

/// 基準状態に対する疎な差分。基準値へ戻すと差分が消滅する
pub struct CharacterSheetDraft { /* private fields */ }

/// 局所パッチ適用結果（未編集区間のバイト一致検証済み）
pub struct RenderedSheet {
    bytes: Vec<u8>,
    report: VerificationReport,
}

pub fn load_character_sheet(
    raw: Vec<u8>,
    catalogs: &CatalogSet,
) -> Result<CharacterSheet, CoreError>;

pub fn render_and_verify(
    sheet: &CharacterSheet,
    draft: &CharacterSheetDraft,
    catalogs: &CatalogSet,
    clock_uuid: &dyn DeterminismProvider,
) -> Result<RenderedSheet, CoreError>;
```

- **所有権と借用（AUD-40 境界統一）**: 呼び出し元はファイル読込で得た `Vec<u8>` を `load_character_sheet(raw: Vec<u8>, ...)` へムーブで渡し、`sheet-core` 内の `CharacterSheet::new` が入口で一度だけ `Arc::<[u8]>::from(raw)` へ変換して `OriginalBytes(Arc<[u8]>)` として所有する。これにより、原本バイト列は不変かつゼロコピーで `sheet-app` の非同期ワーカーへ共有でき、借用チェッカー回避のための `.clone()` 複製を不要にする。各区画の JSON トークンおよび HTML 要素は `ByteSpan` で参照し、読み取り API は `&[u8]`・`&str` を返す。
- **変換規約とカプセル化**: すべての公開構造体のフィールドは非公開とし、生成時に不変条件を検証する。変換メソッドは Rust API ガイドラインに従い `as_` / `to_` / `into_` を使い分ける。`u32` や `usize` の生値を ID やスロット番号として流用せず、`SkillId`、`SlotIndex`、`SessionGeneration` 等の Newtype を使う。
- **決定性の注入（Seam）**: 時刻（`exportedAt`）、ローカル日付（`characterId`）、UUID v4、および `sheet-app` の障害注入点に限って trait による差し替え可能なシームを置く。通常実行とテストの 2 つのアダプターが存在する箇所にのみシームを導入する。

### エラー型とパニック禁止方針

- **ライブラリ層（`sheet-core` / `sheet-app`）**: `thiserror` による構造化エラー型（`CoreError`、`AppError`、`SaveFailure`）を定義し、回復可能な失敗はすべて `Result` で返す。本番経路での `unwrap()` / `expect()`、および外部入力検証目的の `debug_assert!` を禁止する。
- **エラー情報の分離**: 内部エラーは診断コード・種別・復旧可否を持ち、UI 層で v2.3.0 互換の構造化エラー（原因・影響・対処・詳細）へ変換する。原本パス、シート本文、キャラクター名、画像データをエラー文字列や `tracing` イベントへ出力しない。
- **算術と境界の検証**: バイトスパンの加算・減算・スライス取得、画像画素数（`width * height`）、推定ピークメモリ計算はすべて `checked_add` / `checked_mul` を用い、オーバーフローを型付きエラーとして拒否する。

### 非同期処理とスレッド境界

v2.3.0 では保存処理が UI スレッド上で同期実行され、10 ms タイマーが約 245 ms 停止した（[decision.md](decision.md)）。v3 では以下の境界で UI スレッドの停止を防ぐ。

1. **単一所有者モデル**: `Session` の可変状態は UI 側の単一所有とし、`Arc<Mutex<Session>>` によるロック共有を避ける。
2. **有界バックグラウンド実行**: 重い処理（HTML 読込・保存時の I/O と再読込検証・画像デコード/WebP 変換・Markdown 取込解析）は、不変スナップショット（`Arc<[u8]>` やクローン済みドラフト）と `SessionGeneration` を添えて専用ワーカーへ送る。
3. **世代番号による遅延結果の破棄**: ワーカーから結果が戻った時点で現在の `SessionGeneration` と一致しない場合は結果を破棄し、別シートや更新済みドラフトへ反映しない。
4. **保存中の再入禁止**: `SaveInFlight` 状態の間は二重保存とシート切替を拒否する。R1-B で確認した同期チェックポイント（`Run::checkpoint()`、中央値 0.32–0.82 ms）は復旧境界を維持するため R3 では同期のまま開始し、R4/R5 の実測で長文入力時の遅延が問題化した場合に限り専用 I/O スレッド化を再評価する。

### Windows 固有処理の隔離

`sheet-app::platform::windows` に以下の OS 依存処理を隔離し、他層から Win32 型を隠蔽する。

| 機能 | 使用 Win32 API / 手段 | 隔離と検証の要件 |
|---|---|---|
| ファイル同一性確認 | `CreateFileW` + `GetFileInformationByHandle`（`dwVolumeSerialNumber`, `nFileIndexHigh/Low`）+ 再解析ポイント確認 | 原本と出力先の大小文字差・相対パス・ハードリンク・シンボリックリンク・ジャンクションを検出。判定不能時は書込拒否 |
| 原子的置換 | 同一ディレクトリ排他一時ファイル + `File::sync_all`（`FlushFileBuffers`）+ 既存宛先は `ReplaceFileW`、新規宛先は同一ボリュームの非上書きリネーム | クロスボリュームの削除後コピーへフォールバックしない。共有違反・ロック・容量不足・置換後失敗を障害注入試験で検証 |
| 旧設定の読取専用移行 | `RegOpenKeyExW`（`KEY_READ` のみ）で `HKCU\Software\shirogitsune-lab\SagaSeekerSkillEditor` の 3 キーを参照 | 書き込み権限を一切要求せず、不正値があっても書き戻さない |
| ネイティブダイアログ | `rfd =0.18.0`（`sheet-desktop` の通常依存へ昇格） | R1-B で dev 依存のため SBOM から漏れた課題（AUD-13）を解消し、通常依存として SBOM へ明示収録 |

### 依存クレート評価表

R0 調査（[core.md](core.md)）と R1-B 段階 7 監査（[supply.md](supply.md)）を踏まえ、R3–R4 で実装予定の主要依存を評価する。`chrono`（RUSTSEC-2026-0543）および `kuchiki`（RUSTSEC-2023-0019）は保守終了のため不採用とする。

| クレート | 配置先 | 用途と最小 feature 方針 | 代替案 | 保守・監査状況 | ライセンス | ビルド時間・配布容量への影響 |
|---|---|---|---|---|---|---|
| `gpui-kit` (`=1.0.0`) | `sheet-desktop` | デスクトップ GUI・部品・テーマ（`default-features = false`, `features = ["gpui-pre", "component"]`） | Python/PySide6 継続（ADR 0015 で比較終了） | R1-B 段階7で Windows 440件監査済。推移的保守停止警告2件（`paste` ビルド時、`ttf-parser` 実行時）を継続監視 | Apache-2.0（上流 NOTICE 要確認） | 大（クリーン約 195s、単一 EXE 約 25 MB の主因）。`sheet-desktop` に隔離 |
| `rfd` (`=0.18.0`) | `sheet-desktop` | Windows ネイティブファイルダイアログ（`default-features = false`） | Win32 `IFileDialog` 直接呼出 | 活発。Windows では `windows-sys` を使用 | MIT | 極小。通常依存へ正規化し SBOM へ収録 |
| `serde` / `serde_json` | `sheet-core` | 構造化データ・カタログ・設定・診断 JSON（`unbounded_depth` 禁止、`RawValue` 禁止） | 自前 JSON パーサー（スパン抽出のみ自前、値検証は `serde_json` 併用） | 活発。RUSTSEC-2026-0649/0650/0659 修正済みの最新版系を固定 | MIT OR Apache-2.0 | 小（proc-macro `serde_derive` はビルド時のみ） |
| `html5ever` | `sheet-core` | HTML 診断・読取補助（保存経路の HTML writer には不使用） | 軽量自前スキャナ（R3 で直接子 `li`・属性抽出が自前バイト走査で完結するなら依存削除も可） | 活発（Servo プロジェクト） | MIT OR Apache-2.0 | 中。保存パス非依存のため必要性を R3 開始時に最終確認 |
| `pulldown-cmark` | `sheet-core` | AI Markdown v2 以外の旧形式解析補助（`default-features = false`, `Options::all()`・wikilink 禁止） | 完全自前の行指向字句・構文パーサー（ADR 0010 の v2 厳格文法は自前実装が簡潔） | 活発。RUSTSEC-2026-0414/0433 修正済み系 | MIT | 小。自前パーサーで足りれば不採用とし依存削減 |
| `image` | `sheet-core` | PNG/JPEG/WebP デコード、512×512 WebP 品質90変換（`default-features = false`, `png`/`jpeg`/`webp` のみ、AVIF/Rayon 無効） | 個別コーデック直結（`png`/`jpeg-decoder`/`image-webp`） | 活発。WebP 品質90エンコードの純 Rust 実装可否を R3 開始前に検証 | MIT OR Apache-2.0 | 中。不要コーデック除外で容量と C 依存を抑制 |
| `base64` | `sheet-core` | 新規アイコン・追加アイコンの data URI 変換（`default-features = false, features = ["alloc"]`、`simd-unsafe` 除外） | 自前実装 | 活発 | MIT OR Apache-2.0 | 極小 |
| `thiserror` | `sheet-core`, `sheet-app` | 構造化エラー型の導出 | 手書き `Display`/`Error` | 活発 | MIT OR Apache-2.0 | 極小（proc-macro はビルド時のみ） |
| `tracing` | `sheet-app`, `sheet-desktop` | 構造化診断ログ（個人情報・本文・パス出力禁止） | `log` クレート | 活発 | MIT | 小 |
| `tempfile` | `sheet-app` | 同一ディレクトリ排他一時ファイル生成 | `OpenOptions::create_new` 自前実装 | 活発 | MIT OR Apache-2.0 | 極小 |
| `windows` / `windows-sys` | `sheet-app` | `CreateFileW`, `GetFileInformationByHandle`, `ReplaceFileW`, `RegOpenKeyExW`（最小 `Win32_*` feature のみ） | なし（Windows ネイティブ必須） | Microsoft 公式 | MIT OR Apache-2.0 | 小（GPUI 側とバージョン整合を取り重複を抑制） |
| `uuid` / `time` | `sheet-app` | 新規シート・思い出変換時の UUID v4 および UTC/ローカル時刻生成 | `std::time::SystemTime`（ローカル日付・フォーマットが不足） | 活発（`chrono` の代替） | Apache-2.0 OR MIT / MIT OR Apache-2.0 | 極小 |
| `proptest` | `dev-dependencies` | スパン・JSON・HTML・Markdown のプロパティ／変異試験 | なし | 活発（配布バイナリ非収録） | MIT OR Apache-2.0 | 配布容量 0（dev 限定） |
