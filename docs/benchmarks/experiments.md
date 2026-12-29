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
