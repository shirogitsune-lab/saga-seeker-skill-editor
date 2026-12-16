# 比較用プロジェクトの依存検査

2026-12-15の固定版と12月16日の通知・ハッシュ照合。対象はWindows x64の開発用試作。製品の再配布許可を判定するものではない。

| 候補 | Cargo.lockのパッケージ数（本体込み） | CycloneDX 1.5のcomponents数 | 重複警告 | build script / proc-macroを持つパッケージ数 |
|---|---:|---:|---:|---:|
| GPUI | 737 | 438 | 20 | 52 / 42 |
| iced | 231 | 108 | 6 | 11 / 7 |
| egui | 317 | 124 | 3 | 19 / 10 |
| Slint | 534 | 309 | 7 | 51 / 21 |

ロック全体の外部パッケージでcrates.io取得元とSHA-256欄を確認した。最後の列はWindows向けmetadataのtargetsから数えた。任意依存も含み、実行数とは異なる。例としてSlintのmetadataにはskia-bindingsがあるが、今回のソフトウェア描画構成のコンパイル記録にはない。GPUIのD3D11、Slintの生成コード、eguiのフォント、各候補のOS連携をR1の実機検証とR6の同梱物照合で追跡する。マクロとビルドスクリプトはビルド中に実行され得るため、CIは読み取り権限、認証情報を残さないcheckout、公開可能な入力だけを使う。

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
