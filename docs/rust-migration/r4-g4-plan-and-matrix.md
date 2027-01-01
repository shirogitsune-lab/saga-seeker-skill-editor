# R4-G4 詳細実装計画・既存資産調査・試験マトリクス（Tab 5 思い出 / Tab 6 ボイス・追加アイコン）

作成日: 2027-01-01（基点 `3b935787185ee220eb1dcf5b44648a86e60af5d1`、互換性基準 Python v2.3.0 `27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd`）。

> **承認境界（2027-01-01 更新）**: **`R4-G3` は正式合格済み（基点 `ba44a58` / 実機確認 `e92a792`）。開発者決裁により `D-G4-1`〜`D-G4-4` を承認し、`R4-G4a`（非 GUI 編集基盤＋`AUD-135` 4 段階 `SSSE-DRAFT-2`・`rebuild_draft`）をローカル実装・検証済み（`7de1fa7`＋`b03b124`、push 後 CI・GPT 独立監査・正式合格待ち）。** **`R4-G4b`（Tab 5 GUI）・`R4-G4c`（Tab 6 GUI）・`R4-G4d`（統合）・`R4-G5`（画像切抜/新規 WebP/保存・新規・Markdown ダイアログ）・Web 本格実装・公開方針（案 A / 案 B）・非公開素材同梱（`U05`）は未承認・未着手・保留維持。**

---

## 1. 機能範囲と参照正本

`docs/rust-migration/r2-ui-and-plan.md` §4.5〜4.6、`docs/rust-migration/r4-g3-plan-and-matrix.md`、関連 ADR（[0001](../adr/0001-preserve-source-bytes.md)・[0002](../adr/0002-match-json-and-html-by-position.md)・[0006](../adr/0006-separate-public-and-private-fixtures.md)・[0007](../adr/0007-define-the-v2-character-sheet-contract.md)・[0010](../adr/0010-define-ai-markdown-format-v2.md)・[0012](../adr/0012-accept-game-memory-tag-encoding.md)・[0016](../adr/0016-v3-rust-workspace-and-core-architecture.md)）、および Python v2.3.0 参照実装（`memory_editor_widget.py`・`voice_and_icons_view.py`・`additional_icons_editor.py`・`voice_selection_dialog.py`）に基づき、**Tab 5（思い出）** と **Tab 6（ボイス・追加アイコン）** の実装範囲と不足機能を整理する。

---

## 2. Tab 5（思い出）の仕様・既存資産・不足機能

### 2.1 Python v2.3.0 互換仕様と安全契約

| 項目 | 互換仕様・不変条件 |
|---|---|
| 件数上限と HTML 表示境界 | 最大 **`MAX_MEMORIES = 15` 件**。位置 `0..6`（1〜6 番目）は HTML `ul#memories-value > li` と対応し、位置 `6..15`（7〜15 番目）は **JSON のみ保持**（`html_li_span: None`）。子孫 `li` は数えない（ADR 0002） |
| 枠種別 | **通常思い出**（`is_placeholder: false`、5 項目＋タグ編集可）と **空白保持枠**（`is_placeholder: true`、直接編集不可・通常思い出へ変換可）を明確に区別 |
| 5 編集項目 | `タイトル`（単一行）・`概要`・`場所`・`意図`・`結果`（複数行）。各欄に等幅数字カウンタ（`0 / 1000` 目安）。改行・特殊文字は JSON/HTML 各文脈でエスケープ |
| タグ管理 | 順序・重複・空文字を保持。既存のパイプ区切り符号化（ADR 0012 `MemoryTagEncoding`）を保持し、未編集思い出のタグ形式を正規化しない |
| 操作導線 | 一覧＋詳細（マスター・ディテール）。`通常思い出を追加`、`空白保持枠を15件まで補充`、`上へ` / `下へ`（`Alt+Up` / `Alt+Down` 併設）、`通常思い出へ変換`、`空白保持枠へ置換`、`一覧から削除`（確認ダイアログ必須）。タグは追加・編集・削除・上へ・下へ |
| 6↔7 境界の並替 | `move_memory(from, to)` で表示枠（1〜6）と JSON のみ（7〜15）を横断可能とし、HTML `ul#memories-value > li` の再構成後も原本未編集区間のバイトを保持 |
| 読取専用隔離 | `memories` 区画が読取専用の場合、他区画の編集・Undo/Redo・復旧を阻害せず、思い出側のみ変更拒否・理由表示 |

