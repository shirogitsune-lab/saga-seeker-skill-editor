# Saga & Seeker v3 Web 版製品化マトリクス・移植性監査・工程計画更新

> **承認境界と位置づけ**: 本書は `R4-G4c`（`5e1adf7`）および `AUD-155` 独立監査指摘（基点 `18dbda3`）に基づく **調査・設計・現状評価・計画更新のみ** の文書である。Web 製品 GUI の新規実装、公開方針の確定、GitHub Pages 有効化、リポジトリ改名は **未承認・未着手** である。過去の計画文書 [v3-wasm-plan-and-report.md](v3-wasm-plan-and-report.md)（基点 `022bb07` 当時）の記録は改変せず保持し、現在地との差分・不整合および 4 段階成熟度を本書で明示的に整理する。

## 1. 4 段階成熟度定義（`AUD-155` — 混同禁止）

`wasm32-unknown-unknown` でコンパイルが通ることと、ブラウザ上で製品として操作・検証・提供できることは別の事実である。以下を厳格に区別する。

| 段階 | 定義 | 現時点の該当範囲（2027-01-02） |
|---|---|---|
| **1. Wasm コンパイル対象** | `cargo check --target wasm32-unknown-unknown` を通過する | `sheet-core`（`--no-default-features`）、`sheet-app`（`--no-default-features`）、`sheet-desktop`（`experiments/wasm-gpui` 経由。`set_voice_catalog` の `dead_code` 警告 1 件あり） |
| **2. ブラウザから操作可能** | `MainWindow::new_for_web`（[`lib.rs:879`](../../rust/crates/sheet-desktop/src/lib.rs#L879)）の共通 `render()` キャンバス内または JS/Wasm ブリッジから実際に操作できる | キャンバス UI としては **全 6 タブが描画・切替可能**（ただし Tab 6 の `ボイスを選ぶ` は `<input type="file">` 未接続で無効、Tab 5 新規思い出 ID 採番・復旧 UUID 生成は実行時パニック恐れ）。**JS/Wasm エクスポート API**（[`experiments/wasm-gpui/src/lib.rs`](../../experiments/wasm-gpui/src/lib.rs)）は **Tab 1〜2 の一部項目のみ** |
| **3. ブラウザ E2E 検証済み** | Chrome / Edge / Firefox の実ブラウザ自動検証で動作・出力一致を確認済み | **Tab 1〜2 試作範囲のみ**（`verify_browsers.mjs` / `verify_firefox.mjs`: Chrome 17/17・Edge 17/17・Firefox 16/16）。**Tab 3〜6 のブラウザ E2E は未実施** |
| **4. 製品提供可能** | 実行時パニック解消、物理日本語 IME、フォント同梱（OFL）、大容量復旧、`AGPL-3.0-only` 開示・`U05` 非同梱、公開手順まで完了 | **全 19 領域で未到達（未承認）** |

## 2. `MainWindow::new_for_web` および `experiments/wasm-gpui` 到達性分析

### 2.1 `MainWindow::new_for_web`（[`rust/crates/sheet-desktop/src/lib.rs:879-893`](../../rust/crates/sheet-desktop/src/lib.rs#L879-L893)）
- `SettingsStore::new(PathBuf::from("web-memory-settings.ini"))`、背景画像 `None`、**ボイスカタログ `None`**、`WebBridge`（`request_open` / `download_html` / `save_recovery` / `clear_recovery`）で初期化する。
- `MainWindow::render` は Windows / Web 共通のため、**Tab 1〜6 の UI 自体は単一キャンバス内に到達可能**。ただし以下の差がある:
  - Tab 6 ボイス: カタログが常に `None` のため `ボイスを選ぶ` は理由表示付きで無効化される（既存 `voiceId` の保持・解除は可）。
  - Tab 6 追加アイコン: 既存 `subIcons` の閲覧・用途ラベル編集・並替・削除・未保存復元は共通ロジックだが、ブラウザ実機でのデコード性能・メモリ実測は未実施。
  - Tab 1 比較別窓: ブラウザ単一キャンバス制約によりインライン 3 ペイン代替のみ。

### 2.2 `experiments/wasm-gpui/src/lib.rs` エクスポート一覧（`#[wasm_bindgen]` 15 関数）
- 起動・診断: `get_boot_telemetry_json`（L115）、`start_gpui_web`（L203）、`is_gpui_ready`（L313）
- 入力・状態（**Tab 1〜2 限定**）: `focus_name_reading_input`（L320）、`load_html_bytes`（L339）、`get_ui_snapshot`（L362：`name` / `nameReading` / `basicSettings` / `strength` 等）、`apply_web_edits`（L407）、`toggle_inline_compare`（L504）
- 履歴・書出・復旧: `trigger_undo`（L450）、`trigger_redo`（L477）、`export_edited_html_bytes`（L532）、`save_web_recovery`（L552）、`restore_web_recovery`（L578）、`clear_web_recovery`（L607）
- 画像補助: `decode_crop_resize_512_rgba`（L615）

**未接続の主要 Web ブリッジ**: ボイス CSV 用 `<input type="file">` 読込、Tab 3〜6 用 E2E 操作/観測フック（テスト自動化用）、大容量復旧用の容量超過警告／IndexedDB 検討、`beforeunload` 離脱警告連携。

## 3. 19 領域 × 4 段階成熟度マトリクス（2027-01-02 時点）

| # | 機能領域 | 1. Wasm コンパイル | 2. ブラウザ操作可能 | 3. ブラウザ E2E 検証済 | 4. 製品提供可能 | Win 側現状（参考） | 主なギャップ・残件 |
|---|---|---|---|---|---|---|---|
| 1 | バイト保持パーサ／HTML 読込・書出 | 対象済 | 可（`open_bytes`） | 一部済（Tab 1〜2） | 未到達 | R3 正式合格 | Tab 3〜6 往復 E2E（`AUD-130` 第 5 層） |
| 2 | 原本保護・別名保存 | 対象済（`--no-default-features`） | 可（`Blob` DL） | 一部済（Tab 1〜2） | 未到達 | 保存コア合格・**GUI 保存 UI は `R4-G5`** | Web は上書き不可。Win 保存 UI 接続と区別管理 |
| 3 | Tab 1 基本情報（名前・読み仮名・7 項目） | 対象済 | 可（UI＋API） | 済（Chrome/Edge/Firefox） | 未到達 | R4-G2/G3 正式合格 | 物理日本語 IME（`未判定`）・OFL フォント |
| 4 | Tab 1 プロフィール比較 | 対象済 | 可（インライン 3 ペイン） | 一部済 | 未到達 | R4-G2/G3 正式合格 | Web は別窓不可（インライン標準） |
| 5 | Tab 2 ステータス（6 項目ランク） | 対象済 | 可（UI＋API） | 済（試作範囲） | 未到達 | R4-G2/G3 正式合格（`UI-STATUS-03` 実機待ち） | 案 C 反映後のブラウザ確認 |
| 6 | Tab 3 スキル（一覧・96 件検索・保護置換） | 対象済 | 可（UI 描画のみ） | 未実施 | 未到達 | R4-G3c 正式合格 | ブラウザ E2E・`AUD-125`/`126` 検証 |
| 7 | Tab 4 性格キーワード（150 件・6 枠・DnD） | 対象済 | 可（UI 描画のみ） | 未実施 | 未到達 | R4-G3b 正式合格 | ブラウザ内 DnD・スクロール追従実測 |
| 8 | Tab 5 思い出（15 件・6↔7 境界・タグ・`AUD-147`） | 対象済 | **要注意（新規 ID 採番パニック恐れ）** | 未実施 | 未到達 | R4-G4b 正式合格（`4151998`） | **`session.rs:2325`（`SystemTime::now()`）と `:3668-3685`（`process::id()` 等）のシーム化必須** |
| 9 | Tab 6 ボイス（CSV 検索・解除/取消） | 対象済（`dead_code` 警告 1） | 一部可（**CSV 未接続で選択無効**） | 未実施 | 未到達 | `R4-G4c` 条件付き合格（`699cfd5` 再監査待ち） | Web 用 `<input type="file">` CSV 読込ブリッジ（`U05` 遵守） |
| 10 | Tab 6 追加アイコン（一覧・用途・並替・削除・キャッシュ） | 対象済 | 可（UI 描画のみ・負荷未実測） | 未実施 | 未到達 | `R4-G4c` 条件付き合格（`699cfd5` 再監査待ち） | ブラウザ内 WebP デコード CPU/メモリ実測・`PERF-G4C-01` |
| 11 | 画像追加・差替・正方形切抜・新規 WebP 符号化 | 未対象（G5） | 一部（RGBA リサイズ補助のみ） | 未実施 | 未到達 | 未実装（`R4-G5` 予定） | Win `libwebp` 対 Web Canvas `toBlob`（バイト差あり） |
| 12 | Undo/Redo・未反映保護・確認ガード | 対象済 | 一部可 | 一部済（API） | 未到達 | G3/G4b 合格・G4c 再監査待ち | `beforeunload` 離脱警告統合・全タブ確認ガード |
| 13 | 復旧控え（`SSSE-DRAFT-2`・`rebuild_draft`） | 対象済（`--no-default-features`） | 一部可（`localStorage`） | 一部済（試作） | 未到達 | R4-G4a 正式合格 | **`localStorage` ~5 MiB 上限と大容量 WebP 整合（§4）・`recovery.rs:218` 分離** |
| 14 | 3 テーマ（Light/Dark/HC）・背景画像 | 対象済 | 可 | 一部済 | 未到達 | R4-G1〜G3 合格 | 背景画像は任意ローカル選択のみ（公開ビルド非同梱） |
| 15 | 日本語フォント・IME（preedit/確定 Enter 抑止） | 対象済 | 一部可 | 一部済（合成） | 未到達 | 論理合格・物理 IME 一部実機済 | OFL 日本語フォント同梱/配信サイズ・実ブラウザ物理 IME |
| 16 | キーボード操作・フォーカス・`AUD-118` スクロール | 対象済 | 一部可（予約キー競合あり） | 未網羅 | 未到達 | G3b/G3c/G4b 合格・G4c 再監査待ち | `Ctrl+F`/`Ctrl+Tab`/`Alt+F4` ブラウザ競合設計 |
| 17 | 新規作成・Markdown 入出力・一括保存 UI | 基盤一部 | 未実装（`R4-G5`） | 未実施 | 未到達 | 未実装（`R4-G5` 予定） | `R4-G5` 設計時に Win/Web 共通境界を確定 |
| 18 | ライセンス・第三者資材・`U05` 非公開境界 | — | — | — | 未確定 | 遵守中 | `AGPL-3.0-only` ソース開示・OFL フォント・`U05` 非同梱 |
| 19 | 公開・配信・切戻し（Pages / Releases） | — | — | — | 未承認 | 手動 QA のみ | GitHub Pages 静的配信適格だが公開方針は開発者決裁待ち |

---

## 4. `wasm32` 実行時ハザード・DB なし `localStorage` 容量監査（`AUD-155`）

| 区分 | ファイル・行番号 | 内容 | `wasm32` / ブラウザ影響 | 対策方針 |
|---|---|---|---|---|
| **高（時刻パニック）** | [`session.rs:2325`](../../rust/crates/sheet-app/src/session.rs#L2325) | `generate_unique_memory_id()` → `std::time::SystemTime::now()` | コンパイルは通るが **実行時パニック**（`time not implemented on this platform`） | 時刻・UUID 供給をトレイトまたは `#[cfg(target_arch = "wasm32")]` シームへ分離し、Web では `js_sys::Date::now()` 等を注入 |
| **高（ID/プロセス ID パニック）** | [`session.rs:3668-3685`](../../rust/crates/sheet-app/src/session.rs#L3668-L3685) | `generate_uuid_v4_bytes()` → `RandomState::new()` + `SystemTime::now()` + `std::process::id()` | `SystemTime::now()` と `std::process::id()` が **実行時パニック**。`RandomState` は暗号学的乱数ではない | Web では `crypto.getRandomValues`（WebCrypto）シームを注入し、Windows 実装と明確に分離 |
| **中（Windows 専用復旧ストア）** | [`recovery.rs:218`](../../rust/crates/sheet-app/src/recovery.rs#L218) | `RecoveryStore` 一時ファイル名に `std::process::id()` と `std::fs` を使用 | `--no-default-features` で除外済み（`wasm32` 非混入）。Web は `localStorage` 別経路 | 非 Wasm 限定を維持し、自動復旧・容量超過時の契約を明確化 |
| **中（`localStorage` ~5 MiB 制限・DB なし整合）** | `experiments/wasm-gpui/src/lib.rs`（`ssse_v3_web_recovery_draft2`） | 復旧ペイロード（`SSSE-DRAFT-2`）を `localStorage` に保存。追加アイコン 8 件の Data URI（合成 512×512 実測で約 `1.72 MiB`、上限付近では **約 2〜5 MiB 超**）を含む場合あり | **`QuotaExceededError` で保存失敗**するリスクがある。また DB なし方針のためサーバー退避は不可 | ① 容量超過時の明示エラー案内（未保存編集はメモリ保持・破壊しない）、② `raw_object_json` / `sub_icon.*.data_uri` の重複排除または **クライアント内 IndexedDB** 移行要否を Web 試作拡張時に評価（DB なし・外部送信ゼロは維持） |
| **低（ボイスカタログ供給）** | `sheet-desktop/src/lib.rs`（`load_optional_local_voice_catalog`） | `#[cfg(windows)]` ガード済み。`MainWindow::new_for_web` は `None` 固定 | `wasm32` へ非混入。現状ブラウザから CSV 読込不可 | Web 用 `<input type="file">` 選択ブリッジのみ追加（`U05` 遵守・サーバー非配置） |
| **低（Windows 依存 / 背景画像）** | `sheet-desktop/src/background.rs` | `#[cfg(windows)]` ガード済み | `wasm32` へ非混入 | 背景画像は任意ローカル選択のみ（公開ビルド非同梱） |
| **低（キー競合）** | `sheet-desktop/src/lib.rs` ショートカット | `Ctrl+F` / `Ctrl+Tab` / `Alt+F4` / `Ctrl+Z` 等 | ブラウザ予約キー・タブ切替と競合可能性 | キー競合表の作成、UI ボタン併用・代替ショートカット設計 |

※ なお、`sheet-core` の既存 `open_bytes` / `render_draft_bytes`、`Undo`/`Redo`（`generate_unique_memory_id` を除く通常編集）、メモリ追加・変換ロジック自体は純メモリ動作であり `wasm32` で安全に共有可能。ただし **Windows 原生保存コア（`SaveOps`）は合格済みである一方、GUI の保存ダイアログ接続は `R4-G5`** である点も混同しない。

---

## 5. 推奨ロードマップ: 案 C（段階的並行開発・Win/Web v3.0.0 同時公開目標維持）

### 過去の記録との整合（履歴は上書きしない）
- [v3-wasm-plan-and-report.md](v3-wasm-plan-and-report.md)（基点 `022bb07` 当時）では「G2 Web 追いつき後に G3〜G5 並行」（案 B: +38.0 人日）を推奨していた。
- 現時点（2027-01-02）では Windows 側が `R4-G3`・`R4-G4a`・`R4-G4b` 正式合格、`R4-G4c` 条件付き合格まで進んでおり、Web 試作は Tab 1〜2 に留まっている。
- よって **Windows/Web の `v3.0.0` 同時公開目標を維持しつつ、完了済み Windows 資産を止めずに Web 側のブロッカーを段階解消する「案 C（段階的並行開発）」を推奨案** として再設定する（最終採択・公開時期は開発者決裁事項）。

### 3 案比較

| 評価軸 | 案 A: Windows 先行完了後に Web 追いつき | 案 B: 今から Win/Web 全工程完全同時 | **案 C（推奨）: 段階的並行開発** |
|---|---|---|---|
| 概要 | Win `R6` 配布後に Web Tab 3〜6・保存・IME を一括接続 | `R4-G4d` 以降を即座に Win/Web 完全同時ゲート化 | `R4-G4d` で `wasm32` パニック 2 箇所解消・CSV/復旧設計、`R4-G5` 以降で機能単位に Web 接続＋E2E を並行追加し `v3.0.0` 同時公開を目指す |
| 概算追加工数（残 Web 分・参考レンジ） | 25〜35 人日 | 28〜38 人日 | **24〜34 人日** |
| 工数見積根拠 | `022bb07` 時点の旧案 B 差分（`+38.0` 人日）から、既に共通実装・CI 基盤整備済みの `sheet-core`/`sheet-app` 検証分と 3 ブラウザ試作土台（約 10〜14 人日相当）を差し引き、未接続ブリッジ・Tab 3〜6 E2E・IME/フォント・`localStorage`/IndexedDB 検証を積み上げた概算レンジ（実測確定値ではない） | 同上に、毎フェーズの二重監査・CI 待機コストを上乗せ | ハザード早期除去で後半の手戻りを抑制 |
| リスク | 後半にブラウザ制約（IME/`localStorage`/キー競合）が集中し同時公開遅延リスク大 | CI・監査負荷増で Win 側 `R4-G5` が長期停滞 | Web 固有試験（IME・OFL フォント・容量）の前倒し規律が必要 |

### 案 C フェーズ別 依存関係・着手条件（Entry）・完了条件（Exit）

| フェーズ | 主作業（Web 並行分） | 依存関係 | 着手条件（Entry） | 完了条件（Exit） |
|---|---|---|---|---|
| **P1: `R4-G4d`（統合＋ハザード除去）** | `session.rs:2325` / `:3668-3685` の時刻・UUID シーム化、`wasm32` 単体検証（`cargo test` / `wasm-bindgen-test` 検討）、`localStorage` 5 MiB 超過挙動設計 | `R4-G4c` 正式合格 | `R4-G4c` 正式合格＋開発者の `R4-G4d` 着手承認 | Win Tab 1〜6 横断統合合格、`wasm32` パニック 2 箇所解消、容量超過時の非破壊エラー契約確定 |
| **P2: `R4-G5`（保存 UI・新規・画像・CSV ブリッジ）** | Win 保存/新規/Markdown/切抜 UI と並行し、Web 用 `<input type="file">` ボイス CSV・`Blob` DL・Canvas `toBlob` WebP（バイト差許容明示）・`beforeunload` を接続 | P1 完了 | `R4-G5` 着手承認＋`U05` 合成データ境界維持 | Win/Web 双方で保存・新規・Markdown・画像・ボイス CSV の基本導線通過 |
| **P3: `R5`（全タブ 3 ブラウザ E2E・IME・フォント）** | Chrome / Edge / Firefox で Tab 1〜6 E2E、物理日本語 IME、OFL フォント配信サイズ実測、大容量アイコン復旧（`localStorage`/IndexedDB）、キー競合表 | P2 完了 | `R5` 着手承認＋OFL フォント選定 | 3 ブラウザ全タブ E2E 合格・物理 IME 確認・容量超過非破壊確認・`v2.3.0` 互換回帰合格 |
| **P4: `R6` / `R7`（配布準備・同時公開判断）** | `AGPL-3.0-only` ソース開示・NOTICE・`U05` 非同梱監査・静的配信（GitHub Pages 適格確認） | P3 完了 | 開発者の公開・Pages・改名・タグ個別承認 | Win/Web `v3.0.0` リリース判定完了（未承認なら保留維持） |

---

## 6. Web 製品化の不変前提条件（変更不可）

1. **ブラウザ内ローカル完結・DB なし・外部送信ゼロ**: 入力 HTML・画像・ボイス CSV はすべてブラウザメモリ内で処理し、サーバー・DB・解析基盤へ一切送信しない。
2. **原本保護**: 元のキャラクターシート HTML を上書きせず、`Blob` ダウンロードによる別名保存のみを提供する。
3. **Windows との互換性契約**: `sheet-core` / `sheet-app` の安全規則（バイト保持・`script` 安全エスケープ・位置照合・`AUD-72`/`74`/`75`/`140`〜`153`）を共有する。
4. **GPUI Kit 案 1 継続**: `sheet-desktop` の共通ビューをそのまま Wasm 化する方針を継続し、別フレームワークでの二重実装を避ける。
5. **IME・フォント制約**: 実ブラウザ（Chrome / Edge / Firefox）での物理日本語 IME および OFL 日本語フォント同梱/配信サイズを正式公開前に必ず実測する。
6. **ライセンス・非公開境界**: `AGPL-3.0-only` に従いソース開示・ライセンス表示を維持する。非公開ボイス CSV（`U05`）・実画像・実シート・個人パスを Web 公開資材に一切含めない。
7. **GitHub Pages 適合性**: 静的配信（HTML/JS/WASM/CSS/ライセンス表記）で動作可能（`SharedArrayBuffer` 不要構成維持）。ただし Pages 有効化・リポジトリ改名・公開時期は **開発者の個別承認事項** とする。
