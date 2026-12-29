# 実験記録

## Phase 0

[三角形と実機接続](phase-0.md) で 222 / 111 MHz、VSync 有効。Rust の 1 秒試験
100 回で毎回メモリ回復を確認。画面取得による遅延、reset のタイムアウト、
起動方式による容量差を観測した。以後の比較は同一条件の計測と画像取得を分ける。

## Phase 0.9

- 保存済みの実機 PSPLink 119 試行を再集計した。51 MiB が 112、55 MiB が 6、
  24 MiB が 1。起動前残量はすべて 12%、終了時 3,600 mV、温度欠測。
  充電速度・残量更新の信頼性はこのデータから求められない。
- 固定した [bootstrap](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/bootstrap/Makefile)
  と通常起動用 C++ は SFO に MEMSIZE=1 を設定する。これは拡張要求であり容量の保証はない。
  [reset 処理](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/main.c)
  は XMB 選択と異なり LoadExec を使う。差の因果関係は未確定。
  待機時の partition 2 の容量と空きの差は 51 / 55 MiB で各 20,736 B、
  24 MiB で 16,384 B。カーネル側を含む常駐総量は不明。通常起動とのアプリ内の差は
  [Phase 0](phase-0.md) を参照。容量を照合してから比較する。
- 同じ nightly で Rust の三角形を再ビルドし PPSSPP で 2 秒ずつ実行。
  標準設定は画面取得 1 回と計時 3 回成功。試験的に
  `RUSTFLAGS="-Ctarget-feature=+noabicalls"` で画面取得 2 回成功。
  リンクの ABI 混在メッセージは 60 行から 4 行に減ったが、SDK 同梱 libunwind の
  4 オブジェクトで混在が残り、機能自体にも不安定との警告が出た。採用せず
  標準設定を維持する。SDK 内 bootstrap 等の警告も隠さない。C++ の回帰も成功。
- 新しい電源、容量照合、読み取り専用の試験を含む Python 9 件に合格。
  USB 機器が見つからず今回の実機再計測は保留。

## Phase 1 描画の比較

```bash
source tools/setup/env.sh
cargo test --locked --manifest-path engine/Cargo.toml
cargo run --locked --release --manifest-path engine/Cargo.toml --example geometry
python3 tools/automation/geometry.py --capture
python3 tools/automation/geometry.py --repeat 2
python3 tools/automation/run_benchmark.py --target ppsspp --scenario ridge --mode i8 --duration 2
```

`--scenario hello` は従来の C++ / Rust 版。そのほかは Rust のみ。
実機は電源と起動条件を照合してから単独シナリオの target を psp にする。
一括実行は PPSSPP 専用。triangle、散在する islands、等間隔の grid、flat、
ridge、caves、checker の 7 種を 12³ の範囲で測る。ridge の視点と地形を固定し次を比較する。

| mode | 比較対象 |
|---|---|
| baseline | 32 bit 表示、float 座標、頂点色、三角形リスト、頂点の範囲書き戻し |
| rgb565 | 16 bit 表示。深度はすべて 16 bit |
| i8 / i16 | 符号付き正規化座標とモデル行列で同じ位置を再現 |
| indexed / strip | 16 bit インデックス、または縮退三角形でつなぐストリップ |
| small / reuse | 36 頂点単位の分割、または記録したサブリスト |
| overlap | 同じ整数計算を GE 待ちの後から前に移す |
| rgba / clut4 / clut8 | 同じ独自の 32×32 模様、パレットは 16 色 |
| swizzle / vram | RGBA の 16 バイト×8 行並べ替え、または VRAM 配置 |
| flush | 毎フレーム全データキャッシュを書き戻す対照群 |

フレーム時間の中央値、p95、p99、平均 fps、1% Low は Phase 0 と共通。
CPU はコマンド構築と共通計算、ge_wait は同期呼出しから復帰まで、vblank は垂直同期待ち。
バッファ切替等は総時間だけに含む。GE 単体処理時間は測れない。mesh_us は初期生成。
頂点・インデックスは使用バイト数、テクスチャは画素分、VRAM は色 2 面、深度、配置した画素。
三角形数は有効な面のみ。描画回数は地形の DrawArray 回数。記録リストと直接リストは別集計。