### 2.2 既存 Rust 実装と不足機能ギャップ

| 層 | 実装済み（再利用対象） | 不足機能（`R4-G4a`〜`G4b` で追加予定） |
|---|---|---|
| `sheet-core` | `CharacterSheet::memories()`、`MAX_MEMORIES`、`MemoryRecord`、`MemoryField`、`CharacterSheetDraft::{set_memory_field, set_memory_tags, move_memory, add_normal_memory, remove_memory, convert_placeholder_to_normal, replace_memory_with_placeholder, memory_count, memory_record}`、`patch_memory_json_object`、`build_patched_memory_li`、`build_new_memory_li`、`encode_memory_json` | `fill_placeholder_memories(&mut self, baseline)`（15 件まで空白保持枠を一括補充し、追加件数を返す薄い補助関数） |
| `sheet-app` | `Session::{memories, edit_memory_field, move_memory}`、`SSSE-DRAFT-2` の基本思い出往復（既存 `memories` 分の範囲を確認済み） | `Session::{set_memory_tags, add_normal_memory, fill_placeholder_memories, remove_memory, convert_placeholder_to_normal, replace_memory_with_placeholder}` のコマンド追加、可変長思い出の `EditSnapshot`・`rebuild_draft`・`SSSE-DRAFT-2` 復旧往復の完全検証、一意な `memory_id` 生成シーム（テスト決定性確保） |
| `sheet-desktop` | `TabId::Memories` 骨格、`ime_safe_textarea`、終了・切替未反映ガードの設計基盤（`AUD-119`〜`128`） | `g4b_memories.rs` / `g4b_memories_view.rs`: 非永続 `memory_uid` キー付き未反映バッファ（HTML/JSON/復旧形式無変更）、一覧＋5 項目フォーム＋タグ編集、6 枠境界バッジ（`[1〜6 表示枠]` / `[7〜15 JSONのみ]`）・プレースホルダー識別、`Alt+Up`/`Alt+Down`・`Delete`・IME 変換ロック・削除確認 |

---

## 2.3 `SSSE-DRAFT-2` 復旧・`rebuild_draft` 4 段階契約（`AUD-135` 設計補強）

> **重要（現行実装制約の確認結果）**: 現行 `rust/crates/sheet-app/src/session.rs` の `apply_recovery_payload()` および `rebuild_draft()` は、**`memories.count` を必須キーとし、`memories_count != baseline.memories().len()` を拒否**する固定長制約を持つ。また、未知の復旧キーは原子的に拒否され、`voice` / `sub_icons` は `SSSE-DRAFT-2` へ未出力である。したがって **「任意キーを追加するだけ」では完了にならない**。`R4-G4a` 実装時は以下の 4 段階（読取・検証・適用・保存後 `rebuild_draft`）を一貫して更新する。

