---
title: "GPUI Kit 採用と AGPL-3.0-only 4段階適用手順・アイコン方針"
type: concept
status: active
generated: 2026-12-26
tags:
  - decisions/licensing
  - agpl/3.0-only
  - aud/45
sources:
  - id: agpl-doc
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/18c410a276e1819d6c4476f374b084ab9fec6c32/docs/rust-migration/agpl.md"
  - id: requests-doc
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/18c410a276e1819d6c4476f374b084ab9fec6c32/REQUESTS.md"
  - id: r2-ui-plan
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/18c410a276e1819d6c4476f374b084ab9fec6c32/docs/rust-migration/r2-ui-and-plan.md"
---

# GPUI Kit 採用と AGPL-3.0-only 4段階適用手順・アイコン方針

確認日: 2026-12-26（監査基点 SHA `11fd35a9592f4771baf2c081d56000d9d350ee7a`、AGPL-3.0-only 適用 GPT 独立監査合格・AUD-62 反映）。

## 現行ライセンスと将来方針の区別

- **現行（変更なし）**: ルート `LICENSE`、Python 版（v2.3.0 まで）、`experiments/` 試作の自作部分は **MIT License** を維持。第三者ライブラリ・ゲーム由来データは各条件を維持。
- **任意声明（`REQUESTS.md`）**: 日英併記の作者による任意のお願い（利用条件ではない）。MITNC は `v1.1` タグ（`35898a4f6658b5317b4cb900c1c011153b6a8f50`）を理念の参考資料に固定し、条文転載・バッジ・SPDX 識別子を設けない。
- **v3.0.0 新規自作 Rust 製品コード（2026-12-26 正式適用・GPT 独立監査合格済み）**: `rust/crates/{sheet-core,sheet-app,sheet-desktop}/` および付属新規自作試験コードへ `AGPL-3.0-only`（`Copyright (c) 2026 shirogitsune-lab`、本文 `rust/LICENSE-AGPL-3.0`、適用開始親 SHA `f3d3f16f52f20d61475bb55276e58b767b443196`、適用開始コミット SHA `b347e5c9e15239b8459ee0cf23bc90cf1965afd4`）を適用済み。ルート `LICENSE` は現行 MIT を維持。

## AGPL-3.0-only 4 段階適用順序（AUD-45 矛盾解消・AUD-62 同期済み）

| 時期 | 確定する事項・証拠 | 未確認時の扱い |
|---|---|---|
| **1. R2 補完（完了・準備段階）** | 対象パス案（`rust/crates/{sheet-core,sheet-app,sheet-desktop}`）、除外範囲、転用元台帳、権利確認事項、確認手順を文書化。**製品用 `Cargo.lock` は未作成** | ルート `LICENSE` 非変更・AGPL 未発効を維持 |
| **2. R2 正式合格・R3-S1 着手承認後（完了）** | ローカルで製品用 `rust/` ワークスペースを作成し、R3-S1 最小依存（外部 18 クレート）と `rust/Cargo.lock` を確定。なお `rfd` は R4 GUI 実装で通常依存として導入予定であり、**R3-S1 時点では未導入**である | 承認前に `rust/` や製品用 `Cargo.lock` を作成しない |
| **3. 製品コードの初回 push（2026-12-26 適用済み・GPT 独立監査合格）** | 固定済み `rust/Cargo.lock`（全 29 件＝Windows 解決 21 件［自作 3＋外部 18］＋非対象ターゲット 8 件）に基づき、SBOM・NOTICE・`cargo audit`（0 件）・`cargo deny`（自作 3 クレート `AGPL-3.0-only` 明示検証）・著作権表示・SPDX・`rust/LICENSE-AGPL-3.0`・適用開始親 SHA（`f3d3f16f52f20d61475bb55276e58b767b443196`）・適用開始コミット SHA（`b347e5c9e15239b8459ee0cf23bc90cf1965afd4`）を確定して適用完了 | ルート `LICENSE` の MIT 維持・非公開素材除外を維持 |
| **4. 配布前（R6–R7・未着手）** | 配布 EXE の SHA-256 に対応するソース・ビルド手順・ロックファイル・通知の未認証取得と再構築を検証（単一 EXE は第 6 条(d)、将来ネットワーク対話版のみ第 13 条） | 未確認なら正式配布へ進まない |

## 次期アプリアイコン（白と青の狐）

v3 のアプリアイコンは `assets/app_icon_v3.png`（白と青の狐、1254×1254 RGBA）を製品要件とする。ローカル限定試作で 7 サイズ ICO・`.res`・単一 EXE 埋め込み・GPUI ウィンドウ HICON 自動読込まで確認済みだが、**公開・再配布条件の確定まで原画・派生 ICO・図柄入り EXE はローカルに限定し、標準ビルド・CI の必須入力にしない**。

## 関連ノート

- [ADR 0001〜0016 索引と採否](adr-index.md)
- [AUD-41〜46 記録](../audits/AUD-41-46.md) / [AUD-53〜54 記録](../audits/AUD-53-54.md)
- [移行状況と R3-S1 計画](../roadmap/migration-status-and-r3-s1.md)
