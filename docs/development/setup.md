# FarCraft PSP  Ubuntu 24.04 での再構築

## 検証した環境

初期調査時は Ubuntu 24.04.3 LTS、Linux 7.0.0-44-generic x86_64、Ryzen 5 3500U
（4 コア 8 スレッド）、RAM 約 12 GiB、空き約 422 GiB。Python 3.12.3、Git 2.56.0、
libusb 1.0.27、usbutils 017、Codex CLI 0.179.0 が利用可能だった。
GCC/G++、CMake、Make、Ninja、Rust、Zig、PSPDEV、PPSSPP は PATH 上になかった。
既存の MCP 設定に PSPLink はなかった。USB は PSP go、Bluetooth とルートハブを確認。
PC 名や USB シリアル、既存のゲーム名、個人設定は記録しない。

## 手順

Ubuntu 24.04 amd64 の通常のデスクトップ環境を想定する。
Python 3.12、Git、Bash、apt、dpkg、wget、tar、gzip、util-linux、CA 証明書が必要。
空白のないパスにチェックアウトし、リポジトリ直下で実行する。

```bash
./tools/setup/check_environment.sh
./tools/setup/install.sh
./tools/setup/check_environment.sh
python3 -m unittest discover -s tests -v
```

Ubuntu のパッケージを apt で取得し、dpkg-deb で .local/sys に展開する。
sudo やログインシェルの変更は行わない。apt のパッケージは OS の更新状況に依存する。
固定した SDK 等は SHA-256 を照合してから展開する。取得物の不一致時は配布元を確認する。
PSPLink MCP の上流テストは一時的なローカルソケットを使うためネットワークを一切許可しない
サンドボックスでは失敗する。実機は不要。最初の Rust ビルドには crates.io への接続も必要。

繰り返しのビルドには以下を使う。引数は言語、実行先、秒数（1〜60、既定 10）。
通常のシェルにツールだけを読み込む場合は `source tools/setup/env.sh` を実行する。

```bash
./tools/setup/build.sh cpp ppsspp 10
./tools/setup/build.sh rust ppsspp 10
./tools/setup/build.sh rust psp 10
```

出力は build/言語名/ の pvhello.prx と EBOOT.PBP。psp は PSPLink 専用で、
実行後に自分のモジュールを解放する。ppsspp は XMB へ戻るビルドで、常駐環境には投入しない。
同じ言語を再ビルドすると出力が切り替わる。専用の通常起動試験は [接続手順](../hardware/psp-go.md) を参照。

## 取得元と選定