| 段階 | 思い出（`memories`、0..=15 件） | ボイス（`voiceId`）・追加アイコン（`subIcons`、0..=8 件） |
|---|---|---|
| **1. 読取（export / parse）** | `memories.count=0..=15` および `memory.{idx}.*` を厳格読取。`tags.count`・各 `tag.{t_idx}` は JSON 文字列符号化（`|`・空文字・順序・重複を損なわず保持） | 任意セクションとして `voice.state=absent\|present`（`present` 時のみ `voice.id=<json_str>`）および `sub_icons.present=true\|false`＋`sub_icons.count=0..=8`＋`sub_icon.{idx}.{source_index,label,data_ref}` 相当を定義（**非永続 `sub_icon_uid` は HTML/JSON へ出さない**） |
| **2. 検証（validate・割当前上限検査）** | 既存 `AUD-86` の割当前検査を維持し、`memories.count <= 15` かつ `<= kv.len()`、`tags.count <= kv.len()`、欠落・重複・不正値・範囲外・未知キーを全件原子的に拒否（検査の単純削除は禁止） | `sub_icons.count <= 8` かつ `<= kv.len()`、`label` の空白のみ/20 UTF-16 超拒否、重複キー・不正値・`voice.state` と `voice.id` 矛盾・未知キーを原子的に拒否。**旧形式（キー省略＝基準継承）と明示的な空/全削除（`memories.count=0`、`voice.state=absent`、`sub_icons.present=false`）を明確に区別** |
| **3. 適用（apply・部分適用禁止）** | 一時 `CharacterSheetDraft` 上で追加・削除・空白保持枠変換・6↔7 横断並替・5 項目・タグ（ADR 0012 パイプ区切り／JSON 配列両対応）を再構成し、`render_and_verify()` 通過後にのみ実 `Session` を置換。失敗時は既存状態不変 | 一時 `CharacterSheetDraft` 上で `voice_id` / `sub_icons`（`source_index` 追従により同名でも並替・削除後の未知 JSON 属性を正しい画像に保持）を適用し、`AUD-74` 同時削除整合と読取専用隔離（未変更の読取専用区画が他区画復旧を妨げない）を検証した上で確定 |
| **4. 保存後 `rebuild_draft`** | `EditSnapshot` の可変長 `memories` と新 `VerifiedBaseline` を照合し、`0→15→0` や `6↔7` を含む保存後 Undo/Redo・複数回保存・復旧往復を安全に再構築 | `EditSnapshot` の `voice`/`sub_icons` 状態と一時識別子（`sub_icon_uid`）を新 `VerifiedBaseline` に整合させて再構築し、保存後 Undo/Redo・同時削除の取消・復旧往復を保証 |

**前後方互換契約（設計確定・未実装）**:
- **新実装が旧 `SSSE-DRAFT-2` を読む場合**: `voice.*` / `sub_icons.*` キーが未指定なら **基準（`VerifiedBaseline`）の値を継承**し、明示的な空・全削除とは混同しない。既存の `memories.count` ありの旧 payload は引き続き読込可能とする。
- **旧実装が新 `SSSE-DRAFT-2` を読む場合**: `memories.count` の基準件数不一致、または未知キー（`voice.*` / `sub_icons.*`）の検出により **部分適用せず安全に拒否**（fail-closed）される。

---

## 3. Tab 6（ボイス・追加アイコン）の仕様・既存資産・権利境界

### 3.1 Python v2.3.0 互換仕様と安全契約

| 項目 | 互換仕様・不変条件 |
|---|---|
| ボイス設定（`data.voiceId`） | 任意設定。カタログ導入済み時のみ検索ダイアログ（名前・特徴・識別名の部分一致＋性別/年齢/雰囲気 3 フィルタ）から選択可。**カタログ未導入時は選択ボタンを無効化し理由を表示しつつ、既存の `voiceId` は保持・解除可能**とする。カタログ外の既存 `voiceId` も変更・解除までそのまま保持 |
| 追加アイコン（`data.subIcons`） | 最大 **`MAX_ADDITIONAL_ICONS = 8` 件**。各要素の用途ラベル（`label`）は **空白のみ不可・`20 UTF-16` コード単位以内**（サロゲートペア・絵文字を 2 単位換算）。未知 JSON キーを保持（`AUD-75`） |
| 同時削除整合（`AUD-74`） | `voiceId` と最後の `subIcons` を同時削除した際の JSON カンマ整合・未編集区間保持を `Session` 経由でも維持 |
| サムネイルとエラー訂正 | 既存 `subIcons` のサムネイル表示、用途文字数カウンタ（等幅数字）、インライン検証（超過時も入力を消さず訂正可能・重複用途の注意表示）、削除直後の未保存復元（`削除を取り消す`）。下部ステータスバーからのエラー箇所フォーカス誘導（G5 連携点を含む） |
| **G4 と G5 の境界** | **画像ファイル選択・展開・正方形切抜ダイアログ（`ImageCropDialog`）・新規画像 WebP 符号化**は `r2-ui-and-plan.md` §4.6 に従い **R4-G5** として分離する。R4-G4 では既存 `subIcons` の閲覧・サムネイル表示・用途ラベル編集・並替・削除・未保存復元・`set_sub_icons` 契約までを実装し、画像追加・差替ボタンは G5 接続まで明示的に無効化／案内表示とする（切抜 UI 先行実装の有無は下記 `D-G4-3` で開発者判断） |

