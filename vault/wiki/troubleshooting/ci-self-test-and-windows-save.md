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
  - aud/48-49
sources:
  - id: rust-ci-26
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51889471526"
  - id: rust-ci-27-gpui
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51903973040/job/160473694592"
  - id: rust-ci-20750f8
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51910577203"
  - id: r2-domain
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/8ecb4a4ad865cfef1a7012de5327a13ab36a9692/docs/rust-migration/r2-domain-and-safety.md"
  - id: ms-replacefilew
    resource: "https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew"
---

# CI 自己試験・Windows 置換・IME/表示条件の障害記録

確認日: 2026-12-26（AUD-41 解決済み・Rust Product CI #1〜6 履歴および AUD-59 反映時点）。

## 1. Rust CI 異常系自己試験の失敗（AUD-41）

### 1.1. 事象 A：Rust R0 #26（修正済み・履歴）

- **症状**: [Rust R0 #26](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51889471526) の GPUI ジョブで `experiments/r1b/test-bench-stage8.ps1:244` が `NativeCommandExitException` により中断。
- **原因（確定）**: GitHub Actions の PowerShell 環境では `$PSNativeCommandUseErrorActionPreference = $true` が有効であり、期待していた子プロセスの非ゼロ終了が親スクリプトの終端例外に変換された。
- **対処**: [`fc59dc3`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/fc59dc3606346b125e3afb7e53dddd449282dcd5) で `System.Diagnostics.ProcessStartInfo`（`ArgumentList`）経由の子プロセス起動と標準出力／標準エラー分離・終了コード検証へ変更。

### 1.2. 事象 B：Rust R0 #27（ローカル再現・修正済み・Rust R0 #28 で解決確認）

- **症状（履歴）**: [`fc59dc3`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/fc59dc3606346b125e3afb7e53dddd449282dcd5) に対する [Rust R0 #27 GPUI ジョブ](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51903973040/job/160473694592) で `experiments/r1b/test-bench-stage8.ps1:285` が `failure:session1_start`（期待 `window_open_failed`、実測 `timeout_controls`）により失敗。
- **原因（確定）**:
  1. `experiments/r1b/bench-aud20.ps1` の `Start-R1bSession` が、ウィンドウ取得後に子プロセス（短命な `whoami.exe`）が終了したケースと操作欄待ち期限切れを区別せず、どちらも `timeout_controls` を投げていた（ローカル `pwsh -NoProfile` 7.7.1 でも同一エラーを再現）。
  2. さらに、ウィンドウ待ちループ脱出直後に `$p.Refresh()` を再実行すると、短命プロセスのコンソール閉鎖と終了処理の間で `window=False; exited=False; timed_out=False` の競合が発生し得た。
- **対処（[`20750f8`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/20750f81f2b57b2d34d34c2ade20bfeaeeec9b5c)）**:
  - `experiments/r1b/stage8-lib.ps1` に純粋判定関数 `Resolve-SessionStartStatus` を追加し、プロセス終了（`process_exited_before_window` / `process_exited_before_controls`）と期限切れ（`timeout_window` / `timeout_controls`）を診断上区別、同時成立時は終了を優先する固定順序とした。
  - `experiments/r1b/bench-aud20.ps1` で取得済みハンドルを保持し、失敗時も子プロセスを確実に終了・破棄するよう修正。
  - `experiments/r1b/test-bench-stage8.ps1` に単体試験 7 ケース、1 項目ずつ改変する否定試験 7 ケース（意図した検査エラー一致まで確認）、空白パスでの実プロセス結合試験および残留プロセス確認を追加。
- **再発確認**: 修正後のローカル `pwsh -NoProfile`（7.7.1、CI 同一環境変数・`experiments/gpui` 起点）で 5/5 回連続合格・残留物 0 件に加え、GitHub Actions の [Rust R0 #28 (`51910577203`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51910577203) で全 4 ジョブ成功（`TEST_BENCH_STAGE8_OK`）を確認し AUD-41 を解決済みとした。過去の Rust #26・#27 の失敗は履歴として保持する。

### 1.3. 事象 C：Rust Product CI #1〜#4 の `Get-Acl` 失敗（修正済み・CI #5・#6 で解決確認）

- **症状（履歴）**: 製品用ワークフロー `.github/workflows/rust-product.yml` の初回投入（`553f55f`・`0290fe5`）において、GitHub-hosted `windows-2025` ランナー上で `s1_05_ntfs_restricted_dacl_inheritance_and_access_denied` が `powershell -Command "(Get-Acl ...).Sddl"` の失敗により中断（CI #1〜#4）。
- **対処（`11fd35a`）**: Windows PowerShell の `Get-Acl` 依存を廃止し、ネイティブ `icacls` の出力直接比較へ変更。続く [Rust Product CI #5 (`51929023087`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51929023087) および [#6 (`51929030644`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51929030644) で全 18 試験合格を確認した。

## 2. Windows `ReplaceFileW` 部分失敗と退避ファイル削除 TOCTOU 保護（AUD-42〜44・49・52・59）

Microsoft 公式仕様 [ReplaceFileW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew) および正本詳細表（[r2-domain-and-safety.md](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/8ecb4a4ad865cfef1a7012de5327a13ab36a9692/docs/rust-migration/r2-domain-and-safety.md) 節 4.4）に従い、**API が規定する期待状態** と **アプリが実行時に実測確認した事実** を明確に区別する。

| エラーコード | 公式仕様に基づく期待状態（API 規定） | アプリが実行時に確認・保全する事実と対処 |
|---|---|---|
| `1175`（`ERROR_UNABLE_TO_REMOVE_REPLACED`） | 旧宛先と置換元はそれぞれ元の名前で残る | 失敗直後に他のいかなる API より先に `GetLastError()` を保存。旧宛先・置換元の実在とハッシュを実測照合し、**どちらも削除せず保全**して `SaveUncertain` を維持（`S1-06`） |
| `1176`（`ERROR_UNABLE_TO_MOVE_REPLACEMENT`） | `lpBackupFileName` 指定時は旧宛先・置換元とも元の名前で残る。未指定時は旧宛先が消失し、置換元は元の名前で残る | 即時保存したエラーコード `1176` と旧宛先・置換元・退避パスの実在を照合。**残存ファイルを一切削除せず保全**し `SaveUncertain` を維持（`S1-06`） |
| `1177`（`ERROR_UNABLE_TO_MOVE_REPLACEMENT_2`） | 旧宛先は別名（`lpBackupFileName` 指定時はその名前、未指定時は OS 付与名）で残る。置換元は元の名前で残り、旧宛先のストリームと属性を引き継ぐ | 即時保存したエラーコード `1177` と置換元・退避パスの実在・ハッシュを照合（旧宛先の別名を特定できない場合は「別名特定不可」と記録）。**置換元・退避とも削除せず保全**し `SaveUncertain` を維持（`S1-06`） |
| `ERROR_ACCESS_DENIED`（`5`）等 | 新規宛先か既存宛先か判定不能（置換未実行） | 新規作成へフォールバックせず公開前中止（`S1-05`） |

### 2.1. 段階 8-4 退避ファイル削除の TOCTOU 保護（AUD-59）

段階 8-2 の照合後から段階 8-4 の削除直前までの間に、退避パスへ無関係な別ファイルが差し替えられるリスクを防止するため、`platform::windows::remove_file_if_snapshot_matches`（`2a5e2b7`）を実装した。排他共有モード（`dwShareMode = 0`）でハンドルを開き、同一ハンドル上で `BY_HANDLE_FILE_INFORMATION`（物理識別子・サイズ・更新時刻）とストリーム SHA-256 を再照合し、完全一致した場合のみ `SetFileInformationByHandle(FileDispositionInfo)` で削除する。不一致または判定不能時は削除せず保全し、`SavedWithBackupDeleteWarning` を返す。

## 3. 原因未確定の観測事象と実機未判定条件（R1-B 段階5〜移管）

- **原因未確定の 2 事象（維持）**:
  1. 保存取消後 300ms 時点で表示を取得できなかった事象。
  2. 自動操作開始前から本文先頭に空白が存在した事象。
  開発者の実機総合所見（2026-12-24 確認範囲で問題なし）を、これら 2 事象の原因解消の根拠には使用しない。
- **実機未判定の条件**: 実 IME 全操作条件、代表 4 表示条件（ライト 100%、ダーク 150%、200%、ハイコントラスト）、実ドライバー障害、実フォント欠落時の代替表示。R4〜R5 の実機検証へ移管済み。

## 関連ノート

- [AUD-41〜46 監査記録](../audits/AUD-41-46.md) / [AUD-47〜52 監査記録](../audits/AUD-47-52.md) / [AUD-53〜54 監査記録](../audits/AUD-53-54.md)
- [保存・復旧契約と Windows 保護](../architecture/save-and-recovery-contract.md)
- [試験ID・再現手順・CIマトリクス](../testing/test-and-ci-matrix.md)
