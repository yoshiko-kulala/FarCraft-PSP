# HW-16　次回 Codex への引継ぎ

**NO-GO　NOT TESTED ON HARDWARE / DO NOT DEPLOY**

最初にこの worktree の [専用規則](../../../AGENTS.md)、[判定](readiness.md)、[共存監査](psplink-compatibility.md) を読む。research/me-hardware だけで作業する。基点 4342b9813ac8f85ba7b7eff0635bfa404237658c を動かさない。実機、USB、PSPLink、HostFS、MCP、既存ブリッジは読み取りも含めて対象外。許可範囲を変える明示の指示がなければ、従来の実機確認・自動化手順を起動しない。

## 再現

Linux x86-64、既存の PSPDEV / PSPSDK、Rust nightly-2026-12-15 と rust-src、オフラインの Cargo レジストリ、cargo-psp、PPSSPPHeadless v2.0.2、Python 3.12、Pillow、C コンパイラを使用。既設ツールは読み取り専用で参照し、別配置の場合は ME_TOOLS を指定する。初回に限り worktree 内へレジストリと rust-psp を複製する。ネットワーク取得、既存自動化、実機通信は不要。実行前にソースを確認する。

以下は専用 worktree のルートで、候補ソースをコミット済みの状態で実行する。レポートはビルドと試験の成功記録が揃ってから作成する。

```sh
git branch --show-current
git merge-base --is-ancestor 4342b9813ac8f85ba7b7eff0635bfa404237658c HEAD
bash experiments/me-hardware/legacy.sh game
bash experiments/me-hardware/legacy.sh stream
RGB=1 bash experiments/me-hardware/legacy.sh runs
bash experiments/me-hardware/regression.sh
bash experiments/me-hardware/test.sh pc
bash experiments/me-hardware/test.sh sanitizer
bash experiments/me-hardware/abi/check.sh
bash experiments/me-hardware/candidate/build.sh
bash experiments/me-hardware/host-probe/test.sh
bash experiments/me-hardware/emulator/parent.sh
bash experiments/me-hardware/emulator/run.sh
python3 -I -B -S experiments/me-hardware/offline/test_offline.py
python3 -I -B -S experiments/me-hardware/offline/run.py
python3 -I -B -S experiments/me-hardware/report.py
```

ME-41 は基点をローカルに展開しブランチ検査と版表示だけを調整。エミュレータごとに専用の仮想ストレージを使い、子プロセスではソケット作成・接続・待受を禁止した。入力と実行像の一致する既存試験は再利用する。強制的に新しい回を測る際は replay.py の trial 条件に repeat=True を渡す。記録済みのファイルを一括削除しない。LSan が環境の制限で失敗した場合、システム設定を変更しない。PC テストプロセス内で自己検査を許された環境を使うか、未検証として止める。

## 生成物

|相対パス|内容|
|---|---|
|results/hw/report/index.html|グラフと図、全資料、照合表、異常系、判定の入口|
|results/hw/FarCraft-ME-HW-offline.zip|index.html を開く。参照元とソースへの外部リンクを除きオフラインで閲覧可|
|results/hw/candidates/manifest.json|SHA-256、出自、セクション、必要量、インポートと未確認項目|
|build/hw/candidates/DO_NOT_DEPLOY/|T00 CPU 専用と T01〜10 拒否版。ELF と PRX は配布禁止|
|build/hw/abi/NOT_TESTED_ON_HARDWARE_DO_NOT_DEPLOY/|解析専用 ELF。エントリは未配置の 0。起動不可|
|build/hw/PPSSPP_ONLY-wire/・PPSSPP_ONLY-parent/・me41/|エミュレータ専用。実機では使わない|
|results/hw/abi/・offline/・replay/・wire/・parent/|詳細記録。ローカル生ログは公開禁止|

## 再開条件

- PSPLink の既存設定や常駐構成を変えずに、ME を占有して戻せる同一環境の公開根拠、または監査可能な新しい実装が得られたら比較表を更新する。例外時の最後の命令フェッチや RPC ハンドラの参照を残す方式は除外する。
- 実機での単発試験は別の明示許可が必要。許可があっても [停止条件](hardware-test-plan.md) と [18 項目](readiness.md) を再評価する。最初の検討対象は CPU 限定 T00 一回のみ。T01〜10 は停止保証が成立するまで無効。自動的な次段階、再送、リセット、再起動を行わない。
- 転用候補は PC の回帰、世代・所有権検査、前後の観測値を分ける判定、ABI・静的監査。ゲーム本体や他ブランチへの統合は今回の範囲外。
