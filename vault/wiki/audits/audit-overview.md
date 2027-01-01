---
title: "AUD-01〜132 全体台帳"
type: concept
status: active
generated: 2026-12-26
tags:
  - audits/overview
  - aud/01-46
sources:
  - id: trial-md
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/18c410a276e1819d6c4476f374b084ab9fec6c32/docs/rust-migration/trial.md"
  - id: r2-design
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/18c410a276e1819d6c4476f374b084ab9fec6c32/docs/rust-migration/r2-design.md"
  - id: commit-135d070
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/135d070"
---

# AUD-01〜132 全体台帳

確認日: 2027-01-01（R4-G2 `022bb07`・R4-G3a `139885d`・R4-G3b `5212645`・R4-G3c `991891b`・**R4-G3d 自動統合検証合格／R4-G3 条件付き合格基点 `4e0db0eb996a24aec9a906aabf68d0a565a8b660`**［PR 検証 SHA `5f13f808`、CI #71 `53103522081` / #72 `53103525832` / #126 `53103525833`］・**`AUD-130`〜`132` 限定補完ローカル検証済み `7ac582e`／push 後 CI・GPT 独立再監査待ち**）。過去の監査番号のうち、公開リポジトリの追跡済み文書またはコミット履歴から根拠を確認できる範囲だけを記載する。公開根拠が不足している番号は推測せず、欠落範囲として明示する。

## 監査フェーズ別サマリー

