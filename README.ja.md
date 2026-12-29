# FarCraft PSP

[English](README.md) ・ [環境構築](docs/development/setup.md) ・ [PSP go 接続手順](docs/hardware/psp-go.md)

Tideglass 諸島の森を歩き、川沿いの谷を滑空し、9 枠のホットバーで建築する技術デモです。新規ワールドにはヤシの砂浜、砂漠の双峰、地下の鉱脈があります。
Rust で独自に開発したボクセルエンジンを使い、64 MB の PSP-2000、PSP-3000、PSP go を対象にしています。

PPSSPP でデモを確認しました。PSP go では XMB から地形を表示し、PSPLink で歩行、滑空、建築、RAM 内の復元を検証しました。
高度 200 m、30 m/s、遠景 512 m の 5 秒間の滑空は実機で平均 29.08 fps でした。
ファイルの復旧は PC と PPSSPP で確認済みです。PSP go の本体メモリーへの保存は未検証です。
ファームウェア、市販素材、ビルド済み実行ファイルは同梱していません。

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

PSP go は USB 接続中に `lsblk -o NAME,MODEL,SIZE,FSTYPE,MOUNTPOINT` で内蔵 **SS** を確認します。
マウント先を MOUNT に設定して `python3 tools/device/install_link.py "$MOUNT" --demo` を実行すると、
機種と転送ファイルを照合します。既存フォルダーがあれば中止します。PC で安全に取り外し、
USB 接続を終了して **ゲーム → 本体メモリー → FarCraft PSP** を起動します。通常起動に PSPLink は不要です。

## 操作方法

| 操作 | ボタン |
|---|---|
| 移動、視点 | アナログ、□ / ○ で左右、△ / × で上下 |
| 走る、ジャンプ | L、R |
| 滑空、翼を閉じる | 方向キー上。アナログで操縦、R で加速、L で減速 |
| 建築、探索に戻る | 方向キー下。左右で素材変更。L で除去、R で設置。長押しで連続編集 |
| ポーズ、操作ガイド | START。上下で選択、× で決定 |
| 自由飛行 | FREE FLIGHT を選択。建築解除中は R で上昇、L で下降 |
| 持ち物 | 建築中に SELECT。方向キーで選び、△ で向き、× で使用中の枠に割当、○ で取消 |
| デバッグ表示 | 探索中に SELECT |
| 上下反転 | ポーズの LOOK SPEED で △ |
| 終了 | START → 上 → × |

**終了前に手動で保存してください。** ポーズから SAVE WORLD を選び、SAVED AND VERIFIED を待ちます。
次の起動時に WORLD で左右を押して枠を選び、 × を 2 回押すと復元します。未保存の変更は消えます。
本体メモリーが使える場合は本体、その他ではメモリースティックの `PSP/FARCRAFT_DEV/` に
3 ワールドを各 2 世代保持します。WORLD で空き枠を選び、△ で 6 候補からシードを選んで □ を 2 回押すと新しく始められます。新規作成後も手動保存が必要です。差分上限は 65,536 セルです。

FLIGHT TEST は別のワールドで高度 200 m、30 m/s、遠景 512 m の経路を 5 秒間飛びます。
給電、残量、発熱を点検して外部給電下で見守り、必要なら START で中止してください。
水面は固定で、遠くの建築物は詳細地形の範囲に戻ると再現されます。[詳しい操作](docs/controls.md)

## 実機なしで検証する

```bash
source tools/setup/env.sh
(cd engine && cargo test --locked --release)
python3 -m unittest discover -s tests -v
python3 tools/automation/check_demo.py
python3 tools/automation/check_saves.py --changes 65536
python3 tools/automation/run_benchmark.py --target ppsspp --scenario glide --mode high --duration 5 --repeat 3
```

通常版 PBP にボタン入力を送り、建築、保存、再起動、復元、飛行、終了を確認します。
結果は `results/` に残ります。従来の三角形試験には `--scenario hello --language rust`
または `--language cpp` を使います。PSP go で 1 秒の Rust 三角形試験を 100 回連続で完走しました。
エミュレーター上の時間から実機性能は判断できません。

[計画](ROADMAP.md) ・ [進捗](docs/development/progress.md) ・ [性能比較](docs/benchmarks/scoreboard.md) ・ [実験記録](docs/benchmarks/experiments.md) ・ [実機試験](docs/benchmarks/phase-0.md) ・ [残課題](docs/development/known-issues.md) ・ [変更履歴](CHANGELOG.md)

## ライセンス

[MIT](LICENSE) © 2026 yoshiko-kulala。外部 SDK、ライブラリ、ツールは[第三者表記](THIRD_PARTY_NOTICES.md)を参照してください。
