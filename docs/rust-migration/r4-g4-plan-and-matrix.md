# R4-G4 詳細実装計画・既存資産調査・試験マトリクス（Tab 5 思い出 / Tab 6 ボイス・追加アイコン）

作成日: 2027-01-01（基点 `3b935787185ee220eb1dcf5b44648a86e60af5d1`、互換性基準 Python v2.3.0 `27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd`）。

> **承認境界（2027-01-02 更新）**: **`R4-G3` 正式合格維持（`ba44a58` / 実機 `e92a792`）。`R4-G4a` 正式合格維持（`aea1764` / コード `c92b567`、`AUD-147` クローズ、`AUD-135` 完了）。`R4-G4b`（Tab 5 思い出 GUI）は GPT 独立再監査基点 [`415199887aaf91b3314cc5989ae352d2c2330904`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/415199887aaf91b3314cc5989ae352d2c2330904)（修正 `b56bb30`、[push #93 `53293286291`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53293286291) / [PR #94 `53293290450`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53293290450) / [Python #137 `53293290363`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53293290363) 全成功、Rust 必須 **174/174**＋doc **3/3**＝**177/177**、`R4-G4A=15/15`、`R4-G4B=14/14`、自己試験 **125/125**、PE **7/7**、変異 **4/4**、Python **498×2**、Chrome **17**/Edge **17**/Firefox **16**、Artifacts **6/6**/内部 **34/34** SHA-256、GPT 欠落否定 **28/28**、0 脆弱性/5 警告、`cargo-deny`/Vault 合格、依存/ライセンス無差分、両 Rust Artifact `test-summary.json` で `real_window_mode=skipped_in_ci`・`real_window_gated_total=19`・`real_window_ui_executed=false` 確認済み、通常 CI Windows Release PE 未実行）および 2027-01-02 開発者差分実機試験報告（「実機試験を一通り実施した。全項目期待通りで、特に問題はなかった。」）をもって正式合格とし、`AUD-148`・`149`・`150` を正式クローズした。** **`R4-G4c`（Tab 6 ボイス・追加アイコン GUI）はコードコミット `5e1adf7` でローカル実装・検証済み（Rust **185/185**＝必須 **182**＋doc **3**、`R4-G4C=8/8`、自己試験 **133/133**、`REAL_WINDOW_GATED_TESTS=21`、欠落否定 **8/8**、ローカル Windows 実窓 **22/22**、Release PE=`2` **`30,141,440` B** `SHA-256: 2BEED06F6A36AE0569B6D577800C089F6FF628285EC63DDB0C434BEBC7512F4B`、DLL **0**、`wasm32` 両系、`cargo-audit` 両 **0/5**、`cargo-deny`、変異 **4/4 killed**、ロック/ライセンス/`unsafe` 無差分。push 後 CI・GPT 独立監査待ち／自己正式合格なし）。** 開発者 QA 一式を `work/r4-g4c-voice-icons-review/`（合成 100 件 `voice_presets.csv`・合成 HTML 5 件・全項目 `未判定`）へ配置済み。Web 版製品化調査は [web-productization-matrix.md](web-productization-matrix.md) 参照（Web 製品 GUI 新規実装なし）。**`UI-STATUS-03` は開発者実機評価待ち（`未判定`）維持。`R4-G4d+` / `R4-G5+`（画像切抜/新規 WebP/保存・新規・Markdown ダイアログ）/ Web 本格実装 / 公開 / リリース / リポジトリ改名 / GitHub Pages / 非公開素材同梱（`U05`）は未承認・未着手・保留維持。**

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
| 5 編集項目 | `タイトル`（単一行）・`概要`・`場所`・`意図`・`結果`（複数行）。各欄に等幅数字カウンタ（`0 / 1000` **目安**。保存を阻止する上限ではなく、1,000 文字超でも黙って切り捨てない）。改行・特殊文字は JSON/HTML 各文脈でエスケープ |
| タグ管理 | 順序・重複・空文字を保持。既存のパイプ区切り符号化（ADR 0012 `MemoryTagEncoding`）を保持し、未編集思い出のタグ形式を正規化しない |
| 操作導線 | 一覧＋詳細（マスター・ディテール）。`通常思い出を追加`、`空白保持枠を15件まで補充`、`上へ` / `下へ`（`Alt+Up` / `Alt+Down` 併設）、`通常思い出へ変換`、`空白保持枠へ置換`、`一覧から削除`（確認ダイアログ必須）。タグは追加・編集・削除・上へ・下へ |
| 6↔7 境界の並替 | `move_memory(from, to)` で表示枠（1〜6）と JSON のみ（7〜15）を横断可能とし、HTML `ul#memories-value > li` の再構成後も原本未編集区間のバイトを保持 |
| 読取専用隔離 | `memories` 区画が読取専用の場合、他区画の編集・Undo/Redo・復旧を阻害せず、思い出側のみ変更拒否・理由表示 |

### 2.2 既存 Rust 実装と不足機能ギャップ

| 層 | 実装済み（再利用対象） | 不足機能（`R4-G4a`〜`G4b` で追加予定） |
|---|---|---|
| `sheet-core` | `CharacterSheet::memories()`、`MAX_MEMORIES`、`MemoryRecord`、`MemoryField`、`MemoryPreservationReport`、`MemoryPreservationIssue`、`CharacterSheet::{memory_preservation_report, memory_html_preservation, memory_raw_object_json}`、`CharacterSheetDraft::{memory_preservation_report, check_remove_memory, check_replace_memory_with_placeholder, check_move_memory, set_memory_field, set_memory_tags, move_memory, add_normal_memory, fill_placeholder_memories, remove_memory, convert_placeholder_to_normal, replace_memory_with_placeholder, memory_count, memory_record}`、`patch_memory_json_object`、`build_patched_memory_li`、`build_preserved_memory_li`、`encode_memory_json` | `R4-G4a` 正式合格済み（`aea1764`）。非 GUI 基盤・`AUD-147` 保持判定/操作可否の単一ソース化完了 |
| `sheet-app` | `Session::{memories, memory_preservation_report, can_remove_memory, can_replace_memory_with_placeholder, can_move_memory, edit_memory_field, move_memory, set_memory_tags, add_normal_memory, fill_placeholder_memories, remove_memory, convert_placeholder_to_normal, replace_memory_with_placeholder, memory_slot_summary, memory_slot_summaries, peek_undo_memory_slot_summaries, peek_redo_memory_slot_summaries, commit_memory_edits, generate_unique_memory_id}`、`MemoryHistorySlotSummary`、`SSSE-DRAFT-2` 4 段階復旧往復・`rebuild_draft`（`session_g4a.rs`） | `R4-G4a` 正式合格済み（`aea1764`）。`R4-G4b` 追加 API は `689586c` → `e9888ba` 条件付き合格・`13e0c9b` → `ed3fbcf` 再監査（`AUD-150` クローズ、`AUD-149` 実装合格、`AUD-148` 継続） |
| `sheet-desktop` | `TabId::Memories`（`g4b_memories.rs` / `g4b_memories_view.rs` 接続済み、`TabId::VoiceAndSubIcons` 未接続維持）、`ImeEditTarget::Memory*`、`ImeCompositionSource::MainMemory*`、終了・切替・Undo/Redo/`CompareWindow` 未反映ガード（`AUD-119`〜`128` 踏襲） | **`ed3fbcf` で条件付き合格維持（`AUD-150` クローズ・`AUD-149` 実装合格・`AUD-148` 継続）。`b56bb30` で `AUD-148` 残件是正・`AUD-149` 連続 E2E 試験補強をローカル検証済み（push 後 CI・GPT 独立再監査待ち・未正式合格）** |

---

## 2.3 `SSSE-DRAFT-2` 復旧・`rebuild_draft` 4 段階契約（`AUD-135` / `AUD-139`〜`147`）

> **状態メモ**: 以下の 4 段階契約および `AUD-139`〜`147` 是正は `R4-G4a` として `sheet-core`・`sheet-app`（`session_g4a.rs`＋`session.rs`）へ実装済み。**`AUD-139`〜`145` 当初指摘（`2033859`）・`AUD-146`（`ad81c15`）・`AUD-147`（`aea1764` / コード `c92b567`）すべて正式クローズ・`AUD-135` G4a 4 段階復旧契約は完了（関連指摘解消・正式合格）、`R4-G4a` は正式合格（`aea1764`）**。

| 段階 | 思い出（`memories`、0..=15 件） | ボイス（`voiceId`）・追加アイコン（`subIcons`、0..=8 件） |
|---|---|---|
| **1. 読取（export / parse）** | `memories.count=0..=15` および `memory.{idx}.{source_index,placeholder,id,title,summary,location,intent,outcome,tags.count,tag.*}` を厳格読取。`tags.count`・各 `tag.{t_idx}` は JSON 文字列符号化（`|`・空文字・順序・重複を損なわず保持）。<br>**`source_index` 規則（`AUD-142`）**: 新形式では全件に基準位置または明示的 `null`（新規・置換・再作成）を出力。**全件一括省略の旧形式のみ互換受理**（通常 ID または未使用 placeholder で決定論的推定）し、**一部省略は拒否**。UI スロット識別子（`memory_uid`）と項目出自（`origin_uid`）を分離し、placeholder 変換・再作成時は `source_index = null`・新規 `origin_uid` を割り当てて旧項目の未知属性誤転用を防止（`AUD-139`）。<br>**思い出未知属性・HTML 属性保持（`AUD-143`/`147`）**: `source_index=null` の削除/置換復元対象は script-safe 再符号化済み `memory.{idx}.raw_object_json` を保持し（上限 `256 KiB`、超過時は保持せず `RawJsonSizeExceeded`）、`src_idx=null` または基準が `html_li_span=None`（6↔7 境界横断後）の通常思い出は `memory.{idx}.tag_encoding=pipe\|json`・`extra_attrs.count`（上限 `32`）・`extra_attr.{k}.{name,value}` を出力（生 HTML は絶対に保存・挿入せず、再出力時は全属性値を HTML 属性エスケープ）。履歴内は `Arc` 共有で重複コピーを抑制 | 任意セクションとして `voice.state=absent\|empty\|present`（`empty` 時は **`voice.empty_kind=null\|empty_string`** を出力し `null` と `""` とキー欠落を区別［`AUD-140`］、`present` 時のみ `voice.id=<json_str>`）。<br>追加アイコンは `sub_icons.present=true\|false`＋`sub_icons.count=0..=8`＋`sub_icon.{idx}.{source_index,label,data_uri}`（実装キー名は `data_uri`）。**`sub_icons.present=true`＋`sub_icons.count=0` で既存空配列 `"subIcons": []` を、`sub_icons.present=false`＋`count=0` でキー欠落（明示全削除含む）を厳密に区別（`AUD-145`）**。`sub_icons.present=true`（`count > 0`）では全件に明示的な `source_index`（基準位置または明示的 `null`）を必須とし、**省略は一部・全部とも拒否**（`AUD-142`）。`source_index=null` かつ削除済み/保存済み元の未知属性を保持する項目では script-safe 再符号化済み **`sub_icon.{idx}.raw_object_json=<json_str>`** を出力（`AUD-141`/`144`）。**既存項目（`source_index=Some`）が読込受理済みの旧仕様ラベル（空白・絵文字 11 文字等、`chars().count() <= 20`）へ履歴復元される場合のみ `sub_icon.{idx}.legacy_label_restore=true` を出力（`AUD-146`、非永続 `sub_icon_uid`・`restorable_legacy_label`・`memory_uid`・`origin_uid` は HTML/JSON/`SSSE-DRAFT-2` へ出さない）** |
| **2. 検証（validate・割当前上限検査・参照整合性）** | 既存 `AUD-86` の割当前検査を維持し、`memories.count <= 15` かつ `<= kv.len()`、`tags.count <= kv.len()`、`extra_attrs.count <= 32` かつ `<= kv.len()`、欠落・重複・不正値・範囲外・未知キー・非空 placeholder を全件原子的に拒否（検査の単純削除は禁止）。<br>**参照整合性・安全検証（`AUD-142`/`143`/`147`）**: `source_index` が基準位置を指す場合、`(is_placeholder, id)` 一致必須・`raw_object_json` 併載拒否・基準に `html_li_span` がある場合の `tag_encoding`/`extra_attrs` 併載拒否。`source_index=null` の `raw_object_json` は `256 KiB` 上限・`<`/`>`/`&` 生文字拒否・重複 JSON キー拒否・非オブジェクト拒否・`MemoryRecord` 一致必須。`extra_attrs` は属性名 `[A-Za-z][A-Za-z0-9_:-]*`（`<= 128` B）・`on*`/`srcdoc`/`href`/`src`/`action`/`formaction`/`xlink:href`/既知 `data-memory-*`/重複名拒否・値 `<= 8 KiB`。**`memory_preservation_report` が `Unpreservable`（33 件超・値 8193 B 超・名 129 B 超・危険/予約/重複 HTML 属性・JSON `262,145 B` 超・不正 JSON）と判定した基準項目は、`memory_html_preservation` が `None` を返し（黙示的切捨てなし）、`remove_memory`・`replace_memory_with_placeholder`・HTML→JSON 境界移動（間接押し出し含む）を変異前に拒否する（`AUD-147`）** | `sub_icons.count <= 8` かつ `<= kv.len()`、重複キー・不正値・`voice.state` と `voice.id`/`voice.empty_kind` 矛盾・未知キーを原子的に拒否。旧形式（`voice.*`/`sub_icons.*` 一括省略＝基準継承）と明示的な空/全削除（`memories.count=0`、`voice.state=absent`、`voice.state=empty`、`sub_icons.present=false`、`sub_icons.present=true`＋`count=0`）を明確に区別。旧 `voice.state=empty` で `voice.empty_kind` が省略された場合は基準自体が `Empty` のときのみ受理。<br>**既存復元と新規入力の区別（`AUD-144`/`146`）**: 新規・編集入力の `20 UTF-16`・空白拒否は維持。読込受理済みの既存データおよび `raw_object_json` 付き変更なし復元（`chars().count() <= 20`・script-safe・重複キーなし・有効 `mime`/`dataUri`・`label`/`data_uri` 一致検証通過）に加え、`source_index=Some`＋`legacy_label_restore=true`（`false`/不正値・`source_index=null`・21 文字以上は拒否）のみ `validate_loadable_sub_icon_label` で旧仕様ラベルを復元する（`<`/`>`/`&` を含む既存値は `sanitize_json_object_for_script` で `\u003c`/`\u003e`/`\u0026` へ安全に再符号化） |
| **3. 適用（apply・部分適用禁止・出力意味一致検査）** | 一時 `CharacterSheetDraft` 上で追加・削除・空白保持枠変換・6↔7 横断並替・5 項目・タグ（ADR 0012 パイプ区切り／JSON 配列両対応）・`add_preserved_memory` / `set_memory_html_preservation` を再構成。`AUD-147` の保持制限項目を削除しようとする不正復旧 payload は `draft.remove_memory` により適用前に拒否される。`AUD-142` として、**`draft` 変更有無にかかわらず `render_and_verify()` 後の再読込結果（未変更時は基準）が `staged_semantic`（`memories`・`voice_state`・`voice_empty_kind`・`has_sub_icons_key`・`sub_icons`）と完全一致することを確定前に検証**し、失敗時は既存状態不変 | 一時 `CharacterSheetDraft` 上で `voice_id`（`restore_empty_voice_id` で `null`/`""` 厳密復元）と `sub_icons`（`SubIconsEdit::{RemoveKey, EmptyArray, Items}` でキー欠落・空配列 `[]`・要素ありを厳密区別［`AUD-145`］、`source_index=null`＋`raw_object_json` は `add_preserved_sub_icon`、`legacy_label_restore=true` は `restore_sub_icon_label` で外側・内側未知属性と `sub_icon_uid` を保持）を適用し、`AUD-74` 同時削除整合と読取専用隔離を検証した上で確定 |
| **4. 保存後 `rebuild_draft`** | `EditSnapshot` の可変長 `memories` と新 `VerifiedBaseline` を **`origin_uid`（UI 用 `memory_uid` ではない）かつ `(is_placeholder, id)` 一致** で照合（`AUD-139`）し、削除/置換後 Undo・`6↔7` 往復・通常→空白→別 ID 再作成（旧未知属性非混入・Undo 時元未知属性復元）を `Arc` 共有メタデータで再構築（`AUD-143`） | `EditSnapshot` の `voice`（`voice_empty_kind` 含む）・`sub_icons`（`has_sub_icons_key` による `[]` 対欠落の厳密保持、script-safe `raw_object_json`・ラベル同期、`restorable_legacy_label` 維持［`AUD-146`］）と一時識別子（`sub_icon_uid`）を新 `VerifiedBaseline` に整合させて再構築（`AUD-140`/`141`/`144`〜`146`） |

**前後方互換契約（`R4-G4a` 正式合格済み、`aea1764`）**:
- **新実装が旧 `SSSE-DRAFT-2` を読む場合**: `voice.*` / `sub_icons.*` キーが一括省略なら **基準（`VerifiedBaseline`）の値を継承**し、明示的な空・全削除とは混同しない。`memory.*.source_index` が全件一括省略された旧 payload は通常 ID／未使用 placeholder で決定論的に照合する（一部省略は拒否）。`voice.state=empty` で `voice.empty_kind` が省略された旧 payload は基準自体が `Empty` のときのみ受理する。`sub_icon.{idx}.legacy_label_restore` が省略された旧 payload は新規入力検証を適用し、無断で空白/20 UTF-16 超ラベルを受理しない。
- **旧実装が新 `SSSE-DRAFT-2` を読む場合**: `memories.count` の基準件数不一致、または未知キー（`voice.*` / `sub_icons.*` / `memory.*.source_index` / `sub_icon.*.legacy_label_restore`）の検出により **部分適用せず安全に拒否**（fail-closed）される。

---

### 2.4 `R4-G4b`（Tab 5 思い出編集 GUI）詳細設計 — 画面構成・視認性・操作配置

> **条件付き合格維持（`e9888ba` → `ed3fbcf`、`AUD-150` 正式クローズ・`AUD-149` 実装合格・`AUD-148` 継続・`b56bb30` ローカル検証済み）**: 本節および §2.5・§2.6 は、`R4-G4b` 詳細設計および実装基準である（初回実装履歴 `689586c` → `13e0c9b` → `b56bb30`）。`b56bb30` は push 後 CI・GPT 独立再監査待ち。実機 QA（物理日本語 IME・OS ネイティブダイアログ・DPI 100/150/200%・3 テーマ目視・`<720px` 実機確認・差分 QA 7 項目）は `未判定`。

#### 旧 Python v2.3.0（`memory_editor_widget.py`）の課題と GPUI Kit v3 改善方針

| 観点 | 旧 Python v2.3.0 の課題 | GPUI Kit v3 設計（`gpui-kit-design-guides` 準拠） |
|---|---|---|
| 一覧ボタン密度 | 左ペイン下部に 7 ボタン（追加・補充・上へ・下へ／変換・置換・削除）を 2 行横並びで詰めており、狭幅で文字切れしやすい | 主操作行（`通常思い出を追加`・`空白枠を補充`）と順序・種別操作行（`上へ`・`下へ`・`通常へ変換`・`空白枠へ置換`）および破壊的操作（`一覧から削除`、danger variant）を明確に分離し、余白・ボタンラベル幅を確保 |
| 件数・境界の視認性 | 現在件数／上限 15 件や「1〜6 番目が HTML 表示・7〜15 番目が JSON のみ」が画面上で見えない | 左ペイン上部に件数表示（`現在 N / 15 件`）と補足（`1〜6: HTML表示 / 7〜15: JSONのみ`）を配置し、各行に `[表示枠]`・`[JSONのみ]` バッジを付与 |
| 保持制限の可視化 | 未知 HTML/JSON 上限超過の可視化なし | `Session::memory_preservation_report(pos)` が `Unpreservable` の行に `[復元制限]` バッジを付与し、詳細上部に日本語理由と制限範囲（削除・置換・6→7 移動のみ制限）を表示 |
| タグ編集 UX | 追加・編集ごとにモーダル `QInputDialog` を開き、連続編集・順序確認が分断される | タグ一覧（直接子フラット行＋空文字 `（空文字）` 表示）＋インライン `Input`＋`タグ追加`・`更新`・`削除`・`上へ`・`下へ` ボタンで構成し、モーダルを排除 |
| 色・余白・操作子 | Qt スタイルシート依存 | `cx.theme()` セマンティックトークン・rem ベース余白のみ使用（生 hex/`rgb` 禁止）。コマンドは全て `Button`、矢印カーソル、Light/Dark/HC の 3 テーマ対応 |

#### 画面構成案（2 ペイン マスター・ディテール）

```text
+--------------------------------------------------------------------------------+
| [Tab 5: 思い出]  現在 N / 15 件（1〜6: HTML表示 / 7〜15: JSONのみ）  [未反映あり] |
+---------------------------------+----------------------------------------------+
| 左ペイン（min 280px, max 360px） | 右ペイン（flex-1, min 420px, 独立スクロール） |
| ┌─────────────────────────────┐ | [読取専用理由 / 復元制限 / 空白枠案内バナー] |
| │ 1. 記憶A   [表示枠][未反映] │ |                                              |
| │ 2. 記憶B   [表示枠][復元制限]│ | タイトル   [Input (単一行)        ] 12/1000 |
| │ ...                         │ | 概要       [Textarea (focus_safe) ] 40/1000 |
| │ 6. ［空白保持枠］ [表示枠]  │ | 場所       [Textarea (focus_safe) ]  6/1000 |
| │ 7. 記憶G   [JSONのみ]       │ | 意図       [Textarea (focus_safe) ] 10/1000 |
| └─────────────────────────────┘ | 結果       [Textarea (focus_safe) ] 18/1000 |
|  (ScrollHandle 直下フラット行)  |                                              |
|                                 | タグ（順序・重複・空文字を保持）             |
| [通常思い出を追加] [空白枠補充] | [タグ入力 Input     ] [追加] [更新] [削除]   |
| [上へ] [下へ] [変換] [空白置換] | ┌──────────────────────────────────────────┐ |
| [一覧から削除] (確認ダイアログ) | │ 1. t1   2. （空文字）   3. t1            │ |
|                                 | └──────────────────────────────────────────┘ |
|                                 | [タグを上へ] [タグを下へ]                    |
|                                 |                      [未反映を破棄] [反映]   |
+---------------------------------+----------------------------------------------+
```

- **スクロール領域（`AUD-118` 準拠）**: 左一覧（`memory_list_scroll`）、右詳細フォーム、タグ一覧（`memory_tag_scroll`）を独立させ、各 `track_scroll()` 直下に `.flex_shrink_0()` の行を直接配置する。`ElementId` は一覧インデックスではなく非永続 `memory_uid` を用いる。
- **狭幅・長文・フォーカス**: **暫定ブレークポイント `<720px`（chrome・パディング・スクロールバーを除いた実利用可能コンテンツ幅で判定）**では縦積みフォールバックとし、100% / 150% / 200% DPI 実機条件で折り返し・切れ・重なりがないことを検証する。`タイトル`（`Input`）・`概要/場所/意図/結果`（`focus_safe_textarea`）に等幅数字カウンタ（`0 / 1000` **推奨目安**。保存阻止のハード上限ではなく、超過時は警告色表示のみで入力・下書き・保存・再読込・復旧のいずれでも黙って切り捨てない）を付ける。`Tab`/`Shift+Tab` は「一覧 → 一覧操作 → 5 項目 → タグ入力/操作/一覧 → 反映/破棄」の順に巡回する。
- **操作可否と間接押し出し事前案内（共有判定）**: 無効化・ツールチップは独自条件を持たず、`Session::{memory_preservation_report, can_remove_memory, can_replace_memory_with_placeholder, can_move_memory}` を単一ソースとして利用する。ある操作（例: 枠 7 を先頭へ移動）が枠 6（1 始まり）の復元制限項目を間接的に枠 7（JSON のみ）へ押し出す場合は、ボタン無効化に加えて理由と対象枠を操作前に明示案内する。
- **削除・置換確認コピー**: オブジェクトと動詞を明示する（例: `「{title}」を一覧から削除しますか？` / ボタン `削除`・`キャンセル`）。`Esc` で最前面ダイアログを閉じ、トリガーボタンへフォーカスを戻す。

### 2.5 `R4-G4b` 状態管理設計（`g4b_memories.rs` / `g4b_memories_view.rs`）

- **`(memory_uid, origin_uid, committed_record_snapshot)` 結び付けの未反映バッファ**: GUI 側 `MemoryTabState` は `uncommitted_drafts: BTreeMap<u64, BoundMemoryDetailDraft>` として、非永続 `memory_uid` キーに **`origin_uid`（出自追跡・`AUD-139`）および編集開始/同期時点の確定済み `committed_record_snapshot`** を必ず紐付けて 5 項目＋タグ配列の未反映値を保持する。いずれの内部識別子も HTML・JSON・`SSSE-DRAFT-2` へ絶対に出力しない。Undo/Redo・比較別窓・他操作で同一 `memory_uid` の `origin_uid` や種別（通常↔空白保持枠）または確定内容が変化した場合は、古い未反映値を黙って別項目へ適用・破棄せず操作を保留し、明示確認（反映／破棄／取消）を求める。
- **選択変更・並替・削除・他タブ編集・比較別窓同期での入力保持（`AUD-119` 踏襲）**: `SessionGeneration` 変化のみで全バッファを消去しない。反映時は対象 `memory_uid` のみ削除し、他思い出の未反映入力を保持する。未反映入力がある思い出の削除・空白枠置換・変換は明示的に確認／保留する。
- **IME 変換保護（`AUD-123` 踏襲）**: `Input`/`Textarea` のマウント可否は構造的編集可否のみで決定し、変換中の再描画で入力欄を絶対に外さない。`is_composing()` 中はタブ切替・ファイル切替・終了・削除・並替・Undo/Redo・変換確定 `Enter` による誤反映を抑止する。
- **Undo/Redo 後の選択位置とフォーカス**: Undo/Redo 前後の `memory_uid` を照合し、同じ思い出が残存していれば選択を維持する。削除等で消えた場合は `min(old_row, new_len - 1)`（0 件時は `None`）へ丸め、フォーカスを一覧コンテナへ戻す（IME 変換中の強制フォーカス移動は行わない）。
- **終了・切替・出力ガード（`AUD-120` 踏襲）**: `has_uncommitted_gui_drafts()` を `Tab 5` 未反映バッファにも拡張し、`Session::dirty()` と明確に区別して未反映時の終了・別シート読込・タブ離脱・保存（または確認）を保護する。
- **`AUD-147` 復元制限項目の扱い（単一ソース共有）**: UI のボタン活性・無効判定・理由表示はコアの変異ガードと同じ `Session::{memory_preservation_report, can_remove_memory, can_replace_memory_with_placeholder, can_move_memory}` を直接参照し、`Unpreservable { issues }` 対象では `一覧から削除`・`空白保持枠へ置換`・HTML 枠（1〜6）から JSON のみ枠（7〜15）へ押し出す移動（**直接・間接押し出しとも**）を無効化し、理由（`issues` 要約）を日本語ツールチップ・詳細バナー・事前案内へ常時表示する。無関係な思い出や他タブ、同一 `0..6` 内および JSON のみ `6..` 内の並替は制限しない。重複予約属性（`data-memory-title` 同値重複等）で保存時にレンダリング失敗した場合は未保存編集を保持したまま失敗理由を表示する。
- **`AUD-146` / `AUD-147` の影響範囲**: `AUD-146` は主に `R4-G4c`（Tab 6 追加アイコン GUI）の既存旧仕様ラベル表示・Undo/復旧に影響し（編集開始時の新規入力検証は 20 UTF-16・非空白を維持）、`AUD-147` は `R4-G4b`（Tab 5 思い出 GUI）の行バッジ・ボタン制御・理由表示へ直接影響する。

### 2.6 `R4-G4b` 試験設計（自動試験・ローカル実窓試験・開発者実機試験の責務分離）

| 検証項目 | CI 自動試験（headless / `sheet-core`・`sheet-app`・状態モデル） | ローカル Windows 実窓試験（`--ignored`） | 開発者実機確認（手動 QA） | 合格基準 |
|---|---|---|---|---|
| 件数境界（0 / 1 / 6 / 7 / 15 件・16 件目拒否） | 状態モデル・`Session` で全境界・拒否時不変性を検証 | 0→15 件スクロール・16 件目ボタン無効化とツールチップ確認 | 一覧視認性・件数表示確認 | 全境界一致・拒否時 `generation`/`dirty` 不変 |
| 空白保持枠の変換・置換・追加・削除・並替 | `memory_uid` 追従・確認フロー・`Alt+Up`/`Down`・6↔7 境界検証 | 実ボタン・実キー（`Alt+Up`/`Down`・`Delete`・`Esc`）操作確認 | 確認ダイアログの誤操作防止確認 | 意図しない破棄 0 件・原本バイト保持 |
| 同一位置再作成（`origin_uid` 分離） | `AUD-139` 回帰＋未反映バッファの非混入検証 | 再作成後の詳細表示・Undo/Redo 同期確認 | — | 旧未知属性混入 0 件・表示一致 |
| タグ（順序・重複・空文字・特殊文字 `<>&"|`） | 追加・更新・削除・上下並替・ADR 0012 パイプ保持検証 | インライン入力の連続操作・空文字 `（空文字）` 表示確認 | 特殊文字の見え方確認 | 順序/重複/空文字完全保持・生 HTML 混入 0 |
| 長文入力（1,000 文字目安超・複数行・スクロール） | 1,000 文字を保存阻止上限とせず、カウンタ表示・無切り捨て保存/再読込/復旧往復を検証 | 詳細ペインと一覧の独立スクロール追従確認 | 折り返し・カーソル視認性確認 | 入力欠落 0・スクロール競合なし |
| IME 変換保護 | `is_composing()` 中の操作抑止・状態不変検証 | 入力欄アンマウントなし（`AUD-123` 準拠）・誤確定抑止 | **物理日本語 IME（変換/確定/取消）** | 変換中消失・誤反映 0 |
| キーボードのみ操作 | キー割当・フォーカススコープ登録検査 | `Tab`/`Shift+Tab`/`Up`/`Down`/`Alt+Up`/`Alt+Down`/`Esc` 通貫 | 操作迷い・フォーカス枠視認性 | マウスなしで主要操作完了 |
| DPI（100% / 150% / 200%）・暫定 `720px` 幅・テーマ（Light / Dark / HC） | 3 テーマのトークン適用・生 hex 未使用・実利用可能コンテンツ幅 `<720px` 暫定閾値での縦積み判定検査 | 規定サイズ・狭幅描画の境界・クリップ確認 | **実機 100/150/200%・3 テーマ目視** | 文字切れ・コントラスト不足 0 |
| 未保存・未反映入力保護 | `(memory_uid, origin_uid, committed_record_snapshot)` 結び付け・`has_uncommitted_gui_drafts()`・終了/切替/出力ガード | `×`/`Alt+F4`・ファイル切替・他タブ切替のキャンセル保持 | — | 暗黙破棄・別項目誤適用 0 件 |
| 読取専用・`AUD-147` 制限項目（共有判定・間接押し出し事前案内） | 読取専用隔離＋制限種別（33 件/8193 B/129 B/256 KiB 超/ライブ超過/危険/重複）の `can_*` 単一ソース制御・間接押し出し事前案内モデル | `[復元制限]` 表示・間接押し出し理由事前案内・無効理由・無関係操作可能の確認 | 案内文言の分かりやすさ | 黙示欠落 0・他区画操作阻害 0 |
| 既存タブとの連続操作 | Tab 1〜5 連続編集・保存・再読込・`SSSE-DRAFT-2` 往復 | タブ切替時の未反映保持・フォーカス復帰確認 | 実運用通し手順 | 既存全必須回帰維持 |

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
| `sheet-core` | `VoiceState`、`VoiceEmptyKind`、`CharacterSheet::{voice_state, voice_empty_kind, sub_icons, sub_icon_raw_object_json, has_sub_icons_key}`、`CharacterSheetDraft::{set_voice_id, clear_voice_id, restore_empty_voice_id, set_sub_icons, add_sub_icon, add_preserved_sub_icon, edit_sub_icon_label, reorder_sub_icons, remove_sub_icon}`、`parse_voice_catalog_csv`（1 MiB/8 列）、`VoiceCatalog::search`、`validate_additional_icon_label`（20 UTF-16）、`validate_raw_sub_icon_object_json`、`patch_sub_icon_label_in_object`、`AUD-74`/`AUD-75`/`AUD-140`/`AUD-141` 回帰済み（未使用の `encode_sub_icons_json` は除去） | 既存 API で主要操作を網羅。必要に応じ `sub_icons` 読込後のサムネイルデコード補助（既存の `image_pipeline` 展開前上限検査を再利用）を確認 |
| `sheet-app` | なし（`Session` には `voice_state` / `sub_icons` のアクセサ・編集コマンドが未接続） | `Session::{voice_state, sub_icons, set_voice_id, clear_voice_id, set_sub_icons, edit_sub_icon_label, reorder_sub_icons, remove_sub_icon}`、`EditSnapshot` への `voice`/`sub_icons` 状態統合、`rebuild_draft` 復元、`SSSE-DRAFT-2` 復旧控え拡張（後方互換維持・読取不能/上限検証）、`AUD-74` の `Session` 経由同時削除回帰 |
| `sheet-desktop` | `TabId::VoiceAndSubIcons` 骨格、3 テーマ・IME 保護・未反映ガード基盤 | `g4c_voice_icons.rs` / `g4c_voice_icons_view.rs`: ボイス現在表示・解除/取消・カタログ読込時のみ有効な検索ダイアログ（`AUD-118` 準拠フラット一覧＋3 フィルタ＋キーボード選択）、追加アイコン一覧・サムネイル・用途入力（20 UTF-16 カウンタ・インライン警告）・並替・削除・未保存復元、IME 保護 |

### 3.4 `R4-G4c`（Tab 6 ボイス・追加アイコン GUI）詳細設計・画面構成案（採用・補強確定／製品実装未承認）

> **承認境界**: 本節〜§3.6 は `R4-G4c` の **確定詳細設計・既存資産調査のみ** である（`ed3fbcf` 独立再監査で基本方針採用、本改訂で §8.1〜§8.5 の補強を反映）。**製品コードの実装は未承認・未着手**（`R4-G4b` 再監査完了および開発者の個別着手承認後のみ開始）。`ImageCropDialog`・新規 WebP 符号化・ファイル選択ダイアログは `D-G4-3` により **`R4-G5`** へ分離維持する。

#### Python v2.3.0 参照実装（`voice_and_icons_view.py` / `voice_selection_dialog.py` / `additional_icons_editor.py`）との対応

| 要素 | Python v2.3.0 参照仕様 | GPUI Kit v3 確定詳細設計（`g4c_voice_icons.rs` / `g4c_voice_icons_view.rs`） |
|---|---|---|
| 全体構成 | 縦スクロール 2 セクション（上: ボイスパネル、下: 追加アイコンエディタ、`QScrollArea`） | 同じく **上下 2 セクション縦配置**（外側 `voice-icons-tab-scroll`、`ThemePalette` セマンティックトークン＋rem 余白のみ、生 hex/`rgb` 禁止、Light/Dark/HC 3 テーマ対応、暫定 `<720px` 折り返し） |
| ボイス現在表示 | `preset.ja`＋`性別・年齢・雰囲気`・`tone`・`識別名 {id}`（カタログ外 ID は保持案内、未設定は `ボイスは設定されていません。`、読取専用は `保存されているボイスを確認できません。`） | 同一の日本語文言・PlainText 安全表示（HTML 解釈なし）。`VoiceState::{Absent, Empty(VoiceEmptyKind), Present(id)}` を厳密区別して表示（`AUD-140` 継承） |
| ボイス操作ボタン | `ボイスを選ぶ`（カタログ未導入時は無効＋理由表示）、`ボイス設定を解除`（未保存解除時は `解除を取り消す`、未保存新規選択時は `選択を取り消す`） | 同一の文言切替と活性制御。`voice_clear_requested` 等は `Session::clear_voice_id` / `restore_empty_voice_id` / `set_voice_id` に接続し、カタログ未導入時も既存 `voiceId` の保持・解除を可能とする |
| ボイス検索オーバーレイ（第一選択） | `VoiceSelectionDialog`: 検索欄（`ja`/`en`/`zh`/`tone`/`id` 部分一致）、3 フィルタ（`性別`・`年齢`・`雰囲気`、`すべて` 含む）、結果件数、4 列一覧、選択詳細、`このボイスに設定` / `キャンセル` | **タブ内モーダル風検索オーバーレイ** を第一選択とする（下記 12 要件必須）。`VoiceCatalog::search` を再利用し、`track_scroll()` 直下 `.flex_shrink_0()` フラット行（`AUD-118` 準拠）。`Up`/`Down`/`Enter`/`Esc` を `VoiceCatalog` スコープへ限定し、IME 変換中確定 `Enter` を抑止（`AUD-116` 継承） |
| 追加アイコン一覧・件数 | `登録済み {N} / 8件`（上限到達時 `（上限に達しました）`）、`画像を追加`、0 件時メッセージ＋条件付き `削除を取り消す`、最大 8 件のサムネイル付き一覧（`44×44`、空用途は `用途の記入なし`） | 一覧サムネイルは **`44–56` 論理 px**。既存の `sheet-core::image_check` 展開前上限検査＋安全なデコード経路（§3.5）でサムネイル生成（読取専用時・不正データ時は代替枠＋警告表示でクラッシュさせない）。**`画像を追加` / `画像を差し替える` ボタンは `D-G4-3` により `R4-G5` 接続まで明示的に無効化＋「画像追加・差替・切抜・新規 WebP 符号化は R4-G5 で接続予定」の理由案内を表示** |
| 追加アイコン詳細 | プレビュー（旧 `80×80`）、`用途` 単一行入力（上限超の既存値も入力欄から消さず訂正可能）、`用途 {len} / 20文字分`（UTF-16 単位・絵文字 2 単位）、重複用途・空白・20 単位超のインライン警告、`画像を差し替える` / `上へ移動` / `下へ移動` / `削除`（未保存新規のみ `追加を取り消す`、最終保存済み削除は確認＋`削除を取り消す`） | 詳細プレビューを旧 `80×80` から **`128–192` 論理 px** へ拡大（狭幅時は入力欄・ボタンが画面外へ押し出されないよう縮小し、スクロール/折り返しで操作維持）。**`AUD-146` 互換**: 既存旧仕様ラベル（空/空白/11 絵文字/`emoji10+a` 等）はそのまま表示・保持し、**編集後の新規入力確定のみ `20 UTF-16`・非空白を厳格検証**（編集途中も入力を消さず訂正可能とする）。`AUD-141`/`144`/`145`（外側/内側未知属性・script-safe・`subIcons: []` 対キー欠落）を `Session` 経由で完全維持 |
| 同時削除整合（`AUD-74`） | `voiceId` と最後の `subIcons` の同時削除後に JSON カンマ不整合を起こさない | Tab 6 の UI 経路でも `Session` を通して同時削除→Undo/Redo→保存→再読込の整合を検証 |

#### ボイス検索オーバーレイ（タブ内モーダル風・第一選択）12 必須要件

1. **背面操作ガード**: オーバーレイ表示中は背面のボイス解除・追加アイコン編集・タブ切替・閉窓/保存を抑止（`AUD-150` 同様のモーダル中ガード）。
2. **検索欄**: `ja`/`en`/`zh`/`tone`/`id` 部分一致検索。
3. **3 フィルタ**: `性別`・`年齢`・`雰囲気`（各 `すべて` を含む独立絞り込み）。
4. **結果件数**: 絞り込み後の該当件数を常時表示（0 件時メッセージ含む）。
5. **フラット候補一覧**: `track_scroll()` 直下 `.flex_shrink_0()` のフラット行（`AUD-118` 準拠）。
6. **選択詳細表示**: 選択中候補の名前・属性・`tone`・識別名を表示。
7. **検索・絞り込み中の選択維持**: 条件変更後も選択候補が結果に残っていれば維持し、消えた場合のみ先頭候補へ整合（非表示旧候補の誤確定を防止）。
8. **確定前の `Session` 非変更**: `このボイスに設定` 確定まで `Session`・`dirty`・`generation`・Undo 履歴を一切変更しない。
9. **`Esc` キャンセル時の `voiceId` 保持**: `Esc` または `キャンセル` でオーバーレイを閉じた際、既存の `voiceId`（`Absent`/`Empty`/`Present` すべて）を完全に保持する。
10. **IME 確定 `Enter` ガード**: 検索欄の IME 変換中および確定直後の `Enter` による誤確定を抑止（`AUD-115`/`116` 継承）。
11. **キーボード完結操作**: マウスなしで検索欄・3 フィルタ・候補一覧（`Up`/`Down`）・確定・キャンセル・閉鎖（`Esc`）を完遂可能（`.tab_stop(true)` 徹底）。
12. **閉鎖時フォーカス復帰・約 100 件スクロール追従・DPI/狭幅**: 閉鎖後はトリガーボタン（`ボイスを選ぶ`）へフォーカス復帰。約 100 件規模の一覧でも `scroll_to_item` 実描画境界追従を保証し、100% / 150% / 200% DPI および狭幅（暫定 `<720px`）で操作切れ・重なりを起こさない。

#### 境界（`D-G4-3` / `U05`）
- **`D-G4-3`（G4c 対 G5 境界）**: 画像ファイル選択ダイアログ、新規画像デコード・EXIF 回転・正方形切抜（`ImageCropDialog`）、新規 WebP 符号化、`subIcons` 追加・画像差替は **`R4-G5`** の範囲とし、G4c ではボタンを明示的に無効化＋理由表示する。
- **`U05`（非公開データ境界）**: 開発・テスト・CI・手動 QA では **合成ボイス CSV（8 列・`1 MiB` 上限検査済み）および合成画像のみ** を使用する。実ボイス CSV・音声ファイル・実画像・個人パスを一切含めない。**外部ボイス音声再生・外部 API 呼び出しは実装しない。**

### 3.5 `R4-G4c` 状態管理・安全契約・画像安全性/性能設計（`g4c_voice_icons.rs`）

- **UID 紐付け・未反映保護（`AUD-119`/`120`/`148`/`150` 継承）**: 追加アイコン用途の未反映入力は非永続 `sub_icon_uid`（HTML/JSON/`SSSE-DRAFT-2` へ非出力）へ紐付け、`SessionGeneration` 変化のみで全消去しない。タブ切替・並替・閉窓/別シート読込・Undo/Redo（主窓/`CompareWindow` 双方）で未反映入力を保護し、確認フロー中はスナップショット再検証＋競合操作ガードを適用する。
- **キーボード操作・フォーカストラック（`AUD-149` 継承）**: `VoiceCatalog`・`SubIconsList` の `FocusHandle` は生成時に `.tab_stop(true)` を設定し（0 件時は空一覧を Tab 巡回から除外）、`Up`/`Down`/`Delete`/`Esc` を各 `key_context` に厳格限定する。`Tab`/`Shift+Tab` でボイス操作 → 追加アイコン一覧 → 用途入力 → 操作ボタンへマウスなしで到達可能とする。
- **IME 変換保護（`AUD-123` 継承）**: ボイス検索入力・追加アイコン用途入力は構造的編集可否のみでマウント維持し、`is_composing()` 中は確定 `Enter`・並替・削除・Undo/Redo・閉窓を抑止する。
- **画像安全性・性能・キャッシュ設計（既存クレート再利用・新規依存ゼロ）**:
  - **既存実装根拠**: `sheet-core/src/image_check.rs` の展開前検査（`MAX_IMAGE_ENCODED_BYTES = 64 MiB`、`MAX_IMAGE_DIMENSION = 16_384`、`MAX_IMAGE_PIXELS = 64_000_000`、`MAX_IMAGE_ESTIMATED_PEAK_BYTES = 256 MiB`、`MAX_ADDITIONAL_ICONS = 8`、`ICON_WEBP_DATA_URI_PREFIX = "data:image/webp;base64,"`、`validate_image_before_decode`）および `sheet-desktop/src/background.rs` で既に使用している `image` クレート＋`Arc<gpui_kit::Image>` をそのまま再利用する（**新規 Cargo 依存ゼロ・過剰な抽象化レイヤーなし**）。
  - **サイズ・画素・メモリ上限**: サムネイルデコード前に Base64 文字列長・デコード後バイト数・`validate_image_before_decode`（寸法・総画素・段階別ピークメモリ）を検査し、上限超過データは展開せず即座に拒否する。
  - **破損画像フォールバックと障害隔離**: 不正 Base64・非 WebP・破損バイナリ・展開失敗時は安全なエラー状態＋代替プレースホルダーを表示し、アプリ停止・クラッシュを起こさない。他の正常な追加アイコン、ボイス設定、Tab 1〜5 の閲覧・編集・保存には一切波及させない。
  - **再描画ごとの Base64 デコード禁止**: `render()` 内で Base64 デコードや画像展開を絶対に行わない。
  - **有界サムネイルキャッシュと破棄**: キーは `(sub_icon_uid, data_uri_hash)`、エントリ上限は `MAX_ADDITIONAL_ICONS = 8` 件、デコード済み RGBA 合計バイト上限は `16 MiB` 以下（超過時は古い項目を退避）。シート切替・閉窓・アイコン削除時にキャッシュを確実に破棄する。
  - **非同期展開時の陳腐化結果拒否**: 非同期デコードを採用する場合は世代トークン／`(sub_icon_uid, data_uri_hash)` を照合し、切替後・削除後・シート変更後に到着した古いデコード結果を破棄する。
  - **原本データ保持**: 閲覧・用途ラベル編集・並替で元の Data URI 文字列および外側/内側未知 JSON 属性を再符号化せずバイト単位で保持する。
- **非公開ボイス CSV（`U05`）・合成データ境界**: 製品コードに実 CSV パス・実ボイス名・非公開データを一切埋め込まない。自動試験・手動 QA は 8 列・1 MiB 上限検査済み **合成ボイス CSV**・合成画像のみを使用する。
- **読取専用隔離**: `voiceId` 区画のみ読取専用／`subIcons` 区画のみ読取専用の各ケースで、もう一方のセクションおよび Tab 1〜5 の編集・Undo/Redo・復旧を阻害しない。

### 3.6 `R4-G4c` 試験設計（`R4-G4a` 既存基盤再利用＋`T-G4-04`〜`11` 接続）

| 試験区分 | 検証対象 | 合格基準 |
|---|---|---|
| 状態モデル単体試験（CI 自動） | `VoiceState` 4 種表示・未導入カタログ・未知 `voiceId` 保持・取消文言、合成 CSV 検索（`ja`/`en`/`zh`/`tone`/`id`・3 フィルタ）、オーバーレイ背面操作ガード・確定前 `Session` 非変更・`Esc` キャンセル・絞り込み時の選択維持、追加アイコン 0〜8 件・`AUD-146` 旧仕様ラベル表示/新規検証・`AUD-145` 空配列対欠落・`sub_icon_uid` 未反映保護・確認スナップショットガード、サムネイルキャッシュ上限（8 件/`16 MiB`）・ヒット・切替/削除破棄・破損/超過フォールバック隔離・非同期陳腐化結果拒否 | 拒否時に `Session`/`generation`/`dirty` 不変、未反映入力消失 0、再描画毎デコード 0、破損画像が他項目へ波及しない |
| `Session` 結合・復旧試験（CI 自動） | Tab 6 GUI 操作経路での `AUD-74` 同時削除・Undo/Redo・`SSSE-DRAFT-2` 往復・保存後再読込・`voiceId`/`subIcons` 個別読取専用隔離・元 Data URI / 外側・内側未知属性バイト保持 | 未知外側/内側属性・バイト保持・意味値一致 |
| ローカル Windows 実窓試験（`SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1`） | マウスなし `Tab`/`Shift+Tab`、ボイス検索オーバーレイ（約 100 件フラット `ScrollHandle` 実描画境界［`AUD-118` 準拠］・`Up`/`Down`/`Enter`/`Esc`・背面ガード・IME 確定抑止・閉鎖時トリガー復帰）、追加アイコン一覧（`44–56px`）・詳細プレビュー（`128–192px` 狭幅縮小確認）・破損画像代替枠・用途入力常時マウント（`AUD-123`）・`R4-G5` 無効ボタン理由案内・確認キャンセルフォーカス復帰 | 全実窓検証合格（CI スキップ時は `CI_SKIPPED_REAL_WINDOW` 明示） |
| 開発者実機 QA（手動） | 物理日本語 IME・実機 DPI 100/150/200%・3 テーマ目視・`<720px` 折り返し・詳細プレビュー視認性・合成ボイス CSV 検索使い勝手 | `未判定` から実機結果のみ記録 |
| 非公開境界（`T-G4-11`） | 公開ビルド/CI/Git 追跡対象に非公開ボイス CSV・実画像・音声・外部 API 呼出し・個人パスが混入していないこと | 混入 0 件 |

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

1. **`R4-G4a`（正式合格済み、`aea1764` / コード `c92b567`）**: 非 GUI 編集基盤のみ
   - `sheet-core`: `add_placeholder_memory` / `fill_placeholder_memories` / `add_sub_icon` / `add_preserved_memory` / `set_memory_html_preservation` / `add_preserved_sub_icon` / `restore_empty_voice_id` / `restore_empty_sub_icons_array` / `restore_sub_icon_label` / `validate_loadable_sub_icon_label` / `VoiceEmptyKind` / `MemoryHtmlPreservation` / `MemoryPreservationReport` / `MemoryPreservationIssue` / `CharacterSheetDraft::{memory_preservation_report, check_remove_memory, check_replace_memory_with_placeholder, check_move_memory}`（`memory_html_preservation_issues` 廃止）/ `sanitize_json_object_for_script` / `validate_raw_memory_object_json` / `validate_memory_html_preservation` / `validate_raw_sub_icon_object_json`（`AUD-112` 不変性維持、`AUD-147` 単一ソース化）と単体試験 `g4a_01`。
   - `sheet-app`: `session_g4a.rs`＋`session.rs` 配線（思い出/ボイス/追加アイコン全コマンド、`memory_preservation_report`/`can_remove_memory`/`can_replace_memory_with_placeholder`/`can_move_memory` のライブ Draft 委譲、`rebuild_memories_draft`/`apply_recovery_payload` の `raw_object_json` 256 KiB フィルタ統一、非永続 `memory_uid`/`origin_uid`/`sub_icon_uid`/`restorable_legacy_label`、`Arc` 共有メタデータ、4 段階 `SSSE-DRAFT-2`、`rebuild_draft`、`AUD-74`/`75` 同時削除・未知キー保持・読取専用隔離）、必須試験 `R4-G4A` **15 件**（`g4a_01`〜`05`＋`aud_139`〜`147`＋`aud_147_oversize_json_boundary_move_and_shared_eligibility`）登録・自己試験 **109/109**。
   - 完了確認: `aea1764` CI（#87/#88/#134 全成功、通常 CI の Windows Release PE 検査は未実行）・GPT 独立再監査合格（必須 **160/160**＋doctest **3/3**＝**163/163**、欠落否定 **30/30**、独立 Python 境界移動モデル検証 **1240/1240** 一致［Rust 製品実行試験とは別］）。`AUD-147` 正式クローズ、`AUD-135` G4a 4 段階復旧契約完了・正式合格。
2. **`R4-G4b`（`e9888ba` → `ed3fbcf` 条件付き合格維持、`b56bb30` ローカル検証済み・push 後 CI/GPT 独立再監査待ち）**: Tab 5（思い出）GUI 接続・`(memory_uid, origin_uid, committed_record_snapshot)` 未反映保護（`AUD-148` 残件の未確定タグ入力削除拒否まで `b56bb30` で是正）・`AUD-147` 共有判定/間接押し出し事前案内・`AUD-149` マウスなし Tab 巡回/連続 E2E キーボード（`ed3fbcf` 実装是正合格・開発者差分実機確認待ち）・`AUD-150` 確認スナップショットガード（`ed3fbcf` 正式クローズ）・`1000` 文字目安・`R4-G4B` 必須 **14 件**（`--self-test` **125/125**・`REAL_WINDOW_GATED_TESTS=19`・欠落否定 **2/2**）・ローカル Windows 実窓 **19/19**＋`aud_90`（通常 CI は `real_window_mode=skipped_in_ci`）。差分開発者 QA 一式を `gitignored` `work/r4-g4b-aud148-final-review/` に配置済み（物理日本語 IME・OS ダイアログ・実機 DPI/3 テーマ/`<720px`・差分 7 項目は `未判定`）。初回履歴 `689586c`（必須 9 件・実窓 17/17）・`13e0c9b`（必須 12 件・実窓 18/18）。
3. **`R4-G4c`（詳細設計採用・補強確定／製品実装未承認）**: Tab 6（ボイス・追加アイコン）GUI 接続・タブ内モーダル風合成ボイス検索オーバーレイ・一覧 `44–56px`/詳細 `128–192px` プレビュー・有界サムネイルキャッシュ/破損フォールバック（新規依存ゼロ）・IME 保護・実窓試験（§3.4〜§3.6）。
4. **`R4-G4d`**: Tab 1〜6 横断統合・Windows 原生保存 対 portable メモリ経路パリティ・実窓回帰・手動試験チェックリスト整備。

---

## 6. 試験マトリクス（`T-G4-01`〜`T-G4-12`・`G4a` 正式合格 / `G4b` 条件付き合格維持・`b56bb30` ローカル検証済み）

| 試験 ID | 区分 | 検証内容 | 対象層 | 状態 |
|---|---|---|---|---|
| `T-G4-01` | 思い出 正常系 | 5 項目編集・タグ追加/編集/削除/並替・通常追加・15 件空白補充・変換・空白置換・削除・同位置再作成（`AUD-139`） | `sheet-core` / `sheet-app` / `sheet-desktop` | `G4a` 非 GUI 分正式合格（`aea1764`: `g4a_01`/`g4a_02`/`aud_139`）。`G4b` GUI 分 `ed3fbcf` 条件付き合格維持＋`b56bb30` ローカル合格（`g4b_01`/`g4b_04`/`g4b_06`/`aud_148_*`、push 後 CI・GPT 独立再監査待ち。実機目視 `未判定`） |
| `T-G4-02` | 思い出 6↔7 境界 | 位置 6↔7 横断並替、HTML `ul#memories-value > li` 6 枠整合、7〜15 JSON のみ保持、未編集バイト不変 | `sheet-core` / `sheet-app` / `sheet-desktop` | `G4a` 正式合格（`aea1764`: `g4a_02`/`g4a_04`/`g4a_05`/`aud_139`）。`G4b` GUI 分 `ed3fbcf` 条件付き合格維持＋`b56bb30` ローカル合格（`g4b_01`/`g4b_02`/`g4b_06`） |
| `T-G4-03` | 思い出 異常系・上限 | 16 件目追加拒否、重複 ID 拒否、空白枠直接編集拒否、1,000 文字超・特殊文字 `<>&"'`・パイプタグ保持（ADR 0012） | `sheet-core` / `sheet-app` / `sheet-desktop` | `G4a` 正式合格（`aea1764`: `g4a_01`/`g4a_02`）。`G4b` GUI 分 `ed3fbcf` 条件付き合格維持＋`b56bb30` ローカル合格（`g4b_01`/`g4b_04`/`g4b_06`。実機折り返し/目視 `未判定`） |
| `T-G4-04` | ボイス 正常/未導入 | 合成 CSV 検索（部分一致＋性別/年齢/雰囲気）、選択/解除/取消、`null`/`""`/キーなし/設定の区別復元（`AUD-140`）、カタログ未導入時の無効化と既存 `voiceId` 保持、未知 ID 保持 | `sheet-core` / `sheet-app` / `sheet-desktop` | `G4a` 非 GUI 分（未知 ID 保持・設定/解除・`null`/`""`/欠落区別）正式合格（`aea1764`: `g4a_03`/`aud_140`）。検索オーバーレイ GUI（`G4c` §3.4〜§3.6 確定設計）製品実装未承認/未着手 |
| `T-G4-05` | 追加アイコン 正常/上限 | 0..=8 件表示・ラベル編集・並替・削除・未保存復元、9 件目拒否、20 UTF-16 境界（絵文字 2 単位）、空白のみ拒否、未知外側/内側キー保持（`AUD-75`/`AUD-141`） | `sheet-core` / `sheet-app` / `sheet-desktop` | `G4a` 非 GUI 分正式合格（`aea1764`: `g4a_01`/`g4a_03`/`aud_141`、`set_sub_icons(vec![])` 含む）。サムネイル GUI（`G4c` §3.4〜§3.6 確定設計）製品実装未承認/未着手 |
| `T-G4-06` | 同時削除整合（`AUD-74`） | `Session` 経由で `voiceId` と最後の `subIcons` を同時削除・Undo/Redo・保存後再読込・未編集バイト一致 | `sheet-app` | `G4a` 正式合格（`aea1764`: `g4a_03`/`g4a_05`） |
| `T-G4-07` | 読取専用隔離 | 思い出のみ／ボイスのみ／追加アイコンのみ読取専用時に他区画編集・復旧を妨げない | `sheet-app` / `sheet-desktop` | `G4a` 非 GUI 分正式合格（`aea1764`: `g4a_01`/`g4a_05`）。`G4b` 思い出 GUI 読取専用隔離 `ed3fbcf` 条件付き合格維持＋`b56bb30` ローカル合格（`g4b_05`/`g4b_07`）。`G4c` ボイス/追加アイコン GUI 未着手 |
| `T-G4-08` | Undo/Redo・`SSSE-DRAFT-2` 復旧・`rebuild_draft`（`AUD-135`/`139`〜`147`） | **思い出**: `0→15→0`、`6↔7` 横断、16 件拒否、空白保持枠、通常→空白→別 ID 再作成の `origin_uid` 識別と旧未知属性隔離（`AUD-139`・`f7bb7b4` 合格）、削除/置換/6↔7 横断/元ファイル欠落後の未知 JSON 属性・未知 HTML 属性・ADR 0012 パイプタグ符号化復元とセキュリティ拒否（`AUD-143`・`2033859` 合格）、31/32/33 属性・8191/8192/8193 B 値・127/128/129 B 名・`262,143/262,144/262,145 B` JSON・危険/重複属性の境界検出と破壊的編集・6↔7 移動（直接・間接押し出し含む）の拒否、および **ライブ編集超過/Undo 復帰・`SSSE-DRAFT-2` 境界移動拒否・`can_*` 単一ソース共有判定（`AUD-147`・`aea1764` 正式クローズ）**。<br>**ボイス・追加アイコン**: `null`/`""`/キー欠落/有効 ID の区別往復（`AUD-140`・`f7bb7b4` 合格）、0〜8 件と 9 件拒否、外側/内側未知属性保持・ラベル同期（`AUD-141`・`f7bb7b4` 合格）、`&`/`<`/`>` 含む既存値・JSON エスケープ・空白/11 絵文字既存ラベルの script-safe 復元と新規入力厳格維持（`AUD-144`・`2033859` 合格）、キー欠落 対 空配列 `[]` 対 1 件以上の区別往復と明示全削除分離（`AUD-145`・`2033859` 合格）、既存旧仕様ラベル（空/空白/11 絵文字/`emoji10+a`/`喜び&驚き`/通常）のラベル変更→保存→Undo→復旧→再保存→Redo・同名同画像並替組合せ・`legacy_label_restore=true` 改ざん拒否（`AUD-146`・`ad81c15` **是正合格・クローズ**）、同時削除（`AUD-74`）、読取専用隔離。<br>**互換/参照整合性/異常系**: 新→旧継承、旧→新安全拒否、参照整合性・不正生 JSON 原子拒否・出力意味一致検査（`AUD-142`・`f7bb7b4` 合格） | `sheet-core` / `sheet-app` / `sheet-desktop` | `G4a` 非 GUI 自動試験正式合格（`aea1764`: `R4-G4A` **15/15**、`AUD-139`〜`147` 全件解消、`AUD-135` G4a 4 段階復旧契約完了・正式合格）。`G4b` GUI 連携（`g4b_api_*`/`g4b_02`/`g4b_03`/`g4b_05`/`g4b_07`/`aud_148_*`/`aud_150`）`ed3fbcf`（`AUD-150` クローズ・`AUD-148` 継続）＋`b56bb30` ローカル合格（push 後 CI・GPT 独立再監査待ち）。`G4c` GUI 連携・実機確認は未実施 |
| `T-G4-09` | 未反映保護・IME・閉窓 | `memory_uid` / タグ入力 / `subIcon` 未反映入力が他タブ切替・並替・削除・Undo で消失せず終了/切替をガード。IME 変換中の入力欄維持・誤確定抑止 | `sheet-desktop`（実窓含む） | `G4b` Tab 5 分 `ed3fbcf`（`AUD-150` 正式クローズ・`AUD-148` 一部是正継続）＋`b56bb30` ローカル合格（未確定タグ削除拒否 `aud_148_dirty_tag_input_*` / 実窓 `aud_148_real_window_*` 追加、push 後 CI・GPT 独立再監査待ち。**CI 実窓は `skipped_in_ci`、物理日本語 IME・OS ネイティブダイアログは `未判定`**）。`G4c`（`subIcon`）未実施 |
| `T-G4-10` | キーボード・スクロール | マウスなし `Tab`/`Shift+Tab`、`Alt+Up`/`Down`、思い出/ボイス候補一覧のフラット `ScrollHandle` 実境界追従（`AUD-118` 準拠）、`Esc` 閉鎖、タブ/0 件復帰フォーカス | `sheet-desktop`（実窓含む） | `G4b` Tab 5 分: **`AUD-149` 実装是正合格（`ed3fbcf`）**＋`b56bb30` でマウスなし・`window.focus()` なし連続 E2E 実窓経路補強ローカル合格（push 後 CI・GPT 独立再監査待ち。**実機差分 QA・DPI 100/150/200%・3 テーマ目視・`<720px` 実機確認は `未判定`**）。`G4c`（ボイス候補）未実施 |
| `T-G4-11` | U05 非公開境界 | 公開ビルド/CI/Git 追跡対象に非公開ボイス CSV・実画像・音声・外部 API・個人パスが混入しないこと | CI / 検査スクリプト | 未実施（`G4c`/`G4d` 以降継続確認） |
| `T-G4-12` | 横断統合・互換 | Tab 1〜6 連続編集・Windows 原生保存 対 Windows 上 portable メモリ経路一致（`AUD-130` 区分準拠）・既存全必須回帰維持 | `sheet-desktop` / CI | `G4b` 範囲（Tab 1〜5 連続編集・原本バイト保持）`ed3fbcf` 条件付き合格維持＋`b56bb30` ローカル合格（`g4b_05`）。Tab 1〜6 横断・`G4d` 統合は未実施（未承認） |

---

## 7. 開発者決裁事項（2027-01-01 確定）

| ID | 論点 | 確定決定 |
|---|---|---|
| `D-G4-1` | `R4-G4a` 着手承認 | **承認済み（2027-01-01）・正式合格（2027-01-02、`aea1764`）**。`R4-G4b` は **`ed3fbcf` 条件付き合格維持（`AUD-150` クローズ・`AUD-149` 実装合格・`AUD-148` 継続、`b56bb30` push 後 CI/GPT 独立再監査待ち）**（`R4-G4c+` 製品実装は引き続き個別承認が必要） |
| `D-G4-2` | `SSSE-DRAFT-2` 復旧・`rebuild_draft` 契約（`AUD-135`/`139`〜`147`） | **完了・正式合格（2027-01-02、`aea1764`）**。`AUD-139`〜`145` 当初指摘（`2033859`）・`AUD-146`（`ad81c15`）・`AUD-147`（`aea1764` / コード `c92b567`）すべて正式クローズ。`AUD-135` の G4a 4 段階復旧契約は完了（関連指摘解消・正式合格） |
| `D-G4-3` | Tab 6 画像追加・差替の時期 | **承認済み（2027-01-01）**。`ImageCropDialog`・新規 WebP 符号化は `R4-G5` へ分離維持 |
| `D-G4-4` | 非公開ボイス CSV（U05）の扱い | **承認済み（2027-01-01）**。開発/CI 中は合成 CSV のみ使用し、配布版の同梱有無・任意配置・権利確認は `R6` 前の個別承認 |
