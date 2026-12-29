# FarCraft PSP 操作ガイド

`./tools/setup/demo.sh 7` でシード 7 をビルドする。build/demo/EBOOT.PBP は XMB 用、
build/demo/farcraft-psp.prx は PSPLink 用で終了経路が異なる。PRX の単独実行中は
計測用の自動起動や reset を行わない。PSP go の実機確認は検証キューを参照。

| 操作 | ボタン |
|---|---|
| 移動 | アナログパッド |
| 左右を見る | □ / ○ |
| 上下を見る | △ / × |
| ジャンプ、自由飛行で上昇 | R |
| 走る、自由飛行で下降 | L |
| 座標と描画情報 | SELECT |
| ポーズ、再開 | START |

ポーズ中は方向キー上下で項目を選び、× で決定する。FREE FLIGHT で自由飛行、
WALK で歩行に戻る。LOOK SPEED は左右で視点感度を 1〜6 に変更する。
終了は EXIT を選択する。
