# PSP の描画経路

[GU](https://pspdev.github.io/pspsdk/group__GU.html) ・ [GE](https://pspdev.github.io/pspsdk/pspge_8h.html) ・ [表示](https://pspdev.github.io/pspsdk/pspdisplay_8h.html) ・ [VFPU](https://pspdev.github.io/pspsdk/pspvfpu_8h.html)

現行版は Direct リストを開始し、描画命令を作成する。Finish の後に未公開メッシュを準備し、Sync の Finish/Wait で完了を確認する。CPU で文字を描き、垂直帰線を待って色バッファを交換する。次フレーム開始後に完成した頂点を公開する。コマンド送信と GE は重なるため、同期関数で失った時間を GPU の実行時間とみなせない。
旧方式は 7 工程、目安 14 ms。フレーム間並列化では命令リスト、クリッピング用頂点、メッシュ、遠景、テクスチャ、表示用色・深度を別々に保護する必要がある。リストだけを複製しても他の領域の寿命は延びない。PSPLink のフックは使わない。

16 bit 頂点色と 8888 の画面を継続する。[過去の RGB565 実験](../benchmarks/experiments.md) では 130,560 画素すべてに差。再評価は同視点、同経路で別集計する。VRAM は 512×272 の 32 bit 色 2 面と 16 bit 深度で 1,392,640 B。256 KiB 単位で無条件に領域を増やせる構成ではない。
VFPU はスレッドのレジスタ所有権と 16 B 整列を検証してから候補とする。固定小数点は既存の格子・頂点座標を優先する。[Media Engine](https://github.com/pspdev/MediaEngine) は仮に CPU の地形生成を委譲する場合でも命令・データの転送、所有権、例外復旧の検討が必要になる。設計調査に限定し、モジュールを導入しない。

## MIPS 命令の確認

f0c6a30 の PPSSPP 用 release ELF を psp-objdump -Cd で逆アセンブルした。静的な命令出現回数で Stream::has に整数除算 2、Horizon::node_height に 5、Frustum::intersects に単精度乗算 24、lwc1 が 36。実行時の回数は分岐による。接続面の再構築と視錐台の多重評価を分けて比較する。アドレスとビルドパスを含む出力は公開しない。
