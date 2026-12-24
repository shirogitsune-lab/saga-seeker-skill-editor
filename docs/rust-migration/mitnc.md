# v3向けの権利確認と配布検査案

**2026-12-23 不採用。[ADR 0015](../adr/0015-v3-gpui-agpl.md)と[現行の権利台帳](agpl.md)を参照する。以下の文案、検査例、除外条項、配布条件はすべて履歴。**

2026-12-20。**準備資料。現在のMIT、パッケージ表示、公開履歴を変更しない。** 開始時点の比較、原文の固定リンク、§2の範囲と開発ツールへの引き継ぎは[ADR 0014案](../adr/0014-propose-mitnc-for-new-v3-work.md)を参照。

## 権利の棚卸し

e25bedc までの git shortlog -sn は96コミットで著者名1件。コミット本文に Co-authored-by は見当たらない。これは権利帰属の証明にはならない。初期の 39162c3 からの[本体表示](../../LICENSE)は Copyright (c) 2026 shirogitsune-lab。v2.3.0 から基準まで src、tests、LICENSE、pyproject.toml に差分はない。比較用4件の Cargo.toml はMIT。src、tests、experiments の追跡対象から別の権利者を確定する個別ヘッダーは確認できなかった。

| 対象 | 記録と扱いの案 |
|---|---|
| v2.3.0以前のPython版と公開済みRust | [MIT](https://opensource.org/license/mit)の表示と許諾文を保つ。比較用 b930023、R1-A f6ee3d6、修正 e19cb2c を含む既公開部分は履歴から再取得できる。タグ、配布済みEXEと過去の試作を変更しない |
| 既存処理・試作からの転用 | 移植元のパスとSHA、取り込んだ範囲、改変差分を記録する。MIT由来の実質的部分に元の表示を残す。混在ファイルは分離できるまで従来条件を維持し、一括で表示を変えない |
| 新しいRust実装・文書・テスト・設定 | 境界以降の新規ファイルをパスと初出SHAで列挙し、作成者・権利者、外部寄稿と転用元、同意の根拠を照合する。権利確認済みの自作部分だけを対象候補とする。今回の案も現行条件で公開する |
| 第三者の寄稿 | 名義の一致だけで判断しない。権利移転や別条件での許諾を示す記録がなければ従来条件を維持、分離、除外のいずれかを選ぶ。条件変更が必要なら同意取得まで保留 |
| ゲーム由来の名称、説明、スキル、性格キーワード、ボイス | [既存の権利表示](../THIRD_PARTY_NOTICES.md)を保ち、対象から除外。ボイスカタログは公開・CIに含めない。カタログなしでも既存値を保持する |
| 画像 | [従来の記録](../HANDOFF.md)でカナリア絵はMIT。既公開の許諾を維持する。背景、アイコン、加工元はファイルごとに出所、改変権と再配布条件を確認する。未確認原画は公開しない |
| キャラクターシート | 利用者の創作に本体の条件を及ぼさない。出力に含む既存の画像・テンプレート・ゲーム素材は元の条件を個別確認する |

### 第三者の条件は独立して維持する

[依存検査](supply.md)に次の確認を加える。下表は候補の直接・主要依存の調査であり、配布版の全件監査は構成確定後に行う。既存条件内で利用する部分は本体の変更に伴う再許諾の対象にしない。変更権や同梱権が確認できなければ除外する。

| 対象 | 確認した条件と残作業 |
|---|---|
| gpui-kit 1.0.0、gpui と gpui_platform_windows 0.3.0 | Apache-2.0。GPUIは Zed Industries, Inc. の表示あり。Kitの個別帰属は配布時に上流原本で照合。ライセンス、既存表示、該当するNOTICEを保ち、改変箇所を示す |
| egui と eframe 0.38.0 | MIT OR Apache-2.0 からMITを採る案。各配布ソースの著作権表示と本文を照合し、作者名を一括推定しない |
| rfd 0.18.0 | MIT。Bartłomiej Maryńczak と Bilal Elmoussaoui の表示を維持する |
| epaint_default_fonts 0.38.0 | コードの選択条件に加えてOFL-1.1とUbuntu-font-1.0。書体別の権利表示と原文、改名条件を照合する。[OSのフォント](https://learn.microsoft.com/en-us/typography/fonts/font-faq)は参照に限り、同梱しない |
| Rust標準ライブラリ、[MSVC CRT](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files)、描画部品 | 実際の版、リンク対象、Microsoftの再配布条件と利用資格、Rustの同梱通知を別途照合する。OSのDLLとGPUドライバーは配布しない。埋め込むシェーダーや生成コードは由来と条件を追跡する |

## README・配布画面の文案（未適用）

> 本ソフトウェアはソースコードを公開しています。対象一覧に示す新規の自作部分には MIT + NO CLAUDE License（MITNC-1.0）を適用します。MITと異なり、Anthropicおよび原文第2条の除外対象には許諾しません。対象外の一般利用者、開発者、研究者、企業は通常利用、改変、商用利用、再配布ができます。コピーや実質的な部分には著作権表示と許諾文、第2条を残し、派生物や再許諾にも第2条を引き継いでください。除外対象への提供には制限があります。従来のMIT部分、第三者の部品、ゲーム素材には各条件が適用されます。対象一覧、英語原文と第三者通知はアプリの「ライセンス」で確認できます。

表示案は `Copyright (c) 2026 shirogitsune-lab`。年と権利者を確定後、原文の著作権行のみ公式READMEに従って置換し、第三者表示を上書きしない。特定団体の除外は[OSI定義第5項](https://opensource.org/osd)に合わないため「ソースコード公開」とする。確認時のGitHub APIでは本リポジトリは MIT、the-shop/mitnc は other / NOASSERTION。[GitHubの自動判定](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/licensing-a-repository)に依存せず、版、対象パスと条件の対応を明記する。変更後の自動認識は未確定。

## 隔離したCargo検査

未追跡の `work/r1a/phase2/` で license-probe.ps1 と extra.ps1 を使用。固定原文のGit blobは `52c7eee9b8e8f71d992f3824ba33809580a2261d`。発効前のため試験には置換前の原文を使った。AIのライセンス調査・隔離試験は概算約7分（GPUビルドと一部並行、中断・執筆・レビュー待ちを除く）。人間の権利確認工数は未計測。

1. Cargo 1.100.1、edition 2024、publish=false の独立した各バイナリに通常依存 itoa 1.0.18、開発用 cfg-if 1.0.5、Unix限定 bitflags 2.13.2 を固定。負例は別のパス依存 third-party-test 1.0.0 を追加。CARGO_NET_OFFLINE=true でロックを生成する。
2. [Cargoの宣言](https://doc.rust-lang.org/cargo/reference/manifest.html#the-license-and-license-file-fields)を表のように切り替え、metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc と package --list --allow-dirty --locked を実行。全4構成で成功。license-file の場合は一覧に LICENSE を確認した。公開・パッケージの完全な検証は行っていない。
3. [既存設定とテンプレート](supply.md)で cargo-deny 0.22.3 の check licenses bans sources、cargo-about 0.9.3 の generate --fail、cargo-cyclonedx 0.5.10 の --format json --spec-version 1.5 --target x86_64-pc-windows-msvc を実行した。数値は終了値。

| 宣言 | deny | about | CycloneDX | SBOM本体欄 |
|---|---:|---:|---:|---|
| MIT | 0 | 0 | 0 | MIT |
| license = "LicenseRef-MITNC-1.0" | 4 | 1 | 0 | 式に識別子を保持 |
| license-file = "../LICENSE" | 4 | 1 | 0 | 名前は Unknown、埋め込み本文は復号後に原文とSHA-256一致 |
| MIT＋未承認の外部識別子 | 4 | 1 | 0 | MIT。外部依存もcomponentsに出力 |

独自識別子はSPDX標準のライセンス名ではなく現行許可外。ファイル指定だけでは検査が許諾を識別できなかった。通常のSBOMのcomponentsは itoa のみ。MITの通知には本体と itoa、開発用 cfg-if が含まれ、Unix限定の bitflags は含まれなかった。通知やSBOMだけで実際のリンク範囲は決められない。

隔離設定で deny の例外を probe-ref@0.0.0 のみに、about の accepted を probe-ref のみに追加した。独自識別子で両者とも終了0だが、about は本文なしと警告し、自作部分を通知から落とした。crate直下に LICENSE を置いても同じ。第三者役に未承認識別子を指定した場合も、自作と同じ LicenseRef-MITNC-1.0 を指定した場合も終了4・1で拒否した。実プロジェクトの検査設定は不変。

## 単一EXEの配布案と追加負担

- 識別子をSBOMで追跡できる LicenseRef 方式を第一案とする。公式READMEの license-file 案は本文を保持できるが、識別と両検査に別の対応が必要。どちらも本体原文を独立して管理する。自作例外の適用前に名前・版・ローカルパス・取得元と対象一覧を照合し、同名の外部crateを拒否する。第三者の許可リストを広げない。
- 承認済み本体原文、旧MIT、生成した第三者通知と不足分を別々に用意する。Cargo外の資材も版・出所・権利者・ファイルハッシュ・通知先で台帳化する。ビルド時に include_str! 等で全文を収録し、メニューからオフラインで選択・検索・コピーできるようにする。外部サイトを必須にしない。
- 更新時にlock、feature、対象OS、ビルド記録、PE、実際の同梱物と台帳を突き合わせる。原文との差分、警告、通知漏れ、未知の配布物や例外範囲の拡大があれば配布保留。R6でEXEだけを隔離環境に置き、ネットワーク不要で各全文の先頭・末尾、コピー結果と原文ハッシュ、キーボードでの操作と焦点の視認性を確認する。
- MITの現状でも第三者の棚卸しは必要。移行で初回に境界・権利台帳と全文照合の整備、以後は寄稿ごとの同意確認、依存更新ごとの例外・負例確認、配布ごとの二系統の表示確認が増える。ライセンス管理の簡素化には逆行する。実測工数がないため、初回のリリース候補で追加時間を別計測し、権利留保の目的との優先度を再判断する。
