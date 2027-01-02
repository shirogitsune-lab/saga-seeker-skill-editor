---
title: "R1-B 合格範囲・R2 審査・R3-S1 見積もりと移管台帳"
type: concept
status: active
generated: 2026-12-26
tags:
  - roadmap/r2
  - roadmap/r3-s1
  - aud/45-46
sources:
  - id: r2-ui-and-plan
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/18c410a276e1819d6c4476f374b084ab9fec6c32/docs/rust-migration/r2-ui-and-plan.md"
  - id: r2-design
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/blob/18c410a276e1819d6c4476f374b084ab9fec6c32/docs/rust-migration/r2-design.md"
  - id: commit-135d070
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/135d070"
  - id: commit-18c410a
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/18c410a276e1819d6c4476f374b084ab9fec6c32"
  - id: commit-23c3c8b
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/23c3c8bd4936407660d55c930866b755edd77a50"
  - id: rust-product-ci-29
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52038830706"
  - id: rust-product-ci-30
    resource: "https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52038837211"
---

# R1-B 合格範囲・R2 審査・R3 合格と R4 移管台帳

確認日: 2027-01-02（`R4-G3` 正式合格維持 `ba44a58` / 実機 `e92a792`、`R4-G4a` 正式合格維持 `aea1764` / `AUD-147` 正式クローズ・`AUD-135` 完了、`R4-G4b` 正式合格維持 `4151998`［`AUD-148`/`149`/`150` 正式クローズ維持］、**`R4-G4c`（Tab 6 GUI）`18dbda3` 条件付き合格・`699cfd5` で `AUD-151`〜`155`/`PERF-G4C-01` ローカル是正・実測済み［push 後 CI・GPT 独立再監査待ち・自己正式合格/自己クローズなし］**、[web-productization-matrix.md](../../../docs/rust-migration/web-productization-matrix.md) 4 段階成熟度・案 C 推奨更新、`UI-STATUS-03` 開発者実機評価待ち［`未判定`］、`R4-G4d+`/`R4-G5+`［GUI 保存 UI 接続含む］/Web 本格実装/公開/リリース/リポジトリ改名/GitHub Pages は未承認・保留維持）。

## 1. 工程別の正式状態（事実と未承認の区別）

