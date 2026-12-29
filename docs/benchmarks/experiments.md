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