| 範囲 | 対象工程 | 主な公開根拠（コミット / 文書） | 現在の状態 | 詳細ノート |
|---|---|---|---|---|
| `AUD-01`〜`09` | R1-B 段階5 | `trial.md`、`reproduce.md`、段階5修正コミット群 | R1-B 段階5 正式合格済み（2026-12-26）。`AUD-04`・`06` は公開文書上に番号単体の個別記録なし | 本ノート下表 |
| `AUD-10`〜`17` | R1-B 段階6〜8 | `trial.md`、`8095e2b`（段階6〜8合格記録） | 段階6〜8 正式合格済み。`AUD-10`・`12`・`15`・`16`・`17` は公開文書上に番号単体の個別記録なし | 本ノート下表 |
| `AUD-18`〜`25` | R1-B 性能・代表画面 | `1c87fd2`・`bf5edcd`・`644179c`、`trial.md` | 版C正式合格・版D参照版として R1-B 完了。`AUD-19` はコミット題名のみ公開根拠あり | 本ノート下表 |
| `AUD-26`〜`33` | R1-B 完了・R2 開始 | `d04bc38`・`16b7851`・`135d070`、`trial.md` | R1-B 試作範囲で正式合格済み（後続の CI 自己試験は AUD-41 参照） | 本ノート下表 |
| `AUD-34`〜`40` | R1-B 自己試験・R2 設計 | `49ab59a`・`09d1a7d`・`1736852` | 修正済み・独立再監査で AUD-41〜46 が追加指摘 | [AUD-34〜40 記録](AUD-34-40.md) |
| `AUD-41`〜`46` | R1-B CI・R2 補完 | `fc59dc3`・`2753433`・`18c410a`・`20750f8` | AUD-41 は `20750f8` の [Rust R0 #28 (`51910577203`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51910577203) 全 4 ジョブ成功で解決済み。AUD-42〜46 は R2 設計として正式合格（製品試験は R3-S1 対象） | [AUD-41〜46 記録](AUD-41-46.md) |
| `AUD-47`〜`52` | Vault 整合性・保存段階 8 統一 | `3a7a479`・`64bb3a6`・`scripts/check_vault_consistency.py`・`vault/` | GPT 監査で AUD-47〜49・51 修正と AUD-52 設計が合格。AUD-50 は現行内容一致を確認し検査不足を AUD-53 へ移管 | [AUD-47〜52 記録](AUD-47-52.md) |
| `AUD-53`〜`54` | ID 単位双方向検査・状態同期 | `f3d3f16`、`scripts/check_vault_consistency.py`・正本・`vault/` | **AUD-53 は GPT 独立監査合格**。AUD-54 の残件（AGPL 未発効記述等）は AUD-62 で修正 | [AUD-53〜54 記録](AUD-53-54.md) |
| `AUD-55`〜`56` | 公開用成果物サニタイズ・製品用 CI | `553f55f`・`0290fe5`・`11fd35a`、`scripts/sanitize_rust_audit.py`・`.github/workflows/rust-product.yml` | Rust Product CI #5・#6 で 18 試験合格・成果物 20 件 SHA 一致確認。残件（NOTICE 厳密照合・動的 Job Summary・必須試験名検査）を AUD-61 で修正 | [AUD-55〜56 記録](AUD-55-56.md) |
| `AUD-57`〜`62` | 保存先保護・実世代管理・障害試験・v2.3.0 固定・CI/監査強化・文書同期 | `f33219f`・`c0396e6`・`2a5e2b7`・`af3d275`・`84bb9ec`・`190f35b` | **AUD-59〜62 は GPT 独立監査合格**。AUD-57 残件を AUD-65、AUD-58 残件を AUD-63・64 へ移管 | [AUD-57〜62 記録](AUD-57-62.md) |
| `AUD-63`〜`65` | 結果反映前 Undo 未保存判定・保存要求識別/所有権・初回原本フルメタデータ照合 | `70c677c`・`5e73cfd`・`ff99ed2`・`b5bcd8d`・`d31748e` | **GPT 独立監査合格・R3-S1 正式合格**（Rust Product CI #9・#10 全 31 試験合格、通常 CI #95 Python 996 試験合格） | [AUD-63〜65 記録](AUD-63-65.md) |
| `AUD-66`〜`68` | 誤配送回収（R4 継続）・原本読込競合記述（AUD-67 確認済み）・Node.js 20 警告（AUD-68 確認済み） | `ee33642`・`de0d19c`・`platform/windows.rs`・`.github/workflows/rust-product.yml` | AUD-67・68 は基点 `5225813`（CI #11・#12）で確認済み、AUD-66 は R4 実装前まで継続 | [AUD-66〜68 記録](AUD-66-68.md) |
| `AUD-69`〜`71` | 保存後 Undo・遅延スキル保存（AUD-69）、S2-12 比較拡張（AUD-70）、Vault S2 機械検査拡張（AUD-71） | `2b382c5`・`7271e01`・`session.rs`・`s2_session_multi_section.rs` | AUD-69 の通常スキル・思い出・遅延保存・複数区画回帰は基点 `7271e01`（CI #13・#14・#97）で確認済み。ID 修復経路は AUD-72 へ分離。AUD-70・71 は R3-S3 初期移管を維持 | [AUD-69〜71 記録](AUD-69-71.md) |
| `AUD-72` | スキル ID 修復時の履歴整合・同一枠非再採番・保存後 Undo 保護 | `9046ec9`・`39490bc`・`docs/adr/0003-classify-skills-and-repair-ids-conservatively.md` | **正式採用・R3-S2 正式合格**（CI #15・#16 各 47 件成功、成果物 20 件 SHA 一致、CI #98 Python 498×2 成功）。追加試験 AUD-73 は基点 `fc04c0f`（CI #17・#18）で回帰維持確認済み | [AUD-72 記録](AUD-72.md) |
| `AUD-74`〜`76` | `voiceId`/`subIcons` 同時削除（AUD-74）、`subIcons` 読込検証と未知キー保持（AUD-75）、S2/S3 関数名機械照合の R3-S4 移管（AUD-76）＋案 A 承認・S3-09 | `f683875`・`4d788f5`・`95bec70`・`e3e25ea` | 基点 `e3e25ea`（CI #19・#20 各 57 件成功・成果物 20 件 SHA 一致、CI #100 Python 498×2 成功）で AUD-74・75・S3-09 変換経路を確認済み。AUD-76 は R3-S4 初期へ移管済み | [AUD-74〜76 記録](AUD-74-76.md) |
| `AUD-77`〜`79` | 画像パイプライン 256 MiB 段階別見積もり整合（AUD-77 確認済み・R3-S3 正式合格）、上流 `libwebp` 権利表示・PE/WebP 成果物化（AUD-78 確認済み）、`MemoryLimitExceeded` 型識別補強（AUD-79 確認済み） | `4ab82f6`・`cfd9de3`・`ff5c77b`・`c97d515`・`d6ab35e`・`8750dad` | 基点 `8750dad`（CI #23・#24 各 63 件成功・成果物 22 件 SHA 一致）で AUD-76・78・79 確認済み・**R3-S4 正式合格**（製品バイナリ配布前再確認を継続） | [AUD-77〜78 記録](AUD-77-78.md) |
| `AUD-80` | 旧形式 Markdown 性格枠番号の `usize` 超過（`18446744073709551616`）を省略連番扱いせず `personality-slot-range` エラーで拒否 | `f3b2b77`・`markdown.rs`・`s4_markdown_and_new_sheet.rs` | **独立監査確認済み（`a218bdb`、CI #25・#26）** | `docs/rust-migration/r3-s5-plan-and-matrix.md` |
| `AUD-81`・`83` | 変異試験のビルド入力隔離・無変異基準・厳格判定（AUD-81）、読取不能スロット保護と 16 MiB 上限明記（AUD-83） | `3e17107`・`5808c28`・`5a80588`・`run_r3_s5_mutation_audit.py`・`recovery.rs` | **独立監査確認済み（`5a80588`、CI #27・#28）**（旧 `a218bdb` 4/4 は引き続き合格根拠から除外） | `docs/rust-migration/r3-s5-plan-and-matrix.md` |
| `AUD-82` | 復旧控えの `Session` 全編集可能区画（名前・プロフィール・能力値・スキル・性格・思い出）復旧・基準照合・原子的検証・子プロセス異常終了・AUD-38 | `5808c28`・`b40266b`・`23c3c8b`・`session.rs`・`s5_recovery_settings_and_faults.rs` | **独立監査確認済み・R3 正式合格（`23c3c8b`、CI #29・#30 各 69 件合格）**（過去保留履歴: `5a80588` 時点） | `docs/rust-migration/r3-s5-plan-and-matrix.md` |
| `AUD-84`〜`86` | 変異レポート `failure_summary` ソース位置追加と絶対パス除去（AUD-84）、`RecoveryStore` 同一インスタンス再試行（AUD-85）、復旧件数事前検証・厳格文字列デコード（AUD-86） | `f98ab5e`・`4bb977b`・`run_r3_s5_mutation_audit.py`・`session.rs`・`r4_initial_remediations.rs` | **独立監査確認済み（`4bb977b`、CI #31・#32 各 73 件合格）** | `docs/rust-migration/r4-g1-plan-and-matrix.md` |
| `AUD-87`〜`88` | 起動時表示設定の主窓 `WindowOptions` 反映（AUD-87）、許諾済みローカル背景画像の実検出/描画と HC 強制非表示/復帰復元（AUD-88）＋AUD-66 取消要求誤配送回収 | `fde19f9`・`f3163e9`・`24692b7`・`dispatcher.rs`・`background.rs`・`main.rs` | **独立監査確認済み（`24692b7`、CI #33・#34 各 77 件合格）** | `docs/rust-migration/r4-g1-plan-and-matrix.md` |
| `AUD-89` | `cargo audit` 保守終了警告 5 件（Windows 有効 `paste`・`ttf-parser` 優先、非 Windows 3 件）の依存元・更新可否追跡 | `docs/rust-migration/r4-g2-plan-and-matrix.md` | **独立監査確認済み（`1a8a455`、追跡開始・R6 配布前再確認）** | `docs/rust-migration/r4-g2-plan-and-matrix.md` |
| `AUD-90` | 背景画像の実ぼかし（`fast_blur`）・`BackgroundMode::Image` 実窓検証・G1 §3 訂正・キー＋アクション対照検査 | `9530105`・`3476010`・`background.rs`・`main.rs` | **独立監査確認済み（`1a8a455`、CI #35・#36 各 80 件合格、目視は未判定）** | `docs/rust-migration/r4-g2-plan-and-matrix.md` |
| `AUD-91`〜`93` | 通常起動「開く…」単独有効化・読込保護・全 7＋6 項目往復（AUD-91）、比較別窓トークン管理・実二窓フォーカス中 `Ctrl+Z`/`Ctrl+Y` 共有（AUD-92）、両窓共有 IME 変換対象ロックと取消・単一確定（AUD-93） | `60fe9b1`・`022bb07`・`shell.rs`・`g2_editor.rs`・`lib.rs` | **独立監査確認済み・R4-G2 正式合格（`022bb07`、CI #37・#38 各 83 件合格、CI #109 Python 498×2 合格）** | `docs/rust-migration/r4-g2-plan-and-matrix.md` |
| `AUD-94` | 比較別窓を OS の閉じるボタンや `Alt+F4` で閉じた後の再表示と、古いハンドルの扱い（強参照リークを `WeakEntity`＋`detached_compare_mirror`＋`cx.defer` で解消、遅延イベントのトークン検証、主窓閉窓カスケード） | `c0046cb`・`c385f9e`、`rust/crates/sheet-desktop/src/{g2_editor.rs,lib.rs}` | **コード・CI 自動試験範囲で独立監査合格（`c385f9e`、CI #49/#50）**（Windows 実窓自動はローカル合格報告、実窓手動確認は `未判定`） | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-95` | CI と実窓試験の実行区分、IME 変換中のメインウィンドウ閉窓保護（非再入 `MainCloseGuardState`・`on_window_should_close`・`alt-f4` `CloseWindow`/`QuitApp`・試験区分マトリクスと追試手順） | `c0046cb`・`c385f9e`、`rust/crates/sheet-desktop/src/{g2_editor.rs,lib.rs}`・`docs/rust-migration/r4-g3-plan-and-matrix.md` | **コード・CI 自動試験範囲で独立監査合格（`c385f9e`、CI #49/#50）**（Windows 実窓自動はローカル合格報告、物理日本語 IME は `未判定`） | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-96` | `RUSTSEC-2026-0724`（`zbus 5.19.0`・`gpui` の `6.6.0`）の最小パッチ更新（`rust`・`experiments/{gpui,egui,slint}`）と `scripts/check_cargo_audit.py` による終了コード保持・異常区分 | `3744fca`、`rust/Cargo.lock`・`experiments/{gpui,egui,slint}/Cargo.lock`・`scripts/check_cargo_audit.py`・`.github/workflows/rust-product.yml` | **正式合格済み（`6f883c3`、CI `52462212185`/`52462219413`/`52462212163`）**（脆弱性 0 件、unmaintained 警告 5 件） | `docs/rust-migration/v3-wasm-plan-and-report.md` |
| `AUD-97` | Wasm 試験の厳格非ゼロ終了化（欠落・不一致・1 バイト差）、Chrome/Edge 実画面入力（`uiInputMode`）とテスト API（`apiMode`）分離、Firefox 個別検証、非公開 Wasm CI ビルド/検証 | `346fbff`・`0a50747`・`74e2b6c`・`1effdda`、`rust/crates/sheet-app/examples/generate_wasm_fixture.rs`・`experiments/wasm-gpui/{verify_browsers.mjs,verify_firefox.mjs,src/lib.rs,web/app.js}`・`.github/workflows/rust-product.yml` | **独立監査合格（`1effdda`、CI `52470818212`/`52470827454`）**（`6f883c3` での Firefox 失敗履歴を解消。物理 IME・標準プロファイル実機合格には広げない） | `docs/rust-migration/v3-wasm-plan-and-report.md` |
| `AUD-98` | `AUD-94`・`AUD-95` 移管記録の誤記訂正（原典の 2 件へ戻し、表示文言・未接続タブ表記を別件分離） | `6f883c3`、`docs/rust-migration/{r4-g2-plan-and-matrix.md,v3-wasm-plan-and-report.md,README.md}`・`docs/HANDOFF.md`・`vault/` | **正式合格済み・維持（`6f883c3`・`1effdda`）** | `docs/rust-migration/r4-g2-plan-and-matrix.md` |
| `AUD-99` | Firefox CI 起動タイムアウト原因調査、段階別起動テレメトリ・有界 WebGPU/WebGL2 事前プローブ、一時プロファイル `user.js` ソフト WebGL 設定、4 状態判定（`PASS`/`FAIL`/`BLOCKED`/`SKIPPED`）、`unwrapBidiEval`、必須ブラウザ化（`--allow-missing-browser` 廃止） | `0a50747`、`experiments/wasm-gpui/{src/lib.rs,web/app.js,verify_firefox.mjs,verify_browsers.mjs}` | **独立監査合格（`1effdda`、Chrome 17/17・Edge 17/17・Firefox 16/16 両実行合格）**（`6f883c3` 18 件失敗の根本原因は未確定） | `docs/rust-migration/v3-wasm-plan-and-report.md` |
| `AUD-100` | Wasm ブラウザ独立実行・直後終了コード保持、`scripts/package_wasm_audit.py`（代替 JSON・禁止文字列検査・`SHA256SUMS.txt`・`--enforce`）、`if: always()` Artifact 保全、`scripts/test_wasm_audit_negative.py`（8 ケース否定試験＋ワークフロー検査） | `74e2b6c`、`scripts/{package_wasm_audit.py,test_wasm_audit_negative.py}`・`.github/workflows/rust-product.yml` | **前回要求範囲合格・維持（`1effdda`・`cc9529c`）**（`cc9529c` で実際の否定試験 Case 7 失敗時の Artifact 保存・失敗伝播を確認。ブラウザ本試験失敗時の実 CI 検証とは区別） | `docs/rust-migration/v3-wasm-plan-and-report.md` |
| `AUD-101` | `.github/workflows/rust-r0.yml` の `on: workflow_dispatch:` 限定化、`experiments/{iced,egui,slint,gpui}` と各 `Cargo.lock` の無変更保持 | `74e2b6c`、`.github/workflows/rust-r0.yml` | **独立監査合格・維持（`1effdda`・`cc9529c`、自動起動なし）**（既定ブランチ未反映のため手動起動未確認） | `docs/rust-migration/v3-wasm-plan-and-report.md` |
| `AUD-102` | 必須試験 ID 集合（Chrome 17・Edge 17・Firefox 16）、件数/重複/型/未知状態/`checkCounts`/`checksPassed`/`overallStatus` 照合、`schemaVersion`/`executionEnvironment`/呼び出し元期待 `commitSha`、API/UI 出力一致矛盾（`fixture_manifest.json` 照合） | `e8c6f10`・`cc9529c`、`scripts/{package_wasm_audit.py,test_wasm_audit_negative.py}`・`.github/workflows/rust-product.yml` | **当初要求範囲で独立監査合格（`cc9529c`、CI #45 `52505461904` / #46 `52505470997`）**（自己試験 `16/16`・CLI `8/8`・ID 同期 `1/1`） | `docs/rust-migration/v3-wasm-plan-and-report.md` |
| `AUD-103` | クリーン `--raw-dir`→`--pub-dir` 分離、正常 5 点/ビルド失敗 4 点許可集合、`SHA256SUMS.txt` 完全性（空・欠落・重複・不正・自己ハッシュ・一覧外・絶対パス・親参照・下位フォルダ・シンボリックリンク拒否・再計算）、公開前禁止情報検査と漏えい時非配置 | `e8c6f10`・`cc9529c`、`scripts/{package_wasm_audit.py,test_wasm_audit_negative.py}`・`.github/workflows/rust-product.yml` | **当初要求範囲で独立監査合格（`cc9529c`、CI #45 `52505461904` / #46 `52505470997`）**（自己試験 `13/13`［Windows 権限制約で symlink は模擬］・CLI `8/8`・WF 検査 `1/1`） | `docs/rust-migration/v3-wasm-plan-and-report.md` |
| `AUD-104` | 既存否定試験 Case 7 の回帰（旧 `work/wasm-verify/browser-audit-report.json` 依存と合成 Chromium＋実 `fixture_manifest.json` 混在・Firefox SHA/env 不一致）を自己完結型合成試験へ改修＋同一生成元統合試験・混在/不一致拒否追加 | `0ee6788`・`46c66fc`、`scripts/test_wasm_audit_negative.py` | **独立監査合格（`46c66fc`、CI #47 `52513321078` / #48 `52513326650`）**（`baseline=8/8, aud104_reg=3/3`、クリーン相当・不正旧レポート残存環境で独立実行確認済み） | `docs/rust-migration/v3-wasm-plan-and-report.md` |
| `AUD-105` | `enforce_audit()` の `wasm-verification-summary.json` と再検証結果の型厳密照合（`requiredBrowsers`・`requiredCheckCountsByBrowser`・ブラウザ別 `browser`/`overallStatus`/`checksPassed`/`checkCounts`/`exitCode`/`integrityErrors`/`outputComparison`/`uiInputComparison`、`bool` と `int` を分離） | `0ee6788`・`46c66fc`、`scripts/{package_wasm_audit.py,test_wasm_audit_negative.py}` | **独立監査合格（`46c66fc`、CI #47 `52513321078` / #48 `52513326650`）**（自己試験 `aud105=14/14`・CLI 否定試験 `aud105_cli=14/14`、実 Artifact 改変既知 4 ケース拒否を独立確認済み） | `docs/rust-migration/v3-wasm-plan-and-report.md` |
| `AUD-106` | スキル編集基盤の不足（高・R4-G3a）: `sheet-core` `CharacterSheetDraft` が既存 `Original`/`OriginalNeedsIdRepair` 編集と固定長並替に限定され、デフォルト適用・空枠編集・末尾未使用枠追加・連続追加・中間/末尾削除・可変長並替・保護置換・ID 修復が未対応 | `69f3962`・`ffd243c`・`da900cb`・`139885d`、`rust/crates/sheet-core/src/{sheet.rs,patch.rs}`・`rust/crates/sheet-core/tests/g3a_skills_draft.rs` | **正式合格（`139885d`、CI #55/#56 成功）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-107` | 復旧・Undo/Redo の件数固定制約（高・R4-G3a）: `sheet-app` `Session` の復旧適用・`rebuild_draft` が `baseline` と同一件数・同一 ID/分類・`edit_original_skill()` 再適用を前提としており、可変長編集と pending カタログ管理が未対応 | `7f46cf1`・`81403ff`・`ce0a0ba`・`139885d`、`rust/crates/sheet-app/src/{session.rs,session_skills.rs,lib.rs}`・`rust/crates/sheet-app/tests/g3a_session_skills_and_recovery.rs` | **正式合格（`139885d`、CI #55/#56 成功）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-108` | 読取専用スキル区画と他区画の復旧（高・R4-G3a）: `replay_skills_into_draft()` 末尾が恒等順列でも `draft.reorder_skills()` を呼び、読取専用スキル区画がある場合に他区画復旧まで拒否する可能性 | `81403ff`・`d7ef8c4`・`da900cb`・`139885d`、`rust/crates/sheet-app/src/session_skills.rs`・`rust/crates/sheet-app/tests/g3a_session_skills_and_recovery.rs` | **正式合格維持（`da900cb`・`139885d`）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-109` | pending 確定後・複合操作の復旧不整合（高・R4-G3a）: `confirm_pending_default_skill()` の `ReplaceDefault` 変換、中間削除→`edit_empty_skill()` の先行操作欠落、既保存 `Default` への同一項目 pending 再選択（加えて `B7` で Step 3 自動採番と Step 4 既存 `sk2` 衝突） | `ffd243c`・`81403ff`・`d7ef8c4`・`da900cb`・`139885d`、`rust/crates/sheet-app/src/{session.rs,session_skills.rs}`・`rust/crates/sheet-core/src/sheet.rs` | **正式合格維持（`da900cb`・`139885d`）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-110` | 保存後 Undo/Redo と復旧メタデータ（高・R4-G3a）: `rebuild_draft()` が新 `VerifiedBaseline` に整合した `skill_meta` を再構築せず旧メタデータを残す問題 | `81403ff`・`d7ef8c4`・`ce0a0ba`・`139885d`、`rust/crates/sheet-app/src/{session.rs,session_skills.rs}`・`rust/crates/sheet-app/tests/g3a_session_skills_and_recovery.rs` | **正式合格（`139885d`、`AUD-113`/`114` 解消）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-111` | 未編集空き枠のバイト保持（中・R4-G3a）: 可変長スキル HTML 再構築が未編集の未使用枠 `<li>` まで `<li>&nbsp;</li>` へ正規化する問題 | `ffd243c`・`d7ef8c4`・`da900cb`・`139885d`、`rust/crates/sheet-core/src/sheet.rs`・`rust/crates/sheet-core/tests/g3a_skills_draft.rs` | **正式合格維持（`da900cb`・`139885d`）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-112` | 拒否時の Draft 不変性（中・R4-G3a）: `reorder_skills()` 等が入力検証前に `ensure_skill_items()` を呼び、失敗時にも `has_changes()` が `true` になり得る問題 | `ffd243c`・`d7ef8c4`・`da900cb`・`139885d`、`rust/crates/sheet-core/src/sheet.rs`・`rust/crates/sheet-core/tests/g3a_skills_draft.rs` | **正式合格維持（`da900cb`・`139885d`）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-113` | 保存後 Undo における並べ替えの誤拒否（高・R4-G3a）: `rebuild_skills_draft()` の高速経路が同一 index 比較だけで `Original -> OriginalNeedsIdRepair` を ID 修復取り消しと誤判定し、並べ替え後の保存後 Undo を拒否 | `ce0a0ba`・`f1fddf4`・`139885d`、`rust/crates/sheet-app/src/{session.rs,session_skills.rs}`・`rust/crates/sheet-app/tests/g3a_session_skills_and_recovery.rs` | **正式合格（`139885d`、全 24 順列＋ID 修復保護・欠落検出 4/4）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-114` | 同一意味情報を持つスキルの保存後 Undo（高・R4-G3a）: 重複 ID・同一意味情報（未知 JSON キー/HTML 属性のみ差）の並べ替え後、`rebuild_skills_draft()` が意味情報のみで同一 index マッチしてしまい Undo が実質 no-op 化 | `ce0a0ba`・`f1fddf4`・`139885d`、`rust/crates/sheet-app/src/{session.rs,session_skills.rs}`・`rust/crates/sheet-app/tests/g3a_session_skills_and_recovery.rs` | **正式合格（`139885d`、重複 ID/未知情報保持・複数保存往復・欠落検出 4/4）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `PERF-CI-01` | Wasm CI 実行時間改善（性能検討）: 導入前 #51 `15m21s`/#52 `16m53s` → 未命中 #53 `10m17s`/#54 `11m57s` → 命中 #55 `7m02s`/#56 `5m38s` → `493aabb` 未命中 #57 `~16m03s`/#58 `~10m41s` → 命中復帰 #59 `~4m56s`/#60 `~6m33s` → **継続命中 #61 `~5m27s` / #62 `~6m07s`** | `3952ded`・`c1d5992`・`139885d`・`fae1e40`・`466f4f2`・`5212645`、`.github/workflows/rust-product.yml` | **目標達成・完了維持（`139885d`・`fae1e40`・`466f4f2`・`5212645`、恒久保証ではない）** | `docs/rust-migration/v3-wasm-plan-and-report.md` |
| `DOC-01` | `AGENTS.md` の旧工程状態（R4-G2 停止表記）を最新正本参照および現承認状態へ同期 | `dec986d`、`AGENTS.md` | **正式合格（`fae1e40`、CI #57/#58）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `493aabb` | `RUSTSEC-2026-0740` / `RUSTSEC-2026-0741`（`GHSA-v9rf-3vmw-55xv`）への最小限ロックファイルパッチ（`zbus 5.19.2 / 6.10.0`、`zvariant 5.15.2`） | `493aabb`、`rust/Cargo.lock`・`experiments/wasm-gpui/Cargo.lock` | **独立監査合格（`fae1e40`、脆弱性 0/警告 5、`cargo-deny` 合格）** | `docs/rust-migration/README.md` |
| `AUD-115` | キーボードによる検索結果・登録済み枠選択（高・R4-G3b）: 検索結果の上下選択、登録済み 6 枠のキーボード選択/削除、非表示旧候補の `Enter` 誤追加防止、IME 変換確定 `Enter`/上下キー/`絞り込み解除` 保護、スクロール追従 | `8214b67`・`b3ee8be`・`7421865`・`c40e758`・`5212645`、`rust/crates/sheet-desktop/src/{g3b_personalities.rs,g3b_personalities_view.rs,lib.rs}` | **正式合格（`5212645`、CI #61/#62）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-116` | GUI イベント経由の実窓試験補強（中・R4-G3b）: GUI イベント通貫試験・否定試験・選択済み候補での IME 確定 `Enter` 抑止と重複 `Change` ガード・実行区分明確化 | `8214b67`・`b3ee8be`・`7421865`・`c40e758`・`5212645`、`rust/crates/sheet-desktop/src/{g3b_personalities.rs,g3b_personalities_view.rs,lib.rs}`・`scripts/verify_rust_test_results.py` | **正式合格（`5212645`、CI #61/#62）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-117` | 空き枠 DnD 挿入位置の仕様明確化（低・R4-G3b）: 登録済み位置挿入と後方空き枠ドロップ時の連続末尾追加を正本・UI 通知・試験で明確化（スキル区画の明示的空き枠とは別仕様） | `ceceee3`・`8214b67`・`b3ee8be`・`466f4f2`、`rust/crates/sheet-desktop/src/{g3b_personalities.rs,g3b_personalities_view.rs}`・`docs/rust-migration/r4-g3-plan-and-matrix.md` | **正式合格維持（`466f4f2`・`5212645`）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-118` | 検索結果一覧のスクロール追従（中・R4-G3b）: `track_scroll()` 接続先 `catalog_list` 直下へのフラット化と実描画境界/オフセット検証・追従無効化否定対照 | `7421865`・`c40e758`・`5212645`、`rust/crates/sheet-desktop/src/g3b_personalities_view.rs`・`scripts/verify_rust_test_results.py` | **正式合格維持（`5212645`・`f0d04e3`）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-119` | 未反映編集内容の消失（高・R4-G3c）: `last_synced_skill_gen` 差による全バッファ消去、削除/並替での全消去、位置のみ依存の未反映バッファ誤対応 | `a9cb346`・`b66f160`、`rust/crates/sheet-app/src/session.rs`・`rust/crates/sheet-desktop/src/{g2_editor.rs,g3c_skills.rs,lib.rs}` | **通常編集の UID 追従は独立監査合格（`b66f160`）。保護置換の残件は `AUD-125`・`126` へ移管** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-120` | 終了・ファイル切替時の未反映保護（高・R4-G3c）: `SheetWorkspace::dirty()` のみ判定し GUI 未反映内容・確認待ち・置換途中を保護しない経路 | `a9cb346`・`b66f160`、`rust/crates/sheet-desktop/src/{g3c_skills.rs,lib.rs}` | **独立監査合格（`b66f160`、CI #65/#66）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-121` | pending 確定時の最新入力消失（高・R4-G3c）: `confirm_pending_selected()` が未反映詳細バッファ反映前に確定・バッファ破棄 | `a9cb346`・`b66f160`、`rust/crates/sheet-app/src/session.rs`・`rust/crates/sheet-desktop/src/{g2_editor.rs,g3c_skills.rs}` | **独立監査合格（`b66f160`、CI #65/#66）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-122` | ID 修復同意と入力内容の不一致（高・R4-G3c）: 同意待ち中に詳細入力が変更された場合に古い `draft_name`/`draft_description` を確定する可能性 | `a9cb346`・`b66f160`、`rust/crates/sheet-desktop/src/{g3c_skills.rs,g3c_skills_view.rs}` | **独立監査合格（`b66f160`、CI #65/#66）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-123` | IME 変換中の入力ウィジェット維持（中〜高・R4-G3c）: `can_edit_detail` が `!composing` を含み、変換中の再描画で `Input`/`Textarea` が外れる可能性 | `a9cb346`・`b66f160`、`rust/crates/sheet-desktop/src/{g3c_skills.rs,g3c_skills_view.rs}` | **実装・試験構造は独立監査合格（`b66f160`）。物理 IME は `未判定` 維持** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-124` | GUI イベント経由試験の補強（中・R4-G3c）: `g3c_07`/`08` の内部メソッド直接呼出し置換および先頭から追従無効化＋実 `down` キー配送による真のスクロール否定対照 | `a9cb346`・`b66f160`、`rust/crates/sheet-desktop/src/g3c_skills_view.rs`・`scripts/verify_rust_test_results.py` | **独立監査合格（`b66f160`、CI #65/#66。欠落否定 12/12 検出）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-125` | 保護済みデフォルト置換対象の同一性（高・R4-G3c 阻止事項）: `ProtectedReplaceFlow` が `slot_index` 依存で、Undo/Redo で別 `Default` が同位置へ来た際に旧確認が流用される不具合 | `a6d84a9`・`758220b`、`rust/crates/sheet-desktop/src/{g3c_skills.rs,g3c_skills_view.rs}`・`scripts/verify_rust_test_results.py` | **独立監査合格（`758220b`、CI #67 `52892496554` / #68 `52892503712`）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-126` | 保護置換 2 段階目入力内容の消失（中〜高・R4-G3c 阻止事項）: `Step2FinalConfirm` の入力内容が `clear_transient_confirmations` 等で暗黙破棄される不具合、および 1180×800 での下部ボタン切れ（`y=944px`） | `a6d84a9`・`758220b`、`rust/crates/sheet-desktop/src/{g3c_skills.rs,g3c_skills_view.rs}`・`scripts/verify_rust_test_results.py` | **独立監査合格（`758220b`、CI #67 `52892496554` / #68 `52892503712`）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-127` | Knowledge Compiler 監査索引の同期（低・文書管理）: `vault/wiki/audits/index.md` 等の管理範囲・リンク表示が `AUD-118`（一部 `105`）のままだった差異 | `758220b`、`vault/{index.md,log.md}`・`vault/wiki/{index.md,audits/index.md,audits/audit-overview.md,testing/test-and-ci-matrix.md,roadmap/migration-status-and-r3-s1.md}` | **独立監査合格（`758220b`、CI #67 `52892496554` / #68 `52892503712`）** | `vault/wiki/audits/index.md` |
| `AUD-128` | 同一 UID の種別/`is_pending` 変化と未反映入力の競合（中〜高・R4-G3c 阻止事項）: 保護置換 `Default -> Original`（同 UID）後の未反映編集を残した Undo、および Redo による編集不可種別遷移を `guard_undo/redo_for_uncommitted` が素通しし、再置換・読取専用表示と Session 乖離の恐れ | `2c0d960`・`991891b`、`rust/crates/sheet-app/src/{lib.rs,session.rs}`・`rust/crates/sheet-desktop/src/{g2_editor.rs,g3c_skills.rs,g3c_skills_view.rs}`・`scripts/verify_rust_test_results.py` | **正式合格（`991891b`、CI #69 `52895840221` / #70 `52895845778`・欠落否定 20/20 検出）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-129` | 正本内部の工程状態の同期（低・文書管理）: `r4-g3-plan-and-matrix.md`（12/54/91/96 行目等）および関連 Vault ノートに残っていた旧基点・旧状態記述の同期 | `991891b`、`docs/HANDOFF.md`・`docs/rust-migration/{README.md,r4-g3-plan-and-matrix.md,v3-wasm-plan-and-report.md}`・`vault/` | **正式合格（`991891b`、Knowledge Compiler と正本整合確認済み）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `782b47a` | `RUSTSEC-2026-0751`（`zgvariant 2.0.0`）・`RUSTSEC-2026-0752`（`zbus 5.19.2 / 6.10.0`）への最小限ロックファイルパッチ（`zbus 5.19.3 / 6.12.0`、`zgvariant 2.1.0`） | `782b47a`・`4e0db0e`、`rust/Cargo.lock`・`experiments/wasm-gpui/Cargo.lock` | **独立監査確認済み（`4e0db0e`、CI #71/#72 両ロック 0 脆弱性/5 警告、`cargo-deny` 合格）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-130` | Windows/Web 互換性の検証範囲明確化（中・R4-G3d）: `g3d_02` の比較経路と実ブラウザ全タブ統合の未実施境界を 5 層（1 Windows 原生ファイル保存 / 2 Windows 上 portable `open_bytes`/`render_draft_bytes` / 3 `wasm32` コンパイル / 4 3 ブラウザ試作試験 / 5 将来の実ブラウザ全タブ統合［未実施］）に明確分離 | `7ac582e`、`rust/crates/sheet-desktop/src/g3d_integration.rs`・`docs/rust-migration/{r4-g3-plan-and-matrix.md,v3-wasm-plan-and-report.md}`・`vault/` | **ローカル補完・検証済み（`7ac582e`、push 後 CI・GPT 独立再監査待ち）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-131` | 保存・再読込後の期待値照合補強（中・R4-G3d）: `g3d_01`・`g3d_02` に独立 `ExpectedCrossTabState` 照合ヘルパー（名前・読み仮名全文・プロフィール変更項目・ステータス値・性格 ID/件数/順序・スキル 7 枠の種別/ID/`skN` 重複なし/名前/説明/`Default` 型キー/未知・非 `skN` 保持）を 5 地点へ追加し、5 種単一項目改ざん否定試験を追加 | `7ac582e`、`rust/crates/sheet-desktop/src/g3d_integration.rs` | **ローカル補完・検証済み（`7ac582e`、Rust 144/144・実窓 13/13・変異 4/4 killed、push 後 CI・GPT 独立再監査待ち）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |
| `AUD-132` | 正本の残存記述と試験説明の同期（低・文書管理）: `r4-g3-plan-and-matrix.md` 50 行目の旧見出し（`R4-G3d で実施予定（未実装・未承認）` → `R4-G4 以降（未承認・保留）`）および `g3d_03` 比較別窓コメントの実操作範囲整合 | `7ac582e`、`rust/crates/sheet-desktop/src/g3d_integration.rs`・`docs/rust-migration/r4-g3-plan-and-matrix.md` | **ローカル補完・検証済み（`7ac582e`、push 後 CI・GPT 独立再監査待ち）** | `docs/rust-migration/r4-g3-plan-and-matrix.md` |

## 公開根拠が残る初期監査（AUD-01〜33）の要点

| 番号群 | 公開文書・コミットで確認できる要点 | 独立再監査・状態 |
|---|---|---|
| `AUD-01`〜`03`・`05`・`07`〜`09` | CI への R1-B 通常試験追加、`SaveUncertain` UI 制御、終了時保存回帰試験、固定待機改善、再現手順と終了確認文言の整備（`trial.md` / `reproduce.md`） | R1-B 段階5 正式合格済み（`AUD-07` Draft PR 本文更新は保留） |
| `AUD-11`・`13`・`14` | 段階6〜8 の計測・依存・配布検証に関する記録（`trial.md` / `8095e2b`） | 段階6〜8 正式合格済み（環境制約の未確認項目は後続工程へ移管） |
| `AUD-18`・`20`〜`25` | 逐次 CSV 追記・EXE ハッシュ照合（`1c87fd2`）、既存 CSV 保護・詳細時刻記録・引数分離（`bf5edcd`）、版C画像と A/B・B/C 交互比較（`644179c`） | R1-B 試作範囲で完了（`AUD-20` 拡張計測は `16b7851` で補完） |
| `AUD-26`〜`29` | EXE 照合起動・復旧控え全文検証・採取時刻統一・CI 自己試験追加（`d04bc38`） | 実装・記録済み（CI 自己試験の異常系は後続で `AUD-41` へ継続） |
| `AUD-30`〜`33` | 厳格世代・UTF-8 バイト検証（`16b7851`）、R1-B 正式合格・6工程移管台帳・R2 開始記録（`135d070`） | R1-B 正式合格済み・残件を 6 工程へ移管 |

## 公開根拠が不足している監査番号（推測なし）

以下の番号は、基点 SHA `18c410a276e1819d6c4476f374b084ab9fec6c32` の追跡済み Markdown 文書に番号単体の個別記録が存在しない（またはコミット題名のみ）。内容・合否の推測は行わない。

- **`AUD-04`・`AUD-06`**: 追跡済み Markdown 文書に個別 ID 記載なし（段階5の二窓試験・運用文書分離に対応するとみられる履歴はあるが、番号対応の公開ログが不足）。
- **`AUD-10`・`AUD-12`・`AUD-15`・`AUD-16`・`AUD-17`**: 追跡済み Markdown 文書およびコミット題名に番号単体の公開根拠なし。
- **`AUD-19`**: コミット [`1c87fd2`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/1c87fd2) の題名（`AUD-18・19・20対応の逐次CSV追記とEXEハッシュ検証を追加`）に番号記載のみ。個別項目の詳細ログは追跡済み文書に未掲載。

## 関連ノート

- [AUD-34〜40 監査記録](AUD-34-40.md)
- [AUD-41〜46 監査記録](AUD-41-46.md)
- [AUD-47〜52 監査記録](AUD-47-52.md)
- [AUD-53〜54 監査記録](AUD-53-54.md)
- [AUD-55〜56 監査記録](AUD-55-56.md)
- [AUD-57〜62 監査記録](AUD-57-62.md)
- [AUD-63〜65 監査記録](AUD-63-65.md)
- [AUD-66〜68 移管・改善記録](AUD-66-68.md)
- [AUD-69〜71 監査記録・移管台帳](AUD-69-71.md)
- [AUD-72 監査記録](AUD-72.md)
- [AUD-74〜76 監査記録および S3-09 実装記録](AUD-74-76.md)
- [AUD-77〜78 監査記録](AUD-77-78.md)
- [試験ID・再現手順・CIマトリクス](../testing/test-and-ci-matrix.md)
- [移行状況と R3-S1 計画](../roadmap/migration-status-and-r3-s1.md)
