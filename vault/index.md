---
okf_version: "0.3"
title: "Saga & Seeker Skill Editor 知識ベース索引"
description: "GitHub 共有方式で運用する Saga & Seeker Skill Editor（v2.3.0 保守および v3.0.0 Rust/GPUI Kit 移行）の公式知識ベース索引。"
---

# Saga & Seeker Skill Editor 知識ベース索引

GitHub 上でこのページを開いた独立監査担当者および開発者が、プラグインや過去の会話履歴なしで現在の判断・根拠・未解決事項・次の確認先を追跡できる入口である。

## 現在のスナップショット（2026-12-26）

| 項目 | 値・状態 |
|---|---|
| 対象リポジトリ / ブランチ | `shirogitsune-lab/saga-seeker-skill-editor` / `experimental/rust-gpui`（[Draft PR #13](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/pull/13)） |
| 確認基点 SHA | [`23c3c8bd4936407660d55c930866b755edd77a50`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/23c3c8bd4936407660d55c930866b755edd77a50)（**R3 正式合格基点**。Rust Product CI #29・#30［PR マージ SHA `b5cae5e`］各 69 件合格・変異 4 件検出・成果物 24 件 SHA 一致、CI #105 Python 498×2 合格、AUD-82 解消確認済み） |
| 現在の工程 | **R1-B〜R3（S1〜S5 全体）**: **正式合格済み**（R3-S1 `d31748e`・R3-S2 `39490bc`・R3-S3 `cfd9de3`・R3-S4 `8750dad`・R3-S5/R3 全体 `23c3c8b`）。<br>**R4-G1（主窓・上部バー・6 タブ骨格・3 テーマ・背景・設定）および R4 初期改善（AUD-84・85・86・66）**: 2026-12-27 着手承認。ローカル 73 試験（必須 70＋doctest 3）および変異試験 4/4 killed で検証済み（**独立監査待ち**、実機目視 4 条件は未判定）。R4-G2〜G5 以降は未承認。 |
| 最優先の未解決事項 | 1. **R4 初期改善（AUD-84・85・86・66）および R4-G1 の独立監査・合否判定・R4-G2 移行判断**（[r4-g1-plan-and-matrix.md](../docs/rust-migration/r4-g1-plan-and-matrix.md)）。<br>2. R4-G1〜G5 残件: 実機表示（ライト 100%・ダーク 150%・200%・HC）の目視確認、今後の追加編集 API（画像・追加アイコン・ボイス等）の復旧接続と往復試験、復旧候補選択 UI・読取不能スロット案内 UI・保存済み ID 修復の GUI 案内・追加アイコン専用 API 接続。<br>3. 未判定維持: R5 非公開実データ検証および R6 配布・供給網最終確認。 |
| 開発者個別承認待ち | R3-S5 正式合格・R4 以降への移行（GPT 独立監査後）、設計/仕様変更、追加の主要依存導入、承認範囲を超えるライセンス変更（ルート `LICENSE` 変更等）、`assets/app_icon_v3.png` 公開条件、非公開ボイス CSV（U05）、`main` 操作・PR Draft 解除・タグ/Release。 |
| 次に確認する箇所 | 1. [AUD-77〜78 監査記録](wiki/audits/AUD-77-78.md)<br>2. [試験ID・再現手順・CI対象SHAマトリクス](wiki/testing/test-and-ci-matrix.md)<br>3. [移行状況と R3-S1/S2/S3 計画](wiki/roadmap/migration-status-and-r3-s1.md) |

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
| **Audits** | [audits/index.md](wiki/audits/index.md) | [AUD-01〜86 全体台帳](wiki/audits/audit-overview.md) / [AUD-34〜40 記録](wiki/audits/AUD-34-40.md) / [AUD-41〜46 記録](wiki/audits/AUD-41-46.md) / [AUD-47〜52 記録](wiki/audits/AUD-47-52.md) / [AUD-53〜54 記録](wiki/audits/AUD-53-54.md) / [AUD-55〜56 記録](wiki/audits/AUD-55-56.md) / [AUD-57〜62 記録](wiki/audits/AUD-57-62.md) / [AUD-63〜65 記録](wiki/audits/AUD-63-65.md) / [AUD-66〜68 移管](wiki/audits/AUD-66-68.md) / [AUD-69〜71 記録](wiki/audits/AUD-69-71.md) / [AUD-72 記録](wiki/audits/AUD-72.md) / [AUD-74〜76 記録](wiki/audits/AUD-74-76.md) / [AUD-77〜78 記録](wiki/audits/AUD-77-78.md) |
| **Testing** | [testing/index.md](wiki/testing/index.md) | [試験ID・再現手順・CI対象SHAマトリクス](wiki/testing/test-and-ci-matrix.md) |
| **Troubleshooting** | [troubleshooting/index.md](wiki/troubleshooting/index.md) | [CI 自己試験・Windows 置換・IME/表示条件の障害記録](wiki/troubleshooting/ci-self-test-and-windows-save.md) |
| **Roadmap** | [roadmap/index.md](wiki/roadmap/index.md) | [R1-B 合格範囲・R2 審査・R3-S1 見積もりと移管台帳](wiki/roadmap/migration-status-and-r3-s1.md) |
