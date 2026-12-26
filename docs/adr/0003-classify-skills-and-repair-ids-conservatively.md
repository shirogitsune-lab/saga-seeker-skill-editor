# Classify skills and repair IDs conservatively

The editor classifies a position in this order: JSON/HTML mismatch, explicit empty skill, default skill, original skill, then unknown. An original skill requires a non-empty textual name, textual description, and empty or absent type and key; its ID format is unrestricted. Existing arbitrary IDs are preserved, while an edited original with a non-textual, empty, or exactly duplicated ID requires explicit repair consent.

## Consequences

- Existing AI-generated IDs, Japanese IDs, and IDs containing symbols remain valid.
- Pre-existing empty or duplicate IDs remain byte-for-byte unchanged when their skills are not edited.
- New, repaired, and default-replacement originals receive the first unused positive `skN`.
- Default replacement is an advanced destructive operation with two confirmations because the old ID, type, and key are discarded.
- Unrecognized field combinations are displayed read-only rather than coerced into an original skill.

## 2026-12-26 追記（v3 保存後の ID 修復 Undo 制限・開発者承認済み）

2026-12-26 の開発者決定（R3-S2 正式合格・AUD-72 採用、基点 `39490bc6633f46a27cf6faae9a425c38f998338a`）により、v3 の編集履歴におけるスキル ID 修復の取り消し条件を次のとおり確定した。

- 保存前（検証済み保存基準が更新される前）の ID 修復は、同一基準に対する Undo で取り消せる。同一枠の保存前再編集では、既に採番した修復済み `skN` を再利用し、意図しない再採番を行わない。
- ID 修復を保存して検証済み保存基準が更新された後は、保存基準と異なる ID・分類へ戻す Undo/Redo を `InvalidEdit` で拒否し、現在値・世代・`dirty`・履歴を保護する。履歴と出力が食い違う状態で成功を返さない。
- 拒否された操作を越えて、それより過去の履歴へ Undo でさかのぼることはできない。保存後に同じ修復済みスキルの名称・説明を通常編集した場合は、保存後も通常どおり Undo/Redo できる。
- 保存済み ID 修復を取り消せない理由を利用者へ案内する UI 表示は、R4（GUI 実装）へ移管する。
