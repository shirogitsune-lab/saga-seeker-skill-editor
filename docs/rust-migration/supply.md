# 比較用プロジェクトの依存検査

2026-12-15の固定版と12月16日の通知・ハッシュ照合。対象はWindows x64の開発用試作。製品の再配布許可を判定するものではない。

| 候補 | Cargo.lockのパッケージ数（本体込み） | CycloneDX 1.5のcomponents数 | 重複警告 | build script / proc-macroを持つパッケージ数 |
|---|---:|---:|---:|---:|
| GPUI | 737 | 438 | 20 | 52 / 42 |
| iced | 231 | 108 | 6 | 11 / 7 |
| egui | 317 | 124 | 3 | 19 / 10 |
| Slint | 534 | 309 | 7 | 51 / 21 |

ロック全体の外部パッケージでcrates.io取得元とSHA-256欄を確認した。最後の列はWindows向けmetadataのtargetsから数えた。任意依存も含み、実行数とは異なる。例としてSlintのmetadataにはskia-bindingsがあるが、今回のソフトウェア描画構成のコンパイル記録にはない。GPUIのD3D11、Slintの生成コード、eguiのフォント、各候補のOS連携をR1の実機検証とR6の同梱物照合で追跡する。マクロとビルドスクリプトはビルド中に実行され得るため、CIは読み取り権限、認証情報を残さないcheckout、公開可能な入力だけを使う。

## 2026-12-24　段階7（GPUI固定構成の依存・権利・実リンク監査）の結果と訂正

**正式判定（2026-12-24 開発者承認）: 実リンク・SBOM差分・上流NOTICE・著作権表示・素材の権利確認をR3開始前およびR6配布前へ移管のうえ、段階7を試作範囲で正式合格とした（移管項目の試験結果は未判定のまま維持）。** 段階6の対象構成（`experiments/gpui/Cargo.lock` SHA-256 `3BDBFCA33397B3003CAFD2A1DD5628ADAD2B75DB0F4C75D5C4EBC400C5D096A6`、`gpui-kit =1.0.0` `gpui-pre`＋`component`、dev依存 `rfd =0.18.0`）をWindows x64向けに棚卸しした。依存の追加・更新・削除は行っていない。

- **成果物ハッシュ照合（AUD-14 訂正）**: 前回記載した `notices.txt` のSHA-256は転記時に `7B` の2桁が欠落し62桁になっていたため、元ファイルから `Get-FileHash -Algorithm SHA256` で再計算し64桁へ訂正した（2026-12-24）。
  - `r1b.exe`（24,884,736 B）: `EF17CD061FCBC66AAB041BC7F2905217707FB36FD982ADE66E5E6F639E901890`
  - `Cargo.lock`（195,502 B）: `3BDBFCA33397B3003CAFD2A1DD5628ADAD2B75DB0F4C75D5C4EBC400C5D096A6`
  - `notices.txt`（260,882 B）: `22F9212C08560CCA70AB22177B719145ED9901EED40A13D7EC8D43025D8ABEBA`
  - `r0-gpui.cdx.json`（528,544 B）: `22CCE6BECA03CA30502AD9FCAB0995F39A7BCA046CC4B93EF9A9CF721A91156D`
- **Windows解決440件とSBOM438件の双方向差分（AUD-13）**: `cargo metadata --locked --filter-platform x86_64-pc-windows-msvc` の解決結果（440件）と CycloneDX 1.5 SBOM の `components`（438件）を `name@version` で双方向比較した結果、SBOM側にのみ存在する項目は0件、`metadata` 側にのみ存在する項目は以下の2件と確定した。
  1. `r0-gpui@0.0.0`（ルート本体パッケージ。SBOMでは `metadata.component` に格納され `components` 配列には含まれない）
  2. `rfd@0.18.0`（`Cargo.toml` の `[dev-dependencies]`。`cargo cyclonedx` の既定動作ではdev依存を除外するが、`examples/r1b/main.rs` ではリンク対象であるため、製品版では通常依存へ移しSBOMへ明示収録する必要がある）
- **依存解決・コンパイル・リンク入力・実行時ロードの区別**: `Cargo.lock` 738件のうちWindows解決は440件（非Windows 298件除外、ビルドスクリプト53件、proc-macro 42件、`links` 4件: `gpui-fast`・`gpui-kit-assets`・`rayon-core`・`wasm-bindgen-shared`）。`r1b-link.log` のリンカー入力では標準ライブラリ等の `.rlib` 19件とネイティブ `.lib` 7件（`dbghelp.lib`・`gpui.lib`・`kernel32.lib`・`ntdll.lib`・`synchronization.lib`・`userenv.lib`・`ws2_32.lib`）を確認した。thin LTO で中間オブジェクト（`*.rcgu.o`）へ結合されるため、PEインポート26件や実行時DLL 78件の一覧だけでは静的に含まれた全Rustクレートを個別証明できない（根拠の限界として明記）。
- **セキュリティ・保守性**: `cargo deny`（licenses・bans・sources）合格。ローカルRustSec DB（1,650件、オフライン実行のため最新脆弱性の網羅は未保証）の `cargo audit` で脆弱性 **0件**、保守停止警告5件。Windows到達は `paste@1.0.15`（proc-macro、ビルド時のみ、`gpui-component` 経由）と `ttf-parser@0.25.1`（実行時、`gpui` 経由）の2件、`zbus_names`・`zvariant`・`zvariant_derive` の3件はLinux専用でWindows対象外と確定。
- **ライセンスと権利の限界**: Windows解決440件のSPDX識別子はすべて寛容型（`MIT OR Apache-2.0` 207件、`MIT` 71件、`Apache-2.0 OR MIT` 39件、`Apache-2.0` 26件、`Unicode-3.0` 22件、`Unlicense OR MIT` 17件等、コピーレフト・不明0件）。ただしSPDX集計だけではAGPL-3.0-onlyとの整合や再配布可否を確定できないため、各上流の著作権表示・Apache-2.0 NOTICE本文・ゲーム由来データ・ボイスカタログ・未確認原画（`assets/app_icon_v3.png`）の最終精査は[権利台帳](agpl.md)およびR3/R6で継続する。

