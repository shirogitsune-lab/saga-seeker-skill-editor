---
title: "v2.3.0 6タブ・9区画・319件構造集計と承認済み互換差分"
type: concept
status: active
generated: 2026-12-26
tags:
  - compatibility/v230
  - domain/character-sheet
  - survey/319-sheets
sources:
  - id: r2-arch
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/18c410a276e1819d6c4476f374b084ab9fec6c32/docs/rust-migration/r2-architecture.md"
  - id: r2-domain
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/18c410a276e1819d6c4476f374b084ab9fec6c32/docs/rust-migration/r2-domain-and-safety.md"
  - id: context-doc
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/18c410a276e1819d6c4476f374b084ab9fec6c32/CONTEXT.md"
---

# v2.3.0 6タブ・9区画・319件構造集計と承認済み互換差分

確認日: 2026-12-26（基点 SHA `18c410a276e1819d6c4476f374b084ab9fec6c32`）。互換基準は Python/PySide6 版 `v2.3.0`。

## 6タブ・9区画とバイト保全契約

- **6タブ固定順**: 基本情報 / ステータス / スキル / 性格キーワード / 思い出 / ボイス・追加アイコン（`V230_TABS` で固定）。
- **9区画独立診断**: `name`, `profile`（7項目・`<br>` 意味改行）, `status`（可視6能力＋非表示 `charm`）, `icon`（読込時非デコード）, `skills`（最大6枠・96件カタログ・2段階保護置換）, `personalities`（厳密6枠・150件カタログ限定）, `memories`（6枠表示境界・追加上限15件・`PIPE`/`JSON` タグ維持）, `voiceId`（JSON専用・欠落CSV時保持）, `subIcons`（最大8件・JSON専用・WebP 512角 q90）。
- **不変性**: 入力 HTML をバイト列として扱い、対象 JSON トークンと直接子 HTML 要素のみを局所パッチする。未編集区画・未知キー・未知属性・混在改行（LF/CRLF）は 1 バイト単位で保持し、本番保存経路で未編集区間の一致を必ず検証する。

## 319 件実シート匿名構造集計から得た合成回帰（`T-SURVEY-01`〜`08`）

再識別不能な静的構造集計（全 319 件、71 KB〜1.98 MB、UTF-8・BOM 0 件・`formatVersion: "1.0.0"`）により確認した実データの構造バリエーションを、公開可能な新規合成試験へ変換した（標本からの全件互換性推定は行わない）：

- **混在改行と `<br>`**: LF+CRLF 混在 275 件（86.2%）、LF のみ 44 件、`<br>` 含有 318 件 → `T-SURVEY-01`
- **未知キーと任意キー**: 未知キー `nameReading` 4 件、`characterId` 欠落 142 件 → `T-SURVEY-02`, `T-SURVEY-03`
- **スキル多様性（1,741 件）**: 非 `skN` ID 1,130 件、`skN` 561 件、空/null ID 50 件（10 シート）、重複 ID 1 シート、`key` 欠落 6 件、末尾空枠等による `ul#skills-value > li` 件数差 51 シート → `T-SURVEY-04`〜`06`
- **思い出・画像**: 15 件上限シート 59 件（`T-SURVEY-07`）、埋込画像 WebP 702 件＋PNG 1 件（`T-SURVEY-08`：R3-S2 では既存 PNG 保持を検証済み、512×512 WebP 変換は R3-S3 へ移管）
- **R3-S2 実装・検証状況**: 全 9 区画の解析・局所パッチ（`docs/rust-migration/r3-s2-compatibility-matrix.md`）、`T-SURVEY-01`〜`08` 合成回帰（`s2_11_survey_319_synthetic_regression_suite`）、および固定 SHA `27b38bf9` Python v2.3.0 との複数区画差分比較（`s2_12_differential_comparison_all_sections_against_v230`）をローカル検証済み（GPT 独立再監査待ち）。なお、`S2-12` の「差分ゼロ」は合成入力 1 件の 9 区画診断と、名前・プロフィール・ステータス・思い出のタイトルとタグを編集した出力の比較に限られる。スキル・性格・思い出の表示境界（6↔7）をまたぐ移動の固定版 Python 比較は AUD-70 として R3-S3 初期へ移管した。

## 2026-12-26 承認済みの v2.3.0 からの互換性変更 3 件

v2.3.0 との比較試験から除外できるのは、以下の承認済み 3 件のみとする（[ADR 0016](../decisions/adr-index.md)）：

| 項目 | v2.3.0 の挙動 | v3 の期待値 | 試験 ID |
|---|---|---|---|
| 性格とスキルの編集可否分離 | スキル由来の読取専用で性格編集も遮断 | `whole_sheet_read_only` と `personality_read_only` のみ判定。スキル異常時も正常性格を編集可（逆も可） | `T-CORE-04b` |
| 重複 JSON キー検出の全 9 区画拡大 | ルート・`voiceId`・`subIcons` のみ検出 | 全 9 区画で検出し該当区画のみ読取専用化。所属特定不能な重複は全シート読取専用 | `T-CORE-02b` |
| プロフィール比較の Undo 履歴共有 | `setPlainText` 同期で受信側 Undo 履歴が消去 | 主窓・別窓が同一 `Session` の履歴を共有（交互編集・反対窓 Undo/Redo・閉窓後保持・別シート分離） | `T-UI-02b` |

## 関連ノート

- [3クレート構成と責務](../architecture/three-crate-workspace.md)
- [ADR 0001〜0016 索引](../decisions/adr-index.md)
- [試験ID・再現手順・CIマトリクス](../testing/test-and-ci-matrix.md)
