---
okf_version: "0.3"
title: "Saga & Seeker Skill Editor 知識ベース索引"
description: "GitHub 共有方式で運用する Saga & Seeker Skill Editor（v2.3.0 保守および v3.0.0 Rust/GPUI Kit 移行）の公式知識ベース索引。"
---

# Saga & Seeker Skill Editor 知識ベース索引

GitHub 上でこのページを開いた独立監査担当者および開発者が、プラグインや過去の会話履歴なしで現在の判断・根拠・未解決事項・次の確認先を追跡できる入口である。

## 現在のスナップショット（2026-12-30）

| 項目 | 値・状態 |
|---|---|
| 対象リポジトリ / ブランチ | `shirogitsune-lab/saga-seeker-skill-editor` / `experimental/rust-gpui`（[Draft PR #13](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/pull/13)） |
| 確認基点 SHA | 独立再監査基点: [`466f4f2f4a618502bc33d8ec3bbae7de497248ad`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/466f4f2f4a618502bc33d8ec3bbae7de497248ad)（PR 検証用 SHA `d38b1d58f223fcc2fcc56ea5de45c7d8d714fa8c`、push #59 / PR #60 / Python #120 成功。**`R4-G3a` 正式合格維持・`PERF-CI-01` 完了維持・`AUD-117` 正式合格・`AUD-115` スクロール追従除く合格・`AUD-116` 概ね合格［残件あり］・`AUD-118` 新規登録・`R4-G3b` 部分合格維持**。前回基点 `fae1e40`・`139885d`・`022bb07`） |
| 現在の工程 | **R1-B〜R3 (`23c3c8b`)・R4-G1 (`24692b7`)・R4-G2 (`022bb07`)・GPUI Kit Wasm 試作・R4-G3a (`139885d`)・`DOC-01`・`493aabb`・`PERF-CI-01`・`AUD-117`**: 正式合格・完了。<br>**`AUD-96`〜`AUD-114`**: 正式合格維持。<br>**R4-G3 初期対応（`AUD-94`・`AUD-95`・表示文言整理）**: コード・CI 自動試験範囲で独立監査合格維持。Windows 実窓手動確認・物理日本語 IME は `未判定` 維持。<br>**R4-G3b（Tab 4 性格キーワード編集画面）**: **部分合格維持（`466f4f2`）。残件 `AUD-118`・`AUD-116`（IME）は `7421865`・`c40e758`（＋clippy 整理）でローカル修正・検証済み（123/123＝必須 120＋doctest 3、自己試験 69/69、実窓 4 試験合格）— push 後 CI・GPT 独立再監査待ち（正式合格ではない）**。<br>**R4-G3c〜d（Tab 3 スキル GUI・統合）・Web 本格実装・公開方針・リポジトリ改名・Pages 有効化**: 未承認・保留維持。 |
| 最優先の未解決事項 | 1. **`AUD-118`（中: スクロール対象要素階層・実表示追従）・`AUD-115`（スクロール追従残件）・`AUD-116`（選択済み候補での IME 確定 Enter 試験補強）の独立再監査（`7421865`・`c40e758` でローカル修正・検証済み）**。<br>2. **v3 改名・`nameReading`・GPUI Kit Wasm 試作と同時公開計画（案 A 標準 67.0 人日 対 案 B 標準 105.0 人日・+38.0 人日/+56.7%）の開発者判断**。<br>3. Web 本番化前の未解決点: 全角記号 `／` の豆腐（日本語サブセット OFL フォント同梱で解消見込み）、Chrome/Edge/Firefox 実機での物理日本語 IME、非空 `nameReading` 削除仕様（実ゲーム確認待ち）。<br>4. 実機目視・物理 IME（R4 全体合格前必須・未判定）: Windows 実窓手動確認・物理日本語 IME（`AUD-94`/`95` 追試手順あり）、マウス/Tab 巡回、ライト 100%・ダーク 150%・200%・HC の折り返し・文字切れ・比較別窓操作。R5 非公開実データ検証・R6 配布確認（AUD-89 再確認含む）は未判定維持。 |
| 開発者個別承認待ち | 案 A（Windows 先行）対 案 B（Windows＋Web 同時）の採択、R4-G3c 以降（Tab 3 スキル GUI 本格実装・統合）着手、Web 本格実装、非空 `nameReading` 削除仕様、Web 同梱フォント選定、GitHub リポジトリ改名、GitHub Pages 有効化/公開、設計/仕様変更、追加の主要依存導入、承認範囲を超えるライセンス変更、`assets/app_icon_v3.png` 公開条件、非公開ボイス CSV（U05）、`main` 操作・PR Draft 解除・タグ/Release。 |
| 次に確認する箇所 | 1. [R4-G3 詳細実装計画・試験マトリクス・AUD-94/95 追試手順](../docs/rust-migration/r4-g3-plan-and-matrix.md)<br>2. [v3 改名・読み仮名・Wasm 試作報告および同時公開計画](../docs/rust-migration/v3-wasm-plan-and-report.md)<br>3. [試験ID・再現手順・CI対象SHAマトリクス](wiki/testing/test-and-ci-matrix.md)<br>4. [移行状況と R3/R4 計画・移管台帳](wiki/roadmap/migration-status-and-r3-s1.md) |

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
| **Audits** | [audits/index.md](wiki/audits/index.md) | [AUD-01〜118 全体台帳](wiki/audits/audit-overview.md) / [AUD-34〜40 記録](wiki/audits/AUD-34-40.md) / [AUD-41〜46 記録](wiki/audits/AUD-41-46.md) / [AUD-47〜52 記録](wiki/audits/AUD-47-52.md) / [AUD-53〜54 記録](wiki/audits/AUD-53-54.md) / [AUD-55〜56 記録](wiki/audits/AUD-55-56.md) / [AUD-57〜62 記録](wiki/audits/AUD-57-62.md) / [AUD-63〜65 記録](wiki/audits/AUD-63-65.md) / [AUD-66〜68 移管](wiki/audits/AUD-66-68.md) / [AUD-69〜71 記録](wiki/audits/AUD-69-71.md) / [AUD-72 記録](wiki/audits/AUD-72.md) / [AUD-74〜76 記録](wiki/audits/AUD-74-76.md) / [AUD-77〜78 記録](wiki/audits/AUD-77-78.md) |
| **Testing** | [testing/index.md](wiki/testing/index.md) | [試験ID・再現手順・CI対象SHAマトリクス](wiki/testing/test-and-ci-matrix.md) |
| **Troubleshooting** | [troubleshooting/index.md](wiki/troubleshooting/index.md) | [CI 自己試験・Windows 置換・IME/表示条件の障害記録](wiki/troubleshooting/ci-self-test-and-windows-save.md) |
| **Roadmap** | [roadmap/index.md](wiki/roadmap/index.md) | [R1-B 合格範囲・R2 審査・R3-S1 見積もりと移管台帳](wiki/roadmap/migration-status-and-r3-s1.md) |
