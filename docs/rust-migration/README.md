# Rust移行実験の再開案内

## 2026-12-24　段階5正式合格・段階6～8補完作業済み（正式判定は独立再監査待ち）

[Draft PR #13](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/pull/13) の `experimental/rust-gpui` について、R1-B段階5の正式合格（合成データ検証範囲）およびAUD-08・09の修正を維持したうえで、**段階6（単一EXE独立動作検証）・段階7（依存関係と権利監査）・段階8（性能基準の予備測定）**の補完作業を実施した。段階6のオフライン隔離検証等に未判定が残るため、段階6～8の正式判定は保留とし、独立再監査と開発者の判断を待つ。代表画面の実装、性能最適化、R2以降は未着手である。

1. **段階6（正式判定保留・一部未判定）**: 固定コミット `4e43940f` から構築した静的CRT release EXE（SHA-256 `EF17CD061FCBC66AAB041BC7F2905217707FB36FD982ADE66E5E6F639E901890`、24,884,736 B）のPE検査（通常26・遅延0）・最小PATH単体起動・時点別DLL78件・操作回帰を確認した。完全隔離オフライン検証・DNS観測・連続ModLoad観測は未判定。詳細は[配布計画](delivery.md)。
2. **段階7（正式判定保留・調査完了）**: `Cargo.lock` 738件からWindows解決440件とSBOM 438件の双方向差分（`r0-gpui` 本体とdev依存 `rfd@0.18.0`）、脆弱性0件、Windows到達の保守停止2件（`paste`・`ttf-parser`）、64桁SHA-256訂正済みの通知・SBOMとリンカー入力の照合を整理した。詳細は[依存検査](supply.md)。
3. **段階8（予備測定完了・正式判定保留）**: 修正済み [bench-stage8.ps1](../../experiments/r1b/bench-stage8.ps1)（自己試験 [test-bench-stage8.ps1](../../experiments/r1b/test-bench-stage8.ps1)）で本文欄特定・入力反映30回（中央値312.052 ms）・無編集終了10回、およびRust実測 `Run::checkpoint()` / `Run::save()` 各30回を取得し、旧無効標本を訂正した。詳細は[試験票](trial.md#current-ad)および[移管候補一覧](trial.md#stage6-8-transfers)。
4. [ADR 0015](../adr/0015-v3-gpui-agpl.md)でRust、GPUI Kit、サポート中のWindows 11 x64、v2.3.0のデザイン継承、単一EXEを決定した。[新規自作部分へのAGPL適用準備](agpl.md)と[旧版の将来の手順](legacy-releases.md)を参照。現行MITと公開状態は維持する。

### レビュー・変更管理と承認の境界

本移行実験では、実装担当者による自己レビューとは別に、独立したコードレビューおよび技術監査を実施する。自己レビューをもって独立監査の完了とはしない。工程移行、仕様変更、公開操作の最終判断は開発者が行う。

- 変更は目的と影響範囲を追跡できる論理単位でコミットを分割し、監査対象のコミットSHAと比較範囲を明示する。
- 公開済みの監査対象コミットは履歴改変しない。監査指摘への修正は新規コミットとして追加し、修正前後を比較できる状態を保つ。
- 試験結果では、自動試験・手動確認・未判定事項（実施有無不明と未実施確定の区別）・原因未確定の観測事実を分けて記録する。
- `main` へのpush・マージ、force push、公開済み履歴の改変、ブランチ削除、PRのDraft解除・タイトルや本文の変更、タグ・Release操作、ルート `LICENSE` 変更・AGPL発効、未承認の依存追加・外部スキル導入・次工程移行には、開発者の個別承認を要する。

## 2026-12-22　段階1～5の実装記録

基準は `87df1b6`。[計画](r1b-plan.md)に沿ってGPUI Kitだけを検証する。[試験票](trial.md)で進捗と未判定を確認する。R1-Aの原票とEXEを保全し、新しい試験物は `work/r1b/` に分ける。段階6以降は開始しない。

目的はSaga & Seeker用エディターをRustで完成させ、[成功条件](decision.md)を満たした場合にv3.0.0として統合すること。参照実装と継続案はPython/PySide6 [v2.3.0](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/tree/v2.3.0)。[共通規約](../../AGENTS.md)の参照順と[移行計画](plan.md)を守る。原本へ上書きせず、入力をバイト列として検証し、未編集部分を保つ。対応関係が不明なら読み取り専用にし、別名保存に失敗しても編集を保持する。

### 12月22日時点の実機確認手順

GPUI Kit実験版の[自動検査と未判定](trial.md)を記録した。実機確認を再開する際は、Windows 11で[残る操作をまとめて確認](reproduce.md)し、回答を記録と照合する。起動は専用worktree直下から `pwsh -NoProfile -File ./experiments/r1b/trial.ps1`。合成データだけを使う。本文の控え、画像、ログはローカルに保全する。原本・実機版の取り違え、文字の消失や二重保存が疑われたら、該当経路を止めて記録を残す。

### 12月22日までの判断と証跡（履歴）

- R0は受理済み。[R1-Aの結果と工数](r1a.md)は両候補とも総合未判定。100%・通常・Trial 1のIME、描画・編集、標準ダイアログは正常との報告。倍率・テーマ・反復、オフラインと追加ソフトへの依存などの未確認分は合格に数えない。12月18日の保存ダイアログ停止はGPUI Kitで発生し、修正後の同条件で再発なし。
- 12月21日の開発者決定で次の検証対象をGPUI Kitだけに絞った。[採点](scoring.md)での勝利や正式採用を意味しない。eguiとの並行比較と残りの反復は終了。旧資料の両候補試験、ナレーター必須、絵文字の装飾評価、現行版以下のEXE容量という条件は適用しない。Unicode保全、キーボード、焦点、訂正、DPI、ハイコントラスト、[容量審査](decision.md)は維持する。
- R1-Aでは空欄の複数行欄でTabを押すと空白が入った。[実機手順4](reproduce.md)と[原因・対処候補](r1a.md)を参照する。R1-Bでは空白を入れず順逆移動できた。IMEの候補選択・再変換は実機で確認する。
- [GPU起動失敗の通知](gpu-startup.md)と明示的な画面接続をR1-Bに反映した。編集中の描画復旧不能を模擬し、終了後に確定入力を回収できた。実際のドライバー障害は未検証。[MITNC移行準備](mitnc.md)と[ADR 0014案](../adr/0014-propose-mitnc-for-new-v3-work.md)は12月23日に不採用。現行MITを維持する。外部ツールへの資料送信やスキル導入を許可するものではない。
- [試験票](trial.md)、[見積り](effort.md)、[段階別の承認条件](r1b-plan.md)を参照する。R1-Aの未判定を前提としない作業は、当時承認された段階1～5の範囲で先行した。今後の開始条件は冒頭を参照する。依存変更、全面移行、main統合、タグ、公開も未承認。製品実装は未着手。

### 作業場所とローカル記録

[Draft PR #13](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/pull/13) の `experimental/rust-gpui` 専用worktreeを使う。以下はGitに含まれない。欠落時は再生成や削除の前に保全元を確認する。

- [再現手順](reproduce.md)に実機版のビルド・静的解析・試験の手順がある。旧実機版は `work/r1a/{gpui,egui}-static/` 以下。R1-Bは `work/r1b/target/x86_64-pc-windows-msvc/release/examples/r1b.exe`。試験票とEXEのSHAを照合し、診断版で代用しない。固定版は `experiments/rust-toolchain.toml`、各候補のCargo.tomlとCargo.lockで確認する。
- `work/r1a/` 内の `manual-*/` は原票、`incident/` は停止時の証跡、`revision/modules.csv` はロード台帳、`continuation/` は初回実機報告と機械検査、`phase2/` はキーボードCSV・GPU診断・隔離ライセンス試験。生ログ、試験用EXE、未追跡の指示書や画像は公開しない。

## 作業を引き継ぐとき

1. 現担当が書き込みと実行中の処理を止め、変更・未追跡物・ローカル証跡を確認してから次の担当に渡す。別のツールでも `git worktree list --porcelain` の対象ブランチが指す既存ディレクトリを直接開く。同時編集、別checkoutの作成、自動整理、強制切替をしない。
2. `git status --short --branch --ignored`、`git rev-parse HEAD`、`git ls-remote origin refs/heads/experimental/rust-gpui`、`git log -5 --oneline`、`git diff` と `git diff --cached` を照合する。記録以降の差や不明な作業があれば、上書き前に担当と範囲を確認する。最新の文書を含むSHAはGitから取得し、試験対象のSHAとは区別する。
3. 下の再構築欄で既設環境を照合する。インストールやR0の再実行は通常の再開に不要。各候補内で `rustup show active-toolchain`、`rustc -Vv`、`cargo -V`、x64開発シェルで `$env:VCToolsVersion` と `$env:WindowsSDKVersion` を確認する。設定はプロセス内に限定する。実験の一時物は `work/`、検査ツールは `work/tools/bin/`、R1-A証跡は `work/r1a/`。未追跡の原画は[配布計画](delivery.md)、非公開試料は[既存規約](../../AGENTS.md)に従い今回使用しない。
4. ツールの管理領域を離れる必要があれば、まず承認済みの変更だけをcommit・pushしてSHAを照合し、未コミット差分・未追跡物・無視対象の必要な証跡を個別に非公開で保全する。場所の変更は別途承認後に全担当を止め、既存worktreeを `git worktree move` で移す。移動後に上記の状態とローカル資材のハッシュを照合する。不一致なら削除・再作成せず停止する。通常のツール切替では移動不要。

## R0の参照資料

- [GUI比較](gui.md)と[コア選定](core.md)はR0時点の調査。[部品と設定](widgets.md)、[代替案と対応OS](platform.md)を追加した。当時の候補比較は履歴として残す。
- [移行・受け入れ計画](plan.md)と[追加要件](delivery.md)でR1～R7の対象と停止条件を確認する。R0の通常ビルドのVCランタイム依存と、R1-Aの静的CRT検査を区別する。アイコン原画はローカルの指定場所に置く。
- [開発支援ツール](tools.md)と[依存検査](supply.md)に取得元、検査条件、通知補完、警告を記載した。

## R0の再構築（通常の引き継ぎでは実行不要）

2026-12-15の実機はWindows 11 Home x64 build 26300、Core i7-13700F（24論理CPU）、メモリ約32 GiB、RTX 3060 Ti（32.0.16.1692）。Visual Studio Build Tools 2026 18.6.11822.322、MSVC 14.51.36231、Windows SDK 10.0.26100.0と10.0.28000.0を検出。12月16日の `vcvars64.bat` で既定のSDK 10.0.28000.0、MSVC 14.51.36231を確認した。12月15日のビルドログから個々のビルドで使ったSDKは特定できない。以後の比較では有効化した開発環境の `WindowsSDKVersion` と `VCToolsVersion` をビルドごとに記録する。Git 2.49.0.windows.1。CDB、WinDbg、GFlags、Application Verifierは既設。WSLディストリビューションの登録は確認できず、CMake、独立Clang、Ninjaの追加も不要だった。

rustupの公式インストーラー管理下で1.29.0から1.29.3へ更新。既存の既定stable（Rust/Cargo 1.96.0、rustfmt 1.9.0、Clippy 0.1.96）を維持した。実験用に[公式配布](https://static.rust-lang.org/dist/channel-rust-stable.toml)の1.100.1を追加した。Cargo 1.100.1、rustfmt 1.11.0、Clippy 0.1.100、rust-analyzer 1.100.1、rust-srcを使用する。RustのプロキシはユーザーCargo binの1系統。グローバル設定、PATH、ドライバーは変更していない。Cargo registryは共有し、実験用ツールと一時物はworkに、ビルドは候補別targetに置く。

PowerShell 7.3以降でリポジトリ直下から実行する。cargoは各試作ディレクトリで起動し、親のrust-toolchain.tomlを使う。

```powershell
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
rustup toolchain install 1.100.1-x86_64-pc-windows-msvc --profile minimal --component rustfmt,clippy,rust-src,rust-analyzer
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_BUILD_JOBS = '7'
foreach ($name in 'gpui','iced','egui','slint') {
    Push-Location "experiments/$name"
    try {
        rustc -Vv
        cargo fetch --locked --target x86_64-pc-windows-msvc
        cargo fmt --all -- --check
        cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
        cargo test --locked
        cargo build --locked
        1..3 | ForEach-Object { ../smoke.ps1 -Candidate $name }
    } finally { Pop-Location }
}
```

## R0の検証結果

4候補で整形、Clippy、テスト用コンパイル、ビルドが成功。cargo testのRustテストは各0件。動作の判定には合成文字列だけのウィンドウを使い、30秒以内の応答、2秒後の応答、閉じる操作から10秒以内の終了コード0を確認した。各3回の保存ログから集計した。GPUIは追加の試行もあり、ここでは最後の保存分を示す。

| 試作 | 応答までの3回（ms） | WS / private中央値（十進MB） | EXE（十進MB） |
|---|---|---:|---:|
| GPUI 0.3.0 + Kit / Component 1.0.0 | 583、511、777 | 67.7 / 75.1 | 54.88 |
| iced 0.14.0 | 4751、713、272 | 25.0 / 8.9 | 9.51 |
| eframe 0.38.0 | 2037、681、557 | 75.8 / 64.7 | 28.75 |
| Slint 1.19.1 | 695、270、265 | 25.0 / 3.4 | 20.05 |

初回のロック生成・取得・ビルドはiced 37.93秒、egui 42.19秒。GPUIは閉窓コールバックの引数不足で136.36秒後に失敗し、WindowIdを受け取る修正後の増分ビルドは47.20秒。Slintはマクロのunsafe指定とforbidが衝突し92.48秒後に失敗。言語版1.19を指定し、生成部分をdeny、手書きmainをforbidとした後の増分は2.11秒。並行ビルドとキャッシュの影響があり、性能の順位付けには使わない。Windows 10、IME、画面内容、支援技術、配布環境、Python版との同等性は未検証。

変更前のPythonテスト12件、配布条件変更後の関連22件が隔離環境で成功。作業領域の制約で一時ディレクトリを利用できなかった試行は集計から除外し、同じ対象を専用worktreeで確認した。実験PR・同ブランチ手動実行で配布停止、通常PR・main・他ブランチ手動実行で従来どおりの5例を照合した。

## 検証履歴

実験の基点は `ff927ca`。実機版の基準はGPUI Kitが `e19cb2c`、eguiが `ca6ecc3`。R1-Aの記録は `e25bedc` まで受理済みで、`082e79f` にTab問題と残件を記録した。現行の再開位置は冒頭を参照する。

[コミット一覧](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/pull/13/commits)と[検査一覧](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/pull/13/checks)で更新後の状態を照合する。文書だけのpushではRust検査を重複実行しない。

- 59126fa、b930023で配布停止と4試作を追加。[初回](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/49437843964)と[試作追加後](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/49438858593)のPythonテストは成功し、配布はスキップされた。
- 5eef3d6の初回Rust CIでは4候補ともchannel内のターゲット指定をrustupが拒否した。5121183で版指定とホスト確認を分離し、再検証で4候補が成功した。[初回実行](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/49683017570)・[再検証](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/49683313926)
- 9305a81のPython 3.11・3.13の公開テストは成功し、配布ジョブはスキップされた。[検査結果](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/49683842906)
- edc65f5で依存検査とツール調査を記録した。追加要件は既存の実験計画に統合し、Superpowersの分離確認・計画実行・検証手順を併用した。既存の規約と開発者の承認範囲を優先する。
- 9305a81からの作業を含め、基点からの差分とローカルの検証記録を規約・仕様の2軸で独立レビューした。未知データの保持、MSRVの比較、再構築時の失敗検出、監査JSONの出典を修正し、両軸の再レビューを通過した。R0の成果は受理済み。
