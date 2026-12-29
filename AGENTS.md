# FarCraft PSP  作業ガイド

- 文書は日本語。Phase 0 の対象は開発・検証環境。既存ゲームの実装や素材は取り込まない。
- Git は作業単位で保存する。MIT の表記を維持する。公開前に差分と履歴を確認し、まとまりごとに origin の main に通常の push を行う。
- SDK、取得したソース、絶対パスを含む設定は .local/ に、成果物は build/ に、
  実測・キャプチャは results/ に隔離する。秘密情報、端末 ID、個人名、マウント先を記録しない。
- システム設定や Rust の既定値は変更しない。実機は USB モードと対象領域を確認する。
  既存データを上書きせず、FW、プラグイン、flash、クロックを変更しない。
- HostFS は専用ディレクトリ、通信はループバックだけに限定する。pspsh と MCP は排他で使う。
  応答が不明な起動・リセットを再送しない。電源や発熱に異常があれば停止する。
- 検証済みの範囲を記載する。エミュレーター、模擬試験、実機の結果を区別する。

## 継続手順

1. README.ja.md と docs/benchmarks/phase-0.md を読み、`git status -sb` を確認する。
2. `./tools/setup/check_environment.sh` で環境を調べる。初回は `./tools/setup/install.sh`。
3. `python3 -m unittest discover -s tests -v` を実行し、両言語を
   `python3 tools/automation/run_benchmark.py --target ppsspp --language rust --duration 2 --capture`
   と同じ形式で実行する。ビルドだけなら `./tools/setup/build.sh cpp psp 10`。
4. docs/hardware/psp-go.md を参照し、PSPLink 起動後に `./tools/device/bridge.sh` を別端末で実行。
   `python3 tools/device/status.py --live` で電源と partition 2 を確認し、短い実機試験を先に行う。
   psp_reset 後は使用可能容量が変わり得る。測定値を異なる構成間で混ぜない。
5. README.md は英語、README.ja.md は日本語で内容を揃える。新規依存のライセンスと
   THIRD_PARTY_NOTICES.md を確認する。コミット前に `git diff --cached --check` と
   `git diff --cached --stat` を確認する。履歴の書き換え、force push、バイナリの公開は行わない。
