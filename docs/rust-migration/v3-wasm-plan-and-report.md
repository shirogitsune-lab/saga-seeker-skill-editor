# v3.0.0 改名・読み仮名対応・GPUI Kit Wasm 試作報告および同時公開計画

作成日: 2026-12-29（R4-G2 正式合格基点 `022bb0781b7a36fca910a61f9331eb4ca7b3f45a`、互換性基準 Python v2.3.0 `27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd`）。

本書は 2026-12-29 の開発者決定（R4-G2 正式合格および R4-G3 着手前の一時保留）に基づき、v3 の正式名称変更、読み仮名（`data.nameReading`）の製品実装、GPUI Kit を含む現行 GUI 全体の Wasm 試作結果、Windows 版と Web 版の共通化範囲・追加工数見積もり、および v3.0.0 同時公開に向けた開発・試験・運用計画をまとめた一次文書である。

---

## 1. 結論・推奨案と開発者への判断依頼

### 1.1 試作と実装の到達結果

1. **GPUI Kit 共通画面の Wasm 化（案 1）は標準 GitHub Pages 配信条件で技術的に成立した。** 基点 `022bb07` では `libwebp-sys` の C ビルド依存（`clang` 不在）だけが `wasm32-unknown-unknown` コンパイルを阻害していた。`sheet-core` の WebP エンコードを既定有効の `webp-encode` 機能へ分離し（Windows 既定ビルドと `rust/Cargo.lock` は無変更）、`sheet-desktop` の `MainWindow` をそのまま `experiments/wasm-gpui` からコンパイルした結果、Chrome 159・Edge 159（WebGPU）および Firefox 162（WebGL2 自動フォールバック）の実ブラウザで起動・編集・比較表示切替・Undo/Redo・再読込まで動作した。NR-08 の合成シートでは Windows 版と Web 版の出力 HTML が全 7,815 バイト完全一致した。
2. 正式名称変更と読み仮名（`nameReading`）を製品コードへ実装し、回帰試験を登録した。Windows 実行ファイル名は `SagaSeekerCharacterSheetEditor.exe` へ変更し、既存の v2.3.0 互換パス・HKCU キー・v3 データ形式は維持した。`data.nameReading` は全区画の非破壊契約・Markdown v2・新規生成・`SSSE-DRAFT-2` 復旧・Tab 1 入力欄へ接続し、`NR-01`〜`NR-08` を必須試験へ追加した。
3. Web 版の本番化に向けて解消すべき課題が 3 点ある。第 1 に、`gpui_platform_web` の CJK 判定が全角記号域（`U+FF00..U+FFEF`）を含まないため、試作のスクリーンショット目視で全角スラッシュ `／` が豆腐（`□`）になった。第 2 に、物理日本語 IME での変換・候補ウィンドウ位置・再変換は実機未確認である。第 3 に、Windows 版の単独公開（案 A）と比べて、Windows＋Web 同時公開（案 B）は残工数が標準で +38.0 人日（+56.7%）増える。

### 1.2 推奨する進め方

GUI コードを二重保守せずに済む **案 1（GPUI Kit 共通 GUI の Wasm 化）を第一方針** としつつ、G3 の再開前に **2〜3 人日の先行確認（日本語サブセットフォント同梱による全角記号解消と、Chrome/Edge/Firefox 実機での物理日本語 IME 検証）** を置く段階判断を推奨する。

- 先行確認に合格すれば、**案 B（Windows＋Web 同時公開、進め方 1：G2 Web 追いつき後に G3〜G5 を並行実装）** へ進む。
- 物理日本語 IME の候補位置ずれや文字消失が `gpui_platform_web` 側起因で 5 人日以内に解消できない場合は、**案 A（Windows 版 v3.0.0 先行公開、Web 版は v3.1.0 へ分離または案 3 の HTML/TS UI へ切替）** へ切り替える。

### 1.3 開発者に判断を仰ぐ事項

| 番号 | 判断事項 | 選択肢・推奨 |
|---|---|---|
| D-1 | v3.0.0 の公開形態 | **案 A**（Windows 先行、残標準 67.0 人日）／ **案 B**（Windows＋Web 同時、残標準 105.0 人日）。推奨: 日本語フォント・物理 IME 先行確認後に案 B を最終確定 |
| D-2 | 既存の非空 `nameReading` を空にする操作の仕様 | 現状は未確認のため明示エラーで保留している。(a) 実ゲームで空文字 `""` とキー削除の挙動を確認したうえで確定（推奨）、(b) 空文字 `""` 書き込みを採用、(c) キー削除を採用 |
| D-3 | Web 版同梱日本語フォントと初回転送上限 | 推奨: SIL OFL 1.1 の日本語サブセットフォント（例: Noto Sans JP サブセット）を同梱し、初回 gzip 合計 **10 MiB 以内**（試作実績 5.97 MiB）を目標上限とする |
| D-4 | v3 設定・復旧フォルダ名（`SagaSeekerSkillEditorV3`） | 推奨: 既存データ互換のためそのまま維持（改名する場合は別途移行仕様を設計） |
| D-5 | GitHub リポジトリ改名（`saga-seeker-character-sheet-editor`）の実施時期 | 推奨: Web 版の GitHub Pages 有効化**前**に実施し、公開 URL の切替によるブックマーク切れを防ぐ（今回は未実施） |
| D-6 | 次工程の着手承認 | R4-G3 の再開承認および、案 B 採用時の Web 先行確認・G2 製品化の着手承認 |

---

## 2. R4-G2 正式合格の監査記録引き継ぎ

2026-12-29 の開発者決定により、基点 `022bb0781b7a36fca910a61f9331eb4ca7b3f45a` で **R4-G2 は正式合格** となり、R4-G3 は着手前に一時保留された。基点 `022bb07` の独立監査結果は以下のとおりである。

