# 正式スクリーンショット監査記録

## 2026-12-06 v2.3.0 Q4

Windows 26H2、通常のWindows Qt 6.11.1、Fusion、Qt倍率1.0で、合成データ
`ANON-GUIDE-001`の21画面を1440×900のPNGに再生成した。全画像をデコードし、
名称、寸法、画面の対応、読みやすさを確認した。Q3版と同一バイトだった
`08-markdown-import-preview.png`と`12-comparison-window.png`は既存画像を維持した。
新規の`21-voice-and-icons.png`はボイス名、識別名、用途とも合成例を使用した。
実カタログと実シート、デスクトップ、個人の設定・保存先は撮影対象から除いた。
ガイド生成テストでは、全21画像の元PNGバイトが単体HTMLに入ることを確認した。


この文書は実際の正式画像に対する監査結果を記録する。再生成方法は
`SCREENSHOT_WORKFLOW.md` を参照する。

## 監査条件

- 実施日: 2026-09-17
- OS: Windows 11
- 表示倍率: 100%
- Qtプラットフォーム: Windows通常表示
- Qtスタイル: Fusion
- 画像サイズ: 1440×900
- データセット: `ANON-GUIDE-001`（匿名合成データ）
- 撮影範囲: Qtウィジェット単体
- 状態生成: 実製品操作（取込プレビュー、読込、別名保存、Markdown書出し）
- 今回の更新: UI刷新後の20枚をすべて再生成し、匿名性・状態・判読性を確認

## 目視匿名性確認

各画像について、合成データだけであること、
利用者名・ローカルパス・デスクトップ・タスクバー・通知・他アプリがないこと、
状態と文字の判読性を確認する。

| # | ファイル | 状態 | 自動検査 | 目視匿名性 | 判読性 | 備考 |
|---:|---|---|---|---|---|---|
| 1 | `01-start-screen.png` | 起動画面 | PASS | PASS | PASS | Qtウィジェット単体 |
| 2 | `02-loaded-sheet.png` | 読込済み | PASS | PASS | PASS | 匿名名「ガイド用サンプル」、画像自動表示 |
| 3 | `03-basic-information.png` | 基本情報 | PASS | PASS | PASS | 合成プロフィール、画像自動表示 |
| 4 | `04-profile-comparison.png` | プロフィール比較 | PASS | PASS | PASS | 合成プロフィール |
| 5 | `05-skills.png` | スキル | PASS | PASS | PASS | 合成スキル |
| 6 | `06-personality-keywords.png` | 性格キーワード | PASS | PASS | PASS | 公開カタログ値 |
| 7 | `07-memories.png` | 思い出 | PASS | PASS | PASS | 合成思い出 |
| 8 | `08-markdown-import-preview.png` | Markdown取込プレビュー | PASS | PASS | PASS | 実ダイアログ、全文スクロール可 |
| 9 | `09-read-only.png` | 読み取り専用 | PASS | PASS | PASS | 匿名HTMLを実際に読込 |
| 10 | `10-save-complete.png` | 保存完了 | PASS | PASS | PASS | 固定匿名名へ実際に別名保存 |
| 11 | `11-multiple-profiles.png` | 複数プロフィール展開 | PASS | PASS | PASS | 合成プロフィール |
| 12 | `12-comparison-window.png` | 比較別ウィンドウ | PASS | PASS | PASS | ウィジェット単体 |
| 13 | `13-vacant-skill.png` | 未使用枠追加 | PASS | PASS | PASS | 合成スキル |
| 14 | `14-image-change.png` | 画像変更 | PASS | PASS | PASS | 同梱既定画像、「プレビューを再読込」 |
| 15 | `15-markdown-export.png` | Markdown書出し | PASS | PASS | PASS | 固定匿名名へ実際に書出し |
| 16 | `16-input-error.png` | 入力エラー | PASS | PASS | PASS | 合成エラー |
| 17 | `17-light-theme.png` | ライト | PASS | PASS | PASS | 合成データ |
| 18 | `18-dark-theme.png` | ダーク | PASS | PASS | PASS | 合成データ |
| 19 | `19-high-contrast-theme.png` | ハイコントラスト | PASS | PASS | PASS | 合成データ |
| 20 | `20-status-edit.png` | ステータス編集 | PASS | PASS | PASS | 合成データ |

## 監査結果

2026-09-17に20枚をWindows通常表示、Fusion、1440×900で再生成した。
全20枚を一覧で、基本情報・スキル・性格キーワード・思い出・ダーク・ハイコントラスト・
ステータスを原寸でも確認した。実在の人物名・キャラクター名、利用者名、
ホームディレクトリ、ローカルパス、デスクトップ、タスクバー、通知、他アプリは
写っていない。ファイル名は固定匿名名だけで、ランダムな一時パスも表示されない。
全画像が意図した状態で判読可能であり、背景なしの既定表示と3テーマの画面に
一致するため承認する。背景ありの比較は `docs/ui-review/background-comparison/` に記録する。
