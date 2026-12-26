# Audits（独立監査記録）

独立監査（GPT）の指摘番号 `AUD-01`〜`AUD-68` について、問題・修正箇所・修正コミット・検証結果・独立再監査の有無・残件を管理する分野である。

## ノート一覧

- [AUD-01〜68 全体台帳](audit-overview.md) — 公開根拠が残る監査番号の一覧と、公開文書上で個別根拠が欠落している番号範囲の明示
- [AUD-34〜40 監査記録](AUD-34-40.md) — R1-B 自己試験強化（`49ab59a`）および R2 設計・安全・ライセンス補完（`09d1a7d`・`1736852`）
- [AUD-41〜46 監査記録](AUD-41-46.md) — AUD-41 自己試験再設計（`20750f8`・Rust R0 #28 で解決）と Windows 置換設計・AGPL 4段階順序・連続保存/S1 改訂見積もり（`fc59dc3`・`2753433`・`18c410a`）
- [AUD-47〜52 監査記録](AUD-47-52.md) — 試験 ID・実在パス・ReplaceFileW 記録・整合性検査・キャッシュ除外・保存段階 8 順序統一（GPT 合格済み、AUD-50 残件を AUD-53 へ移管）
- [AUD-53〜54 監査記録](AUD-53-54.md) — 正本・Vault ID 単位双方向検査（AUD-53 GPT 合格済み）と状態同期（AUD-54 残件を AUD-62 で解消）
- [AUD-55〜56 監査記録](AUD-55-56.md) — 公開用監査成果物サニタイズと製品用 Rust GitHub Actions 構築（残件を AUD-61 で強化）
- [AUD-57〜62 監査記録](AUD-57-62.md) — AUD-59〜62 独立監査合格、AUD-57 残件（AUD-65）・AUD-58 残件（AUD-63・64）とも独立監査合格済み
- [AUD-63〜65 監査記録](AUD-63-65.md) — 結果反映前 Undo の未保存判定、保存要求/結果の識別と値消費所有権、初回原本フルメタデータ照合（GPT 独立監査合格・R3-S1 正式合格）
- [AUD-66〜68 移管・改善記録](AUD-66-68.md) — AUD-66（R4 移管）・AUD-67（R3-S2 初期記述修正）・AUD-68（CI Node.js 20 警告保守移管）

## 関連分野

- [Architecture（設計・安全契約）](../architecture/index.md)
- [Testing（試験・CI マトリクス）](../testing/index.md)
- [Troubleshooting（障害・トラブルシュート）](../troubleshooting/index.md)
- [Roadmap（移行状況・R3-S1 計画）](../roadmap/index.md)
