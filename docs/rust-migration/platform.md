# 移行しない場合の比較と Windows の対応範囲

**2026-12-23　v3はMicrosoftのサポート期間内のWindows 11 x64に限定する。Windows 10の環境不足は停止条件から外す。v2.3.0は変更しない。** [ADR 0015](../adr/0015-v3-gpui-agpl.md)と[改訂計画](r1b-plan.md#revision)を優先する。以下は当時の記録であり、旧条件は適用しない。

2026-12-16 時点の机上調査。現行の [Windows 10/11 x64 対応](../../README.md)と[R1 の両 OS での試験計画](plan.md)を維持する。以下は開発者の判断材料であり、対応範囲の変更、候補の採用、追加試作の承認を含まない。

## 配布条件から見た代替案

[配布計画](delivery.md)に従い、ネットワークを切った標準権限の端末にアプリ本体の EXE 一つだけを渡し、開発環境や追加ランタイムを導入せず、起動・編集・別名保存できるかを比べる。単一インストーラーを配布できても、この条件を満たす証拠にはならない。工数は現行機能を維持するための相対評価で、実測値ではない。

| 案 | オフラインと単一 EXE | 再配布条件と追加作業（推定） |
|---|---|---|
| Python / PySide6 継続 | [現行版](../../README.md)は onedir 推奨、onefile も提供。[PyInstaller](https://pyinstaller.org/en/stable/operating-mode.html) は Python と依存物をまとめ、onefile は起動時に一時展開する。利用者の Python 導入は不要。一時領域の制限、起動時間、異常終了後の残存を比較する。 | **小**。既存の Qt Widgets、テスト、ガイド生成を維持できる。[PyInstaller の例外](https://pyinstaller.org/en/stable/license.html)と、[PySide6](https://pypi.org/project/PySide6/)・[Qt](https://doc.qt.io/qt-6/licensing.html) の LGPL/GPL/商用条件は別々に確認する。 |
| Tauri 2 | [Microsoft](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution) は Windows 11 に WebView2 を含めるが、旧 OS には未導入端末もある。[Tauri の Windows 配布](https://v2.tauri.app/distribute/windows-installer/)ではオフラインインストーラーはランタイムを導入し、固定版同梱はランタイム一式を配る。既設を前提にできない環境では条件を満たせない。 | **大**。[Tauri](https://github.com/tauri-apps/tauri) の MIT / Apache-2.0、フロントエンド依存、WebView2 の配布条件・更新責任を分けて確認する。画面を再構築し、Rust との通信権限を絞り、原本 HTML を実行せず表示値だけを渡す設計と検証が要る。 |
| CXX-Qt | [CXX-Qt](https://github.com/KDAB/cxx-qt) は Rust と C++/Qt の橋渡し。通常の [Qt 動的配布](https://doc.qt.io/qt-6/windows-deployment.html)には DLL とプラグインが必要。静的 Qt と必要プラグインの組込み、CRT の解決で単体化できるかは未検証。 | **大**。橋渡し部分は MIT または Apache-2.0。Qt の条件は残る。既存 Python ウィジェットの移植、生成コード、C++ と Rust のビルド、所有権・スレッド境界の検査が増える。 |
| [Rust GUI 4 候補](gui.md) | WebView2・Qt を必要としない構成。既存の開発ビルドは全候補で VCRUNTIME140.dll を参照し、単体配布は未証明。 | **大**。画面とコアの移植に加え、描画・日本語入力・支援技術の検証が必要。直接依存の許諾と R1 工数は [GUI 比較](gui.md) を参照。Slint はライセンス選択を保留。 |

Qt 系で LGPLv3 を選ぶ場合は、対象モジュール、通知、対応ソースの提供方法、利用者が変更したライブラリへの差し替え・再リンク方法を配布形態ごとに審査する（[LGPLv3 第4条](https://spdx.org/licenses/LGPL-3.0-only.html)）。静的リンクや自動展開だけで適合を断定しない。[Qt の対応表](https://doc.qt.io/qt-6/supported-platforms.html)では Windows 10 x64 は 1809 以降、対応最終版は Qt 6.12 の予定。継続案でも Qt 更新時に対象 OS を再評価する。

**提案**　Python 版を比較基準・移行見送り時の維持案とする。Tauri は WebView2 前提を許容する場合、CXX-Qt は Qt を維持する便益が混在ビルドと配布負担を上回る場合に再検討する。R1-A は GPUI Kit と egui に限定する。移行の便益は[同等機能での測定](plan.md)まで未確定。

## OS 提供元のサポートと GUI の動作条件

- [Windows 10 Home/Pro 22H2](https://learn.microsoft.com/en-us/lifecycle/products/windows-10-home-and-pro) の通常サポートは 2025-10-14 に終了。[個人向け ESU](https://support.microsoft.com/en-us/windows/windows-10-consumer-extended-security-updates-esu-program-33e17de9-36b3-43bb-874d-6c53d2e4bf42) の公式案内では登録端末は 2027-10-12 まで、[組織向け ESU](https://learn.microsoft.com/en-us/windows/whats-new/extended-security-updates) は最長3年のセキュリティ更新を受けられる。[Enterprise LTSC 2021](https://learn.microsoft.com/en-us/lifecycle/products/windows-10-enterprise-ltsc-2021) は別日程。一般端末の契約・更新状況は推定しない。
- [Windows 11 の版別期限](https://learn.microsoft.com/en-us/windows/release-health/windows11-release-information)では Home/Pro 24H2 は更新終了、25H2 は 2027-10-12 まで。Enterprise/Education は期限が異なる。正式対象はエディションとバージョンを併記し、配布時に再確認する。
- [Rust の x86_64-pc-windows-msvc](https://doc.rust-lang.org/rustc/platform-support.html) は Windows 10 以降。これはツールチェーンの範囲で、GUI・ドライバー・製品の保証範囲は別に判断する。

| [実験で固定した構成](gui.md) | 一次資料から確認できる範囲 | Windows 10/11 で残る確認 |
|---|---|---|
| GPUI Kit 1.0.0 | [GPUI](https://gpui.rs/docs/platforms/windows/) は Win32、DirectWrite、Direct3D 11 を使い、最古の対象 OS での試験を求める。SDK 版から最低 OS は決まらない。 | 実 GPU とドライバーで描画、IME、支援技術を確認。 |
| egui / eframe 0.38.0 | [eframe](https://github.com/emilk/egui) は Windows 対応。実験は glow。 | WGL/OpenGL が使えるか、旧 GPU とリモート環境で初期化と表示を確認。 |
| iced 0.14.0 | [iced](https://github.com/iced-rs/iced) は Windows 対応。実験は tiny-skia。 | CPU 描画で高 DPI 時の応答と焦点の視認性を確認。 |
| Slint 1.19.1 | [Winit バックエンド](https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backend_winit/) は Windows 対応。実験はソフトウェア描画。 | 日本語フォント、IME、拡大率変更、AccessKit を確認。 |

上記資料から4構成すべてに共通する Windows 10 の最低ビルド保証は確認できない。[既存の起動記録](README.md)は Windows 11 開発機での最小窓に限る。Windows 10 は全候補未検証。

## 開発者が決める範囲

| 方針案 | 検証環境と保守負担 | 不合格・未検証時 |
|---|---|---|
| Windows 10/11 とも正式対象 | 例として 10 22H2 とサポート中の 11 x64 のクリーン環境を維持。各 OS の正規利用権、更新経路、IME、実 GPU、ドライバーを確保し、毎回両方で配布・回帰試験を行う。 | 10 固有の障害も修正対象。必須環境がなければ両 OS 合格を宣言できない。 |
| Windows 11 正式、10 は互換性確認のみ | 11 の正式試験を維持。10 は確保できた構成で起動・編集・保存結果と既知の制約を公表し、継続動作は保証しない。 | 10 未確認を明記。10 固有の表示・起動問題は個別判断。原本保護やデータ破損の疑いは OS を問わず出荷判断を止める。 |

**判断案**　10 の維持環境と修正担当を確保できる間は現行範囲を優先する。確保できない場合は互換性確認のみとする案を開発者に提示する。仮想環境は追加ランタイムの有無を切り分ける用途に使い、実機の描画・IME 試験は別に記録する。R1 で版・ビルド、更新状態、GPU、ドライバー、DPI、テーマ、検証時間と未確認事項を残す。R2 で対象版、障害対応範囲、再評価時期を開発者が承認するまで、試験の省略や利用者向け表記の変更を行わない。
