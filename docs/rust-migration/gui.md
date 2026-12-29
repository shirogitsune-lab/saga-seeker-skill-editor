# Rust 移行 R0：GUI 候補比較

**2026-12-23　GPUI Kitを正式採用し、他候補との比較を終了した。** [ADR 0015](../adr/0015-v3-gpui-agpl.md)と[改訂計画](r1b-plan.md#revision)を優先する。以下は当時の記録であり、旧条件は適用しない。

この文書はR0当時の調査記録。2026-12-20以降は[現行の判断基準](decision.md)を優先し、以下のNarrator関連の記述は参考情報として扱う。

調査日：2026-12-16（JST）。R0 は採用決定ではなく、R1 の実機試験へ渡す判断資料である。対象は `experiments/gpui`、`experiments/iced`、`experiments/egui`、`experiments/slint` の独立 Cargo プロジェクトと、それぞれの `Cargo.lock` である。資料作成ではビルド・インストール・実機試験も追加実施していない。

## 読み方と証拠の範囲

要件は「Windows 10/11、長い日本語入力、編集履歴、複数窓とフォーカス、プロフィール状態共有、Windows のネイティブファイルダイアログ、画像表示・拡大・切抜き、キーボード操作、100/150/200% DPI、ライト/ダーク/ハイコントラスト、Narrator 等の支援技術、再配布可能なライセンス」である（[移行計画](plan.md)）。

表の区分は次の通り。**確認**はロックまたは公式資料・実装で確認できる事実、**公式**は公式 API/資料があるが本アプリで未確認、**制約**は今回の選択または公式資料から判明した不足、**推定**は工数・設計上の見積り、**未検証**は実機・配布環境で再現試験が必要な項目である。最小ウィンドウが起動することは、要件を満たすこととは別に扱う。

## 1. ロック済み実験の基線

| 候補（直接依存） | 実験で固定した feature | lock の package レコード数 | 選択された描画・窓・支援技術 | 直接依存のライセンス |
|---|---|---:|---|---|
| GPUI Kit 1.0.0 | `gpui-pre`, `component`（default features 無効） | 737 | GPUI 0.3.0、Win32/DirectWrite、D3D11、AccessKit Windows | Apache-2.0（実験パッケージ自体は MIT） |
| iced 0.14.0 | `tiny-skia`, `thread-pool`（default features 無効） | 231 | winit、tiny-skia、softbuffer、CPU 描画。AccessKit レコードなし | MIT |
| eframe 0.38.0 | `default_fonts`, `glow`, `accesskit`（default features 無効） | 317 | egui/winit、glutin/WGL、OpenGL (`glow`)、AccessKit | MIT OR Apache-2.0 |
| Slint 1.19.1 | `std`, `backend-winit`, `renderer-software`, `compat-1-2`, `accessibility` | 534 | winit、software renderer、softbuffer、AccessKit | GPL-3.0-only OR Slint Royalty-free 2.0 OR Slint Software 3.0 |

lock のレコード数は依存名の一意数や最終 EXE の DLL 数ではない。Slint の lock には選択 feature から直接は使わない Skia 系や glutin 系のレコードもあるため、最終ターゲットへの取り込みはビルド時に再確認する。公開版の基準は [gpui-kit 1.0.0](https://crates.io/crates/gpui-kit/1.0.0)、[iced 0.14.0](https://crates.io/crates/iced/0.14.0)、[eframe 0.38.0](https://crates.io/crates/eframe/0.38.0)、[slint 1.19.1](https://crates.io/crates/slint/1.19.1) とした。

## 2. 必須要件マトリクス

| 要件 | GPUI Kit | iced | egui/eframe | Slint |
|---|---|---|---|---|
| Windows 10/11 | **公式** Win32/D3D11/SDK。Windows 11で起動済み。10は未検証 | **確認** winit。Windows 11で起動済み。10は未検証 | **確認** eframe/winit。Windows 11で起動済み。10は未検証 | **公式** Winit は Windows 対応。Windows 11で起動済み。10は未検証 |
| 日本語 IME（長文、未確定・候補・再変換・確定） | **未検証** 入力 API はあるが候補位置・再変換の確認なし | **公式** 0.14 で IME 対応。CJK の境界例は未検証 | **公式** IME 出力・TextEdit の IME 所有 API。日本語実機は未検証 | **未検証** TextInput はあるが日本語 preedit/候補は未確認 |
| 選択、カーソル、コピー/貼付、Undo/Redo | **公式/未検証** Kit の入力部品はある。全履歴と境界例は未検証 | **公式/未検証** widget の選択・貼付 API。Undo/Redo と日本語境界は未検証 | **公式/未検証** TextEdit。今回の構成ではclipboardを有効化していない。履歴と貼付はR1で検証 | **公式/未検証** TextInput の選択・カーソル。アプリ履歴は未検証 |
| 複数窓、フォーカス、同一プロフィール状態の共有 | **公式** 窓・focus API。共有 Session はアプリ実装 **推定** | **公式** `window::open` と focus/event。共有 Session は **推定** | **公式** eframe の native viewport。共有 Session は **推定** | **公式** Window API。共有 Session は **推定** |
| Windows ネイティブファイルダイアログ | **未検証** platform/bridge の採用方法を R1 で確認 | **制約** iced 本体の組込みではなく別 bridge（例 `rfd`）が必要 | **制約** eframe README も `rfd` 等の companion を示す | **未検証** `Dialog` はアプリ内 UI。OS picker bridge が必要 |
| 画像表示、ズーム、切抜き | **公式/推定** image 要素はある。操作付き切抜きは **推定** | **公式/推定** image widget。ズーム・切抜きは **推定** | **公式/推定** texture/image。切抜き UI は **推定** | **公式/推定** Image 要素。切抜き UI は **推定** |
| キーボードのみ、ショートカット | **公式/未検証** action/key binding。全画面 Tab 順は未検証 | **公式/未検証** keyboard event。全画面 Tab 順は未検証 | **公式/未検証** egui input/shortcut。全画面 Tab 順は未検証 | **公式/未検証** FocusScope/KeyBinding。全画面 Tab 順は未検証 |
| 100/150/200% DPI、モニター移動 | **公式/未検証** Windows scale API の経路はある。3段階は未検証 | **公式/未検証** `Rescaled` event。3段階・移動は未検証 | **公式/未検証** viewport scale。3段階・移動は未検証 | **公式/未検証** winit scale。3段階・移動は未検証 |
| ライト/ダーク | **公式/未検証** Kit のテーマ API。実画面の切替は未検証 | **公式/未検証** theme/palette。実画面の切替は未検証 | **公式/未検証** egui visuals の明暗。実画面の切替は未検証 | **公式** Fluent/Material 等と Palette の light/dark |
| Windows ハイコントラスト | **未検証** 明示的な対応根拠なし | **未検証** 明示的な対応根拠なし | **未検証** 明示的な対応根拠なし | **未検証** Palette の dark/light と同一ではない |
| AccessKit、Narrator、役割・名前・フォーカス | **公式** AccessKit で OS に公開。Narrator の読み上げは未検証 | **制約** この lock に AccessKit がなく、公式 issue でも未解決領域 | **公式** `accesskit` feature と AccessKit Windows。Narrator は未検証 | **公式** `accessibility` が AccessKit を選択。Narrator は未検証 |

プロフィール編集を二つの窓で同期すること、HTML の解釈・診断・保存を core に残すことは、候補ライブラリの機能ではなく `GUI → application → core` の設計責務である。したがって上表で「共有」はどの候補も **推定** とし、R1 で同一 Session を編集する実装を比較する。

## 3. ネイティブ依存と単一 EXE のリスク

| 候補 | 選択 stack と利点 | 配布時の主なリスク（事実と未検証を分離） |
|---|---|---|
| GPUI | Win32、DirectWrite、D3D11。GPU を使った描画 | 公式 Windows 文書は MSVC C++ Build Tools/Windows SDK を要求し、release では SDK の `fxc.exe` で shader を扱う。GPUI docs は D3D11 GPU/driver を前提とする。既存 `delivery.md` の開発 EXE 調査では `VCRUNTIME140.dll`、`D3D11`、`DXGI`、`icuuc` が記録済み。静的 CRT、遅延ロード、クリーン Windows 10/11 は **未検証**。 |
| iced | `tiny-skia` + `softbuffer` の CPU 描画を実験で選択。GPU 依存を減らせる | winit/Windows と VC runtime のクリーン環境、追加 picker bridge の同梱は **未検証**。iced の default renderer（wgpu）とは異なる構成なので、別構成の資料を流用しない。 |
| egui/eframe | `glow` + glutin/WGL。AccessKit を選択。clipboard は無効 | OpenGL driver/runtime が必要。既存 `delivery.md` の開発 EXE 調査では `VCRUNTIME140.dll` と `OpenGL32` が記録済み。GPU/driver の有無、CRT、クリーン環境、`rfd` 同梱は **未検証**。 |
| Slint | software renderer + softbuffer。Slint の公式 Winit 文書は Windows 対応で、software は GPU を要求しない | GPU 要件は下げられるが CPU 負荷・実機性能は **未検証**。lock に optional レンダラー等が残るため最終 DLL は **未検証**。VC runtime、クリーン環境、picker bridge、単一 EXE は **未検証**。 |

標準配布目標は `SagaSeekerSkillEditor.exe` 一つだが、上表の lock と開発用 `dumpbin /dependents` はそれを保証しない。既存記録では全候補に `VCRUNTIME140.dll` があり、直接 import だけでは delay-load と実行時探索を判定できない。R1 では通常/対象限定 `crt-static` の release を別条件で比較し、ロードされた DLL、CRT の再配布条件、GPU/driver、未同梱データをクリーンな Windows 10/11 で確認する（[Microsoft DLL 再配布資料](https://learn.microsoft.com/en-us/cpp/windows/determining-which-dlls-to-redistribute)、[Rust linkage](https://doc.rust-lang.org/reference/linkage.html)）。

## 4. ライセンスと供給網

- 実験パッケージのライセンス欄は MIT だが、依存を MIT とみなしてはいけない。GPUI Kit/GPUI は Apache-2.0、iced は MIT、eframe は MIT OR Apache-2.0 である。Slint は GPL-3.0-only、Slint Royalty-free 2.0、Slint Software 3.0 の選択制で、単純な MIT/Apache/BSD 互換ではない（[Slint のライセンス説明](https://github.com/slint-ui/slint/blob/master/README.md?plain=1)、[Royalty-free 条件](https://github.com/slint-ui/slint/blob/master/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md)）。商用配布で AboutSlint/badge 等の条件を受け入れられるか、または商用契約が必要かを R2 前に法務確認する。
- lock は crates.io 固定だが、ロックだけでは全推移依存の SPDX、NOTICE、build script 生成物、フォント、画像、shader の再配布条件を確認できない。[R0の検査結果](supply.md)を基準に、R1では依存変更時に再検査し、未知ライセンス、copyleft、禁止ライセンス、著作権表示を停止条件にする。ゲーム由来のシート、画像、音声カタログの権利は GUI crate のライセンスと別であり、依存に追加してよい根拠にはならない。

**2026-12-29 追記（AUD-101・基点 `1effdda` 独立監査合格）**: 4 候補比較プロジェクト（`experiments/{iced,egui,slint,gpui}` および各 `Cargo.lock`）と比較記録は歴史的選定資料として保管し、削除・移動しない。`.github/workflows/rust-r0.yml` のトリガーは `workflow_dispatch` のみへ限定した（通常の製品開発では継続的な依存更新対象外とし、R0 単独の失敗で製品版を不合格としない）。基点 `1effdda` の独立監査で自動起動なしを確認し合格済み。既定ブランチ（`main`）上に `.github/workflows/rust-r0.yml` は未配置のため、手動起動は引き続き未確認である。

## 5. 工数見積り（未検証の仮置き）

R1 の薄い試作（合成シート 1 枚、プロフィール 1 項目、別名保存、同じ入力で比較）を、Windows 実機・IME・Narrator・3 DPI・3テーマ・画像操作まで含めた場合の**見積り**である。全機能移植の見積りではない。

| 候補 | R1 薄い試作の見積り | 見積りの理由 |
|---|---:|---|
| GPUI Kit | 10–20 人日（高） | 部品は多いが pre-1.0 GPUI、IME/ダイアログ/AccessKit の実装確認、D3D11 と配布検証を要する |
| iced | 10–15 人日（中～高） | MIT で扱いやすく CPU renderer は明快。ただし AccessKit の不足と picker bridge がリスク |
| egui/eframe | 10–15 人日（中） | TextEdit、viewport、AccessKit が揃う一方、immediate-mode の複数窓状態・画像切抜き・picker bridge は実装要 |
| Slint | 8–14 人日（中） | 宣言的 UI と software renderer で部品実装を減らせるが、IME/OS picker/AccessKit と複雑なライセンスを確認要 |

この数字は実測でも公式約束でもない。未確認要件が一つでも代替不能なら、日数を足すのではなく候補を保留する。

## 6. R0時点の検証順案（更新済み）

以下は当初案の記録。現在の順序と候補は[二段階の試験計画](trial.md)に従う。上の薄い試作の概算はR1-Bの参考値とする。

[実機測定](README.md)は開発用ビルドでの起動・終了に限る。

1. GPUI Kit を先行候補として、同じ合成シートで日本語 preedit/候補/再変換、選択・Undo/Redo、二窓の同一 Session、ネイティブ picker、画像ズーム/切抜きを確認する。GPUI の公式 Windows/AccessKit 文書は [Windows](https://gpui.rs/docs/platforms/windows/) と [Accessibility](https://gpui.rs/docs/app/accessibility/) にある。
2. 比較候補は、iced の [IME FAQ](https://book.iced.rs/faq.html)、[window::open](https://docs.rs/iced/latest/iced/window/fn.open.html)、egui の [viewport source](https://docs.rs/crate/egui/0.38.0/source/src/viewport.rs)、Slint の [Winit backend](https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backend_winit/) と [style](https://docs.slint.dev/latest/docs/slint/reference/std-widgets/style/) を根拠に、同じ操作順で再試験する。
3. Windows 10/11 の clean machine、MSVC/CRT、GPU/driver、`dumpbin` と実行時 DLL、100/150/200% DPI、キーボードのみ、Narrator、ライト/ダーク/ハイコントラスト、ライセンス検査を記録する。未所持の環境は未検証のままにする。
4. R0 の結論は採用決定ではない。GPUI は部品と AccessKit の公式根拠がある一方、D3D11/SDK/IME/配布のリスクが高い。egui は AccessKit と native viewport の根拠が強い。iced は直接ライセンスと CPU renderer が明快だが、現行 lock では AccessKit が不足する。Slint は software renderer と宣言的 UI が有利だが、ライセンス選択が R2 の停止条件である。

### 参照日と一次資料

上記の公式ページと crates.io/docs.rs の固定版ページは 2026-12-16 に確認した。バージョン、feature、lock の最終判定は実験ディレクトリの manifest/lock を優先し、公式資料だけでは確認できない実機挙動を「未検証」とした。
