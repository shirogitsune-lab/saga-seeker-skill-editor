---
okf_version: "0.3"
title: "Saga & Seeker Skill Editor 知識ベース索引"
description: "GitHub 共有方式で運用する Saga & Seeker Skill Editor（v2.3.0 保守および v3.0.0 Rust/GPUI Kit 移行）の公式知識ベース索引。"
---

# Saga & Seeker Skill Editor 知識ベース索引

GitHub 上でこのページを開いた独立監査担当者および開発者が、プラグインや過去の会話履歴なしで現在の判断・根拠・未解決事項・次の確認先を追跡できる入口である。

## 現在のスナップショット（2026-12-31）

| 項目 | 値・状態 |
|---|---|
| 対象リポジトリ / ブランチ | `shirogitsune-lab/saga-seeker-skill-editor` / `experimental/rust-gpui`（[Draft PR #13](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/pull/13)） |
| 確認基点 SHA | 独立監査基点: [`758220ba584bf425ec3ac66e10afb45826688d7a`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/758220ba584bf425ec3ac66e10afb45826688d7a)（push #67 `52892496554` / PR #68 `52892503712` / Python #124 `52892503747` 成功。**`AUD-125`・`126`・`127` 合格、`R4-G3c` 部分合格継続、`AUD-128`・`129` ローカル修正 `2c0d960`／独立再監査待ち、`R4-G3d+` 未承認/保留**） |
| 現在の工程 | **R1-B〜R3 (`23c3c8b`)・R4-G1 (`24692b7`)・R4-G2 (`022bb07`)・GPUI Kit Wasm 試作・R4-G3a (`139885d`)・`DOC-01`・`493aabb`・`PERF-CI-01`・R4-G3b (`5212645`)**: 正式合格・完了。<br>**`AUD-96`〜`AUD-118`**: 正式合格維持。**`AUD-119`（通常編集 UID 追従）・`AUD-120`〜`127`**: 合格（`b66f160`・`758220b`、`AUD-123` 物理 IME は `未判定` 維持）。<br>**R4-G3 初期対応（`AUD-94`・`AUD-95`・表示文言整理）**: コード・CI 自動試験範囲で独立監査合格維持。Windows 実窓手動確認・物理日本語 IME は `未判定` 維持。<br>**R4-G3c（Tab 3 スキル編集画面）**: **部分合格継続（`758220b`、140/140＝必須 137＋doctest 3、`R4-G3C` 17、自己試験 86/86、欠落否定 6/6 検出、Windows 実窓 10 試験はローカル合格記録として CI/GPT 独立再現と区別）。`AUD-128`・`AUD-129` は `2c0d960` でローカル修正・同期・検証済み（141/141＝必須 138＋doctest 3、`R4-G3C` 18 件、自己試験 87/87、`nextest` 138/138、実窓 10/10、push 後 CI・GPT 独立再監査待ち／未正式合格）**。<br>**R4-G3d（統合）・Web 本格実装・公開方針・リポジトリ改名・Pages 有効化**: 未承認・保留維持。 |
| 最優先の未解決事項 | 1. **`AUD-128`・`129`（`2c0d960` ローカル修正済み）の push 後 GitHub Actions および GPT 独立再監査確認**。<br>2. **v3 改名・`nameReading`・GPUI Kit Wasm 試作と同時公開計画（案 A 標準 67.0 人日 対 案 B 標準 105.0 人日・+38.0 人日/+56.7%）の開発者判断**。<br>3. Web 本番化前の未解決点: 全角記号 `／` の豆腐（日本語サブセット OFL フォント同梱で解消見込み）、Chrome/Edge/Firefox 実機での物理日本語 IME、非空 `nameReading` 削除仕様（実ゲーム確認待ち）。<br>4. 実機目視・物理 IME（R4 全体合格前必須・未判定）: Windows 実窓手動確認・物理日本語 IME（`AUD-94`/`95` 追試手順あり）、OS ネイティブダイアログ、OS ポインター DnD、マウス/Tab 巡回、ライト 100%・ダーク 150%・200%・HC の折り返し・文字切れ・比較別窓操作。R5 非公開実データ検証・R6 配布確認（AUD-89 再確認含む）は未判定維持。 |
| 開発者個別承認待ち | 案 A（Windows 先行）対 案 B（Windows＋Web 同時）の採択、R4-G3d 以降着手、Web 本格実装、非空 `nameReading` 削除仕様、Web 同梱フォント選定、GitHub リポジトリ改名、GitHub Pages 有効化/公開、設計/仕様変更、追加の主要依存導入、承認範囲を超えるライセンス変更、`assets/app_icon_v3.png` 公開条件、非公開ボイス CSV（U05）、`main` 操作・PR Draft 解除・タグ/Release。 |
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
| **Audits** | [audits/index.md](wiki/audits/index.md) | [AUD-01〜129 全体台帳](wiki/audits/audit-overview.md) / [AUD-34〜40 記録](wiki/audits/AUD-34-40.md) / [AUD-41〜46 記録](wiki/audits/AUD-41-46.md) / [AUD-47〜52 記録](wiki/audits/AUD-47-52.md) / [AUD-53〜54 記録](wiki/audits/AUD-53-54.md) / [AUD-55〜56 記録](wiki/audits/AUD-55-56.md) / [AUD-57〜62 記録](wiki/audits/AUD-57-62.md) / [AUD-63〜65 記録](wiki/audits/AUD-63-65.md) / [AUD-66〜68 移管](wiki/audits/AUD-66-68.md) / [AUD-69〜71 記録](wiki/audits/AUD-69-71.md) / [AUD-72 記録](wiki/audits/AUD-72.md) / [AUD-74〜76 記録](wiki/audits/AUD-74-76.md) / [AUD-77〜78 記録](wiki/audits/AUD-77-78.md) |
| **Testing** | [testing/index.md](wiki/testing/index.md) | [試験ID・再現手順・CI対象SHAマトリクス](wiki/testing/test-and-ci-matrix.md) |
| **Troubleshooting** | [troubleshooting/index.md](wiki/troubleshooting/index.md) | [CI 自己試験・Windows 置換・IME/表示条件の障害記録](wiki/troubleshooting/ci-self-test-and-windows-save.md) |
| **Roadmap** | [roadmap/index.md](wiki/roadmap/index.md) | [R1-B 合格範囲・R2 審査・R3-S1 見積もりと移管台帳](wiki/roadmap/migration-status-and-r3-s1.md) |
