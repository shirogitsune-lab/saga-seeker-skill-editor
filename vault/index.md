---
okf_version: "0.3"
title: "Saga & Seeker Skill Editor 知識ベース索引"
description: "GitHub 共有方式で運用する Saga & Seeker Skill Editor（v2.3.0 保守および v3.0.0 Rust/GPUI Kit 移行）の公式知識ベース索引。"
---

# Saga & Seeker Skill Editor 知識ベース索引

GitHub 上でこのページを開いた独立監査担当者および開発者が、プラグインや過去の会話履歴なしで現在の判断・根拠・未解決事項・次の確認先を追跡できる入口である。

## 現在のスナップショット（2027-01-02）

| 項目 | 値・状態 |
|---|---|
| 対象リポジトリ / ブランチ | `shirogitsune-lab/saga-seeker-skill-editor` / `experimental/rust-gpui`（[Draft PR #13](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/pull/13)） |
| 確認基点 SHA | `R4-G3` 正式合格監査基点: [`ba44a58ee406379b312445bed4c9599c249cf103`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/ba44a58ee406379b312445bed4c9599c249cf103)（#77/#78/#129・実機 `e92a792`）。`R4-G4a` 正式合格基点: [`aea1764dd46d226c6176a019e835a539f6852073`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/aea1764dd46d226c6176a019e835a539f6852073)（#87/#88/#134）。`R4-G4b` 正式合格基点: [`415199887aaf91b3314cc5989ae352d2c2330904`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/415199887aaf91b3314cc5989ae352d2c2330904)（修正 `b56bb30`、push #93 `53293286291` / PR #94 `53293290450` / Python #137 `53293290363` 全成功、`real_window_mode=skipped_in_ci`/`19`/`false`・通常 CI Release PE 未実行、2027-01-02 開発者差分実機合格）。**`R4-G4c` 条件付き合格基点: [`18dbda3a0aab9ec40f057037851c700a5198e99c`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/18dbda3a0aab9ec40f057037851c700a5198e99c)（実装 `5e1adf7`、Rust #95/#96・Python #138 成功・CI 実窓 21 件省略 vs ローカル 22 件）**。後続是正コミット: **`699cfd5`**（`AUD-151`〜`153` 是正＋`PERF-G4C-01` 実測＋`AUD-154`/`155` 同期、push 後 CI/GPT 独立再監査待ち） |
| 現在の工程 | **R1-B〜R3 (`23c3c8b`)・R4-G1 (`24692b7`)・R4-G2 (`022bb07`)・GPUI Kit Wasm 試作・R4-G3a (`139885d`)・`DOC-01`・`493aabb`・`PERF-CI-01`・R4-G3b (`5212645`)・R4-G3c (`991891b`)・`R4-G3d`／`R4-G3` 全体 (`ba44a58` / 実機 `e92a792`)・`R4-G4a` (`aea1764` / `AUD-147` クローズ・`AUD-135` 完了)・`R4-G4b` (`4151998` / `AUD-148`〜`150` 正式クローズ)**: **正式合格／クローズ・維持**。<br>**`R4-G4c`（Tab 6 ボイス・追加アイコン GUI）**: **`18dbda3` で `条件付き合格`（正式合格保留）。`699cfd5` で `AUD-151`〜`155` 是正/`PERF-G4C-01` 実測をローカル検証済み（push 後 CI・GPT 独立再監査待ち／自己正式合格・自己クローズなし）**。Rust **189/189**＝必須 **186**＋doc **3**、`R4-G4C=12/12`、自己試験 **137/137**、`REAL_WINDOW_GATED_TESTS=23`、欠落否定 **4/4**、`nextest` **186/186**、PE **7/7**・`--require-release` Release PE=`2` **`30,146,560` B** `SHA-256: 4D2E882A9E08575D6DE9747D3B56E043586BCBD920F9E42E9EAEF74A4104647F`・DLL **0**、Windows 実窓 **24/24**、`wasm32` 両系、`cargo-audit` 両 **0/5**、`cargo-deny`、変異 **4/4 killed**、ロック/ライセンス/`unsafe` 無差分。QA 一式 `work/r4-g4c-voice-icons-review/`（`Q-G4C-01`〜`10` 全 `未判定`）。[web-productization-matrix.md](../docs/rust-migration/web-productization-matrix.md) を 4 段階成熟度・案 C 推奨へ更新（Web 製品 GUI 新規実装なし、Windows 保存コア合格と GUI 保存 UI 接続 `R4-G5` を区別）。`UI-STATUS-03` は `未判定` 維持。`R4-G4d+`・`R4-G5+`・Web 本格実装・公開・リリース・リポジトリ改名・GitHub Pages は未承認・保留維持。 |
| 最優先の未解決事項 | 1. **`699cfd5`（`R4-G4c` `AUD-151`〜`155` 是正）の push 後 GitHub Actions・GPT 独立再監査および開発者実機 QA（`work/r4-g4c-voice-icons-review/` `Q-G4C-01`〜`10`）**。<br>2. **`PERF-G4C-01` 非破壊改善提案（`SubIconHistorySlotSummary` の `data_uri_sha256` 保持）の後続採否**。<br>3. **`UI-STATUS-03` 案 C の開発者実機評価結果受領**（`未判定` 維持）。<br>4. **`R4-G4d`（Tab 1〜6 横断統合＋`wasm32` パニック 2 箇所解消）の着手承認および [web-productization-matrix.md](../docs/rust-migration/web-productization-matrix.md) 案 C 採択判断**。<br>5. **v3 改名・`nameReading`・Web 同梱フォント・`localStorage` 5 MiB 容量対応・R5/R6**。 |
| 開発者個別承認待ち | **`R4-G4d+` 実装着手**、`R4-G5+` 着手、Web 製品化ロードマップ 3 案の採択、Web 本格実装、非空 `nameReading` 削除仕様、Web 同梱フォント選定、GitHub リポジトリ改名、GitHub Pages 有効化/公開、設計/仕様変更、追加の主要依存導入、承認範囲を超えるライセンス変更、`assets/app_icon_v3.png` 公開条件、非公開ボイス CSV（U05）、`main` 操作・PR Draft 解除・タグ/Release。 |
| 次に確認する箇所 | 1. [R4-G4 詳細実装計画・既存資産調査・試験マトリクス](../docs/rust-migration/r4-g4-plan-and-matrix.md)<br>2. [Web 版製品化マトリクス・移植性監査・工程計画更新](../docs/rust-migration/web-productization-matrix.md)<br>3. [R4-G3 詳細実装計画・試験マトリクス・AUD-94/95 追試手順](../docs/rust-migration/r4-g3-plan-and-matrix.md)<br>4. [v3 改名・読み仮名・Wasm 試作報告および同時公開計画](../docs/rust-migration/v3-wasm-plan-and-report.md)<br>5. [試験ID・再現手順・CI対象SHAマトリクス](wiki/testing/test-and-ci-matrix.md)<br>6. [移行状況と R3/R4 計画・移管台帳](wiki/roadmap/migration-status-and-r3-s1.md) |

## 運用文書（Vault ルート）

| 文書 | 役割 |
|---|---|
| [目的と共有運用方針](purpose.md) | 対象製品、GitHub 共有の目的、Gemini/GPT/開発者の役割境界、正本との優先関係、公開禁止範囲 |
| [変更履歴（log.md）](log.md) | 知識ベース更新の時系列ログ（日付・対象 SHA・更新ノート・検証結果・未解決事項） |
| [Wiki 分野別索引](wiki/index.md) | 7 分野へのナビゲーション |

## 7 分野のノート一覧

| 分野 | 分野索引 | 主要ノート |
|---|---|---|
| **Architecture** | [architecture/index.md](wiki/architecture/index.md) | [3クレート構成と責務](wiki/architecture/three-crate-workspace.md) / [保存・復旧契約と Windows 保護](wiki/architecture/save-and-recovery-contract.md) |
| **Decisions** | [decisions/index.md](wiki/decisions/index.md) | [ADR 0001〜0016 索引と採否](wiki/decisions/adr-index.md) / [GPUI 採用と AGPL 4段階適用手順](wiki/decisions/gpui-and-agpl-timeline.md) |
| **Compatibility** | [compatibility/index.md](wiki/compatibility/index.md) | [v2.3.0 6タブ・9区画・319件構造集計と承認済み差分3件](wiki/compatibility/v230-tabs-and-sections.md) |
| **Audits** | [audits/index.md](wiki/audits/index.md) | [AUD-01〜155 全体台帳](wiki/audits/audit-overview.md) / [AUD-34〜40 記録](wiki/audits/AUD-34-40.md) / [AUD-41〜46 記録](wiki/audits/AUD-41-46.md) / [AUD-47〜52 記録](wiki/audits/AUD-47-52.md) / [AUD-53〜54 記録](wiki/audits/AUD-53-54.md) / [AUD-55〜56 記録](wiki/audits/AUD-55-56.md) / [AUD-57〜62 記録](wiki/audits/AUD-57-62.md) / [AUD-63〜65 記録](wiki/audits/AUD-63-65.md) / [AUD-66〜68 移管](wiki/audits/AUD-66-68.md) / [AUD-69〜71 記録](wiki/audits/AUD-69-71.md) / [AUD-72 記録](wiki/audits/AUD-72.md) / [AUD-74〜76 記録](wiki/audits/AUD-74-76.md) / [AUD-77〜78 記録](wiki/audits/AUD-77-78.md) |
| **Testing** | [testing/index.md](wiki/testing/index.md) | [試験ID・再現手順・CI対象SHAマトリクス](wiki/testing/test-and-ci-matrix.md) |
| **Troubleshooting** | [troubleshooting/index.md](wiki/troubleshooting/index.md) | [CI 自己試験・Windows 置換・IME/表示条件の障害記録](wiki/troubleshooting/ci-self-test-and-windows-save.md) |
| **Roadmap** | [roadmap/index.md](wiki/roadmap/index.md) | [R1-B 合格範囲・R2 審査・R3-S1 見積もりと移管台帳](wiki/roadmap/migration-status-and-r3-s1.md) |
