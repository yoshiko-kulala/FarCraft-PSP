# research/me-hardware 専用規則（以下の一般手順より優先）

- 4342b9813ac8f85ba7b7eff0635bfa404237658c を基点とする独立 worktree。作業、生成物、仮想メモリースティック、ログ、キャッシュはこの worktree に限定。既存ツールチェーンは読み取り専用。
- **全段階オフライン試験のみ**。実機、USB の列挙や状態取得、PSPLink、pspsh、実機用 MCP、既存ブリッジ、HostFS へ接続・アクセスしない。機器への転送や起動、リセット、設定変更、他セッションの操作を行わない。公開テキスト資料の調査と指定先 Git 操作のみ外部通信を許可。
- 実行前にツールのソースを確認する。既存の setup、device、通常の自動化は実行しない。PPSSPP ONLY と NOT TESTED ON HARDWARE / DO NOT DEPLOY を隔離する。停止不明での再送・解放・自動復旧は禁止。
- 通常版と ME 研究版には書き込まない。公開は秘密情報、差分、権利、混入物を検査したテキストだけ。通常 push の宛先は origin の refs/heads/research/me-hardware に限定する。以下の実機手順、他ブランチへの push 手順は無効。

---

# FarCraft PSP  作業ガイド

- 文書は日本語。Rust を中心に独自の探索・滑空・建築デモを開発する。既存ゲームの実装や素材は取り込まない。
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

## Phase 0.9 以降

- 再開時は docs/development/ の autonomous-plan.md、progress.md、known-issues.md、
  decisions.md、Git 履歴と未コミット差分を確認する。利用者の変更は保持する。
- 各段階で固定条件の比較、単体試験、ビルド、PPSSPP、可能なら実機、画面の確認を行う。
  失敗・採否を docs/benchmarks/experiments.md、数値を scoreboard.md に残す。進捗と検証待ちも更新する。
- 実機不在や性能目標未達でも独立した作業を続ける。段階ごとの承認待ちは不要。
  Phase 0 のサンプルと試験を維持する。生ログやバイナリはローカルに限定し Release を作らない。
- 通常は自己解放し reset を使わない。給電なし、残量不明・10% 未満、2 段階連続低下、
  取得温度 45°C 以上、通信異常、発熱などで実機試験を止める。電源・温度の信頼性が
  確認できるまで無人長時間負荷は禁止。既存セーブを使わない。

## PSPLink を維持する実機試験

- 実機は常駐中の PSPLink を維持する。手動操作を前提にしない。psp_reset、再起動、
  XMB への遷移、USB ストレージへの切り替え、フックや常駐モジュールの追加・解除をしない。
  既存ブリッジを止めず、二重起動しない。接続が不明なら読み取り専用で状態を確認する。
- 給電と安全条件の確認後、自己解放を検証した PRX の短い単発試験だけを行う。
  PSPLink から通常版 PBP や XMB へ戻る PRX は実行しない。例外、終了不明、容量の未回復、
  給電や温度の異常時は再送せず、実機を停止対象としてホスト側の開発を続ける。

## Phase 11〜30

- 再開時に docs/development/status.md と backlog.md を確認する。基準版は 9a4fe26。
- 通常操作に組み込んだ機能と、独立試験で確認した機能を区別する。既存セーブを実験に使わない。
- PC と PPSSPP の試験を継続し、温度欠測の実機を長時間稼働させない。通信試験は実機から分離する。
