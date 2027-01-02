# v3の権利台帳と適用手順

2026-12-26　開発者承認により、新規自作のRust製品コード（`rust/crates/{sheet-core,sheet-app,sheet-desktop}/` および付属する新規自作試験コード）へ **GNU Affero General Public License version 3 only（`AGPL-3.0-only`）** を正式適用した。ルート [LICENSE](../../LICENSE)、公開済みPython版（v2.3.0まで）、`experiments/` の既存試作、既存MIT文書は現行のMIT Licenseを維持する。[日英の声明（REQUESTS.md）](../../REQUESTS.md) は引き続き作者による任意のお願いであり、利用条件・ライセンス本文・第三者通知には組み込まない。

## 2026-12-26 AGPL-3.0-only 正式適用記録

| 項目 | 確定値 |
|---|---|
| 適用ライセンス | GNU Affero General Public License version 3 only（`AGPL-3.0-only`） |
| 著作権表示 | `Copyright (c) 2026 shirogitsune-lab` |
| 適用開始日 | 2026-12-26（開発者承認） |
| 適用開始親 SHA | `f3d3f16f52f20d61475bb55276e58b767b443196`（Commit 1: AUD-53・54 および運用規則更新） |
| 適用開始コミット SHA | `b347e5c9e15239b8459ee0cf23bc90cf1965afd4`（Commit 2: 新規 Rust 製品コードへの `AGPL-3.0-only` 初回適用。GPT 独立監査合格済み） |
| ライセンス本文 | `rust/LICENSE-AGPL-3.0`（GNU公式本文無改変、SHA-256 `0D96A4FF68AD6D4B6F1F30F713B18D5184912BA8DD389F86AA7710DB079ABCB0`） |
| 適用対象 | `rust/crates/sheet-core/`、`rust/crates/sheet-app/`、`rust/crates/sheet-desktop/` の新規自作ソース・試験コード、および各 `Cargo.toml`（`license = "AGPL-3.0-only"`） |
| 既存 MIT 維持範囲 | ルート `LICENSE`、Python 版 `src/`・`tests/`、`experiments/` 既存試作、既存 MIT 文書、ワークスペース補助スクリプト・CI 定義（特記ない限り既存リポジトリ条件を維持） |
| 非公開・除外範囲 | `assets/app_icon_v3.png`、非公開ボイス CSV（U05）、実キャラクターシート、ゲーム由来データ |
| `Cargo.lock` ターゲット差分 | 全ターゲット 29 件 = `x86_64-pc-windows-msvc` 解決 21 件（自作 3＋外部 18）＋非対象ターゲット 8 件（`libc@0.2.192` および `windows_{aarch64,i686,x86_64}_{gnu,gnullvm,msvc}@0.52.6` の 7 件） |

## 2026-12-23の照合