| 構成 | 検証版・リビジョン |
|---|---|
| Ubuntu のローカル展開 | GCC/G++ 13.3.0、CMake 3.28.3、Make 4.3、Ninja 1.11.1、pkgconf 1.8.1、Jansson 2.14、libpng 1.6.43 |
| [PSPDEV](https://github.com/pspdev/pspdev/releases/tag/v20261203) | Ubuntu x86_64 版、build.txt の pspdev は 99dee465c534679f16cc7e0d9fc6a5b92d759d7d |
| [PSPSDK](https://github.com/pspdev/pspsdk/tree/6958d673dc3f52e90c52e8f45ab079ec2941a04a) | 6958d673dc3f52e90c52e8f45ab079ec2941a04a、psp-gcc / psp-g++ 15.2.0、binutils 2.44 系 |
| [PSPLink](https://github.com/pspdev/psplinkusb/tree/48569aaabd685356cefe653d0b54d62d5b892f5f) | 4.0.1、48569aaabd685356cefe653d0b54d62d5b892f5f。PSPDEV 同梱の 609e014a には MCP 実行ファイルがないため同じソースで両端を再構築 |
| [Rust](https://static.rust-lang.org/dist/2026-12-15/channel-rust-nightly.toml) | rustup 1.29.4、nightly-2026-12-15、rustc 1.102.0-nightly (995a63205)、rust-src、mipsel-sony-psp |
| [rust-psp](https://github.com/overdrivenpotato/rust-psp/tree/dced052df3a85cdd2de18f15d8bfbf809129c766) | dced052df3a85cdd2de18f15d8bfbf809129c766 の psp 0.3.14 と cargo-psp 0.2.10。アーカイブを path 依存として参照 |
| [PPSSPP](https://github.com/hrydgard/ppsspp/releases/tag/v2.0.2) | v2.0.2 anylinux x86_64 AppImage 内の PPSSPPHeadless を利用。FUSE 不要 |

[PSPDEV の案内](https://pspdev.github.io/) に沿い、psp-config で SDK を参照し psp-cmake と
Ninja から非暗号化 PRX と PBP を作る。C++ 側はヒープ 256 KiB に制限する。
PSPLink では newlib の後始末を通して最終終了処理だけを自己解放に置き換える。

Rust は PC 全体の rustup に依存しない。cargo-psp は build-std で core / alloc 等を構築する。
2026-10-01 は同ツールの最低日付判定で拒否された。crates.io の psp 0.3.14 は
新しいコンパイラで sqrtf32 / truncf32 を解決できないため、修正の入った上記ソースを使う。
SDK の bootstrap に関する cfg 警告と MIPS の abicalls 混在警告は残る。
ビルド、実機、エミュレーターの確認範囲はこのサンプルに限る。

- 本家は no_std、alloc、panic_unwind、GU/GUM、VFPU を提供する。OS の領域割り当てを使うため、
  毎フレームの小さなヒープ確保を避け、計測用配列と文字列を先に確保する。終了前に Drop で解放する。
  SDK の panic 捕捉で END が送られない場合や割り当て失敗時はホストのタイムアウトで検知する。
- [AndrewAltimit 版](https://github.com/AndrewAltimit/rust-psp/tree/9a6500f5597b532e41d8274a02a98b8ff4b5a09a)
  は Rust 2024、任意の std、カーネル対応などを掲げ、CI は nightly-2026-04-13 を指定する。
  同名クレートを混用しない。今回こちらの実機比較は行っていない。
- [PPSSPP Headless](https://github.com/hrydgard/ppsspp/blob/v2.0.2/headless/README.md)
  はソフトウェア描画で EBOOT.PBP を実行し、stdout、終了コード、PNG を検査する。
  画面の有効幅は 480、保存画像にはストライドの余白があり 512×272。実機キャプチャは 480×272。
  GUI やエミュレーターでの速度を実機試験の条件には含めない。

## 任意の Zig 実験

`./tools/setup/zig.sh` は [Zig-PSP](https://github.com/zPSP-Dev/Zig-PSP/tree/1b43abfcf032777ecb4102533eef3110a2537014)
の 1b43abfcf032777ecb4102533eef3110a2537014 と [Zig 配布元](https://ziglang.org/download/)
の 0.18.0-dev.2036+f914f9f60 を使用する。README と build.zig.zon が示すバージョンは異なる。
後者の最低版以降の開発版で構文と Io API が変わったため、取得した SDK の作業コピーに限り
bitpack、readAllocAll、net_accept に対応する変更を加える。開発版の配布 URL は将来失効し得る。
初回はビルドツールの生成だけでも数分かかる。SDK 同梱の Hello World の PRX / PBP 生成までを確認し、
実機での動作、通信 API、性能は未検証。標準の Rust / C++ 構築には不要。

## 本編と統合試験

```bash
source tools/setup/env.sh
(cd engine && cargo test --locked && cargo test --locked --release)
./tools/setup/demo.sh 7
python3 tools/automation/check_demo.py
python3 tools/automation/check_saves.py --changes 65536
(cd engine && cargo run --release --locked --example journey)
```

app は PSP、engine は PSP とホスト共通のロジック。ビルド用コマンドは同じ出力先を使うため
順番に実行する。demo.sh は通常起動向けの MEMSIZE=1 と開発用識別子 FCRT00001 を指定する。
build/demo/EBOOT.PBP と build/demo/farcraft-psp.prx の終了処理は異なる。check_demo.py は
シード 7 を再ビルドし、PPSSPPHeadless の時刻指定入力で起動、建築、保存、終了、
再起動、ロードと画像一致、飛行テスト、デバッグ表示、手動滑空を確認する。
check_saves.py は専用の仮想ストレージに限って破損と復旧を模擬する。

任意の動画は FFmpeg と libx264 が使える環境で
`python3 tools/automation/record.py coast --duration 6` を実行する。
ゲーム内の実フレームを生成して results/videos/ に無音の MP4 を出力する。

## ビルド成果物のパス

Rust はパニックの発生場所にソースの絶対パスを含める場合がある。build.sh では
`--remap-path-prefix` でチェックアウトと SDK を仮想の /farcraft 以下に置き換える。
検証時は PBP 全体を調べ、現在のホーム、リポジトリまたは SDK の実パスが残っていれば拒否する。
ビルドログと過去の成果物はローカル専用。バイナリ公開前には別途第三者表記を確認する。
