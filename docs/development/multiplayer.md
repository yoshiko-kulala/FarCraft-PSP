# 共同探索の同期

PC の検証は次のコマンドで行う。外部のゲームサーバーには接続しない。

```sh
source tools/setup/env.sh
cargo run --locked --manifest-path engine/Cargo.toml --example crew
```

ホストと 2 クライアントは別のプロセス。UDP は 127.0.0.1 の自動割り当てポートを利用する。ホストが実ゲームの 60 Hz 更新を駆動し、来訪者ごとに独立した視点、操作履歴、建築と持ち物を使う。地形変更、設備、物体、時刻は同じ世界を共有する。設備更新は各来訪者の処理では進めない。同時操作はホスト、参加順に解決する。

## FCN1

リトルエンディアン。要求は識別子 4 B、入力連番 4 B、最後に組み立てた版 4 B、要求ページ 2 B、入力 4 B。座標、所持品やセーブをクライアントから受け取らない。応答は識別子 4 B、入力連番 4 B、版 4 B、ページ 2 B、総長 4 B、本文最大 920 B。クライアントごとに 1 世代を保持し、ページが揃うまで同じ版を送る。欠落時は同じページを再要求し、旧連番は除外する。

本文は持ち物パネル、他のプレイヤー座標、チャンク順の編集差分、来訪者視点のワールド状態。編集表の先頭と末尾で一致する連続レコードを再使用する。離れた 2 箇所の更新では中間を含む。物体と設備は毎回送る。再構成後に長さ、上限、CRC、データ構造を検査し、成功した世代だけ表示する。再接続時は確認版 0 で全体を再取得する。15 tick 超の無通信で入力を中立化、180 tick を超えると席を解放する。

現在は信頼できる相手との無限資源モード限定。最大 3 人の来訪者はホストの稼働範囲内で自由飛行し、乗車はホストだけ。範囲端での移動は制限する。来訪者の所持品は一時的で切断後に保存しない。圧力板などは足元の整数座標を用い、他のプレイヤーとの精密な衝突判定は未実装。ネットワークは認証や暗号化を提供しない。実機や公開ネットワークでの試験は行わない。

## PSP アドホックと PPSSPP

[PSPSDK のグループ制御](https://pspdev.github.io/pspsdk/pspnet__adhocctl_8h.html)でグループ FCISLES に接続し、[PDP データグラム](https://pspdev.github.io/pspsdk/pspnet__adhoc_8h.html)で ISLE の広告と FCN1 を送受信する。常駐フックは使わない。XMB 用 PBP の操作で開始したセッションだけがシステムの標準ネットワーク API を初期化し、終了時は自分が取得した資源だけを逆順で解放する。PSPLink 用ビルドからは開始できない。

[PPSSPP のマルチプレイ](https://www.ppsspp.org/docs/multiplayer/how-to-play/) は PSP のアドホックをエミュレートする。[接続方式やポートオフセット](https://www.ppsspp.org/docs/settings/network/)は全員で揃える。検証では PPSSPPHeadless v2.0.2 の 2〜4 インスタンスを一時的な Linux ネットワーク名前空間で動かし、独立した仮想メモリースティック、内蔵アドホックサーバー、時刻同期を使った。外部インターフェースがある場合は試験を開始しない。

```sh
source tools/setup/env.sh
./tools/setup/demo.sh 7
cargo build --locked --release --manifest-path engine/Cargo.toml --example foundry
unshare --user --map-root-user --net python3 tools/automation/check_adhoc.py
unshare --user --map-root-user --net python3 tools/automation/check_adhoc.py --players 4
unshare --user --map-root-user --net python3 tools/automation/check_adhoc.py --foundry
```

初回は参加前の通信が 0。生成命令を調べると、固定した Rust SDK の 5 引数の初期化と 7 引数の送受信で O32 のスタック渡しを使用していた。SDK 内の i5 / i7 を介して PSP のレジスタ渡しに変換し、検索と共同建築が動作した。SDK そのものは変更しない。

ゲストは発見したホストを × で選ぶ。参加後は同じ相手の再発見を待ち、最後に受け取った状態を表示する。ホストを交代する機能、複数の部屋リスト、接続承認、サバイバル同期は未実装。ゲストが多い大規模ワールドでの帯域とメモリ上限、通信ライブラリの実機互換、実機同士の復旧は未検証。

4 台の試験ではホストと 1 人目のゲストがそれぞれ建築し、残る 2 人も同じ島を観察した。3 人とも参加、編集数 1 → 2、各 206 件の受信反映を記録した。ホストの応答は合計 618 件。終了時の通信解放と全プロセスの正常終了を確認した。これは実機の帯域・無線品質を保証しない。
