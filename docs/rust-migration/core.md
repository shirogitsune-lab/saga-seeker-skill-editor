# Rust 移行 R0：core 候補調査

2026-12-16 時点の公開一次資料と、現行 Python 実装、公開テスト、公開リポジトリ `saga-seeker-html2md` を突き合わせた調査記録である。依存を確定する ADR ではない。R1 では版を `Cargo.lock` に固定し、同じ lockfile に対して `cargo tree`、ライセンス、SBOM、`cargo audit`/`cargo deny` を実行する。

## 結論

- core は GUI、DOM の再シリアライズ、Windows FFI に依存しない。`#![forbid(unsafe_code)]` を原則とし、入力 HTML のバイト列と局所パッチ範囲を所有する。`html5ever` は診断・読み取り・Markdown 出力の補助に限定し、保存経路の HTML writer には使わない。
- JSON、エラー、ログ、同じディレクトリの一時ファイルにはそれぞれ `serde`/`serde_json`、`thiserror`、`tracing`、`tempfile` を候補とする。既定機能を必要以上に広げない。
- Markdown は既存の AI Markdown v2 を core の契約とし、`pulldown-cmark` は入力イベント解析・検査に限定する。canonical output は小さい自前 renderer とする。`Options::all()` と wikilink は使わない。
- `image` は既定の全 codec を有効にせず、必要な形式だけを明示する。展開前に現行のサイズ・画素・メモリ上限を判定し、AVIF の native backend は core に持ち込まない。
- `chrono` と `kuchiki` は新規の製品依存にしない。前者は全バージョンが unmaintained、後者は RustSec の unmaintained 警告がある。既存 converter は比較用・一方向の変換実験に留める。
- Windows 保存は `write_all` → `sync_all` → 再読込検証 → 原本・宛先のハンドルによる同一性再確認 → 同一ボリューム内の置換、という platform 層の操作にする。既存宛先は `ReplaceFileW` を第一候補とし、copy-delete のフォールバックは行わない。失敗時は draft を保持する。

## 調査方法と基準