[前回の棚卸し](mitnc.md#権利の棚卸し)から基準 `748e68c` までを補った。Gitの著者名は1件、107コミット。本文の Co-authored-by は0件。v2.3.0から src、tests、LICENSE、pyproject.toml に差分はない。履歴だけで全権利の帰属や外部提供の有無は確定しない。下表の未解決項目は配布許可に数えない。

| パス・資材 | 由来、現在の条件と残す表示 | 境界確定までの作業 |
|---|---|---|
| [LICENSE](../../LICENSE)、src、tests、文書、experiments の自作部分 | Copyright (c) 2026 shirogitsune-lab。[MIT](https://opensource.org/license/mit)。比較用4件の Cargo.toml もMIT | 転用した実質的部分ごとにファイル・版・転用元SHAを特定し、著作権表示とMIT許諾文を保持。外部パッチ、生成元・引用元、寄稿者の権限や同意記録を確認。未確定なら分離・除外 |
| 将来の rust/ 以下（案） | 権利確認済みの新規自作部分だけに GNU Affero General Public License version 3 only | 権利者、年、対象ディレクトリ、例外、寄稿条件を開始前に確定。MITとの選択制や後続版への自動移行を認める表記を使わない |
| experiments/gpui の固定依存 | gpui-kit、gpui-component 1.0.0、gpui・Windows基盤0.3.0はApache-2.0。GPUIはZed Industries, Inc. 等。rfd 0.18.0はMIT、Bartłomiej Maryńczak・Bilal Elmoussaoui | 段階7でlock・実リンク・生成コードを照合。上流ごとの著作権表示、本文、該当NOTICE、改変表示、結合条件を確認。比較専用依存は持ち込まない |
| Rust標準ライブラリ、静的CRT、シェーダー、その他の埋込物 | 各上流とMicrosoft等の個別条件 | [供給網確認](supply.md)で実際の版、再配布権、ソースの要否、表示と取得経路を確定。OSとGPUドライバーは配布しない |
| assets/カナリア.webp、basic-background-blurred.png、次期アイコン、ガイド画像 | カナリア絵は[既録](../HANDOFF.md)のMITを維持。背景・アイコン・画面内素材の権利者と許諾は個別に確認 | 加工元、改変・同梱・再配布の根拠、必要なクレジットを各ファイルに対応付ける。未確認の原画はローカルに限定 |
| OSフォント、依存に含まれる字形・アイコン | システム書体は参照のみ。追跡対象の独立したフォントファイルは確認されず | 埋込書体の有無を実物で検査。書体ごとに権利者、本文と改名条件を確認 |
| src 以下のゲーム由来データ、利用者のシート、旧配布物 | 名称・説明・定義・ボイス等は各権利者に帰属。利用者の創作物も本体の対象外。旧版は[第三者通知](../THIRD_PARTY_NOTICES.md)を維持 | 非公開カタログ・実シートは公開物やCIに含めない。許諾未確認の資材は分離し、欠落時の保持を検証 |

## 発効と公開を分ける（AUD-45 4 段階の確定手順・2026-12-26 整理）

新規の製品コードを一度 MIT で公開してから AGPL へ切り替える運用は採らない。既存 MIT 部分の許諾は維持し、[REQUESTS.md](../../REQUESTS.md) は任意のお願いとしてライセンス条件・第三者通知へ組み込まない。製品用 `Cargo.lock` は R3-S1 着手承認後にローカルで作成するものであり、S1 着手前に存在を要求しない。下表の 2〜4 段階は将来の手順である。

| 時期 | 確定する事項 | 必要な証拠 | 未確認時の扱い |
|---|---|---|---|
| **1. 今回の R2 補完（完了・準備段階）** | `rust/crates/{sheet-core,sheet-app,sheet-desktop}` の対象パス案、既存 MIT 部分・ゲーム由来データ・第三者コードの除外範囲、転用元と表示の台帳、権利者確認事項、確認手順を文書化する。**製品用 `Cargo.lock` は未作成として扱う** | 本台帳および [r2-ui-and-plan.md](r2-ui-and-plan.md#r3-agpl-30-only-公開前チェックリストaud-45-4-段階順序) | 準備段階として記録し、ルート `LICENSE` 非変更・AGPL 未発効を維持 |
| **2. R2 正式合格・R3-S1 着手承認後（完了）** | ローカルで製品用 `rust/` ワークスペースを作成し、R3-S1 最小依存（外部 18 クレート。`rfd` は R4 GUI での通常依存化予定であり R3-S1 では未導入）と `rust/Cargo.lock` を確定した | 承認前に `rust/` や製品用 `Cargo.lock` を作成しない |
| **3. 製品コードの初回 push（2026-12-26 適用済み・GPT 独立監査合格）** | ローカル固定済み `rust/Cargo.lock` に基づき、SBOM・第三者通知・第三者条件・著作権表示（`Copyright (c) 2026 shirogitsune-lab`）・SPDX（`AGPL-3.0-only`）・改変なし `rust/LICENSE-AGPL-3.0`・各 `Cargo.toml` メタデータ・適用開始親 SHA（`f3d3f16f52f20d61475bb55276e58b767b443196`）・適用開始コミット SHA（`b347e5c9e15239b8459ee0cf23bc90cf1965afd4`）を照合し、開発者承認のもと適用を完了した | ルート `LICENSE` は現行 MIT を維持。未確認の第三者素材（狐アイコン・非公開ボイス CSV）は除外を維持 |
| **4. 配布前（R6–R7）** | 配布物（単一 EXE）の SHA-256 に対応するソースアーカイブ、ビルド手順、ロックファイル、第三者通知の未認証取得と再構築を検証する。単一 EXE 配布は **AGPL 第 6 条(d)**、将来ネットワーク越しに対話する改変版を提供する場合のみ **AGPL 第 13 条** を別途確認する | 隔離環境での未認証取得・展開・再構築ログ、SHA-256 照合表、通知照合表 | 1 項目でも未確認なら正式配布（GitHub Release 公開）へ進まない |

1. 適用開始親 SHA（`f3d3f16f52f20d61475bb55276e58b767b443196`）と適用開始コミット SHA（`b347e5c9e15239b8459ee0cf23bc90cf1965afd4`）、適用日（2026-12-26）、対象パス、除外範囲を本台帳で確定した。ルート `LICENSE`（MIT）および `REQUESTS.md`（任意のお願い）は変更していない。
2. `main` 統合時にルート `LICENSE`、README、該当 `Cargo.toml`、SPDX、アプリ内の権利・無保証表示、配布物、第三者通知を照合する。[第 4～7・10・13 条](https://spdx.org/licenses/AGPL-3.0-only.html) に沿い、表示・改変の明示・追加制限の有無を確認する。
3. 単一 EXE には第 6 条(d) に沿い、自動生成アーカイブだけで足りると仮定せず、必要な生成・ビルドスクリプト・ロックファイル・通知を含む対応ソースの取得と再構築を検証する。
