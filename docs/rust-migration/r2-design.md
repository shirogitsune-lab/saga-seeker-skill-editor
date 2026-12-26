# R2 製品設計インデックス（v3.0.0 Rust / GPUI Kit）

作成日: 2026-12-26  
対象ブランチ: `experimental/rust-gpui`（[Draft PR #13](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/pull/13)）  
監査基点: `369ad812173db0877cf58cccf1860430733966a4`  
互換性基準: Python / PySide6 版 `v2.3.0`、および R1-B 代表画面 **版D**（コミット `4e7510db7046389fa59bec202791eefc36f1de4a`）

## 文書の位置づけと承認境界

本文書は、2026-12-26 に開発者が R1-B を技術検証の範囲で正式合格とし、R2 の製品設計を完了した成果物の入口である。**2026-12-26 の開発者決定により R2 は正式合格となり、R3-S1 の実装・試験、新規 Rust 製品コードへの `AGPL-3.0-only` 適用（ルート `LICENSE` は現行 MIT 維持）、製品用 GitHub Actions 構築、および承認済み工程内での `experimental/rust-gpui` への継続的なコミット・push が承認された**（前回監査基点 `64bb3a60dcb07fbcddcbeba30b6035f8b6248f0e`）。

以下は引き続き開発者の個別承認を要する。

- R3-S1 の正式合格、R3-S2 以降への移行、GUI 本実装
- 承認済み設計判断・仕様・安全契約の変更、新しい主要依存の採用
- 今回承認した範囲を超えるライセンス変更（ルート `LICENSE` 変更等）、非公開素材の公開・再配布
- `main` へのコミット・push・マージ、force push・履歴改変、ブランチ削除、Draft PR #13 の Draft 解除・タイトル/本文変更、タグ・Release 作成、旧版配布物の変更・削除

## R2 成果物一覧

R3 以降の実装担当者および独立監査者は、以下の順序で設計成果物を参照する。

| 文書 | 対象節（指示書） | 主な内容 |
|---|---|---|
| [アーキテクチャと互換性対応表](r2-architecture.md) | 4.1・4.2 | v2.3.0 全機能（6タブ＋横断機能）の互換性対応表、v2.3.0 固有挙動の切り分け、`rust/` 3-crate 構成案、責務・依存方向・公開インターフェース・所有権・エラー型・非同期境界・Windows 隔離・依存評価 |
| [ドメインモデル・編集契約・ファイル保護](r2-domain-and-safety.md) | 4.3・4.4 | 正規ドメインモデル、9区画の読取専用判定、HTML/JSON 局所パッチ契約、319件匿名構造集計と合成回帰試験への変換、状態遷移、別名保存・異常系・復旧データの世代管理 |
| [UI/UX・アプリアイコン・R3以降実装計画](r2-ui-and-plan.md) | 4.5・4.6 | v2.3.0 および版Dからの UI/UX 継承と変更一覧、デスクトップ適用版 UI 指針、白と青の狐アイコン（`assets/app_icon_v3.png`）要件、R3 最初の垂直スライス、R3–R7 工程・見積もり・移管台帳・AGPL 公開前手順 |
| [ADR 0016: v3 Rust ワークスペースとコア設計](../adr/0016-v3-rust-workspace-and-core-architecture.md) | 4（ADR） | 既存決定（ADR 0001–0015）、R2 新規提案、および開発者承認待ち事項の区別と根拠 |

## 既存の正本・参照資料との関係

R2 設計は既存の正本を上書きせず、互換性・安全性・権利の前提として参照する。

- **用語と製品仕様**: [用語集（CONTEXT.md）](../../CONTEXT.md)、[引き継ぎ資料（HANDOFF.md）](../HANDOFF.md)、[ADR 0001–0015](../adr/)
- **移行計画と成功条件**: [移行案と受け入れ条件](plan.md)、[成功条件と GUI 選定履歴](decision.md)、[部品対応と設定移行](widgets.md)、[配布計画](delivery.md)
- **R1-B 証跡と供給網**: [移行再開案内](README.md)、[R1-B 計画](r1b-plan.md)、[試験票](trial.md)、[再現手順](reproduce.md)、[依存検査](supply.md)、[工数見積もり（履歴）](effort.md)
- **権利と任意のお願い**: [v3 の権利台帳と適用手順](agpl.md)、[作者からのお願い（REQUESTS.md）](../../REQUESTS.md)（現行 MIT および将来の `AGPL-3.0-only` とは独立した任意声明）

## R2 設計の要約と承認状況（2026-12-26 更新）

2026-12-26 の開発者承認により、[ADR 0016](../adr/0016-v3-rust-workspace-and-core-architecture.md) のうち **4 項目を正式採用**した：
1. `rust/` の **3-crate 構成**（`sheet-core` `#![forbid(unsafe_code)]` / `sheet-app` GUI非依存・Win32 FFI隔離 / `sheet-desktop` GPUI Kit 1.0.0）
2. **性格とスキルの編集可否の分離**（`T-CORE-04b`）
3. **重複 JSON キー検出の全 9 区画拡大**（`T-CORE-02b`）
4. **プロフィールの Undo 履歴共有**（主窓・比較別窓、`T-UI-02b`）

2026-12-26 の追加決定により、R2 正式合格・R3-S1 実装・新規 Rust 製品コードへの `AGPL-3.0-only` 適用・製品用 CI・実験ブランチへの継続 commit/push は承認済みとなった。引き続き開発者の個別判断を要する残余項目は [ADR 0016](../adr/0016-v3-rust-workspace-and-core-architecture.md#3-今後判断する事項開発者承認待ち) に集約している（3 点）：

1. `assets/app_icon_v3.png`（白と青の狐）の公開・再配布条件の確定と正式同梱の可否
2. 非公開ボイスカタログ（`voice_presets.csv`）の配布方針（U05）の確定
3. push 後の GitHub Actions 結果および GPT 独立監査を踏まえた **R3-S1 正式合格** と **R3-S2 以降（R3 全体 40.0–74.0 人日）への移行**（および `main` 統合時のルート `LICENSE` 変更判断）
