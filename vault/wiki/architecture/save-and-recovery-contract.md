---
title: "保存・復旧契約と Windows 保護設計"
type: concept
status: active
generated: 2026-12-26
tags:
  - architecture/safety
  - windows/replacefilew
  - aud/35-39
  - aud/42-44
  - aud/52
sources:
  - id: r2-domain
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/18c410a276e1819d6c4476f374b084ab9fec6c32/docs/rust-migration/r2-domain-and-safety.md"
  - id: ms-replacefilew
    resource: "https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew"
  - id: ms-getlasterror
    resource: "https://learn.microsoft.com/en-us/windows/win32/api/errhandlingapi/nf-errhandlingapi-getlasterror"
---

# 保存・復旧契約と Windows 保護設計

確認日: 2026-12-26（基点 SHA `190f35b7eacc551bfedeb285f78bc69cfa16548b` および AUD-63〜65 ローカル修正反映）。`S1-01`〜`S1-07` および `AUD-57`〜`65` の全 31 試験（結合/単体 28＋`compile_fail` doctest 3）はローカル Windows 11 x64 NTFS で合格済み（push 後の CI 完了確認・GPT 独立再監査待ち、R3-S1 正式合格保留）。復旧直後の再障害（`T-SAFE-07b`）は R3-S5 対象のため未実施。

## 1. 状態分離・連続保存基準・再保存制限（AUD-35・36・39・63〜65）

- **初回原本保護と編集基準の分離（AUD-35・65・67）**: `InitialOriginalPin`（初回原本 A のパス＋単一ハンドル取得の `TargetSnapshot`［ボリュームシリアル・ファイル ID・サイズ・最終更新時刻・SHA-256］、セッション中不変）と `VerifiedBaseline`（次の局所編集に使う検証済み `Arc<[u8]>`・スパン・診断・保存済み値）を分離し、段階 8 成功かつ世代一致時にのみ `VerifiedBaseline` を一括更新する。段階 1・段階 7 の原本メタデータ不一致は公開前中止、段階 8-1 の不一致は `SaveUncertain` とする。
  - **読込時競合保証の境界（AUD-67）**: `read_file_with_snapshot` は同一 Win32 ハンドルから識別情報と内容を取得してファイルサイズ一致を照合するためパス再解決に伴う競合を低減するが、共有読取モード（`FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE`）のため読込中の他プロセスによる同時書込を完全に排除する保証はない。外部改変の検出は保存前後（段階 1・7・8-1）の 4 項目再照合と組み合わせて担保する。
- **保存可否の独立管理と `SaveUncertain`（AUD-36・64）**: `EditState`（`Clean`/`Dirty`）とプロセス共有の `ProcessSaveGate`（`SaveCapability`: `Available` / `SaveUncertain` / `SetupFailed`）およびセッション単位の `in_flight_request: Option<SaveRequestId>` を分離する。`SaveUncertain` 遷移後は同一実行中に編集・Undo・窓開閉・別シート切替を行っても解除されず、`Session::can_start_save()`・`execute_save` 入口・段階 7 公開直前の 3 点で新規公開を遮断する（既に公開済みなら段階 8 の照合・退避保全を完遂する）。
- **保存要求の識別・所有権と世代不一致時の未保存判定（AUD-39・58・63・64）**: R4 GUI は保存中 6 段階で編集・Undo/Redo を抑止する責務を持ち、S1 コア（`sheet-app`）は多層防御として並行編集・遅延結果到着を安全に処理する。`SaveRequest`・`SaveResult` は非 `Clone` の値消費型とし、`SessionId`・`SaveRequestId`・`SessionGeneration` の 3 識別子で対応付ける（別セッションの取消/結果・重複実行・重複反映を拒否し、正当な進行中要求を保護）。公開後に世代不一致で結果反映された場合は、R2 契約どおり旧 `VerifiedBaseline` を維持しつつ `stale_published_profile` を記録して、結果反映前に Undo で旧基準へ戻した場合も `dirty == true`・`recovery_retained == true` を維持する（次の世代一致正常保存で解除）。

## 2. Windows 置換・ACL 継承・外部更新対策（AUD-37・42〜44）

- **新規宛先と既存宛先の分岐**: `ERROR_FILE_NOT_FOUND`（2）のみを新規宛先として非上書きリネーム（`ReplaceIfExists=FALSE`）で公開し、`ERROR_ACCESS_DENIED`（5）等の判定不能は中止する。
- **`dwReplaceFlags = 0` 原則（AUD-43）**: 既存宛先の置換は `dwReplaceFlags = 0` で `ReplaceFileW` を呼び、`REPLACEFILE_IGNORE_MERGE_ERRORS` / `REPLACEFILE_IGNORE_ACL_ERRORS` の使用およびフラグ緩和再試行を禁止する。失敗直後は他のいかなる API より先に `GetLastError()` を退避する。
- **外部更新と段階 8 照合順序（AUD-44・52）**: 最終照合（旧宛先ハッシュ $H_{\text{pre}}$）〜 `ReplaceFileW` 間の TOCTOU 外部更新を検出するため、同一ディレクトリ内の衝突しない `lpBackupFileName` を指定する。段階 8 は必ず以下の順で進め、必須照合の完了前に `VerifiedBaseline` 更新・復旧控え破棄・成功通知を行わない：
  1. **8-1（公開先照合・通知前）**: 公開先のバイト列・再解析・診断・`InitialOriginalPin` 不変・`saved_generation` を照合（未通知）。
  2. **8-2（退避照合・既存宛先置換時のみ）**: 退避ファイルの存在・同一性・読取結果・$H(\text{backup})$ vs $H_{\text{pre}}$ を照合（新規宛先の非上書き公開は対象外）。
  3. **8-3（3 分岐判定）**: 正常保存（一致）／外部更新の検出（$H(\text{backup}) \neq H_{\text{pre}}$：通常成功と区別し退避保全＋両パス警告通知）／結果不明 `SaveUncertain`（8-1 失敗、または退避の消失・読取不能・照合中断は決して一致扱いせず `SaveUncertain` 維持・基準未更新・控え保全）。
  4. **8-4（安全な退避削除）**: $H(\text{backup}) == H_{\text{pre}}$ を確認した退避ファイルだけを削除。内容一致確認後の削除失敗は「正常保存＋不要退避残存警告」として照合不能（`SaveUncertain`）と区別する。
- **部分失敗 1175 / 1176 / 1177（AUD-42・49）**: API 規定状態とアプリ実測確認を区別し、復旧可能な旧宛先・置換元・退避ファイルは削除せず保全して `SaveUncertain` を維持する（詳細は [障害・トラブルシュート](../troubleshooting/ci-self-test-and-windows-save.md) と正本 `r2-domain-and-safety.md`）。

## 3. 復旧控えと再障害保護（AUD-38）

2 世代交互ファイル方式（ヘッダー・単調世代番号・宣言バイト長・厳格 UTF-8）をローカル専用領域へ隔離する。起動時の復旧適用直後は `Dirty` を維持し、唯一の有効控えを削除しない。後継世代の `sync_all`＋再検証完了、段階 8 保存成功、明示破棄、または基準復帰終了まで保全する。

## 関連ノート

- [3クレート構成と責務](three-crate-workspace.md)
- [AUD-34〜40 記録](../audits/AUD-34-40.md) / [AUD-41〜46 記録](../audits/AUD-41-46.md) / [AUD-47〜52 記録](../audits/AUD-47-52.md)
- [障害・トラブルシュート](../troubleshooting/ci-self-test-and-windows-save.md)
- [試験ID・再現手順・CIマトリクス](../testing/test-and-ci-matrix.md)
