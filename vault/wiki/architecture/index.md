# Architecture 分野索引

[マスター索引](../../index.md) · [Wiki 索引](../index.md)

- [3クレート構成と責務・依存方向](three-crate-workspace.md) — `sheet-core` / `sheet-app` / `sheet-desktop` の境界、`unsafe` 隔離、所有権（`Vec<u8>` → `Arc<[u8]>`）
- [保存・復旧契約と Windows 保護設計](save-and-recovery-contract.md) — 状態 6 層分離、連続保存基準（AUD-35）、`SaveUncertain`（AUD-36）、`ReplaceFileW` と外部更新保護（AUD-37・42〜44）、復旧再障害（AUD-38）、保存中抑止（AUD-39）
