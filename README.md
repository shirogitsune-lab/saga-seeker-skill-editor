# Saga & Seeker キャラクターシートエディター

Saga & Seekerのキャラクターシートを、ゲームから出力したHTMLのまま編集・保存できる非公式のWindows向けツールです。キャラクターの新規作成、ボイス設定、表情差分の管理、AI向けMarkdownの入出力にも対応しています。

インストール不要。ネットワーク通信を行わず、ローカル環境で動作します。

**[最新版をダウンロード（v2.3.0）](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/releases/latest)** · [変更内容](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/releases/tag/v2.3.0) · [不具合報告](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/issues)

## v2.3.0の主な変更

- **ボイス設定**：ゲーム内の100種類のボイスから検索・選択できます。性別・年齢・雰囲気で絞り込み、設定済みのボイスを変更・解除できます。
- **追加アイコン（表情差分）**：メインアイコンとは別に最大8枚の画像を登録できます。用途名の編集、画像の差し替え、並べ替え、削除に対応しています。
- **原本保護**：読み込んだ元のHTMLへの上書きを防止する処理を強化しました。
- **動作・配布物の改善**：画像処理、読み込み・保存処理を改善し、配布時の依存ライブラリを整理しました。
- **使い方ガイド**：追従型の目次、機能別の画面例、狭い画面でも参照しやすいレイアウトに刷新しました。

ボイスの試聴はゲーム内で行ってください。音声ファイルの再生・生成や外部音声APIへの接続は行いません。

## ダウンロードと起動

Windows 10/11（x64）向けです。通常は **onedir版** をおすすめします。

| 配布形式 | 内容 |
| --- | --- |
| `windows-x64-onedir.zip` | EXE、必要なライブラリ、オフライン利用ガイドをまとめたZIP |
| `windows-x64-onefile.exe` | 単体で起動できるEXE |
| `SagaSeekerSkillEditor-v2.3.0-guide.html` | ブラウザで単体閲覧できる使い方ガイド |
| SHA-256チェックサム | 配布ファイルの整合性確認用 |

1. [ダウンロードページ](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/releases/latest)を開き、onedir版のZIPをダウンロードします。
2. ZIPを展開し、フォルダー内の `SagaSeekerSkillEditor.exe` を起動します。EXEだけを取り出さず、同梱ファイルと一緒に使用してください。
3. 「HTMLファイルを開く」「新規作成」「Markdownから新規作成」から目的に合った操作を選びます。
4. 編集が終わったら「別名で保存」で、原本とは別のHTMLファイルを作成します。
5. 保存したHTMLをゲームへ取り込み、意図した内容になっているか確認します。

配布EXEにコード署名は付いていません。Windows SmartScreenが警告を表示する場合は、配布元とファイルのSHA-256を確認してください。PowerShellでは `Get-FileHash -Algorithm SHA256` で計算できます。

## 主な機能

| 編集タブ | 編集できる内容 |
| --- | --- |
| 基本情報 | キャラクター名、プロフィール7項目、メイン画像 |
| ステータス | 筋力、耐久力、知力、精神力、素早さ、運 |
| スキル | オリジナルスキルの編集、ゲーム内デフォルトスキル96件からの選択 |
| 性格キーワード | 150件のカタログから最大6件を設定、検索・絞り込み・並べ替え |
| 思い出 | 追加、編集、削除、並べ替え、空白保持枠への変換 |
| ボイス・追加アイコン | ボイスの選択・解除、追加アイコン最大8枚の登録・編集 |

### プロフィール比較

プロフィールの異なる2項目と、設定した性格キーワードを並べて確認できます。比較領域を別ウィンドウで開いて編集することもできます。通常の編集欄と比較画面は同じ編集中の内容を共有します。

![プロフィール比較画面](docs/user-guide/user-guide-assets/04-profile-comparison.png)

### 画像と表情差分

PNG・JPEG・WebPから画像を選択し、正方形に切り抜いて512×512ピクセルのWebPとして登録できます。既存の画像を変更しない場合は、元の画像データを保持します。

追加アイコンの用途名は20 UTF-16コード単位まで入力できます。空欄や空白のみの用途名では保存できません。

### 外観

「表示」メニューから、ライト・ダーク・ハイコントラストの3種類のテーマを選択できます。背景画像の有無と、次回起動時のウィンドウ表示・最大化表示も設定できます。ハイコントラストでは背景画像を表示しません。

## 使い方ガイド

onedir版には `使い方.html` が同梱されています。画像21枚を埋め込んだ単一HTMLで、インターネットに接続せずにブラウザで閲覧できます。

