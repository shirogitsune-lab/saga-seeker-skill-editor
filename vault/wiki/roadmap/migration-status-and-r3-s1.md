---
title: "R1-B 合格範囲・R2 審査・R3-S1 見積もりと移管台帳"
type: concept
status: active
generated: 2026-12-26
tags:
  - roadmap/r2
  - roadmap/r3-s1
  - aud/45-46
sources:
  - id: r2-ui-and-plan
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/18c410a276e1819d6c4476f374b084ab9fec6c32/docs/rust-migration/r2-ui-and-plan.md"
  - id: r2-design
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/18c410a276e1819d6c4476f374b084ab9fec6c32/docs/rust-migration/r2-design.md"
  - id: commit-135d070
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/135d070"
  - id: commit-18c410a
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/18c410a276e1819d6c4476f374b084ab9fec6c32"
---

# R1-B 合格範囲・R2 審査・R3-S1 見積もりと移管台帳

確認日: 2026-12-26（基点 SHA `18c410a276e1819d6c4476f374b084ab9fec6c32`）。

## 1. 工程別の正式状態（事実と未承認の区別）

| 工程 | 現在の状態 | 根拠・制約 |
|---|---|---|
| **R1-B（技術検証）** | **試作範囲で正式合格済み**（2026-12-26、[`135d070`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/135d070)）。代表画面は版C正式合格・版D参照版。後続の CI 自己試験失敗（Rust #27 履歴）は [`20750f8`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/20750f81f2b57b2d34d34c2ade20bfeaeeec9b5c) で修正・ローカル 5/5 合格・Rust CI (`51910577203`) 確認待ち（[AUD-41](../audits/AUD-41-46.md)） | 合格は合成データによる試作検証の範囲に限定。製品互換性・全実機条件は未保証 |
| **R2（製品設計）** | **AUD-34〜52 補完済み・独立再監査待ち** | 正式合格は未承認（開発者最終判断待ち） |
| **R3-S1（安全基盤）** | **未着手・未承認** | 着手前に AUD-41 解消、R2 正式合格、および初回 push 前 AGPL 準備（[AGPL 4段階手順](../decisions/gpui-and-agpl-timeline.md)）が必要 |
| **R3〜R7（製品実装〜公開）** | **未着手・未承認** | 製品コードの公開、AGPL 発効、素材再配布、リリース公開はいずれも未承認 |

## 2. R3-S1 改訂見積もりと旧値の区別（AUD-46）

`S1-03a`〜`d` の細分化を反映した [`18c410a`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/18c410a276e1819d6c4476f374b084ab9fec6c32) が最新値である。過去の文書や履歴に残る旧値と混同しないこと。

| 対象 | 最新改訂値（AUD-46 反映） | 旧値（参考・廃止） | 内訳（最新） |
|---|---:|---:|---|
| **R3-S1（最初の実装単位）** | **10.0〜17.5 人日（80〜140 人時）** | 8.0〜14.5 人日 | 実装・単体試験 `7.0〜13.0` / 手動・異常系 `1.0〜1.5` / レビュー・修正 `2.0〜3.0` |
| **R3 全体（S1〜S5）** | **40.0〜74.0 人日** | 38.0〜71.0 人日 | コア解析・安全保存・全編集コマンド・画像・Markdown・復旧基盤 |
| **R3〜R7 総合計** | **121.0〜233.0 人日** | 119.0〜230.0 人日 | R3〜R7 の製品化全工程（人間作業ベースの目安） |

## 3. R1-B 残件の 6 工程移管台帳（`135d070` 基準）

| 移管先工程 | 移管された主な残件 |
|---|---|
| **R2（製品設計）** | 3 クレート設計、保存・復旧契約、Windows 置換設計、AGPL 4 段階手順（AUD-34〜46 で補完済み、再監査待ち） |
| **R3（コア実装）** | `S1-01`〜`S1-07`（`S1-03a`〜`d` 含む）の実機検証、`ReplaceFileW`・2 世代復旧・非破壊パッチ・読み取り専用フォールバック |
| **R4（GUI 実装）** | 全 6 タブ、比較別窓、設定画面、新規作成、保存中 6 段階抑止、IME・DPI・ハイコントラスト実機確認 |
| **R5（総合検証）** | v2.3.0 機能同等性、非公開実シート回帰、実機ドライバー・フォント欠落・300ms/先頭空白の追跡、性能再測定 |
| **R6（配布準備）** | 単一 EXE 独立動作・実リンク・SBOM・第三者 NOTICE・署名・AGPL 対応ソースコード提供方法の最終確定 |
| **R7（正式公開）** | リリース判定、既存 MIT リリースとの併存案内、公開後フォロー |

## 4. 開発者承認が必要な項目（ゲート一覧）

- **R2 正式合格と R3-S1 着手**（AUD-41 解消と GPT 独立再監査後）
- **初回 push 前の `AGPL-3.0-only` 適用条件確定**（著作権者表記・対象範囲・MIT 転用表示・NOTICE）
- **アプリアイコン原画（`assets/app_icon_v3.png`）の公開・再配布条件**
- **非公開ボイスカタログ（U05）の取り扱い方針**
- **GitHub 上の特権操作**: `main` マージ、Draft PR #13 の通常 PR 化・本文変更、タグ・Release 作成、ルート `LICENSE` 変更

## 関連ノート

- [AUD-41〜46 監査記録](../audits/AUD-41-46.md) / [AUD-47〜52 監査記録](../audits/AUD-47-52.md)
- [GPUI 採用と AGPL 4段階適用手順](../decisions/gpui-and-agpl-timeline.md)
- [試験ID・再現手順・CIマトリクス](../testing/test-and-ci-matrix.md)
