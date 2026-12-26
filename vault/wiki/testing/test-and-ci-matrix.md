---
title: "試験ID・再現手順・CI対象SHAマトリクス"
type: concept
status: active
generated: 2026-12-26
tags:
  - testing/matrix
  - ci/github-actions
  - r3/s1-tests
  - aud/47-52
sources:
  - id: reproduce-md
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/8ecb4a4ad865cfef1a7012de5327a13ab36a9692/docs/rust-migration/reproduce.md"
  - id: r2-ui-and-plan
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/8ecb4a4ad865cfef1a7012de5327a13ab36a9692/docs/rust-migration/r2-ui-and-plan.md#L77-L86"
  - id: rust-ci-27
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51903973040"
  - id: rust-ci-20750f8
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51910577203"
---

# 試験ID・再現手順・CI対象SHAマトリクス

確認日: 2026-12-26（AUD-41 解決・R2 正式合格・AUD-53〜54 反映時点）。

## 1. 現行の実行済み試験スイート（合成データ）

| スイート | 実行起点・再現コマンド | 直近の確認結果 | 除外・未判定の範囲 |
|---|---|---|---|
| Python v2.3.0 公開試験 | リポジトリ直下: `uv run pytest -q --basetemp=work\pytest-agent -o cache_dir=work\.pytest-agent-cache` | [CI #90 (`51911010966`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51911010966)（`64bb3a6`）成功（Python 3.11・3.13 各 498 件成功・5 件除外、Windows 配布ビルドはスキップ）。新規 Rust 製品コードの CI ではない | 非公開実シート統合試験（`SAGA_SEEKER_PRIVATE_FIXTURES`）はローカル専用 |
| Rust R1-A 通常試験 | `experiments/gpui`: `cargo test --locked --example r1a` | 3 件成功（[Rust R0 #28 (`51910577203`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51910577203) 組み込み済み） | 対話・描画系は対象外 |
| Rust R1-B 通常試験 | `experiments/gpui`: `cargo test --locked --example r1b` | 18 件成功・10 件除外（[Rust R0 #28 (`51910577203`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51910577203)） | 対話型デスクトップ・模擬異常終了（終了値 73）は個別実行 |
| R1-B ハーネス自己試験 | リポジトリ直下から `pwsh -NoProfile` で `$ErrorActionPreference = 'Stop'`, `$PSNativeCommandUseErrorActionPreference = $true`, `$env:CARGO_PROFILE_DEV_DEBUG = '0'`, `$env:CARGO_INCREMENTAL = '0'` を設定し `experiments/gpui` へ移動して `../r1b/test-bench-stage8.ps1` を実行（本体: `experiments/r1b/test-bench-stage8.ps1`・`experiments/r1b/bench-aud20.ps1`・`experiments/r1b/stage8-lib.ps1`） | 修正後（`20750f8`）でローカル 5/5 回合格および [Rust R0 #28 (`51910577203`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51910577203) 全 4 ジョブ成功（`TEST_BENCH_STAGE8_OK`、AUD-41 解決済み） | 過去の Rust #26・#27 失敗は履歴として保持 |
| Vault 整合性検査 | リポジトリ直下: `python scripts/check_vault_consistency.py --self-test` および `python scripts/check_vault_consistency.py` | AUD-53 双方向検査・正規化工数・7 否定自己試験をローカル合格 | 独立再監査は push 後に実施（[AUD-53〜54 監査記録](../audits/AUD-53-54.md)） |

## 2. R3-S1 受け入れ試験 ID（正本照合済み・ローカル検証済み／未 push）

正本は [r2-ui-and-plan.md](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/64bb3a60dcb07fbcddcbeba30b6035f8b6248f0e/docs/rust-migration/r2-ui-and-plan.md#L77-L86)（AUD-52 追記済み）。ローカル `rust/` ワークスペース（未コミット・未 push）で全 18 試験合格を確認済みだが、GitHub Actions 実行および GPT 独立監査は **未実施** である。復旧直後の再障害は R3-S5 の `T-SAFE-07b` へ割り当てる。

| 試験 ID | 正本の試験目的 | 対応する監査 ID | 状態 |
|---|---|---|---|
| `S1-01` | 合成 HTML の読込、診断、異常区画の保護 | AUD-40 | ローカル合格（未 push・GPT 独立監査未実施） |
| `S1-02` | プロフィール編集、別名保存、未編集区間の保持 | AUD-40 | ローカル合格（Windows 実機・GPT 独立監査未実施） |
| `S1-03a` | B から C への無編集連続保存（全バイト一致） | AUD-35・46 | ローカル合格（Windows 実機・GPT 独立監査未実施） |
| `S1-03b` | B 保存後に同一項目を再編集して C へ保存（B・原本不変） | AUD-35・46 | ローカル合格（Windows 実機・GPT 独立監査未実施） |
| `S1-03c` | B 保存直後の保存基準（B）に対する Undo・Redo と未保存判定 | AUD-35・46 | ローカル合格（GPT 独立監査未実施） |
| `S1-03d` | C 保存直後の保存基準（C）に対する Undo・Redo と未保存判定 | AUD-35・46 | ローカル合格（GPT 独立監査未実施） |
| `S1-04` | v2.3.0 とのバイト差分・診断差分の比較 | ADR 0016・AUD-40 | ローカル合格（0 差分・GPT 独立監査未実施） |
| `S1-05` | 原本・既存宛先の保護、DACL（`dwReplaceFlags = 0`）、公開前の外部変更 | AUD-37・43・44 | ローカル合格（Windows 実機＋模擬・GPT 独立監査未実施） |
| `S1-06` | 置換の部分失敗（`1175`/`1176`/`1177`）、退避内容の照合（8-1〜8-4）、結果不明時の再保存禁止 | AUD-36・42・43・44・52 | ローカル合格（障害注入・GPT 独立監査未実施） |
| `S1-07` | 非同期保存中の世代変更、後続編集の保護 | AUD-39・52 | ローカル合格（障害注入・GPT 独立監査未実施） |

## 3. 直近の GitHub Actions 実行マトリクス

| ワークフロー / 実行 | 対象 SHA | イベント | 結果 | 補足 |
|---|---|---|---|---|
| [Rust R0 #26](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51889471526) | `49ab59a` | push | **失敗**（GPUI） | `experiments/r1b/test-bench-stage8.ps1:244` で `NativeCommandExitException`（`AUD-41` 発端、履歴） |
| [Rust R0 #27](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51903973040) | `fc59dc3` | push | **失敗**（[GPUI #160473694592](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51903973040/job/160473694592)） | `experiments/r1b/test-bench-stage8.ps1:285` で `timeout_controls` 不一致（履歴） |
| [CI #87](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51904258560) | `18c410a` | pull_request | **成功** | Python 公開テストのみ（文書変更のため Rust R0 は起動対象外） |
| [CI (`51906935023`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51906935023) | `8ecb4a4` | pull_request | **成功** | Vault 初期構築・`AGENTS.md`/`GEMINI.md` 追加（文書変更のため Rust R0 は起動対象外） |
| [Rust R0 #28 (`51910577203`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51910577203) | `20750f8` | push | **成功**（全 4 ジョブ） | GPUI 通常試験 3 件合格、R1-B 回帰 18 件合格・10 件除外、`TEST_BENCH_STAGE8_OK`（AUD-41 解決済み） |
| [CI #90 (`51911010966`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51911010966) | `64bb3a6` | pull_request | **成功** | Python 3.11・3.13 各 498 件合格・5 件除外、Windows 配布ビルドスキップ（新規 Rust 製品コードの CI ではない） |

## 4. 性能測定系列（v1 / v2 / v3）の条件分離

異なるビルド版・計測手順・入力条件の標本を混在させない。

- **v1（段階8基準）**: 初回 release 構成による起動・保存・同期書込の基準値。
- **v2（AUD-20〜25 補完・代表画面 A/B/C 比較）**: 逐次 CSV 追記・EXE ハッシュ照合・30 回交互比較（版C正式合格・版D参照版）。
- **v3（AUD-34 補完）**: `experiments/r1b/bench-aud20.ps1`・`experiments/r1b/stage8-lib.ps1` による反復結果・保存後整合性・失敗時非ゼロ終了検証を組み込んだ `49ab59a` 以降の標本（`docs/rust-migration/data/r1b-d-aud20-extended-v3.csv`）。
- **未判定のまま維持する実機条件**: 実 IME 全条件、代表 4 表示条件（ライト 100%、ダーク 150%、200%、ハイコントラスト）、実ドライバー障害、実フォント欠落代替表示、過去の保存取消後 300ms 表示未取得・先頭空白の 2 事象（原因未確定）。

## 関連ノート

- [AUD-41〜46 監査記録](../audits/AUD-41-46.md) / [AUD-47〜52 監査記録](../audits/AUD-47-52.md) / [AUD-53〜54 監査記録](../audits/AUD-53-54.md)
- [障害・トラブルシュート](../troubleshooting/ci-self-test-and-windows-save.md)
- [移行状況と R3-S1 計画](../roadmap/migration-status-and-r3-s1.md)
