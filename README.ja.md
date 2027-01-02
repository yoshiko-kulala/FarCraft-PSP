# FarCraft PSP

[English](README.md) ・ [環境構築](docs/development/setup.md) ・ [PSP go 接続手順](docs/hardware/psp-go.md)

川に沿って滑空し、砂浜に降りて、Tideglass 諸島をつなぐ鉄道を敷いてみましょう。FarCraft PSP は Rust で独自に開発しているボクセルサンドボックスのデモです。64 MB の PSP-2000、PSP-3000、PSP go を対象にしています。

| 海岸を滑空 | 掘って建てる | 貨車を往復させる |
|:---:|:---:|:---:|
| ![森と海の間を流れる川の上を滑空](docs/showcase/coast.gif) | ![草地を掘り、9 枠のホットバーからブロックを選んで置く](docs/showcase/build.gif) | ![貨車が信号を通過し、線路の端で折り返す](docs/showcase/freight.gif) |

**[プレイ動画をダウンロード · 17 秒 · MP4 · 640 KiB](https://raw.githubusercontent.com/yoshiko-kulala/FarCraft-PSP/main/docs/showcase/gameplay.mp4)** ・ [ビルドと起動](#ビルドと起動) ・ [操作方法](#操作方法)

新規ワールドにはヤシの砂浜、砂漠の双峰、地下の鉱脈があります。動画では海岸でバケツに水をくむ様子や、滝、二層のトラップタワーも紹介しています。PPSSPP でプレイと自動試験を収録した無音の映像です。設備は設営済みの島で動かし、塔の場面には実験版の描画機能を使っています。

<details>
<summary>PSP go 実機で確認したこと</summary>

PPSSPP でデモを確認しました。PSP go では以前の版で XMB から地形を表示し、PSPLink で歩行、滑空、建築、RAM 内の復元を検証しました。[トラップタワーの 4 秒試験](docs/benchmarks/foundry.md#psp-go-で上下の回収を確認)では上下の階で羽を 1 個ずつ回収しました。実験版では地形更新 39 回のうち 37 回でメッシュを再利用し、平均は同じ場面で 15.05 から 19.82 fps に上がりました。
高度 200 m、30 m/s、遠景 512 m の 5 秒間の滑空は PSP go で Phase 10 が平均 29.08 fps、直近の安定描画版が 29.18 fps でした。詳細 13×13、遠景 512 m の[実効 59.94 fps](docs/benchmarks/60fps.md) は未達です。
ファイルの復旧は PC と PPSSPP で確認済みです。PSP go の本体メモリーへの保存は未検証です。
ファームウェア、市販素材、ビルド済み実行ファイルは同梱していません。

</details>

## ビルドと起動

Ubuntu 24.04 x86-64、Git、Python 3.12、wget、Ubuntu 標準のパッケージ管理ツールを使用します。
空白のないパスに取得してください。依存は `.local/` に展開し、既定の Rust やシェル設定を変更しません。

```bash
git clone https://github.com/yoshiko-kulala/FarCraft-PSP.git
cd FarCraft-PSP
./tools/setup/check_environment.sh
./tools/setup/install.sh
./tools/setup/demo.sh 7
```

**`build/demo/EBOOT.PBP`** を PPSSPP で開くか、自作アプリが動く PSP の新規フォルダー
`PSP/GAME/FARCRAFT/` にコピーします。ビルド引数は地形シードです。
`build/demo/farcraft-psp.prx` は短時間の PSPLink 試験用で、自動的に解放されます。

PPSSPP 専用の地形描画の試験版は `FC_SCENE=play FC_RENDER=splice-quads ./tools/setup/build.sh rust ppsspp 1` で作ります。PPSSPP で `build/preview-ppsspp/EBOOT.PBP` を開いてください。詳細 13×13、遠景 512 m を維持し、試験用の島 3 枠は `ms0:/PSP/FARCRAFT_PREVIEW` に保存します。`build/demo/EBOOT.PBP` を開くと通常版の描画と保存先に戻ります。[操作中の測定](docs/benchmarks/60fps.md#操作中の画面交換と同じ視点の比較)では建築時に画面更新の遅れが残っています。

GE の描画中に編集の再計算を進める試験版は `FC_SCENE=play FC_RENDER=splice-quads FC_LIGHTING=deferred FC_EDIT_MS=auto ./tools/setup/build.sh rust ppsspp 1` で作ります。PPSSPP で `build/preview-ppsspp-auto/EBOOT.PBP` を開いてください。試験版同士は同じ 3 枠を使います。選択枠が地形の更新より先に動く場合があります。[編集の比較](docs/benchmarks/optimization-history.md#床の編集と次の区画の再計算)に両方の反映時点を記載しています。

密集した島を試すには、上の自動予算版のコマンドに `FC_MESH_ALLOC=early-words` を加え、PPSSPP で `build/preview-ppsspp-auto-dense/EBOOT.PBP` を開きます。この試験版は頂点を共有するかどうかを早めに判断し、4 バイトずつ照合します。[素材を散らした島の 169 区画を表示](docs/benchmarks/optimization-history.md#密集した島で頂点の共有を始める時期)できました。さらに密集した島では DETAIL LIMIT が表示される場合があります。共有する段の最後の 1 面だけが異なると停止する不具合があるため、通常版、試験版とも f7d6b3a 以降を使ってください。

通常版は線路、収納箱、機械を見分けやすくするため、独自の模様を 15 種追加しています。`FC_EQUIPMENT=classic ./tools/setup/demo.sh 7` で従来の模様に戻せます。短時間の PSPLink 版は常に従来の表示です。

PPSSPP で機械が 2 状態を繰り返す際に地形を再利用する試験版は `FC_SCENE=play FC_LIGHTING=cycle ./tools/setup/build.sh rust ppsspp 1` で作ります。`build/preview-ppsspp-cycle/EBOOT.PBP` を開いてください。他の試験版と同じ 3 枠を使います。PPSSPP の[7 設備の操作試験](docs/benchmarks/60fps.md#操作版で-7-設備の島を開く)では平均 58.63 fps でした。PSP go は別の計測版で[塔を上から下まで 4 秒間飛ぶ試験](docs/benchmarks/60fps.md#トラップタワーの上から箱まで飛ぶ)を行い、平均 19.82 fps でした。

PPSSPP で[浅い水路の流れ](docs/benchmarks/experiments.md#浅い水路で流れる向きを見る)を試せます。リンク先の手順で 2 つの版をビルドし、FFmpeg のある環境で `python3 tools/automation/check_shallows.py --pack` を実行します。ZIP を新しい場所に展開し、`memstick` を専用の仮想メモリースティックに指定します。`build/timing-ppsspp-shallows-4-ripples/EBOOT.PBP` を開き、START で WORLD を選び、左右で枠を選択し、× を 2 回、START で再開します。1 は右向き、2 は左向き。3 はスティックを離すと水流で移動します。この比較版は 4 m 以内の浅い水平流の上面が動きます。通常 PBP は不透明な BASIC で起動します。一人用で [FLOW](docs/controls.md#浅瀬を透かして流れを見る) を試すには START → 下 2 回で LOOK SPEED → SELECT → START で再開します。

[水位の比較](docs/benchmarks/experiments.md#水源を回収して流れを戻す)では傾斜とサバイバルの水路を試せます。手順にある 2 版をビルドして `python3 tools/automation/check_shallows.py --grade` を実行します。ローカル ZIP に PPSSPP 専用の比較版と 3 枠を収録。枠 2 は視点を動かさず L を約半秒押して水源を回収し、水が引いたら R で戻します。通常 PBP の保存と再読込は `python3 tools/automation/check_demo.py --group refill` で BASIC、`--flow` を追加すると FLOW で確認できます。[溶岩の発光](docs/benchmarks/experiments.md#屋根付き水路の溶岩光)は別の PPSSPP 計測版で試します。

[地形の模様を手元で交換](docs/development/terrain-tiles.md)するには、自分で用意した不透明な 16×16 PNG と一覧を `.local/art/` に置きます。`python3 tools/automation/terrain_tiles.py .local/art/manifest.json` で作った `TERRAIN.FCT` を専用の仮想メモリースティックの `PSP/FARCRAFT_PREVIEW/` にコピーします。流水版のビルドに `FC_LOCAL_TILES=1` を加え、PPSSPP で `build/timing-ppsspp-shallows-4-ripples-tiles/EBOOT.PBP` を開きます。現状は地形 8 グループの明暗を交換できます。水と溶岩は模様を共有し、色はそれぞれ維持します。ファイルがないか壊れている場合は内蔵の仮素材で開きます。

[DEN を使わず自然に出現する塔](docs/benchmarks/foundry.md#den-なしの高床と開放した水路)は `python3 tools/automation/check_demo.py --natural-pack` で試せます。ZIP を新しい場所に展開し、他の塔や既存のセーブと分けて `memstick` を PPSSPP に指定します。`build/demo/EBOOT.PBP` を開き、START → WORLD で枠を選び、× を 2 回、START で再開します。1 は夜の高床で、約 1 秒後に手前の水面に個体が現れます。2 は同じ高床の昼。3 は地下の回収室で、3 秒待って方向キー上で箱から羽を取れます。

2 階建てのトラップタワーを試すには `python3 tools/automation/check_demo.py --tower-pack --preview-batch` を実行します。操作できる比較版を作り、3 枠の読込と保存を検査してから、試遊用セーブの ZIP を `build/` に出力します。新しい場所に展開し、既存のセーブと分けて `memstick` を PPSSPP の専用仮想メモリースティックにします。`build/preview-ppsspp-batch/EBOOT.PBP` を開き、START → WORLD で枠を選び、× を 2 回、START で再開します。1 は造石機 3 台の全景、2 は上段の巣が稼働中、3 は上段だけレバーで停止した状態です。`--preview-batch` を省くと通常版 `build/demo/EBOOT.PBP` と対応する ZIP を作ります。[造石機 3 台の比較](docs/benchmarks/60fps.md#操作版で造石機を-3-台同時に動かす)で PPSSPP の平均は 30.51 → 58.63 fps でした。

機械がブロックを入れ替えると照準が新しい面に移り、採掘は最初からになります。通常 PBP では、小さいメッシュの下側にある未変更の区間を地形調査中にまとめて写します。`FC_EDIT_COPY=sections ./tools/setup/demo.sh 7` で従来の処理と比較できます。`python3 tools/automation/check_demo.py --group quarry` で PPSSPP の[造石機の操作試験](docs/benchmarks/experiments.md#造石機の表示と照準を合わせる)を再生します。従来方式の試験ではこのコマンドにも同じ環境変数を指定します。

通常版では PEARL を並べた部屋での建築時に、周囲の影の更新を効率化しました。`FC_LIGHTING=classic ./tools/setup/demo.sh 7` で従来の照明処理と比較できます。短時間の PSPLink 版は従来の設定です。

`FC_LIGHTING=deferred ./tools/setup/demo.sh 7` で、GE の描画中に編集したメッシュを生成する試作を選べます。既定は `local` です。PPSSPP で 10 秒間に照明を 40 回編集したとき、試作は 600 回の VBlank で 600 枚を描画しました。別の固定速度の録画で一部の表示が 1 枚遅れました。実機性能は未確認です。

通常版では大きな島での建築時に、長く連なる編集記録を 1 件ずつまとめて移動します。`FC_EDIT_SHIFT=bytes ./tools/setup/demo.sh 7` で以前の処理と比較できます。

通常版では 1 人プレイでも共同探索でも、外から見る車両が滑らかに移動します。ゲストにはホストと車両が一緒に確定済みのマスの間を移動して見えます。建築中は判定に使うマスをそのまま表示します。ホストが乗車しているときは、線路の脇から進行方向を向いて参加します。稼働範囲から外れたゲストはホストの近くに自由飛行で戻ります。`FC_CARTS=step ./tools/setup/demo.sh 7` で以前の車外表示に戻せます。

PSP go は USB 接続中に `lsblk -o NAME,MODEL,SIZE,FSTYPE,MOUNTPOINT` で内蔵 **SS** を確認します。
マウント先を MOUNT に設定して `python3 tools/device/install_link.py "$MOUNT" --demo` を実行すると、
機種と転送ファイルを照合します。既存フォルダーがあれば中止します。PC で安全に取り外し、
USB 接続を終了して **ゲーム → 本体メモリー → FarCraft PSP** を起動します。通常起動に PSPLink は不要です。

## 操作方法

| 操作 | ボタン |
|---|---|
| 移動、視点 | アナログ、□ / ○ で左右、△ / × で上下 |
| 探索中に走る、ジャンプ | L、R |
| 流れに逆らって泳ぐ | スティックを上流へ。離すと流される。探索中は L で速く泳ぐ。滝の中では浮上が遅くなる |
| 浮上して水面にとどまる | 歩行中は R、建築中は L と R を同時に長押し。水面と同じ高さの岸に向かうと登れる。深い場所で離すと沈む |
| 歩行で建築中にジャンプ | L と R を同時に押す。両方離し、空中で R を押すと足元にブロックを置ける |
| 滑空、翼を閉じる | 方向キー上。アナログで操縦、R で加速、L で減速 |
| 建築、探索に戻る | 方向キー下。左右で素材変更。L で除去、R で設置。長押しで連続編集 |
| ポーズ、操作ガイド | START。上下で選択、× で決定 |
| 自由飛行 | FREE FLIGHT を選択。建築解除中は R で上昇、L で下降 |
| 持ち物 | 建築中に SELECT。方向キーで選び、△ で向き、× で使用中の枠に割当、○ で取消 |
| デバッグ表示 | 探索中に SELECT |
| 上下反転 | ポーズの LOOK SPEED で △ |
| 浅瀬の底を見る | 通常 PBP で START → LOOK SPEED → SELECT で BASIC から FLOW に変更。START で再開 |
| 終了 | START → 上 → × |

建築中は黄色い枠が照準、緑の枠が R で置く位置です。サバイバルでは左上に狙った素材名とその所持数が出ます。装備中の PICK や GUARD を選ぶとホットバーに EQUIPPED と出ます。N は予備の個数で、TOOL と DEF は残りの耐久度です。防具が壊れるときも、その一撃のダメージは半分（端数切り上げ）になります。DEF が 0 になったら GUARD を選んで R で予備を装備します。車両は横から狙っても線路の上に置きます。置き場所が塞がっているとき、持ち物が足りないとき、必要な足場がないときはホットバーの上に理由が出ます。

サバイバルで L を押して掘る間、緑の設置枠は消えます。BASALT FULL は玄武岩を 999 個持っている状態です。表示された素材に空きを作ると採掘が始まります。FLOW NO DROP は流れを消しても素材が手に入らないことを示します。液体をくむには、空のバケツで水源や溶岩源を狙います。

共同サバイバルでは全員が同じ持ち物を使います。誰かが最後の空きを使うと、その素材の採掘は中断されます。空きができると最初から掘り直します。両者が対応していると、ゲストにもホストが確認した採掘ゲージと満杯の案内が出ます。旧版との通信ではゲストに緑の設置枠が残る場合があります。

サバイバルでは BASALT か SHALE を窯で精錬します。持ち物の 4 ページ目で BUCKET を選び、START で ALLOY 3 個から作り、× で割り当てます。水源か溶岩源を狙い、R を押すと選択枠が WATER PAIL か LAVA PAIL に変わります。R を離し、隣に空きがある固体の面を狙ってもう一度 R で注ぎます。流れからはくめません。中身のあるバケツは 5 ページ目にもあります。

[FLOW](docs/controls.md#浅瀬を透かして流れを見る) は一人用の試験設定です。視点から 4 m 以内にある水深 3 m までの浅瀬を見下ろすと、底や浅い流れの傾斜、模様の動く方向が分かります。深場は不透明です。移動と保存の規則は共通です。共同プレイ中と起動直後は BASIC です。メニュー操作は PPSSPP で確認しました。PSP go では別の専用試験で透過だけを確認しています。

通常版では海水をくんだ場所に穴が残り、再開後も元に戻りません。[二人で同じ海水を取る試験](docs/development/multiplayer.md#二人で同じ海水を取る)では、先に終わった操作に応じて共有バッグに水ブロックか水入りバケツが入ります。[海岸の試験](docs/benchmarks/experiments.md#作ったバケツを海まで運ぶ)では新規ワールドの途中から PPSSPP の入力再生に切り替え、半透明の範囲と補充の有無を比較します。

[最初の畑](docs/controls.md#最初の畑)には MEADOW 2 個と EARTH 1 個で FIELD と SEED を作ります。畑の上に種を植え、横に水を注ぎ、種を狙って明るさや水の不足を確認します。黄色くなったら L を押し続けると GRAIN と SEED を 1 個ずつ回収できます。種を植え直してもう一度収穫すると、GRAIN 2 個で RATION を 1 個作れます。× で枠に割り当て、建築中に R で食べます。

**セーブの互換性**　箱に入れた場合も、バケツを含む [v3 の保存](docs/development/save-format.md#バケツを含む-v3)を開くには対応版が必要です。対応版では v1 と v2 も読めます。共同プレイでは全員の版を揃えてください。

**終了前に手動で保存してください。** ポーズから SAVE WORLD を選び、× を押します。起動直後の島を既存の枠に保存する場合は SLOT IN USE が表示され、もう一度 × を押すと置き換えます。START で取り消せます。

元の島を残すには、保存の行で左右を押し、別の空き枠に SAVE COPY してください。SAVED AND VERIFIED が表示されると、以降の保存先もその枠になります。
SAVE CONFLICT は、同じ世代番号で内容が違う正常な記録が 2 つあることを示します。ファイル名、シード、ゲーム内時刻（tick）を確認し、× で先頭、R で後ろの記録を読み込みます。方向キーで選択を取り消せます。両方の原本を保護するため、続ける場合は SAVE COPY で空き枠に保存してください。

BACKUP LOADED   COPY ONLY が出た場合、片方の世代を安全に読み込めなかったため、正常な記録から復元しています。もう一方のファイルが後から消えても、元の枠は保護されます。同じ世代の競合から選んだ場合も、ポーズメニューに COPY ONLY と表示されます。この行で左右を押して空き枠を選ぶと SAVE COPY に変わります。× で保存先を切り替え、SAVED AND VERIFIED を確認してください。

次の起動時に WORLD で左右を押して枠を選び、 × を 2 回押すと復元します。未保存の変更は消えます。
本体メモリーが使える場合は本体、その他ではメモリースティックの `PSP/FARCRAFT_DEV/` に
3 ワールドを各 2 世代保持します。WORLD で空き枠を選び、△ で 6 候補からシードを選んで □ を 2 回押すと新しく始められます。新規作成後も手動保存が必要です。差分上限は 65,536 セルです。

保存した島を読み込む際、詳細メッシュが 8 MiB に収まらなければ、遠景の頂点を共有し、節約できた容量のうち最大 448 KiB を近くの地形に使います。遠景は 512 m のままです。さらに容量が不足しそうな場合は、繰り返し建てた構造の最上段で頂点を共有します。形が同じで素材が異なる場合は、面が完全に一致する区間を最大 2 か所まで共有し、残りを別に保持します。共有時は画面外の面も省きます。最上段の完全一致だけを許す場合は `FC_MESH_ALLOC=windowed ./tools/setup/demo.sh 7`、完全一致の共有だけを使い面の選別を追加しない場合は `FC_MESH_ALLOC=shared`、両方を無効にする場合は `FC_MESH_ALLOC=reserve` を指定します。

密集した建築で `DETAIL LIMIT` が出ると、一部の地形が更新前の状態や遠景で表示されます。編集内容はワールドに残り、保存できます。カメラの向きだけが変わっても再生成は行いません。周囲の編集やチャンクをまたぐ移動、メッシュ用の空き容量の増加に応じて再試行し、周囲の詳細地形が揃うと表示は消えます。[密集した建築の比較](docs/benchmarks/optimization-history.md#素材が異なる密集建築)で発生条件を確認できます。

一人用で近くの地点を読み直すとき、同じシードと生成方式の自然地形を再利用します。境界面、編集した場所、遠景の建物は作り直します。[PPSSPP での比較](docs/benchmarks/optimization-history.md#同じ島の遠景を保持する)には 5 種類の島を使いました。

FLIGHT TEST は別のワールドで高度 200 m、30 m/s、遠景 512 m の経路を 5 秒間飛びます。
給電、残量、発熱を点検して外部給電下で見守り、必要なら START で中止してください。
設置した水や溶岩は流れ、自然の海は静水です。遠くの樹木や建築物は簡略表示します。[詳しい操作](docs/controls.md)

### 設備と共同探索

草と土から畑を作り、水を引き、収穫機と回収管をつなぎます。配線やタイマー、感圧板で扉や可動ブロックを操作できます。貨車は箱の間で荷物を運びます。Tuft と Keel の羽根から滑空装備を作れます。サバイバルでは採掘、精錬、道具作り、食事、復帰地点の設定ができます。無限資源モードでは自由に飛行し、資源を消費せずに建築できます。

サバイバルでは CAMP を使うと復帰地点を設定できます。復帰地点がふさがったり、真上から溶岩が落ちてきたり、横から足や頭に溶岩が届いたりする場合は、別の足場を探します。休止中のチャンクでも水平方向に最大3マスの流路を調べます。周囲が溶岩に覆われた場合は、さらに離れた場所で復帰します。死亡したら RECOVER の座標に戻って持ち物を回収できます。再び死亡しても最初の回収地点は残ります。持ち切れない分は空きを作ってから回収してください。

| 操作 | ボタン |
|---|---|
| 無限資源とサバイバル | ポーズの 2 行目で △ |
| 製作、落とす、ページ移動 | 持ち物画面で START、□、L / R |
| PICK と GUARD の装備、RATION で食事 | 建築中に枠を選び R を押す。狙いは不要 |
| 設備の使用、乗車 | 建築中に対象や線路を狙って方向キー上 |
| 線路の進路確認 | 建築中に線路を狙うと北が上の地図が出ます。NEXT は次の方向と勾配、WAIT は進路の障害、POWER は入力強度です。空の線路では設置する向きで予測します |
| 乗車中 | 北が上の地図に座席から見た次の線路、勾配と信号を表示。○ □ △ × で見回し、方向キー上またはポーズの LEAVE CART で降車 |
| 荷下ろしと車両の回収 | 建築中に線路を狙い、方向キー上で荷物をすべて取り出す。L で空車を回収し、R で選択中の車両を置く。`FREE UP 1` なら先に同じ品目を 1 個手元から移す。通信中の荷下ろしと回収はホストのみ |
| 収納設備の使用 | 建築中に方向キー上で、空なら選択中の品を 1 個入れ、在庫があれば全量を取り出す。通信中に取り出せるのはホストのみ。仕分け機では対象品を指定する |
| 仕分け先を変える | 建築中に FILTER を狙い、上を押して選択枠の品を指定する。その品は直進し、ほかの品は右折する。現在の搬出方向と送り先の在庫が見える |
| トラップタワーを点検する | 建築中に DEN を狙うと、入力信号と真上の明るさが見える。Keel の出現には信号 0、明るさ 4 以下で、真上が空気または流水の場所が必要。 |
| 自動設備を点検する | 建築中に CUTTER または REAPER を狙うと、向き、入力信号、必要な素材、停止理由を確認できる。バッグに空きがあれば接続先の箱を狙って方向キー上で回収。 |
| 精錬の状態を確認する | 建築中に KILN を狙うと向き、原料、製品、進み具合が見える。後ろの箱に原料を入れ、前に空か製品と同じ品の入った容器を置く。原料が空になると最初からやり直す。搬出できない場合は 19/20 で待機する |
| 箱から必要な数だけ移す | 建築中に CHEST を狙って SELECT。上で選択枠の品を入れ、下で箱の品を取り出す。左右で 1 個、L と R で 10 個ずつ調整。△ で 1 個と移動可能な最大数を切り替え、× で 1 回確定。□ で持ち物へ、○ で閉じる。通信中はホストのみ |
| 攻撃 | 探索中に方向キー左 |
| 100 m 競技 | FLIGHT TEST で △。サバイバルは SAIL が必要で、加速時に BOOST を消費 |
| 競技再開 | 飛行中に手動保存すると、出発地点、経過時間、加速の残りと島ごとのベストを引き継ぎます |
| PPSSPP で共同探索 | 全員同じプレイスタイルでポーズし RESUME を選択。□ で開設、△ で検索、上下で島を選択、× で参加、START で退出 |

**サバイバルの協力プレイ（TEAM）** では参加者全員がホストのバッグを使えます。信頼できる相手だけが近くにいるときに開設してください。ゲストも資材を消費し、工作や食事ができます。体力、空腹、手元の選択枠は個人別です。道具や防具を装備できるのはホストだけです。ホストが倒れたときは誰でも資材を回収できます。ゲストが倒れてもバッグの中身は残ります。バッグを開いても時間が進みます。バッグ内の START は工作なので、退出時は ○ で閉じてから START を押します。ホストは退出後に手動で保存できます。ゲストの部屋での個人状態は一時的です。

通信中に L を押したまま箱やパイプが空になった場合、空の表示を確認してから L を離して押し直すと撤去できます。在庫が表示と異なる状態での出し入れはホストが取り消します。新しい数量を確認してから上キーを押し直してください。

収納画面の **STOCK CHANGED** は在庫が変わった合図です。現在の個数と直前に移した数を確認し、預けるなら上、取り出すなら下で 1 個から選び直し、× で確定します。照準先が変わったら画面を閉じて狙い直してください。

同じ島のホストに参加するとき、双方の編集の影響がない近くの地形を再利用します。遠景を 1 行作るごとに更新を確認します。`FC_ROOM_LOAD=full ./tools/setup/demo.sh 7` で全域を作り直す方式と比較できます。

近くにある最大 4 部屋を表示します。ホストの画面にある 4 桁の番号に合わせてください。アドホック通信は 1 部屋につきホスト 1 人とゲスト最大 3 人向けです。信頼できる相手だけで使用してください。ホストからの応答が途切れると最後の画面に REJOIN と表示し、同じホストの復帰を待ちます。START で退出できます。対応版同士では、狙ったマスに他の人の体がかかると SPACE BLOCKED と表示します。再接続時にも相手が対応しているか確認します。旧版と遊ぶ場合や対応の通知が届かないときは、他の人がいるマスに緑の枠が出ることがあります。実際に置けるかはホストが判定します。共同編集はホスト側に残り、ゲストは退出時に自分の島へ戻ります。LOADING ISLE に地形の準備状況が表示されている間もホストの更新を受け取ります。START で参加を取り消せます。PSPLink 版では通信を開始できません。隔離したループバックで、PPSSPP 4 台の全員が同じ壁にブロックを設置、撤去、再設置しました。乗用車に乗れるのはホストのみです。複数実機での通信は未検証です。

## 実機なしで検証する

```bash
source tools/setup/env.sh
(cd engine && cargo test --locked --release)
python3 -m unittest discover -s tests -v
cargo run --manifest-path engine/Cargo.toml --locked --release --example foundry
cargo run --manifest-path engine/Cargo.toml --locked --example crew
python3 tools/automation/check_demo.py
unshare --user --map-root-user --net python3 tools/automation/check_adhoc.py
python3 tools/automation/check_saves.py --changes 65536
python3 tools/automation/run_benchmark.py --target ppsspp --scenario glide --mode high --duration 5 --repeat 3
```

通常版 PBP にボタン入力を送り、建築、保存、再起動、復元、飛行、終了を確認します。
PC で `cargo run --locked --manifest-path engine/Cargo.toml --example first_materials` を実行すると、6 つの島で採掘からツルハシの製作、地上への帰還までを連続プレイと途中再開で比較します。
`python3 tools/automation/check_demo.py --group first_tools` で、新しい島 8111 での採掘、窯の建築、パイプの製作、地上への復帰と再読込を PPSSPP で検証します。`--group shafts` では PC で採掘直後に保存した 6 島から PPSSPP で再開し、地上に戻るまでを検査します。`--shaft-seed 7` の追加で島を 1 つに絞れます。`--group replacement` では島 8111 で耐久度 1 のツルハシを使い切り、地下で作り直して地上へ戻ります。前回と同じ通常版を使うときは `--reuse-pbp` の後に PBP 行の SHA-256 を指定します。

生物 48 体の動作と保存を PC と比較するには `python3 tools/automation/check_demo.py --group fauna` を使います。
砂と砂利が落下中の保存をアイテム 96 スタックと一緒に復元するには `--group yard` を使います。
箱の一部取り出しと精錬中の再開は `--group chest` で検査します。
`--group den` では稼働中のトラップタワーの上階を点検し、信号、照明、壁で出現が止まる場合を確認します。
自然湧きした個体が落下中のセーブを開いて箱から回収するには `--group natural_trap` を使います。
`--group swim` は建築中の浮上、`--group dive` は建築を解除して R を長押しで浮上し、離して沈む操作を検査します。`--group current` では準備済みの水路で操作を止め、流されてチャンクの境界を越えます。3 経路ともセーブ全体を PC と照合します。
`--group machine` では造石機と収穫機を点検し、`--group unload` では満杯の造石機を 1 台ずつ再開します。

`--group kiln` では精錬中、出力満杯、原料なしの 3 条件で PC の保存結果と照合し、FFmpeg でゲージを検査します。
`--group warehouse` では空の搬送機と射出機 1,024 台がある島で、搬送と精錬を行います。
空の機器は入荷時に動き始めます。`--group sorting` は詰まった搬送路 1,024 本の近くで仕分け先を変更します。荷物を持つ機器は搬出先の空きや経路変更を待ちます。warehouse と sorting の比較時は `FC_DEPOT_POLICY=poll` で従来の定期確認に戻せます。
結果は `results/` に残ります。従来の三角形試験には `--scenario hello --language rust`
または `--language cpp` を使います。PSP go で 1 秒の Rust 三角形試験を 100 回連続で完走しました。
エミュレーター上の時間から実機性能は判断できません。

[計画](ROADMAP.md) ・ [進捗](docs/development/status.md) ・ [描画研究](docs/benchmarks/60fps.md) ・ [設備試験](docs/benchmarks/foundry.md) ・ [性能比較](docs/benchmarks/scoreboard.md) ・ [実験記録](docs/benchmarks/experiments.md) ・ [実機試験](docs/benchmarks/phase-0.md) ・ [残課題](docs/development/known-issues.md) ・ [変更履歴](CHANGELOG.md)

## ライセンス

[MIT](LICENSE) © 2026 yoshiko-kulala。外部 SDK、ライブラリ、ツールは[第三者表記](THIRD_PARTY_NOTICES.md)を参照してください。