## 検査の再現

[導入版と配布元](tools.md)を参照。ローカルではツールごとにリポジトリ直下から `cargo +1.100.1 install --locked --root work/tools cargo-deny@0.22.3` の形で導入した。cargo-audit@0.23.0、cargo-cyclonedx@0.5.10も同様。cargo-about@0.9.3は `--features cli` が必要。指定なしではコマンドが成功しても実行ファイルができなかった。CI用の4アーカイブは公式リリースから取得し、GitHubのdigestと手元のSHA-256を照合した。[ワークフロー](../../.github/workflows/rust-r0.yml)で同じ値を展開前に検査する。

PowerShell 7.3以降でリポジトリ直下から、同じプロセスのPATHにだけwork/tools/binを追加する。各試作をビルドした後、候補別に実行する。

```powershell
$env:PATH = "$(Resolve-Path work/tools/bin);$env:PATH"
Push-Location experiments/gpui
try {
    $ErrorActionPreference = 'Stop'
    $PSNativeCommandUseErrorActionPreference = $true
    cargo audit
    cargo deny --locked --config ../deny.toml check licenses bans sources
    ../inventory.ps1
} finally { Pop-Location }
```

4候補ともdenyのライセンス、重複、取得元の検査に合格。重複警告と他候補だけに適用される例外の未使用警告がある。初回の設定誤りは完全一致の表記を `@=版` から `@版` に修正した。inventory.ps1は依存ツリー、重複、通知とEXE・SBOM・通知・lockのSHA-256対応表をwork下に保存する。各候補直下のSBOMとこれらの出力はGit管理外。4件でルート名と構成要素、通知の存在、4ファイル分のハッシュを確認した。CIに配布物や検査出力をアップロードしない。

[RustSec](https://github.com/RustSec/advisory-db/tree/e38d1f9528843c0beafa140dfd9f646e74728dec)を使った初回の `cargo audit --json` の保存結果（ローカルの `work/<候補>-audit.json`）で、脆弱性件数が各0件であることを確認した。保守終了警告は別に扱う。GPUIでpasteとttf-parser、icedでttf-parser、Slintでchronoとpin-utilsのコンパイルを確認した。Slintのbincode、ttf-parserや複数候補のzbus_names、zvariant、zvariant_deriveはロック上の警告とWindowsでの利用を区別する。製品候補の決定前に逆依存と更新先を再確認する。例外で警告を消さない。

## 通知に必要な追加確認

- 本体はMITを維持する。複数選択ではabout.tomlの先頭の適合条件を優先し、MITを選べる場合はMIT、Apache-2.0とGPLの選択ならApache-2.0を採る。ANDは両方を残す。Unicodeデータ、0BSD、Boost、CC0を含めて本文と著作権表示を照合する。epaint_default_fonts 0.38.0だけにOFLとUbuntu Font Licenceを許可し、同梱のOFL.txt、UFL.txtと生成通知を確認した。個別フォントの表示と改変条件を配布前に再点検する。
- Slint 1.19.1の対象9パッケージに限り[Royalty-free 2.0](https://docs.rs/crate/slint/1.19.1/source/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md)をデスクトップ試作用に選んだ。配布時はAboutSlintまたは公開ページのバッジ等の条件を満たす必要がある。単体再配布、API公開の制約がある。cargo-aboutが本文を検出しなかったため、同梱原文のハッシュを照合し補完した。製品採用には再審査が必要。
- CargoだけではRust標準ライブラリ、CRT、動的ロード、フォント、シェーダー、生成コード、アイコン、同梱データの実際の配布範囲を確定できない。R6ではファイルと埋め込み資材ごとに由来、版、ハッシュ、使用条件、著作権、通知先を照合し、不明なら同梱しない。[既存通知](../THIRD_PARTY_NOTICES.md)を維持し、ゲーム由来データに本体のMITを適用しない。ボイス一覧は非公開のままにする。

## 2026-12-29 追記（AUD-101・基点 `1effdda` 独立監査合格）

`experiments/{iced,egui,slint,gpui}` および各 `Cargo.lock` は GUI 候補選定時の歴史的比較検証として保管し、削除・移動しない。通常の製品開発における継続的な依存更新対象から外し、`.github/workflows/rust-r0.yml` は `workflow_dispatch` のみへ限定した（製品版 `rust/`、`experiments/wasm-gpui/`、`rust-product.yml`、既存 Python CI は自動実行を維持）。基点 `1effdda` の独立監査（[Rust Product push `52470818212`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52470818212)・[PR `52470827454`](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52470827454)）で `AUD-101`（自動起動なし）合格および `cargo audit` 脆弱性 0 件・非保守警告 5 件を確認済み。既定ブランチ（`main`）上に `rust-r0.yml` は未配置のため、手動起動は引き続き未確認である。
