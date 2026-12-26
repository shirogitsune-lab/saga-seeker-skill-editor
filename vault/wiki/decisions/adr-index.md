---
title: "ADR 0001〜0016 索引と採否・却下案"
type: concept
status: active
generated: 2026-12-26
tags:
  - decisions/adr
  - governance/approvals
sources:
  - id: adr-0015
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/18c410a276e1819d6c4476f374b084ab9fec6c32/docs/adr/0015-v3-gpui-agpl.md"
  - id: adr-0016
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/18c410a276e1819d6c4476f374b084ab9fec6c32/docs/adr/0016-v3-rust-workspace-and-core-architecture.md"
---

# ADR 0001〜0016 索引と採否・却下案

確認日: 2026-12-26（基点 SHA `18c410a276e1819d6c4476f374b084ab9fec6c32`）。

## ADR 一覧

| ADR | 主題 | 状態 | 備考 |
|---|---|---|---|
| 0001〜0004 | 原本バイト保全・位置対応・保守的スキルID修復・原子的別名保存 | 採用済み（v2/v3 継承） | 非妥協の安全規則 |
| 0005〜0007 | 性格キーワードカタログ限定・公開/非公開フィクスチャ分離・v2 シート契約 | 採用済み（v2/v3 継承） | 9区画の区画独立原則 |
| 0008〜0013 | AI Markdown v2・`<br>` 意味改行・オフラインガイド・思い出タグ表現 | 採用済み（v2/v3 継承） | 損失あり変換・`PIPE`/`JSON` 維持 |
| 0014 | 新規 v3 向け MITNC 適用案 | **不採用（2026-12-23）** | 任意声明 `REQUESTS.md` へ分離 |
| 0015 | v3 の Rust＋GPUI Kit・Windows 11 x64・単一 EXE・`AGPL-3.0-only` 方針 | 採用済み（準備段階） | 発効は R3 初回 push 前ゲート後 |
| 0016 | v3 Rust 3クレート構成・コア安全設計・互換改善 3 件 | **4項目正式採用（2026-12-26）** | 素材権利・AGPL 発効・R3 着手は承認待ち |

## 2026-12-26 正式採用 4 項目（ADR 0016）

1. **3-crate 構成**（`sheet-core` / `sheet-app` / `sheet-desktop`）→ [3クレート構成](../architecture/three-crate-workspace.md)
2. **性格とスキルの編集可否分離**（`T-CORE-04b`）→ [v2.3.0 互換性](../compatibility/v230-tabs-and-sections.md)
3. **重複 JSON キー検出の全 9 区画拡大**（`T-CORE-02b`）→ [v2.3.0 互換性](../compatibility/v230-tabs-and-sections.md)
4. **プロフィール比較の Undo 履歴共有**（`T-UI-02b`）→ [v2.3.0 互換性](../compatibility/v230-tabs-and-sections.md)

## 却下・見送り済みの代替案

- **MITNC のライセンス採用（ADR 0014）**: ライセンス制限にはせず、任意のお願い（`REQUESTS.md`、v1.1 理念参照のみ）へ分離。
- **2-crate 案 / 4-crate 以上細分化**: 2-crate は非 GUI 試験のたびに GPUI 再リンク（約 50 秒）と `unsafe` 混在を招くため不採用。4-crate 以上は管理負荷過多のため見送り。
- **R1-B 小規模最適化**: 診断ビルド差（約 3.96 MiB）はアプリ側の不要保持ではなく、機能維持のまま有意削減できないため不採用。同期チェックポイント維持。
- **保守終了依存（`chrono`・`kuchiki`）**: 不採用。

## 関連ノート

- [GPUI 採用と AGPL 4段階適用手順](gpui-and-agpl-timeline.md)
- [3クレート構成](../architecture/three-crate-workspace.md)
- [移行状況と R3-S1 計画](../roadmap/migration-status-and-r3-s1.md)