| 工程 | 現在の状態 | 根拠・制約 |
|---|---|---|
| **R1-B（技術検証）** | **試作範囲で正式合格済み**（2026-12-26、[`135d070`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/135d070)）。代表画面は版C正式合格・版D参照版。後続の CI 自己試験修正（[`20750f8`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/20750f81f2b57b2d34d34c2ade20bfeaeeec9b5c)）は [Rust R0 #28 (`51910577203`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/51910577203) 全 4 ジョブ成功で AUD-41 解決済み | 合格は合成データによる試作検証の範囲に限定。製品互換性・全実機条件は未保証 |
| **R2（製品設計）** | **正式合格済み**（2026-12-26 開発者決定、基点 `64bb3a6`） | GPT 監査で AUD-47〜49・51 修正および AUD-52 設計合格、AUD-50 残件を AUD-53 へ移管 |
| **R3-S1（安全基盤）** | **正式合格済み**（2026-12-26 開発者決定、基点 `d31748e`） | Rust Product CI #9・#10 全 31 試験合格、通常 CI #95 Python 996 試験合格、AUD-63〜65・AGPL 適用独立監査合格。AUD-66〜68 は移管・初期記述修正として管理 |
| **R3-S2（全 9 区画・局所パッチ・319 件合成回帰）** | **正式合格済み**（2026-12-26 開発者決定、基点 `39490bc`） | Rust Product CI #15・#16 各 47 件成功（成果物 20 件 SHA 一致）、CI #98 Python 498×2 成功、AUD-72 保存後 Undo 制限を正式採用（ADR 0003 追記済み） |
| **R3-S3（カタログ・画像処理）** | **正式合格済み**（2026-12-26 開発者決定、基点 `cfd9de3`） | Rust Product CI #21・#22 各 58 件成功（成果物 20 件 SHA 一致）、通常 CI #101 Python 498×2 成功、AUD-77 修正確認済み（案 A 維持） |
| **R3-S4（AI Markdown v2・新規シート生成）** | **正式合格済み**（2026-12-27 開発者決定、基点 `8750dad`） | Rust Product CI #23・#24 各 63 件成功（成果物 22 件 SHA 一致）、CI #102 Python 498×2 成功、Rust R0 #29 4 ジョブ成功、AUD-76・78・79 確認済み |
| **R3-S5 / R3 全体** | **正式合格済み**（2026-12-27 開発者決定、基点 `23c3c8b`） | Rust Product CI #29・#30［PR マージ SHA `b5cae5e`］各 69 件合格・変異 4 件検出・成果物 24 件 SHA 一致、CI #105 Python 498×2 合格、AUD-82 全編集区画復旧確認済み（過去保留履歴: `a218bdb`・`5a80588`）。今後追加する編集 API は復旧接続・往復試験を各工程の完了条件とする |
| **R4-G1（主窓・上部バー・6 タブ骨格・3 テーマ・背景・設定）** | **通過済み**（2026-12-27、基点 `24692b7`） | Rust Product CI #33・#34［PR マージ SHA `542a8dd`］各 77 件合格・成果物 26 件 SHA 一致、CI #107 Python 498×2 合格、AUD-66/87/88 確認済み（背景実窓記録は AUD-90 で訂正） |
| **R4-G2（Tab 1 基本情報・比較別窓・Tab 2 ステータス・IME ガード）** | **正式合格済み**（2026-12-29 開発者決定、基点 `022bb07`） | Rust Product CI #37・#38 各 83 件合格（必須 80＋doctest 3）・変異 4 件検出・成果物 26 件 SHA 一致、CI #109 Python 498×2 合格、AUD-91〜93 確認済み（初回保留履歴: `1a8a455`）。R4-G3 初期未対応移管は `AUD-94`（比較別窓 OS 閉窓/Alt+F4 後の再表示・古いハンドル）および `AUD-95`（CI と実窓の実行区分・IME 変換中の主窓閉窓保護）。軽微な表示文言・未接続タブ表記は別件管理（`AUD-98` で訂正）。物理 IME・マウス/Tab・4 条件目視は未判定 |
| **v3 改名・`nameReading`・GPUI Kit Wasm 試作** | **`AUD-96`〜`103` 従来判定維持・`AUD-104`・`105` 独立監査合格（Wasm 監査修正完了）／案 A/案 B 判断待ち** | 基点 `46c66fc`（[push #47 `52513321078`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52513321078)・[PR #48 `52513326650`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52513326650)［SHA `d21f6afb`］・[Python #114 `52513326777`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52513326777)）で Windows 製品側 92/92・必須 89/89・変異 4/4・0 脆弱性/5 警告・`cargo deny`/Vault 合格、Python 498×2（配布スキップ）、ZIP 6/6・内部 34/34 SHA-256 一致、JUnit XML 2 個正常、Wasm Chrome 17/17（`1,063 / 1,134 ms`）・Edge 17/17（`657 / 1,032 ms`）・Firefox 16/16（`2,999 / 3,682 ms`、API `7,817 B`/UI `7,613 B` 一致）。Rust R0 自動起動なし。旧失敗履歴（`6f883c3`・`cc9529c` #45/#46 Case 7）は保持。案 A 標準 `67.0` 人日 対 案 B 標準 `105.0` 人日（差 `+38.0` 人日 / `+56.7%`）は `docs/rust-migration/v3-wasm-plan-and-report.md` に記録 |
| **R4-G3 初期対応（`AUD-94`・`AUD-95`・表示文言整理・詳細計画）** | **コード・CI 自動試験範囲で独立監査合格（基点 `c385f9e`）** | [push #49 `52519710253`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52519710253)・[PR #50 `52519715981`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52519715981)［SHA `235b3eb8`］・[Python #115 `52519715932`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52519715932)。`c0046cb`（`AUD-94`/`95`）、`b3764eb`（Tab 3〜6 未接続表記）、`c385f9e`（`r4-g3-plan-and-matrix.md`）。Windows 実窓自動はローカル合格報告、実窓手動確認・物理日本語 IME・代表 4 条件目視は `未判定` |
| **R4-G3a（`AUD-106`〜`AUD-114` 編集基盤・復旧）** | **正式合格済み（2026-12-30、基点 `139885d`）** | [push #55 `52543102863`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52543102863)・[PR #56 `52543119159`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52543119159)［SHA `87ba4069`］・[Python #118 `52543119104`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52543119104)。Rust 112/112（必須 109＋doctest 3、R4-G3a 16）・自己試験 58/58・変異 4/4 killed・ZIP 6/6・内部 34/34・`AUD-113`/`114` 欠落検出 4/4。`PERF-CI-01` **目標達成・完了**（push `7m02s` / PR `5m38s`、恒久保証ではない） |
| **R4-G3b（Tab 4 性格キーワード編集画面）** | **正式合格済み（2026-12-31、基点 `5212645`）** | [push #61 `52878659727`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52878659727)（Wasm 約 `5m27s`）・[PR #62 `52878665517`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52878665517)［SHA `4ed63d93`］（Wasm 約 `6m07s`）・[Python #121 `52878665527`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52878665527)。Rust 123/123（必須 120＋doctest 3、`R4-G3B` 11/11）・自己試験 69/69・変異 4/4 killed・新規 2 試験欠落検出 4/4・`PERF-CI-01` 両キャッシュ命中・**`AUD-115`〜`118` 全件正式合格**。OS 手動操作（実ポインター DnD 含む）・物理日本語 IME・代表 4 条件目視は `未判定` 維持 |
| **R4-G3c（Tab 3 スキル編集画面）** | **正式合格済み（2026-12-31、基点 `991891b`）** | [push #69 `52895840221`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52895840221)・[PR #70 `52895845778`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52895845778)［SHA `885e85c6`］・[Python #125 `52895845595`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52895845595)。Rust **141/141**（必須 138＋doctest 3、`R4-G3C` 18）、自己試験 **87/87**、変異 **4/4 killed**、Python **498×2**、`cargo-audit` **0/5**、`cargo-deny` 合格、Wasm Chrome 17/Edge 17/Firefox 16（両キャッシュ命中）、ZIP **6/6**・内部 **34/34** 一致、GPT 独立欠落否定 **20/20** 検出。**`AUD-128`・`129` 合格、`AUD-119`〜`129` 全件解決**（実窓 10 試験はローカル合格記録として区別）。履歴: `f0d04e3`・`b66f160`・`758220b` |
| **R4-G3d（統合・回帰・互換性検証）および `R4-G3` 全体** | **正式合格済み（2027-01-01、監査基点 `ba44a58` / 実機 `e92a792`）** | [push #77 `53147817028`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53147817028)・[PR #78 `53147822250`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53147822250)・[Python #129 `53147822103`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53147822103) 全成功（Rust 必須 `145/145`・doc `3/3`・自己試験 `94/94`・PE `4/4`・変異 `4/4`・Python `498×2`・ブラウザ `50`・ZIP `6`/内部 `34`・`cargo-audit` `0/5`・`cargo-deny` 合格・欠落否定 `6/6`）＋開発者 Windows 11 Home / 標準日本語 IME 追試 **5/5 合格**（`e92a792`、`27,832,320` B・PE=`2`・`SHA-256: ef81c0f5…`）。`AUD-133`/`134`/`136` 解決済み、`AUD-135` 設計是正完了。後続 `AUD-137`（`c377072`）・`UI-STATUS-03` 案 C（`e302ef4`＋`a76e998`＋`b03b124`）・`AUD-138` は G3 正式合格後の改善としてローカル検証済み（独立再監査待ち） |
| **`R4-G4a`（非 GUI 編集基盤＋`AUD-135` 4 段階復旧＋`AUD-139`〜`147`）** | **正式合格（2027-01-02、基点 `aea1764` / コード `c92b567`）** | [push #87 `53247954819`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53247954819)・[PR #88 `53247958619`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53247958619)・[Python #134 `53247958602`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53247958602) 全成功（**通常 CI Windows Release PE 検査未実行**）。Rust 必須 **160/160**・doctest **3/3**・計 **163/163**・`R4-G4A` **15/15**・検証器自己試験 **109/109**・PE 自己試験 **7/7**・変異 **4/4**・Python **498×2**・Chrome **17/17**/Edge **17/17**/Firefox **16/16**・Artifacts **6/6**/内部 **34/34** SHA-256 一致・GPT 独立欠落否定 **30/30** 検出・GPT 独立 Python 境界移動モデル検証 **1240/1240** 一致［Rust 製品実行試験とは別の独立 Python アルゴリズム検証］・`cargo-audit` **0/5**・`cargo-deny`/Vault 整合合格。**`AUD-147` 正式クローズ、`AUD-135` G4a 4 段階復旧契約完了（関連指摘解消・正式合格）** |
| **`R4-G4b`（Tab 5 思い出 GUI）** | **正式合格・`AUD-148`〜`150` 正式クローズ（2027-01-02、基点 `4151998` / 修正 `b56bb30`）** | [push #93 `53293286291`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53293286291)・[PR #94 `53293290450`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53293290450)・[Python #137 `53293290363`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/53293290363) 全成功（Rust 必須 **174/174**＋doc **3/3**＝**177/177**、`R4-G4A=15/15`、`R4-G4B=14/14`、自己試験 **125/125**、PE **7/7**、変異 **4/4**、Python **498×2**、Chrome **17**/Edge **17**/Firefox **16**、Artifacts **6/6**/内部 **34/34** SHA-256、GPT 欠落否定 **28/28**、0 脆弱性/5 警告、`cargo-deny`/Vault 合格、依存/ライセンス無差分、`real_window_mode=skipped_in_ci`/`19`/`false`・通常 CI Release PE 未実行）＋2027-01-02 開発者差分実機合格（「実機試験を一通り実施した。全項目期待通りで、特に問題はなかった。」）。履歴: `e9888ba` → `ed3fbcf` → `4151998` |
| **`R4-G4c`（Tab 6 ボイス・追加アイコン GUI）** | **`18dbda3` 条件付き合格・`699cfd5` 是正ローカル検証済み（push 後 CI・GPT 独立再監査待ち・自己正式合格なし）** | `18dbda3`（`5e1adf7`、Rust #95/#96・Python #138 全成功、Rust **185/185**、CI 実窓 21 件省略 vs ローカル 22 件）で条件付き合格。`699cfd5` で `AUD-151`〜`153` 是正＋`PERF-G4C-01` 実測＋`AUD-154`/`155` 同期（Rust **189/189**＝必須 **186**＋doc **3**、`R4-G4C=12/12`、自己試験 **137/137**、`REAL_WINDOW_GATED_TESTS=23`、欠落否定 **4/4**、`nextest` **186/186**、PE **7/7**・`--require-release` Release PE=`2` **`30,146,560` B** `SHA-256: 4D2E882A9E08575D6DE9747D3B56E043586BCBD920F9E42E9EAEF74A4104647F`・DLL **0**、Windows 実窓 **24/24**、`wasm32` 両系、`cargo-audit` 両 **0/5**、`cargo-deny`、変異 **4/4 killed**、ロック/ライセンス/`unsafe` 無差分）。QA 一式 `work/r4-g4c-voice-icons-review/`（`Q-G4C-01`〜`10` 全 `未判定`） |
| **`R4-G4d`（統合）・`R4-G5+`〜R7・Web 本格実装** | **未承認・保留維持（`web-productization-matrix.md` に 3 案ロードマップ・`wasm32` 実行時ハザード整理済み）** | `R4-G4d+` 実装・`R4-G5+`・Web 本格実装・公開・リリース・GitHub リポジトリ改名・GitHub Pages・非公開素材再配布・`main` 統合はいずれも個別承認が必要 |

## 2. R3-S1 改訂見積もりと旧値の区別（AUD-46）

`S1-03a`〜`d` の細分化を反映した [`18c410a`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/commit/18c410a276e1819d6c4476f374b084ab9fec6c32) が最新値である。過去の文書や履歴に残る旧値と混同しないこと。

| 対象 | 最新改訂値（AUD-46 反映） | 旧値（参考・廃止） | 内訳（最新） |
|---|---:|---:|---|
| **R3-S1（最初の実装単位）** | **10.0〜17.5 人日（80〜140 人時）** | 8.0〜14.5 人日 | 実装・単体試験 `7.0〜13.0` / 手動・異常系 `1.0〜1.5` / レビュー・修正 `2.0〜3.0` |
| **R3 全体（S1〜S5）** | **40.0〜74.0 人日** | 38.0〜71.0 人日 | コア解析・安全保存・全編集コマンド・画像・Markdown・復旧基盤 |
| **R3〜R7 総合計** | **121.0〜233.0 人日** | 119.0〜230.0 人日 | R3〜R7 の製品化全工程（人間作業ベースの目安） |

## 3. R1-B 残件の 6 工程移管台帳（`135d070` 基準）

| 移管先工程 | 移管された主な残件 |
|---|---|
| **R2（製品設計）** | 3 クレート設計、保存・復旧契約、Windows 置換設計、AGPL 4 段階手順（**2026-12-26 開発者が正式合格を決定**） |
| **R3（コア実装）** | `S1-01`〜`S1-07`（`S1-03a`〜`d` 含む）の実機検証、`ReplaceFileW`・2 世代復旧・非破壊パッチ・読み取り専用フォールバック |
| **R4（GUI 実装）** | 全 6 タブ、比較別窓、設定画面、新規作成、保存中 6 段階抑止、IME・DPI・ハイコントラスト実機確認、AUD-84（変異レポート失敗箇所詳細）、AUD-85（同一インスタンス `RecoveryStore` 再試行）、復旧候補提示/選択 UI、読取不能スロット案内 UI、保存済み ID 修復の GUI 案内、追加アイコン専用 API 使用規約、AUD-66（複数ウィンドウ・非同期処理実装前） |
| **R5（総合検証）** | v2.3.0 機能同等性、非公開実シート回帰、実機ドライバー・フォント欠落・300ms/先頭空白の追跡、性能再測定 |
| **R6（配布準備）** | 単一 EXE 独立動作・実リンク・SBOM・第三者 NOTICE・署名・AGPL 対応ソースコード提供方法の最終確定 |
| **R7（正式公開）** | リリース判定、既存 MIT リリースとの併存案内、公開後フォロー |

## 4. 開発者の個別承認が必要な項目（ゲート一覧）

- **v3.0.0 公開方針（案 A Windows 先行 対 案 B Windows＋Web 同時）の採択および R4-G3 再開・Web 本格実装**
- **既存の非空 `nameReading` 削除仕様（実ゲーム挙動確認後）および Web 同梱日本語フォント選定**
- **設計変更・仕様変更および追加の主要依存導入**
- **アプリアイコン原画（`assets/app_icon_v3.png`）の公開・再配布条件**
- **非公開ボイスカタログ（U05）の取り扱い方針**
- **承認済み範囲を超えるライセンス変更（ルート `LICENSE` の変更等）**
- **GitHub 上の特権操作**: リポジトリ改名、GitHub Pages 有効化/公開、`main` へのコミット・push・マージ、force push・履歴改変、リモートブランチ削除、Draft PR #13 の Draft 解除・タイトル/本文変更、タグ・Release 作成、旧版配布物の変更・削除

> 承認済み作業範囲内での通常実装・修正・試験・CI 保守・Vault 更新・`experimental/rust-gpui` への通常 commit/push・CI 起動確認までは 2026-12-26 付で継続承認済み（CI 完了待機・ログ/Artifacts 検証・独立監査は GPT 担当）。

## 関連ノート

- [AUD-41〜46 監査記録](../audits/AUD-41-46.md) / [AUD-47〜52 監査記録](../audits/AUD-47-52.md) / [AUD-53〜54 監査記録](../audits/AUD-53-54.md) / [AUD-55〜56 監査記録](../audits/AUD-55-56.md) / [AUD-57〜62 監査記録](../audits/AUD-57-62.md) / [AUD-63〜65 監査記録](../audits/AUD-63-65.md) / [AUD-66〜68 移管・改善記録](../audits/AUD-66-68.md) / [AUD-69〜71 監査記録・移管台帳](../audits/AUD-69-71.md) / [AUD-72 監査記録](../audits/AUD-72.md) / [AUD-74〜76 監査記録](../audits/AUD-74-76.md) / [AUD-77〜78 監査記録](../audits/AUD-77-78.md)
- [GPUI 採用と AGPL 4段階適用手順](../decisions/gpui-and-agpl-timeline.md)
- [試験ID・再現手順・CIマトリクス](../testing/test-and-ci-matrix.md)