- GitHub Actions: [Rust Product #37 (`52095119362`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52095119362)（push `022bb07`）および [#38 (`52095126087`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52095126087)（PR マージ検証 SHA）が各 83 件合格（必須 80＋doctest 3）、変異試験 4/4 検出、Rust 監査成果物 26 件の SHA-256 一致。通常 [CI #109 (`52095126078`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52095126078) は Python 3.11・3.13 各 498 件合格（各 5 件対象外、Windows 配布ビルドスキップ）。
- 監査判定: `AUD-91`（通常起動「開く…」接続・全 7＋6 項目往復）、`AUD-92`（比較別窓ライフサイクル・実二窓 `Ctrl+Z`/`Ctrl+Y` 共有）、`AUD-93`（両窓共有 IME 変換対象ロック）を独立監査で確認済み。
- 継続・移管事項:
  - `AUD-94`（R4-G3 初期移管・未対応）: 比較別窓を OS の閉じるボタンや `Alt+F4` で閉じた後の再表示と、古いハンドルの扱い。
  - `AUD-95`（R4-G3 初期移管・未対応）: CI と実窓試験の実行区分、および IME 変換中のメインウィンドウ閉窓保護。
  - 別件（R4-G3 初期整理）: 軽微な表示文言整理と未接続タブ（Tab 3〜6）の選択可否表記統一（`e146d35` で誤って `AUD-94`・`AUD-95` を当てていたため `AUD-98` で訂正）。
  - `AUD-89`（R6 配布前再確認）: `cargo audit` 保守終了警告 5 件（Windows 有効 `paste`・`ttf-parser` 優先、非 Windows 3 件）。
- `AUD-96`（**正式合格**）: `e146d35` 時点の `Rust R0 #30`（`gpui`・`egui`・`slint`）および `Rust Product #39・#40` で、`RUSTSEC-2026-0724`（`zbus v5.19.0` および `gpui` の `zbus v6.6.0`）により `cargo audit` が終了コード 1 を返した。`3744fca` で該当 `zbus` のみ最小パッチ更新（`5.19.0 -> 5.19.1`、`gpui` のみ `6.6.0 -> 6.9.0`）し、`scripts/check_cargo_audit.py`（自己試験 5/5）を新設して `rust-product.yml` で終了コードを保持する構成へ修正した。基点 `6f883c3` の独立再監査（[Rust Product push `52462212185`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52462212185) / [PR `52462219413`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52462219413)、[Rust R0 `52462212163`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52462212163)、[Python CI `52462219423`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52462219423)）で脆弱性 0 件・unmaintained 警告 5 件が確認され、**正式合格**が確定した。
  - `AUD-98`（**正式合格**）: `e146d35` で誤って `AUD-94`・`AUD-95` を当てていた記録を原典どおり訂正し、基点 `6f883c3` の独立再監査で**正式合格**が確定した。
  - `AUD-97`（**独立監査合格**）・`AUD-99`（**独立監査合格**）・`AUD-100`（**前回要求範囲合格**）・`AUD-101`（**独立監査合格**）: 基点 `6f883c3` で Firefox が 25 秒起動タイムアウト（18 件失敗には起動失敗後の連鎖を含み、根本原因は一意に確定していない）となり Wasm Artifact が未保存だった問題に対し、`0a50747`・`74e2b6c`・`1effdda` で改修を実施した。基点 `1effdda` の独立再監査（[Rust Product push `52470818212`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52470818212)・[PR `52470827454`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52470827454)［検証 SHA `e4b0acc714361fef71cd5da6e6323be7a141641c`］・[Python CI `52470827476`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52470827476)）で両 Rust 実行各 92/92（必須 89/89・変異 4/4・`cargo audit` 0 脆弱性/5 警告）、製品 ZIP 各 13 件・Wasm ZIP 各 4 件（計 34 件）の SHA-256 一致、Python 3.11・3.13 各 498 件成功、Wasm Chrome 17/17（`1,637 / 1,168 ms`）・Edge 17/17（`765 / 658 ms`）・Firefox 16/16（`2,943 / 2,626 ms`、一時プロファイル＋ソフトウェア WebGL 設定、待機上限 25 秒）が確認された（ただし物理 IME や標準プロファイルの実機合格には広げない）。後続の独立否定試験で発行された `AUD-102`・`AUD-103` は第 4.6 節に記録する。
  - 物理日本語 IME、マウス/Tab 目視、代表 4 表示条件の画面目視は引き続き未判定とする。

---

## 3. v3 正式名称の変更（棚卸し・保持範囲・リポジトリ改名影響）

### 3.1 正式表記

| 用途 | v3 の正式表記 |
|---|---|
| 英語名 | `Saga & Seeker Character Sheet Editor` |
| 日本語名 | `Saga & Seeker キャラクターシートエディタ` |
| 提供形態の識別 | 正式名称の末尾に `Desktop` または `Web` を付記 |
| Windows 実行ファイル | `SagaSeekerCharacterSheetEditor.exe` |

### 3.2 変更した箇所と互換性のために維持した箇所

| 区分 | 対象 | 処置 | 理由 |
|---|---|---|---|
| **変更** | `rust/crates/sheet-desktop/Cargo.toml` | `[[bin]] name = "SagaSeekerCharacterSheetEditor"` へ変更 | Windows 実行ファイル名を新正式名へ統一するため |
| **変更** | `rust/crates/sheet-desktop/src/lib.rs` | `V3_DESKTOP_WINDOW_TITLE`・`V3_DESKTOP_DISPLAY_TITLE`・画面見出しを新名称へ変更、`v3_rename_identity_and_legacy_data_preservation` 試験を追加 | ウィンドウ題名・画面表記・旧キー不変を自動検証するため |
| **変更** | `rust/crates/sheet-core/src/lib.rs` | クレート文書コメントを新名称へ更新 | 製品コード内の呼称を統一するため |
| **変更** | `scripts/collect_rust_binary_report.py` | 製品バイナリ探索対象を `SagaSeekerCharacterSheetEditor.exe` へ変更 | CI の PE インポート・依存 DLL 検査を新実行ファイル名へ追従させるため |
| **変更** | `experiments/wasm-gpui/web/{index.html,app.js}` | 画面タイトル・状態表示を `Saga & Seeker Character Sheet Editor Web`／日本語名へ統一 | Desktop と Web の提供形態表記を揃えるため |
| **変更** | 現行文書・`AGENTS.md`・`docs/HANDOFF.md`・`vault/` | 現在状態を記述する節へ新名称を反映 | 現行手順と今後の設計参照を一貫させるため |
| **維持** | `src/saga_seeker_skill_editor/`・`pyproject.toml`・`SagaSeekerSkillEditor.spec`・`build.ps1` | 旧名のまま維持 | 公開済み Python v2.3.0（`27b38bf9`）の互換性基準と保守経路を壊さないため |
| **維持** | 旧版 HKCU キー `Software\shirogitsune-lab\SagaSeekerSkillEditor` | 読取専用キーとして維持 | v2.3.0 のテーマ・起動表示・背景設定の移行（`S5-03`）を保つため |
| **維持** | v3 データフォルダ `SagaSeekerSkillEditorV3`、復旧ヘッダー `SSSE-V3-RECOVERY-1` / `SSSE-DRAFT-2` | そのまま維持 | R3-S5 確定済みの保存先・復旧形式との互換を保つため（変更には別途移行設計と承認が必要） |
| **維持** | 過去の監査記録・R0〜R4-G2 の履歴文書・GitHub リポジトリ URL | そのまま維持 | 過去の監査証跡の改ざん防止と、今回の承認範囲（リポジトリ改名なし）を守るため |

### 3.3 将来の GitHub リポジトリ改名（`saga-seeker-character-sheet-editor`）の影響と手順

今回はリポジトリ自体を改名しない。将来 `shirogitsune-lab/saga-seeker-character-sheet-editor` へ改名する場合の影響範囲と安全な実施順序を以下に記録する。

- 影響範囲: (1) ローカル作業コピーおよび worktree の `origin` URL、(2) GitHub Pages のプロジェクトサイト URL（`/saga-seeker-skill-editor/` → `/saga-seeker-character-sheet-editor/`）、(3) `docs/`・`vault/`・README 内の GitHub リンクおよびコミット参照、(4) 既存利用者のブックマーク（GitHub は旧名リポジトリを再作成しない限りリダイレクトを維持するが、恒久保証には頼らない）。Web 版コードは `./app.js`・`./pkg/` のように相対パスのみで資源を読み込むため、サブパス名が変わってもアプリ本体の改修は不要である。
- 推奨手順: (1) 可能な限り GitHub Pages 公開前に改名する。(2) 改名直後にローカル worktree の `git remote set-url origin` を更新する。(3) `docs/`・`vault/`・CI 内の現行リンクと Pages 設定を更新し、`check_vault_consistency.py` と `vault-lint` で参照切れがないことを確認する。(4) 過去の固定 SHA 監査ログ中の旧 URL は歴史的記録として残すか、注記を添える。

---

## 4. GPUI Kit 全体 Wasm 化試作の結果と評価

### 4.1 基点 `022bb07` での初回 `wasm32` 検査結果

改変前の基点 `022bb07` で `rustup target add wasm32-unknown-unknown` を追加し、製品ワークスペースの素のコンパイル可否を検査した。

| コマンド（`rust/` 起点） | 終了コード | 失敗箇所と原因 |
|---|---:|---|
| `cargo check -p sheet-core --target wasm32-unknown-unknown --locked` | `101` | `libwebp-sys v0.9.6` の `build.rs` が `cc-rs: failed to find tool "clang": program not found` で停止 |
| `cargo check -p sheet-desktop --target wasm32-unknown-unknown --locked` | `101` | 同一の `libwebp-sys v0.9.6` のみで停止。`gpui-kit = "=1.0.0"`（内部で `gpui_platform_web = "=0.3.0"` を自動選択）は Wasm 依存解決を通過 |

この結果から、GPUI Kit を含む現行 GUI 全体を Wasm 化する唯一のコンパイル阻害要因は `sheet-core` の `libwebp-sys` であると特定した。

### 4.2 案 1 の実装構成（GUI 完全共有・Windows 無影響）

1. `webp-encode` の機能分離: `sheet-core/Cargo.toml` で `default = ["webp-encode"]` を定義し、`webp`（`libwebp-sys`）を任意依存とした。Windows の既定ビルドと `rust/Cargo.lock` は一切変更しない。Wasm 側では `--no-default-features` でビルドし、PNG/JPEG/WebP のデコード・EXIF 補正・正方形切抜・512×512 RGBA8 縮小と 256 MiB 段階別メモリ上限検査までを `sheet-core` の共通 Rust コードで実行する。WebP 品質 90 への最終符号化のみ、ブラウザ標準 `HTMLCanvasElement.toBlob('image/webp', 0.90)` へ委譲する。
2. GPUI Kit 画面の共有: `rust/crates/sheet-desktop/src/lib.rs` を新設して `MainWindow`・`shell`・`theme`・`g2_editor`・`background` をライブラリ公開し、`src/main.rs` は Windows 起動エントリのみとした。Windows 固有のファイルダイアログ（`rfd`）・`Win32` 保存・非モーダル別窓（`CompareWindow`）を `#[cfg(not(target_arch = "wasm32"))]` で分離し、Web 側（`experiments/wasm-gpui`）からは `MainWindow::new_for_web(...)` を通じて Windows 版と同一の GPUI Kit 画面コードをブラウザの `<canvas>` 上で描画する。
3. 配布・実行の前提: `gpui_platform_web = "=0.3.0"` はシングルスレッドで動作するため（`allow_multi_threading = false`）、`SharedArrayBuffer` および `COOP`/`COEP` 応答ヘッダーを必要としない。標準の GitHub Pages 静的ファイル配信でそのまま起動できる。

### 4.3 5 段階到達結果と実ブラウザ計測値（AUD-97 強化反映）

`rust/crates/sheet-app/examples/generate_wasm_fixture.rs`（`cargo run -p sheet-app --example generate_wasm_fixture --locked -- ../work/wasm-verify`）で決定的な合成入力・Windows 期待出力（API 用 `windows_expected.html` `7,817 B` および UI 入力用 `windows_ui_reading_expected.html` `7,613 B`）・合成 64×64 PNG を生成し、`experiments/wasm-gpui` を `cargo build --release --target wasm32-unknown-unknown --locked` および `wasm-bindgen 0.2.131` でビルドして、ローカル HTTP サーバーのサブパス `http://127.0.0.1:<port>/saga-seeker-skill-editor/`（標準 GitHub Pages 相当ヘッダー、`COOP`/`COEP` なし、`crossOriginIsolated: false`、厳格 CSP）上で 3 ブラウザを実測した。

`verify_browsers.mjs`（Chrome/Edge）および `verify_firefox.mjs`（Firefox）は、4 状態判定（`PASS` / `FAIL` / `BLOCKED` / `SKIPPED`）を採用し、期待ファイル欠落・起動失敗・必須ブラウザ不在・編集/Undo/Redo/再読込の不一致・1 バイト以上の出力差・BiDi 例外や評価結果欠落をすべて非ゼロ終了で失敗させる。テスト用 API 経路（`apiMode`）と画面入力経路（`uiInputMode`: 実 `<input type="file">` 読込 → `focus_name_reading_input()` → GPUI `ImeMirror` へ実ブラウザ `CDP Input.insertText("かな入力テスト")` 入力 → 出力・Windows 期待値全 7,613 B 完全一致・再読込）を分離して検証した。

#### 段階別の到達可否

| 到達段階 | 結果 | 確認した事実 |
|---|---|---|
| 1. コンパイル | **達成** | `rust/`（`--no-default-features`）および `experiments/wasm-gpui` が `wasm32-unknown-unknown` で release ビルド完遂 |
| 2. ブラウザ起動 | **達成（`1effdda` CI 含む）／実機標準プロファイル未判定** | ローカル Windows 11 x64（Chrome 159・Edge 159・Firefox 162）に加え、基点 `1effdda` の GitHub Actions（`windows-2025`）両実行（push `52470818212`・PR `52470827454`）で Chrome 17/17（`1,637 / 1,168 ms`）・Edge 17/17（`765 / 658 ms`）・Firefox 16/16（`2,943 / 2,626 ms`、一時プロファイル＋ソフトウェア WebGL 設定）の起動・描画を確認。過去の `6f883c3` での Firefox 18 件失敗は起動失敗後の連鎖を含み、根本原因は一意に確定していない。物理 IME や標準プロファイルの実機合格には広げない |
| 3. 共通 GUI の操作 | **達成** | **画面入力経路（`uiInputMode`）**: Chrome/Edge で GPUI 画面の `読み仮名（任意）` 入力欄へ実テキスト入力（`かな入力テスト`）し、出力 HTML が Windows 期待値と全 7,613 B 完全一致・再読込一致。<br>**テスト用 API 経路（`apiMode`）**: 3 ブラウザで名前・読み仮名・プロフィール・能力値編集、インライン 3 ペイン比較切替（`InlineThreePane`↔`Hidden`）、Undo/Redo、読取専用保護、不正 HTML 拒否を確認 |
| 4. 編集と再読込 | **達成** | 3 ブラウザすべてで出力 HTML の再読込、XSS 非実行、SVG 拒否、PNG→512×512 RGBA→Canvas WebP q=0.90 を個別に検証。`NR-08` 出力は Windows 期待値と **全 7,817 B 完全一致**（SHA-256 `A5DE60C1DD655762B1025B4050AE8B576D870A1FE92067F8C977D37C7EC9472C`） |
| 5. GitHub Pages 配信条件 | **達成（ローカル・CI 証跡保全確認済み）** | サブパス `/saga-seeker-skill-editor/`、COOP/COEP なし、厳格 CSP 下で起動し、ローカル単一オリジン（ヘッドレス）の観測範囲で編集・出力・再読込中の外部通信 0 件・サーバー送信 0 件を確認。非公開 CI（`rust-product.yml`）の Wasm 検証は `AUD-100` が `1effdda` で前回要求範囲合格し、`cc9529c` では実際の否定試験（Case 7）失敗時の Artifact 保存・失敗伝播も確認済み（ブラウザ本試験自体の失敗時 CI 実観測とは区別。後続 `AUD-104`・`105` は独立再監査待ち） |

#### ブラウザ別実測値（2026-12-29 AUD-99 改修後ローカル Windows 11 x64 ヘッドレス実測）

| 項目 | Chrome `159.0.8154.113` | Edge `159.0.4402.78` | Firefox `162.0.2` |
|---|---:|---:|---:|
| グラフィックス事前プローブ / 要求 | `auto`（WebGPU あり・WebGL2 あり） | `auto`（WebGPU あり・WebGL2 あり） | `webgl`（WebGPU adapter `null` → `WebGL2 / selected=Gl`） |
| `crossOriginIsolated` | `false` | `false` | `false` |
| 起動合計 `totalBootMs` | `771 ms` | `613 ms` | `1,492 ms` |
| 段階内訳（ms: Wasm / Font / WebGPU / WebGL2 / start / ready / frame） | `85 / 11 / 61 / 73 / 4 / 534 / 3` | `78 / 102 / 52 / 228 / 4 / 149 / 1` | `70 / 7 / 0 / 181 / 1 / 1,229 / 4` |
| Rust 側テレメトリ（ms: start / launch / dispatch / resolved / frame） | `271.3 / 661 / 692.8 / 807 / 807` | `489.8 / 523.9 / 545 / 640.6 / 640.7` | `351 / 624 / 628 / 1,580 / 1,580` |
| 必須試験件数（4 状態） | `PASS=17 / FAIL=0 / BLOCKED=0 / SKIPPED=0` | `PASS=17 / FAIL=0 / BLOCKED=0 / SKIPPED=0` | `PASS=16 / FAIL=0 / BLOCKED=0 / SKIPPED=0` |
| 画面入力経路（`uiInputMode`: 読み仮名入力→出力→再読込） | **合格**（Windows 全 `7,613 B` 一致） | **合格**（Windows 全 `7,613 B` 一致） | 未実施（WebDriver BiDi API 経路のみ） |
| テスト用 API 経路（編集・Undo/Redo・比較切替・NR-08 一致） | **合格**（`7,817 B` 一致） | **合格**（`7,817 B` 一致） | **合格**（`7,817 B` 一致） |
| 出力再読込・不正 HTML 拒否・XSS 非実行・読取専用保護 | **個別合格**（`xssFired: false`） | **個別合格**（`xssFired: false`） | **個別合格**（`xssFired: false`） |
| 画像処理（PNG→512×512 RGBA Wasm / WebP q90 Canvas・SVG 拒否） | **個別合格**（`39 ms` / `34 ms`、`1,934 B` `RIFF..WEBP`・SVG 拒否） | **個別合格**（`45 ms` / `32 ms`、`1,934 B` `RIFF..WEBP`・SVG 拒否） | **個別合格**（`41 ms` / `37 ms`、`1,472 B` `RIFF..WEBP`・SVG 拒否） |
| 編集中のサーバー送信・外部通信（ローカル観測範囲） | `0 件` / `0 件` | `0 件` / `0 件` | サーバー送信 `0 件` |

#### Firefox ローカル実測・基点 `6f883c3`（失敗履歴）・基点 `1effdda`（独立監査合格）の対比

ローカルの成功結果と各 GitHub Actions 実行の結果を別環境の事実として区別する。API `7,817 B`・画面入力 `7,613 B` は現行の合成 fixture における実測値であり、将来の固定仕様ではない。

| 項目 | ローカル Windows 11 x64（AUD-99 改修後） | 基点 `6f883c3` CI（`windows-2025`、履歴） | 基点 `1effdda` CI（`windows-2025`、独立監査合格） |
|---|---|---|---|
| 対象実行 | ローカル `task-2755`（`LOCAL-AUD99`） | [push `52462212185`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52462212185) / [PR `52462219413`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52462219413) | [push `52470818212`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52470818212) / [PR `52470827454`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52470827454)（SHA `e4b0acc7`） |
| Chrome 結果 | 17/17 PASS（`771 ms`） | 合格 | 17/17・17/17 PASS（`1,637 / 1,168 ms`、API `7,817 B`・UI `7,613 B` 一致） |
| Edge 結果 | 17/17 PASS（`613 ms`） | 合格 | 17/17・17/17 PASS（`765 / 658 ms`、API `7,817 B`・UI `7,613 B` 一致） |
| Firefox 結果 | 16/16 PASS（`1,492 ms`、`requested=WebGl`/`selected=Gl`） | **失敗**（25 秒タイムアウト、18 件失敗。起動失敗後の連鎖を含み根本原因は未確定） | 16/16・16/16 PASS（`2,943 / 2,626 ms`、API `7,817 B` 一致。一時プロファイル・ソフト WebGL 設定） |
| 監査 Artifact | ローカル生成・検証 | **両実行とも未保存** | 製品 ZIP 各 13 件・Wasm ZIP 各 4 件（計 34 件）SHA-256 一致（`AUD-102`/`103` で完全性検査を追加強化） |

#### 配信サイズ実測（`experiments/wasm-gpui` release 構成・AUD-99 計測コード反映後ローカル計測）

| ファイル | 生サイズ（バイト） | gzip 圧縮後（バイト / 目安） | 備考 |
|---|---:|---:|---|
| `pkg/wasm_gpui_bg.wasm` | `17,774,597 B`（16.95 MiB） | `5,098,639 B`（**4.86 MiB**） | `opt-level = "z"`, `lto = true`, `codegen-units = 1`（`wasm-opt` 未適用） |
| `pkg/wasm_gpui.js` | `170,968 B` | `25,674 B`（0.02 MiB） | `wasm-bindgen 0.2.131` 生成 |
| `index.html` ＋ `app.js` | `12,852 B`（`1,921` + `10,931`） | `4,549 B`（< 0.01 MiB） | CSP 準拠の外部モジュール＋起動段階計測構成 |
| 試作フォント（`fonts/latin.ttf`、非コミット） | `2,049,096 B`（1.95 MiB） | `1,211,231 B`（**1.16 MiB**） | ローカル SIL OFL `NotoSans[wdth,wght].ttf` を試作配信 |
| **初回転送合計（試作時点）** | **20,007,513 B**（19.08 MiB） | **6,340,093 B（約 6.05 MiB）** | 本番では日本語サブセットフォントへ置換＋`wasm-opt` 適用で最適化余地あり |

### 4.5 AUD-99〜101 の原因整理と改修内容（`1effdda` 独立監査結果）

#### AUD-99: Firefox 起動障害調査・段階計測・4 状態判定・必須ブラウザ化

基点 `6f883c3` の CI ログ（job `162304123873`）では、Chrome/Edge が `--enable-unsafe-swiftshader` 付きで 24.5 秒に完了した後、Firefox が 25 秒でタイムアウトし `<canvas>` 未生成のまま終了した。`1effdda` の独立監査では一時プロファイル・ソフトウェア WebGL 設定下で Firefox 16/16 復旧を確認し **独立監査合格** となったが、過去の 18 件失敗は起動失敗後の連鎖を含み根本原因は一意に確定しておらず、物理 IME や標準プロファイルの実機合格には広げない。

実施した改修は次のとおりである（`Cargo.lock` は無変更、`perf_now_ms()` は `js_sys::Reflect` で取得）。

- `experiments/wasm-gpui/src/lib.rs`: `BootTelemetry`（`start_called_ms`、`on_finish_launching_ms`、`open_window_dispatched_ms`、`open_window_resolved_ms`、`first_frame_ms`、`requested_backend`、`open_window_error`、`wasm_panic`）とサニタイズ済み panic hook、`backend_pref: Option<String>` 引数、`get_boot_telemetry_json()` を追加した。
- `experiments/wasm-gpui/web/app.js`: `window.__ssseBootDiag` へ各段階時刻・HTTP 取得結果・`webgl2Probe`・3,000 ms 上限付き `webgpuProbe`（`null`/タイムアウト/例外時は `webgl` を要求）・`jsErrors`・`unhandledRejections` を記録し、`wasmPanic`・`openWindowError`・`Failed to initialize browser graphics:` 表示を即時失敗として捕捉する。
- `experiments/wasm-gpui/verify_firefox.mjs`（16 項目）と `verify_browsers.mjs`（17 項目）: 4 状態モデル（`PASS` / `FAIL` / `BLOCKED` / `SKIPPED`）を導入し、BiDi 例外や評価結果欠落を `{}` へ変換しない `unwrapBidiEval` を実装した。起動失敗時は `gpui_boot_and_canvas=FAIL`・後続 14 項目を `BLOCKED` とし、Firefox の一時プロファイル `user.js` へソフトウェア WebGL/WebRender 設定（`webgl.force-enabled=true`、`gfx.webrender.software=true`）を投入した。`--allow-missing-browser` は廃止し、`chrome`・`edge`・`firefox` のいずれかが不在なら `BLOCKED` で終了コード `1` とする。タイムアウト上限は 30,000 ms（既定は 25,000 ms を維持）。

#### AUD-100: Wasm 監査 Artifact の失敗時保存と 8 ケース否定試験

`.github/workflows/rust-product.yml` の `wasm-prototype-verify` を再構成し、Chromium と Firefox を独立に実行して直後に終了コードを `GITHUB_ENV` へ保持する方式へ改めた。`scripts/package_wasm_audit.py`（自己試験 5/5 合格）はレポート欠落・破損時も安全な代替 JSON を合成し、個人パス等の禁止文字列検査（`sanitize_rust_audit.check_no_forbidden_content` 再利用）を通して公開対象を `if: always()` でアップロードし、最後に `--enforce`（`continue-on-error` なし）で失敗を維持する。`1effdda` 時点の要求範囲で合格済み（当時は実失敗 run でのアップロード未観測）。その後の `cc9529c` CI では **既存否定試験 Case 7（Step 9）の実際の失敗時** に Step 10〜12（パッケージ作成・Artifact アップロード・Summary 作成）が成功し Step 13 が失敗を正しく伝播することを確認した（ブラウザ本試験自体が失敗した場合の実 CI 検証とは区別する）。

#### AUD-101: `rust-r0.yml` の手動起動限定化

`.github/workflows/rust-r0.yml` のトリガーを `on: workflow_dispatch:` のみに変更し、`experiments/{iced,egui,slint,gpui}` と各 `Cargo.lock` はアーカイブとして無変更で保持した。製品ワークスペース（`rust/`）・`experiments/wasm-gpui/`・`rust-product.yml`・Python CI の自動実行は維持する。`1effdda` に対する独立監査で **合格**（自動起動なし）。なお、読取専用の確認（`git cat-file -t origin/main:.github/workflows/rust-r0.yml` が終了コード 128）により `origin/main` には当該ワークフローが存在しないため、**既定ブランチ未反映のため手動起動未確認** の状態は継続する。

### 4.6 AUD-102・AUD-103 の修正と `cc9529c` 独立再監査結果

基点 `1effdda` の Wasm 監査 ZIP に対する独立否定試験で 6 件のすり抜けが検出されたため、`e8c6f10`・`cc9529c` で修正を実施し、基点 `cc9529c` の独立再監査（[Rust Product push #45 `52505461904`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52505461904)・[PR #46 `52505470997`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52505470997)［PR マージ SHA `2486c5fde4461122c21318827230d2a68e69bcd5`］・[Python CI #113 `52505470984`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52505470984)）で **`AUD-102`・`AUD-103` とも当初要求範囲で合格** が確定した。

| 監査 ID | 修正前の再現結果（基点 `1effdda`） | 修正内容 | 独立再監査（`cc9529c`） |
|---|---|---|---|
| `AUD-102` | Firefox `checks` 空配列、`svg_rejection` のみ削除、`commitSha` 改変の 3 ケースが誤合格 | `scripts/package_wasm_audit.py` にブラウザ別必須 ID 集合（Chrome 17・Edge 17・Firefox 16）、件数・重複・型・未知状態・`checkCounts`/`checksPassed`/`overallStatus` 再計算照合、`schemaVersion`/`executionEnvironment`/呼び出し元指定 `commitSha`（報告自身から採用しない）、`apiMode`/`outputComparison` と `uiInputMode` の `fixture_manifest.json` 照合・矛盾検出（固定バイト数に依存しない）を実装。`--enforce` へ `--commit-sha` と `--env-label` を必須化 | **当初要求範囲で合格**（自己試験 `aud102=16/16`・CLI 否定試験 `aud102_cli=8/8`・ID 同期 `1/1`） |
| `AUD-103` | `SHA256SUMS.txt` 空、1 行欠落、一覧外ファイル追加の 3 ケースが誤合格 | `--raw-dir`（読取専用入力）→ クリーン専用 `--pub-dir` へ分離（`.github/workflows/rust-product.yml` 追従）。正常時 5 点（`browser-audit-report.json`・`firefox-audit-report.json`・`fixture_manifest.json`・`wasm-verification-summary.json`＋`SHA256SUMS.txt`、先頭 4 点を各 1 回のみハッシュ）およびビルド失敗時部分証跡 4 点（`fixture_manifest.json` なし）の厳格な許可集合・実ファイル集合・`SHA256SUMS.txt` 完全性と公開前禁止情報検査（漏えい時は `--pub-dir` を空化）を実装 | **当初要求範囲で合格**（自己試験 `aud103=13/13`［Windows 権限制約で symlink は `mocked (OSError)`］・CLI 否定試験 `aud103_cli=8/8`・WF 検査 `1/1`） |

`cc9529c` の両 Rust 実行の Windows 製品側は Rust 92/92・必須 89/89・変異 4/4・既知脆弱性 0 件・非保守警告 5 件・`cargo deny` 合格・Vault 整合性/自己試験合格、Python CI #113 は 3.11・3.13 各 498 件合格（Windows 配布スキップ）。全 8 ZIP の GitHub SHA-256 ダイジェスト一致（製品 ZIP 2 個×13 件＋Wasm ZIP 4 個×4 件＝内部 42/42 件一致、Python JUnit XML 2 個検証済み）。なお、初回実行と後続実行の Artifact を区別した Wasm 起動時間（ms、4 ZIP すべて Chrome 17/17・Edge 17/17・Firefox 16/16・API `7,817 B`/Chrome・Edge 画面入力 `7,613 B` 一致）は次のとおりである。

| Browser | push 初回 | push 最新 | PR 初回 | PR 最新 |
|---|---:|---:|---:|---:|
| Chrome | `1,541` | `1,261` | `1,396` | `1,929` |
| Edge | `849` | `931` | `838` | `1,038` |
| Firefox | `4,139` | `2,840` | `2,940` | `3,588` |

前回記録した既存否定試験 `8/8` はローカルでの結果であり、`cc9529c` の **Rust Product CI 全体は既存否定試験 Case 7（Step 9）で不合格** となった（Step 10〜12 の保存・アップロード・Summary は成功、Step 13 で失敗を伝播）。

### 4.7 AUD-104・AUD-105 の修正と `46c66fc` 独立再監査結果

基点 `cc9529c` の独立監査で新規に確認された 2 件について、修正前に隔離一時ディレクトリで再現し、`scripts/package_wasm_audit.py`・`scripts/test_wasm_audit_negative.py` を修正した（コミット `0ee678848467f1f070d0754bed83f6135b4bacd6`・`46c66fcc50d060f2190ef814af827476330a9d33`）。基点 `46c66fcc50d060f2190ef814af827476330a9d33`（PR 検証用マージ SHA `d21f6afbf803f38e5984286ca0746ef798799079`）の独立再監査（[Rust Product push #47 `52513321078`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52513321078)・[PR #48 `52513326650`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52513326650)・[Python CI #114 `52513326777`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52513326777)）により、**`AUD-104`・`AUD-105` とも独立監査合格** が確定した。

| 監査 ID | 修正前の再現結果（基点 `cc9529c`） | 根本原因と修正内容 | 独立再監査結果（基点 `46c66fc`） |
|---|---|---|---|
| `AUD-104`（重大度: 高） | (1)(3) 旧保存先不在時の合成 Chromium＋実 `fixture_manifest.json`＋未整合 Firefox → 12 件の `integrityErrors` で Chrome/Edge/Firefox とも `FAIL`、(2) 旧レポート残存＋未整合 Firefox → Chrome/Edge `PASS`・Firefox `FAIL`（2 件の SHA/env 不一致）、(4) 同一生成元＋整合 Firefox 失敗 → `Chrome=PASS, Edge=PASS, Firefox=FAIL, integrityErrors=[]`、(5) Firefox SHA/env のみ不一致 → 2 件の不一致 | Case 7 が旧保存先 `work/wasm-verify/browser-audit-report.json` に依存していたため、クリーンな CI では合成 Chromium（`1,234 B`/`1,200 B`）と実 `fixture_manifest.json`（`7,817 B`/`7,613 B`）が混在し、Firefox の `commitSha`/`executionEnvironment` も未整合だった。Case 7 を同一合成 bundle 由来の自己完結型試験へ改修（失敗時の非機密診断出力を追加）し、`--verify-dir`/`--real-raw-dir` オプション、同一生成元の実 Chromium＋Firefox 失敗統合試験（`AUD-104a`）、混在拒否（`AUD-104b`）、Firefox SHA/env 不一致拒否（`AUD-104c`）を追加 | **独立監査合格**（`baseline=8/8, aud104_reg=3/3`、クリーン相当および不正旧レポート残存環境で独立実行確認済み） |
| `AUD-105`（重大度: 中） | 正常パッケージの `wasm-verification-summary.json` のみ改変して `SHA256SUMS.txt` を再生成した 4 ケース（Firefox `webBytes=1`、`requiredCheckCountsByBrowser.firefox=0`、Firefox `exitCode=1`、Firefox `checksPassed=1`［int］）がいずれも `enforce_audit` を誤通過 | `enforce_audit()` の `summary` 照合が一部項目に限定され、Python の `True == 1` により型差異も通していた。`_expected_summary_metadata()`・`_validate_exact_check_counts()`・`_validate_exact_comparison_block()`・`_validate_summary_against_revalidated()` を導入し、トップレベル（`requiredBrowsers`・`requiredCheckCountsByBrowser` 等）とブラウザ別（`browser`・`overallStatus`・`checksPassed`・`checkCounts`・`exitCode`・`integrityErrors`・`outputComparison`・Chrome/Edge の `uiInputComparison`）を `bool`/`int` 厳密区別で再検証結果と照合（Firefox へ UI 比較は必須化しない） | **独立監査合格**（自己試験 `aud105=14/14`・CLI 否定試験 `aud105_cli=14/14`、実 Artifact 改変＋ハッシュ再生成の既知 4 ケース拒否を独立確認済み） |

`46c66fc` の両 Rust 実行の Windows 製品側は Rust 92/92・必須 89/89・変異 4/4・既知脆弱性 0 件・非保守依存警告 5 件・ライセンス/依存関係検査合格・Vault 整合性/自己試験合格。Python CI #114 は Python 3.11・3.13 各 498 件成功（Windows 配布ビルドスキップ）。Artifacts は ZIP 自体の SHA-256 ダイジェスト 6/6 一致・内部 SHA-256 合計 34/34 一致・Python JUnit XML 2 個正常。Rust R0 は自動起動なし。Wasm 正常系の結果（API `7,817 B`・Chrome/Edge 画面入力 `7,613 B` は Windows 期待値とサイズ・SHA-256 一致）は次のとおりである。

| Browser | push（#47） | PR（#48） | push 起動 ms | PR 起動 ms |
|---|---:|---:|---:|---:|
| Chrome | 17/17 | 17/17 | `1,063` | `1,134` |
| Edge | 17/17 | 17/17 | `657` | `1,032` |
| Firefox | 16/16 | 16/16 | `2,999` | `3,682` |

Wasm 監査スクリプトの独立確認結果は、既存自己試験 `5/5`・`AUD-102` 自己試験 `16/16`・`AUD-103` 自己試験 `13/13`・`AUD-105` 自己試験 `14/14`・既存否定試験 `8/8`・正常対照 `1/1`・`AUD-102` CLI `8/8`・`AUD-103` CLI `8/8`・`AUD-104` 回帰試験 `3/3`・`AUD-105` CLI `14/14`・ID 同期検査 `1/1`・workflow 検査 `1/1`。過去の失敗履歴（`6f883c3` の Firefox タイムアウト、`cc9529c` の Case 7 CI 失敗）はそのまま保持する。

### 4.8 PERF-CI-01（Wasm CI 実行時間改善の調査と安全なキャッシュ対応）

基点 `9ec34eb` における Wasm ジョブ（`wasm-prototype-verify`）の実測時間は **PR #52 が `16m53s`**（共通クレート Wasm 検査 `3m39s`、fixture 生成ビルド 約 `24s`、Wasm 試作 `cargo check` `2m39s`、`cargo build --release` `8m21s`、ブラウザ正常系 約 `27s`、否定試験 約 `31s`）、**push #51 が `15m21s`** であった。従来は `~/.cargo/registry/cache` のみキャッシュしており、`rust/target` と `experiments/wasm-gpui/target` の第三者依存コンパイル生成物は毎回ゼロから再ビルドしていた。

#### 採用した改善（コミット `3952ded`、`.github/workflows/rust-product.yml` のみ）

- **キャッシュ対象**: `rust/target` および `experiments/wasm-gpui/target`（`actions/cache@caa296126883cff596d87d8935842f9db880ef25 # v5` 固定版、`restore-keys` なし）。`work/`・`vault/`・fixture・監査レポートは対象外。
- **完全一致キー**: `wasm-deps-v1-${{ runner.os }}-${{ runner.arch }}-${{ github.event_name }}-rust1.100.1-wasm32-nodef-dbg0-inc0-optz-lto1-cgu1-${{ hashFiles('rust/rust-toolchain.toml', 'rust/Cargo.lock', 'rust/Cargo.toml', 'rust/crates/*/Cargo.toml', 'experiments/wasm-gpui/Cargo.lock', 'experiments/wasm-gpui/Cargo.toml') }}`（OS・アーキテクチャ・push/PR 信頼境界・ツールチェーン・プロファイル・features・ロック/マニフェスト変更時に自動無効化）。
- **プロジェクト生成物の混入防止**: キャッシュ復元直後（ビルド前）と `wasm-build` 成功直後（キャッシュ保存前）の双方で、`incremental`・`examples`・`*.wasm` およびプロジェクト自身のクレート生成物（`sheet_core*`・`sheet_app*`・`sheet_desktop*`・`wasm_gpui*`・`generate_wasm_fixture*` と各 `lib*`/ハイフン表記）を削除し、製品・試作クレートは常に `HEAD` から再コンパイルする。
- **維持した品質条件**: `opt-level = "z"`・`lto = true`・`codegen-units = 1`・`cargo fmt`・`cargo check`・`cargo build --release`・ブラウザ 3 種・否定試験・`if: always()` Artifact 保全・`--enforce`・新規外部 Action/sccache 不使用をすべて維持した。
- **計測出力と現状**: `Wasm Prototype Job Summary` にキャッシュ命中有無（`registry` / `deps-target`）と主要 6 工程の実測秒数（`shared`・`fixture`・`check`・`release`・`browsers`・`neg-tests`）を出力する。
- **初回実測記録（基点 `da900cb`、2026-12-29 独立監査確認）**: push #51 `15m21s` → **push #53（`52535673833`）約 `10m17s`**、PR #52 `16m53s` → **PR #54（`52535680599`）約 `11m57s`**（約 29〜33% の実測時間短縮）。ただし新設 `deps-target` キャッシュは push・PR ともに**未命中**で各約 900 MB の初回保存に成功した段階。また `c1d5992` で Job Summary のキャッシュ表示を `hit` / `miss` / `unknown (outcome=...)` の区別に調整した。
- **キャッシュ命中実測・完了記録（基点 `139885d`、2026-12-30 独立監査確認）**: **目標（10 分以内）達成・完了扱い**（ただし実行環境による変動があるため恒久的な速度保証とはしない。追加の CI 高速化は今回実施しない）。`registry`・`deps-target` ともに命中し、復元容量は push `899,560,057 bytes`、PR `899,986,686 bytes`。

| 実行段階 | push Wasm Job | PR Wasm Job | 導入前比短縮 | 未命中比短縮 |
|---|---:|---:|---:|---:|
| 導入前（`9ec34eb`、#51 / #52） | `15m21s` | `16m53s` | — | — |
| 初回未命中（`da900cb`、#53 / #54） | `10m17s` | `11m57s` | — | — |
| **キャッシュ命中（`139885d`、#55 / #56）** | **`7m02s`** | **`5m38s`** | push 約 **54.2%** / PR 約 **66.6%** | push 約 **31.6%** / PR 約 **52.9%** |
| 依存更新に伴う未命中（`fae1e40`、#57 / #58） | 約 `16m03s` | 約 `10m41s` | —（`493aabb` `Cargo.lock` 変更） | 新規キャッシュ保存成功・完了維持 |
| **キャッシュ命中復帰（`466f4f2`、#59 / #60）** | **約 `4m56s`** | **約 `6m33s`** | 導入前比約 **67.9%** / **61.2%** 短縮 | 両依存キャッシュ命中・完了維持 |
| **継続命中（`5212645`、#61 / #62）** | **約 `5m27s`** | **約 `6m07s`** | 導入前比約 **64.5%** / **63.8%** 短縮 | 両依存キャッシュ命中・完了維持 |
| **継続命中（`f0d04e3`、#63 / #64）** | **約 `5m52s`** | **約 `4m19s`** | 導入前比約 **61.8%** / **74.4%** 短縮 | 両依存キャッシュ命中・**完了維持**（`a9cb346`・`b66f160` #65/#66・`a6d84a9`・`758220b` #67/#68・**`991891b` #69/#70［両キャッシュ命中］** は `Cargo.lock` 無変更） |
| **R4-G3d 依存パッチ後（`782b47a`、`4e0db0e`、#71 / #72）** | 約 **`16m03s`** | 約 **`12m27s`** | — | `RUSTSEC-2026-0751`/`0752` 対応の `Cargo.lock` 更新（`zbus 5.19.3/6.12.0`、`zgvariant 2.1.0`）に伴う正当な両キャッシュ不命中・新キャッシュ保存成功（Chrome 17/17・Edge 17/17・Firefox 16/16 合格、`4e0db0e` 独立監査確認済み）。後続 `3b93578`（#73 `53107889565` / #74 `53107893743`、PR SHA `b5575066`）で**両キャッシュ命中・`AUD-130`〜`132` 独立再監査合格**（全タブ実ブラウザ検証は未実施）。`fffa6f3`（Tab 2 改善）はロック無変更のため次回 CI 起動待ち |

#### 必須試験 ID の更新手順（AUD-102）

`experiments/wasm-gpui/verify_browsers.mjs` または `verify_firefox.mjs` で必須試験項目を追加・改名・削除するときは、以下の 5 手順を同一コミットで実施する。

1. 対象 `.mjs` 検証スクリプトの `REQUIRED_CHECK_IDS` を更新する。
2. `scripts/package_wasm_audit.py` の `REQUIRED_CHECK_IDS_BY_BROWSER` を件数だけでなく ID 名を含めて完全一致で更新する。
3. `package_wasm_audit.py` 内の `_mk_passing_browser_entry()` と影響する自己試験を更新する。
4. `python scripts/package_wasm_audit.py --self-test` と `python scripts/test_wasm_audit_negative.py`（JS↔Python の ID 同期検査を含む）を実行し、全件合格を確認する。
5. 本書および `vault/` 内の関連表の件数・説明を更新する。

### 4.4 確認した制約・未確定事項と代替案（案 1・案 2・案 3）の比較

#### 試作で確認した制約と未確定事項

1. 単一キャンバス制約（比較別窓の代替）: `gpui_platform_web` は 2 枚目のトップレベル窓を開こうとすると `WebWindowError::AlreadyOpen` を返す。Web 版では非モーダル比較別窓を無効化し、既存のインライン 3 ペイン比較（`InlineThreePane`）を標準機能として提供する。
2. 空の Web フォント DB と全角記号の豆腐（`□`）: `WebTextSystem` は起動時にフォントが 0 件だと `resolve_font` でパニックする。試作で Latin フォント登録と `CanvasFontFallback::EmojiAndCjk` を組み合わせたところ、漢字・ひらがな・カタカナは描画できたが、スクリーンショット目視で全角スラッシュ `／`（`U+FF0F`）が豆腐（`□`）になることを検出した。これは `gpui_platform_web::canvas_fallback::is_cjk` が Halfwidth and Fullwidth Forms（`U+FF00..U+FFEF`）を対象外としており、登録した Latin フォントに `U+FF0F` の字形がないためである。本番では全角記号を含む日本語サブセット OFL フォントを同梱して解消する。
3. 画像 WebP エンコーダの環境差: Windows は `libwebp`、Web はブラウザ Canvas `toBlob('image/webp', 0.90)` を使用する。デコード・EXIF・切抜・512×512 縮小後のピクセル配列は共通だが、新規に画像を差し替えたときの WebP 圧縮バイト列自体は Windows と Web で完全一致しない。未編集の既存画像は両環境とも再符号化せず元バイトを保持するため完全一致する。
4. ブラウザ予約ショートカット: `Ctrl+Tab` や Firefox の `Ctrl+Shift+P`（プライベートウィンドウ）はブラウザに奪われる場合がある。Web 版では画面上のボタン操作を主導線とし、競合しない代替ショートカットを併設する。
5. 保存完了の意味と原本保護の差異: Windows 版は一時ファイル→`fsync`→再読込検証→`ReplaceFileW` でディスク確定まで検証する。Web 版の標準ダウンロード（`<a download>`）は「ダウンロード開始」までしか検知できず、保存先ダイアログでの取消・書込失敗・元ファイルへの上書きを自動検証できない。Web 版では「ダウンロード開始済み（原本は自動変更しない／保存完了の自動検証不可）」と明示し、Windows 版の `VerifiedBaseline` 完了と混同させない。
6. ブラウザ復旧控え（`localStorage`）と共有端末: 同一ブラウザプロファイルの共有端末に未保存のキャラクター情報が残らないよう、明示的な「ブラウザ控えを消去」ボタンを常設し、容量超過時（ブラウザ上限おおむね 5 MiB 前後）はエラー通知のうえ編集状態を失わない設計とする。
7. 未確定事項（未判定）: Chrome/Edge/Firefox 実機での物理日本語 IME（変換・候補ウィンドウ位置・再変換・取消、CDP `Input.insertText` では未網羅）、実窓・ブラウザ 200% ズーム・OS 高コントラスト設定の目視、および Safari（macOS）実測は未実施である。

#### 3 方式の比較

| 比較項目 | 案 1: GPUI Kit 共通 GUI を Wasm 化（**第一候補・実証済み**） | 案 2: 別の Wasm 対応 Rust GUI を使う | 案 3: コアのみ Wasm 化し Web 画面は HTML/CSS/TS で実装 |
|---|---|---|---|
| GUI 実装コードの共通化 | **極めて高い**（6 タブ・テーマ・状態表示・比較 UI の Rust コードを共有） | 低い（GPUI と別 GUI を二重実装） | 低い（GPUI と HTML/TS を二重実装） |
| 試作での到達状況 | Chrome/Edge/Firefox で起動・編集・NR-08 バイト一致を確認済み | 未試作（案 1 成立により着手不要） | 未試作（撤退時の保険として位置づけ） |
| 初回配信サイズ（gzip） | 約 5.97 MiB（日本語フォント追加で 7〜9 MiB 見込み） | 中〜大（5〜10 MiB 前後） | **最小**（コア Wasm 約 1〜2 MiB＋軽量 HTML/JS） |
| ブラウザ IME・支援技術 | `ImeMirror` 経由（実機 IME の先行検証が必須） | フレームワーク依存（独自 Canvas の課題は同様） | **最も安定**（ブラウザ標準 `<input>`/`<textarea>`） |
| 保守コストと追加工数 | 標準 **+38.0 人日**（単一 UI 仕様で追従） | 高（案 1 比でさらに +30〜+55 人日増見込み） | 中〜高（案 1 比でさらに +25〜+45 人日増見込み） |
| 位置づけ | **推奨第一案**（日本語フォント＋物理 IME 先行確認で本確定） | **不採用**（案 1 に対して優位点なし） | **撤退先（代替案）**（案 1 で IME 阻害が解消不能な場合のみ） |

---

## 5. 読み仮名（`data.nameReading`）の製品仕様と回帰試験（`NR-01`〜`NR-08`）

### 5.1 実装した仕様

- JSON 位置と HTML 非変更: `data.nameReading`（任意文字列）を対象とし、HTML 側には表示要素を追加しない。既存の HTML 構造・CSS・他区画のバイト列には一切触れない。
- 非破壊保持: 入力シートに `data.nameReading` が欠落している場合は欠落のまま、空文字列 `""` は空文字列のまま、既存文字列はそのまま保持する。他区画の編集時に自動補完・削除・正規化を行わない。
- 独立編集と入力文字保持: Tab 1（基本情報）の `名前` 欄の直下に `読み仮名（任意）` 欄を配置した。`名前` と独立して編集・Undo/Redo でき、入力文字列はそのまま保存する（ひらがな限定、空白正規化、名前からの自動生成は行わない）。
- 既存値削除の保留（未確定仕様）: 既存の非空 `data.nameReading` を空文字に書き換えるべきか、キーごと削除すべきかは実ゲームの挙動確認が完了していない。そのため、現時点では非空値から空文字への変更要求を `InvalidEdit` 相当の明示エラーで保留し、他の区画の編集や保存を妨げない。
- 異常データ保護: `data.nameReading` の重複キー、`null`、数値・真偽値・配列・オブジェクト等の非文字列は `name` 区画の読取専用診断として検出し、破損や暗黙修正を防ぎつつ他区画の編集は継続させる。
- Markdown v2・新規生成・復旧: `nameReading` が非空のときだけ Markdown v2 に `## 読み仮名` セクションを出力・取込する。欠落または空のときは出力を省略し、既存の v2.3.0 バイト一致（`S4-04`）を保つ。新規空シート生成でも未指定時は既存 v2.3.0 と全バイト一致を維持する。復旧控え `SSSE-DRAFT-2` へ `name_reading=` を後方互換で追加し、同項目を含まない旧 `SSSE-DRAFT-2` の読込時は原本の `nameReading` を保持して復旧する（`SSSE-DRAFT-1` は従来どおり拒否）。

### 5.2 `NR-01`〜`NR-08` および改名試験の対応表

全 9 試験は `scripts/verify_rust_test_results.py` の `V3-NR` 群に登録し、いずれか 1 件でも欠落すると検証が失敗する自己試験（38/38 ケース）を追加した。

| 試験 ID | 検証内容 | 実装した Rust 試験関数 |
|---|---|---|
| `V3-RENAME` | v3 正式タイトル表記、旧版 HKCU キー・v3 データフォルダ不変 | `tests::v3_rename_identity_and_legacy_data_preservation` |
| `NR-01` | `nameReading` 欠落・空文字・既存値の非破壊保持（無編集および他区画編集時） | `nr_01_preserve_absent_empty_and_existing_name_reading` |
| `NR-02` | 新規追加・更新、`名前` との独立性、既存の非空値削除の明示保留（他編集継続） | `nr_02_add_update_name_independence_and_held_deletion` |
| `NR-03` | `<`、`>`、`&`、`"`、`\`、改行、長文、絵文字、結合文字のエスケープと未編集バイト保持 | `nr_03_special_characters_escaping_and_unchanged_bytes` |
| `NR-04` | 重複キー、`null`、数値・オブジェクトによる読取専用化と他区画保護 | `nr_04_duplicate_null_number_and_readonly_rejection` |
| `NR-05` | GUI `名前` 直下の読み仮名入力、IME 変換ロック・取消・単一確定、Undo/Redo 共有 | `g2_editor::tests::nr_05_name_reading_ime_composition_undo_redo_and_guard` |
| `NR-06` | `SSSE-DRAFT-2` 復旧控えの往復、異常終了後の再復旧、旧 `SSSE-DRAFT-2` 後方互換 | `nr_06_name_reading_recovery_crash_and_legacy_draft2_compat` |
| `NR-07` | 新規シート生成および AI Markdown v2 出力/取込の `nameReading` 有無両経路 | `nr_07_new_sheet_and_markdown_roundtrip_with_and_without_name_reading` |
| `NR-08` | Windows 保存出力と Web 出力の全バイト一致、Windows↔Web 往復編集、原本不変 | `nr_08_windows_web_roundtrip_and_fixture_parity` |

---

## 6. 共通化範囲・追加工数見積もり・日程比較

### 6.1 モジュール別の共通化範囲と環境固有処理

`sheet-app` の編集セッションロジックと Windows 固有 API を分離し、対象 10 領域ごとに共通化区分を確定する。

| 領域 | 共通 Rust（Windows / Web 同一） | Windows 固有処理 | Web 固有処理 |
|---|---|---|---|
| **HTML/JSON 解析・局所パッチ** | `sheet-core` 全量（9 区画＋`nameReading`、診断、重複キー、未編集バイト保持） | なし | なし |
| **AI Markdown v2 入出力** | `sheet-core::markdown` 全量（8 分類、8 MiB 上限、旧形式同意） | ファイル選択・書出（`rfd`＋保護保存） | `<input type="file">` 読込・Blob ダウンロード |
| **新規シート生成** | `sheet-core::new_sheet` 全量（既定 WebP 埋込、決定性シーム） | 時刻・UUID 取得（OS） | 時刻・UUID 取得（ブラウザ JS/WebCrypto） |
| **3 カタログ** | `sheet-core::catalog`（デフォルトスキル 96 件・性格 150 件は `include_bytes!`、ボイス CSV パーサ） | ローカル任意配置ボイス CSV のファイル読込 | 任意ボイス CSV のユーザー手動選択読込（自動配布なし） |
| **画像処理** | 展開前上限検査、PNG/JPEG/WebP デコード、EXIF 1..8、正方形切抜、512×512 RGBA8 縮小、256 MiB 段階別見積もり | `libwebp`（`webp-encode`）による品質 90 WebP 符号化 | `HTMLCanvasElement.toBlob('image/webp', 0.90)` による WebP 符号化 |
| **編集履歴・セッション状態** | `sheet-app::Session` の純粋状態・Undo/Redo・`dirty`・世代管理・`open_bytes`・`render_draft_bytes` | 非同期保存ワーカーと `ProcessSaveGate`・`SaveRequest` 配送 | シングルスレッド直接実行（将来 Worker 化は任意） |
| **復旧控え** | `SSSE-DRAFT-2` シリアライズ・デシリアライズ・原本基準照合・件数上限検証 | `RecoveryStore`（NTFS 2 世代交互ファイル・`fsync`・排他ロック） | `localStorage`（オリジン隔離・明示消去ボタン・容量超過保護） |
| **保存・原本保護** | `render_and_verify` による出力再読込検証・読取専用区画不変検査 | 原本同一性・ハードリンク/ジャンクション・`ReplaceFileW(dwReplaceFlags=0)`・`SaveUncertain`・DACL 継承 | Blob 生成＋`<a download>` によるダウンロード開始（「開始済み」表示で確定と区別） |
| **設定永続化** | 設定モデル（3 テーマ・背景モード・起動表示） | `v3` 設定ファイル＋旧版 HKCU 3 キー読取専用移行 | `localStorage`（テーマ・背景設定のみ。起動最大化は対象外） |
| **UI（画面・テーマ・状態）** | `sheet-desktop` の GPUI Kit 6 タブ・3 テーマ・アコーディオン・インライン 3 ペイン比較・IME ガード | 非モーダル比較別窓（`CompareWindow`）、ネイティブファイルダイアログ、単一 EXE 埋込狐アイコン | 単一 `<canvas>` 固定（インライン比較を標準採用）、日本語サブセット OFL フォント同梱、ブラウザ控え消去ボタン |

### 6.2 追加工数見積もり（案 A 対 案 B）

#### 見積もりの前提と精度

- 起点: R4-G2 正式合格基点（`022bb07`）以降の残工程。R1-B〜R4-G2 実績、および今回完了した改名・`nameReading` 製品実装・Wasm 試作の実績工数は含めず、二重計上しない。
- 単位: 1 人日＝実働 8 時間（人間作業換算。R2 計画 `r2-ui-and-plan.md` と同一尺度）。
- 除外項目: 権利交渉、機材調達、PWA・Service Worker・オフライン起動保証、スマートフォン専用 UI・タッチ最適化、自己更新機能。
- 精度と不確実性: 試作で GPUI Kit の Wasm 描画と G2 までの画面共通化は確認済みである。一方、物理日本語 IME の変換・候補位置、G3〜G5 のドラッグ＆ドロップ代替・画像切抜ダイアログのブラウザ挙動、日本語サブセットフォントの最適化は未実測であり、その変動を悲観値へ織り込んでいる。

#### 工程別の工数比較表（単位: 人日）

| 残工程 | 案 A: Windows のみ（楽観 / 標準 / 悲観） | 案 B: Windows＋Web 同時（楽観 / 標準 / 悲観） | 純増 `B - A`（楽観 / 標準 / 悲観） | 主な追加作業（案 B） |
|---|---:|---:|---:|---|
| **Web 基盤・G1〜G2 製品化追いつき** | `0.0` / `0.0` / `0.0` | `5.5` / `8.5` / `13.5` | `+5.5` / `+8.5` / `+13.5` | 日本語サブセット OFL フォント同梱・全角記号豆腐解消、物理日本語 IME 実機検証、Web 控え消去 UI・CSP 整備、Web ビルド/CI 自動化 |
| **残 R4-G3〜G5（Tab 3〜6・ダイアログ・AUD-94/95）** | `21.0` / `32.0` / `46.0` | `29.5` / `45.0` / `66.0` | `+8.5` / `+13.0` / `+20.0` | 共通 GPUI Kit 画面に対する Web 固有橋渡し（DnD/キー並替、Canvas WebP 切抜連携、Markdown ファイル読込/書出、保存開始案内、ブラウザ予約キー代替） |
| **R5 総合検証（同等性・性能・互換）** | `14.0` / `20.0` / `30.0` | `19.5` / `28.5` / `43.0` | `+5.5` / `+8.5` / `+13.0` | Chrome/Edge/Firefox 3 ブラウザ実機検証、Windows↔Web 全 9 区画往復一致、外部通信 0 監査、初回転送容量・Web メモリ実測 |
| **R6 配布準備・供給網検査** | `7.0` / `10.0` / `15.0` | `10.5` / `15.5` / `23.5` | `+3.5` / `+5.5` / `+8.5` | GitHub Pages 静的配信構成、Wasm/JS/フォントの SBOM・NOTICE・AGPL ソース取得導線の照合、非公開時誤発火防止テスト |
| **R7 正式公開・切戻し確認** | `3.0` / `5.0` / `8.0` | `4.5` / `7.5` / `12.0` | `+1.5` / `+2.5` / `+4.0` | Releases＋Pages 同時公開リハーサル、部分失敗時の切戻し手順検証、両版の公開案内・利用環境差異ドキュメント整備 |
| **残工程 合計（人日）** | **`45.0` / `67.0` / `99.0`** | **`69.5` / `105.0` / `158.0`** | **`+24.5` / `+38.0` / `+59.0`** | — |
| **増加率 `(B - A) / A × 100`** | 基準（`0.0%`） | — | **`+54.4%` / `+56.7%` / `+59.6%`** | 参考: 案 3（HTML/TS 別 UI）ではさらに +25〜+45 人日増（増加率 約 95〜110%）の見込み |

#### 工数（人日）と暦日（週・か月）の区別

単独作業＋独立監査の待ち時間を含めた暦日換算の目安は以下のとおりである（実働 5 人日/週換算、独立監査・開発者レビュー待ちの暦日バッファを別枠で加算）。

| 指標 | 案 A（Windows のみ） | 案 B（Windows＋Web 同時） | 差 |
|---|---:|---:|---:|
| 実行工数（標準） | `67.0 人日`（約 13.4 週） | `105.0 人日`（約 21.0 週） | `+38.0 人日`（+7.6 週） |
| 暦日見込み（監査待ち込み・標準） | **約 3.5〜4.5 か月** | **約 5.5〜7.0 か月** | **+2.0〜+2.5 か月** |

### 6.3 進め方 2 案の日程比較とクリティカルパス

| 比較項目 | 進め方 1: Web を G2 まで追いつかせてから G3〜G5 を並行実装（**推奨**） | 進め方 2: Windows 版を G5 まで完了してから Web 版を一括追従 |
|---|---|---|
| クリティカルパス | 日本語フォント・物理 IME 先行確認 → G2 Web 製品化 → G3〜G5 並行実装 → R5 総合検証 → R6/R7 同時公開 | G3〜G5 Windows 実装 → Web 一括移植・G3〜G5 手戻り修正 → R5 総合検証 → R6/R7 同時公開 |
| 利点 | タブ実装のたびに Web 制約（単一窓・ファイル選択・画像・予約キー）を即時吸収でき、後戻りが最小 | Windows 版単独の進捗が見やすく、途中で案 A へ切り替える判断を遅らせやすい |
| リスク | 初期に 5.5〜13.5 人日の先行投資が入る | G3〜G5 の UI 設計が Windows 依存へ偏り、後段の Web 移植で大規模な手戻りが発生しやすい |

#### 開始・合格・先送り条件

- 案 B の本格開始条件: (1) 日本語サブセット OFL フォント同梱で全角記号の豆腐が 0 件かつ初回 gzip 10 MiB 以内、(2) Chrome/Edge/Firefox の実機で物理日本語 IME（変換・確定・取消）に文字消失・二重入力がないこと、(3) `NR-08` 往復一致と外部通信 0 件の維持。
- Web 同時公開の先送り（案 A 切替）条件: 物理日本語 IME や単一キャンバス上の重大な操作阻害が `gpui_platform_web` 起因で 5 人日以内に解決できない場合、または配布フォント・ライセンスに未解決の阻害が生じた場合は、v3.0.0 を Windows 版単独公開へ切り替え、Web 版を v3.1.0 へ分離する。

---

## 7. 統一試験計画・同時公開運用・ライセンスおよび GitHub Pages 適合確認

### 7.1 統一試験計画（共通 / Windows / Web / 往復一致）

| 試験区分 | 主な対象・検証観点 | 実行環境・CI 分離 |
|---|---|---|
| **共通試験（`sheet-core`・`sheet-app` 純粋ロジック）** | 全 9 区画＋`nameReading` 解析・局所パッチ、重複キー、319 件合成回帰、3 カタログ、展開前画像上限、AI Markdown v2、新規シート生成、`SSSE-DRAFT-2` 往復、`NR-01`〜`NR-08` | Windows CI 常時実行（`rust-product-verify`）＋`wasm32-unknown-unknown` コンパイル検査（`wasm-prototype-verify`、非公開） |
| **Windows 固有試験** | 実 NTFS 原本保護（ハードリンク・ジャンクション・共有ロック・制限付き DACL）、`ReplaceFileW` 部分失敗・`SaveUncertain`、2 世代ファイル復旧と子プロセス異常終了、HKCU 読取移行、非モーダル比較別窓実二窓、単一 EXE 隔離起動・PE/DLL 検査・変異試験 | Windows CI（`rust-product-verify`）＋ローカル Windows 11 x64 実機（実窓・物理 IME・3 倍率×3 テーマ目視・オフライン隔離） |
| **Web 固有試験** | GitHub Pages サブパス配信、COOP/COEP なし、厳格 CSP、Chrome/Edge（WebGPU）・Firefox（WebGL2）起動、外部通信 0・サーバー送信 0、XSS 非発火、Canvas WebP 品質 90 生成、インライン 3 ペイン比較、`localStorage` 復旧控え作成/消去/容量超過、初回転送サイズ・物理日本語 IME | 非公開 Wasm CI（コンパイル・静的構成検証）＋自動ブラウザ検証スクリプト＋デスクトップブラウザ実機手動試験 |
| **Windows↔Web 往復一致試験** | 同一合成シートを Windows→Web→Windows および Web→Windows→Web で往復編集し、未編集区間・未知キー・改行混在・`nameReading`・読取専用区画の完全一致を照合（`NR-08` を G3〜G5 で全 9 区画へ拡張）。**`AUD-130` 検証範囲区分**: (1) Windows 原生ファイル保存経路、(2) Windows 上の portable メモリ経路（`open_bytes`/`render_draft_bytes`、`g3d_02`）、(3) `wasm32-unknown-unknown` コンパイル確認、(4) Chrome/Edge/Firefox 既存 Wasm 試作試験、(5) 将来の実ブラウザ上での全タブ統合操作（**未実施・Web 本格実装範囲**）を混同せず区別する | `cargo test`（`nr_08`・`g3d_02`）＋ブラウザ検証スクリプトによる SHA-256 突き合わせ（(5) は Web 本格実装時） |

### 7.2 GitHub Releases と GitHub Pages の同時公開・切戻し運用

#### 同一タグからの同時生成と公開順序

検証済みの `main` コミットへ正式タグ（例: `v3.0.0`）を打ち、Windows 単体 EXE（＋ガイド＋`SHA256SUMS.txt`）と Web 版静的配信一式を同一タグから生成する。公開は次の 4 段階で進め、両版のバージョン表記と互換仕様を一致させる。

1. 公開前チェック（全 CI・供給網・SBOM・NOTICE・AGPL 対応ソース照合）を完了し、正式タグを作成する。
2. GitHub Releases を Draft 状態で作成し、Windows 配布物と `SHA256SUMS.txt` をアップロードしてハッシュを照合する。
3. GitHub Pages ワークフローを実行して Web 版をデプロイし、公開 URL での起動・バージョン表記・外部通信 0 を確認する。
4. Web 版の正常稼働を確認してから GitHub Releases を公開（Publish）し、両版同時公開を完了する。

#### 部分失敗時の切戻しとバージョン不一致の抑止

- Pages 側が失敗した場合: GitHub Releases を Draft のまま停止し、原因修正後に再検証する（利用者に片側だけが見えない状態を保つ）。
- Releases 公開直後に Web 側で重大不具合が見つかった場合: Pages を直前の安定タグへ即時再デプロイする（初回 v3.0.0 で前版がない場合は、一時的に Pages 公開を停止またはメンテナンス告知へ差し替え、Releases 側に一時停止と Windows 版利用案内を追記する）。
- バージョン不一致の抑止: Web 版の画面下部と Windows 版の設定画面の双方にビルド元タグと短縮 SHA を表示し、公開確認手順で一致を照合する。

### 7.3 ライセンス・第三者資材・GitHub Pages 利用条件の確認（確認日: 2026-12-29）

一次情報に基づき、Windows 版と Web 版を同時公開する際の法務・配布条件を整理した。

| 対象 | 適用条件・一次情報 URL（確認日: 2026-12-29） | v3.0.0 での具体的対応 |
|---|---|---|
| **新規自作 Rust 製品コード（Desktop / Web 共通）** | GNU AGPL v3.0 only（[GNU 公式本文](https://www.gnu.org/licenses/agpl-3.0.html)、[SPDX](https://spdx.org/licenses/AGPL-3.0-only.html)） | Windows 単体 EXE および Web 版（ブラウザへ伝達する Wasm/JS 実行形式）の双方がオブジェクトコード伝達（第 6 条(d)）に該当する。公開タグに対応する完全ソース・ビルド手順・ロックファイル・第三者通知の未認証取得先をリリースノートおよび Web/Desktop のバージョン情報画面へ明記する。Web 版はサーバー処理を持たない静的クライアントだが、改変版をネットワーク越しに運用する第三者のため、UI 内にライセンス表示とソース取得リンクを常設し第 13 条の要件にも整合させる |
| **既存 MIT 資産・任意声明** | ルート `LICENSE`（[MIT](https://opensource.org/license/mit)）、`REQUESTS.md` | ルート `LICENSE`・Python v2.3.0・`experiments/` 既存試作の MIT 許諾は変更しない。`REQUESTS.md` は作者の任意のお願いにとどめ、AGPL 本文や第三者通知へ混ぜない |
| **Wasm・GPUI 第三者クレート** | `gpui-kit` / `gpui-component` / `gpui` / `gpui_platform_web`（Apache-2.0）、`wasm-bindgen` / `web-sys` / `js-sys` / `image`（MIT OR Apache-2.0）、`libwebp-sys`（MIT ラッパー＋上流 `libwebp` BSD-3-Clause、Windows 版のみ） | `cargo about`＋上流ソース照合により Windows 版・Web 版それぞれの第三者通知（`THIRD_PARTY_NOTICES`）を生成し、Web 版にも静的テキストとして同梱・リンクする |
| **Web 版同梱フォント（本番候補）** | SIL Open Font License 1.1（[SIL OFL 公式](https://openfontlicense.org/)） | OFL 1.1 は静的配信・サブセット化を許可するが、著作権表示と OFL 本文の同梱、およびサブセット化時に予約フォント名（Reserved Font Name）を使用しない条件を満たす必要がある。選定フォントごとに予約名の有無を確認し、第三者通知へ全文を収録する |
| **GitHub Pages 利用条件** | [GitHub Pages の制限](https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits)、[GitHub 利用規約](https://docs.github.com/en/site-policy/github-terms/github-terms-of-service) | 公開サイト容量目安 1 GB・月間帯域目安 100 GB・1 時間あたりビルド 10 回・単一ファイル 100 MB の範囲に対し、本試作の静的配信一式は約 20 MB（gzip 約 6 MiB）で十分余裕がある。サーバー処理・利用者データ収集を一切行わない静的クライアント配信であり、規約上の禁止用途に該当しない。また、試作ブランチの push で Pages 公開ワークフローや既存の配布ビルドが自動起動しないことを `.github/workflows/{ci.yml,rust-product.yml}` で確認済みである |

---

## 8. 2027-01-02 追補: Web 版製品化マトリクス・`wasm32` 実行時ハザード監査・計画更新

> **履歴保持注記**: 上記 §1〜§7 の基点 `022bb07`（`R4-G2` 直後）当時の記録・見積もり（「進め方 1: G2 Web 追いつき後に G3〜G5 並行」／案 B +38.0 人日）は改変せず保持する。

その後の開発は Windows 先行で進み、`R4-G3`（`ba44a58`）・`R4-G4a`（`aea1764`）・`R4-G4b`（`4151998`）が正式合格し、`R4-G4c`（Tab 6）もローカル実装段階へ到達した。一方、`experiments/wasm-gpui` の試作は Tab 1〜2 のみに留まっている。

最新の **19 領域 × 9 区分パリティ表**、実ソース確認済みの **`wasm32` 実行時パニック候補（`sheet-app/src/session.rs:2318` `SystemTime::now()` / `:3648-3663` `SystemTime::now()`・`process::id()`・`RandomState` および `recovery.rs:218` `process::id()`）**、**更新版ロードマップ 3 案比較**、および Web 製品化の不変前提条件は、新設した [web-productization-matrix.md](web-productization-matrix.md) を正本として参照すること。Web 製品 GUI の新規実装・公開方針確定・GitHub Pages 有効化・リポジトリ改名は引き続き未承認・未着手である。
