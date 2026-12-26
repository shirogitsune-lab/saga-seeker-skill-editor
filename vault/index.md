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
| 確認基点 SHA | [`8ecb4a4ad865cfef1a7012de5327a13ab36a9692`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/8ecb4a4ad865cfef1a7012de5327a13ab36a9692)（AUD-41 修正: [`20750f8`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/20750f81f2b57b2d34d34c2ade20bfeaeeec9b5c)） |
| 現在の工程 | **R1-B**: 試作範囲で正式合格済み（2026-12-26、版C正式合格・版D参照版）。AUD-41 自己試験修正（`20750f8`）はローカル 5/5 合格、[Rust R0 (`51910577203`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51910577203) 確認待ち。<br>**R2（製品設計）**: AUD-34〜52 補完済み、独立再監査および R2 正式合格・R3-S1 着手判断待ち。 |
| 最優先の未解決事項 | **[AUD-41 CI 結果待ち](wiki/audits/AUD-41-46.md)**: 過去の [Rust R0 #27 GPUI ジョブ](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51903973040/job/160473694592) 失敗に対し [`20750f8`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/20750f81f2b57b2d34d34c2ade20bfeaeeec9b5c) で起動状態分類と単体・否定・結合自己試験を再設計済み。Rust CI (`51910577203`) の最終合否確認待ち（通常 Python CI 成功と区別する）。 |
| 開発者承認待ち | R2 正式合格、R3-S1 着手（改訂見積もり 10.0〜17.5 人日 / 80〜140 人時）、`assets/app_icon_v3.png` 公開・再配布条件、非公開ボイス CSV（U05）、初回 push 前 `AGPL-3.0-only` 適用承認。 |
| 次に確認する箇所 | 1. [AUD-41〜46 監査記録](wiki/audits/AUD-41-46.md) と [AUD-47〜52 監査記録](wiki/audits/AUD-47-52.md)<br>2. [保存・復旧契約](wiki/architecture/save-and-recovery-contract.md)（AUD-35〜39・42〜44・52）<br>3. [移行状況と R3-S1 計画](wiki/roadmap/migration-status-and-r3-s1.md)（AUD-45・46） |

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
| **Audits** | [audits/index.md](wiki/audits/index.md) | [AUD-01〜52 全体台帳](wiki/audits/audit-overview.md) / [AUD-34〜40 記録](wiki/audits/AUD-34-40.md) / [AUD-41〜46 記録](wiki/audits/AUD-41-46.md) / [AUD-47〜52 記録](wiki/audits/AUD-47-52.md) |
| **Testing** | [testing/index.md](wiki/testing/index.md) | [試験ID・再現手順・CI対象SHAマトリクス](wiki/testing/test-and-ci-matrix.md) |
| **Troubleshooting** | [troubleshooting/index.md](wiki/troubleshooting/index.md) | [CI 自己試験・Windows 置換・IME/表示条件の障害記録](wiki/troubleshooting/ci-self-test-and-windows-save.md) |
| **Roadmap** | [roadmap/index.md](wiki/roadmap/index.md) | [R1-B 合格範囲・R2 審査・R3-S1 見積もりと移管台帳](wiki/roadmap/migration-status-and-r3-s1.md) |
