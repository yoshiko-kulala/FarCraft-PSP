# HW-05　Rust・C・MIPS の呼び出し規約

**NOT TESTED ON HARDWARE / DO NOT DEPLOY**

当面は [独立した整数ワーカー](../../../experiments/me-hardware/abi/worker.rs) のみを検査対象とする。Rust と C の呼び出し境界を ME 内部に設けず、プロセッサ間は明示した固定幅データで接続する案を採用した。PSP go での起動・停止、スタックの設定や物理配置は未解決である。

## 警告を二つに分けて再現

1. **ME-41 の Rust リンク時の警告**。今回の PPSSPP ONLY 版ビルドログでは `linking abicalls code with non-abicalls code` の 92 行すべてが `farcraft_psp.rustc_link_symbols.rcgu.o` を相手としていた。この中間ファイル自体は通常ビルドで消える。[C を含まない最小例](../../../experiments/me-hardware/abi/symbols.rs) を同じターゲットでコンパイルし、`-Csave-temps` で中間物を保持、`-Clink-arg=-r` で再配置可能オブジェクトのみを生成した。同じ警告が再現した。コードを持つ入力は `0x10001005`、補助入力は `0x10001000` で、双方 O32。後者はシンボル表と文字列表のみで命令も割り当て対象セクションもない。リンク後のフラグは `0x10001001` になり、CPIC ビットが落ちる。最小例には意図的に `module_start` が無く、その警告も `lld.txt` に記録した。この観測で説明できるのは上記の警告であり、ME-41 の全呼び出しが安全との証明にはならない。
2. **C を既定の EABI32 で連結した場合の不整合**。Rust の `extern "C"` は選択中のターゲット上の C 規約となる。この試料では Rust が O32 で、PSP GCC の既定が EABI32。GNU ld は混合に対して `ABI mismatch` で終了した。C を O32 に合わせると連結できるが、`abicalls` の違いは残る。両者を同じ原因として扱うと、実際の引数の食い違いを見逃す。

### 条件と実測値

基点 4342b98。rustc 1.102.0-nightly（995a63205、LLVM 23.1.7）、PSP GCC 15.2.0、GNU Binutils 2.44。Rust の `mipsel-sony-psp` は 32 bit little endian、`llvm-abiname=o32`、`cpu=mips2`、`+single-float`、`relocation-model=static`。生成物に CPIC があるため、static という設定だけで abicalls 無効とは判定しない。

|対象|入力フラグまたは再配置|結果と判断|
|---|---|---|
|Rust 単体|`0x10001005`、O32 CPIC|警告なし。整数のリーフ関数で外部参照なし。独立性検査に採用|
|[アセンブリ中継](../../../experiments/me-hardware/abi/relay.S) ＋ Rust|中継は `0x10a21005`。`j worker_step` と遅延スロットの `nop`|警告なし。`R_MIPS_26` が必要。引数変換、スタック確保、起動の機能はないため省く|
|C 既定 `-G0` ＋ Rust|`0x10a23001`、EABI32|ABI 不一致で拒否。出力 ELF なし|
|C `-mabi=32 -G0` ＋ Rust|`0x10a21001`、O32 non-abicalls|リンク成功。混在警告が残るので採用しない|
|上記 C に `-mabicalls -fPIC` を追加|`0x10a21007`、PIC CPIC。`R_MIPS_CALL16`、`GOT16`、`JALR` が各 3 件|リンク警告なし。`_gp_disp`、`t9`、`gp`、32 B の GOT が必要。再配置と呼び出し元の保証がなく保留|
|C O32 `-G8` のみ|`R_MIPS_GPREL16` 3 件|小データ領域への `gp` 相対参照が発生。`-G0` と比較するオブジェクトのみ|
|C O32 non-abicalls ＋ Rust `+noabicalls`|Rust が `0x10001001` に変化|連結できても rustc が未認識・不安定な機能と警告するため採用しない|

### 実際の引数とスタック

