# ライセンスと第三者の権利

Saga & Seeker キャラクターシートエディターは非公式ツールです。アプリケーション本体はMITライセンスです。本文は `licenses/application/LICENSE` にあります。Saga & Seekerに由来するスキル、性格キーワード、ボイス一覧の権利は各権利者に帰属します。これらのデータにはアプリ本体のMITライセンスを適用しません。

## 同梱するライブラリ

次の表はWindows用ビルドの主なライブラリと通知の所在です。S6-A.1の候補に実際に入ったバージョンと第三者コードの確認結果は、候補の同梱物一覧と監査記録に記載します。別の環境でビルドする場合は、その出力に合わせて版と通知を照合してください。onedirの通知は `_internal/licenses/`、onefileの通知は実行時に内部で展開される `licenses/` にあります。

| 同梱するもの | 通知と参照先 |
| --- | --- |
| Qt、PySide6、Shiboken6 | The Qt Company Ltd.とコントリビューターの著作物を含みます。LGPL v3と参照先のGPL v3の本文を `licenses/qt/` に同梱します。Qtのモジュールとプラグインには、各モジュールの第三者コードの条件も適用されます。[Qt for Python 6.11 の通知](https://doc.qt.io/qtforpython-6.11/licenses.html)。個別の版と著作権表示は、該当ソースに含まれる `qt_attribution.json` とライセンス本文を参照してください。 |
| CPython | Python Software Foundationと各権利者の著作権表示およびライセンス本文は `licenses/python/LICENSE.txt` にあります。[CPythonのソース](https://github.com/python/cpython) |
| OpenSSL | OpenSSL 3系の `libcrypto-3-x64.dll`。Apache License 2.0の本文は `licenses/openssl/LICENSE.txt` にあります。[OpenSSLの版別ソース](https://github.com/openssl/openssl/tags) |
| PyInstallerの起動部分 | 起動部分にはPyInstallerの配布用実行ファイルに関する例外が適用されます。[PyInstallerのライセンス](https://pyinstaller.org/en/stable/license.html) |
| Microsoft Visual C++ランタイムとUCRT | Microsoft Corporationの著作物です。対象DLLの配布元と再配布条件は、Microsoftの適用条項と再配布可能ファイル一覧に照らして確認します。[Microsoftの再配布ガイド](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files) |

## Qtのソースと再結合

S6-A.1候補（Qt・PySide6・Shiboken6 6.11.1）の公式参照元は [Qt 6.11.1 ソース](https://download.qt.io/archive/qt/6.11/6.11.1/submodules/) と [PySide6・Shiboken6 6.11.1 ソース](https://download.qt.io/official_releases/QtForPython/pyside6/PySide6-6.11.1-src/) です。利用者は適用されるライセンスに従い、ライブラリを改変し、互換性のあるライブラリへ交換し、改変を調べるために必要な範囲でリバースエンジニアリングできます。

onedirはQtとPythonのバインディングを `_internal/PySide6/` と `_internal/shiboken6/` からロードします。交換はコピー上で終了後に行い、QtとバインディングのABI、Qtプラグインの版および相対位置を揃えます。onefileは同梱したライブラリを起動時に展開するため、隣にDLLを置く方法では交換できません。変更したQtと、それに適合するPySide6・Shiboken6を用意し、対応するアプリのソースとビルドスクリプトでonefileを再構成します。

この候補はローカルの開発者検証用です。正式配布前に、受領者が読み出せる場所に第三者通知とライセンス本文を用意し、実バイナリに対応するソース・ビルド資材を提供する方法を確定します。onefileで同じ機能を再構成するためのゲーム由来データの条件も確認が必要です。参照先を掲載した段階では、これらの配布条件は完了していません。
