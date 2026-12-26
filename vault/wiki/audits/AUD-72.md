---
title: "AUD-72 監査記録（スキル ID 修復の履歴整合と保存後 Undo）"
type: concept
status: active
generated: 2026-12-26
tags:
  - audits/r3-s2
  - aud/72
  - skills/id-repair
sources:
  - id: commit-7271e01
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/7271e01e9cf6064fda8b9ab26f5328fec02a86c3"
  - id: rust-product-ci-13
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51947874430"
  - id: rust-product-ci-14
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51947879938"
  - id: python-ci-97
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51947879926"
---

# AUD-72 監査記録（スキル ID 修復の履歴整合と保存後 Undo）

確認日: 2026-12-26（監査基点 SHA `7271e01e9cf6064fda8b9ab26f5328fec02a86c3`）。

## 1. 修正前の独立監査結果（基点 `7271e01`）

- [Rust Product #13 (`51947874430`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51947874430): 46 件成功（AUD-72 修正前の結果）。
- [Rust Product #14 (`51947879938`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51947879938): 46 件成功（PR マージ SHA `2c4a312d40fea90e43cf1e96f522a70b670bd823`、AUD-72 修正前の結果）。
- 通常 [CI #97 (`51947879926`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51947879926): Python 3.11・3.13 各 498 件成功（AUD-72 修正前の結果）。
- AUD-69 の通常スキル編集、思い出編集・移動、遅延保存、複数区画の回帰試験は確認済み。スキル ID 修復の経路を AUD-72 として分離した。

## 2. 静的監査の所見とローカル再現結果

- **静的監査の所見**: `sheet-core/src/sheet.rs` の `edit_original_skill` が同意付き ID 修復で未使用 `skN` を生成する一方、`sheet-app/src/session.rs` の `edit_original_skill` は名前・説明だけを更新し、`rebuild_draft` も名前・説明だけを比較していた。また、保存前に同じ枠を再編集すると `next_unused_skill_id` が自身の修復済み ID を使用済みとみなして再採番する構造だった。
- **ローカル NTFS 再現結果（修正前）**: 空 ID の「空ID技」に対して名前・説明を変えず `repair_id_confirmed = true` で修復したところ、編集直後の `Session::skills()[1]` が `id = Some("")`・`kind = OriginalNeedsIdRepair` のまま残ることを確認した（`s2_session_multi_section.rs:670` で失敗）。

## 3. 修正内容と設計上の選択肢

- **修正内容（修正済み・独立再監査待ち）**:
  1. `sheet-core/src/sheet.rs`: 同一枠の再編集で既存の修復済み `skN` を再利用するよう修正し、`effective_skill_id`・`effective_skill_kind` を追加した。
  2. `sheet-app/src/session.rs`: `Session::edit_original_skill` で実効 ID と分類（`Original`）を履歴へ反映し、`rebuild_draft` で保存基準と ID または分類が異なる場合に `Err(CoreError::InvalidEdit)` を返すよう修正した。`undo()`・`redo()` は失敗時に履歴・現在値・`dirty` を保持する。
  3. `rust/crates/sheet-app/tests/s2_session_multi_section.rs`・`scripts/verify_rust_test_results.py`: 同意なし拒否、ID のみ修復、名前・説明を伴う修復、同一枠再編集での非再採番、保存前 Undo/Redo、保存後 Undo の拒否と状態保持、修復済みスキル再編集後の保存後 Undo/Redo、遅延保存適用前 Undo を検証する `aud_72_skill_id_repair_history_and_post_save_undo` を `S2-13` 必須試験へ追加した（ローカル全 47 試験合格）。
- **2026-12-26 開発者正式採用・R3-S2 正式合格（基点 `39490bc`）**:
  - [Rust Product #15 (`51949513226`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51949513226)（`39490bc`）・[#16 (`51949519703`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51949519703)（PR マージ SHA `3320eb8e0259510f365f23e88a354b4353b6f4f9`）各 47 件成功（必須 44＋`compile_fail` 3、Rust 成果物 20 件ハッシュ一致）、通常 [CI #98 (`51949519717`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51949519717) Python 3.11・3.13 各 498 件成功（各 5 件対象外）を確認。
  - 現行の Undo 仕様（保存済み ID 修復に対する保存基準越え Undo/Redo を `InvalidEdit` で拒否し、拒否された操作を越えて過去の履歴に戻れない仕様）を正式採用し、`docs/adr/0003-classify-skills-and-repair-ids-conservatively.md` へ追記した。保存済み ID 修復を取り消せない理由の GUI 案内は R4 へ移管した。
  - 追加試験 **AUD-73**（`null`・重複 ID の片方修復による再分類・未編集バイト保持・保存後 Undo 連続拒否）を R3-S3 初期で実装・ローカル検証済み（独立監査待ち）。

## 関連ノート

- [AUD-01〜72 全体台帳](audit-overview.md) / [AUD-69〜71 監査記録・移管台帳](AUD-69-71.md)
- [試験ID・再現手順・CI対象SHAマトリクス](../testing/test-and-ci-matrix.md)
- [移行状況と R3-S1/S2 計画](../roadmap/migration-status-and-r3-s1.md)
