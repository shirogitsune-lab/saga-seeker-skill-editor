# Rust移行実験の再開案内

2026-12-21　**R1-B計画作成中。R1-B開始は未承認。** [計画案](r1b-plan.md)の承認だけが次の判断。対象はGPUI Kitに限定し、eguiの並行比較と残りの反復試験を終了した。下記の旧手順から試験を再開しない。実機版の変更・正式採用は未承認。

2026-12-20、受理済みの基準は `e25bedc`。[GPU起動失敗の追試](gpu-startup.md)は診断版に限定した。実機版は据え置き、[GPUI Kitの編集欄でTabが空白入力になる](r1a.md)ため、同じ問題が予想される反復を保留する。次は対処案の検証範囲を決める。eguiの同条件の操作は正常。

[MITNC移行準備](mitnc.md)と[適用開始のADR案](../adr/0014-propose-mitnc-for-new-v3-work.md)は未承認の提案。現行のMIT、実際のパッケージ表示、第三者の検査条件は維持する。

2026-12-16。対象は [Draft PR #13](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/pull/13) の `experimental/rust-gpui`。基点は `ff927caeff93ed57b794e986a3af67e9686595c7`。v2.3.0タグの `27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd` との差は文書3件。現行Python版の引き継ぎと分けて管理する。

**R1-Aは両候補とも総合未判定。推薦とR1-B開始は保留中。** 2026-12-17承認の[選定基準](decision.md)・[採点表](scoring.md)と、[改訂後の再評価](r1a.md)を参照する。12月18日15:18の異常はGPUI Kitの試行。GPUI Kitの試験EXEは `e19cb2c`、eguiのEXEは `ca6ecc3` が基準。GPUI Kitの修正後は100%・通常・Trial 1のTraceあり／なしで再発なし。絵文字の外観は採点せず、Unicode保全は必須とする。[実機手順](reproduce.md)に従い、両候補の100%・通常・Trial 1でIME、描画・編集、標準ダイアログは正常との報告を受けた。eguiのダイアログは以前の起動で確認済みで、ログとの対応は未確定。両候補のボタン間のTab移動と選択位置は[確認済み](r1a.md)。ナレーターは[任意・採点外](decision.md)。チャットの回答を担当AIが転記する。[追加検査](r1a-diagnostics.md)のGPU対処案は診断用コピーに限る。オフライン、障害時の安全性、追加ソフトの影響も残る。クリーン環境だけを理由に止めず、[隔離確認の要否](delivery.md)を候補ごとに判断する。

R0と[判断基準](decision.md)、[試験票](trial.md)、[工数と未解決事項](effort.md)は受理・承認済み。開始基準は `c5a56c532f2eeea37b15f5bb0a8c142e409a43d4`。改訂時の承認範囲は2候補のR1-A再評価、必要な試験コード・スクリプト・CI、再ビルド・回帰検査、実機確認の準備と記録、実験ブランチへのコミットとpush、Draft PR #13の継続。R1-B、比較候補追加、正式採用、製品移植、対応OS変更、鍵管理、更新実装、main統合、タグ、公開は未承認。記録だけを次のセッションの実行許可にしない。

## 作業を引き継ぐとき

1. 現担当が書き込みと実行中の処理を止め、変更・未追跡物・ローカル証跡を確認してから次の担当に渡す。別のツールでも `git worktree list --porcelain` の対象ブランチが指す既存ディレクトリを直接開く。同時編集、別checkoutの作成、自動整理、強制切替をしない。
2. `git status --short --branch --ignored`、`git rev-parse HEAD`、`git ls-remote origin refs/heads/experimental/rust-gpui`、`git log -5 --oneline`、`git diff` と `git diff --cached` を照合する。記録以降の差や不明な作業があれば、上書き前に担当と範囲を確認する。最新の文書を含むSHAはGitから取得し、試験対象のSHAとは区別する。
3. 下の再構築欄で既設環境を照合する。インストールやR0の再実行は通常の再開に不要。各候補内で `rustup show active-toolchain`、`rustc -Vv`、`cargo -V`、x64開発シェルで `$env:VCToolsVersion` と `$env:WindowsSDKVersion` を確認する。設定はプロセス内に限定する。実験の一時物は `work/`、検査ツールは `work/tools/bin/`、R1-A証跡は `work/r1a/`。未追跡の原画は[配布計画](delivery.md)、非公開試料は[既存規約](../../AGENTS.md)に従い今回使用しない。
4. ツールの管理領域を離れる必要があれば、まず承認済みの変更だけをcommit・pushしてSHAを照合し、未コミット差分・未追跡物・無視対象の必要な証跡を個別に非公開で保全する。場所の変更は別途承認後に全担当を止め、既存worktreeを `git worktree move` で移す。移動後に上記の状態とローカル資材のハッシュを照合する。不一致なら削除・再作成せず停止する。通常のツール切替では移動不要。

## R0の参照資料

- [GUI比較](gui.md)と[コア選定](core.md)はR0時点の調査。[部品と設定](widgets.md)、[代替案と対応OS](platform.md)を追加した。GPUI Kitとeguiを同じ条件で評価する。
- [移行・受け入れ計画](plan.md)と[追加要件](delivery.md)でR1～R7の対象と停止条件を確認する。特に全候補でVCランタイム依存があり、単一EXEでの動作は未確定。アイコン原画はローカルの指定場所に置く。
- [開発支援ツール](tools.md)と[依存検査](supply.md)に取得元、検査条件、通知補完、警告を記載した。

## 再構築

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

## 検証結果

4候補で整形、Clippy、テスト用コンパイル、ビルドが成功。cargo testのRustテストは各0件。動作の判定には合成文字列だけのウィンドウを使い、30秒以内の応答、2秒後の応答、閉じる操作から10秒以内の終了コード0を確認した。各3回の保存ログから集計した。GPUIは追加の試行もあり、ここでは最後の保存分を示す。

| 試作 | 応答までの3回（ms） | WS / private中央値（十進MB） | EXE（十進MB） |
|---|---|---:|---:|
| GPUI 0.3.0 + Kit / Component 1.0.0 | 583、511、777 | 67.7 / 75.1 | 54.88 |
| iced 0.14.0 | 4751、713、272 | 25.0 / 8.9 | 9.51 |
| eframe 0.38.0 | 2037、681、557 | 75.8 / 64.7 | 28.75 |
| Slint 1.19.1 | 695、270、265 | 25.0 / 3.4 | 20.05 |

初回のロック生成・取得・ビルドはiced 37.93秒、egui 42.19秒。GPUIは閉窓コールバックの引数不足で136.36秒後に失敗し、WindowIdを受け取る修正後の増分ビルドは47.20秒。Slintはマクロのunsafe指定とforbidが衝突し92.48秒後に失敗。言語版1.19を指定し、生成部分をdeny、手書きmainをforbidとした後の増分は2.11秒。並行ビルドとキャッシュの影響があり、性能の順位付けには使わない。Windows 10、IME、画面内容、支援技術、配布環境、Python版との同等性は未検証。

変更前のPythonテスト12件、配布条件変更後の関連22件が隔離環境で成功。作業領域の制約で一時ディレクトリを利用できなかった試行は集計から除外し、同じ対象を専用worktreeで確認した。実験PR・同ブランチ手動実行で配布停止、通常PR・main・他ブランチ手動実行で従来どおりの5例を照合した。

## 履歴と再開位置

[コミット一覧](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/pull/13/commits)と[検査一覧](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/pull/13/checks)で更新後の状態を照合する。文書だけのpushではRust検査を重複実行しない。

- 59126fa、b930023で配布停止と4試作を追加。[初回](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/49437843964)と[試作追加後](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/49438858593)のPythonテストは成功し、配布はスキップされた。
- 5eef3d6の初回Rust CIでは4候補ともchannel内のターゲット指定をrustupが拒否した。5121183で版指定とホスト確認を分離し、再検証で4候補が成功した。[初回実行](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/49683017570)・[再検証](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/49683313926)
- 9305a81のPython 3.11・3.13の公開テストは成功し、配布ジョブはスキップされた。[検査結果](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/49683842906)
- edc65f5で依存検査とツール調査を記録した。追加要件は既存の実験計画に統合し、Superpowersの分離確認・計画実行・検証手順を併用した。既存の規約と開発者の承認範囲を優先する。
- 9305a81からの作業を含め、基点からの差分とローカルの検証記録を規約・仕様の2軸で独立レビューした。未知データの保持、MSRVの比較、再構築時の失敗検出、監査JSONの出典を修正し、両軸の再レビューを通過した。R0の成果は受理済み。