ソフトウェア描画で 7 シーンと ridge の追加 14 条件を撮影。比較対象の座標形式、
インデックス、strip、小分け、再利用、overlap、flush は baseline と同一。
テクスチャ 5 条件も相互に一致。RGB565 は有効画面の全 130,560 画素で差があり、
RGB の最大絶対差は順に 4、3、3。色精度を優先して 8888 を継続する。
8 bit は小さな局所座標向け。頂点帯域とリスト量の削減は確認したが、実機速度の差は未測定。

## Phase 2 固定地形

```bash
source tools/setup/env.sh
cargo run --locked --release --manifest-path engine/Cargo.toml --example mesh
python3 tools/automation/run_benchmark.py --target ppsspp --duration 2 --scenario arch --mode binary --capture
```

arch はアナログで上下左右に周回できる。all、visible、greedy、binary を各 1 回撮影し、
後の 3 方式は計時各 2 回も成功。PSPLink 版をビルド。実機の操作と速度は未確認。
greedy と binary は画面が完全一致。visible との差は 41 画素、うち背景との入替は
外縁の 3 画素。all との差は 171 画素。ラスタライズによる差と面の欠落を区別するため、
24 種のランダムな素材・空洞・隣接状態で統合面を単位面に展開し、向き、素材、座標、
重複を含めて参照実装と比較した。6 方向の隣接編集、空・全充填、市松、
パレットのビット幅もテスト。空または完全閉塞の判定を追加し、空のビット列処理は
最初の測定で 25,087 ns、変更後 8,373 ns。他の負荷の変動も大きく速度比は参考値。

## Phase 3 潮と山の地形

```bash
source tools/setup/env.sh
cargo run --locked --release --manifest-path engine/Cargo.toml --example survey
python3 tools/automation/run_benchmark.py --scenario panorama --target ppsspp --duration 1 --seed 7 --capture
```

原点周辺の俯瞰を results/seed-7.ppm、seed-73.ppm、seed-971.ppm に生成する。
高度は整数補間の大陸、起伏、山塊、細部から構成。海抜基準は 22、地中に帯状の空洞。
海岸線が入り組む島、川沿いの低地、森林、雪の山頂を観察。最初は川の形が横に反復したので
流域ごとに流路を変えた。樹冠はセル内で幹に接続し、地面と幹の連続性、
負座標・遠隔座標の外周一致をテスト。浮遊物が全世界に存在しないことまでは証明していない。

PPSSPP で 3 シードを変更前後に撮影。細かな模様が斜面で目立つため CLUT4 の濃淡幅を
75 から 30 に絞り、模様を 4 ブロック周期に変更。色は緑の斜面、黄緑の草原、青緑の森、
青い水面を区別した。フレームバッファは 8888、頂点の色は 565、UV と局所位置を含め 8 B。
表示範囲が有限で地平線に空白が残る。地形の穴や継ぎ目は遠景導入後に再評価する。

## Phase 4 ストリーミング

```bash
source tools/setup/env.sh
cargo run --locked --release --manifest-path engine/Cargo.toml --example routes
python3 tools/automation/run_benchmark.py --target ppsspp --scenario stream --mode baseline --duration 2 --repeat 3
python3 tools/automation/run_benchmark.py --target ppsspp --scenario stream --mode sliced --duration 2 --repeat 3
```

ホストの 7 経路では中心の欠落・容量超過ともに 0。2 本のホストスレッドに 128 チャンクを
分配した比較は 7 回の中央値で 54,273 μs、1 本は 34,250 μs。スレッド起動込み。
PSP の並列性能を示す結果ではない。PC でも有利とは言えず、PSP では単一スレッドで時間分割する。

PPSSPP はシード 7、高度 65 m から南北に 2 秒間直進。一括で 1 行を生成すると
長いフレームが生じた。分割時は 6 作業または 4 ms 経過を確認した時点で次フレームに譲る。
各作業は不可分で 4 ms を超え得る。中心欠落は両方式とも 0、外周未処理が残り
1 秒後の両画面は 634 画素異なった。表示内容は完全に等価ではなく、遠景補完が必要。
画面取得は計時と独立。実機未測定。新規配置時は空きと最大連続空きを確認する。

