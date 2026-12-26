---
title: "知識ベースの目的とGitHub共有運用方針"
type: meta
created: 2026-12-26
updated: 2026-12-26
tags:
  - meta/purpose
  - governance/github-shared
status: active
---

# 知識ベースの目的と GitHub 共有運用方針

## 対象製品と目的

本知識ベース（`vault/`）は、Windows デスクトップアプリケーション **Saga & Seeker Skill Editor**（現行 Python/PySide6 版 `v2.3.0` および次期 Rust/GPUI Kit 版 `v3.0.0` 移行計画）に関する設計判断、互換性契約、監査履歴、試験条件、障害知見、工程移管を GitHub 上で共有・追跡するための公式索引である。

GitHub 上で [index.md](index.md) を開いた第三者・独立監査担当者が、専用プラグインや過去の会話履歴を持たずに、現在の決定事項・根拠・未解決事項・次の確認先へ到達できる状態を維持する。

## 役割分担と承認境界

| 役割 | 担当範囲 |
|---|---|
| **Gemini（実装・記録担当）** | 承認範囲内の調査、実装、試験、原典文書および `vault/` の更新、`vault-lint --strict` 検証、実験ブランチへのコミット・通常 push |
| **GPT（独立監査担当）** | GitHub 上の同一 SHA における差分・原典・CI 結果・`vault/` 整合性の独立コードレビューおよび技術監査 |
| **開発者（最終判断）** | 要件・優先順位の決定、設計採用、R2 正式合格・R3 着手、素材公開条件・AGPL 発効、`main` 統合・Release 公開の最終判断 |

## 正本との関係と食い違い時の扱い

- **実装済みの挙動**: 対象 SHA のソースコードと自動試験を最終正本とする。
- **設計意図・互換契約**: ルートの `CONTEXT.md`、`docs/HANDOFF.md`、`docs/adr/`、および `docs/rust-migration/` の設計文書を正本とする。
- **承認範囲**: 開発者の明示的な決定記録を正本とする。
- **実行結果**: 対象 SHA に紐づく GitHub Actions 実行記録および公開 CSV を正本とする。
- **食い違い発生時**: `vault/` の要約だけを根拠に仕様や承認状態を変更してはならない。両方の一次根拠を併記し、未解決事項として記録したうえで正本側を検証・更新する。

## 公開範囲と厳守事項

- 公開するのは、本プロジェクト向けに編集した OKF v0.3 準拠の Markdown と最小限の `.gitignore` のみとする。
- 既存文書を `vault/raw/` へ複製しない（原典はコミット固定 GitHub URL で直接参照する）。
- 私用チャット、個別作業指示書、実キャラクターシート、個人名・絶対パス、生ログ、認証トークン、非公開アイコン原画（`assets/app_icon_v3.png`）、派生 ICO、非公開ボイス CSV（`voice_presets.csv`）は本文・引用・リンク・メタデータ・[log.md](log.md) のいずれにも含めない。
- 関連索引: [マスター索引](index.md) / [Wiki 索引](wiki/index.md)