### 3.2 権利・非公開データ境界（U05）

- **非公開ボイス CSV（U05）は公開リポジトリ・CI・公開ビルド・共有 Vault のいずれにも同梱・コミットしない**（ADR 0006・`AGENTS.md`）。
- 公開 CI およびローカル自動試験では、合成ボイス CSV（8 列厳格フォーマット、`1 MiB` 上限検査済み）のみを使用する。
- 配布版での任意配置ボイス CSV の読込パス・権利確認・同梱可否は **R6 までの個別承認事項** とし、R4-G4 のコードには特定ローカル絶対パスや実データ名を一切埋め込まない。

### 3.3 既存 Rust 実装と不足機能ギャップ

| 層 | 実装済み（再利用対象） | 不足機能（`R4-G4a`・`G4c` で追加予定） |
|---|---|---|
| `sheet-core` | `VoiceState`、`CharacterSheet::{voice_state, sub_icons, has_sub_icons_key}`、`CharacterSheetDraft::{set_voice_id, clear_voice_id, set_sub_icons, edit_sub_icon_label, reorder_sub_icons, remove_sub_icon}`、`parse_voice_catalog_csv`（1 MiB/8 列）、`VoiceCatalog::search`、`validate_additional_icon_label`（20 UTF-16）、`patch::encode_sub_icons_json`、`patch_sub_icon_label_in_object`、`AUD-74`/`AUD-75` 回帰済み | 既存 API で主要操作を網羅。必要に応じ `sub_icons` 読込後のサムネイルデコード補助（既存の `image_pipeline` 展開前上限検査を再利用）を確認 |
| `sheet-app` | なし（`Session` には `voice_state` / `sub_icons` のアクセサ・編集コマンドが未接続） | `Session::{voice_state, sub_icons, set_voice_id, clear_voice_id, set_sub_icons, edit_sub_icon_label, reorder_sub_icons, remove_sub_icon}`、`EditSnapshot` への `voice`/`sub_icons` 状態統合、`rebuild_draft` 復元、`SSSE-DRAFT-2` 復旧控え拡張（後方互換維持・読取不能/上限検証）、`AUD-74` の `Session` 経由同時削除回帰 |
| `sheet-desktop` | `TabId::VoiceAndSubIcons` 骨格、3 テーマ・IME 保護・未反映ガード基盤 | `g4c_voice_icons.rs` / `g4c_voice_icons_view.rs`: ボイス現在表示・解除/取消・カタログ読込時のみ有効な検索ダイアログ（`AUD-118` 準拠フラット一覧＋3 フィルタ＋キーボード選択）、追加アイコン一覧・サムネイル・用途入力（20 UTF-16 カウンタ・インライン警告）・並替・削除・未保存復元、IME 保護 |

---

## 4. Windows / Web 共通化と環境固有処理（`AUD-130` 5 層区分維持）

| 機能領域 | 共通 Rust（Windows / Web 同一） | Windows 固有 | Web 固有（将来・未承認） |
|---|---|---|---|
| 思い出 15 件・タグ・6↔7 境界 | `sheet-core` / `sheet-app` 全量 | なし | なし |
| ボイス CSV パース・検索 | `sheet-core::catalog` 全量 | ローカル任意配置 CSV の読込（U05 方針確定後） | ユーザー手動選択の `<input type="file">` 読込 |
| 追加アイコン検証・ラベル・並替・削除 | `sheet-core` / `sheet-app` 全量 | `libwebp`（G5 切抜・新規符号化） | Canvas `toBlob` WebP（G5・バイト差あり） |
| UI・キーボード・フォーカス・IME | `sheet-desktop` 共通ビュー・`ImeEditTarget` | ネイティブ確認ダイアログ | ブラウザ内確認ダイアログ、実ブラウザ物理 IME |

※ Windows 上の `open_bytes`/`render_draft_bytes` 一致試験は、`AUD-130` 第 2 層として第 5 層（実ブラウザ全タブ統合・未実施）と明確に区別する。

---

## 5. 推奨 4 分割構成と最初の作業単位（提案）

`R4-G3` で実証済みの 4 分割・TDD・必須試験登録方式を継承する。

