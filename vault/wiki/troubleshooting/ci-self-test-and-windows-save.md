---
title: "CI 自己試験・Windows 置換・IME/表示条件の障害記録"
type: concept
status: active
generated: 2026-12-26
tags:
  - troubleshooting/ci
  - troubleshooting/windows-save
  - aud/41
  - aud/42-44
sources:
  - id: rust-ci-26
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51889471526"
  - id: rust-ci-27-gpui
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51903973040/job/160473694592"
  - id: commit-fc59dc3
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/fc59dc3606346b125e3afb7e53dddd449282dcd5"
  - id: ms-replacefilew
    resource: "https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew"
---

# CI 自己試験・Windows 置換・IME/表示条件の障害記録

確認日: 2026-12-26（基点 SHA `18c410a276e1819d6c4476f374b084ab9fec6c32`）。

## 1. Rust CI 異常系自己試験の失敗（AUD-41：未解決）

### 1.1. 事象 A：Rust R0 #26（修正済み）

- **症状**: [Rust R0 #26](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51889471526) の GPUI ジョブで `experiments/gpui/scripts/test-bench-stage8.ps1:244` が `NativeCommandExitException` により中断。
- **原因（確定）**: GitHub Actions の PowerShell 環境では `$PSNativeCommandUseErrorActionPreference = $true` が有効であり、期待していた子プロセスの非ゼロ終了が親スクリプトの終端例外に変換された。
- **対処**: [`fc59dc3`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/fc59dc3606346b125e3afb7e53dddd449282dcd5) で `System.Diagnostics.ProcessStartInfo`（`ArgumentList`）経由の子プロセス起動と終了コード検証に変更。ローカル `pwsh 7.7.1`（標準ユーザー）で合格。

### 1.2. 事象 B：Rust R0 #27（**未解決**）

- **症状**: [`fc59dc3`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/fc59dc3606346b125e3afb7e53dddd449282dcd5) に対する [Rust R0 #27 GPUI ジョブ](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51903973040/job/160473694592) で、子プロセス実行自体は通過し診断 CSV 検証へ進んだが、`test-bench-stage8.ps1:285` で失敗。
  - 段階: `failure:session1_start`
  - 期待理由: `window_open_failed`
  - 実測理由: `timeout_controls`
- **原因の確度**: **未確定**（GitHub Actions のジョブログだけでは、runner 環境でウィンドウ生成失敗ではなく制御タイムアウトへ到達した直接原因を特定できない）。
- **対処と再発確認**: 本知識ベース構築作業では未修正。次工程の修正時に、runner 上のモック／実プロセス分岐と診断 CSV 出力経路を切り分け、修正後に Rust R0 GPUI ジョブの合格を確認する。

## 2. Windows `ReplaceFileW` 部分失敗エラー（AUD-42〜44：製品未検証）

Microsoft 公式仕様に基づき、R3-S1 で以下を実装・検証する（[保存・復旧契約](../architecture/save-and-recovery-contract.md)）。

| エラーコード | 意味 | 必須対処 |
|---|---|---|
| `1175`（`ERROR_UNABLE_TO_REMOVE_REPLACED`） | 旧宛先ファイルの削除失敗（退避作成済み・置換未完了の可能性） | 直後に `GetLastError()` を退避。置換元・旧宛先・退避ファイルを削除せず保全し、`SaveUncertain` へ遷移 |
| `1176`（`ERROR_UNABLE_TO_MOVE_REPLACEMENT`） | 置換元ファイルの移動失敗（旧宛先が元の位置または退避位置に残存） | 同上。自動再試行・フラグ緩和再試行を禁止し、各ファイルパスを案内 |
| `1177`（`ERROR_UNABLE_TO_MOVE_REPLACEMENT_2`） | 置換元移動失敗かつ旧宛先復元失敗（両ファイルが退避名・一時名に残存） | 同上。ユーザーが手動確認・復旧できるよう全残存パスを保持・通知 |
| `ERROR_ACCESS_DENIED`（`5`）等 | 新規宛先か既存宛先か判定不能 | 新規作成へフォールバックせず即中止 |

## 3. 原因未確定の観測事象と実機未判定条件（R1-B 段階5〜移管）

- **原因未確定の 2 事象（維持）**:
  1. 保存取消後 300ms 時点で表示を取得できなかった事象。
  2. 自動操作開始前から本文先頭に空白が存在した事象。
  開発者の実機総合所見（2026-12-24 確認範囲で問題なし）を、これら 2 事象の原因解消の根拠には使用しない。
- **実機未判定の条件**: 実 IME 全操作条件、代表 4 表示条件（ライト 100%、ダーク 150%、200%、ハイコントラスト）、実ドライバー障害、実フォント欠落時の代替表示。R4〜R5 の実機検証へ移管済み。

## 関連ノート

- [AUD-41〜46 監査記録](../audits/AUD-41-46.md)
- [保存・復旧契約と Windows 保護](../architecture/save-and-recovery-contract.md)
- [試験ID・再現手順・CIマトリクス](../testing/test-and-ci-matrix.md)
