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
| 確認基点 SHA | [`fc04c0f22fca5ff2fbe0084eec561a64e0ec8379`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/fc04c0f22fca5ff2fbe0084eec561a64e0ec8379)（R3-S3 前回監査基点。Rust Product CI #17・#18［PR マージ SHA `507380c3`］各 54 件成功、通常 CI #99 Python 3.11・3.13 各 498 件成功。R3-S2 正式合格基点は `39490bc`） |
| 現在の工程 | **R1-B**: 試作範囲で正式合格済み。<br>**R2（製品設計）**: 正式合格済み。<br>**R3-S1（安全基盤）**: 正式合格済み（`d31748e`）。<br>**R3-S2（全 9 区画コア・局所パッチ・319 件由来合成回帰）**: 正式合格済み（`39490bc`・AUD-72 保存後 Undo 制限を正式採用）。<br>**R3-S3（カタログ・画像処理）**: 開発者が **案 A（`image`＋`webp`＋`libwebp-sys`、`WebpEncoder` 隔離）を正式承認**。AUD-74・75 修正および `S3-09` 実画素 512×512 WebP 品質 90 変換を実装・ローカル 57 試験で検証済み（**R3-S3 正式合格保留・独立再監査待ち**）。R3-S4 以降は未承認。 |
| 最優先の未解決事項 | 1. **R3-S3 独立再監査（AUD-74・75・S3-09）および R3-S3 正式合格判断**（[AUD-74〜76 記録](wiki/audits/AUD-74-76.md)）。<br>2. R3-S4 初期移管: **AUD-76**（S2・S3 の ID と試験関数名の機械照合）。<br>3. R4 移管事項: 保存済み ID 修復を取り消せない理由の GUI 案内、および AUD-66（複数ウィンドウ・非同期処理実装前）。 |
| 開発者個別承認待ち | R3-S3 正式合格（GPT 独立再監査後）、R3-S4 以降への移行、設計/仕様変更、追加の主要依存導入、承認範囲を超えるライセンス変更（ルート `LICENSE` 変更等）、`assets/app_icon_v3.png` 公開条件、非公開ボイス CSV（U05）、`main` 操作・PR Draft 解除・タグ/Release。 |
| 次に確認する箇所 | 1. [AUD-74〜76 監査記録および S3-09 実装記録](wiki/audits/AUD-74-76.md)<br>2. [試験ID・再現手順・CI対象SHAマトリクス](wiki/testing/test-and-ci-matrix.md)<br>3. [移行状況と R3-S1/S2/S3 計画](wiki/roadmap/migration-status-and-r3-s1.md) |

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
| **Audits** | [audits/index.md](wiki/audits/index.md) | [AUD-01〜76 全体台帳](wiki/audits/audit-overview.md) / [AUD-34〜40 記録](wiki/audits/AUD-34-40.md) / [AUD-41〜46 記録](wiki/audits/AUD-41-46.md) / [AUD-47〜52 記録](wiki/audits/AUD-47-52.md) / [AUD-53〜54 記録](wiki/audits/AUD-53-54.md) / [AUD-55〜56 記録](wiki/audits/AUD-55-56.md) / [AUD-57〜62 記録](wiki/audits/AUD-57-62.md) / [AUD-63〜65 記録](wiki/audits/AUD-63-65.md) / [AUD-66〜68 移管](wiki/audits/AUD-66-68.md) / [AUD-69〜71 記録](wiki/audits/AUD-69-71.md) / [AUD-72 記録](wiki/audits/AUD-72.md) / [AUD-74〜76 記録](wiki/audits/AUD-74-76.md) |
| **Testing** | [testing/index.md](wiki/testing/index.md) | [試験ID・再現手順・CI対象SHAマトリクス](wiki/testing/test-and-ci-matrix.md) |
| **Troubleshooting** | [troubleshooting/index.md](wiki/troubleshooting/index.md) | [CI 自己試験・Windows 置換・IME/表示条件の障害記録](wiki/troubleshooting/ci-self-test-and-windows-save.md) |
| **Roadmap** | [roadmap/index.md](wiki/roadmap/index.md) | [R1-B 合格範囲・R2 審査・R3-S1 見積もりと移管台帳](wiki/roadmap/migration-status-and-r3-s1.md) |