版、MSRV、feature、ライセンスは crates.io の各 crate ページおよび公開 Cargo metadata を 2026-12-16 に確認した。脆弱性は [RustSec Advisory Database](https://rustsec.org/advisories/) の個別 advisory と照合した。Rust stable は [Rust Forge](https://forge.rust-lang.org/index.html) の 1.100.1 を基準にした。「advisory が見つからない」は安全性の保証ではなく、採用する lockfile の監査結果が最終判断になる。

製品要件の基準は `AGENTS.md`、[CONTEXT.md](../../CONTEXT.md)、[HANDOFF](../HANDOFF.md)、[ADR](../adr/)、公開テスト、[移行案](plan.md) である。原本をバイトとして扱うこと、未知の JSON フィールドや HTML 属性を含む未編集区間をバイト単位で保持すること、配列順と直接の子 `li` を対応させること、保存失敗でも編集状態を保持することは、crate の便利な API より優先する。

## 候補の比較

「採用」は R1 の薄い試作に入れてよいという意味であり、本番採用の承認ではない。MSRV は crate の `rust-version` を優先し、推移的な依存がさらに高い場合は lockfile で再確認する。

| 用途 | 2026-12-16 の latest | MSRV | ライセンス | feature・native dependency の注意 | R0 の扱い |
|---|---:|---:|---|---|---|
| JSON data model | [`serde` 1.0.230](https://crates.io/crates/serde) | 1.71 | MIT OR Apache-2.0 | `std` が既定、`derive` は任意。native code なし。 | 採用候補。必要な feature のみ。 |
| JSON parser/serializer | [`serde_json` 1.0.157](https://crates.io/crates/serde_json) | 1.71 | MIT OR Apache-2.0 | `preserve_order`、`raw_value`、`unbounded_depth` は任意。通常の `Value`/型付き serde を使い、深さ・サイズ上限を設ける。 | 採用候補。`unbounded_depth` は禁止。`RawValue` は理由と検証なしに使わない。 |
| HTML tokenizer/tree | [`html5ever` 0.40.1](https://crates.io/crates/html5ever) | 1.85 | MIT OR Apache-2.0 | `markup5ever`、`log`、`memchr`。native code なし。DOM 全体を serialize すると空白・未知属性・改行を失う。 | 読み取り・診断・比較出力だけ。保存 writer には使わない。 |
| Markdown events | [`pulldown-cmark` 0.13.6](https://crates.io/crates/pulldown-cmark) | 1.71.1 | MIT | 既定は `getopts`/`html`。`default-features = false` も可能。wikilink と `Options::all()` は入力面を広げる。 | 採用候補。v2 の strict parser と自前 renderer の補助に限定。 |
| Image decode/encode | [`image` 0.25.10](https://crates.io/crates/image) | 1.88 | MIT OR Apache-2.0 | 既定で Rayon と多数の codec（AVIF、TIFF、EXR など）。native `dav1d` を選ぶ AVIF feature がある。 | `default-features = false` と必要な `png`/`jpeg`/`webp` のみを R1 で検証。上限判定後に decode。 |
| Base64 | [`base64` 0.23.1](https://crates.io/crates/base64) | 1.71 | MIT OR Apache-2.0 | 既定に `simd-unsafe` が含まれる。 | `default-features = false, features = ["alloc"]` を優先。既存の未編集文字列は再符号化しない。 |
| CSV | [`csv` 1.4.0](https://crates.io/crates/csv) | 1.73 | Unlicense OR MIT | native code なし。catalog が JSON で足りるなら追加しない。 | 必要性を確認してから dev/tool 側だけで検討。 |
| File dialog | [`rfd` 0.18.0](https://crates.io/crates/rfd) | 1.92 | MIT | Linux の既定 feature は portal/Wayland/GTK 系。Windows は `windows-sys` の target dependency。 | GUI/platform の target-specific dependency。core には入れない。 |
| Windows API | [`windows` 0.101.0](https://crates.io/crates/windows) | 1.85 | MIT OR Apache-2.0 | API feature が非常に多い。OS API への FFI は platform 層に隔離し、必要な `Win32_*` feature だけ有効化。 | 採用候補。ただし薄い wrapper と障害テストを必須にする。 |
| Error | [`thiserror` 2.0.21](https://crates.io/crates/thiserror) | 1.77 | MIT OR Apache-2.0 | proc-macro の `thiserror-impl`。実行時 native code なし。 | core の公開 `Result` 用に採用候補。内部原因と利用者向け診断を分ける。 |
| Logging | [`tracing` 0.1.45](https://crates.io/crates/tracing) | 1.71 | MIT | `attributes` 等は任意。`tracing-core` のみで足りるか確認する。 | 採用候補。本文、原本パス、画像データを event に入れない。 |
| Temporary file | [`tempfile` 3.27.0](https://crates.io/crates/tempfile) | 1.63 | MIT OR Apache-2.0 | Windows は `windows-sys`、Unix は `rustix`。同一 directory の builder を使う。 | platform writer の補助に採用候補。置換・sync semantics は自前で検証。 |
| UUID | [`uuid` 1.29.3](https://crates.io/crates/uuid) | 1.89 | Apache-2.0 OR MIT | version/rng feature は任意。`getrandom` を引く可能性がある。 | 既存 ID 保存には不要。新規値を発行する層だけで検討。 |
| Time | [`time` 0.3.55](https://crates.io/crates/time) | 1.88 | MIT OR Apache-2.0 | local offset/formatting/parsing は feature。UTC または `SystemTime` で足りるか先に確認。 | 採用候補だが、表示だけなら std、永続化は仕様を先に固定。 |
| Time (rejected) | [`chrono` 0.4.46](https://crates.io/crates/chrono) | 1.62 | MIT OR Apache-2.0 | clock が追加依存を持つ。 | [RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) が全バージョンを unmaintained としているため新規採用しない。 |
| Property tests | [`proptest` 1.12.0](https://crates.io/crates/proptest) | 1.88 | MIT OR Apache-2.0 | rand、regex、tempfile 等を含む。製品依存ではない。 | dev-dependency 限定。バイト不変性・範囲重複・深さを生成する。 |
| Benchmark | [`criterion` 0.8.2](https://crates.io/crates/criterion) | 1.86 | Apache-2.0 OR MIT | Rayon、plotters など。製品依存ではない。 | bench/dev 限定。GUI の体感値を代用しない。 |

Rust 1.100.1 は上表と [`html-to-markdown-rs` 4.1.0](https://crates.io/crates/html-to-markdown-rs) の MSRV 1.99 を満たす。既存変換器が固定しているのは MSRV 1.85 の3.5.7である。新しい版に替えても、未編集バイトの保持と AI Markdown v2 の出力契約は別に検証が必要となる。

### advisory と feature の境界

採用版が古い advisory の修正版であっても、危険な feature と入力制限は別に扱う。

- `serde_json` 1.0.157 は `RawValue` の検証・stack exhaustion に関する [RUSTSEC-2026-0649](https://rustsec.org/advisories/RUSTSEC-2026-0649.html)、[RUSTSEC-2026-0650](https://rustsec.org/advisories/RUSTSEC-2026-0650.html)、bool map key の [RUSTSEC-2026-0659](https://rustsec.org/advisories/RUSTSEC-2026-0659.html) の修正版である。未信頼入力の深さ・サイズを先に制限し、`unbounded_depth` は有効にしない。
- `pulldown-cmark` 0.13.6 は wikilink と `Options::all()` に関する [RUSTSEC-2026-0414](https://rustsec.org/advisories/RUSTSEC-2026-0414.html) と [RUSTSEC-2026-0433](https://rustsec.org/advisories/RUSTSEC-2026-0433.html) の修正版だが、v2 では該当機能を有効にしない。
- `image`、`base64`、`windows`、`tracing`、`time` の最新版は過去の advisory（例：[image](https://rustsec.org/advisories/RUSTSEC-2020-0073.html)、[base64](https://rustsec.org/advisories/RUSTSEC-2017-0004.html)、[windows](https://rustsec.org/advisories/RUSTSEC-2022-0008.html)、[tracing](https://rustsec.org/advisories/RUSTSEC-2023-0078.html)、[time](https://rustsec.org/advisories/RUSTSEC-2026-0009.html)）より新しい。しかし、解決された推移的依存を監査し、修正版を lock するまでは「脆弱性なし」とは記録しない。
- `kuchiki` 0.8.1 には [RUSTSEC-2023-0019](https://rustsec.org/advisories/RUSTSEC-2023-0019.html) があり、unmaintained である。既存 converter を製品 core にコピーしない理由の一つである。

### license と native dependency

`MIT OR Apache-2.0` は notice の選択肢を明示し、`Unlicense OR MIT`（`csv`）は配布時の表記を別途確認する。`Cargo.lock` の全推移的依存に license/source allowlist を適用し、dual-license を都合よく一方だけに丸めない。`image` の codec、`rfd` の OS backend、`windows` の generated bindings、`tempfile` の OS bindings は feature と target を分け、R1 で clean Windows build のリンク対象を記録する。C/C++ toolchain、pkg-config、外部 DLL、実行時 download を要求する経路は core の採用条件から外す。

## 既存 `saga-seeker-html2md` の互換性

調査対象は公開リポジトリ [`shirogitsune-lab/saga-seeker-html2md`](https://github.com/shirogitsune-lab/saga-seeker-html2md) の v1.2.0（commit `4bda9b26fd9834b935770d506ab7fa6e546932e4`）である。MIT 表記で、直接依存は `encoding_rs`、`html-to-markdown-rs`、`kuchiki`、`serde_json`。README、source、Cargo.lock、sample output を確認した。

### そのまま再利用できない理由

1. 入力を UTF-8 または Shift_JIS から `String` に decode し、`kuchiki` で全 DOM を作り、全体を再シリアライズする。未知の JSON キー、属性、空白、改行、escape 表記を byte-for-byte に保持する現行要件と両立しない。
2. `main.rs` は `fs::write` で output に直接書く。same-directory temporary file、sync、reload validation、原本 identity 再確認、atomic replacement、失敗時 draft 保持を実装していない。
3. 出力例は markerless legacy Markdown である。名前、詳細、6能力、スキルは取り出せるが、AI Markdown v2 の先頭 marker、`## キャラクター名`、性格キーワード、思い出 notice/structured memory、text block marker はない。現行 parser は legacy を明示同意なしには受け付けず、v2 canonical output とも異なる。
4. converter の `html5ever` は `kuchiki` 側 0.25 系を引き込み、`kuchiki` 自体も unmaintained advisory の対象である。`html-to-markdown-rs` 4.1.0 へ上げても、DOM 全体の再シリアライズと出力契約の差は解決しない。

既存変換器の利用範囲は同一の合成入力に対する変換結果の比較とする。旧形式の読込とv2への変換は、後続工程で明示同意、入力上限、出力形式を現行版のテストと照合する。既存HTMLの編集・保存には変換器を組み込まない。

## core の境界と Rust API 方針

```text
GUI ──操作・表示──> application(Session) ──intent/diagnostic──> core
                                      └── file selection/save ──> platform(Windows)
```

- **core**: byte input、JSON span、HTML locator、position correspondence、編集案の検証、局所 patch の byte output、Markdown v2 の純粋な parse/render。Qt、`rfd`、`windows`、file path の OS mutation を参照しない。
- **application**: sheet 単位の Session、原本 identity、基準状態、差分、処理中 generation、最後の保存成功先、確認が必要な操作を所有する。GUI は HTML を解釈せず、core の `Result` と診断を表示する。
- **platform**: file dialog、Windows handle/file ID、same-directory temp、`ReplaceFileW`、OS error の利用者向け分類を担当する。unsafe/FFI は小さな wrapper に閉じ込め、owner、lifetime、share mode、failure cleanup、代替案、再現テストを書く。

core のデータ型は、少なくとも `ByteSpan`（checked add と overlap 検査）、`SourceBytes`、`DocumentAnalysis`、`EditIntent`、`PatchPlan`、`Diagnostic`、`Capability`（全体 read-only／区画 read-only／編集可能）を分ける。未確認の修復や protected default-skill の置換を parse 成功として表現しない。`serde_json` の Value 全体を serialize して出力する API は設けず、JSON token/object と対応する direct-child `li` の範囲だけを renderer に渡す。

`panic`、整数 overflow、深い nesting、巨大画像、NUL/invalid UTF-8、path traversal、symlink/junction/hardlink、generation の取り違え、lock 待ち、GUI thread blocking を failure case とする。画像の解像度・encoded size・推定 memory は decode 前に判定し、外部 URL と SVG は現行仕様どおり拒否する。処理数、深さ、時間、メモリの上限を application と core の境界で明示する。

## Windows 保存の設計と制限

### 提案する順序

1. 原本を開いた時点の解決済み path、volume/file identity、size、mtime 等を基準状態に保存する。原本へ書かず、保存先の選択が原本または判定不能なら中止する。
2. 保存先と同じ directory に排他的な一時ファイルを `create_new`/`tempfile::Builder::tempfile_in` で作る。別 volume へ移してから rename する経路は拒否する。
3. `core` が生成した bytes を `write_all` し、Rust の [`File::sync_all`](https://doc.rust-lang.org/std/fs/struct.File.html) を呼ぶ。Rust の `flush` は OS の永続化を意味しないため、`sync_all`/Windows の `FlushFileBuffers` と混同しない。
4. 一時ファイルを close して同じ bytes を再読込し、core で構文・意味・未編集区間を検証する。失敗したら宛先を触らず draft を保持し、一時ファイルだけを掃除する。
5. 置換直前に原本と既存宛先を再取得し、file ID、volume、reparse/link 状態、share mode、サイズを確認する。path の再解決だけでは hardlink、junction、親 directory の差し替えを検出しきれないため、Windows handle を使う platform test を用意する。
6. 既存宛先は Microsoft の [`ReplaceFileW`](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew) を第一候補にする。新規宛先は同じ volume の rename/create-new を、競合時に上書きしない形で実装する。`MoveFileExW` を使う場合も [`MOVEFILE_REPLACE_EXISTING`](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexa) と同一 volume の条件を明示する。
7. 置換後に宛先を再開して reload validation を行い、成功したときだけ Session の基準状態と last-success destination を更新する。失敗時は in-memory draft を保持し、自動 retry や削除後コピーへ進まない。

Microsoft は `ReplaceFile` について、置換対象・replacement・backup が同一 volume にあること、開いたままの宛先の share mode が rename/delete を許す必要があることを記載している。[`CreateFileW` の share mode](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew) により、他プロセスが `FILE_SHARE_DELETE` なしで開いていると `ERROR_SHARING_VIOLATION` になり得る。`MoveFileEx` の cross-volume copy/delete fallback は ACL と atomicity を変えるため採用しない。[Rust の `rename`](https://doc.rust-lang.org/std/fs/fn.rename.html) は Windows で OS API の差異を受けるので、既存宛先の metadata/ACL を守る要件は platform test で `ReplaceFileW` と比較する。

atomic name replacement と power-loss durability は別の性質である。`sync_all` 後でも、network share、FAT、ウイルス対策ソフト、filesystem/OS の仕様によって保証範囲が変わる。R1/R3 ではローカル NTFS の Windows 10/11 を実測し、lock、ACL、read-only、容量不足、親 directory 差し替え、置換後 reload 失敗、電源断を模擬できる範囲を記録する。未検証経路に「完全 atomic」「電源断でも必ず復旧」といった保証文を書かない。

## R1 の検証項目と保留

- `serde_json` の通常型で、`<`、`>`、`&`、`</script>`、引用符、絵文字、結合文字、巨大 depth を含む JSON span と script-safe escaping の byte round trip を作る。未知 field・attribute・改行・空白は untouched segment として比較する。
- `html5ever`/converter の whole-document output と、現行 byte patcher の output を同じ synthetic sheet で差分比較する。全体 serialize が一致しても保存経路への採用根拠にはしない。
- `pulldown-cmark` は v2 marker、unknown section、閉じ忘れ、疑似 marker、legacy consent、8 MiB/NUL 制限を property test する。Markdown renderer の出力は現行 `tests/test_markdown_interchange.py` と一致させる。
- `image` は PNG/JPEG/WebP の各 feature だけで clean Windows build し、decode 前の encoded-size/edge/pixel/memory checks、native toolchain 不在での再現性、ライセンス notice を記録する。
- writer は same-directory temp、`sync_all`、reload、original identity recheck、ReplaceFileW/rename、失敗後 draft 保持を fault injection する。原本前後の SHA-256 と未編集 byte segment は必ず比較する。
- `cargo tree -e features`, `cargo metadata --locked`, license/SBOM、`cargo audit`, `cargo deny check` を同じ lockfile と clean checkout で実行する。R0 の latest 確認だけで「再現可能」とはしない。

未解決なのは、Windows の実機で `ReplaceFileW` が各 ACL/share mode/再解析ポイントに対してどの metadata を保持するか、`image` の必要 codec の最小 feature、v2 Markdown renderer を自前にする範囲である。R1 の synthetic fixture と実機記録の後に ADR 化する。R0 では既存 ADR と Python の安全境界を変更しない。
