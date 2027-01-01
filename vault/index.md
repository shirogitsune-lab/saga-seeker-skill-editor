---
okf_version: "0.3"
title: "Saga & Seeker Skill Editor 知識ベース索引"
description: "GitHub 共有方式で運用する Saga & Seeker Skill Editor（v2.3.0 保守および v3.0.0 Rust/GPUI Kit 移行）の公式知識ベース索引。"
---

# Saga & Seeker Skill Editor 知識ベース索引

GitHub 上でこのページを開いた独立監査担当者および開発者が、プラグインや過去の会話履歴なしで現在の判断・根拠・未解決事項・次の確認先を追跡できる入口である。

## 現在のスナップショット（2027-01-01）

| 項目 | 値・状態 |
|---|---|
| 対象リポジトリ / ブランチ | `shirogitsune-lab/saga-seeker-skill-editor` / `experimental/rust-gpui`（[Draft PR #13](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/pull/13)） |
| 確認基点 SHA | `R4-G3` 正式合格監査基点: [`ba44a58ee406379b312445bed4c9599c249cf103`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/ba44a58ee406379b312445bed4c9599c249cf103)（push #77 `53147817028` / PR #78 `53147822250` / Python #129 `53147822103` 全成功・実機確認対象 `e92a792`）。後続ローカル実装 HEAD: `b03b124`（`c377072` `AUD-137`・`e302ef4`/`a76e998` `UI-STATUS-03`・`7de1fa7` `R4-G4a`/`AUD-135`・`b03b124` 検証整合修正、push 後 CI・GPT 独立監査待ち） |
| 現在の工程 | **R1-B〜R3 (`23c3c8b`)・R4-G1 (`24692b7`)・R4-G2 (`022bb07`)・GPUI Kit Wasm 試作・R4-G3a (`139885d`)・`DOC-01`・`493aabb`・`PERF-CI-01`・R4-G3b (`5212645`)・R4-G3c (`991891b`)・`R4-G3d`／`R4-G3` 全体 (`ba44a58` / 実機 `e92a792`)**: **正式合格・完了**。<br>**`AUD-96`〜`AUD-134`・`AUD-136`**: 解決・独立監査合格（`e92a792` 開発者追試 5/5 合格、`SHA-256: ef81c0f5…`）。`AUD-135`: 設計是正完了・受入試験を `R4-G4a` へ引継ぎ。<br>**G3 後続改善（`AUD-137` `c377072`・`UI-STATUS-03` 案 C `e302ef4`＋`a76e998`＋`b03b124`・`AUD-138`）**: ローカル実装・検証済み（push 後 CI・独立再監査待ち、未クローズ）。新確認 EXE は `work/r4-g3-ui-status03-review/app/`（`28,586,496` B・PE=`2`・`SHA-256: 52e6420b…`・`CHILD_COUNT=0`）。<br>**`R4-G4a`（非 GUI 編集基盤＋`AUD-135` 4 段階復旧、`7de1fa7`＋`b03b124`）**: **`D-G4-1`〜`4` 承認済み・ローカル実装・検証済み**（Rust **153/153**・自己試験 **99/99**・`nextest` **150/150**・`doc` **3/3**・実窓 **16/16**・PE 自己試験 **7/7**・`--require-release` 合格・`wasm32`・`cargo-audit` **0/5**・`cargo-deny`・変異 **4/4 killed**・push 後 CI・GPT 独立監査待ち）。**`R4-G4b+` 実装・`R4-G5+`・Web 本格実装・公開方針・リポジトリ改名・Pages 有効化は未承認・保留維持**。 |
| 最優先の未解決事項 | 1. **`AUD-137`・`AUD-138`・`UI-STATUS-03`・`R4-G4a`（`AUD-135` 受入含む、`c377072`〜`b03b124`）の push 後 GitHub Actions・GPT 独立監査**と開発者確認（`UI-STATUS-03` 案 C 実機確認）。<br>2. **`R4-G4b`（Tab 5 GUI）・`R4-G4c`（Tab 6 GUI）・`R4-G4d`（統合）の着手承認**。<br>3. **v3 改名・`nameReading`・GPUI Kit Wasm 試作と同時公開計画（案 A 標準 67.0 人日 対 案 B 標準 105.0 人日）の開発者判断**、Web 本番化前の未解決点、R5/R6。 |
| 開発者個別承認待ち | **`R4-G4b+` 実装着手**、`R4-G5+` 着手、案 A（Windows 先行）対 案 B（Windows＋Web 同時）の採択、Web 本格実装、非空 `nameReading` 削除仕様、Web 同梱フォント選定、GitHub リポジトリ改名、GitHub Pages 有効化/公開、設計/仕様変更、追加の主要依存導入、承認範囲を超えるライセンス変更、`assets/app_icon_v3.png` 公開条件、非公開ボイス CSV（U05）、`main` 操作・PR Draft 解除・タグ/Release。 |
| 次に確認する箇所 | 1. [R4-G3 詳細実装計画・試験マトリクス・AUD-94/95 追試手順](../docs/rust-migration/r4-g3-plan-and-matrix.md)<br>2. [R4-G4 詳細実装計画・既存資産調査・試験マトリクス](../docs/rust-migration/r4-g4-plan-and-matrix.md)<br>3. [v3 改名・読み仮名・Wasm 試作報告および同時公開計画](../docs/rust-migration/v3-wasm-plan-and-report.md)<br>4. [試験ID・再現手順・CI対象SHAマトリクス](wiki/testing/test-and-ci-matrix.md)<br>5. [移行状況と R3/R4 計画・移管台帳](wiki/roadmap/migration-status-and-r3-s1.md) |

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
| **Audits** | [audits/index.md](wiki/audits/index.md) | [AUD-01〜138 全体台帳](wiki/audits/audit-overview.md) / [AUD-34〜40 記録](wiki/audits/AUD-34-40.md) / [AUD-41〜46 記録](wiki/audits/AUD-41-46.md) / [AUD-47〜52 記録](wiki/audits/AUD-47-52.md) / [AUD-53〜54 記録](wiki/audits/AUD-53-54.md) / [AUD-55〜56 記録](wiki/audits/AUD-55-56.md) / [AUD-57〜62 記録](wiki/audits/AUD-57-62.md) / [AUD-63〜65 記録](wiki/audits/AUD-63-65.md) / [AUD-66〜68 移管](wiki/audits/AUD-66-68.md) / [AUD-69〜71 記録](wiki/audits/AUD-69-71.md) / [AUD-72 記録](wiki/audits/AUD-72.md) / [AUD-74〜76 記録](wiki/audits/AUD-74-76.md) / [AUD-77〜78 記録](wiki/audits/AUD-77-78.md) |
| **Testing** | [testing/index.md](wiki/testing/index.md) | [試験ID・再現手順・CI対象SHAマトリクス](wiki/testing/test-and-ci-matrix.md) |
| **Troubleshooting** | [troubleshooting/index.md](wiki/troubleshooting/index.md) | [CI 自己試験・Windows 置換・IME/表示条件の障害記録](wiki/troubleshooting/ci-self-test-and-windows-save.md) |
| **Roadmap** | [roadmap/index.md](wiki/roadmap/index.md) | [R1-B 合格範囲・R2 審査・R3-S1 見積もりと移管台帳](wiki/roadmap/migration-status-and-r3-s1.md) |
