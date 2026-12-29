# FarCraft PSP の Media Engine 研究

[ME-16〜29 の並列処理、画質、追加実験と再現手順](parallel.md)

ME-1 〜 ME-7 の基点は `72166d1`。通常版の engine をパス依存として読み、実装は [experiments/media-engine](../../../experiments/media-engine/) に限定した。実験の PRX は **PPSSPP 専用**。実機用の起動方式は未決定。

|段階|検証できたこと|境界|
|---|---|---|
|ME-1|Headless 2.0.2、空の NAND、独立した保存先|Sony の ME イメージなし|
|ME-2|C の配列、整数、単精度、停止と再起動|独自起動。MIST はビルドまで|
|ME-3|Rust `no_std` の SC と ME、完了通知、世代破棄、CPU への復帰|PPSSPP の共有 RAM を前提とする|
|ME-4|PC の逐次・別スレッド、障害、遅延、所有権|通信遅延は合成値|
|ME-5/6|地形、断面、面と頂点、遠景の比較|本編の描画・編集システム全体は対象外|
|ME-7|詳細 3 種 × 遠景 3 種。PPSSPP で 16,005 件の頂点列が一致、117 件の取り消しを確認|生成処理の統合試験。実機 fps は不明|

## ME-8 〜 ME-15　PPSSPP ONLY

[ゲーム統合試験の結果と再現方法](integration.md) を参照。研究ブランチで app と engine を d51cfdd に固定し、feature で本編に接続した。同期の 2,126 画面対が一致。非同期では滑空中に ME が近景 160 チャンクと遠景 76 パッチを生成した。詳細の出現時刻の差は残っている。

## 読み方

- [PPSSPP の再現手順と証拠](ppsspp.md) と [機種、方式、ライセンス](compatibility.md)
- [Rust API とバイナリ](rust-api.md) と [PC 計測](benchmarks.md)
- [本編への統合案](integration-plan.md) と [将来の実機試験計画](hardware-test-plan.md)

## プロセッサと制約

SC はメイン CPU。ME は音声・映像処理などに使われる第 2 の MIPS 系コアで、独立したレジスタ、実行位置、ローカル eDRAM と共有主記憶への窓を持つ。公開資料では両コアの基本クロックは同じとされる。周波数や処理能力を単純に加算しない。初期型の ME ローカル領域は 2 MiB、今回のエミュレーターの Slim 設定は 4 MiB。GE の表示用 VRAM と区別する。実機のモデル別可用量や FW が使う領域は未測定。

- 整数の加減算、シフト、比較、乗算、HI/LO、分岐、ロード・ストアを使う。COP0 は状態管理、COP1 は 32 bit の単精度用。倍精度命令や SC 用の VFPU 命令を前提にしない。ME の VME は別の信号処理系で、専用の移送命令 MTVME / MFVME がある。今回の地形は整数で計算した。
- SC の OS 呼び出し、スレッド、ファイル、GE、ロガー、一般アロケータは ME から呼ばない。SC がバッファを確保し、ME が専有して計算してから返す。実機のキャッシュは非コヒーレントとして設計する。詳細は [Rust API](rust-api.md)。
- PPSSPP は別のアドレス空間と命令状態で ME を動かす。SC が進んだ量に応じて後から ME のスライスを実行するため、ホストの 2 スレッド同時実行や実機メモリ帯域の模型には使えない。

参照した仕様は [PSP Developer wiki の ME](https://www.psdevwiki.com/psp/Media_Engine)、[PPSSPP の Allegrex 解説](https://www.ppsspp.org/docs/psp-hardware/cpu/allegrex-overview/)、[MeCore.h](https://github.com/hrydgard/ppsspp/blob/v2.0.2/Core/MIPS/MeCore.h)。公開資料の記述と、この実験で観測した値を分けた。

## フレーム計測の続き

- [ME-30〜41　VBlank 超過、照明移管、境界局所更新、追加計算の余力](budget.md)
