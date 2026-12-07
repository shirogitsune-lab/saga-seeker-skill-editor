# ライセンスと第三者の権利

Saga & Seeker キャラクターシートエディターは非公式ツールです。アプリケーション本体はMITライセンスです。本文は `licenses/application/LICENSE` にあります。Saga & Seekerに由来するスキル、性格キーワード、ボイス一覧の権利は各権利者に帰属します。これらのデータにはアプリ本体のMITライセンスを適用しません。

## 同梱ライブラリとライセンス

このアプリケーションはGNU LGPL v3の条件で利用できるQt、PySide6、Shiboken6を使用しています。onedirでは `_internal/licenses/`、onefileでは起動時に内部で展開する `licenses/` に通知とライセンス本文があります。ローカル候補では、この通知をEXEを起動せずに読めるよう別添します。

| 同梱するもの | ライセンスと著作権表示 |
| --- | --- |
| Qt、PySide6、Shiboken6 | The Qt Company Ltd.とコントリビューターの著作物を含みます。`licenses/qt/` にGNU LGPL v3と同ライセンスが参照するGNU GPL v3の本文があります。Qtモジュールとプラグインの第三者コードには、それぞれのライセンスと著作権表示が適用されます。 [Qt for Python 6.11のライセンス](https://doc.qt.io/qtforpython-6.11/licenses.html) |
| CPythonと標準ライブラリ | Python Software Foundationと各権利者の著作物です。`licenses/python/LICENSE.txt` に使用したPython配布物のライセンス本文と著作権表示があります。 [Pythonのライセンス](https://docs.python.org/3/license.html) |
| OpenSSL | OpenSSL Projectと各コントリビューターの著作物を含みます。`licenses/openssl/LICENSE.txt` にApache License 2.0の本文があります。 [OpenSSLのライセンス](https://openssl-library.org/source/license/) |
| Windows向けソフトウェア描画 | `opengl32sw.dll` はQtのWindows配布物に含まれるMesa llvmpipeです。このDLLと組み込まれた第三者コードの正確な版および帰属本文は確認中です。 [QtのMesa llvmpipe帰属情報](https://doc.qt.io/qt-6.11/qt-attribution-llvmpipe.html) |
| PyInstallerの起動部分 | PyInstallerのライセンスにある、生成した実行ファイルを配布する場合の例外が適用されます。 [PyInstallerのライセンス](https://pyinstaller.org/en/v6.21.0/license.html) |
| Microsoft Visual C++ランタイム | Microsoft Corporationの著作物です。対象DLLの版と収集元は候補の同梱物一覧で確認できます。配布には該当するMicrosoftのライセンス条項が適用されます。 [Microsoftの再配布ガイド](https://learn.microsoft.com/ja-jp/cpp/windows/redistributing-visual-cpp-files) |

## ソースの参照とQtの交換

v2.3.0のWindowsローカル候補はQt・PySide6・Shiboken6 6.11.1と、AstralのWindows x64向けCPython 3.11.14（ビルド20251202）を使用します。別の環境でビルドした場合は、同梱物一覧で実際の版を確認してください。Qtのコンポーネントごとの著作権表示は、上流の公開ソースにある `qt_attribution.json` と、そこに記載されたライセンス本文を参照してください。 [Qt 6.11.1ソース](https://download.qt.io/archive/qt/6.11/6.11.1/submodules/) · [PySide6・Shiboken6 6.11.1ソース](https://download.qt.io/official_releases/QtForPython/pyside6/PySide6-6.11.1-src/) · [Astral Python 20251202](https://github.com/astral-sh/python-build-standalone/releases/tag/20251202)

利用者は適用されるライセンスに従い、ライブラリのソースを改変し、動作互換のライブラリへ交換できます。ライブラリの改変をデバッグするために必要な範囲でのリバースエンジニアリングも認められます。アプリが動作中の場合は終了し、配布フォルダーのコピーで作業してください。 [GNU LGPL v3 第4節](https://www.gnu.org/licenses/lgpl-3.0.html)

1. **onedir。** ZIPを展開し、`_internal/PySide6/` と `_internal/shiboken6/` にある対象のDLL、PYDまたはプラグインを互換ビルドに交換します。アーキテクチャ、QtとバインディングのABI、プラグインの相対パスを揃えてからEXEを起動します。
2. **onefile。** 同梱ライブラリを使用するため、DLLをEXEと同じフォルダーに置いても交換できません。同じコミットのアプリのソースと `uv.lock` を用意して、Windows x64の隔離環境で `uv sync --frozen --extra dev --extra build --python 3.11.14` を実行します。互換Qtをソースからビルドし、そのQtを使って対応するPySide6とShiboken6のwheelを作ります。作成した互換wheel一式を隔離環境の同じ版のパッケージと交換します。PowerShellで `$rebuildPython = (Resolve-Path .\.venv\Scripts\python.exe).Path` を設定し、`.\build.ps1 -Mode onefile -PythonPath $rebuildPython` で試験と再構成を行います。再構成したEXEを起動し、展開されたライブラリのハッシュが交換後のwheelと一致することを確認します。 [QtのWindowsビルド手順](https://doc.qt.io/qt-6.11/windows-building.html) · [Qt for PythonのWindowsビルド手順](https://doc.qt.io/qtforpython-6.11/building_from_source/windows.html)

この候補はローカルの開発者検証用です。正式配布時の対応ソースと再構成資材の提供先は未確定です。公式ソースの案内と、実バイナリに対応するソース・構成・パッチ一式の確認はそれぞれ必要です。ボイス選択を含む同機能のonefile再構成については、ゲーム由来データの利用条件も確認中です。