1. **`R4-G4a`（ローカル実装・検証済み、`7de1fa7`＋`b03b124`、CI・GPT 独立監査待ち）**: 非 GUI 編集基盤のみ
   - `sheet-core`: `add_placeholder_memory` / `fill_placeholder_memories` / `add_sub_icon`（`AUD-112` 拒否時 Draft 不変維持）と単体試験 `g4a_01`。
   - `sheet-app`: `session_g4a.rs`＋`session.rs` 配線（思い出 6 コマンド＋`edit_memory_field`/`move_memory` 更新、ボイス 2 コマンド、追加アイコン 4 コマンド＋`add_sub_icon`、非永続 `memory_uid`/`sub_icon_uid`、4 段階 `SSSE-DRAFT-2`［`VoiceState::Empty` 保持・placeholder 空フィールド厳格検証・`ParsedSubIcons`/`RebuiltDraft`］、`rebuild_draft`、`AUD-74`/`75` 同時削除・未知キー保持・読取専用隔離）、必須試験 `R4-G4A` **5 件**（`g4a_01`〜`05`）登録・自己試験 **99/99**。
   - 完了条件: push 後 CI・GPT 独立監査合格・開発者承認（現時点で未クローズ）。
2. **`R4-G4b`**: Tab 5（思い出）GUI 接続・`memory_uid` 未反映保護・実窓試験。
3. **`R4-G4c`**: Tab 6（ボイス・追加アイコン）GUI 接続・合成ボイス検索ダイアログ・サムネイル/用途検証・IME 保護・実窓試験。
4. **`R4-G4d`**: Tab 1〜6 横断統合・Windows 原生保存 対 portable メモリ経路パリティ・実窓回帰・手動試験チェックリスト整備。

---

## 6. 試験マトリクス（`T-G4-01`〜`T-G4-12`・`G4a` 非 GUI 分ローカル検証済み）