## Phase 5 高さマップと接続

```bash
source tools/setup/env.sh
cargo run --locked --release --manifest-path engine/Cargo.toml --example horizon
python3 tools/automation/run_benchmark.py --target ppsspp --scenario horizon --mode far --duration 2 --repeat 2
```

64 m 四方のパッチを再利用。詳細が完成した領域はマスクし、詳細境界から遠景辺まで
1 m ごとに面をつなぐ。カメラ空間の 6 平面に対して AABB を保守的に判定し、
遠端にフォグをかける。1,024 m のみ標本間隔を 16 m にした研究設定。
Quad/Octree より規則格子を先に比較した。遮蔽判定による誤除外のリスクは取らない。

初期画像で近景と遠景に色のぼけ方の差があり、特に 1,024 m は川岸の輪郭が粗い。
初回 1 秒の画面取得試験で far の最大更新 26.015 ms。詳細側の外周をキャッシュし、
視距離外の予備パッチだけを分割更新した後は 10.978 ms。空の描画を加えたため
速度比は採用判断の補助に限る。更新を即時と仮定した回帰テストが一度失敗した。
必須範囲を毎回検査し、予備更新が収束してから再転送が止まることを検査するよう変更した。
全 5 設定で中心欠落・容量超過なし。マスク検査は画素単位の無欠落を保証しない。

## Phase 6 一人称操作

```bash
source tools/setup/env.sh
cargo run --locked --release --manifest-path engine/Cargo.toml --example walk
python3 tools/automation/run_benchmark.py --target ppsspp --scenario walk --duration 2 --capture
python3 tools/automation/run_benchmark.py --target ppsspp --scenario pause --duration 2 --capture
./tools/setup/demo.sh 7
```

固定 60 Hz、4 バイトの入力を再生。20 / 50 ms 間隔で 240 更新後の位置・視点・速度が一致。
1 m の段差、壁、ジャンプと着地、負座標・遠隔座標、ポーズと終了をホストで検査。
最初の walk のログは正常でも、俯角の大きい視点で草地が抜け地下が見えた。
画面外に大きく張り出す近傍面をカメラ空間でクリップして補う。再撮影で同じ
119 tick、位置 (12,35,6) の地面がつながった。pause の文字欠けは SDK の文字列ごとの
バッファ先頭書き込みを確認し、行ごとに描画して修正。再撮影で全項目を確認した。
補完三角形は基本地形の面数には含めない。実機での視点操作・正常終了は未確認。

## Phase 7 滑空

```bash
source tools/setup/env.sh
cargo run --locked --release --manifest-path engine/Cargo.toml --example flight
python3 tools/automation/run_benchmark.py --target ppsspp --scenario glide --mode high --duration 5 --repeat 3
python3 tools/automation/record.py coast --duration 6
```

通常操作は推力・抗力・機首角・揚力を加えて速度を更新する。自動経路では目標速度を直接与え、
同じ衝突とストリーミングを通す。high は最終高度と速度が違えば失敗する。
地形の照会や高度維持を伴う自動操縦と手動での滑空能力を分けて読む。
frontier は斜め 46 m/s、turn は毎秒 1.6 rad。ホストの dive、summit で接地と歩行復帰を確認。
PPSSPP で 7 経路の画面を確認し、特に高高度では遠景の色のにじみと樹木の表示境界が見える。
record は任意の FFmpeg が必要。専用の一時メモリースティックにソフトウェア描画の
フレームを出力して 30 fps 固定の無音 MP4 にする。動画の再生速度は性能値に使わない。

high 5 秒を 3 回測った後、視点が詳細地形の上限を 18 m 以上離れた場合の
近傍クリップ走査を省き、同条件を 2 回再測定。最大更新は 11,243 → 11,192 µs、
平均 33.66、1% low 29.97 fps は変化なし。走査の不要な範囲を限定するが速度改善とは数えない。

