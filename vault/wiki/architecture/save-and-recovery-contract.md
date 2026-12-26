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

確認日: 2026-12-26（基点 SHA `64bb3a60dcb07fbcddcbeba30b6035f8b6248f0e` 以降、R3-S1 実装・検証を反映）。`S1-02`〜`S1-07` はローカル Windows 11 x64 NTFS 実機および障害注入試験で合格済み（GitHub Actions 検証・GPT 独立監査待ち、R3-S1 正式合格未判定）。復旧直後の再障害（`T-SAFE-07b`）は R3-S5 対象のため未実施。

## 1. 状態分離・連続保存基準・再保存制限（AUD-35・36・39）

- **初回原本保護と編集基準の分離（AUD-35）**: `InitialOriginalPin`（初回原本 A のパス・ボリュームシリアル・ファイル ID・ハッシュ、セッション中不変）と `VerifiedBaseline`（次の局所編集に使う検証済み `Arc<[u8]>`・スパン・診断・保存済み値）を分離し、段階 8（公開後の再読込検証）成功時にのみ `VerifiedBaseline` を一括更新する。
- **保存可否の独立管理と `SaveUncertain`（AUD-36）**: `EditState`（`Clean`/`Dirty`）と `SaveCapability`（`Available` / `SaveUncertain` / `SetupFailed`）を分離する。`SaveUncertain` 遷移後は同一実行中に編集・Undo・窓開閉・別シート切替を行っても再保存禁止を迂回できず、ボタン・メニュー・ショートカット・終了確認・自動再試行（禁止）のすべてが単一ゲート `Session::can_start_save()` を通る。解除は出力目視確認後のアプリ再起動のみ。
- **保存中 6 段階の編集抑止（AUD-39）**: 保存開始時に `saved_generation` を固定し、保存先選択〜完了処理の 6 段階で主窓・比較別窓の編集・Undo・IME・終了・シート切替・二重保存を抑止する。公開前の世代不一致はディスク書込を中止し、公開後の変更は保存済み扱いしない。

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
