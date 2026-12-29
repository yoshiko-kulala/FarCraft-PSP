# FarCraft PSP

[English](README.md) ・ [環境構築](docs/development/setup.md) ・ [PSP go 接続手順](docs/hardware/psp-go.md)

FarCraft PSP は、PlayStation Portable 向けに独自のボクセルエンジンを研究するプロジェクトです。
Rust を第一候補とし、C++ を比較基準にします。対象は 64 MB の PSP-2000、PSP-3000、PSP go です。

Phase 0 の三角形描画を回帰テストとして維持しています。Rust で 7 種の固定シーンを描画し、PPSSPP で頂点形式などを比較できます。追加シーンの実機評価は未実施です。

[開発計画](docs/development/autonomous-plan.md) ・ [進捗](docs/development/progress.md) ・ [実験記録](docs/benchmarks/experiments.md)

## PC で試す

Ubuntu 24.04 x86-64、Git、Python 3.12、wget、Ubuntu 標準のパッケージ管理ツールを使用します。
空白のないパスに取得してください。依存は .local/ に展開し、既定の Rust やシェル設定を変更しません。

```bash
git clone https://github.com/yoshiko-kulala/FarCraft-PSP.git
cd FarCraft-PSP
./tools/setup/check_environment.sh
./tools/setup/install.sh
python3 -m unittest discover -s tests -v
python3 tools/automation/run_benchmark.py --target ppsspp --language rust --duration 2 --capture
python3 tools/automation/run_benchmark.py --target ppsspp --scenario ridge --mode i8 --duration 2 --capture
```

C++ 版は `--language cpp` に切り替えます。ビルドのみなら `./tools/setup/build.sh rust ppsspp 10`。
build/rust/ に PRX と EBOOT.PBP を出力します。PPSSPP は動作と描画の確認に使い、性能は実機で測定します。

## PSP go で試す

自作アプリを起動できる実機を使用します。ファームウェアの変更は行いません。
[接続手順](docs/hardware/psp-go.md) を読み、書き込み対象を確認してください。

1. udev ルールを確認し、ログイン中の利用者が使えるように設定します。
2. USB 接続で内蔵 SS のマウント先を確認し、`python3 tools/device/install_link.py "$MOUNT"`
   で新規の PSP/GAME/PVLINK へ配置します。既存ディレクトリがある場合は中止します。
3. 安全に取り外し、USB 接続を終了して本体メモリーから PSPLink を起動します。
   ケーブルはそのままで、別端末で `./tools/device/bridge.sh` を実行します。
4. ほかのクライアントを終了し、外部給電で接続を確認してから短い試験を行います。

```bash
python3 tools/device/status.py --live
python3 tools/automation/run_benchmark.py --target psp --language rust --duration 10
```

実行ごとに ID を割り当て、ログ、JSON、CSV を results/ に保存します。起動したビルド、フレーム時間、
終了、メモリの回復を検査し、異常時は停止します。応答がない起動・リセットは再送せず、実機を確認してください。
ブリッジはループバック、HostFS は専用フォルダーに限定し、信頼できるプログラムだけを実行します。

## 検証状況

PSP go で毎回異なる Rust の PRX を使い、1 秒の試験を **100 回連続で完走**しました。
垂直同期を待つ三角形描画の結果です。起動経路で空きメモリが変わるため、比較時には
[測定条件と限界](docs/benchmarks/phase-0.md) を参照してください。

[計画](ROADMAP.md) ・ [技術調査](docs/research/engine.md) ・ [トラブル対処](docs/troubleshooting/phase-0.md) ・ [変更履歴](CHANGELOG.md)

## ライセンス

[MIT](LICENSE) © 2026 yoshiko-kulala。外部 SDK、ライブラリ、ツールは[第三者表記](THIRD_PARTY_NOTICES.md)を参照してください。
既存ゲームのコード、市販素材、ファームウェアは含みません。