## Phase 8

```sh
(cd engine && cargo run --locked --release --example build)
python3 tools/automation/run_benchmark.py --target ppsspp --scenario build --duration 2 --repeat 3 --capture
```

地形の再照会を省くため、現在の 18×18 列と原点が一致する場合に衝突用キャッシュを再利用した。
ホストで 9 回ずつ、各 9 編集のメッシュのみを計測。中央値 400 → 396 µs、p95 は
535 → 569 µs で単独の差は小さい。PPSSPP では 4 ms の時間配分だと全編集が次フレームに持ち越された。
編集時だけ 1 チャンク完了、6 工程、8 ms の最初の区切りまで許可すると、同じ最終画像で
同フレームに収まった。工程途中での割り込みはなく、LOD 更新を含む総時間は配分を超える。
負荷の高い境界では複数フレームになる。歩行時と滑空時は従来どおり 4 ms 配分を維持。
負座標をまたぐ 2 ブロックが外面 10 枚になること、退避後の再訪、取り消し時の面数復元も検査。

## Phase 9

```sh
(cd engine && cargo run --locked --release --example saves)
python3 tools/automation/check_saves.py
python3 tools/automation/check_saves.py --changes 65536
python3 tools/automation/check_demo.py
```

ホストで編集済み小標本の全バイト位置について切断と 1 ビット反転を検査。
旧版、無効な座標、非有限値、異常件数、負座標の境界、復元後 240 tick の一致を確認。
復元検査での 18×18 地形生成は過剰だったため、体積に重なる列のみを直接参照する。
PPSSPP の使い捨てメモリースティックで 2 世代作成、末尾 13 B 切断、前世代への復帰、
次の保存、異種・過大ファイルの保護を検査した。検査用 PBP は専用の目印が必要。
通常版の seed 7 でもボタン入力のみで設置、保存、終了、再起動、ロード、再開、終了を実施し、
保存前後の建築画面 PNG が完全一致。実機の書き込み中断は試験しない。

## Phase 10

```sh
./tools/setup/demo.sh 7
python3 tools/automation/check_demo.py
(cd engine && cargo run --locked --release --example journey)
python3 tools/automation/run_benchmark.py --target ppsspp --scenario glide --mode high --duration 20 --capture
```

- 通常版の 3 回の起動で建築から再開まで、飛行試験、手動の加速、ガイド、
  デバッグ表示、終了を再生する。転送時と PSPLink の停止処理追加後の通常版で
  全 14 枚がバイト一致。初期のタイトルの影の重なりとガイドの行間は修正済み。
  20 秒試験で専用経路にも停止案内の背景だけが残ったので通常版の試験中だけに絞った。
- ポーズ時、押下状態が同じなら VBlank 待ちだけで済ませる。比較用に同じソースを
  ビルド用一時領域へ複製し、この分岐だけを無効化。PPSSPP で起動後 2.5 秒に START、
  7.5 秒に上、7.8 秒に × をそれぞれ 0.1 秒押し、6 秒の画像を比較した。
  起動から終了までの PC 実時間は毎回描画で 18.708 / 18.487 / 19.214 秒、
  再利用で 2.809 / 2.786 / 2.822 秒。6 枚一致。静止中の再描画を省いた。
  実機の消費電力やプレイ時の fps に換算しない。
- PPSSPP で PSPLink 用 PRX を単体起動し、開始通知、探索、EXIT 選択、終了通知まで確認した。
  常駐側のない環境ではエミュレーターが自動終了せず、仮想 7 秒でタイムアウトした。
  実機の解放判定は play_link.py で別途行う。起動応答なしと電源停止を模擬して再送なしを検査。
- Rust debug と release 各 29 件、Python 14 件。Phase 0 の Rust と C++ は PPSSPP で
  2 秒ずつ再実行し各 59.94 fps。20 秒の実験と 54 km の移動は PC 上のみで実施した。

### 公開前の再検証

