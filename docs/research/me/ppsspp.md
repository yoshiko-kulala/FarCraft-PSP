# ME-1 / ME-2　隔離と起動の検証

## 再現

Ubuntu 24.04.3。PSP GCC 15.2.0、PSPSDK 6958d67、Rust 1.102.0-nightly（995a63205、nightly-2026-12-15）、cargo-psp 0.2.10、PPSSPPHeadless v2.0.2 を再利用した。更新・インストールは不要。専用ブランチのルートで次を実行する。

```sh
nice -n 10 experiments/media-engine/verify.sh
```

既定の読取元は隣の FarCraft-PSP の .local。別の同構成のツール置き場は ME_TOOLS に指定できる。Rust の実バイナリを直接優先し、レジストリと rust-psp の psp ディレクトリを専用の .local にコピーする。オフラインで 2 ジョブまで。HOME、XDG、TMPDIR は専用の .local、Cargo target と PRX、逆アセンブルは build/me、ログと CSV、画像、index.html は results/me に入る。Headless は毎回新しい HOME、メモリースティックと NAND を作成し、終了後にその一時領域だけを片付ける。通信・デバッガ用ポートは開かない。実機ツールや既存の自動計測は呼ばない。

個別に確かめる場合はルートから次を実行する。

```sh
source experiments/media-engine/env.sh
cd "$LAB"
./build.sh
./rust.sh
./rust.sh --features stream
python3 tests/audit.py
python3 tests/ppsspp.py
```

## v2.0.2 の確認箇所

|ソース|確認点|
|---|---|
|[Core/CmdLine.cpp](https://github.com/hrydgard/ppsspp/blob/v2.0.2/Core/CmdLine.cpp)|`--me-core` を bool として解析し、指定時に設定を上書きして保存対象から外す。ヘルプには default false とある|
|[Core/Config.cpp](https://github.com/hrydgard/ppsspp/blob/v2.0.2/Core/Config.cpp)|[CPU] の EmulateMediaEngine の登録値は true。実際にオプション省略時にも ME 生成を観測した。対照試験では明示的に `--me-core=false` を指定|
|[headless/Headless.cpp](https://github.com/hrydgard/ppsspp/blob/v2.0.2/headless/Headless.cpp)|既定値を復元してから ApplyToConfig を適用。`--memstick` と `--nand` を個別指定できる。後者は flash0 の親|
|[Core/MIPS/MeCore.h](https://github.com/hrydgard/ppsspp/blob/v2.0.2/Core/MIPS/MeCore.h) と [実装](https://github.com/hrydgard/ppsspp/blob/v2.0.2/Core/MIPS/MeCore.cpp)|Wanted は POPS または設定有効の homebrew。PowerOn、KernelInit、RunFor、SetReset、SyscallDoesNothing を確認。通常の市販 PSP ゲームのコーデックは HLE。キャッシュ関連の一部 syscall は何もしない|
|[Core/HW/MMIO.cpp](https://github.com/hrydgard/ppsspp/blob/v2.0.2/Core/HW/MMIO.cpp)|ブートページの初期分岐、読出時の他 CPU 追従、書込時の命令無効化、非キャッシュ領域の扱い|
|[Core/HW/MeMMIO.cpp](https://github.com/hrydgard/ppsspp/blob/v2.0.2/Core/HW/MeMMIO.cpp)|sysreg のリセット、割込、mutex、DMACplus、DDR 等を部分的にモデル化。実キャッシュや全デバイスの再現保証はない|

[ed25f9c の変更](https://github.com/hrydgard/ppsspp/commit/ed25f9c43671e3bd2f247930bd812ec1f47081c4) を差分で確認した。6.61 配置のブートストラップと HLE で不在のスタブ相当を用意し、再開経路の eDRAM 復元、mtic による割込許可と保留中割込、ME 上の opcode 0x2C、sysreg と DDR flush の扱いを補う。MIST が FW を再開してタスクを呼ぶための変更で、FW 自体は付属しない。

## ファームウェアの境界

既存エミュレーターの保存先と同梱 assets、今回の NAND に該当イメージは見当たらなかった。PSP-1000 は `flash0:/kd/resource/meimg.img`、Slim 以降の選択は `flash0:/kd/resource/me_t2img.img`。MeCore.cpp の配置想定は 6.60 / 6.61。適合する正規の自己所有ダンプ、モデル一致、ローダーが受理する形式と展開サイズが必要。利用する場合も別の私有 NAND で扱い、今回の空 NAND 用プログラムとは併用しない。非公式配布物を取得せず、FW を Git に入れない。

## 何を成功としたか

1. C と Rust の各 PRX はエミュレーター照会を通り、ME がリセット保持中の場合に限って、空のエミュレーター用ブートページに自作スタブを置く。SC 側からワーカー関数を直接呼び出す経路はない。スタブが COP0 のレジスタ 22 を読み、専用スタックでエントリへ移る。SC は完了 ID と結果を検査する。
2. `--log --loglevel=4` に ME 作成（4096 KB eDRAM）と `so no ME firmware` の両方を要求。C ではワーカー内でも ID 1 を再読し、32 要素の整数配列と単精度積和を 32 回 × 2 起動で照合した。末尾の値は 380、636。停止応答後に仮想 ME をリセット保持に戻し、再起動した。COP0 Count は初期試行で 0 のままだったので計時根拠に使わない。
3. 無効時の同一 C PRX は最初の sysreg 読出しで PPSSPP が `Kernel mode only` とゲストの `SIGSEGV at bc10004c` を報告する。これを意図した負の対照とし、ME 生成や成功表示が出たら失敗とする。実機向けのフォールバック判定には使えない。
4. JIT と interpreter で C、Rust の 44 件、世代破棄と停止後の SC 切替を確認。最初の Rust 版は結果表示後にプロセスが残ったため、SC で明示的に終了するよう修正し、終了ログを必須化した。統合版は JIT で 9 条件を確認。要求した処理の成功、比較、停止、正常終了がそろって初めて合格とする。
5. 生ログは disabled.log、probe-{jit,interpreter}.log、rust-{jit,interpreter}.log、stream.log。stream.png は ME が生成し、SC が照合済みの地形頂点を俯瞰表示したもの。通常版のゲーム画面や実機画像とは異なる。
