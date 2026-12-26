---
title: "試験ID・再現手順・CI対象SHAマトリクス"
type: concept
status: active
generated: 2026-12-26
tags:
  - testing/matrix
  - ci/github-actions
  - r3/s1-tests
sources:
  - id: reproduce-md
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/18c410a276e1819d6c4476f374b084ab9fec6c32/docs/rust-migration/reproduce.md"
  - id: r2-ui-and-plan
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/18c410a276e1819d6c4476f374b084ab9fec6c32/docs/rust-migration/r2-ui-and-plan.md"
  - id: rust-ci-27
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51903973040"
  - id: ci-87
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51904258560"
---

# 試験ID・再現手順・CI対象SHAマトリクス

確認日: 2026-12-26（基点 SHA `18c410a276e1819d6c4476f374b084ab9fec6c32`）。

## 1. 現行の実行済み試験スイート（合成データ）

| スイート | 実行コマンド | 直近の確認結果 | 除外・未判定の範囲 |
|---|---|---|---|
| Python v2.3.0 公開試験 | `uv run pytest -q --basetemp=work\pytest-agent -o cache_dir=work\.pytest-agent-cache` | CI #87（Python 3.11 / 3.13）成功（498 件成功・5 件除外の基準を維持） | 非公開実シート統合試験（`SAGA_SEEKER_PRIVATE_FIXTURES`）はローカル専用 |
| Rust R1-A 通常試験 | `cargo test --locked --example r1a`（`experiments/gpui`） | 3 件成功（Rust R0 CI 組み込み済み） | 対話・描画系は対象外 |
| Rust R1-B 通常試験 | `cargo test --locked --example r1b`（`experiments/gpui`） | 18 件成功・10 件除外（個別 `#[ignore]` 試験） | 対話型デスクトップ・模擬異常終了（終了値 73）は個別実行 |
| R1-B 自己試験スクリプト | `pwsh -File experiments/gpui/scripts/test-bench-stage8.ps1` | ローカル（`pwsh 7.7.1`）合格。**GitHub Actions Rust #27 では失敗（AUD-41 未解決）** | 原因未確定（[障害記録](../troubleshooting/ci-self-test-and-windows-save.md)） |

## 2. R3-S1 受入試験 ID（すべて未実施）

製品クレート（`rust/`）未作成のため、以下は設計定義のみであり **すべて未実施** である。

| 試験 ID | 検証内容 | 対応する監査 ID | 状態 |
|---|---|---|---|
| `S1-01` | 合成 HTML（旧・新形式、未知項目・未知属性・改行混在）の読込〜局所パッチ〜バイト単位非破壊検証 | AUD-40 | 未実施 |
| `S1-02` | 初回原本 A 保護（`InitialOriginalPin`）と連続保存時の `VerifiedBaseline` 更新境界 | AUD-35 | 未実施 |
| `S1-03a` | 新規宛先の非上書き公開（`ERROR_FILE_NOT_FOUND` のみ許可、`ERROR_ACCESS_DENIED` 等は中止） | AUD-37・46 | 未実施 |
| `S1-03b` | `ReplaceFileW` 部分失敗（`1175` / `1176` / `1177`）の `GetLastError` 直後退避とファイル保全・`SaveUncertain` 遷移 | AUD-42・46 | 未実施 |
| `S1-03c` | `dwReplaceFlags = 0` 原則と ACL・属性エラー時の緩和再試行禁止 | AUD-43・46 | 未実施 |
| `S1-03d` | 最終照合〜置換間の TOCTOU 外部更新検出と `lpBackupFileName` 退避ファイルの照合・保全通知 | AUD-44・46 | 未実施 |
| `S1-04` | `SaveUncertain` 遷移後の単一ゲート再保存禁止（編集・Undo・窓開閉・別シート切替後も迂回不可） | AUD-36 | 未実施 |
| `S1-05` | 2 世代交互復旧控えの適用直後 `Dirty` 維持と再障害時の控え保全 | AUD-38 | 未実施 |
| `S1-06` | 保存中 6 段階の編集抑止と `saved_generation` 不一致時のディスク書込中止 | AUD-39 | 未実施 |
| `S1-07` | 構造異常・位置対応不能 HTML での安全な読み取り専用フォールバック | AUD-40 | 未実施 |

## 3. 直近の GitHub Actions 実行マトリクス

| ワークフロー / 実行 | 対象 SHA | イベント | 結果 | 補足 |
|---|---|---|---|---|
| [Rust R0 #26](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51889471526) | `49ab59a` | push | **失敗**（GPUI） | `test-bench-stage8.ps1:244` で `NativeCommandExitException`（`AUD-41` 発端） |
| [Rust R0 #27](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51903973040) | `fc59dc3` | push | **失敗**（[GPUI #160473694592](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51903973040/job/160473694592)） | `iced` / `egui` / `slint` 成功。GPUI のみ `test-bench-stage8.ps1:285` で失敗（**AUD-41 未解決**） |
| [CI #87](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51904258560) | `18c410a` | pull_request | **成功** | Python 公開テストのみ。文書変更のため Rust R0 は起動対象外であり、Rust #27 の解消を意味しない |

## 4. 性能測定系列（v1 / v2 / v3）の条件分離

異なるビルド版・計測手順・入力条件の標本を混在させない。

- **v1（段階8基準）**: 初回 release 構成による起動・保存・同期書込の基準値。
- **v2（AUD-20〜25 補完・代表画面 A/B/C 比較）**: 逐次 CSV 追記・EXE ハッシュ照合・30 回交互比較（版C正式合格・版D参照版）。
- **v3（AUD-34 補完）**: 反復結果・保存後整合性・失敗時非ゼロ終了検証を組み込んだ `49ab59a` 以降の標本。
- **未判定のまま維持する実機条件**: 実 IME 全条件、代表 4 表示条件（ライト 100%、ダーク 150%、200%、ハイコントラスト）、実ドライバー障害、実フォント欠落代替表示、過去の保存取消後 300ms 表示未取得・先頭空白の 2 事象（原因未確定）。

## 関連ノート

- [AUD-41〜46 監査記録](../audits/AUD-41-46.md)
- [障害・トラブルシュート](../troubleshooting/ci-self-test-and-windows-save.md)
- [移行状況と R3-S1 計画](../roadmap/migration-status-and-r3-s1.md)
