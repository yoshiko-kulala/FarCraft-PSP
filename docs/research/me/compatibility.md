# 使用方式、互換性と第三者表記

## 候補の比較

|調査した版|ライセンス|確認内容と採否|
|---|---|---|
|[MIST 5c5743f](https://github.com/mcidclan/psp-media-engine-mist/tree/5c5743fcfbd237e43b40e783d314a1f8edbe1b60)|MIT、m-c/d 2026|既存の ME へのシステム要求を残す方針。custom-core に依存。ライブラリと poc-mist のビルドを確認。実行未確認|
|[custom-core c7ca195](https://github.com/mcidclan/psp-media-engine-custom-core/tree/c7ca195503b525f1695584bc651a14176f66a4f0)|MIT、m-c/d 2025|機種ごとの関数表と mapper、独自ライブラリ、VME 処理。関連アーカイブを生成。機種や FW ごとの前提が多い|
|[safe-task c4c6010](https://github.com/mcidclan/psp-media-engine-safe-task/tree/c4c60104b7fbf99929da3459cda663f9c7cc7a67)|MIT、m-c/d 2026|Classic / Mini / MIST の旧実装。保守終了、上流は MIST を案内|
|[cracking-the-unknown f921778](https://github.com/mcidclan/psp-media-engine-cracking-the-unknown/tree/f921778663f0c72d929006bacba9f7d0390de49f)|MIT、m-c/d 2026|VME、DMAC、H.264、命令と観測記録。算術ワーカーの必須依存にはしない|
|[libpspme a5d98eb](https://github.com/pspdev/libpspme/tree/a5d98ebc57032b05844d98e5479fb0a6754261e7)|MIT、pspdev 2024|ライブラリ、カーネル PRX、基本サンプルをビルド。調査版の module 本体は表示中心で、ビルドから ME 動作は判定できない|
|[MediaEngine 4037f58](https://github.com/pspdev/MediaEngine/tree/4037f58a04b0dd9ee3fabece7621a3131f455af2)|明示的な利用許諾を確認できず|Daedalus 由来という履歴。制御・待ち合わせの調査のみ。転載、リンク、配布を見送る|
|[PPSSPP v2.0.2](https://github.com/hrydgard/ppsspp/tree/v2.0.2)|主に GPL-2.0-or-later。個別ファイルも確認|外部プロセスとして使用。ソースやバイナリの同梱なし|

各プロジェクトのルートの LICENSE.md または LICENSE、README と対象コードを確認した。FarCraft の MIT 表記を維持し、これらのコードを製品や試験 PRX に取り込んでいない。将来 MIT コードを利用・再配布する場合は著作権表示と許諾文を保持し、組み込み PRX、SDK、推移依存を再確認する。PPSSPP のコードを取り込む場合は別途 GPL 条件の確認が必要。既存の rust-psp、PSPSDK、libm 等については [第三者表記](../../../THIRD_PARTY_NOTICES.md) を参照。

## MIST と独自起動の違い

[MIST の説明](https://github.com/mcidclan/psp-media-engine-mist/blob/5c5743fcfbd237e43b40e783d314a1f8edbe1b60/MIST.md) では、ME の FW を再開し、DMACplus を通して eDRAM 上のコマンド表に独自処理のアドレスを登録する。SC からのソフトウェア割込で処理を呼ぶ。通常のメディア処理を維持する意図があり、処理を長時間占有すると他のシステム要求やスリープの妨げになる。サンプルはカーネル側の補助を必要とする。今回の独自起動は空 NAND の PPSSPP のみを対象とし、通常 FW の再開・共存を実装していない。

上記の固定版を .local/src にリポジトリ名で配置済みなら、ルートから `experiments/media-engine/tests/upstream.sh` で外部ビルドだけを再試行できる。SDK の include/lib には書かず build/me/upstream に出力する。最初のリンクで SDK ライブラリの探索に失敗したため専用ビルドに検索先を明示した。生成した外部 PRX は起動しない。

## PSP go と PSPLink

MIST の README にある試験機は Slim と Phat。custom-core の Slim 以降用マッピングは PSP go での動作保証にはならない。cracking-the-unknown の README には Slim、6.61 Pro-C と PSPLink の併用記録があり、通常 EBOOT 起動と初期状態が異なる可能性も明記されている。[H.264 サンプル](https://github.com/mcidclan/psp-media-engine-mist/blob/5c5743fcfbd237e43b40e783d314a1f8edbe1b60/samples/h264-mist/README.md) も一部の PSPLink 版でスリープ後の sceIo に注意を促す。PSP go、常駐 PSPLink、FarCraft、ME を同時に使った実績は調査対象から確認できなかった。本研究で実機接続や共存試験は実施していない。
