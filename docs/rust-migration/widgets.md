# v2.3.0 の操作から見た GUI 部品と設定移行

2026-12-16（JST）。[GUI 比較](gui.md)の固定版と同じ公開クレートのソースを照合した。以下は R0 の補足調査と R1 以降の提案。実機操作、設定の読み出し、ビルドは行っていない。

**最初に比較したいのは、別窓で日本語を確定し、元の画面で取り消す操作である。** 4候補とも複数行入力と別窓の入口はある。入力部品が持つ履歴の寿命、別窓への反映、保存済みの基準状態の管理は別々に検証する必要がある。検索付き選択とダイアログの組み立てを減らす点では GPUI Kit が有力。egui はドラッグ元・先とモーダルを明示でき、同じ試験の比較対象にしやすい。採用判断には [GUI 比較の配布・支援技術・ライセンス条件](gui.md)も使う。

## 現行の操作と移植範囲

- [基本情報](../../src/saga_seeker_skill_editor/gui/character_details_widget.py)は7項目の `QPlainTextEdit` と、異なる2項目を示す比較欄を同期する。比較欄は非モーダルの別窓へ移せる。[ADR 0008](../adr/0008-add-lossy-markdown-interchange-and-profile-comparison.md)の性格キーワード参照も同じ編集状態から更新する。同期時に使う [setPlainText](https://doc.qt.io/qt-6/qplaintextedit.html#plainText-prop) は受信側の編集履歴を消す。窓をまたぐ連続 Undo は新たな検討事項となる。
- [性格キーワード](../../src/saga_seeker_skill_editor/gui/personality_editor_widget.py)は150件を検索・絞り込み、ボタン、Enter、ドラッグで追加し、ドラッグまたは上下操作で並べ替える。[ADR 0005](../adr/0005-use-catalog-only-personality-keywords.md)に従い、重複・空き間隔・7件目・候補外の確定を拒否する。[ボイス選択](../../src/saga_seeker_skill_editor/gui/voice_selection_dialog.py)は性別・年齢・雰囲気を組み合わせる。検索語をそのまま登録する経路は設けない。
- [メイン画面](../../src/saga_seeker_skill_editor/gui/main_window.py)のメニュー、Markdown 取込プレビュー、デフォルトスキルの保護された置換に必要な二段階の確認を区別する。[ボイスの解除取消](../../src/saga_seeker_skill_editor/gui/voice_and_icons_view.py)と[追加アイコンの削除取消](../../src/saga_seeker_skill_editor/gui/additional_icons_editor.py)は保存前の個別操作。全操作共通の履歴は現行の前提に含めない。

## 既存部品と追加作業

左列のリンクは固定版の一次資料。表中の「組む」はアプリ側での実装案で、標準機能の不存在を断定するものではない。保守負担は独自に管理する入力経路と状態の数から見た相対評価で、実測値ではない。

| 候補 | 長文・履歴 | 検索・並べ替え | モーダル・メニュー | 別窓・画像・保守負担 |
|---|---|---|---|---|
| [GPUI Kit 経由の gpui-component 1.0.0](https://docs.rs/gpui-component/1.0.0/gpui_component/) | [Textarea、Undo、Redo](https://docs.rs/crate/gpui-component/1.0.0/source/src/input/mod.rs)、汎用 [History](https://docs.rs/crate/gpui-component/1.0.0/source/src/history.rs) | [Select の searchable](https://docs.rs/crate/gpui-component/1.0.0/source/src/select.rs)、[on_drag / on_drop](https://docs.rs/crate/gpui/0.3.0/source/src/elements/div.rs) で挿入位置を組む | dialog、menu、native_menu。Windows での実際のメニュー経路は要確認 | [open_window](https://docs.rs/crate/gpui/0.3.0/source/src/app.rs) と [img](https://docs.rs/crate/gpui/0.3.0/source/src/elements/img.rs)。負担は中。窓ごとの購読解除と入力状態の寿命を追う |
| [egui 0.38.0](https://docs.rs/crate/egui/0.38.0/source/src/) | TextEdit::multiline、[TextEditState の undoer](https://docs.rs/crate/egui/0.38.0/source/src/widgets/text_edit/state.rs) | TextEdit と ComboBox または一覧を組む。[dnd_drag_source / dnd_drop_zone](https://docs.rs/crate/egui/0.38.0/source/src/ui.rs) を利用 | [Modal、MenuBar](https://docs.rs/crate/egui/0.38.0/source/src/containers/) | [show_viewport_immediate](https://docs.rs/crate/egui/0.38.0/source/src/context.rs)、Image。負担は中。毎フレーム再構築しても窓・項目ごとの部品 ID と選択範囲を維持する |
| [iced 0.14.0](https://docs.rs/iced/0.14.0/iced/widget/index.html) | text_editor。[Action / Edit](https://docs.rs/crate/iced_core/0.14.0/source/src/text/editor.rs) に Undo / Redo の専用操作を確認できず、履歴と選択復元を見積もる | combo_box は検索付き。mouse_area でドラッグ中の行・座標・解除を組む | stack、opaque で背面操作を抑え、キーボードの隔離とメニュー遷移を組む | [window::open](https://docs.rs/crate/iced_runtime/0.14.0/source/src/window.rs)。[Image / Canvas](https://docs.rs/crate/iced_widget/0.14.2/source/src/lib.rs) は feature 制。[現行設定](../../experiments/iced/Cargo.toml)に追加する場合は依存を再評価。負担は高。独自操作の回帰試験が増える |
| [Slint 1.19.1](https://docs.rs/crate/i-slint-compiler/1.19.1/source/widgets/fluent/) | TextEdit、[TextInput 内部の履歴](https://docs.rs/crate/i-slint-core/1.19.1/source/items/text.rs)。外部の値更新による履歴消去に注意 | LineEdit と候補モデルを組む。[DragArea / DropArea](https://docs.rs/crate/i-slint-core/1.19.1/source/items/drag_n_drop.rs) は内部実装を確認。選定 backend での受渡しは未検証 | MenuBar、確認用の重ね表示と入力制御を組む | [ComponentHandle の show / hide](https://docs.rs/slint/1.19.1/slint/trait.ComponentHandle.html)、[Image](https://docs.rs/crate/i-slint-core/1.19.1/source/items/image.rs)。負担は中～高。Rust と画面モデル間の再通知、閉窓時の参照解放を追う |

## 全候補で独自に維持する処理と R1 の判定案

1. **長文と履歴**（高）。[移行案](plan.md)の Session に確定済み差分を集める。未確定文字列、選択、スクロールは窓ごとに保持。長い日本語、絵文字、結合文字、改行を入力し、変換取消、貼付、Undo、Redo、窓を閉じて再表示の順に確認する。変換中の Enter を候補登録に流さない。共有履歴を追加する場合は1回の確定を1操作とし、部品と Session の二重取消を防ぐ。保存失敗では差分を保持し、別シートには履歴を渡さない。
2. **一覧と確認**（中）。並べ替えは表示順から移動元・挿入先を求め、上下ボタンと同じ検証を通す。範囲外ドロップ、途中の Esc、絞り込みで選択行が消える場合を試す。確認は前の画面を閉じてから次に進み、二段目で取り消しても元の編集内容とフォーカスを保つ。ファイル選択は Windows のダイアログに委ねる。
3. **画像**（高）。[現行の切抜き](../../src/saga_seeker_skill_editor/gui/image_crop_dialog.py)は X、Y、辺長の数値指定。ズーム操作を加える場合は表示倍率・DPI から原画像座標に戻し、四隅と最小範囲を確認する。[画像処理](../../src/saga_seeker_skill_editor/gui/image_pipeline.py)の入力上限 64 MiB、各辺 16,384 px、6,400 万画素、推定ピーク 256 MiB を展開前に検査する。PNG/JPEG/WebP から正方形を切り抜き、512×512 WebP（現行品質値 90）へ変換する。部品の画像表示だけではこの処理を保証できない。中止・失敗・古い処理結果で現在の画像を置き換えず、未変更の画像は再圧縮しない。

## 設定を分離する案

[起動処理](../../src/saga_seeker_skill_editor/gui/app.py)の QSettings は組織名 `shirogitsune-lab`、アプリ名 `SagaSeekerSkillEditor`。[Qt の Windows 既定保存先](https://doc.qt.io/qt-6/qsettings.html#platform-specific-notes)に従うとユーザー固有の第一候補は `HKEY_CURRENT_USER\Software\shirogitsune-lab\SagaSeekerSkillEditor`。実機の値は参照していない。

| 現行キー | 許可値 | 欠落・不正時の既定値 |
|---|---|---|
| [appearance/theme](../../src/saga_seeker_skill_editor/gui/theme_manager.py) | light、dark、high_contrast | light |
| [appearance/basic_background](../../src/saga_seeker_skill_editor/gui/theme_manager.py) | none、image | none |
| [window/startup_display](../../src/saga_seeker_skill_editor/gui/window_preferences.py) | windowed、maximized | windowed |

R1 では実験専用の保存先を使い、テストは一時領域と合成値に限る。将来の移行では Rust 版に設定がない場合のみ、上記ユーザー固有領域の3キーを読み取り専用で取得する案とする。Qt 版の復元処理には不正値を書き戻す経路があるので呼び出さない。組織共通・全ユーザーの値は引き継がない。読取拒否なら既定値で起動し、再試行可能にする。検証済みの値と移行済みの印を Rust 版専用の設定にまとめて保存し、失敗時は旧設定を変更せず、次回も既存の Rust 設定を優先する。ハイコントラストでは背景画像の選択を保持したまま非表示にする。旧版への切戻し、両版交互起動、書込失敗後の再試行で旧領域の不変を確認する。
