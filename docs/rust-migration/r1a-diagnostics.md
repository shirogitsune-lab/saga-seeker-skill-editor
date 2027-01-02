# R1-Aの追加機械検査（2026-12-20）

**両候補とも単体動作は未判定。** [実機試験](reproduce.md)と並行して、[開発機D](README.md)で既存の静的版と診断用コピーを区別して検査した。通常デスクトップの入力を奪わないよう、切り替えを伴わない一時デスクトップを使用した。OS、ネットワーク、セキュリティ、ドライバー、NVIDIA Appの設定は変更していない。この方法ではクリーン環境や通信遮断を保証できない。

## GPU初期化失敗と対処の見通し

| 対象 | 失敗を模擬した箇所 | 観測結果 |
|---|---|---|
| GPUI Kit | gpui_platform_windows 0.3.0、src/platform.rs の attach_gpu の入口でエラーを返した | connect_initially が起動コールバックを呼ぶ前にpanic。CDBの終了記録は0x65（101）。同じ経路の反復を保留 |
| GPUI Kitの対処案 | 同じ失敗条件のまま、最初の画面接続を明示的に要求した | panicなし。「描画の初期化に失敗しました」と標準エラーに出して終了1。画面上で理由が伝わるかは未確認 |
| egui | eframe 0.38.0、src/native/glow_integration.rs の create_first_context が試す各描画コンテキスト作成で InitializationFailed を返した | 初期条件と代替を含む3回の失敗後、Glutinのエラーを標準エラーに出して終了1。利用者向けの理由表示は未確認 |

各診断版で失敗条件を外すと通常の試験窓を生成し、終了0。eguiの初回は終了値のみを取得し、標準エラー記録を追加して再確認した。試験したのはエラーの伝播であり、物理GPUの欠落やドライバーの実障害を再現していない。**実機用EXEには対処案を適用していない。** 同じ模擬失敗の反復を避け、変更を採用する場合は利用者への通知、通常起動、終了、IME、ダイアログを新しいSHAで確認する。

### 再現条件

- [既存ビルド条件](reproduce.md)で各候補のマニフェスト、lock、試作、共通処理と対象crateだけを無視対象の作業領域へ複製。コピー内のCargoのpatchでローカルソースを参照した。lock差分は対象crateの取得元とチェックサムの除去のみ。元の依存、登録済みソース、実機用EXEは不変。
- 診断プロセスにだけ `R1A_FAIL_GPU=1` を渡した場合に上表のエラーを返す。対照では変数を除いた。同一バイナリを対で使い、CDBのプロセス終了イベントと標準エラーを照合した。
- GPUI Kitの対処案は通常のapplicationに `with_windowing(WindowingRequest::Headless)` を指定し、起動時に `request_windowing(WindowingRequest::Windowed(GraphicalEnvironment::detect()))` の結果を待つ。成功時だけ元の初期化へ進み、失敗時は理由を出し、quitして失敗を返す。プラットフォーム自体をheadless専用にすると画面接続要求を受け付けない。
- 診断版SHA-256はGPUI Kitが `A9538D3F28CB96F42AC20045F529EA701AA84D589638DB9EE1E3A9317AABF44B`、対処案が `32B18BC267865A58B498727F8B2D0C86F27EACE56A6E343AB7A5A6B94F09BBFB`、eguiが `F618A6394B637FED44E381FADDCAE2D5BDB187077685D0440E30EAEA19538ADF`。

## 実機用EXEのロード元と通信試行

[試験記録](r1a.md)のGPUI Kit修正版とegui静的版を使用した。試行ごとに空の場所にEXEだけを置き、標準権限で起動した。監視と操作は試験専用のプロセスに限定し、実機のクリップボードは使用していない。

| 経路 | GPUI Kit | egui |
|---|---|---|
| 子プロセスのPATHをSystem32とWindowsだけにした起動・終了 | 窓を検出、終了0、ModLoad 96件 | 窓を検出、終了0、ModLoad 94件 |
| 通常PATHで文字確認、保存と開くの各取消、終了 | 合成入力による不一致を確認、取消2回、終了0、ModLoad 161件 | 全文一致のまま。取消2回、終了0、ModLoad 160件 |