別の一時ディレクトリに追跡ファイルを展開し、導入済み SDK を参照してオフラインで構築した。
当初 Rust の PBP と PRX にそれぞれローカルのソース位置が 21 箇所含まれたため、
コンパイラで仮想パスへ変更した。既存の実機転送分は個人用試験版として残し、上書きしない。
再ビルド後の各 build 直下の PBP と PRX 合計 19 ファイルからホーム・マウント先のパスを検出しなかった。

通常版の再生では転送版と 14 枚中 12 枚が一致。2 枚はデバッグ表示で空き KiB が 1 増え、
差は x=54〜58、y=70〜76 の 1 桁の範囲だけだった。自動飛行は 168 フレーム、
5,010,107 µs。専用 high 5 秒を 2 回測り、いずれも 33.66 fps。

クリーン構築と作業ツリーの成果物はシンボル名などが異なり、バイト単位では一致しない。
当初は未編集の終了画面を編集済みと比較したため背景が違った。入力を揃えて再試験し、
タイトル・探索・設置・保存・終了の 5 画面の一致と正常終了を確認した。

## 実機への移行

通常版の地形表示を確認後、PSPLink を維持した。開始時は外部給電・充電フラグあり、
残量 100%、4,150 mV、温度不明で 3 回一致。前回の 12% と異なるが信頼性は未確定。
今回のアプリ内の温度取得は負のエラー値。短い試験だけを使用する。
初回 10 回すべてでモジュールが消え、空きと最大連続領域が 57,655,296 B に戻った。
ridge の画面は頂点形式を変えてもバイト一致した。実機で高空の GE 待ちが大きいので、
画角と 512 m の遠景を維持しつつ描画前の面選択を比較する。

### 面の向きと高さ範囲

メッシュを方向と平面の位置で整列する。チャンク内の視点から裏側になる範囲を
二分探索で取り除き、連続区間をまとめる。遠景の視錐台判定は標本の最低・最高を使用。
ホストで全四角形の外積と比較した。描画リストの呼び出し数が 800 以上になったら
残りの詳細メッシュは一括描画に戻す。PPSSPP の build は 119 tick の最終フレームで
22,877 → 10,322 面、画像差は 5 画素。walk は 22,597 → 11,041 面、
ガイド帯を除いた差は 126 画素。目視で大きな穴は確認されなかった。

### 遠景の頂点共有と描画中の生成

1. 遠景パッチの全域が見える場合に、8×8 マスを行ごとに三角形ストリップで描く。
   16 bit の参照は 384 個から 158 個に減る。近景が重なるパッチには従来のマスクを使う。
   3 種類の距離でつなぎの退化三角形を除き、各三角形の位置、色、対角線をホストで照合した。
2. GU へ送信後、作業用のメッシュを最大 7 工程、14 ms を目安に進める。
   1 工程の途中で中断しない。GE の完了を待ち、次のフレームで交換する。
   編集で作業を無効化する場合と、交換前の描画頂点の内容とアドレスを試験した。

シード 7 の high 2 秒で PPSSPP は順に 44.96 → 57.95 → 58.45 fps。
最後の小さな差だけでは採否を判断できない。実機で最大補完数が 33 → 14 と減り、
GE 待ちも短縮したため両方採用。CPU 時間には並行作業も含む。GE 待ちは描画時間の一部だけを表す。

### 境界と外周の処理

接続面に使う高さを遠景の格子から参照し、高低差のない面を省いた。外側の予備帯だけを
1 フレーム 3 パッチから 1 パッチへ変更。必要な範囲に入ったら先に埋める。
負の座標、遠距離、予備帯更新中も新旧の高さが一致した。ホストの horizon 例は
512 m の更新と視錐台判定の p99 が 259 / 170 → 120 / 115 µs。1 km は
196 / 162 → 138 / 172 µs とばらついた。PPSSPP の high は 59.45 fps、
horizon と walk は 59.95 fps。256 m の試験にも描画中の生成を適用した。
PSP go の high は 59 枚中 2 枚が約 50 ms、残りが 34 ms 未満だった。
CPU の処理量と遠景補完の削減を確認して採用。描画距離と格子間隔は維持した。

### 建築後の RAM 内復元

