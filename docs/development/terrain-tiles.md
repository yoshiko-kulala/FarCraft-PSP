# 手元の地形素材を使う

[素材とゲームの境界](gameplay.md#素材とゲームの境界) ・ [試験用の水路](../benchmarks/experiments.md#浅い水路で流れる向きを見る)

PPSSPP 専用の起動時読込。PC で 16×16 PNG を 16 段階の明暗に変換する。描画時は既存のブロック色と光を掛ける。元の RGB 色や透明度をそのまま表示する機能は未実装。1 枚だけの差替えでも、残りには手続き生成の仮素材を使う。セーブや通信には素材名を渡さない。実機と通常版は外部素材を読み込まない。

## 素材を準備する

自作または利用条件を確認した素材を使う。PNG と次の形式の `manifest.json` を Git 対象外の `.local/art/` に置く。記載例は自作の水模様を個人利用する場合。作者、由来、利用条件、再配布の可否は実際の内容に合わせる。変換処理は権利を判定できない。再配布する場合は事前にライセンスと必要な表示を確認する。

```json
{
  "version": 1,
  "tiles": [
    {
      "band": "liquid",
      "file": "water.png",
      "creator": "self",
      "source": "original",
      "license": "personal use",
      "redistributable": false
    }
  ]
}
```

- 1〜8 枚。各グループは一度のみ指定する。ファイル名は同じディレクトリ内の相対名。PNG と一覧はそれぞれ最大 64 KiB。8 bit の不透明な静止 PNG を使う。
- FFmpeg と Python 3 を使う。[変換ツール](../../tools/automation/terrain_tiles.py)はファイルの内容を検査してから、PNG を標準入力で FFmpeg に渡す。出力先は毎回新しい `build/local-tiles-…/`。元ファイル、個人情報、パス、一覧を出力に埋め込まない。元の一覧は手元で保管する。

| band | 既存の面の区分 |
|---|---|
| grass | MEADOW と DUNE の上面 |
| soil | MEADOW と DUNE の上面以外、EARTH |
| rock | SLATE、BASALT |
| sand | SAND、SNOW |
| liquid | 水源、流水、溶岩源、溶岩流 |
| wood | CEDAR の上面以外 |
| leaves | PINE、MINT |
| other | 専用の設備模様を持たない残りの面。CEDAR の上面も含む |

## PPSSPP で比較する

```bash
source tools/setup/env.sh
python3 tools/automation/terrain_tiles.py .local/art/manifest.json
FC_SCENE=play FC_TIMELINE=1 FC_SHALLOWS=4 FC_RIPPLES=1 FC_LOCAL_TILES=1 ./tools/setup/build.sh rust ppsspp 1
```

PPSSPP の専用メモリースティックを新しく用意する。[水路の ZIP](../benchmarks/experiments.md#浅い水路で流れる向きを見る)を使う場合は別の場所に展開し、その `memstick` を指定する。`PSP/FARCRAFT_PREVIEW/` に変換後の `TERRAIN.FCT` を置き、`build/timing-ppsspp-shallows-4-ripples-tiles/EBOOT.PBP` を開く。水路の 1 番は右向き、2 番は左向き、3 番は移動中の視点。模様を替えたときは PPSSPP 側のゲームを起動し直す。ファイルを置かない場合は内蔵素材で起動する。

開発用の再現試験は上記に加え、ホスト側 `shallows` と通常の流水版をビルドしてから `python3 tools/automation/check_shallows.py --tiles` を実行する。私物の PNG は読まず、一時領域に作った検査用の縞で水路と岸を比較する。既存セーブは使わない。

## ファイル形式と予算

| 位置 | 内容 |
|---|---|
| 0〜3 | ASCII `FCAT` |
| 4 | 形式 1 |
| 5 | 上表の順で下位から 1 bit ずつ。指定ありは 1。全て 0 は無効 |
| 6〜7 | 予約、0 固定 |
| 8 以降 | 指定した模様をグループ番号の昇順で格納。各 128 B、16 行、1 行 8 B、左画素が下位 4 bit |
| 末尾 4 B | それ以前全体の CRC32、リトルエンディアン |

RGB から `(77R + 150G + 29B + 128) >> 8` で輝度を出し、最も近い 17 の倍数を 0〜15 の番号にする。現行パレットは 150〜255 のグレー。黒い画素も真っ黒にはならない。

1 枚で 140 B、8 枚で 1,036 B。読込時は長さを調べてから上限内だけ一時確保する。[読込処理](../../engine/src/voxel/tiles.rs)は版、予約、枚数に応じた長さ、CRC を全て確認してから横に 2 回繰り返し、既存の 32×256 の T4 アトラスの先頭 128 行に反映する。設備用の領域は変えない。読込後は一時領域を解放し、初回の GE 転送前に処理を終える。プレイ中の再読込、追加の描画命令、ディスクへの自動書き戻しはない。

## 制約

現在の貪欲法による面の結合と UV の範囲を維持したため、1 枚が 1 ブロックに常に対応するわけではない。同じ帯を使う面は一緒に変わる。特に水と溶岩を別々に変えられない。設備、アイコン、Mob、フォント、音声の交換、面別・状態別指定、切り抜き、独立した色パレットの比較は継続課題。