[probes.c](../../../experiments/me-hardware/abi/probes.c) と [probes.rs](../../../experiments/me-hardware/abi/probes.rs) は互いに相手側の関数を参照する。`psp-objdump -drC` で呼び出し元の書き込みと受け側の読み取りを照合した。下表はこのシグネチャと今回の最適化での観測結果。

|引数、返り値|Rust O32 と C O32|C EABI32|
|---|---|---|
|`u32` 六つの XOR|`a0..a3` と `16(sp),20(sp)`。戻りは `v0`|`a0..a3,t0,t1`。戻りは `v0`|
|`(f32,u32,f32) -> f32`|`$f12,a1,a2`。`mtc1` で末尾を浮動小数点レジスタに移す|`$f12,a0,$f13`。双方の結果は `$f0`|
|`(Triple,u32) -> Triple`、Triple は 12 B|返却先は `a0`、入力 3 語が `a1..a3`、追加値が `16(sp)`|返却先は `a0`、入力のポインタが `a1`、追加値が `a2`|
|相互呼び出し関数のスタック減算|Rust 56 B、C 72 B、C PIC 80 B|C 48 B|

観測した減算はすべて 8 B の倍数で、Rust のデータレイアウト末尾は `S64`。新しい入口には呼び出し時のスタック整列、引数領域、`ra` の保存、再配置方式、`gp` と `t9` の規約を固定する必要がある。共有データの 64 B 整列は別の条件である。PC のネイティブビルドでは 4 入力で C → Rust、Rust → C を検査し、C 側で確保した整列済み Frame の世代拒否、桁あふれ、隣接語の保存も確認した。MIPS の混合 ELF の動作は未検証。

## 配置と接続

Rust 組み込みのリンクスクリプトは `ENTRY(module_start)`、`.text` の開始が 0、`--emit-relocs --nmagic`、PSP スタブとモジュール情報を配置し、`.MIPS.abiflags`、`.reginfo`、`.pdr` を破棄する。SDK の `psp/sdk/lib/linkfile.prx` にも同じ入口、基点 0 と PSP 固有の再配置節がある。今回の [解析用スクリプト](../../../experiments/me-hardware/abi/analysis.ld) は `.text` を仮想オフセット `0x1000` に置き、ELF エントリをロード対象外の 0 に固定した。モジュール情報、起動処理、転送機能は含まない。検査用 ELF は実行権限を外し、非ロード節 `.warning` に表題の注意を埋め込んだ。

|検査用 ELF|.text B|PT_LOAD の合計 B|使途|
|---|---:|---:|---|
|worker.elf|112|160|整数、固定長配列、世代判定|
|relay.elf|128|152|ジャンプ命令と再配置。`.reginfo` がロード対象外なので総量は小さくなる|
|mixed-o32.elf|720|784|O32 混合の命令比較|
|mixed-pic.elf|800|896|GOT、`gp` 依存の比較|
|mixed-flat.elf|720|784|未安定オプションの比較|

PT_LOAD には詰め物を含み、フレーム、実際の配置制約、ローダー、スタック、キャッシュ維持領域は含めていない。各 ELF の SHA-256、セクションと必要条件は `results/hw/abi/manifest.json` の `links` を参照。全件で起動無効、停止未実装、PSPLink 共存未確認、投入不可。

独立ワーカーには 192 B の `repr(C, align(64))` のテスト領域を使う。先頭 64 B は識別子・世代・長さ・加算値・予約語、次の 64 B は入力 16 語、末尾 64 B は出力 16 語。C と Rust の双方がサイズ、整列、オフセットをコンパイル時に検査する。参照、コンテナ、関数ポインタは領域に入れない。`worker_step` の `&mut Frame` は所有権を取得済みのローカル引数に限定する。実機向けに接続する際は受け側が範囲・整列・全領域の初期化・排他・書き戻しを確認してからローカル参照を作り、完了を確認できない領域を再利用しない。この小試料は [共有領域の設計](cache-coherency.md) とは独立しており、ゲーム用 Wire との接続は未実装である。

[再現方法・命令と経路の検査](static-analysis.md)
