# R4-G1 実装・R4 初期改善（AUD-84〜89・66）および T-UI-01〜10 対応表

作成日: 2026-12-27（R3 正式合格基点 `23c3c8bd4936407660d55c930866b755edd77a50`、R4-G1 初回独立監査基点 `4bb977b760af04d03acb59dbc07b0f8bb89b06c4`、互換性基準 Python v2.3.0 `27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd`）。

## 1. R3 正式合格および R4-G1 初回独立監査（基点 `4bb977b`）の記録

- **R3 正式合格基点 (`23c3c8b`)**: [Rust Product #29 (`52038830706`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52038830706)・[#30 (`52038837211`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52038837211)（PR マージ SHA `b5cae5e`）各 69 件合格・変異 4 件検出・成果物 24 件 SHA 一致、通常 [CI #105 (`52038837116`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52038837116) Python 498×2 合格により R3 全体正式合格。
- **R4-G1 初回独立監査基点 (`4bb977b`)**: [Rust Product #31 (`52041856476`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52041856476)（push `4bb977b`）・[#32 (`52041862212`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52041862212)（PR マージ検証 SHA `6bf38a5`）で各 73 件合格（必須 70＋doctest 3）、変異 4 件検出、Rust 成果物 26 件 SHA 一致、追加 4 試験の欠落検出 8 ケース確認済み。通常 [CI #106 (`52041862122`)](https://github.com/shirogitsune-lab/saga-seeker-skill-editor/actions/runs/52041862122) は Python 3.11・3.13 各 498 件合格・各 5 件対象外、Windows 配布ビルドスキップ。
  - **対応確認済み**: `AUD-84`（M1〜M4 の相対ソース位置識別）、`AUD-85`（同一ストアでの解除後再試行と旧世代保持）、`AUD-86`（確保前件数検査・不正文字拒否・編集と Undo 保持）。
  - **保留理由（今回修正対象）**: `AUD-66` 取消要求誤配送時の所有権喪失、`AUD-87` 起動時表示設定（`startup_display`）の主窓未反映、`AUD-88` 背景画像の未検出・未描画により、**R4-G1 の正式合格は保留**となった。
- **今後の編集 API 追加時の必須条件**: 画像（`icon`）・追加アイコン（`subIcons`）・ボイス（`voiceId`）・スキル並替・デフォルトスキル置換など今後 `Session` へ追加する編集 API は、**復旧控えへの接続と往復試験を各実装工程の完了条件に含める**。

## 2. R4 初期改善および R4-G1 修正項目（AUD-66・84〜88）

| 監査 ID | 修正前の挙動 | 期待結果 | 試験名 / スクリプト | 状態 |
|---|---|---|---|---|
| `AUD-84` | `failure_summary` が共通文言のみで失敗箇所を区別できなかった | 相対ソース位置を含め個人絶対パスを除去し、コンパイル失敗は `indeterminate` とする | `scripts/run_r3_s5_mutation_audit.py --self-test`（6/6）＋実変異実行 | **独立監査確認済み（`4bb977b`）** |
| `AUD-85` | ロック解除後の同一 `RecoveryStore` 再試行が未検証だった | 再オープンせず同一インスタンスで再試行し、世代 3 書込・世代 2 保持を確認する | `aud_85_same_store_instance_retry_after_unlock` | **独立監査確認済み（`4bb977b`）** |
| `AUD-86` | 確保前件数検証と厳格文字列デコードが不足していた | 過大件数・短い `\u`・未エスケープ引用符・制御文字を拒否し既存状態・Undo を保持する | `aud_86_recovery_bounds_and_strict_string_decode` | **独立監査確認済み（`4bb977b`）** |
| `AUD-66` | `4bb977b` 時点で保存結果誤配送・ワーカー異常終了は実装済みだったが、`cancel_registered` が誤配送時に `SaveRequest` を消費してしまい再配送できなかった | `SaveCancelDelivery`（`Cancelled` / `Misdelivered` / `RejectedUnknown`）で所有権を保持したまま返却し、発行元への再配送取消・正当要求維持・再保存・`pending == 0` を確認する | `aud_66_multi_session_save_dispatch_misdelivery_and_worker_loss`, `aud_66_cancel_request_misdelivery_recovery_and_isolation` | 結果誤配送経路は確認済み（`4bb977b`）。取消要求誤配送回収（`fde19f9`）は **ローカル検証済み（独立再監査待ち）** |
| `AUD-87` | `main.rs` が既定の `WindowOptions` で起動し、`startup_display` が主窓へ渡されていなかった | 起動時に v3 設定と旧版移行結果を読み、`build_window_options` 経由で `WindowBounds::Windowed` / `Maximized` を主窓へ適用する | `tests::aud_87_startup_display_maps_to_window_options_and_persists`＋実窓 `Windowed → Maximized → Windowed` 実行確認 | **ローカル検証済み（独立再監査待ち）** |
| `AUD-88` | `MainWindow::new` が背景素材有無を `false` 固定としており、背景画像を描画できなかった | 許諾済みローカル素材を検出・展開前検証し、ライト/ダークで背景層を描画、欠落・破損時は単色代替、HC では設定値を保持したまま強制非表示にし、元テーマ復帰で復元する | `tests::aud_88_background_asset_detection_decode_hc_override_and_restore` | **ローカル検証済み（独立再監査待ち）** |

## 3. R4-G1 `T-UI-01`〜`10` の対象区分と検証範囲（自動・実窓・未判定の分離）

- **ヘッドレス自動試験（CI 常時実行、0 除外）**:
  - `shell::tests::r4_g1_shell_themes_tabs_settings_and_background`（6 タブ固定順、前後巡回、設定移行・再起動保持、HC 背景無効）
  - `tests::aud_87_startup_display_maps_to_window_options_and_persists`（`Windowed → Maximized → Windowed` 再起動と旧版移行の `WindowOptions` 反映）
  - `tests::aud_88_background_asset_detection_decode_hc_override_and_restore`（合成 WebP 検出・破損/欠落フォールバック・ライト含む全テーマ一巡と HC 復帰復元）
  - `tests::r4_g1_gpui_action_dispatch_and_focus_traversal`（`shell_keybindings()` 9 件の全キー解析検証）
- **ローカル Windows 11 実窓実行確認（`SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1`）**:
  - 再現コマンド: `rust/` で `$env:SAGA_SEEKER_RUN_REAL_GPUI_WINDOW = '1'; cargo test -p sheet-desktop --locked tests::r4_g1_gpui_action_dispatch_and_focus_traversal -- --exact --nocapture`
  - 期待値と実測（`24692b7` 時点の訂正・AUD-90）: `24692b7` 時点の実窓試験は `Windowed → Maximized → Windowed` の `window.is_maximized()` 遷移 `[false, true, false]` と実キー配送を確認したが、設定が既定 `BackgroundMode::None` のままだったため当時の「合成 WebP 背景付き描画を確認」という記述は裏付けを欠いていた（**AUD-90 により訂正**）。背景画像の実際のぼかし処理と `BackgroundMode::Image` を明示した実窓確認（`Light=true, Dark=true, HC=false, Light=true`）は R4-G2（[r4-g2-plan-and-matrix.md](r4-g2-plan-and-matrix.md)）で再実装・検証した。なお CI の通常経路が検査するのはキー定義と対応アクション名の検証であり、実窓の描画やフォーカス巡回はローカル実測と区別する。
- **未実施・未判定（R4 全体合格前に実機目視確認が必要）**:
  - 実日本語 IME（変換・候補位置・再変換）、クリックおよび `Tab` 巡回での視覚的フォーカス枠・無効ボタン除外の目視確認、およびライト 100%・ダーク 150%・200%・高コントラストでの実機表示目視確認は自動実行範囲外のため **未判定**。

| UI 試験 ID | 対象内容（R2 §4.5） | R4-G1 での扱い | 状態 |
|---|---|---|---|
| `T-UI-01` | 6 タブ固定順と骨格切替 | **G1 対象** | 自動＋ローカル実窓キー配送検証済み（**独立再監査待ち**） |
| `T-UI-02` / `02b` | 基本情報アコーディオン・プロフィール比較別窓・Undo 共有 | **R4-G2 移管** | 未着手 |
| `T-UI-03` | キーボード操作・フォーカス・テーマ切替と右下保存 CTA 分離 | **G1 骨格対象** | キー定義・実窓キー配送確認済み。実 IME・クリック/フォーカス目視は **未判定** |
| `T-UI-04` | 3 テーマ・背景画像描画（HC 強制非表示/復帰復元）・設定移行と起動時主窓反映 | **G1 対象** | AUD-87・AUD-88 自動＋実窓起動状態確認済み。ライト 100%・ダーク 150%・200%・HC 目視は **未判定** |
| `T-UI-05` | 倍率別（100%/150%/200%）折り返し・文字切れ防止 | **G1 骨格＋G2〜G5 実機確認** | `flex_wrap` 実装済み。150%/200% 目視は **未判定** |
| `T-UI-06` | 状態バッジ（色＋文字）と警告表示 | **G1 対象** | 全 4 状態の色＋文字併記を実装済み（**独立再監査待ち**） |
| `T-UI-07`〜`10` | カタログ検索・DnD・思い出境界・Markdown/画像ダイアログ・狐アイコン・終了保護 | **R4-G3〜G5 移管** | 未着手 |

## 4. 後続移管: AUD-89（`cargo audit` 保守終了警告の追跡、G2 開始・配布前再確認）

`cargo audit` の脆弱性報告は **0 件**。保守終了（`unmaintained`）警告 5 件の依存元・対象環境・更新可否を以下に記録し、警告の一括無視や無関係な依存更新は行わない（期限: R4-G2 で追跡開始、R6 配布前に最終再確認）。

| クレート | 警告 ID | 対象環境（Windows `features.txt`） | 依存元 | 更新可否・方針 |
|---|---|---|---|---|
| `paste v1.0.15` | `RUSTSEC-2024-0436` | **Windows 有効（優先追跡）** | `gpui-component v1.1.0` → `gpui-kit v1.0.0` → `sheet-desktop` | 上流 `gpui-component` の移行待ち（`No fixed upgrade`）。proc-macro のみで実行時バイナリ非含有 |
| `ttf-parser v0.25.1` | `RUSTSEC-2026-0192` | **Windows 有効（優先追跡）** | `gpui v0.3.0` → `gpui-kit v1.0.0` → `sheet-desktop` | 上流 `gpui` の移行待ち（`No fixed upgrade`）。G2〜R6 で上流更新と脆弱性有無を継続監視 |
| `zbus_names v4.3.5` | `RUSTSEC-2026-0371` | Windows 非有効（Linux/Unix D-Bus のみ） | `Cargo.lock` の非 Windows ターゲット依存 | Windows ビルド非含有。R6 配布前監査で再確認 |
| `zvariant v5.15.1` | `RUSTSEC-2026-0370` | Windows 非有効（Linux/Unix D-Bus のみ） | `Cargo.lock` の非 Windows ターゲット依存 | 同上 |
| `zvariant_derive v5.15.1` | `RUSTSEC-2026-0372` | Windows 非有効（Linux/Unix D-Bus のみ） | `Cargo.lock` の非 Windows ターゲット依存 | 同上 |