| 試験 ID | 区分 | 検証内容 | 対象層 | 状態 |
|---|---|---|---|---|
| `T-G4-01` | 思い出 正常系 | 5 項目編集・タグ追加/編集/削除/並替・通常追加・15 件空白補充・変換・空白置換・削除 | `sheet-core` / `sheet-app` / `sheet-desktop` | `G4a` 非 GUI 分ローカル合格（`g4a_01`/`g4a_02`、CI/監査待ち）。GUI 分（`G4b`）未着手 |
| `T-G4-02` | 思い出 6↔7 境界 | 位置 6↔7 横断並替、HTML `ul#memories-value > li` 6 枠整合、7〜15 JSON のみ保持、未編集バイト不変 | `sheet-core` / `sheet-app` | `G4a` ローカル合格（`g4a_02`/`g4a_04`/`g4a_05`、CI/監査待ち） |
| `T-G4-03` | 思い出 異常系・上限 | 16 件目追加拒否、重複 ID 拒否、空白枠直接編集拒否、1,000 文字超・特殊文字 `<>&"'`・パイプタグ保持（ADR 0012） | `sheet-core` / `sheet-app` | `G4a` ローカル合格（`g4a_01`/`g4a_02`、CI/監査待ち） |
| `T-G4-04` | ボイス 正常/未導入 | 合成 CSV 検索（部分一致＋性別/年齢/雰囲気）、選択/解除/取消、カタログ未導入時の無効化と既存 `voiceId` 保持、未知 ID 保持 | `sheet-core` / `sheet-app` / `sheet-desktop` | `G4a` 非 GUI 分（未知 ID 保持・設定/解除）ローカル合格（`g4a_03`、CI/監査待ち）。検索ダイアログ GUI（`G4c`）未着手 |
| `T-G4-05` | 追加アイコン 正常/上限 | 0..=8 件表示・ラベル編集・並替・削除・未保存復元、9 件目拒否、20 UTF-16 境界（絵文字 2 単位）、空白のみ拒否、未知キー保持（`AUD-75`） | `sheet-core` / `sheet-app` / `sheet-desktop` | `G4a` 非 GUI 分ローカル合格（`g4a_01`/`g4a_03`、`set_sub_icons(vec![])` 含む、CI/監査待ち）。サムネイル GUI（`G4c`）未着手 |
| `T-G4-06` | 同時削除整合（`AUD-74`） | `Session` 経由で `voiceId` と最後の `subIcons` を同時削除・Undo/Redo・保存後再読込・未編集バイト一致 | `sheet-app` | `G4a` ローカル合格（`g4a_03`/`g4a_05`、CI/監査待ち） |
| `T-G4-07` | 読取専用隔離 | 思い出のみ／ボイスのみ／追加アイコンのみ読取専用時に他区画編集・復旧を妨げない | `sheet-app` / `sheet-desktop` | `G4a` 非 GUI 分ローカル合格（`g4a_01`/`g4a_05`、CI/監査待ち）。GUI 分未着手 |
| `T-G4-08` | Undo/Redo・`SSSE-DRAFT-2` 復旧・`rebuild_draft`（`AUD-135`） | **思い出**: `0→15→0`、`6↔7` 横断、16 件拒否、空白保持枠、先頭 6 件 HTML＋JSON／7 件目以降 JSON、ADR 0012 パイプ区切り＋JSON 配列、タグ内 `|`・空文字・順序・重複、未編集バイト保持。<br>**ボイス・追加アイコン**: 未導入・未知 ID・解除、0〜8 件と 9 件拒否、同名でも並替・削除後に未知属性が正しい画像に残ること、最後のアイコン＋ボイスの同時削除（`AUD-74`）、読取専用隔離、保存後 Undo/Redo と復旧往復。<br>**互換/異常系**: 新実装での旧 `SSSE-DRAFT-2` 継承（未指定 vs 明示空/全削除）、旧実装での新形式安全拒否、上限/欠落/重複/不正値/未知キー/非空 placeholder の部分適用禁止 | `sheet-core` / `sheet-app` | `G4a` ローカル合格（`g4a_04`/`g4a_05`、CI/GPT 独立監査待ち・未クローズ） |
| `T-G4-09` | 未反映保護・IME・閉窓 | `memory_uid` / `subIcon` 未反映入力が他タブ切替・並替・Undo で消失せず終了/切替をガード。IME 変換中の入力欄維持・誤確定抑止 | `sheet-desktop`（実窓含む） | 未実施（`G4b`/`G4c` 未承認） |
| `T-G4-10` | キーボード・スクロール | `Alt+Up`/`Down`、ボイス候補一覧のフラット `ScrollHandle` 実境界追従（`AUD-118` 準拠）、`Esc` 閉鎖、タブ復帰フォーカス | `sheet-desktop`（実窓含む） | 未実施（`G4b`/`G4c` 未承認） |
| `T-G4-11` | U05 非公開境界 | 公開ビルド/CI/Git 追跡対象に非公開ボイス CSV・実画像・個人パスが混入しないこと | CI / 検査スクリプト | 未実施（`G4c`/`G4d` 以降継続確認） |
| `T-G4-12` | 横断統合・互換 | Tab 1〜6 連続編集・Windows 原生保存 対 Windows 上 portable メモリ経路一致（`AUD-130` 区分準拠）・既存全必須回帰維持 | `sheet-desktop` / CI | 未実施（`G4d` 未承認） |

---

## 7. 開発者決裁事項（2027-01-01 確定）

| ID | 論点 | 確定決定 |
|---|---|---|
| `D-G4-1` | `R4-G4a` 着手承認 | **承認済み（2027-01-01）**。`R4-G4a` 非 GUI 基盤をローカル実装・検証済み（`R4-G4b+` は引き続き個別承認が必要） |
| `D-G4-2` | `SSSE-DRAFT-2` 復旧・`rebuild_draft` 契約（`AUD-135`） | **承認済み・`R4-G4a` 実装済み（2027-01-01）**。§2.3 の 4 段階契約・新→旧継承・旧→新 fail-closed・割当前上限検査・非空 placeholder 拒否・非永続 `memory_uid`/`sub_icon_uid` 追従を実装（独立監査待ち） |
| `D-G4-3` | Tab 6 画像追加・差替の時期 | **承認済み（2027-01-01）**。`ImageCropDialog`・新規 WebP 符号化は `R4-G5` へ分離維持 |
| `D-G4-4` | 非公開ボイス CSV（U05）の扱い | **承認済み（2027-01-01）**。開発/CI 中は合成 CSV のみ使用し、配布版の同梱有無・任意配置・権利確認は `R6` 前の個別承認 |
