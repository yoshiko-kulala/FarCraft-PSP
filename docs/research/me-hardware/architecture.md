# HW-04　共通データと実行環境の境界

**NOT TESTED ON HARDWARE / DO NOT DEPLOY**　ME-41 の計算と、特定の実行環境に結び付く起動・停止を分離した。

```text
ゲーム用計算   Terrain → Tile → Section → Mesh / AO → skylight
                                  Horizon → FarVertex
                     ↓ 同一のエンジン関数
PC            CpuBackend   ← 結果照合 →   HostMockBackend
                └────────  Wire v1  ─────────┘
                             │ 整数・配列・遠景・近景
PPSSPP ONLY    親CPU → 専用リング → PpssppMeBackend → 仮想ME
実機候補       HardwareMeBackend = Disabled（起動部なし）
               HW-T00 CPU専用      HW-T01〜10 起動拒否
```

## 境界ごとの責務

|実行先|実装|できること|越えない境界|
|---|---|---|---|
|CPU|[Controller](../../../experiments/me-hardware/src/model.rs) の CpuBackend|CPU が所有したまま即時計算し同じ形式で回収。停止不能の共有領域を使わない|通常ゲームは基点の CPU 経路を保持し、PPSSPP で単独実行|
|PC 模擬|HostMockBackend|1〜4 枠、ホストが進行を明示、故障注入、異なる完了順、GE 貸出と返却|実機の命令・バス特性を推定しない|
|エミュレータ|[PpssppMeBackend](../../../experiments/me-hardware/emulator/src/main.rs)|ME-41 の PPSSPP 用転送を専用 crate からだけ参照。内部ペイロードは [Wire](../../../experiments/me-hardware/src/lib.rs)|外側の記述子のポインタ、起動スタブ、終了手順は PPSSPP 専用|
|実機|HardwareMeBackend::disabled と [別ビルド](../../../experiments/me-hardware/candidate/entry.c)|0 枠。初期化は Unavailable。CPU の起動・終了候補だけを独立リンク|機種判別や特権処理、ME 操作を実装しない。実行時フラグで解除不可|

Controller は capabilities、initialize、submit、poll、cancel、drain、shutdown、health、statistics を提供する。step と inject は PC での進行・異常試験用。PPSSPP の実転送は基点の Backend と Ticket を使い、prepare / execute / read の計算・検証契約を共有する。PC の停止証跡をエミュレータから捏造するアダプタは設けていない。CPU と模擬側は別々のセッション番号を払い出す。

## 生成と公開

- 整数と 64 要素配列は折り返し演算 3x+1。遠景は 64 m パッチ、格子間隔 8 / 16 m、256 / 64 頂点。色と座標を 8 B に符号化する。
- PC と PPSSPP の新形式の近景は 18×18 列の外周込み生成、セクション、Binary Greedy Meshing、AO、未編集時の天空光を同じ engine で実行。最大 2,048 四角形。ME-41 の固定経路にある編集はローカル (8,32,8) の材質 15。編集時の最終照明はゲーム側の責務。全編集履歴や任意の光源分布をワイヤに載せたわけではない。
- 作業用 Scratch（Work と Vec を含む）はプロセッサごとに起動前に確保する。PPSSPP は仮想 ME の専用ポインタを静的に保持し、CPU のものとは別にする。仮想コアの停止確認後にのみその作業域を破棄する。転送対象は固定長の整数列であり、入力も出力も位置と長さが固定枠内に収まる。独立 ABI 試験の Frame は別スキーマ。Frame の単体合格は Wire やゲームの MIPS 到達性の証明にならない。
- 共有状態の commit は CPU 側だけ。未完了の所有権を移さず、取消後も返答を検査してから破棄。GPU 相当の借用中は再使用を禁止する。実機での安全な割当先と停止証跡が確定するまで、この規約を実機アドレスに接続しない。

## ビルド境界

実機候補は C 1 ファイル、PSPSDK のエクスポート定義、モジュール情報とユーザー向けインポートだけでリンクする。Rust の PPSSPP 用 crate、起動アセンブリ、通常の C ランタイムはない。T00 の 6 インポートを許可リストで照合し、T01〜10 ではインポートとストア命令を拒否する。無効段階を有効化する機構は含まない。UI、セーブ、世界の確定処理と A・B のビルド設定に変更はない。
