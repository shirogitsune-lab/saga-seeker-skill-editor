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
| 確認基点 SHA | [`4bb977b760af04d03acb59dbc07b0f8bb89b06c4`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/4bb977b760af04d03acb59dbc07b0f8bb89b06c4)（R4-G1 初回独立監査基点。Rust Product CI #31・#32［PR マージ SHA `6bf38a5`］各 73 件合格・成果物 26 件 SHA 一致、CI #106 Python 498×2 合格。AUD-84〜86 確認済み、AUD-66 残件・AUD-87・88 により保留） |
| 現在の工程 | **R1-B〜R3（S1〜S5 全体）**: **正式合格済み**（`23c3c8b`）。<br>**R4-G1**: 正式合格保留。AUD-66 取消要求誤配送回収・AUD-87 起動時表示反映・AUD-88 背景画像描画を修正し、ローカル 77 試験（必須 74＋doctest 3）＋実窓確認＋変異 4/4 killed で検証済み（**独立再監査待ち**）。R4-G2〜G5 以降は未承認。 |
| 最優先の未解決事項 | 1. **R4-G1（AUD-66 残件・AUD-87・AUD-88）の独立再監査・合否判定・R4-G2 移行判断**（[r4-g1-plan-and-matrix.md](../docs/rust-migration/r4-g1-plan-and-matrix.md)）。<br>2. 後続移管: **AUD-89**（`cargo audit` 保守終了警告 5 件、G2 追跡開始・配布前再確認）、実機 IME・フォーカス・ライト 100%・ダーク 150%・200%・HC 目視（未判定）、今後の追加編集 API の復旧接続と往復試験。<br>3. 未判定維持: R5 非公開実データ検証および R6 配布・供給網最終確認。 |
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
| **Audits** | [audits/index.md](wiki/audits/index.md) | [AUD-01〜89 全体台帳](wiki/audits/audit-overview.md) / [AUD-34〜40 記録](wiki/audits/AUD-34-40.md) / [AUD-41〜46 記録](wiki/audits/AUD-41-46.md) / [AUD-47〜52 記録](wiki/audits/AUD-47-52.md) / [AUD-53〜54 記録](wiki/audits/AUD-53-54.md) / [AUD-55〜56 記録](wiki/audits/AUD-55-56.md) / [AUD-57〜62 記録](wiki/audits/AUD-57-62.md) / [AUD-63〜65 記録](wiki/audits/AUD-63-65.md) / [AUD-66〜68 移管](wiki/audits/AUD-66-68.md) / [AUD-69〜71 記録](wiki/audits/AUD-69-71.md) / [AUD-72 記録](wiki/audits/AUD-72.md) / [AUD-74〜76 記録](wiki/audits/AUD-74-76.md) / [AUD-77〜78 記録](wiki/audits/AUD-77-78.md) |
| **Testing** | [testing/index.md](wiki/testing/index.md) | [試験ID・再現手順・CI対象SHAマトリクス](wiki/testing/test-and-ci-matrix.md) |
| **Troubleshooting** | [troubleshooting/index.md](wiki/troubleshooting/index.md) | [CI 自己試験・Windows 置換・IME/表示条件の障害記録](wiki/troubleshooting/ci-self-test-and-windows-save.md) |
| **Roadmap** | [roadmap/index.md](wiki/roadmap/index.md) | [R1-B 合格範囲・R2 審査・R3-S1 見積もりと移管台帳](wiki/roadmap/migration-status-and-r3-s1.md) |
