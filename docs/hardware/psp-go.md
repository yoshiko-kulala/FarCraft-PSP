# FarCraft PSP  PSP go での実機接続

## 初回配置

検証機は PSP-N1000、使用者申告の 6.61 LME-2.3。MCP の devkitVersion は
0x06060110 で、これだけから CFW の種類は判定できない。実機で内蔵ストレージから
PSPLink v4.0.1 を起動できた。別機種・別 CFW での保証はない。

| USB | 識別子 | 用途 |
|---|---|---|
| Type A | 054c:0381 | USB マスストレージ。今回は SS が内蔵 14.7 GiB の FAT、MS は媒体なし |
| Type B | 054c:01c9 | PSPLink。libusb と usbhostfs_pc を使う。ストレージとしてマウントしない |

PSP go の内蔵は ef0:、Memory Stick Micro は ms0:。CFW でのパス変換に依存しない。
[ストレージの説明](https://docs.libretro.com/guides/install-psp/) と
[EFAWARE の議論](https://github.com/pspdev/pspdev/issues/128) を参照。
PSPLink の [bootstrap](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/bootstrap/main.c)
は起動パスから隣の psplink.prx を解決する。

1. [開発環境](../development/setup.md) を準備する。Ubuntu で次を一度実行する。
   ルールは Type B の対話セッションだけに uaccess を付ける。既存ルールは先に確認する。

   ```bash
   udevadm verify tools/device/70-farcraft-psp.rules
   sudo install -m 0644 tools/device/70-farcraft-psp.rules /etc/udev/rules.d/
   sudo udevadm control --reload-rules
   ```

2. PSP の「設定」→「USB接続」。PC で `lsblk -o NAME,MODEL,SIZE,FSTYPE,MOUNTPOINT`
   を見て SS 側のマウント先を確認し、次の MOUNT に設定する。PSP/GAME/PVLINK が
   既にあれば中止する仕様。自動更新、既存ファイルの削除や上書きはしない。

   ```bash
   read -r -p '内蔵ストレージのマウント先 ' MOUNT
   python3 tools/device/install_link.py "$MOUNT"
   ```

3. OS の「ファイル」から安全に取り外し、PSP の USB 接続を終了する。
   ケーブルを挿したまま「ゲーム」→「本体メモリー」→「PSPLink v4.0.1」。
   「USB接続」へ戻す必要はない。初回の XMB 操作は手動。自動起動プラグインは使わない。
4. PC の端末 A で `./tools/device/bridge.sh` を起動し、接続したら開いたままにする。
   別端末 B で以下を実行する。

   ```bash
   python3 tools/device/status.py
   python3 tools/device/status.py --live
   python3 tools/automation/run_benchmark.py --target psp --language rust --duration 10
   ```

5. 終了時は実行中の PRX がないことを確認し、PSPLink 待機画面で PS ボタンを押す。
   ブリッジは端末 A で Ctrl+C。RemoteJoy が残っている場合は先に下記のリセットを行う。

## ホスト側の境界

[公式の手順](https://pspdev.github.io/debugging) と
[開発ループの先行例](https://github.com/stjanovitz/tilefinch/blob/main/docs/engineering/PSPLINK_DEV_LOOP.md)
を参考に、全ドライブの基準を .local/hostfs に固定した。専用フォルダー内に秘密情報、
シンボリックリンク、他プロジェクトを置かない。実機・自作 PRX・ローカル利用者は信頼できるものに限る。
ブリッジは 127.0.0.1 の 12000〜12007、MCP は標準入出力。外部バインドの -g は禁止。
HostFS は汎用の隔離環境ではない。管理者権限で起動しない。

`./tools/device/codex.sh` はこの起動だけ Codex CLI に psplink を追加する。
`./tools/device/codex.sh mcp get psplink` で設定を検査できる。
グローバル設定と起動済みのセッションは変更しない。ホストの自動評価は同じ MCP 実行ファイルを
Python から直接呼ぶ。Codex・自動評価・pspsh は一つずつ使用する。
標準の起動対象は自動評価で検証・配置した直近の hello.prx のみ。
manifest は .local/launch.json に置き、HostFS に含めない。ビルド直後の非常駐用 PBP や
第三者の PRX を流用しない。pspsh の例は以下のとおり。

```bash
source tools/setup/env.sh
timeout 10 flock -n .local/client.lock pspsh -h "$LOCAL/pspsh.hist" -p 12000 -t 5000 -e "ver"
```

## MCP の確認範囲

[固定した版の仕様](https://github.com/pspdev/psplinkusb/tree/48569aaabd685356cefe653d0b54d62d5b892f5f/mcp)
に基づき、上流の模擬接続試験と、PSP go への実際の呼び出しを別々に実施した。

| ツール | 実機での結果 |
|---|---|
| psp_status、psp_info、psp_device_info | バージョン、モデル ID、電源、クロックを取得。温度は null |
| psp_memory_info、psp_monitor_memory | パーティション 2 のサイズ、空き、最大連続空きと時系列を取得 |
| psp_list_modules、psp_list_threads、psp_module_info、psp_get_exceptions | 起動中の UID と名前、スレッド数、例外なしを確認。例外発生時の復旧は未試験 |
| psp_launch、psp_get_logs、psp_wait_for_output | manifest 経由の host0: 起動、標準出力、実行 ID による待機に成功 |
| psp_stop_module、psp_unload_module | 自作 PVLifecycle のみ停止・解放。空きメモリとモジュール一覧が復帰 |
| psp_screenshot、psp_capture_video | 480×272 PNG と 240×136 YUV4MPEG2 5 フレームを取得 |
| psp_press、psp_analog、psp_sequence、psp_release | 送信に成功。×、□、アナログの変化は受信側でも確認。解除には受信確認がない |
| psp_reset | 2 回の独立した試験でいずれも応答タイムアウト。再送せず、再接続とメモリ構成の変化を別途確認 |

`source tools/setup/env.sh && python3 tools/device/test_lifecycle.py` で専用の停止試験を行う。
停止対象を UID と名前で確認する。通常の計測 PRX は終了時に自分自身を解放する。

入力と録画は独立したデバッグ試験 `python3 tools/device/check_input.py` で実行する。
同じ版の RemoteJoy を HostFS から一時的に起動する。既存プラグインの変更は不要。
**フックの動作中に RemoteJoy をアンロードしない。** 入力が残った疑いがあれば
psp_release を送り、アプリ終了後に psp_reset を一度だけ実行する。明示的に状態確認するまで
再送しない。リセット後は MCP セッションを開き直し、モジュール一覧とメモリを確認する。
この試験中のフレーム時間を性能値として採用しない。

## 通常起動との比較

```bash
./tools/setup/build.sh cpp standalone 10
python3 tools/device/install_link.py "$MOUNT" --baseline
```

新規の PSP/GAME/PVPROBE に EBOOT.PBP だけを配置する。XMB から「FarCraft PSP Probe」を起動し、
終了後に再度 Type A で接続する。測定後に専用の RESULT.TXT を排他的に新規作成する。
既存結果を上書きしない。保存できなかった場合は画面上の FREE / MAX を確認する。

```bash
python3 tools/automation/import_baseline.py "$MOUNT"
```

別の standalone ビルドで置き換える前に取り込む。PC と PSP の PBP が同一で、
結果の実行 ID がその PRX に含まれる場合のみ results/ に保存する。
時刻は PC の取得日時。PSP 本体の時計は変更しない。

## 起動条件と電源の再確認

PSPLink 待機中、他のクライアントを閉じて次を実行する。起動経路は実際に行った
操作を指定する。指定は観測用のラベルで、本体をリセットしない。

```bash
python3 tools/automation/preflight.py --boot xmb --samples 3
```

読み取りだけを 2 秒間隔で行い、電圧、温度、給電、クロック、ユーザー領域とモジュール数を
results/profiles/ に保存する。PSP の USB ケーブルを通じた充電かどうかは外部給電フラグ
だけでは判定しない。給電元、XMB の残量と時刻、発熱を手元で照合する。
値が変わらないことを安全の根拠にしない。温度が不明なら無人連続試験を避ける。
ベンチマークは最初の実行の容量を以降の試行に要求する。例えば 55 MiB の場合は
`--partition-mib 55` で初回から指定できる。不一致時は起動しない。

## デモ本編

```bash
./tools/setup/demo.sh 7
python3 tools/device/install_link.py "$MOUNT" --demo
```

SS のマウント先を確認してから実行する。通常版は PSP/GAME/FARCRAFT/EBOOT.PBP のみ。
既存フォルダーには書き込まない。PBP に内包された PRX と SFO の構造、コピー後のバイト列を照合する。
PC で安全に取り外したら、PSP の USB 接続を終えて「ゲーム」→「本体メモリー」→「FarCraft PSP」。
通常起動では PSPLink は不要。[操作ガイド](../controls.md)に従い、次の順で短く確認する。

1. 電源、発熱、残量を確認。タイトルから地形へ移るか、SELECT で座標と空き容量が出るか確認する。
2. 移動、視点、ジャンプ、自由飛行、滑空を別々に試す。START でポーズし EXIT で XMB へ戻る。
3. 建築で 1 個だけ設置し、SAVE WORLD で照合を待つ。終了と再起動後に LOAD WORLD で確認する。
4. 給電と温度の条件が保たれている場合だけ、FLIGHT TEST を単独で試して表示値を記録する。

PSPLink 上では通常用 PBP を実行しない。別途 PSPLink を起動し、上記の接続と電源の
事前確認後に、短い自動ベンチマークから始める。三角形で終了と空き容量の回復を確認後、
本体を手元で監視できるときだけ `python3 tools/automation/play_link.py` でデモ PRX を起動する。
専用の許可リストで 1 回だけ起動し、画面取得と電源、終了、空きメモリの回復を確認する。
PRX は地形生成後 20 秒でプレイループを終了する。保存などの処理中は完了後に終了する。
途中で終えるには START → 上 → ×。ホスト側が停止した場合は再送せず本体で状態を確認する。
通信断、電源異常、発熱時は計測を中止する。長時間の無人負荷試験は行わない。

### 画面が静止している場合

短い計測 PRX は完了後に自己解放する。接続したままの PSP go では、最終フレームの GLIDE 表示が残っていても FarCraft のモジュールがなく、空きメモリが起動前と同じ状態を確認した。別々の試験後に歩行の EXPLORE、建築の BUILD、滑空の GLIDE が残ることも画面取得で確認した。同じシードと移動コースを繰り返すと最終画像も似る。表示だけで起動・終了を判断しない。

既存 bridge をそのまま使い、排他を確認して読み取り専用の preflight.py で例外、常駐モジュール、給電、メモリを調べる。起動結果は該当の実行 ID の END 記録と起動前後の空きで照合する。応答や終了が不明なときは再送せず、実機試験を中断する。

## 終了確認中の通信エラー

建築 2 秒の実験で END と RAM 内の復元成功が届いた。直後の空きは 56,690,176 B、最大連続領域 56,428,032 B とまだ少なく、モジュール一覧が不完全な応答になった。試験結果は shutdown 失敗のまま残す。実行コマンド、リセット、ブリッジ起動は再送していない。

当時のツールが別途取得した読み取り専用の recovery.log では、外部給電あり、残量 90%、4,050 mV、温度不明、例外 0 件、モジュール 55 件、スレッド 25 件。空きと最大連続領域はともに試験前の 57,650,944 B に回復。試験モジュール自体の消失は個別に確認できていない。この時点で実機試験を中断し、PC と PPSSPP の検証を続けた。

終了時に一覧を取得するタイミングを変更した。空きと最大連続領域が両方戻ってから一覧を 1 回読み、同じ応答で対象の消失と他の実行中モジュールを確認する。例外・電源も検査する。応答異常はその場で失敗とする。自動の事後記録には status.py の --health を用い、電源・メモリ・例外だけを取得する。独立した観測が良好でも成功扱いや再起動はしない。以前の取得順は模擬試験で再現した。通信エラーの原因は未特定。変更後の単発試験については下記参照。

### メモリとモジュールの照合

計測用の `run_benchmark.py` と監視付きの `play_link.py` は同じ終了確認を使う。END や FC EXIT は自己解放の直前に届く。空き総量と最大連続領域が両方戻るまで、モジュール一覧を要求しない。メモリの回復を確認する待ち時間は従来と同じ 6 秒。回復後の一覧取得は 1 回に限定し、対象が残る場合、不完全な応答、報告件数の不一致、識別子の重複、競合モジュールまたは例外がある場合は中断。これらを通過したことを `release_confirmed` で区別する。試験の合否にはその後の電源確認と実行記録の検査も必要。

`preflight.py` も 1 標本で 1 回だけ一覧を取得し、検査した一覧から件数を記録する。PC で実機と切り離した模擬応答を使い、変更前に重複要求と回復前の一覧取得を再現した。変更後はタイムアウト・対象の残留・例外・最大連続領域だけが戻らない場合も検査。過去の試験結果は引き続き失敗として扱い、実機には再送していない。

### トラップタワーの単発試験

利用者が PSPLink を再度起動した後、既存ブリッジを通じ読み取り専用で給電とメモリ、例外なしを確認した。以前の失敗した建築実験は再送していない。新しい[上下 2 階の設備](../benchmarks/foundry.md#psp-go-で上下の回収を確認)を 86517f0、f928576、c99d4bc、71b3b47 で各 4 秒、間に PC と PPSSPP での開発・検証を挟んで単発で実行した。

- 起動前に埋め込んだ島と自己解放用のインポートを調べ、実行する PRX を含むパッケージを PPSSPP で検証。終了行と PC の計算結果、PRX の同一性を確認した。通常版、永続保存、通信は使わない。
- partition 2 は 55 MiB。外部給電あり、残量 90%、4,050 mV。CPU 222 / バス 111 MHz。設定は変更していない。温度は取得できず、長時間負荷は引き続き対象外。
- 4 試験とも実行前後の空きと最大連続領域は 57,655,296 B。前述の手順で回復後に一覧を 1 回読み、自己解放、例外なしを確認。終了後に画面を各 1 枚読み取った。自己解放後も最後の画面が残るため、静止画だけでは動作中かどうかを判定できない。過去の通信エラーの原因や再発率は未確定。

### 2 階から回収箱への飛行

27efcef で[飛行中の設備運転](../benchmarks/60fps.md#トラップタワーの上から箱まで飛ぶ)を 4 秒間、別に 1 回実行した。通常の飛行入力を再生し、(17,60,17) に到着することを同じ PRX の PPSSPP 事前検査と実機で確認。両系統の落下、箱 6 → 7 個ずつ、玄武岩 165 → 185 個。保存長 10,358 B、RAM 復元と再符号化を含め 17.257 ms。

給電あり、90%、4,050 mV、222 / 111 MHz、温度不明。開始前と終了後の空きと最大連続領域はそれぞれ 57,655,296 B。終了時の自己解放と例外なしを確認し、箱の前で止まった画面を読み取った。PSPLink とブリッジを維持し、実機でのファイル保存は行っていない。

### 造石機が 3 台の島

b2a752a の [sky-fair](../benchmarks/60fps.md#3-台同時の地形更新) を 4 秒間、1 回のみ実行。試験前は USB が PSPLink のみ、給電あり、例外なしを確認。同じ PRX の PPSSPP 検査に続き、実機は既存ブリッジ上で起動した。両方の落下を観測し、上下の回収箱は各 6 → 7、玄武岩は 495 → 555。3,188 tick の保存長 11,847 B、CRC32 は 4031824578。PC の同時刻と照合、RAM 内の保存と復元、全バイトの再照合は計 18.872 ms。

残量 90%、4,050 mV、222 / 111 MHz、給電あり、温度不明。空き総量、最大連続領域とも開始前と終了後に 57,655,296 B。自己解放、例外なし、PSPLink の継続を確認してから画面を 1 枚読み取った。ファイル保存、再起動、クロック変更は行っていない。

### 複数地点の再利用と同時反映

[3 台の更新試験](../benchmarks/60fps.md#複数の造石機の頂点を再利用する)で db8d65c、67605cc を別々に各 4 秒だけ実行。2 回目の前にも PC と PPSSPP での検証を行った。両方とも外部給電、90%、4,050 mV、温度不明、222 / 111 MHz。各回の前後に空き、最大連続領域とも 57,655,296 B。自己解放後に PSPLink の応答と例外なしを確認した。

両方で 3,191 tick に到達。RAM 復元と再符号化で 11,847 B が一致し、保存長と CRC32 2303835185 が同じ時刻の PC と一致。復元検査は順に 18.768 ms、18.837 ms。最終画面の RGB の差は左の造石機と影に当たる 104 画素のみ。以後は実機の負荷を止め、最終画面を残した。

### 読込時の面を含めた試験

0e5cc6f の [sky-initial](../benchmarks/60fps.md#読込時の地形に最初に戻るとき) でトラップタワーと造石機 3 台を 4 秒間、1 回のみ実行。前回から 35 分ほど経過後、給電、例外、空き容量、競合なしを確認。HostFS へ送る PRX の入出力と終了機能を調べ、同一の内容を PPSSPP で事前検査した。

3,190 tick まで進み、両方の縦穴で落下を観測。上と下の回収箱は各 6 → 7、羽計 14、玄武岩 495 → 555、穀物 4。造石機の更新は左から 35 / 37 / 37 回、状態の切り替わりは 33 / 35 / 35 回。中心欠落、補完、拒否、持ち越しは 0。RAM での保存、復元と再照合は 18.748 ms。11,847 B の再符号化が全バイト一致し、同じ時刻の PC と保存長および CRC32 2712573536 が一致した。

開始前後とも外部給電あり、90%、4,050 mV、温度不明、222 / 111 MHz。空き総量と最大連続領域は各 57,655,296 B に回復。自己解放、例外なしを確認後、最後の画面を 1 枚読み取った。sky-batch の終了画面とは 1 tick の違いがあるが、480×272 の RGB は全画素一致。実機への保存、設定変更、再起動は行っていない。PSPLink を維持し、最終画面を残した。

### 満杯の中央の箱を空ける試験

2533aeb の tower-unload、sky-cycle を PPSSPP で先に検査。再接続後の 10 回目も 4 秒の単発とし、既存ブリッジ上で外部給電、例外なし、競合なし、事前 3 回の空き容量の一致を確認した。給電あり、残量 90%、4,050 mV、温度不明、222 / 111 MHz。前回の記録より 4,352 B 少なかった理由は不明。今回の直前と自己解放後の空き総量、最大連続領域はすべて 57,650,944 B。

[中央の回収と再稼働](../benchmarks/foundry.md#実機で満杯の中央の箱を空ける)を確認。RAM での検査は 19.231 ms。例外なし、自己解放後の画面に BAG FULL、BASALT ×13、TOP 87、LOW 87 を確認。最後の表示を残して PSPLink を維持した。ストレージ書込み、設定変更、再起動なし。実機の合計負荷はこの再接続後の単発試験 10 回で 40 秒。
