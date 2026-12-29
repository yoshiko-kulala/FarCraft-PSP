# HW-02　既存 PSPLink の維持と PRX の寿命

**NOT TESTED ON HARDWARE / DO NOT DEPLOY**

**判定は ME 使用で NO-GO。** ユーザー PRX を解放した後も、ME がその PRX の命令、復帰先、スタック、データを参照し得る。PSPLink の正常応答、ジョブ完了、停止要求の送信のいずれからも、最終参照の消滅は証明できない。隔離のためにモジュールを残せば、毎回の自己解放という要件に反する。

このページは固定したソースと過去の記録の照合である。接続、照会、撮影、読み出し、試験起動は実施していない。記載した関数・設定は監査対象であり、操作手順としては使わない。

## 参照版と確度

- **既存記録**　[機種と版 L5-7](https://github.com/yoshiko-kulala/FarCraft-PSP/blob/4342b9813ac8f85ba7b7eff0635bfa404237658c/docs/hardware/psp-go.md#L5-L7)、[通常の PRX の反復 L5-9](https://github.com/yoshiko-kulala/FarCraft-PSP/blob/4342b9813ac8f85ba7b7eff0635bfa404237658c/docs/benchmarks/phase-0.md#L5-L9)。Go で CPU のみの短い PRX の自己解放と次回起動を経験している。ME 利用後の記録はない。
- **公開ソース**　PSPLinkUSB `48569aaabd685356cefe653d0b54d62d5b892f5f` の [版定義 L12-17](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/version.h#L12-L17) は 4.0.1。既存資料と同じ参照先。実際の配布物とのビット一致、設定、追加モジュールの有無は不明。旧 PSPLink や別版の既定値へ一般化しない。
- **間接資料**　uOFW は FW の挙動に関する独立の再構成であり、6.61 LME-2.3 の実装保証には使えない。公開プロジェクトの観測は当該プロジェクトの報告として扱う。

## 常駐側の構成と依存

|所有者|固定版で確認した動作|維持に必要な条件|
|---|---|---|
|ブートストラップ|[SFO L6-8](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/bootstrap/Makefile#L6-L8) が拡張 RAM を要求。[ローダー L18-79](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/bootstrap/main.c#L18-L79) はスレッドで本体をロード・開始し自己解放を試みる。[本体側 L47-69](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/main.c#L47-L69) にもローダー停止・解放経路がある。|起動済みの構成を前提とする。ゲームからローダーを扱わない。|
|PSPLINK カーネル PRX|[初期化 L316-403](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/main.c#L316-L403) が TTY、USB、シェル、ExitGame フック、例外処理、設定別のユーザー機能と初期モジュールを準備する。PspLink スレッドは優先度 8、64 KiB スタックでコマンド処理へ進む。|本体の終了・再ロード、フックや優先度の変更を禁止。|
|シェルとユーザー補助|[リンク対象 L3-22](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/Makefile#L3-L22) は usbshell.o を本体に組み込む。別ディレクトリの USBShell PRX が常駐するとは限らない。[ユーザー側 L22-36](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink_user/main.c#L22-L36) はフック先を登録。[追加ロード L29-48](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/modload.c#L29-L48) は設定依存。|設定例の pluser は無効。実際の構成は不明。追加常駐 PRX に依存しない。|
|USB ドライバ|[起動 L436-468](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/util.c#L436-L468) が usbhostfs.prx、USB バス、HostFS ドライバを開始し有効化。[初期化 L1268-1310](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/usbhostfs/main.c#L1268-L1310) は主・転送・非同期イベント、セマフォ、優先度 10、64 KiB の USBThread を管理。[登録と解除 L1365-1396](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/usbhostfs/main.c#L1365-L1396) はドライバ側の責任。|PRX からこれらを停止、再登録、共有、解放しない。|
|HostFS|[登録処理 L1030-1052](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/usbhostfs/host_driver.c#L1030-L1052) が host ドライバを入れ替える。[ファイルオープン L31-68](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/usbhostfs/host_driver.c#L31-L68) は要求と応答を交換し、相手側のファイル番号を保持。[ホスト側 L3333-3345](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/usbhostfs_pc/main.c#L3333-L3345) は非同期チャネルと本体処理を並行させる。|通信断、再接続で同じファイルが有効とは扱えない。[セッションの注意 L26-34](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/README.md#L26-L34)。既存 HostFS を一切利用しない。|
|標準入出力と制御|[チャネル登録と受信 L38-116](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/usbshell.c#L38-L116) が非同期シェルと標準入出力を TTY に接続。[コマンド処理 L4558-4594](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/shell.c#L4558-L4594) は待機中終了判定との排他を取る。|PRX の停止判定を大量の標準出力、通信完了や最後のログ送信に依存させない。|

### 転送、コールバック、例外

USB 側では [着脱通知 L256-269](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/usbhostfs/main.c#L256-L269) と [送受信の完了関数 L312-352](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/usbhostfs/main.c#L312-L352) があり、送信は D キャッシュの書き戻し、受信は整列した範囲の無効化を伴う。64 KiB の送信用配列のほか [非同期 512 B L699-727](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/usbhostfs/main.c#L699-L727) と [接続交渉 64 B L1055-1084](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/usbhostfs/main.c#L1055-L1084) は 64 B 整列。[切断と取り消し L1090-1132](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/usbhostfs/main.c#L1090-L1132) は取消後もコールバックが走る可能性を考慮する。[接続管理 L1134-1213](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/usbhostfs/main.c#L1134-L1213) には内部再試行もある。試験側からの自動再試行は認めない。転送完了の [待ち L363-376](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/usbhostfs/main.c#L363-L376) に期限のない箇所があり、割り込み停止や長い排他が続けば停止処理も進まないおそれがある。

- [初期化 L359-378](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/main.c#L359-L378) と [既定ハンドラ L564-576](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/exception.c#L564-L576) に加え、[スレッドイベント L846-872](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/shell.c#L846-L872) は必要時に登録される。PRX 独自の終了コールバックやアラームは登録先からの参照が残る。解除と実行終了の両方を確認できない構成は対象外。
- [例外経路 L487-514](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/exception.c#L487-L514) には割り込みコンテキストで永久ループする分岐がある。[デバッグ処理 L640-685](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/debug.c#L640-L685) では障害スレッドのスリープ、シェル側での分岐復帰がある。シェルの応答が残っても、停止したスレッドの資源解放や ME からの参照消滅は導けない。逆に割り込みやバス全体が止まればシェルも応答を失い得る。
- [上流の設定例 L7-23](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/psplink.ini#L7-L23) は resetonexit=1、idleexit=1、ldstarttimeout=5。[終了フック L120-141](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/main.c#L120-L141) は設定次第でリセット用スレッドを作る。無効時にも呼び出しスレッド終了へ進むため、どちらも自己解放の保証にならない。[待機時の HOME L4476-4544](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/shell.c#L4476-L4544) は起動時と同じモジュール集合かつコマンド等が進行中でない場合の XMB 遷移に関係する。この集合は追加モジュール読込前に記録される。HOME を使わず、設定も変更しない。

## ロード、終了、次の PRX への移行

1. [ロード担当 L1546-1597](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/shell.c#L1546-L1597) はロード成功後、開始が返る前にモジュール ID を記録する。[待ちと保留 L1644-1723](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/shell.c#L1644-L1723) は優先度 16、16 KiB の担当スレッドを使用する。待ち時間超過でシェルに制御が戻っても開始処理が残り、次の開始は拒否され得る。開始関数で ME 応答や USB を待たない。開始失敗時の自動解放も仮定しない。
2. [Rust の起動マクロ L241-263](https://github.com/overdrivenpotato/rust-psp/blob/dced052df3a85cdd2de18f15d8bfbf809129c766/psp/src/lib.rs#L241-L263) は別スレッドを開始する。スレッド作成・開始の失敗を呼出側が識別できるか確認が要る。[終了補助 L276-304](https://github.com/overdrivenpotato/rust-psp/blob/dced052df3a85cdd2de18f15d8bfbf809129c766/psp/src/lib.rs#L276-L304) はコールバックから ExitGame を呼ぶため対象外。[固定基準のアプリ L516-546](https://github.com/yoshiko-kulala/FarCraft-PSP/blob/4342b9813ac8f85ba7b7eff0635bfa404237658c/app/src/main.rs#L516-L546) は lab 経路と通常のリンク用経路で終了方法が異なる。PPSSPP ONLY を流用できない理由の一つである。
3. 自己解放は [PSPSDK の宣言 L130-163](https://github.com/pspdev/pspsdk/blob/6958d673dc3f52e90c52e8f45ab079ec2941a04a/src/user/pspmodulemgr.h#L130-L163) にある。[uOFW の内部処理 L230-275](https://github.com/uofw/uofw/blob/c82c4ba34114948ac5e0c67a8c5372ef7d9f8032/src/kd/modulemgr/start-stopModule.c#L230-L275) は呼出元の所属、停止可能性、停止と解放、呼出スレッド削除を扱う。拒否・失敗で戻る経路もある。ME、GE、外部コールバックの最終参照をこの関数が確認してくれる根拠はない。
4. [外部からの停止・解放 L1119-1194](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/shell.c#L1119-L1194)、[強制終了 L1755-1788](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/shell.c#L1755-L1788)、[再起動 L157-207](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/main.c#L157-L207) は復旧手段として除外。終了できないときに外部から PRX だけを取り除くと、ME が解放済みの領域を参照するおそれがある。[psplinkStop L144-150](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/main.c#L144-L150) のイベント解除もゲームの終了処理ではない。

将来、別途許可された試験での次回起動の必要条件は次の全て。今回のオフライン試験では一部しか立証できない。

- 新規投入を閉じ、実行中の全世代の返却を確認。最終停止応答が PRX 外の安全な待機先への移行より前に出る設計は不合格。キャッシュ、割り込み、FW の音声・動画および電源イベントが開始前の状態に戻る根拠が要る。
- GE の最終参照、転送、独自スレッド、実行中のコールバックが全て終了。所有するハンドルと割当てを解放し、最後の所有スレッドから自己解放。タイムアウト、無応答、終了関数からの予期しない復帰なら試験を打ち切り、未確認の参照先を隔離する。
- 外側で同一セッションの維持、応答、開始処理の完了、対象 PRX とその追加資源の消滅、既存構成の保持を確認。同じ partition 2 の容量、空き合計、最大連続空きが開始前に回復し、例外、電源・温度異常、未確定値がないこと。[空き量の区別 L2225-2244](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/shell.c#L2225-L2244)。空きだけの一致でカーネル資源やコードの復元までは証明できない。
- どれか一つでも不明なら次の PRX に進めない。自動再送、リセット、再起動、XMB、USB 再接続、常駐構成の変更を行わない。

## ME との共有資源と危険箇所

固定版の bootstrap、psplink、psplink_user、usbhostfs にある C、アセンブリ、ヘッダ、エクスポート、設定、Makefile の計 59 ファイルを確認。直接の ME、MPEG、音声・映像コーデック、SAS 呼出名を検索した。検索式は `sceMe[A-Z_]|sceCodec|sceAudiocodec|sceVideocodec|sceMpeg|Media[ _]?Engine|sceDmac|sceAudio[A-Z_]|sceSas|MeCodec`。該当は [割り込み表示名 MeCodec L4020-4034](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/shell.c#L4020-L4034) のみ。直接の ME ジョブ依存は見つからなかった。動的関数解決、OS 内部の依存、別ビルド、追加 PRX はこの検索範囲外。

|資源|確認できた分離または競合|判断|
|---|---|---|
|USB 要求、接続イベント、非同期チャネル|USBThread と USB 専用イベントがあり、[ME の mutex、イベント、割り込み L39-58](https://github.com/uofw/uofw/blob/c82c4ba34114948ac5e0c67a8c5372ef7d9f8032/src/kd/me_wrapper/me_wrapper.c#L39-L58) とは名前・登録先が分かれる。|ソース上の個別資源。CPU の割り込み配送とバスの進行は共通。全系統の同時動作保証は不明。|
|CPU 側ユーザー PRX と常駐 PRX|過去の CPU 試験で自己解放と次回起動を確認。専用の変数や割当ての寿命をゲーム側で管理できる。|この範囲に限定した両立実績。実機 ME の停止根拠には使えない。|
|partition 2、カーネル RAM、モジュール管理|ゲームと起動補助の一部がユーザー領域を消費。開始処理中のロックや補助 PRX が残れば次回実行に影響する。|共有。起動時と終了後の同条件比較が必須。|
|partition 4、旧 ME 領域|下記の画像書き込み事例。|衝突の具体例。同じ配置かは不明。領域借用も撮影も除外。|
|キャッシュと DMA、GE の参照先|USB も整列したバッファを保守する。ME の広域キャッシュ操作、共有ラインの無効化、GE に残るアドレスは他の所有者に干渉し得る。|共有。専用ライン、範囲検査と所有権移譲を前提とし、全域操作や USB バッファの借用を許さない。|
|音声・動画、電源イベント、クロック|[応答待ち L127-169](https://github.com/uofw/uofw/blob/c82c4ba34114948ac5e0c67a8c5372ef7d9f8032/src/kd/me_wrapper/me_wrapper.c#L127-L169) と [電源イベントと登録 L186-245](https://github.com/uofw/uofw/blob/c82c4ba34114948ac5e0c67a8c5372ef7d9f8032/src/kd/me_wrapper/me_wrapper.c#L186-L245)。ME からの応答が途絶えると別のシステム要求も待たされ得る。|間接的に競合。既存ハンドラの無効化、差し替え、クロック操作、システムモジュール解除を前提にできない。|
|停止、復帰先、割り込み制御|独自コアが PRX 内を参照したままメイン CPU が終了すると競合する。|共存未証明。停止未確認時は自己解放も不可。|

### 画面取得の競合を示す三つの根拠

1. **ソースで確認**　[scrshot L3318-3369](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/shell.c#L3318-L3369) は partition 4 の低位に 512 KiB を要求し、そこに画像を作って解放する。割当て解除だけでは以前の内容は戻らない。
2. **再構成資料で確認**　[領域検査 L221-234](https://github.com/uofw/uofw/blob/c82c4ba34114948ac5e0c67a8c5372ef7d9f8032/src/kd/me_wrapper/me_wrapper.c#L221-L234) と [ME の実行先 L1057-1073](https://github.com/uofw/uofw/blob/c82c4ba34114948ac5e0c67a8c5372ef7d9f8032/src/kd/me_wrapper/me_wrapper.c#L1057-L1073) は旧 ME 領域先頭 0x88300000 を参照する。partition 4 の開始位置が異なる場合も想定されている。
3. **第三者の実測報告**　[映像開始時の停止 L261-303](https://github.com/dreikk91/persona4-psp/blob/70afdd8ba08f06b369b5326392d48e35725768a9/docs/audio_video_hang.md#L261-L303) は画像先頭から 391,734 B の一致、ME RPC 応答待ちと音声再開の停止を報告した。後の外部メモリ読み取りでも通信・ゲーム停止が報告されている。対象の Go や全版での因果は不明。

従って調査目的であっても、画面取得、メモリ観測、外部キャッシュ操作を併用しない。過去の操作で ME の状態が変わった可能性を排除できないセッションでは、初期状態を仮定した ME 試験を許可しない。既存環境の変更や再起動で条件を作り直す方法も対象外とする。

[先行事例](prior-art.md) ・ [PSP go と LME](psp-go-compatibility.md) ・ [方式比較](backend-selection.md)