操作手順、保存時の注意点、ボイス・追加アイコンの設定、Markdownの扱い、読み取り専用になった場合の対処方法を掲載しています。

リポジトリ上の保守用正本は [docs/user-guide/index.html](docs/user-guide/index.html) と [画像ディレクトリ](docs/user-guide/user-guide-assets/) です。

## AI向けMarkdown形式 v2

編集中のキャラクターシートをAIサービスや文章編集ツールで扱うための中間形式です。アプリケーションのバージョンとは別の形式番号です。

| 項目 | Markdownへの書き出し | Markdownから新規作成 |
| --- | --- | --- |
| 名前・プロフィール | 対応 | 対応 |
| ステータス・性格キーワード | 対応 | 対応 |
| スキル | 名前・説明・順序 | 最大6件を新しいオリジナルスキルとして作成 |
| 思い出 | AI参照用として対応 | 復元しない |
| メイン画像・追加アイコン・ボイス | 含まない | 引き継がない |
| 内部ID・管理情報 | 含まない | 元の値を引き継がない |

Markdownからの新規作成は、既存HTMLの完全な逆変換ではありません。元の設定や内部情報を保持したまま編集したい場合は、HTMLを直接開いてください。

固定見出しの順序や自由記述ブロックの境界を維持してください。旧形式を読み込む場合は、旧形式として解析するか確認した後にプレビューを表示します。形式が曖昧な場合や不正な入力は、勝手に補正せず読み込みを中止します。

外部AIサービスへMarkdownを送信する前に、共有したくない情報が含まれていないか確認してください。

## データ保全と安全仕様

- 読み込み時にHTML内のJavaScriptを実行しません。Markdown内のHTMLやスクリプトも実行しません。
- 読み込んだ元のHTMLへの保存を拒否します。原本以外の既存ファイルへの上書きは確認を求めます。
- 既存HTML全体を再生成せず、変更対象のJSON・HTML断片だけを更新します。未編集の情報、未知のキー、既存IDなどを保持します。
- 未変更のシートを別名保存した場合は、入力と同じバイト列を出力します。
- 保存時に同じフォルダーへ一時ファイルを作り、書き込みと再読み込み検証を経て保存先に反映します。保存失敗や取消しの場合は編集中の内容を保持します。
- 未知の形式や構造不一致を検出した場合は、該当範囲を読み取り専用にするか、処理を停止します。
- 画像の読み込みにはファイルサイズ・寸法・画素数・推定メモリ使用量の上限を設けています。

ゲーム側での取り込みを確認するまでは、元のHTMLも保管してください。

### ゲームとの互換性

ブラウザ版では旧シートと新規作成シートの取り込み、ボイスの試聴・解除、追加アイコン8枚の登録・順序・全削除、用途名の文字数上限での再出力を確認しています。

検証に使用したSteam版では、シートの基本的な取り込み・出力を確認しました。その版にはボイス・追加アイコン機能がありませんでした。Steam版の現行ビルドでの新機能の動作と、再出力時の設定保持は未確認です。

## キーボードショートカット

| キー | 操作 |
| --- | --- |
| `Ctrl+N` | 新規作成 |
| `Ctrl+O` | HTMLを開く |
| `Ctrl+Shift+S` | 別名で保存 |
| `F5` | 現在のファイルを再読み込み |
| `F6` | スキル一覧と編集フォーム間のフォーカス移動 |
| `Ctrl+F` | 性格キーワード検索 |
| `Ctrl+Shift+P` | プロフィール比較を別ウィンドウで開く |
| `Ctrl+Shift+M` | Markdownを書き出す |
| `Ctrl+Alt+M` | Markdownから新規作成 |
| `Alt+↑` / `Alt+↓` | 思い出の並べ替え |
| `Ctrl+W` | 終了 |

## 開発者向け

Python 3.11以降、PySide6（Qt Widgets）、uvを使用します。開発・テスト・ビルドにはpytest、PyInstaller、Pillowを使用します。Pillowはビルド前のアイコン変換用です。

```powershell
uv sync --extra dev --extra build
uv run python -m saga_seeker_skill_editor
```

テスト：

```powershell
uv run pytest -v
```

Windows向けのビルド：

```powershell
powershell -ExecutionPolicy Bypass -File .\build.ps1 -Mode onedir
powershell -ExecutionPolicy Bypass -File .\build.ps1 -Mode onefile
```

ボイスの実カタログはゲーム由来のデータです。公開ソースにカタログが存在しない場合や読み込めない場合は、新しいボイスの選択が無効になります。既存のボイス設定を保持したまま、その他の編集は継続できます。

