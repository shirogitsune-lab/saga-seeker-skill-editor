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
| 確認基点 SHA | [`5a80588a8d25336b54e3b7d3356b9379b78ed217`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/5a80588a8d25336b54e3b7d3356b9379b78ed217)（R3-S5 第 2 回独立監査基点。Rust Product CI #27・#28［PR マージ SHA `f52caf43`］各 68 件成功・成果物 24 件 SHA 一致、CI #104 Python 498×2 成功。AUD-81・AUD-83・AUD-82 名前/プロフィール経路確認済み、AUD-82 残件により保留） |
| 現在の工程 | **R1-B〜R3-S4**: 正式合格済み（R3-S1 `d31748e`・R3-S2 `39490bc`・R3-S3 `cfd9de3`・R3-S4 `8750dad`）。<br>**R3-S5（障害注入・2 世代復旧・HKCU 設定移行・変異試験・R3 総合）**: 正式合格保留。AUD-82 残件（全 `Session` 編集可能区画復旧・基準照合・原子的検証）を修正し、ローカル 69 試験（必須 66＋doctest 3）および無変異 4/4 成功・変異 4/4 killed で検証済み（**独立再監査待ち**）。R4 以降は未承認。 |
| 最優先の未解決事項 | 1. **AUD-82 残件（全 `Session` 編集可能区画復旧）の独立再監査および R3-S5・R3 全体正式合格・R4 移行判断**（[r3-s5-plan-and-matrix.md](../docs/rust-migration/r3-s5-plan-and-matrix.md)）。<br>2. R4 初期移管事項: AUD-84（変異レポート失敗箇所詳細）、AUD-85（同一インスタンス `RecoveryStore` 再試行）、復旧候補選択 UI、読取不能スロット案内 UI、保存済み ID 修復の GUI 案内、追加アイコン専用 API 使用規約、および AUD-66（複数ウィンドウ・非同期処理実装前）。<br>3. 配布前再確認: 最終製品バイナリの PE/DLL と上流同梱権利表示。 |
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
| **Audits** | [audits/index.md](wiki/audits/index.md) | [AUD-01〜85 全体台帳](wiki/audits/audit-overview.md) / [AUD-34〜40 記録](wiki/audits/AUD-34-40.md) / [AUD-41〜46 記録](wiki/audits/AUD-41-46.md) / [AUD-47〜52 記録](wiki/audits/AUD-47-52.md) / [AUD-53〜54 記録](wiki/audits/AUD-53-54.md) / [AUD-55〜56 記録](wiki/audits/AUD-55-56.md) / [AUD-57〜62 記録](wiki/audits/AUD-57-62.md) / [AUD-63〜65 記録](wiki/audits/AUD-63-65.md) / [AUD-66〜68 移管](wiki/audits/AUD-66-68.md) / [AUD-69〜71 記録](wiki/audits/AUD-69-71.md) / [AUD-72 記録](wiki/audits/AUD-72.md) / [AUD-74〜76 記録](wiki/audits/AUD-74-76.md) / [AUD-77〜78 記録](wiki/audits/AUD-77-78.md) |
| **Testing** | [testing/index.md](wiki/testing/index.md) | [試験ID・再現手順・CI対象SHAマトリクス](wiki/testing/test-and-ci-matrix.md) |
| **Troubleshooting** | [troubleshooting/index.md](wiki/troubleshooting/index.md) | [CI 自己試験・Windows 置換・IME/表示条件の障害記録](wiki/troubleshooting/ci-self-test-and-windows-save.md) |
| **Roadmap** | [roadmap/index.md](wiki/roadmap/index.md) | [R1-B 合格範囲・R2 審査・R3-S1 見積もりと移管台帳](wiki/roadmap/migration-status-and-r3-s1.md) |
