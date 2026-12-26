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
| 確認基点 SHA | [`190f35b7eacc551bfedeb285f78bc69cfa16548b`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/190f35b7eacc551bfedeb285f78bc69cfa16548b)（Rust Product CI #7・#8 必須 25 試験合格、通常 CI #94 Python 996 試験合格、AUD-53・59〜62・AGPL 適用合格） |
| 現在の工程 | **R1-B**: 試作範囲で正式合格済み（AUD-41 解決済み）。<br>**R2（製品設計）**: **2026-12-26 開発者が正式合格を決定**。<br>**R3-S1（安全基盤）**: AUD-53・59〜62・AGPL 適用が GPT 独立監査合格済みだが、AUD-57/58 の残件として **AUD-63〜65** が指摘されたため **正式合格保留（R3-S2 未承認）**。AUD-63〜65 をローカル修正・全 31 試験（結合/単体 28＋`compile_fail` doctest 3）合格済み、push・CI 起動確認のうえ GPT 独立再監査へ引き渡し。 |
| 最優先の未解決事項 | **[AUD-63〜65 独立再監査](wiki/audits/AUD-63-65.md)**: 結果反映前 Undo の未保存判定（AUD-63）、`SessionId`/`SaveRequestId`/値消費所有権と共有ゲート検査（AUD-64）、初回原本の単一ハンドル 4 項目メタデータ照合（AUD-65）について、push 後の CI 完了確認と GPT 独立再監査を待つ。 |
| 開発者個別承認待ち | R3-S1 正式合格（GPT 独立再監査後）、R3-S2 以降への移行、設計/仕様変更、主要依存追加、承認範囲を超えるライセンス変更（ルート `LICENSE` 変更等）、`assets/app_icon_v3.png` 公開条件、非公開ボイス CSV（U05）、`main` 操作・PR Draft 解除・タグ/Release。 |
| 次に確認する箇所 | 1. [AUD-63〜65 監査記録](wiki/audits/AUD-63-65.md)<br>2. [保存・復旧契約](wiki/architecture/save-and-recovery-contract.md)（AUD-35〜39・42〜44・52・57〜65）<br>3. [移行状況と R3-S1 計画](wiki/roadmap/migration-status-and-r3-s1.md)（AUD-45・46・54・62） |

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
| **Audits** | [audits/index.md](wiki/audits/index.md) | [AUD-01〜65 全体台帳](wiki/audits/audit-overview.md) / [AUD-34〜40 記録](wiki/audits/AUD-34-40.md) / [AUD-41〜46 記録](wiki/audits/AUD-41-46.md) / [AUD-47〜52 記録](wiki/audits/AUD-47-52.md) / [AUD-53〜54 記録](wiki/audits/AUD-53-54.md) / [AUD-55〜56 記録](wiki/audits/AUD-55-56.md) / [AUD-57〜62 記録](wiki/audits/AUD-57-62.md) / [AUD-63〜65 記録](wiki/audits/AUD-63-65.md) |
| **Testing** | [testing/index.md](wiki/testing/index.md) | [試験ID・再現手順・CI対象SHAマトリクス](wiki/testing/test-and-ci-matrix.md) |
| **Troubleshooting** | [troubleshooting/index.md](wiki/troubleshooting/index.md) | [CI 自己試験・Windows 置換・IME/表示条件の障害記録](wiki/troubleshooting/ci-self-test-and-windows-save.md) |
| **Roadmap** | [roadmap/index.md](wiki/roadmap/index.md) | [R1-B 合格範囲・R2 審査・R3-S1 見積もりと移管台帳](wiki/roadmap/migration-status-and-r3-s1.md) |