シード 7 の build 2 秒で 9 回編集し 4 セルの差分が残った。計測後に壊れた第 2 世代を
飛ばして第 1 世代を復元し、112 B が全バイト一致した。一連の検査は PSP go で 6.249 ms、
PPSSPP で 4.118 ms。実機のファイルにはアクセスしていない。Python で失敗、
バイト数の不一致、処理時間 0、記録欠落を検出する。実機の編集反映は最大 55.962 ms。
全高さの再生成が 1 フレームに収まらないことがあり、局所更新の対象をさらに絞る。

### 建築時の高さ方向の局所更新

高さ 16 m ごとの更新対象を記録する。上下の境界を含むセルでは隣の面も更新し、
他は常駐中の頂点から作業用メッシュへ順に複製した。8 回の設置・除去の組で全体生成と
位置、色、向きによる選択、高さ、端の素材が一致した。負の座標、高さ 1 と 95 を含む。
PPSSPP の build 2 秒は変更前後の PNG が一致。最大反映時間が 8.997 → 3.599 ms。
PSP go の同じ入力で 9 回の反映が全て 1 フレームの処理に収まった。RAM 復元も一致し採用。

### 5 秒間の滑空と視野判定

実機の high で 5 秒のうち終盤に約 50 ms のフレームが集中した。視錐台の 6 平面を
毎フレーム 1 回だけ計算し、近景と遠景の接続面はチャンクごとに範囲判定し連続分をまとめる。
ホストでは箱の各頂点を直接変換する参照試験を追加した。horizon 例の 512 m は
視野内と判定した区画の合計 119,478 で一致、p99 は 120 / 115 → 71 / 98 µs。
実機では 640 B の追加領域で CPU の平均が 0.71 ms 減少、GE 待ちはほぼ同じ。
画面と処理量を確認し採用。終盤には描画量の多い区間で垂直同期に間に合わないフレームが残る。
撮影は別の短時間試験で実施した。中心欠落 0 でも近景から遠景への色と解像度の違いは見える。

今回の PSPLink 接続で短い単発試験 23 回がすべて成功した。毎回外部給電あり、
残量 100%、終了後の空き、最大連続空きとも 57,655,296 B。温度は取得できず、
長時間実機試験と再起動を避けた。実機ストレージへの保存は試験対象外。

### 統合版の再検証

実装 `02b2f32` で Rust debug / release 各 35 件、Python 15 件成功。
PPSSPP で通常版を 3 回起動して 14 画面を確認。建築後と再起動してロードした後の
PNG が一致した。仮想ストレージの 65,536 差分について、末尾の欠損時に正常な世代へ
戻ることと、他形式・巨大ファイルを保護することも確認した。海岸経路の飛行を
PPSSPP で再収録し、480×272、6 秒、180 枚、無音の動画をローカルに保存した。

追跡ファイルを別フォルダーに展開し、導入済み SDK でオフライン再ビルドした。
PBP と PRX のバイト列は作業ディレクトリの版と一致しない。通常版で同じ入力を再生し、
14 枚中 13 枚の PNG が一致。残りはデバッグの空き容量 53,274 / 53,275 KiB の
1 桁だけで、差は 21 画素。復元後の画面、終了、飛行テストの全カウンターが一致した。

## Phase 11

高空の衝突範囲外で足元のキャッシュを更新せず、地形充填は 18×18 の連続面を使った。
外周を含む全サンプルを元の参照と比較。CPU 時間と初期構築の短縮から採用。
垂直同期と GE 待ちが残り、1% Low は変わらない。起動前の空きと最大連続空きは
前回の待機時より 4,352 B 小さい 57,650,944 B。今回の開始時は 3 観測で安定し、
各試験後に同じ値に復帰。差の原因は不明。温度は引き続き欠測。

`python3 tools/automation/compare.py BEFORE AFTER --out results/reports/compare.html` に
個々の result.json と stdout.log があるディレクトリを渡す。条件違いは拒否。
平均 3%、1% Low 10% の悪化、50 ms 以上の割合の 3 ポイント増、欠落、生成拒否、
メッシュ 8 MiB 超過、実機メモリ未回復を調査対象として終了コード 1 で報告する。