### 実装上の仕様

<details>
<summary>キャラクターシートの保存・互換性</summary>

- 対応するシートの `formatVersion` は `1.0.0` です。AI向けMarkdown形式はv2です。
- `script#character-sheet-data` のJSONを解析し、スキル・性格キーワードは配列位置とHTMLの対応する直接子要素を使って局所編集します。ボイスと追加アイコンはJSON内の設定として扱います。
- ボイスを解除すると `voiceId` を削除します。追加アイコンを全削除すると `subIcons` を削除します。既存の未変更値は保持します。
- 性格キーワードはカタログと一致する項目のみ設定し、重複や途中の未設定枠は保存時に拒否します。
- スキルの未使用枠と明示的な空スキルは区別します。途中の削除では空スキルへ置き換え、末尾の削除では未使用枠へ戻します。保存済みデフォルトスキルのオリジナル化には二重確認を維持します。
- 思い出はJSON配列を正本とし、HTMLに表示されない7件目以降も保持します。通常思い出と空白保持枠が合計15件以上の場合、新規追加・補充を停止します。
- 互換用の「魅力」は既存値を保持し、新規シートでは `E` を使用します。
- JSON内の利用者入力はscript要素の終了を防ぐためのエスケープを行います。HTML断片には別途適切なエスケープを行います。
- 保存時は同一ディレクトリの一時ファイル、`flush`、`fsync`、再読み込み検証、原本再確認、`os.replace` の順で処理します。
- 画像の検査上限は符号化64 MiB、最大辺16384 px、最大6400万画素、推定ピークメモリ256 MiBです。外部URLやSVGの読み込みには対応しません。

</details>

公開テストでは最小限の合成フィクスチャを使用します。実キャラクターシートなどは公開リポジトリへ追加せず、`tests/private_fixtures/` または `SAGA_SEEKER_PRIVATE_FIXTURES` で指定したローカルディレクトリへ配置してください。

## ライセンスと権利表記

現行のPython版（v2.3.0まで）と公開済みのRust試作の自作ソースコードは [MIT License](LICENSE) で公開しています。同梱する第三者ライブラリには、それぞれのライセンスが適用されます。ゲーム由来の名称、説明、定義、ボイスカタログなどのデータはMIT Licenseの対象に含まれません。

Saga & Seekerおよび関連するコンテンツの権利は各権利者に帰属します。本プロジェクトは相互運用を目的とした非公式ツールであり、ゲームの開発元・販売元との提携や公認を示すものではありません。

v3.0.0 向けの新規自作 Rust 製品コード（`rust/crates/{sheet-core,sheet-app,sheet-desktop}/` およびその新規自作試験コード）には、2026-12-26 の適用開始コミット（親 SHA `f3d3f16f52f20d61475bb55276e58b767b443196`）から GNU Affero General Public License version 3 only（`AGPL-3.0-only`、本文: [rust/LICENSE-AGPL-3.0](rust/LICENSE-AGPL-3.0)）を適用しています。ルート [LICENSE](LICENSE)、公開済みの Python 版（v2.3.0 まで）、`experiments/` の既存試作、および既存文書の MIT 許諾は維持します。詳細は [移行の範囲と手順](docs/rust-migration/agpl.md) を参照してください。

## AIによる学習利用について

本プロジェクトの作者は、自らが権利を持つソースコード、文書、その他の制作物を、作者の明示的な同意なく生成AIの学習、追加学習、蒸留、評価用データセットの作成に使用しないようお願いします。あわせて、公開された第三者の成果から汎用AIを開発する事業者に対し、公平な研究機会と技術へのアクセスを尊重するようお願いします。

これらは作者からの任意のお願いです。同意や遵守、文書の同梱や再掲は利用条件ではなく、応じない場合もMITまたは今後採用予定のAGPL-3.0-onlyに基づく権利は変わりません。詳細は [REQUESTS.md（日本語）](REQUESTS.md#日本語) を参照してください。

## Statement on AI Training

Please do not use the author's source code, documentation, or other original materials in this project for generative AI training, fine-tuning, distillation, or the creation of evaluation datasets without the author's explicit consent. In addition, the author asks developers and providers that build general-purpose AI systems from publicly available third-party works to respect fair research opportunities and technical access.

These are voluntary requests from the author. Agreeing to, following, including, or reproducing them is not a condition of use, and your rights under the MIT License or the planned AGPL-3.0-only remain unchanged if you decline. See [REQUESTS.md (English)](REQUESTS.md#english) for full details.
