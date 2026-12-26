---
title: "v3 Rust 3クレート構成と責務・依存方向"
type: concept
status: active
generated: 2026-12-26
tags:
  - architecture/rust
  - r2/design
  - adr/0016
sources:
  - id: r2-arch
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/18c410a276e1819d6c4476f374b084ab9fec6c32/docs/rust-migration/r2-architecture.md"
  - id: adr-0016
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/18c410a276e1819d6c4476f374b084ab9fec6c32/docs/adr/0016-v3-rust-workspace-and-core-architecture.md"
---

# v3 Rust 3クレート構成と責務・依存方向

2026-12-26 開発者正式採用（[ADR 0016 索引](../decisions/adr-index.md)）。確認日: 2026-12-26（R2 正式合格・R3-S1 実装承認および新規 Rust 製品コードへの `AGPL-3.0-only` 適用承認済み）。製品用 `rust/` 3 クレートは R3-S1 範囲でローカル作成・18 試験合格済み（GitHub Actions 検証・GPT 独立監査待ち）。

## 採用理由と依存方向

GPUI Kit 1.0.0 を含む release ビルドはクリーン約 195 秒・1 行差分約 50 秒を要するため、非 GUI の編集コアと Windows 保存・障害注入を GUI クレートから分離し、`unsafe` を `sheet-app` の Win32 FFI 層だけに隔離する。

```mermaid
flowchart TD
    Desktop["sheet-desktop (bin, #![forbid(unsafe_code)])<br/>GPUI Kit 1.0.0 / rfd / 6タブ・別窓・3テーマ"]
    App["sheet-app (lib, #![deny(unsafe_code)])<br/>Session / 原本保護・ReplaceFileW / 復旧控え / 設定移行"]
    Core["sheet-core (lib, #![forbid(unsafe_code)])<br/>HTML・JSONスパン解析 / 局所パッチ / カタログ / MD v2 / 画像変換"]
    Desktop --> App
    Desktop --> Core
    App --> Core
```

- **禁止事項**: `sheet-core` から GUI（GPUI）・Windows API・実ファイル変更への依存、および `sheet-core` 内の `unsafe` は全面禁止。ライブラリ層は `thiserror` の構造化 `Result` を返し、本番経路の `unwrap()` / `expect()` を禁止する。
- **所有権境界（AUD-40）**: 呼び出し元がファイル読込で得た `Vec<u8>` を `load_character_sheet(raw: Vec<u8>, ...)` へムーブで渡し、`sheet-core` 入口で 1 度だけ `Arc::<[u8]>::from(raw)` へ変換して `OriginalBytes(Arc<[u8]>)` として所有する。
- **依存方針**: `chrono`・`kuchiki` は不採用。`rfd`（`0.18.0`）は `sheet-desktop` の通常依存へ正規化し SBOM へ収録する。

## 関連ノート

- [保存・復旧契約と Windows 保護設計](save-and-recovery-contract.md)
- [ADR 0001〜0016 索引と採否](../decisions/adr-index.md)
- [移行状況と R3-S1 計画](../roadmap/migration-status-and-r3-s1.md)