eguiの予備試行2回は本文の変化を確認できず取消前に打ち切った。別の削除キー試行も未確認。前回の通常デスクトップでの編集証跡は維持し、今回のeguiの通信観測には編集成立を含めない。いずれの自動操作も実機のIME、焦点復帰、読み上げの証明には使わない。

### 追加ソフトの調査

- CDBの `ld:nvspcap64.dll` でスタックを記録した。LoadLibraryExWの呼び出し元はGPUI Kitでnvwgf2umx.dll、eguiでnvoglv64.dllだった。双方でNVIDIAの描画ドライバー経由のロードを確認した。既存の直接・遅延import検査と合わせても、NVIDIA Appがない場合の動作は未判定。追加ソフトが存在しない既設環境での照合が残る。
- 通常PATHの取消2試行を合わせたDLL名・パスは重複を除き164件。139件は前回台帳のパスと検査時のハッシュが一致。新たなフルパス24件はSystem32配下でMicrosoft Windowsの署名が有効。残るntdll.dllは両プロセスの起動後にモジュールの実パスを別途取得し、System32の署名を確認した。この照合を過去の別プロセスに遡及しない。
- PATHを絞ってもインストール済みの部品は利用できる。追加ソフト非依存と[隔離確認の免除](delivery.md)は確定していない。

### 通信の観測範囲

CDBの初期停止で次の18関数に遅延ブレークポイントを登録した。該当時はスタックを保存して試験を中止する。上の経路では対象4 DLLのロードと指定関数の呼び出しを検出しなかった。シンボルの解決前に終わった監視であり、全通信の不在は証明できない。

- ws2_32 の connect、WSAConnect、send、sendto、WSASend、WSASendTo、getaddrinfo、GetAddrInfoW、GetAddrInfoExW、gethostbyname
- dnsapi の DnsQuery_W、DnsQuery_A、DnsQueryEx
- winhttp の WinHttpConnect、WinHttpSendRequest
- wininet の InternetConnectW、InternetOpenUrlW、HttpSendRequestW

初期停止前、別のAPI、OSサービスや別プロセス経由、実際のIMEや未操作経路は未判定。ネットワークは利用可能な状態であり、**遮断下の起動と操作は未実施**。既存の環境設定を変更せずに遮断を証明できる環境が必要。

## 日本語フォント

GPUI Kitは[試作](../../experiments/gpui/examples/r1a.rs)でArialを指定し、gpui_platform_windows 0.3.0 の src/direct_write.rs でDirectWriteを使う。明示した代替書体にはシステムのマッピングも追加する。[eguiの試作](../../experiments/egui/examples/r1a.rs)は既定フォントにMeiryo、SimSun-ExtB、Segoe UI Emojiをこの順に追加する。

開発機でWPFのGlyphTypeface.CharacterToGlyphMapを読み取った。Arialには「日」「か」「ｶ」、結合濁点、𠮷、🙂の6文字の対応がなかった。Meiryoは🙂以外の5文字、SimSun-ExtBは𠮷、Segoe UI Emojiは🙂に対応した。この検査では実際の描画時の採用書体、結合結果、編集時の保全を判定できない。既報のeguiフォント欠落試験を再利用し、[絵文字の外観を採点しない方針](decision.md)を維持する。

## ローカル記録

`work/r1a/continuation/` の verified.csv、各試行のmodules.log、input.log、error.log、診断版のbuild.logとソースコピーを照合する。集計は出力行が完全一致した操作だけを採用した。診断の補助はbuild.ps1、observe.py、recover.py、input.ps1、check-edit.py、delete-key.ps1。生ログと診断版は公開しない。AIによる今回の調査・機械検査は10:40～10:50頃の約10分。後続の文書化とCI待ちを除く。人間の作業時間は回答時に別途記録する。
