# Rust のジョブと所有権

[ライブラリ](../../../experiments/media-engine/psp-me-rs/lib.rs) は PSP 上で `no_std + alloc`。SC が確保し、同一 PRX 内の ME が借りて処理する。PC の [別スレッド版](../../../experiments/media-engine/psp-me-rs/host.rs) だけが std に依存する。

## 一つの API で比較する

```rust
use farcraft::terrain::Terrain;
use farcraft_me::{Cpu, Queue, worker::{Command, Task}};

let mut q = Queue::<Task, _, 4>::new(Cpu::default());
let task = Task::new(Command::new(Terrain::islands(7), -16, 0));
let ticket = q.submit(task, 100).ok().unwrap();
assert!(q.poll(0).is_none());
let r = q.poll(1).unwrap();
assert_eq!(r.ticket, ticket);
r.status.unwrap();
let vertices = r.buffer.data.vertices_ref();
assert!(!vertices.is_empty());
assert!(q.stop());
```

- `submit` は値を移動し、満杯、締切受付終了、ID 枯渇なら元の値を返す。世代と単調増加 ID の組で識別し、0 と最大値は通信のために予約する。ID は世代変更後も再利用しない。
- `poll(now)` は呼び出し元と共通の単調時計で期限を判定する。PSP の例は µs。投入順に空いたワーカーへ渡し、結果を最大 1 件返す。逐次版は呼び出し中に計算する。別スレッド版は 1 または 2 ワーカー、ME は 1 ワーカー。完了順を仮定せず ticket で照合する。
- 待機中はキュー、実行中はワーカー、回収後は SC が排他的に所有する。`cancel`、`change_world`、期限超過は採用を禁止する。実行中の計算を強制中断しない。`discarded` で確認可能。未処理なら直ちに回収でき、実行中なら応答後にだけエラー付きで回収する。
- `stop` は新規投入を閉じ、残件とバックエンドの停止応答を確認する。false の間は poll を続ける。`into_cpu` は停止成功時だけ同じ採番で CPU 版へ移る。停止不能なら元キューを保持し、ポインタを再利用しない。永久停止した ME の強制回収は未実装。呼び出し側の監視期限を超えたら試験を失敗にして隔離プロセスごと終了する。
- エラー時の buffer は再利用専用。描画に採用できるのは成功、現世代、期待したチャンクと編集版のすべてを満たすもの。本試作は同じキーの編集順を 1 ワーカーで保持する。複数ワーカーを使う本編ではキーごとの版も照合する必要がある。

## 共有領域とキャッシュ

[PPSSPP 用実装](../../../experiments/media-engine/psp-me-sys/ppsspp.rs) ではブートページ内の 8 ワードをスタック、入口、gp、コア ID、要求 ID、完了 ID、Task アドレス、終了状態に使う。SC が Box を生ポインタに変換し、ME だけが参照する。完了 ID が一致したときだけ SC が Box を再構築する。入力と出力は同じ所有単位内の別領域。volatile と sync で通知の前後を区切る。Rust 構造体をファイルや C との通信に流用しない。

C 試験は SC と ME の非キャッシュ別名、Rust 試験は PPSSPP のコヒーレントな主記憶を利用。前者は 64 B 整列、後者の Vec は 64 B 整列を保証しない。**sync や volatile だけでは実機のキャッシュは同期しない**。実機候補は別の転送実装とし、制御語、入力、出力を別々の 64 B 境界で確保する。範囲の端で別所有者の行を巻き込まない。SC が入力を書き戻して出力の汚れを解消してから引き渡し、ME が読み込む前に古い行を無効化する。ME は出力を書き戻してから完了を通知し、SC は出力を無効化してから読む。命令更新には命令キャッシュ管理も必要。GE に渡す最終頂点は SC が書き戻し、描画完了まで保持する。各操作の実効性と必要範囲は実機未確認。

## カーネルと命令

[ワーカー](../../../experiments/media-engine/me-worker/mod.rs) の Columns は Tile とバイオーム、Fill は 1 セルの外周付き断面を生成する。Occupancy は X 方向の 18 bit 行、Cull は 6 方向の 16 bit 行。Greedy は本編の Binary を直接呼ぶため内部でもマスクを作る。独立マスクは差分検査用である。Ao は上面の遮蔽係数、Vertices は UV、RGB565 と位置を展開。Chunk は実用比較用に Tile 生成から各断面の Mesh::append までをまとめる。Far は 64 m パッチの標高・色を共有し、8 m / 16 m 刻みで展開する。FarDirect は各頂点で再計算する対照。処理順とコマンドが一致しなければ Invalid、2,048 四角形を超えたら Overflow を返し、部分結果を公開しない。

|調査対象|実際の生成物|
|---|---|
|C の ELF|32 bit little-endian、MIPS2 / Allegrex EABI32、hard float single。worker に mfc0、sync、mult、mflo、cvt.s.w、mul.s、add.s、lwc1、swc1|
|Rust の ELF|mipsel-sony-psp、LLVM 23、MIPS2 O32、single-float。me_entry から Job::execute へ jal、Tile::generate / fill、Mesh::append、memset 等を確認。Terrain::ground に mult、mfhi / mflo、シフトと整数演算|
|ABI 境界|スタブは同じアセンブリ。各 PRX 内のエントリへ 32 bit のコア ID 一つを渡す。Rust と C の相互関数呼び出しは行わない|

`tests/audit.py` が ELF ヘッダーと代表 5 関数を確認し、results/me/audit.log に命令種と直接呼出先を残す。対象関数で VFPU ニーモニックや syscall を検出しなかった。間接呼び出しや全制御経路の証明ではない。rust-psp の cfg・非推奨 API 等とリンカーの abicalls 混在の警告が残る。ELF に panic_bounds_check、Vec 拡張、ランタイムが残る。ホストの確保回数試験では準備後の 55 処理で新規確保 0。全失敗経路の実機安全性は未確認。
