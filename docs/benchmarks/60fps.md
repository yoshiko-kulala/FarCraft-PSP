# 59.94 fps 描画試験

[比較研究](../research/crosscraft-analysis.md) ・ [実行順](../research/psp-rendering.md) ・ [変更履歴](optimization-history.md)

安定版を残し、実験は別のオプションで選択する。目標は実機の Balanced で垂直帰線ごとに新しい完成フレームを表示し続けること。毎秒の呼出し数だけでは判定できない。現在は未達。
計測には tools/automation/run_benchmark.py の --target ppsspp --duration 2 --scenario walk を使う。--view で診断条件を指定。build は建築、glide は --mode coast または high。--terrain は performance (9×9、512 m)、balanced (13×13、512 m)、quality (17×17、512 m)、extreme (13×13、1024 m)。目標は順に 60、60、30、30 fps。

## 基準

974e74e に計測を追加。シード 7、各 2 秒、VSync、Balanced。still は静止、spin は毎秒 0.8 rad 旋回、fixed は同じ旋回で初期生成後の更新停止。faronly と nearonly は歩行時の遠景部分と詳細部分を分ける。nohud は歩行から操作表示を除外、sky は空だけ送信。描画を除いた診断もストリーム管理は維持する。計測の前後を除き画面取得はしない。
時間は ms。CPU に描画命令準備・送信、区間生成、遠景同期等を含む。GE 待は重複作業後の同期待ち。縦待は VBlank 待ち。面、頂点、Draw は地形の平均で、頂点は四角形の参照元と近接補正分。Tex はテクスチャ画像の設定回数、WB は明示的に書き戻した要求バイト数。容量は詳細メッシュ容量の最大 KiB、空きは負荷開始時 KiB、補完と生成待ちは最大値、逸失は前の交換から 2 回目以降に通過した垂直帰線の合計。

### PPSSPP ソフトウェア描画

| 条件 | fps | Low | p50 | p95 | p99 | CPU | 送信 | GE待 | 縦待 | 面生成 | 遠景 | 面 | 頂点 | Draw | 行列 | Tex | WB | 容量 | 空き | 補完 | 待ち | 逸失 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| still | 59.95 | 59.94 | 16.68 | 16.68 | 16.68 | 2.218 | 2.069 | 4.407 | 10.053 | 0.0 | 0.025 | 14027.0 | 56129.0 | 410.0 | 157.0 | 2.0 | 529.6 | 2172 | 20492 | 0 | 0 | 0 |
| spin | 59.95 | 59.94 | 16.68 | 16.68 | 16.68 | 2.061 | 1.885 | 3.561 | 11.055 | 0.0 | 0.026 | 12247.0 | 49009.1 | 344.3 | 154.2 | 2.0 | 530.8 | 2172 | 20492 | 0 | 0 | 0 |
| walk | 59.95 | 59.94 | 16.68 | 16.68 | 16.68 | 2.12 | 1.935 | 3.986 | 10.57 | 0.0 | 0.025 | 12188.0 | 48768.4 | 347.0 | 131.4 | 2.0 | 422.8 | 2172 | 20492 | 0 | 0 | 0 |
| build | 59.95 | 59.94 | 16.68 | 16.68 | 16.68 | 2.508 | 2.057 | 3.781 | 10.388 | 0.155 | 0.102 | 9751.5 | 39031.4 | 368.0 | 83.8 | 2.0 | 2321.9 | 2178 | 20478 | 0 | 0 | 0 |
| coast | 59.95 | 59.94 | 16.68 | 16.68 | 16.68 | 4.164 | 1.553 | 2.646 | 9.867 | 1.268 | 0.496 | 13639.0 | 54555.8 | 363.3 | 177.0 | 2.0 | 7305.9 | 2033 | 20695 | 13 | 13 | 0 |
| high | 59.95 | 59.94 | 16.68 | 16.68 | 16.68 | 4.758 | 1.525 | 3.556 | 8.363 | 1.84 | 0.531 | 16745.5 | 66982.0 | 420.5 | 187.4 | 2.0 | 8256.8 | 2272 | 20490 | 13 | 13 | 0 |
| fixed | 59.95 | 59.94 | 16.68 | 16.68 | 16.68 | 2.029 | 1.885 | 3.561 | 11.087 | 0.0 | 0.0 | 12247.0 | 49009.1 | 344.3 | 154.2 | 2.0 | 505.2 | 2172 | 20488 | 0 | 0 | 0 |
| faronly | 59.95 | 59.94 | 16.68 | 16.68 | 16.68 | 0.598 | 0.52 | 0.767 | 15.312 | 0.0 | 0.025 | 4179.9 | 16719.7 | 75.5 | 67.6 | 0.0 | 25.6 | 2172 | 20553 | 0 | 0 | 0 |
| nearonly | 59.95 | 59.94 | 16.68 | 16.68 | 16.68 | 1.651 | 1.573 | 3.285 | 11.741 | 0.0 | 0.025 | 8008.0 | 32048.7 | 271.5 | 65.8 | 2.0 | 422.8 | 2172 | 20545 | 0 | 0 | 0 |
| nohud | 59.95 | 59.94 | 16.68 | 16.68 | 16.68 | 2.013 | 1.934 | 3.998 | 10.667 | 0.0 | 0.025 | 12188.0 | 48768.4 | 347.0 | 131.4 | 2.0 | 422.8 | 2172 | 20543 | 0 | 0 | 0 |
| sky | 59.95 | 59.94 | 16.68 | 16.68 | 16.68 | 0.233 | 0.155 | 0.017 | 16.427 | 0.0 | 0.025 | 0.0 | 0.0 | 0.0 | 1.0 | 0.0 | 25.6 | 2172 | 20558 | 0 | 0 | 0 |

### PSP go、222 / 111 MHz、55 MiB

| 条件 | fps | Low | p50 | p95 | p99 | CPU | 送信 | GE待 | 縦待 | 面生成 | 遠景 | 面 | 頂点 | Draw | 行列 | Tex | WB | 容量 | 空き | 補完 | 待ち | 逸失 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| still | 29.98 | 29.96 | 33.37 | 33.37 | 33.37 | 6.984 | 6.563 | 18.56 | 7.794 | 0.0 | 0.089 | 14027.0 | 56129.0 | 410.0 | 157.0 | 2.0 | 555.2 | 2172 | 52232 | 0 | 0 | 60 |
| spin | 29.98 | 29.91 | 33.37 | 33.43 | 33.44 | 6.552 | 6.047 | 15.38 | 11.407 | 0.0 | 0.089 | 12272.5 | 49111.1 | 345.1 | 154.2 | 2.0 | 556.4 | 2172 | 52232 | 0 | 0 | 60 |
| walk | 29.98 | 29.9 | 33.37 | 33.44 | 33.44 | 6.573 | 6.014 | 16.989 | 9.776 | 0.0 | 0.088 | 12234.2 | 48953.3 | 348.4 | 131.8 | 2.0 | 446.0 | 2172 | 52232 | 0 | 0 | 60 |
| nearonly | 36.68 | 29.91 | 33.33 | 33.42 | 33.44 | 4.416 | 4.118 | 13.637 | 9.202 | 0.0 | 0.073 | 7629.6 | 30535.5 | 263.1 | 64.9 | 2.0 | 454.1 | 2172 | 52284 | 0 | 0 | 47 |
| faronly | 59.97 | 59.69 | 16.68 | 16.75 | 16.75 | 1.271 | 1.06 | 3.894 | 11.499 | 0.0 | 0.048 | 4184.9 | 16739.4 | 75.6 | 67.7 | 0.0 | 25.6 | 2172 | 52293 | 0 | 0 | 0 |
| sky | 59.97 | 59.68 | 16.68 | 16.75 | 16.75 | 0.494 | 0.279 | 0.923 | 15.248 | 0.0 | 0.047 | 0.0 | 0.0 | 0.0 | 1.0 | 0.0 | 25.6 | 2172 | 52298 | 0 | 0 | 0 |
| nohud | 29.98 | 29.9 | 33.37 | 33.38 | 33.45 | 5.622 | 5.28 | 17.343 | 10.373 | 0.0 | 0.089 | 12234.7 | 48955.3 | 348.4 | 131.8 | 2.0 | 446.0 | 2172 | 52282 | 0 | 0 | 60 |
| build | 29.98 | 29.91 | 33.37 | 33.43 | 33.44 | 7.107 | 5.262 | 17.082 | 9.15 | 0.477 | 0.43 | 9751.4 | 39031.2 | 368.0 | 83.8 | 2.0 | 4031.7 | 2178 | 52218 | 0 | 0 | 60 |
| high | 29.74 | 20.38 | 33.37 | 33.38 | 49.06 | 14.739 | 4.477 | 13.769 | 5.109 | 5.48 | 2.174 | 16456.4 | 65825.5 | 410.4 | 184.4 | 2.0 | 15296.5 | 2266 | 52230 | 13 | 13 | 61 |
| coast | 29.98 | 29.91 | 33.37 | 33.38 | 33.44 | 13.363 | 4.528 | 10.924 | 9.052 | 4.003 | 2.115 | 13477.9 | 53911.4 | 356.2 | 174.2 | 2.0 | 14611.7 | 2033 | 52434 | 13 | 13 | 60 |
| fixed | 29.98 | 29.96 | 33.37 | 33.37 | 33.38 | 7.547 | 7.17 | 15.008 | 10.784 | 0.0 | 0.0 | 12269.9 | 49100.7 | 345.0 | 154.2 | 2.0 | 505.2 | 2172 | 52228 | 0 | 0 | 60 |

全条件で中心欠落と生成拒否は 0。各試行後の空きと最大連続領域は 57,650,944 B に回復した。給電あり、温度未取得。短時間の単発試験。

## 描画設定の比較

PPSSPP、高空 2 秒、各 1 回。--budget-ms 14、--renderer stable。距離 1024 m の格子は既存の 16 m 間隔。各条件の中心欠落と生成拒否は 0。実機での達成は未確認。

| 地形 | 平均 fps | Low | CPU ms | GE 待 ms | 平均面 | 補完最大 |
|---|---|---|---|---|---|---|
| performance | 59.95 | 59.94 | 3.64 | 2.53 | 12447 | 9 |
| balanced | 59.95 | 59.94 | 4.79 | 3.53 | 16746 | 13 |
| quality | 57.95 | 29.97 | 6.85 | 4.97 | 23069 | 17 |
| extreme | 59.95 | 59.94 | 5.52 | 2.56 | 12632 | 13 |

--renderer は実験の選択で、--terrain は表示範囲の指定。初期値は stable と balanced。
--budget-ms で 2 / 4 / 6 / 8 / 14 ms を選べる。高空の 8 と 14 ms の平均待ちは 2.81 と 2.80 件。両者の PPSSPP 最終画像は同一。

## 表示と処理時間の切り分け

同期を外す実験は行わない。実機の追加操作が不要な方法として、既存の経過時間から明示的な VBlank 待ちだけを差し引き、フレーム数で割る。これは実測した経路における同期・HUD・交換などを含む時間で、CPU と GE の並列実行分は二重加算しない。待ちなしで得られる fps の予測には使えない。

metrics.cadence は outside_vblank_wait_ms と 59.94 Hz の 16.683 ms に対する超過量 mean_over_budget_ms を算出する。交換区間の VCount 差を d とすると、Σd − Σmax(d−1,0) は 1 回以上の垂直帰線を含む区間数。全区間から引いた値が swaps_without_vblank。合計 VCount だけが同じで 0 と 2 が混じる場合も one_vblank_per_swap を偽にする。真でもフレーム内容やティアリングの有無を保証しない。過去の結果 JSON も読み込んで再集計できる。

| PSP go の基準 2 秒 | VBlank 待ち以外 ms | 予算超過 ms |
|---|---:|---:|
| 静止 | 25.557 | 8.873 |
| 旋回 | 21.943 | 5.260 |
| 歩行 | 23.574 | 6.891 |
| 建築 | 24.200 | 7.517 |
| 沿岸 | 24.298 | 7.615 |
| 高空 | 28.519 | 11.836 |
| 固定 | 22.567 | 5.884 |
| 遠景のみ | 5.176 | −11.507 |
| 詳細のみ | 18.065 | 1.381 |
| HUD なし | 22.977 | 6.294 |
| 空のみ | 1.427 | −15.256 |

PSP go で主目標の全景の 1 帰線ごとに 1 回の交換は未達。5 秒の安定描画版は高空 28.874 ms、超過 12.191 ms。詳細地形だけでも予算を超える場面があり、地形生成と遠景の改善だけでは不足する。[個別の実験結果](optimization-history.md)を参照。

比較コマンドの例。実機を操作しない。

```sh
python3 tools/automation/run_benchmark.py --target ppsspp --scenario glide --mode high --duration 2 --renderer stable --terrain balanced --capture
python3 tools/automation/check_lists.py
python3 tools/automation/record.py high --duration 3 --renderer water --keep-source
```

描画の既定は stable。order / sections / slabs / portals / sphere は描画順・上下の範囲・列単位の範囲計算・連結・距離、atlas は状態設定、origin / batch / water / projected は遠景の発行、seams / rim / guard / lattice は同期、masks / buried / slices / adaptive / predict / materials / patchbits は詳細生成の比較。direct / buffered / pipeline / linear は PPSSPP の固定地形限定。複合実験の --renderer balanced と範囲を決める --terrain balanced は異なる。通常の性能比較は --renderer stable から変更を 1 つずつ加える。

## 動的地形の比較

[先行記録の試験](optimization-history.md#移動と編集を含むリストの先行記録)は PPSSPP 専用。次のコマンドで番号を揃えた 120 枚を実行し、地形統計と最終画像を照合する。

```sh
python3 tools/automation/check_lists.py --scene high
python3 tools/automation/check_lists.py --scene build
python3 tools/automation/check_lists.py --scene coast
```

実機で通常方式も再測定した。PSP go、222 / 111 MHz、55 MiB、シード 7、Balanced、高空 2 秒。比較中の診断コードを定数で分離する前は 59 枚で 29.48 fps、50 ms 以上 1 回。分離後は 60 枚で 29.74 fps、Low 20.37、p95 33.38 ms、p99 49.08 ms、50 ms 以上 0 回。CPU 15.306 ms、送信 4.784 ms、GE 完了待ち 13.512 ms、VBlank 待ち 4.797 ms。中心欠落と生成拒否 0、補完最大 13。各 1 回のため差の原因は未確定。どちらも外部給電、残量 90%、自己解放後の空きと最大連続領域 57,650,944 B。温度は取得不能。実機の先行記録や通常版の常時運転は行っていない。

## 外周の先読み

PSP go、外部給電、222 / 111 MHz、55 MiB、シード 7、高空 2 秒、13×13、512 m。各 1 回。遠景列は描画前の同期のみ。guard は別に 0.210 ms の先読みを含み、CPU 列には両方を算入した。[先読みを含めた比較](optimization-history.md#外周の標高を先読みする実験)を参照。

| 条件 | fps | Low | p50 | p95 | p99 | CPU | 送信 | GE待 | 縦待 | 面生成 | 遠景 | 面 | 頂点 | Draw | 行列 | Tex | WB | 容量 | 空き | 補完 | 待ち | 逸失 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| rim | 29.48 | 19.98 | 33.37 | 33.44 | 50.05 | 14.837 | 5.498 | 12.928 | 6.139 | 5.776 | 0.849 | 16427.1 | 65708.2 | 421.7 | 185.1 | 2.0 | 5556.1 | 2266 | 51970 | 13 | 13 | 61 |
| guard | 29.48 | 19.98 | 33.37 | 33.45 | 50.05 | 16.030 | 6.684 | 12.392 | 5.482 | 5.755 | 0.668 | 16427.1 | 65708.2 | 421.7 | 185.1 | 2.0 | 5556.1 | 2266 | 51969 | 13 | 13 | 61 |

## 途中のフレームを含む遮蔽の比較

[遮蔽実験の結果](optimization-history.md#視点から通れる区画に絞る遮蔽実験)。PPSSPP の `--renderer slabs` と `--renderer occlusion` を比較する。後者は画素の差がある実験。両方とも詳細 13×13、512 m を維持する。最終画像に加えて途中の画素を検査する。

```sh
python3 tools/automation/run_benchmark.py --target ppsspp --scenario walk --view underground --renderer slabs --duration 2 --capture
python3 tools/automation/run_benchmark.py --target ppsspp --scenario walk --view underground --renderer occlusion --duration 2 --capture
python3 tools/automation/compare.py "$before" "$after" --check-culling --out results/reports/culling.html
python3 tools/automation/record.py underground --renderer slabs --duration 3 --keep-source
python3 tools/automation/record.py underground --renderer occlusion --duration 3 --keep-source
python3 tools/automation/frame_diff.py "$left" "$right" --require-identical
```

before と after は result.json のある各試行のディレクトリ。left と right は各録画のディレクトリ。録画は滑空経路に加えて walk、build、geology、underground に対応。比較は異なる設定や視点のずれ、空の描画、送信量の増加、画像の不一致を検出する。録画の検査は RGB が 1 画素でも異なると失敗する。上の地下の組では両方の不一致を再現できる。

## 近接面の比較

`record.py` と `run_benchmark.py` の `--clip standard` が既定。PPSSPP では `--clip ge` または `--clip overlap` で近接面の補正を独立して比較できる。たとえば `python3 tools/automation/record.py build --renderer slabs --clip overlap --duration 3 --keep-source` で建築の 90 枚を保存する。遮蔽の有無を比較する際は両録画を同じ補正にそろえる。補正の変更による画像の差も別に確認する。[判定の根拠](optimization-history.md#手前の補正面での画素差)

## 外周の高さと色の再利用

`rim` と `border` の[設計差](../research/psp-rendering.md#遠景の境界標本)。PC の外周だけを計測する際は詳細メッシュを作らず、同じ移動中に公開したパッチ数と転送バイト数を照合する。PPSSPP は通常の高空と沿岸の滑空を使う。各試行のフォルダを before と after、録画の保存先を left と right に指定する。

```sh
source tools/setup/env.sh
cargo run --locked --release --manifest-path engine/Cargo.toml --example horizon -- --border
for r in rim border; do
    python3 tools/automation/run_benchmark.py --target ppsspp --scenario glide --mode high --duration 5 --renderer "$r" --repeat 2 --capture
    python3 tools/automation/record.py high --renderer "$r" --duration 3 --keep-source
done
python3 tools/automation/compare.py "$before" "$after" --check-same-draws --out results/reports/border.html
python3 tools/automation/frame_diff.py "$left" "$right" --require-identical
```

録画だけ FFmpeg が必要。描画数の比較では終点の PNG に加えフレーム数、tick、終点、補完、待ち行列、地形生成、面、頂点、命令数、行列とテクスチャの変更回数、書き戻し量の差も検出する。CPU と GE 完了待ちは個別の値として記録する。

## 移動体の描画コスト

PPSSPP の撮影専用経路でキャラクターを描画リストに登録する時間とバイト数を調べる。シード 7、詳細 13×13、遠景 512 m。録画の間隔は固定。GE 実行時間や実効 fps はここから推定しない。[比較結果](optimization-history.md#密集した生物の描画)

```sh
source tools/setup/env.sh
for count in 12 24 48; do
  for method in stable animals herd; do
    python3 tools/automation/record.py herd$count --renderer "$method" --duration 3 --keep-source
  done
done
python3 tools/automation/check_demo.py --group fauna
```

FFmpeg が必要。各録画の `animals.json` に送信した最少個体数、更新スロットの合計、送信の平均時間、初回時間、2 枚目以降の最大時間、移動体描画直後までのリスト使用量などを残す。自然発生の周期は 600 tick で、個体数を固定する録画はその手前で終える。通常版の比較には `FC_ANIMALS=inline` で従来方式を使える。PSPLink 版は従来方式を維持する。

## アイテムが多い場所

[落下物の描画比較](optimization-history.md#落下物とアイテムのまとめ描画)も同じ撮影専用経路を使う。結果は各録画先の `items.json`。通常版は `FC_ITEMS=inline` でリスト内の頂点、`FC_ITEMS=singles` で個別描画、既定の `FC_ITEMS=parcels` でまとめ描画を選択する。

```sh
source tools/setup/env.sh
for route in items96 items192 mixed192; do
  for method in stable singles parcels; do
    python3 tools/automation/record.py "$route" --renderer "$method" --duration 3 --keep-source
  done
done
```

## 行列の部分更新

[実装と参照資料](../research/psp-rendering.md#モデル行列の平行移動だけを送る) ・ [結果](optimization-history.md#地形の平行移動だけを送信)

```sh
source tools/setup/env.sh
for method in stable offsets; do
  python3 tools/automation/run_benchmark.py --target ppsspp --scenario glide --mode high --renderer "$method" --duration 2 --capture
  python3 tools/automation/record.py high --renderer "$method" --duration 3 --keep-source
done
python3 tools/automation/compare.py "$before" "$after" --check-same-draws --out results/reports/matrix.html
python3 tools/automation/frame_diff.py "$left" "$right" --require-identical
```

before と after は計測ごとの result.json が入ったディレクトリ、left と right は録画先。`partial_matrix_sets` は試験全体の部分更新回数。`saved_matrix_bytes` は従来と同じ回数だけ行列全体を送ったときとの差の合計。フレームごとに変わるので、最大のリスト使用量の差と平均の節約量は区別する。

## 地形の頂点形式

[設定する区間](../research/psp-rendering.md#頂点形式を再指定する範囲)。行列の比較手順で offsets を formats に置き換える。PPSSPP でのみビルドできる。地形区間の先頭で形式を指定した回数を `terrain_format_sets`、同じ区間内で再指定を省いた回数を `reused_formats` に記録する。`saved_format_bytes` は省いた回数に 4 B を掛けた合計。補正面を別に描いた場合、指定と省略の合計よりも全描画回数が 1 枚につき最大 1 回多くなる。遠景のみでは補正面を描かない。

## 設備の模様と色の計算

行列の比較手順で `for method in stable inlays colors equipment` とする。順に従来、模様のみ、色の表のみ、両方。歩行・建築・島の歩行でも比較し、[倉庫での貨物輸送](experiments.md#倉庫の外観と貨物の追跡)は録画で確認する。模様を揃えて計算と表を比べる場合だけ `--require-identical` を付ける。[結果](optimization-history.md#設備の模様と面の色)。

## 編集の多いワールド

`archive` は遠くに建築済みの島で手元を編集する。PPSSPP 専用。計時前に 65,024 件を設定し、終了後は他の建築試験と同様に RAM 上の保存を復元して比較する。初期件数はログにも必要。実機向けにこの入力はビルドしない。

```sh
source tools/setup/env.sh
cargo run --release --locked --manifest-path engine/Cargo.toml --example landmarks
for mode in stable ranges; do
  python3 tools/automation/run_benchmark.py --target ppsspp --scenario build --view archive --renderer "$mode" --duration 2 --capture
  python3 tools/automation/record.py archive --duration 3 --renderer "$mode" --keep-source
done
python3 tools/automation/frame_diff.py "$left" "$right" --require-identical
python3 tools/automation/check_demo.py --group archive
```

left と right は 2 本の録画先。時間固定試験はフレーム数が変わるため、同じ入力を進めたフレーム単位での画像比較は固定刻みの録画で行う。[結果](optimization-history.md#大規模な建築と遠景の略画)。

上と同じ手順で `for mode in ranges words` とすると遠景の探索方法を共通にして編集記録の移動だけを比べられる。時間測定は 2 秒に加え 10 秒、録画は 3 秒。大規模建築に限り PPSSPP の 1% Low が 29.97 から 59.94 fps になった。[測定値](optimization-history.md#編集記録の移動)。実機では未検証。

## 光源を並べた作業場

`workshop` は夜の島で天井と床、16 本の柱を組み、天井の下と柱の中に PEARL を 16 個ずつ置く。初期 640 件。通常の建築リプレイで床の 2 マスを撤去。開始前に変更を反映した地形を生成する。静止した視点で検査する PPSSPP 用の条件。

```sh
source tools/setup/env.sh
for mode in stable lamps roofs lit reach lightwork litmask
do
  python3 tools/automation/run_benchmark.py --target ppsspp --scenario build --view workshop --renderer "$mode" --duration 2 --capture
  python3 tools/automation/record.py workshop --renderer "$mode" --duration 3 --keep-source
done
python3 tools/automation/frame_diff.py "$left" "$right" --transitions
python3 tools/automation/check_demo.py --group workshop
```

比較対象の録画先を left、right に指定する。各フレームを同時刻で比較し、追加で連続する同一画像をまとめた後の表示順と画素を検査する。後者は静止視点で更新時刻の違いを調べるための検査。fps とフレーム数は別途記録した VSync ありの数値を使う。[結果](optimization-history.md#光源を並べた作業場)。

`compare.py` に `--check-building` を指定すると、両方が同じ建築条件であること、経過 tick・座標・編集回数・変更総数・保存サイズ・保存形式・復元成功・最終 PNG を検査する。描画総量の同一性とセーブの全バイト比較は別に検査する。

## 夜の連続建築

`workshop` は 10 秒でも最初の床 2 マスを掘ると照準が空に向く。継続的に照明を更新する場合の速度は別に検査する。`relamp` では同じ部屋の床に PEARL を設置して撤去する。通常の建築用 R と L を 15 tick ごとに交互に押す。10 秒で設置と撤去を各 20 回。背景、描画距離、時刻と入力をそろえてソフトウェア描画で比較する。

```sh
source tools/setup/env.sh
for mode in litmask relight
do
  python3 tools/automation/run_benchmark.py --target ppsspp --scenario build --view relamp --renderer "$mode" --duration 10 --budget-ms 8 --capture
  FC_BUDGET=8 python3 tools/automation/record.py relamp --renderer "$mode" --duration 3 --keep-source
done
```

各記録ディレクトリを指定して `compare.py --check-building`、録画は `frame_diff.py --transitions` で検査する。作業場の床 2 マスの条件は `--view workshop`。14 ms 設定で litmask、retain、stride、strata、late、relight を各 2 秒。relight のみ追加で 2 / 4 / 6 / 8 ms を検査する。試験に使う 8 ms はメッシュの工程間で確認する目安。単一工程の実行時間を制限しない。実機には展開していない。

## 方向ごとの面の絞り込み

[判定の導出](../research/psp-rendering.md#視野外になる平面の区間)と[比較結果](optimization-history.md#面の座標で描画範囲を絞る)。PPSSPP 専用。歩行は `--scenario walk`、地下はこれに `--view underground`、建築は `--scenario build`、高空と沿岸は `--scenario glide --mode high` と `--scenario glide --mode coast` を使う。

```sh
source tools/setup/env.sh
for renderer in slabs crop window
do
  python3 tools/automation/run_benchmark.py --target ppsspp --language rust --scenario walk --renderer "$renderer" --duration 2 --capture
  python3 tools/automation/record.py walk --renderer "$renderer" --duration 3 --keep-source
done
python3 tools/automation/compare.py "$slabs" "$crop" --check-culling --out results/reports/frustum-walk.html
python3 tools/automation/compare.py "$crop" "$window" --check-same-draws --out results/reports/cutplanes-walk.html
python3 tools/automation/frame_diff.py "$left" "$right" --require-identical
```

slabs、crop、window には各 result.json のあるディレクトリ、left、right には隣り合う 2 方式の録画先を指定する。距離と霧は共通で、録画は速度測定に含めない。

## 建築が密集した場合

[頂点の確保量と詳細地形の欠落](optimization-history.md#密集した建築と頂点の確保量)を PC と PPSSPP で比較した。通常版は面数を確認してから確保する。従来版で 44 チャンクが遠景だった条件でも 169 チャンクを表示するため、処理する面数が変わる。建築速度を比較するときはカメラと編集数に加えて詳細を表示できた数も揃える。

## 接続面での高さの取得

[境界の高さ](../research/psp-rendering.md#詳細地形の下にある遠景の高さ)を比較する。`cargo run --release --locked --manifest-path engine/Cargo.toml --example horizon -- --edges` は詳細地形を生成したあと、同じ外周の 48 チャンクを再公開した場合の処理を繰り返す。移動、描画、GE 待ちは含まない。PPSSPP では[外周の高さと色の再利用](#外周の高さと色の再利用)の比較を `border` と `tileedges` に変更。3 秒 1 回ずつ。沿岸の 1024 m は `--mode coast --terrain extreme` を指定。録画は 512 m のみ。[比較表](optimization-history.md#詳細地形に隠れた遠景から高さを読む)。

## 遠景格子と頂点数

[頂点共有の設計](../research/psp-rendering.md#遠景格子の頂点共有)と[結果](optimization-history.md#遠景格子を直接描く)。高空と沿岸は 512 m、沿岸は `--terrain extreme` も検査する。PPSSPP の各試行の result.json を含むディレクトリを before と after に渡す。

```sh
source tools/setup/env.sh
cargo test --release --locked --manifest-path engine/Cargo.toml --lib shared_grid_preserves
for mode in stable gridfar
do
  python3 tools/automation/run_benchmark.py --target ppsspp --scenario glide --mode high --duration 3 --renderer "$mode" --capture
  python3 tools/automation/record.py high --renderer "$mode" --duration 3 --keep-source
done
python3 tools/automation/compare.py "$before" "$after" --check-grid --out results/reports/gridfar.html
python3 tools/automation/frame_diff.py "$left" "$right" --require-identical
```

## 通常版の密集した島

[詳細チャンクの復帰と送信面数](optimization-history.md#同じ構造を繰り返す島の詳細地形)は 30 fps を目標とする通常版の PPSSPP 比較。領域は 13×13 と 512 m で固定。3 秒間の旋回は実際のボタン操作で、処理時間によって角度がずれる。視点を固定する検査を分けている。画面交換回数を VSync ごとの新規表示の証明に使わない。実機の Balanced 59.94 fps は未達。

## 接続面の並びを保った部分更新

[設計](../research/psp-rendering.md#接続面の並びを保った部分更新)と[数値](optimization-history.md#接続面の並びを保った部分更新)。比較版は `--renderer splice`、通常版は `--renderer stable`。同じ条件の実行で作られた result.json を含むディレクトリを before と after に渡す。録画の left と right には各録画のディレクトリを渡す。

```bash
source tools/setup/env.sh
cargo test --release --locked --manifest-path engine/Cargo.toml --lib spliced_seams
for renderer in stable splice
do
    for route in high coast
    do
        python3 tools/automation/run_benchmark.py --target ppsspp --scenario glide --mode "$route" --renderer "$renderer" --duration 3 --capture
        python3 tools/automation/record.py "$route" --renderer "$renderer" --duration 3 --keep-source
    done
    python3 tools/automation/run_benchmark.py --target ppsspp --scenario glide --mode coast --terrain extreme --renderer "$renderer" --duration 3 --capture
    python3 tools/automation/run_benchmark.py --target ppsspp --scenario build --renderer "$renderer" --duration 3 --capture
    python3 tools/automation/record.py build --renderer "$renderer" --duration 3 --keep-source
done
python3 tools/automation/compare.py "$before" "$after" --check-splice --out results/reports/splice.html
python3 tools/automation/frame_diff.py "$left" "$right" --require-identical
```

建築は同じ 2 試行に対して `--check-building` でも検査する。メモリ上の保存と復元、編集回数を調べる。

## 素材の違いと容量不足

[素材を変えた 224 個の建築](optimization-history.md#素材が異なる密集建築)を 13×13 区画に置いた。通常版と同じ 30 fps 目標の PPSSPP で、部分共有により詳細が 158 から 169 区画に増えた。画面交換回数は静止と旋回のどちらも約 4.3 秒に 129 回。実機の Balanced 59.94 fps は未確認。

## 設備の負荷と描画の区別

[倉庫の試験](optimization-history.md#空の搬送機の予約)は空の機器が多いときのシミュレーション負荷を対象にした。PC では設備 1 更新を含む 6 tick の経過時間、PPSSPP では通常版の出力と保存を比較した。描画を含む PSP go の 1 フレームの所要時間や GE の処理時間はこの結果から推定しない。

## 外周の再走査

[外周の更新順](../research/psp-rendering.md#遠景外周の更新順を保持する)だけを変更する PPSSPP 用の `fringe`。通常の描画は `stable`。初期配置と移動時の転送を照合する。実機用の指定はビルドと自動計測が拒否する。

```sh
source tools/setup/env.sh
cargo test --locked --manifest-path engine/Cargo.toml --lib ordered_guard
cargo run --locked --release --manifest-path engine/Cargo.toml --features fringe --example horizon -- --fringe
for renderer in stable fringe
do
    for route in high coast
    do
        python3 tools/automation/run_benchmark.py --target ppsspp --scenario glide --mode "$route" --renderer "$renderer" --duration 3 --capture
        python3 tools/automation/record.py "$route" --renderer "$renderer" --duration 3 --keep-source
    done
    python3 tools/automation/run_benchmark.py --target ppsspp --scenario glide --mode coast --terrain extreme --renderer "$renderer" --duration 3 --capture
    python3 tools/automation/run_benchmark.py --target ppsspp --scenario build --renderer "$renderer" --duration 3 --capture
    python3 tools/automation/record.py build --renderer "$renderer" --duration 3 --keep-source
done
python3 tools/automation/compare.py "$before" "$after" --check-same-draws --out results/reports/fringe.html
python3 tools/automation/frame_diff.py "$left" "$right" --require-identical
```

前後の計測ディレクトリを `before` と `after` に、録画ディレクトリを `left` と `right` に指定する。建築の計測は `--check-building` でも比較する。

## 詳細と遠景の重なり

[中央 5×5 のマスク更新](../research/psp-rendering.md#詳細地形を覆うパッチだけ調べる)だけを有効にする。PPSSPP 用の実験であり、`fringe` と同時に有効にしない。

```sh
source tools/setup/env.sh
cargo test --locked --manifest-path engine/Cargo.toml --lib local_footprint
cargo run --locked --release --manifest-path engine/Cargo.toml --features footprint --example horizon -- --footprint
```

[外周の再走査](#外周の再走査)の PPSSPP の比較手順で `for renderer in stable footprint` として、条件ごとに静止画と描画回数を確認する。高空・沿岸・建築は動画も比較する。

## 接続面とマスクの比較

[方式](../research/psp-rendering.md#接続面が部分更新できないときのマスク)と[結果](optimization-history.md#接続面と中央のマスク)。比較元は `splice`。PPSSPP のみで、録画と性能を別に取る。下記は遠景 1024 m の沿岸。他の条件は `--terrain balanced` を使い、滑空の `--mode` と録画の経路は `high` または `coast`。建築は `--scenario build` で `--mode` を外し、録画の経路に `build` を指定する。

```sh
source tools/setup/env.sh
cargo test --locked --manifest-path engine/Cargo.toml --lib spliced_seams
cargo run --release --locked --manifest-path engine/Cargo.toml --features splice,footprint --example horizon -- --splice-mask
for renderer in splice splice-mask
do
  python3 tools/automation/run_benchmark.py --target ppsspp --scenario glide --mode coast --terrain extreme --renderer "$renderer" --duration 3 --capture
  python3 tools/automation/record.py coast --terrain extreme --renderer "$renderer" --duration 3 --keep-source
done
```

`before` と `after` は各計測の result.json のあるディレクトリ。`left` と `right` は各録画先。録画は描画ごとに 2 tick 進め、毎秒 30 枚を取り出す。実効 FPS の判定には使わない。

```sh
python3 tools/automation/compare.py "$before" "$after" --check-same-draws --out results/reports/splice-mask.html
python3 tools/automation/frame_diff.py "$left" "$right" --check-terrain --require-identical
```

録画の `--terrain` には計測と共通の performance / balanced / quality / extreme を指定できる。省略すると balanced。飛行、歩行、建築が対象。複数リストの試験は従来通り balanced に限定。録画終了時に確保した詳細の枠数と半径、遠景の距離とパッチ数、補完数の最大と最後を記録し、指定の構成を確認して terrain.json を作る。枠数は生成済み件数と異なる。`--check-terrain` はこの記録を実行ログと照合し、経路、シード、描画範囲、クリップ処理、長さの異なる組を拒否する。以前の録画はこのオプションなしで画素を比較できる。

## 窯と録画の更新後の安定版

b7a0af7、未コミット変更なし。PPSSPPHeadless v2.0.2、ソフトウェア描画、VSync、222 / 111 MHz。Rust、シード 7、stable、Balanced、14 ms、各 2 秒、終点の画面取得あり。11 個の result.json と stdout.log を照合し、全 1,320 枚の間隔から再集計。各場面の意味と単位は[基準](#基準)と同じ。帰線なしは次の VBlank を通らずに交換した数。時間は ms、CPU には命令送信や面生成と遠景を含む。GE 待ちは CPU の同期待ちで、GPU の実行時間は未計測。下表の容量と空きは KiB、WB は B / 枚。

| 場面 | 枚 | fps | Low | p50 | p95 | p99 | CPU | 送信 | GE待 | 縦待 | 面生成 | 遠景 | 逸失 | 帰線なし |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| still | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.295 | 2.143 | 4.336 | 10.046 | 0.000 | 0.025 | 0 | 0 |
| spin | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.137 | 1.959 | 3.489 | 11.050 | 0.000 | 0.026 | 0 | 0 |
| walk | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.184 | 1.994 | 3.930 | 10.563 | 0.000 | 0.026 | 0 | 0 |
| build | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.557 | 2.084 | 3.752 | 10.368 | 0.160 | 0.106 | 0 | 0 |
| coast | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 4.305 | 1.640 | 2.588 | 9.784 | 1.306 | 0.512 | 0 | 0 |
| high | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 4.926 | 1.619 | 3.481 | 8.270 | 1.898 | 0.548 | 0 | 0 |
| fixed | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.105 | 1.959 | 3.489 | 11.083 | 0.000 | 0.000 | 0 | 0 |
| faronly | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 0.643 | 0.560 | 0.732 | 15.303 | 0.000 | 0.026 | 0 | 0 |
| nearonly | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 1.679 | 1.596 | 3.265 | 11.734 | 0.000 | 0.026 | 0 | 0 |
| nohud | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.076 | 1.994 | 3.941 | 10.660 | 0.000 | 0.026 | 0 | 0 |
| sky | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 0.238 | 0.155 | 0.017 | 16.422 | 0.000 | 0.026 | 0 | 0 |

| 場面 | 面 | 頂点 | Draw | 行列 | Tex | WB | 容量 | 空き | 補完 | 待ち | 中心欠落 | 拒否 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| still | 14027.0 | 56129.0 | 410.0 | 157.0 | 2.0 | 529.6 | 2171.9 | 20199.8 | 0 | 0 | 0 | 0 |
| spin | 12247.0 | 49009.1 | 344.3 | 154.2 | 2.0 | 530.8 | 2171.9 | 20199.8 | 0 | 0 | 0 | 0 |
| walk | 12188.0 | 48768.4 | 347.0 | 131.4 | 2.0 | 422.8 | 2171.9 | 20199.5 | 0 | 0 | 0 | 0 |
| build | 9751.5 | 39031.4 | 368.0 | 83.8 | 2.0 | 2321.9 | 2178.3 | 20149.2 | 0 | 0 | 0 | 0 |
| coast | 13639.0 | 54555.8 | 363.3 | 177.0 | 2.0 | 7305.9 | 2032.8 | 20402.5 | 13 | 13 | 0 | 0 |
| high | 16745.5 | 66982.0 | 420.5 | 187.4 | 2.0 | 8256.8 | 2272.3 | 20197.5 | 13 | 13 | 0 | 0 |
| fixed | 12247.0 | 49009.1 | 344.3 | 154.2 | 2.0 | 505.2 | 2171.9 | 20196.5 | 0 | 0 | 0 | 0 |
| faronly | 4179.9 | 16719.7 | 75.5 | 67.6 | 0.0 | 25.6 | 2171.9 | 20287.5 | 0 | 0 | 0 | 0 |
| nearonly | 8008.0 | 32048.7 | 271.5 | 65.8 | 2.0 | 422.8 | 2171.9 | 20280.8 | 0 | 0 | 0 | 0 |
| nohud | 12188.0 | 48768.4 | 347.0 | 131.4 | 2.0 | 422.8 | 2171.9 | 20277.0 | 0 | 0 | 0 | 0 |
| sky | 0.0 | 0.0 | 0.0 | 1.0 | 0.0 | 25.6 | 2171.9 | 20295.0 | 0 | 0 | 0 | 0 |

歩行の地形は 12,188 面で基準と同じ。高空の遠景同期は従来の 0.531 ms に対して 0.548 ms、空きは約 292 KiB 減った。沿岸と高空は平均が 0.5 ms を超える。現行の安定版では[接続面の実験](#接続面とマスクの比較)を有効にしていない。短時間の VSync ありのエミュレーター値で、重複フレームの有無や実機の実効 FPS は判定できない。

集計には 11 個の試行ディレクトリを任意の順に渡す。親バッチの下で result.json と stdout.log の両方を含むディレクトリを選ぶ。コマンド自体は既存のファイルだけを読み、実機やエミュレーターを起動しない。

```sh
python3 tools/automation/render_baseline.py "$still" "$spin" "$walk" "$build" "$coast" "$high" "$fixed" "$faronly" "$nearonly" "$nohud" "$sky"
```

各試行の識別子と生ログを照合し、時刻の欠落、集計値との不一致、場面の重複・欠落、未コミット変更、異なるリビジョン・クロック・プロファイル・実行環境の混在を拒否する。過去の機器の記録に必要項目がない場合は当時の表を参照する。

## 移動時の境界判定

PPSSPP、シード 7、詳細 13×13、各 3 秒、VSync、180 枚。単位は 1 枚平均 µs。`splice` → `splice-rows` の順に示す。CPU は命令生成と遠景同期を含む。GE 待ちは CPU の同期待ち時間。GPU の稼働時間は測っていない。

| 場面 | 遠景同期 | CPU | 命令生成 | GE 待ち | VBlank 待ち |
|---|---:|---:|---:|---:|---:|
| 高空 512 m | 354.68 → 347.94 | 4767.58 → 4760.83 | 1617.67 → 1617.67 | 3248.13 → 3248.13 | 8662.54 → 8669.29 |
| 沿岸 512 m | 313.31 → 307.69 | 4381.13 → 4375.49 | 1607.34 → 1607.35 | 2278.76 → 2278.78 | 10018.36 → 10023.98 |
| 沿岸 1024 m | 308.33 → 302.72 | 5539.59 → 5533.93 | 2770.78 → 2770.79 | 1547.55 → 1547.59 | 9591.11 → 9596.74 |
| 建築 512 m | 24.78 → 24.78 | 2493.41 → 2493.41 | 2095.97 → 2095.96 | 3734.49 → 3734.48 | 10450.36 → 10450.36 |

8 回すべてで平均 59.948、1% Low 59.938 fps、p50 / p95 / p99 は 16.683 / 16.684 / 16.684 ms。50 ms 以上、中心欠落、生成拒否はいずれも 0。滑空の待ちと補完は最大 13、建築は 0。面数、頂点数、描画回数、転送対象とキャッシュ書き戻し量は場面ごとに一致。空きは比較版で 768 B 少なく、遠景の割当量は同じ。短縮分はほぼ VBlank 待ちに移った。実機の目標は引き続き未達。

## 高空の生成予算と補完

PPSSPPHeadless v2.0.2、ソフトウェア描画、通常の VSync、222 / 111 MHz、Balanced 13×13 と 512 m、シード 7、高空 200 m、30 m/s、6 秒。ce7d77a に録画検査を加えた作業中の版。計測用のビルドでは録画用の機能は無効。各 1 回、ログから全フレームを再集計した。[固定進行の録画](optimization-history.md#詳細が確定するまでの補完)とは 1 秒あたりの準備回数が異なる。

全条件で 360 枚、359 tick、平均 59.944 fps、1% Low 59.938 fps、p50 / p95 / p99 は 16.683 / 16.684 / 16.684 ms。50 ms 以上、VBlank 逸失、VBlank を経ない交換、中心欠落、生成拒否はすべて 0。実機の 59.94 fps は未達。時間は 1 枚平均 ms、最長更新はフレーム内の前処理と準備時間の合計の最大。GE 待ちは CPU 側で計った値で、GPU の実行時間は未計測。CPU は調査、面生成、遠景、送信などを含む。

| 処理と予算 | CPU | 調査 | 面生成 | 遠景 | 送信 | GE 待ち | VBlank 待ち | 最長更新 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| stable 14 | 5.143 | 0.828 | 2.081 | 0.566 | 1.580 | 3.360 | 8.176 | 13.872 |
| stable 8 | 5.142 | 0.828 | 2.081 | 0.566 | 1.578 | 3.320 | 8.218 | 12.810 |
| stable 6 | 5.133 | 0.828 | 2.081 | 0.566 | 1.570 | 3.046 | 8.500 | 10.764 |
| stable 4 | 5.115 | 0.828 | 2.080 | 0.564 | 1.555 | 2.540 | 9.024 | 8.584 |
| stable 2 | 4.421 | 0.694 | 1.747 | 0.479 | 1.412 | 2.121 | 10.137 | 5.633 |
| predict 14 | 5.141 | 0.834 | 2.097 | 0.537 | 1.585 | 3.328 | 8.211 | 13.887 |
| slices 14 | 4.884 | 0.828 | 1.811 | 0.566 | 1.580 | 3.384 | 8.411 | 12.128 |
| adaptive 14 | 4.884 | 0.828 | 1.811 | 0.566 | 1.580 | 3.384 | 8.411 | 12.129 |

待ちと補完は全条件でそれぞれのピークと合計が一致した。生成数は初期の 169 個を含む。面から WB までが 1 枚あたりの平均、WB はキャッシュの書き戻し量（B）、メッシュピークと空きは KiB。テクスチャはすべて 2 回 / 枚。

| 処理と予算 | 待ちありの枚数 | 最大待ち | 延べ補完 | 生成 | 面 | 頂点 | 描画 | 行列 | WB | ピーク | 空き |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| stable 14 | 143 | 13 | 1001 | 312 | 16818 | 67273 | 405.39 | 187.0 | 9910.8 | 2524 | 20198 |
| stable 8 | 148 | 13 | 1037 | 312 | 16797 | 67189 | 404.83 | 186.9 | 9910.8 | 2524 | 20198 |
| stable 6 | 184 | 13 | 1267 | 312 | 16702 | 66806 | 401.78 | 186.3 | 9910.8 | 2524 | 20198 |
| stable 4 | 245 | 13 | 1690 | 311 | 16560 | 66238 | 396.80 | 185.2 | 9855.0 | 2520 | 20198 |
| stable 2 | 341 | 32 | 5714 | 288 | 15007 | 60029 | 347.38 | 174.7 | 8169.2 | 2465 | 20198 |
| predict 14 | 132 | 12 | 858 | 312 | 16870 | 67479 | 407.07 | 187.4 | 9447.4 | 2524 | 20196 |
| slices 14 | 143 | 13 | 1001 | 312 | 16818 | 67273 | 405.39 | 187.0 | 9910.8 | 2524 | 20190 |
| adaptive 14 | 143 | 13 | 1001 | 312 | 16818 | 67273 | 405.39 | 187.0 | 9910.8 | 2524 | 20190 |

2 ms では描画した詳細の量が減っているため、遠景同期 0.479 ms を目標達成に数えない。分割版は 14 ms で描画量、補完、生成数を維持し、面生成の平均を 0.270 ms 短縮した。分割版に動的予算を組み合わせた場合の追加の効果はこの経路では見られない。通常版と実機の設定は維持する。

## GE 完了後の準備と画面交換

[追加準備](../research/psp-rendering.md#ge-完了後にもう一つの準備を始める)の独立実験。PPSSPP のソフトウェア描画でシード 7、遠景 512 m、予算 14 ms、222 / 111 MHz、VSync、各 6 秒。時間は 1 枚あたり ms。GE 待ちは CPU が完了を待った時間。GPU の稼働時間は不明。後半完了は 1 枚で 2 件目の準備が終わった回数。延べ補完を比較するときは描画枚数の差に注意。

| 詳細・経路 | 処理 | 枚数 | fps | Low | 逸失 | CPU | GE 待ち | VBlank 待ち | 遠景同期 | 延べ補完 | 後半完了 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 13×13 高空 | stable | 360 | 59.944 | 59.938 | 0 | 5.143 | 3.360 | 8.176 | 0.566 | 1001 | — |
| 同上 | postwait | 360 | 59.944 | 59.938 | 0 | 5.077 | 4.178 | 7.425 | 0.496 | 825 | 26 |
| 13×13 旋回 | stable | 359 | 59.777 | 47.951 | 1 | 5.664 | 3.019 | 8.043 | 0.651 | 1092 | — |
| 同上 | postwait | 359 | 59.777 | 47.951 | 1 | 5.591 | 3.556 | 7.579 | 0.576 | 920 | 27 |
| 17×17 高空 | stable | 356 | 59.278 | 29.970 | 4 | 7.319 | 5.070 | 4.478 | 0.947 | 1683 | — |
| 同上 | postwait | 356 | 59.278 | 29.970 | 4 | 7.319 | 5.087 | 4.461 | 0.947 | 1683 | 0 |
| 同上 | postwait30 | 254 | 42.294 | 29.970 | 106 | 8.923 | 6.225 | 8.493 | 0.920 | 1058 | 70 |

全条件で中心欠落、生成拒否、VBlank を経ない交換、50 ms 以上のフレームは 0。高空の Balanced は 94 回で追加処理に入り、247 工程、計 478,769 µs を使った。調査と面生成に含まれる時間を再加算しない。高空の開始高度、速度、詳細 169 区画、遠景 361 パッチは維持。通常方式と追加準備でそれぞれ 312 区画生成した。

Quality の通常方式は平均 4.73 区画を補完、30 ms の実験は 4.17 区画。p95 が 16.684 → 33.367 ms、表示枚数が減り間隔が不揃いになった。安定版への採用は保留。Balanced 高空の平均同期が 0.5 ms を下回ったのはエミュレーターでの結果。実機での達成は未確認。

## 生成順と画面交換

[生成待ちの優先順位](optimization-history.md#生成待ちが長い区画の優先順位)を PPSSPP で別途 VSync ありで比較した。Balanced、シード 7、6 秒。時間はフレームあたり ms。GE 待ちは CPU が同期で止まる時間で、GE の実稼働時間は未計測。CPU 欄には命令生成・メッシュ・遠景同期などを含む。

| 経路・予算 | 方式 | 枚数 | CPU | 命令生成 | メッシュ | 遠景同期 | GE 待ち | VBlank 待ち | 最大待ち件数 | 延べ補完 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 高空 2 ms | 通常 | 360 | 4.421 | 1.412 | 1.747 | 0.479 | 2.121 | 10.137 | 32 | 5,714 |
| 高空 2 ms | aged、aged-ring 各々 | 360 | 4.403 | 1.410 | 1.751 | 0.466 | 2.083 | 10.193 | 34 | 5,839 |
| 高空 6 ms | 通常、aged 各々 | 360 | 5.133 | 1.570 | 2.081 | 0.566 | 3.046 | 8.500 | 13 | 1,267 |
| 高空 14 ms | 通常、aged 各々 | 360 | 5.143 | 1.580 | 2.081 | 0.566 | 3.360 | 8.176 | 13 | 1,001 |
| 旋回 14 ms | 通常、aged-ring 各々 | 359 | 5.664 | 1.432 | 2.456 | 0.651 | 3.019 | 8.043 | 13 | 1,092 |

高空 7 条件は平均 59.944、1% Low 59.938 fps。旋回 2 条件はそれぞれ VBlank を 1 回逃し、平均 59.777、1% Low 47.951 fps。9 条件とも p50 / p95 / p99 は 16.683 / 16.684 / 16.684 ms、VBlank をまたがない交換・中央区画の欠落・公開拒否は 0。2 ms で遠景同期が 0.5 ms を下回っても補完が増える。実機の同期時間や実効 59.94 fps の達成を示す値ではない。

## 旋回で画面交換が遅れたフレーム

5d1779d に計測を追加。PPSSPP、222 / 111 MHz、VSync あり、シード 7、Balanced 13×13、遠景 512 m、生成予算 14 ms、通常のクリップ、HUD あり。1 条件につき時系列ありとなしを 1 回ずつ。同じ長さの試行同士を比較した。

下表は 6 秒の旋回で、時系列を有効にしたときの 0 始まりの 168 番目。単位は µs。全方式ともこのフレームの VBlank 待ちに入るまでが最長だった。処理合計は CPU と GE 同期待ちの和。VBlank 待ちと、その後のバッファ交換・計測の末尾は別に数える。

| 方式 | 測量 | メッシュ | 遠景など | 発行 | GE 待ち | 処理合計 | VBlank 待ち | 間隔 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| stable | 2,401 | 11,648 | 1,227 | 1,577 | 6 | 17,082 | 16,282 | 33,367 |
| masks | 2,401 | 9,788 | 1,226 | 1,577 | 7 | 15,220 | 1,460 | 16,683 |
| slices | 2,401 | 9,821 | 1,226 | 1,577 | 7 | 15,294 | 1,386 | 16,683 |
| adaptive | 2,401 | 9,827 | 1,226 | 1,577 | 7 | 15,294 | 1,386 | 16,683 |

- stable は 17,697 面、70,788 頂点、368 回発行、待ち 13、補完 13。CPU 17,076 µs のうちシミュレーション 35 µs、GE 待ち後の HUD など 37 µs。発行と同期待ちの間に次の詳細地形を準備する。GE が動いていた時間は未計測。最後の待ちが短くても GE 全体の負荷は推定できない。
- 6 秒の 4 方式はいずれも延べ補完 1,092、待ちのあるフレーム 156。時系列なしの平均 / 1% Low は stable が 59.777 / 47.951、ほかは 59.944 / 59.938 fps。対照の高空 stable は 59.944 / 59.938 fps、延べ補完 1,001、処理合計の最大は 31 番の 15,644 µs。
- この試行の遠景欄には建築の表示更新を含む。最大は開始時の 2,908 µs。旋回 6 秒平均は stable 650.5 µs、masks 648.7 µs。0.5 ms 目標には届いていない。

同じ経路を 12 秒まで延長した結果。fps と表示枚数は時系列なし。最大値は時系列ありの処理合計。

| 方式 | 平均 fps | 1% Low | 表示枚数 | 逃した VBlank | 最大 µs | 延べ補完 |
|---|---:|---:|---:|---:|---:|---:|
| stable | 59.692 | 43.592 | 717 | 3 | 17,082 | 2,184 |
| masks | 59.942 | 59.938 | 720 | 0 | 15,220 | 2,184 |
| slices | 59.942 | 59.938 | 720 | 0 | 15,294 | 2,184 |
| adaptive | 59.942 | 59.938 | 720 | 0 | 15,294 | 2,184 |

stable は 168、403、637 番で 2 VBlank。各回のメッシュ生成は 11,648、11,484、11,298 µs。全方式で 719 tick、生成 481、中央欠落と生成拒否は 0、待ちのあるフレーム 312。時間を延ばすと欠けた分だけ後半のフレーム番号がずれる。別途、同一カメラの [固定進行の動画](optimization-history.md#旋回のメッシュ生成と画面交換) で比較した。実機の表示速度と重複なしの実効 59.94 fps は未検証。

### 旋回 6 ms と沿岸 14 ms

9ccbd50 でフレームごとの記録を有効にして、PPSSPP、シード 7、13×13、512 m、VSync ありで各 6 秒。全条件で 360 枚、平均 59.944 fps、1% Low 59.938、中央欠落と生成拒否は 0。準備欄は測量とメッシュの和、処理欄は CPU と GE 同期待ちの和。単位は µs。各列の最大値が同じフレームに発生するとは限らない。

| 経路と方式 | 最大準備 | 最大処理 | 予算を超えた枚数 | 待ち最大 | 待ちのある枚数 | 延べ補完 | 最終待ち |
|---|---:|---:|---:|---:|---:|---:|---:|
| 旋回 6 stable | 8,862 | 13,344 | 101 | 13 | 217 | 1,562 | 1 |
| 旋回 6 masks | 8,246 | 12,685 | 79 | 13 | 208 | 1,493 | 0 |
| 旋回 6 slices | 7,223 | 11,594 | 76 | 14 | 230 | 1,709 | 1 |
| 旋回 6 adaptive | 7,222 | 11,594 | 75 | 14 | 230 | 1,709 | 1 |
| 沿岸 14 stable | 10,955 | 15,557 | 0 | 13 | 117 | 819 | 0 |
| 沿岸 14 masks | 9,935 | 14,535 | 0 | 13 | 117 | 819 | 0 |

旋回の 6 ms では masks から slices に切り替えると最大処理は 1,091 µs 短縮、延べ補完は 216 増加。沿岸での遠景更新は平均 492.0 → 492.1 µs。旋回より軽く、実機で全域 0.5 ms を達成したとはいえない。

## 旋回で生成予算を繰り越す

158483a に[繰り越し](experiments.md#滑空中の生成時間を繰り越す)を追加。PPSSPP、222 / 111 MHz、シード 7、13×13、512 m、VSync あり、各 6 秒、時系列有効。左が従来の動的予算 adaptive、右が carry。全 10 条件で 359 tick、360 枚、平均 59.944、1% Low 59.938 fps。VBlank の取りこぼし、中央欠落、生成拒否はすべて 0。単位は µs。処理は CPU と GE 完了待ちの和。準備は測量とメッシュ生成の和。

| 予算 | 延べ補完 | 待ちのある枚数 | 最後の待ち | 範囲外に移った要求 | 最大処理 | 最大準備 |
|---|---:|---:|---:|---:|---:|---:|
| 2 ms | 6,147 → 6,331 | 341 → 341 | 15 → 15 | 41 → 42 | 10,569 → 10,705 | 3,423 → 5,083 |
| 4 ms | 2,947 → 1,932 | 328 → 254 | 4 → 2 | 7 → 3 | 10,569 → 11,458 | 5,413 → 8,719 |
| 6 ms | 1,709 → 1,263 | 230 → 179 | 1 → 0 | 3 → 0 | 11,594 → 15,026 | 7,222 → 11,962 |
| 8 ms | 1,445 → 1,092 | 204 → 156 | 0 → 0 | 3 → 0 | 13,854 → 15,294 | 9,248 → 12,229 |
| 14 ms | 1,092 → 1,092 | 156 → 156 | 0 → 0 | 0 → 0 | 15,294 → 15,294 | 12,228 → 12,229 |

6 ms は時系列を無効にして 2 条件を再実行。各方式で記録ありとなしの最終 PNG、交換数、待ちのある枚数、延べ補完、生成と破棄の数が一致。8 ms carry と 14 ms adaptive は全 360 枚で面数・頂点数・発行数・待ちと補完の数が一致した。[固定進行の録画比較](optimization-history.md#繰り越しと補完の継続時間)も実施。1 枚の最大準備は 12 ms を超えるため、8 ms を上限にできたわけではない。

### 高空と沿岸での繰り越し

3032b2f の PPSSPP で前節と同じ条件を使い、経路を high と coast に変更。時系列を有効にして 6 秒。左は adaptive、右は carry。全 8 試行で 360 枚を交換し、取りこぼし、中央欠落、生成拒否、要求の破棄、終了時の待ちは 0。最大の待ち数は 13 だった。

| 経路 | 予算 | 延べ補完 | 待ちありの枚数 | 最大処理 µs | 遠景平均 µs |
|---|---:|---:|---:|---:|---:|
| 高空 | 6 ms | 1,576 → 1,078 | 231 → 157 | 10,798 → 13,855 | 566.5 → 566.5 |
| 高空 | 8 ms | 1,181 → 1,001 | 170 → 143 | 11,779 → 13,902 | 566.5 → 566.5 |
| 沿岸 | 6 ms | 1,255 → 899 | 179 → 128 | 12,059 → 14,609 | 492.1 → 492.1 |
| 沿岸 | 8 ms | 998 → 819 | 143 → 117 | 12,938 → 14,609 | 492.1 → 492.1 |

どの方式でも高空の生成は 312、沿岸は 286。この範囲では同じ数の区画を早く準備できた。増えた最大処理と実機での同期余裕が未確認なので通常版への反映は保留。今回の映像比較は前節の旋回だけで、高空と沿岸はフレームごとの数値と最終画面を収録した。

## 高空の遠景同期を分離

PPSSPP 専用の `--scenario glide --mode high --duration 6 --capture --timeline`。Balanced、seed 7、高度 200 m、30 m/s、14 ms、222/111 MHz。従来の lod_us は遠景に建築物の更新を含む。新しい時系列では同期と書き戻しの直後に 1 回時計を読み、horizon_us と差分の marks_us に分けた。後者には時計の呼び出しも含む。計測開始前の生成数、パッチ作成数、マスク変更数を保存し、各フレームの差分和と終了時の累計が合うことを照合する。旧ログは引き続き検査できるが、新旧の時計構成を混ぜて比較しない。GE 待ちは CPU が待機した時間。GPU の実行時間は未測定。

| --renderer | 遠景平均 µs | 遠景最大 µs | 500 µs 超 / 360 | 建築物など平均 µs | 全書き戻し B |
| --- | ---: | ---: | ---: | ---: | ---: |
| stable | 550.22 | 1931 | 169 | 17.01 | 3567872 |
| fringe | 536.45 | 1839 | 169 | 17.01 | 3567872 |
| splice | 317.62 | 1752 | 94 | 17.01 | 2362496 |
| splice-fringe | 304.56 | 1755 | 94 | 17.02 | 2362496 |

中心の移動、詳細反映、パッチ再生成、マスク変更、残り外周数、生成待ち、補完、面、頂点、描画回数が全フレーム一致。終点 PNG も一致。更新なしが 191 枚で約 1 µs。詳細反映だけの 104 枚では stable の平均 983.6 µs が splice で 425.8 µs。外周の処理順を維持したキューを追加すると、詳細反映と外周再生成が重なる 39 枚で 1161.9 → 1074.4 µs。中心移動と再生成が重なる 3 枚では 1667.7 → 1670.7 µs。キューは外周を探す走査を削るが、中心移動時の再構築には効かない。作業領域は stable に対し splice が 2048 B、fringe が 576 B 増加。平均が目安を下回っても全フレームには届いていない。実機の 60 fps 達成には算入しない。

### 時計を外した外周キューの比較

同じ条件で時系列を無効にし、`splice` → `splice-fringe` の 6 秒を比較。数値は 1 フレームあたり。今回の lod_us は建築物の更新を含む。各組で地形の補完・待ち・生成、描画量、行列とテクスチャの設定数、書き戻し量、最終 PNG が一致。中心欠落と生成拒否は 0。

| 経路 | 枚数 | lod_us | CPU µs | GE 待ち µs | 平均 fps | 1% Low |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 高空 | 360 | 333.61 → 320.54 | 4944.77 → 4931.74 | 3338.09 → 3338.08 | 59.94 | 59.94 |
| 沿岸 | 360 | 295.29 → 282.23 | 4346.57 → 4333.57 | 2829.82 → 2829.79 | 59.94 | 59.94 |
| 旋回 | 359 | 406.29 → 388.84 | 5448.84 → 5431.40 | 3001.00 → 3000.99 | 59.78 | 47.95 |

高空の別撮りは `record.py high --duration 6 --keep-source --coverage` に各 renderer を指定。30 枚/秒の 180 枚で圧縮前の全画素と詳細地形の配置が一致。補完のうち 141 件が解消、終了時未完 2 件、中央 5×5 の補完は 0。録画は速度測定に使用していない。

## 接続面の置換をまとめた場合

[時系列での比較](optimization-history.md#接続面の頂点列の移動回数)から計測のための追加の時計を外し、PPSSPP の `splice` → `splice-pack` を逆順に実行した。各 6 秒。通常の 14 ms、VSync、Balanced。更新は建築物を含み、時間は 1 枚あたり µs。CPU は更新を含む。GE 待ちは CPU が完了を待機した時間。

| 経路 | 更新 | CPU | GE 待ち | 平均 fps | 1% Low |
| --- | ---: | ---: | ---: | ---: | ---: |
| 高空 | 333.61 → 257.62 | 4944.77 → 4766.85 | 3338.09 → 3348.38 | 59.94 | 59.94 |
| 沿岸 | 295.28 → 233.48 | 4346.58 → 4208.83 | 2829.82 → 2832.00 | 59.94 | 59.94 |
| 旋回 | 406.28 → 308.43 | 5448.84 → 5224.77 | 3001.00 → 3008.35 | 59.78 | 47.95 |

`compare.py --check-same-draws` で終点 PNG、描画量、補完・生成待ち、書き戻しを各組で照合。別途、旋回動画 180 枚で全画素と詳細地形の配置が一致。補完解消は 151 件、中央 5×5 の補完は 0、範囲外に移動 3 件、終了時未完 2 件。平均は改善したが両方式とも旋回で VBlank 1 回を逃した。実機は未検証。

## 頂点配置を切り分けた旋回

[時系列の比較](optimization-history.md#頂点の整列と移動)は `run_benchmark.py --target ppsspp --scenario glide --mode turn --duration 6 --capture --timeline` に下の renderer を指定。通常の予算 14 ms、Balanced、シード 7。表は同じ条件から `--timeline` を外した値。時間は 1 フレームあたりの平均 µs。更新は建築物の処理を含む。

| --renderer | 更新 | CPU | GE 完了待ち | 画面交換数 | 平均 fps | 1% Low |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| splice-pack | 308.47 | 5224.81 | 3008.35 | 359 | 59.78 | 47.95 |
| splice-align | 306.48 | 5214.29 | 3019.22 | 360 | 59.94 | 59.94 |
| splice-wide | 272.18 | 5180.01 | 3019.23 | 360 | 59.94 | 59.94 |

全方式で 359 tick、VBlank を通らない交換 0、延べ補完 1092、書き戻し 2,786,304 B。PPSSPP で 1 回の VBlank を逃したかどうかが 1% Low の差を生んだ。同じ試行内での GPU 処理時間は未測定。実機でこの差が出るかは分からない。

時系列ありの比較には `compare.py BEFORE AFTER --check-flight-events --out report.html` を使用できる。枚数が違っても、中心移動、詳細反映、遠景再生成、マスク変更が起きたフレームの内訳と外周残数、生成待ち、補完の件数を発生順に照合する。旋回は 184 件で一致。終点 PNG、移動、生成、書き戻し量も比較する。比較対象は同じ更新順を保つ実験に限定する。表示枚数が異なると描画総数の一致は求められない。同じ枚数の組には従来の `--check-same-draws` も実施した。

3 方式の別撮りは PPSSPP の 30 枚/秒固定進行。6 秒の全 180 枚で、圧縮前の画素と補完が必要だったチャンク座標がすべて一致。中央 5×5 の補完は 0、151 件解消、3 件は移動で範囲外、2 件は終了時未完。録画のフレームレートは性能判定には含めない。

### 移動時の接続面

`run_benchmark.py --target ppsspp --scenario glide --mode turn --duration 6 --capture` で `--renderer splice-wide` と `--renderer splice-scroll` を比較。PPSSPP、13×13、512 m、シード 7、14 ms。通常の VSync あり、時系列の追加計時なし。両方とも 360 枚、359 tick、平均と 1% Low は 59.94 fps。建築物を含む更新は 272.18 → 258.35 µs、CPU 全体は 5180.01 → 5166.17 µs。GE 完了待ちは両方 3019.23 µs。GPU の実処理時間は未計測。

[時系列別の結果](optimization-history.md#中心移動だけの接続面再利用)は `--timeline` を追加し、high、coast、turn を個別に実行。別途 `record.py turn --duration 6 --keep-source --coverage` に両方の renderer を指定して、`frame_diff.py` の `--motion --check-coverage --require-identical` で比較した。180 枚すべてで圧縮前の画素と補完のチャンク座標が一致。いずれも中央 5×5 の補完 0、解消 151 件、圏外 3 件、未解消 2 件。30 枚毎秒の録画は性能判定から除いた。実機は未検証。

### 空いた詳細区画の解除

[前節](#移動時の接続面)と同じ手順で `splice-scroll` と `splice-retire` を比較。[時系列の内訳](optimization-history.md#移動時に空いた詳細区画だけを更新)とは別に旋回を計時。カウンターを最小限にした場合の画面交換はともに 360 回、平均と 1% Low は 59.94 fps、更新は 258.36 → 254.36 µs、CPU 全体は 5166.17 → 5162.17 µs、GE 完了待ちはともに 3019.24 µs。6 秒間に 12 枚の変化なので 1 枚あたり平均 4 µs に相当する。実機では未検証。 別撮りの全 180 枚について圧縮前の画素と補完対象のチャンク座標が一致した。

### 11 場面をまとめて取得する

```sh
source tools/setup/env.sh
python3 tools/automation/ppsspp_baseline.py --duration 2
```

PPSSPP 専用。既定はシード 7、stable、Balanced、生成予算 14 ms、各 2 秒、終点画像あり。詳細と遠景の表示を分ける場合も生成範囲は同じ。各場面を順に 1 回ずつ起動し、失敗した場面は再送しない。作業ツリーの変更やリビジョン変更があれば中断する。全試行の生ログと計測値を [読み取り専用の集計](#窯と録画の更新後の安定版)で照合し、場面と識別子、設定、終点画像の有無も検査する。成功時に `results/reports/balanced-*.md` に 2 表と画像・計測値への相対リンクを保存する。個々のログは従来どおり試行ごとのディレクトリに残る。

### 格子と水面の照明計算

[前の比較](#移動時の接続面)で使った `--renderer` を変える。cda62ab、PPSSPP、各 6 秒、シード 7、Balanced、14 ms、VSync あり。high、coast、turn の [時系列の結果](optimization-history.md#遠景の再生成で使う高さ計算)に加え、追加計時なしの turn を比較した。時間は 1 枚あたりの平均 µs。

| renderer | 更新 | CPU | GE 完了待ち | 平均 fps | 1% Low |
|---|---:|---:|---:|---:|---:|
| splice-retire | 254.36 | 5162.17 | 3019.24 | 59.94 | 59.94 |
| splice-lattice | 193.42 | 5101.22 | 3019.24 | 59.94 | 59.94 |
| splice-shade | 184.32 | 5092.16 | 3019.26 | 59.94 | 59.94 |

3 方式とも 360 枚、359 tick、VBlank を通らない交換 0、延べ補完 1,092、書き戻し 2,786,304 B。時系列ありの各路線で地形イベントの順、面数、頂点数、描画回数、状態変更回数、書き戻し量、終点 PNG が一致。CPU から見た GE の完了待ちに大きな差はなかった。GPU の処理時間は未測定。実機の 59.94 fps は未達。 3 方式を旋回で別撮りして圧縮前の全 180 枚を照合し、画素と補完対象の座標が一致した。

### 復帰処理の変更後の安定版

f40eb8d、未コミット変更なし。[一括計測](#11-場面をまとめて取得する)で PPSSPPHeadless v2.0.2、ソフトウェア描画、VSync あり、222 / 111 MHz、シード 7、13×13、512 m、14 ms、各 2 秒。画面を分けた試行以外では詳細と遠景を同時に描画。時間は ms、容量と空きは KiB。CPU に送信、面生成、遠景の処理を含む。GE 待ちは CPU の待ち時間。WB は 1 枚あたりの書き戻し量 B。補完と生成待ちは最大値。

| 場面 | 枚 | fps | Low | p50 | p95 | p99 | CPU | 送信 | GE待 | 縦待 | 面生成 | 遠景 | 逸失 | 帰線なし |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| still | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.295 | 2.143 | 4.336 | 10.046 | 0.000 | 0.025 | 0 | 0 |
| spin | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.138 | 1.959 | 3.489 | 11.050 | 0.000 | 0.026 | 0 | 0 |
| walk | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.185 | 1.994 | 3.930 | 10.563 | 0.000 | 0.026 | 0 | 0 |
| build | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.557 | 2.084 | 3.752 | 10.368 | 0.160 | 0.106 | 0 | 0 |
| coast | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 4.306 | 1.640 | 2.588 | 9.783 | 1.306 | 0.513 | 0 | 0 |
| high | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 4.927 | 1.619 | 3.481 | 8.269 | 1.898 | 0.549 | 0 | 0 |
| fixed | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.105 | 1.959 | 3.489 | 11.083 | 0.000 | 0.000 | 0 | 0 |
| faronly | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 0.643 | 0.560 | 0.732 | 15.303 | 0.000 | 0.026 | 0 | 0 |
| nearonly | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 1.679 | 1.596 | 3.265 | 11.734 | 0.000 | 0.026 | 0 | 0 |
| nohud | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.076 | 1.994 | 3.941 | 10.660 | 0.000 | 0.026 | 0 | 0 |
| sky | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 0.238 | 0.155 | 0.017 | 16.422 | 0.000 | 0.026 | 0 | 0 |

| 場面 | 面 | 頂点 | Draw | 行列 | Tex | WB | 容量 | 空き | 補完 | 待ち | 中心欠落 | 拒否 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| still | 14027.0 | 56129.0 | 410.0 | 157.0 | 2.0 | 529.6 | 2171.9 | 20195.0 | 0 | 0 | 0 | 0 |
| spin | 12247.0 | 49009.1 | 344.3 | 154.2 | 2.0 | 530.8 | 2171.9 | 20195.0 | 0 | 0 | 0 | 0 |
| walk | 12188.0 | 48768.4 | 347.0 | 131.4 | 2.0 | 422.8 | 2171.9 | 20194.8 | 0 | 0 | 0 | 0 |
| build | 9751.5 | 39031.4 | 368.0 | 83.8 | 2.0 | 2321.9 | 2178.3 | 20144.5 | 0 | 0 | 0 | 0 |
| coast | 13639.0 | 54555.8 | 363.3 | 177.0 | 2.0 | 7305.9 | 2032.8 | 20397.8 | 13 | 13 | 0 | 0 |
| high | 16745.5 | 66982.0 | 420.5 | 187.4 | 2.0 | 8256.8 | 2272.3 | 20192.8 | 13 | 13 | 0 | 0 |
| fixed | 12247.0 | 49009.1 | 344.3 | 154.2 | 2.0 | 505.2 | 2171.9 | 20191.8 | 0 | 0 | 0 | 0 |
| faronly | 4179.9 | 16719.7 | 75.5 | 67.6 | 0.0 | 25.6 | 2171.9 | 20284.0 | 0 | 0 | 0 | 0 |
| nearonly | 8008.0 | 32048.7 | 271.5 | 65.8 | 2.0 | 422.8 | 2171.9 | 20277.5 | 0 | 0 | 0 | 0 |
| nohud | 12188.0 | 48768.4 | 347.0 | 131.4 | 2.0 | 422.8 | 2171.9 | 20273.8 | 0 | 0 | 0 | 0 |
| sky | 0.0 | 0.0 | 0.0 | 1.0 | 0.0 | 25.6 | 2171.9 | 20291.8 | 0 | 0 | 0 | 0 |

[以前の安定版](#窯と録画の更新後の安定版) b7a0af7 との比較。全場面で終点 PNG、総面数、頂点数、描画回数、行列・テクスチャ設定回数、書き戻し量、移動結果、補完と生成待ちの最大値が一致。CPU の平均の差は各場面で 1.2 µs 未満。高空と沿岸の遠景処理はそれぞれ平均 549.22、512.80 µs で 500 µs を超える。ここでは建築物の処理時間を含む。実験用の個別計時、録画、通常プレイ用 PBP と区別する。VBlank 間隔だけでは同じ内容の重複表示を除外できない。実機の 59.94 fps 判定には使わない。

### 境界を往復したときの修正後

[複数回の移動](experiments.md#同期の間に境界を往復する)を検出する ba19191 で、[安定版 11 場面](#復帰処理の変更後の安定版)を同じ条件で再測定した。PPSSPP で 1,320 枚。全場面とも平均 59.951 fps、1% Low 59.938 fps、p50 は 16.683 ms、p95 と p99 は 16.684 ms。VBlank 逸失と帰線を通らない交換、中心の欠落、生成拒否は 0。高空と沿岸の遠景処理はそれぞれ 549.23、512.81 µs。f40eb8d と比べて各場面の平均 CPU 時間の差は最大 0.05 µs。各場面の終点 PNG、面・頂点・描画回数、行列とテクスチャの設定回数、書き戻し量、生成件数、補完・生成待ちの最大値が一致した。

別の比較用動画は `splice-shade` の旋回 6 秒。cda62ab と ba19191 で圧縮前 180 枚と補完箇所は一致した。補完の解消は 151 件、圏外は 3 件、終了時に残ったのは 2 件。中央 5×5 の補完は 0。通常の滑空の回帰試験であり、PC で作った 2 回の中心移動を含む呼び出し順の確認は別に行った。

### 外周の計算を後ろに移す試験

[外周の予約と先読みの費用](optimization-history.md#外周の予約と先読みの費用)を PPSSPP で確認した。3e4ebe7、追加計時あり。高空、沿岸、旋回で各方式 360 枚。各経路で `compare.py --check-flight-events` と `--check-same-draws` を別々に実行。更新の順番、補完、描画総数、終点画像、総書き戻し量が一致し、VBlank 逸失と帰線なしの交換はなかった。

```bash
for path in high coast turn
do
    for renderer in splice-shade splice-queue splice-prepare
    do
        python3 tools/automation/run_benchmark.py --target ppsspp --scenario glide \
            --mode "$path" --renderer "$renderer" --budget-ms 14 --duration 6 --capture --timeline
    done
done
```

`splice-prepare` の時系列には当該フレームの先読み時間 `guard_us` を追加。建築物を除いた `horizon_us` との和は `total_horizon_us`。比較表の `total_over_500us_frames` はこの和が 500 µs を超えた枚数。フレーム単位の先読みの合計が終了時の独立した記録と違う場合、外周の残りがない場合の先読み、処理時間の重複は検査で弾く。

追加計時を外した旋回で、建築物と先読みを含む遠景処理の平均は 184.36 → 166.95 → 168.71 µs。CPU 平均は 5092.21 → 5074.82 → 5077.79 µs、GE 完了待ちの平均は 3019.25 → 3019.24 → 3000.19 µs。別途 `record.py turn --duration 6 --renderer` で各方式を指定し `--keep-source --coverage` を使用した。圧縮前の 180 枚すべてで画素と補完位置が一致。30 枚毎秒で撮影した動画はフレーム時間の測定に使わない。実機は中断中。

### 列の補間と同期の負荷

[外周の比較](#外周の計算を後ろに移す試験)で指定する方式を `splice-queue` と `splice-columns` にして[計測](optimization-history.md#地形の補間を列ごとに共有)した。91cb6db の PPSSPP で各経路 360 枚。全経路で地形イベントの順序、描画数、転送量、補完、終点画像が同じで、VBlank 逸失と帰線なしの交換は 0。時系列を取らない旋回でも建築物込みの遠景が平均 166.74 → 136.35 µs、CPU は 5074.61 → 5044.21 µs、GE 完了待ちは両方 3019.24 µs。

別撮りした旋回では 180 枚すべてで圧縮前の画素と補完位置が一致。中央 5×5 の補完は 0。151 件解消、3 件範囲外、終了時 2 件残り。実機での効果と最大スタック使用量は未確認。

### 休止中の溶岩への対処後の安定版

c1f4a8f、[安定版 11 場面](#復帰処理の変更後の安定版)を同じ条件で再測定。PPSSPP の各 2 秒で計 1,320 枚。平均 59.951 fps、1% Low 59.938 fps。VBlank 逸失、帰線なしの交換、中心欠落、生成拒否はすべて 0。ba19191 と全場面で終点の PNG、描画総数、転送量、生成と補完の件数、生成待ち、最終座標が一致。各場面で平均 CPU 時間の差は 0.01 µs 未満。建築物を含む遠景の平均は高空 549.23、沿岸 512.81 µs。安定版の計測に実験用の補間や先読みは含まない。実機での 59.94 fps は未達。

## 共有バッグを追加した後の基準

07118e2 で通常版の経路を PPSSPP、VSync あり、Balanced、13×13、512 m、予算 14 ms、シード 7、各 2 秒で再測定した。11 場面で各 120 回の画面交換。平均 59.951 fps、1% Low 59.938 fps、p50 16.683 ms、p95 と p99 16.684 ms。VBlank 逸失、帰線を伴わない交換、中心欠落、生成拒否はいずれも 0。個別のリソース、面数、命令数、補完と待ち行列もローカルに保存した。

| 場面 | CPU ms | 命令送信 ms | GE 完了待ち ms | VBlank 待ち ms | メッシュ ms | 遠景処理 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 静止 | 2.295 | 2.143 | 4.336 | 10.046 | 0 | 0.025 |
| 視点旋回 | 2.138 | 1.959 | 3.489 | 11.050 | 0 | 0.026 |
| 歩行 | 2.185 | 1.994 | 3.930 | 10.563 | 0 | 0.026 |
| 建築 | 2.557 | 2.084 | 3.752 | 10.368 | 0.160 | 0.106 |
| 低空滑空 | 4.306 | 1.640 | 2.588 | 9.783 | 1.306 | 0.513 |
| 高空滑空 | 4.927 | 1.619 | 3.481 | 8.269 | 1.898 | 0.549 |
| 固定地形 | 2.105 | 1.959 | 3.491 | 11.083 | 0 | 0 |
| 遠景のみ | 0.643 | 0.560 | 0.732 | 15.303 | 0 | 0.026 |
| 詳細のみ | 1.679 | 1.596 | 3.265 | 11.734 | 0 | 0.026 |
| HUD なし | 2.076 | 1.994 | 3.340 | 10.660 | 0 | 0.026 |
| 空のみ | 0.238 | 0.155 | 0.017 | 16.422 | 0 | 0.026 |

CPU は送信と地形準備を含む。GE 完了待ちは CPU が待機した時間で、GPU 単体の実行時間は未計測。実機の到達判定を保留している。

## 水槽の内壁を変更した後の基準

d5f8eae、安定版、PPSSPP、VSync あり、13×13、512 m、14 ms、シード 7。静止、旋回、歩行、建築、沿岸、高空、地形固定、遠景、詳細、HUD なし、空の 11 条件を各 2 秒計測。すべて 120 枚、平均 59.951 fps、1% Low 59.938 fps。07118e2 と描画数、中心と終点、補完・生成待ち、終点の PNG が一致。VBlank 逸失と非同期交換、中心欠落、生成拒否は 0。水中の追加描画は通常プレイだけで、今回の計測経路には含まれない。実機では終了確認中の通信エラー後の中断を継続。

## 部屋再開時に通信形式を確認する通常版

95ebdee の安定版。PPSSPP、VSync あり、シード 7、詳細 13×13、遠景 512 m、地形生成の予算 14 ms、各 2 秒。静止、旋回、歩行、建築、沿岸、高空、地形固定、遠景だけ、詳細だけ、HUD なし、背景だけの合計 1,320 枚。全条件で平均 59.951 fps、1% Low 59.938 fps、p50 は 16.683 ms、p95 / p99 は 16.684 ms。中心欠落、生成拒否、VBlank 逸失、VBlank を経ない交換はいずれも 0。d5f8eae と 11 枚の終点画像、面・頂点・発行数の合計、書き戻し量、補完の延べ件数が一致した。沿岸で補完 273、高空で 336。

時間の単位は 1 枚あたりの ms。CPU は送信と準備を含む。GE 完了待ちは CPU が同期待ちした時間。GPU 単独の実行時間を示す値はない。PSP の実効 59.94 fps は未確認。滑空の後半で負荷が増す例は[30 秒の比較](optimization-history.md#30-秒の滑空と接続面の傾き)に記載。

| 場面 | 枚 | fps | Low | p50 | p95 | p99 | CPU | 送信 | GE待 | 縦待 | 面生成 | 遠景 | 逸失 | 帰線なし |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| still | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.275 | 2.124 | 4.345 | 10.057 | 0.000 | 0.025 | 0 | 0 |
| spin | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.120 | 1.941 | 3.501 | 11.057 | 0.000 | 0.026 | 0 | 0 |
| walk | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.165 | 1.974 | 3.942 | 10.571 | 0.000 | 0.026 | 0 | 0 |
| build | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.527 | 2.064 | 3.768 | 10.382 | 0.151 | 0.106 | 0 | 0 |
| coast | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 4.231 | 1.628 | 2.596 | 9.850 | 1.241 | 0.513 | 0 | 0 |
| high | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 4.833 | 1.619 | 3.495 | 8.349 | 1.802 | 0.550 | 0 | 0 |
| fixed | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.087 | 1.941 | 3.501 | 11.089 | 0.000 | 0.000 | 0 | 0 |
| faronly | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 0.643 | 0.560 | 0.732 | 15.303 | 0.000 | 0.026 | 0 | 0 |
| nearonly | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 1.659 | 1.576 | 3.277 | 11.742 | 0.000 | 0.026 | 0 | 0 |
| nohud | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.056 | 1.974 | 3.953 | 10.668 | 0.000 | 0.026 | 0 | 0 |
| sky | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 0.238 | 0.155 | 0.017 | 16.422 | 0.000 | 0.026 | 0 | 0 |

## 通信時の収納操作を修正した後の基準

67a2158 で `python3 tools/automation/ppsspp_baseline.py --duration 2` を実行。PPSSPP、安定版、シード 7、詳細 13×13、遠景 512 m、地形 14 ms。11 条件とも各 120 枚で平均 59.951 fps、1% Low 59.938、VBlank 逸失と中心欠落は 0。前回 95ebdee と条件ごとの全終点画像、フレーム数、tick、補完、待ち件数、面数、頂点数、描画回数、書き戻し量が一致した。2 秒間の平均は試験区間の端点に左右される。実機の 59.94 fps や通常プレイ全体の速度を示さない。

長い試行は [衝突判定用の地形](optimization-history.md#斜めの滑空と衝突判定用の地形)、[外周の予測](optimization-history.md#遠景外周の先頭-3-パッチを先読みする)、[座標の再利用](optimization-history.md#遠景パッチの横方向の座標を再利用する)を参照。

## 斜め滑空で遠景同期が全フレーム 0.5 ms 以内

[414fbaa の A/B](optimization-history.md#接続面を四角形単位で動かす) は PPSSPP、詳細 13×13、遠景 512 m、地形 14 ms、シード 7。次のコマンドで `splice-xz` と `splice-quads` を 1 回ずつ比較した。

```sh
for renderer in splice-xz splice-quads; do
  python3 tools/automation/run_benchmark.py --target ppsspp --scenario glide \
    --mode frontier --renderer "$renderer" --budget-ms 14 --duration 30 --capture --timeline
done
```

遠景同期と予測の合計は最大 507 → 401 µs。両方とも平均 59.941 fps、1% Low 59.938。VSync ありの時間計測と同時点の画像 1,800 組の比較を別々に実行した。実機は中断中。通常版は据え置いた。

## 操作中の画面交換と同じ視点の比較

b7e76fb、PPSSPPHeadless のソフトウェア描画。シード 7、13×13、512 m、地形 14 ms、VSync あり。通常のプレイにボタンを送り、保存と復元を含めて操作した。両方式で同じ計測機能を有効にし、メニューや読み込みをまたぐ区間は除外。下表では操作対象を含む連続区間だけを集計した。起動直後の自由操作や保存後の退出操作は別区間。時間の単位は ms、遠景だけ µs。

```sh
python3 tools/automation/check_demo.py --time-play --group archive --group workshop --group race
python3 tools/automation/check_demo.py --time-play --preview-quads --group archive --group workshop --group race
python3 tools/automation/play_timing.py race "$before" "$after"
```

最後の引数はそれぞれの実行で最初に表示された記録フォルダー。`play_timing.py` は生ログ、CSV と JSON の一致を検査し、区間を指定して比較する。各数値はシナリオごとに 1 回。1% Low は最も時間の長かった上位 1% の平均時間の逆数。100 枚以下の試行では 1 枚の影響が大きい。

| 場面 | 方式 | 交換間隔数 | 平均 fps | 1% Low | 逸失 | 平均 CPU | 平均 GE 待ち | 平均 VBlank 待ち | 最大処理 | 遠景最大 | 500 µs 超 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 大きな島 | stable | 100 | 59.347 | 29.970 | 1 | 2.505 | 7.960 | 6.382 | 21.571 | 950 | 1 |
| 大きな島 | quads | 100 | 59.347 | 29.970 | 1 | 2.460 | 7.955 | 6.432 | 20.151 | 7 | 0 |
| 照明 32 個 | stable | 98 | 58.160 | 29.970 | 3 | 3.851 | 8.345 | 4.995 | 27.614 | 951 | 2 |
| 照明 32 個 | quads | 98 | 58.160 | 29.970 | 3 | 3.791 | 8.341 | 5.059 | 25.439 | 8 | 0 |
| 崖まで | stable | 325 | 59.211 | 29.970 | 4 | 4.334 | 4.681 | 7.870 | 18.888 | 1854 | 61 |
| 崖まで | quads | 329 | 59.940 | 59.938 | 0 | 3.884 | 4.722 | 8.074 | 16.276 | 330 | 0 |
| 100 m 競技 | stable | 325 | 59.211 | 29.970 | 4 | 6.306 | 2.273 | 8.307 | 17.901 | 1888 | 173 |
| 100 m 競技 | quads | 329 | 59.940 | 59.938 | 0 | 5.054 | 2.285 | 9.341 | 15.272 | 333 | 0 |
| 加速から再開 | stable | 448 | 59.807 | 49.949 | 1 | 4.128 | 0.807 | 11.783 | 17.347 | 1888 | 155 |
| 加速から再開 | quads | 449 | 59.940 | 59.938 | 0 | 3.326 | 0.800 | 12.553 | 14.713 | 332 | 0 |
| 記録を再読込 | stable | 41 | 59.940 | 59.938 | 0 | 4.124 | 0.768 | 11.788 | 14.723 | 976 | 14 |
| 記録を再読込 | quads | 41 | 59.940 | 59.938 | 0 | 3.398 | 0.765 | 12.518 | 12.515 | 258 | 0 |

同じ操作から同じ tick 数が経過した時点で、チャンク座標、区画内の位置、視線の浮動小数点表現、ボタンが同じものを 1 対 1 で照合した。開始した島の生成時間が異なるため、ゲーム開始からの tick と相対 tick は区別した。試験版が早く起動し、最初のポーズ前の観測区間が 44 → 71 枚に伸びた。

| 場面 | 視点とボタンが一致 | さらに地形面数、描画回数、待ちと補完が一致 |
|---|---:|---:|
| 大きな島 | 100 | 99 |
| 照明 32 個 | 93 | 93 |
| 崖まで | 325 | 304 |
| 100 m 競技 | 312 | 270 |
| 加速から再開 | 447 | 428 |
| 記録を再読込 | 41 | 41 |

100 m の競技はポーズ解除から再度ポーズするまで。両方式とも記録は 200 tick、加速中からの再開では 277 tick。VBlank を逃すと画面に出ない tick があり、描画が間に合う場合でも区間内の操作時刻で更新順序が変わる。同じ視点の組数は画素の一致を示さない。実時間の指定で撮影した 19 枚のうち、崖への出発、競技の開始・終了の 3 枚は表示範囲に画素差があった。試験版の滑空 3 区間で中心欠落、反映拒否と VBlank 逸失が 0 でも実機の 59.94 fps 達成には算入しない。

計測コードは 1,024 枚までの事前確保した配列に記録。出力は終了時。最初の交換で計測点を置き、その後の交換間隔を CPU、GE 完了待ち、VBlank 待ち、交換に分ける。CPU に前の標本の記録費用を含める。最大処理は CPU と GE 待ちの和。GE 実行時間は未計測。遠景はマスク・接続面などの同期と、そのフレームで行った予測を含む。計測版の PBP は通常版、操作試験版と分ける。

## 生成予算と操作への反応

[床の編集](optimization-history.md#床の編集と次の区画の再計算)では自動予算によって PPSSPP の 32 灯の部屋で VBlank の逸失が 1 → 0 回、処理の最大が 19.316 → 12.109 ms になった。通常のカメラを使い、床が掘れた時点と更新が途切れなかったかを別々に確認した。照明は 32 灯のまま。試験版の選択枠はメッシュの更新より早く動く。

[森林、旋回、沿岸、高空](optimization-history.md#4-経路で遠景の最大時間を確認する)の 30 秒は予測を含む遠景同期の最大が 395、467、394、392 µs。斜め 46 m/s の 414fbaa とは別の a35fc62。すべて詳細 13×13 と遠景 512 m の試験版。PSP go での実効 59.94 fps と遠景同期の全フレーム 0.5 ms 以内は未検証。

## 面の共有範囲の修正後の再測定

5b5b6b4、PPSSPP、シード 7、詳細 13×13、遠景 512 m、生成予算 14 ms、VSync あり、各 2 秒。比較用の 1 帰線待ちで測定した。通常の操作版は従来の 30 fps 設定。67a2158 の同条件と終点の画像 11 枚、各試行の tick、交換回数、面数・頂点数・描画命令数の合計、書き戻し、補完と待ちの合計が一致。高空の遠景同期は平均 0.550 ms。実機の 59.94 fps 達成は未確認。

時間は ms。CPU に命令送信と地形生成を含む。GE 待ちは CPU の同期待ち。GPU 単体の処理時間と実機の描画性能は未計測。面から WB までは 1 枚あたりの平均。WB は B、容量と空きは KiB。補完と待ちは最大値。

| 場面 | 枚 | fps | Low | p50 | p95 | p99 | CPU | 送信 | GE待 | 縦待 | 面生成 | 遠景 | 逸失 | 帰線なし |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| still | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.275 | 2.124 | 4.345 | 10.057 | 0.000 | 0.025 | 0 | 0 |
| spin | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.120 | 1.941 | 3.501 | 11.057 | 0.000 | 0.026 | 0 | 0 |
| walk | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.165 | 1.974 | 3.942 | 10.571 | 0.000 | 0.026 | 0 | 0 |
| build | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.527 | 2.064 | 3.768 | 10.382 | 0.151 | 0.106 | 0 | 0 |
| coast | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 4.231 | 1.628 | 2.596 | 9.850 | 1.241 | 0.513 | 0 | 0 |
| high | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 4.833 | 1.619 | 3.495 | 8.349 | 1.802 | 0.550 | 0 | 0 |
| fixed | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.087 | 1.941 | 3.501 | 11.089 | 0.000 | 0.000 | 0 | 0 |
| faronly | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 0.643 | 0.560 | 0.732 | 15.303 | 0.000 | 0.026 | 0 | 0 |
| nearonly | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 1.659 | 1.576 | 3.277 | 11.742 | 0.000 | 0.026 | 0 | 0 |
| nohud | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 2.056 | 1.974 | 3.953 | 10.668 | 0.000 | 0.026 | 0 | 0 |
| sky | 120 | 59.951 | 59.938 | 16.683 | 16.684 | 16.684 | 0.238 | 0.155 | 0.017 | 16.422 | 0.000 | 0.026 | 0 | 0 |

| 場面 | 面 | 頂点 | Draw | 行列 | Tex | WB | 容量 | 空き | 補完 | 待ち | 中心欠落 | 拒否 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| still | 14027.0 | 56129.0 | 410.0 | 157.0 | 2.0 | 529.6 | 2171.9 | 20195.8 | 0 | 0 | 0 | 0 |
| spin | 12247.0 | 49009.1 | 344.3 | 154.2 | 2.0 | 530.8 | 2171.9 | 20195.5 | 0 | 0 | 0 | 0 |
| walk | 12188.0 | 48768.4 | 347.0 | 131.4 | 2.0 | 422.8 | 2171.9 | 20195.5 | 0 | 0 | 0 | 0 |
| build | 9751.5 | 39031.4 | 368.0 | 83.8 | 2.0 | 2321.9 | 2178.3 | 20143.8 | 0 | 0 | 0 | 0 |
| coast | 13639.0 | 54555.8 | 363.3 | 177.0 | 2.0 | 7305.9 | 2032.8 | 20398.2 | 13 | 13 | 0 | 0 |
| high | 16745.5 | 66982.0 | 420.5 | 187.4 | 2.0 | 8256.8 | 2272.3 | 20193.2 | 13 | 13 | 0 | 0 |
| fixed | 12247.0 | 49009.1 | 344.3 | 154.2 | 2.0 | 505.2 | 2171.9 | 20192.2 | 0 | 0 | 0 | 0 |
| faronly | 4179.9 | 16719.7 | 75.5 | 67.6 | 0.0 | 25.6 | 2171.9 | 20283.5 | 0 | 0 | 0 | 0 |
| nearonly | 8008.0 | 32048.7 | 271.5 | 65.8 | 2.0 | 422.8 | 2171.9 | 20278.5 | 0 | 0 | 0 | 0 |
| nohud | 12188.0 | 48768.4 | 347.0 | 131.4 | 2.0 | 422.8 | 2171.9 | 20274.8 | 0 | 0 | 0 | 0 |
| sky | 0.0 | 0.0 | 0.0 | 1.0 | 0.0 | 25.6 | 2171.9 | 20291.0 | 0 | 0 | 0 | 0 |

## トラップタワーと造石機

7 設備を稼働させたシード 7 の島。視点固定、詳細 13×13、遠景 512 m、361 パッチ、VSync あり、4 秒ずつ 1 回。PSP go は 86517f0 と f928576、PPSSPP は f928576。実機は 222 / 111 MHz。手動操作、通常版の滑空や描画だけの固定地形とは負荷が違う。[回収の検査](foundry.md#psp-go-で上下の回収を確認)と[変更点](optimization-history.md#造石機が下の地形を何度も作り直す場合)。

フレーム時間は ms。差し替えは生成数から初期の 169 を引いた値。待ちは処理中または待ち行列が残るフレーム数。

| 環境 | 描画 | 枚数 | fps | 1%Low | p50 | p95 | p99 | 差し替え | 待ち |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| PSP go | stable | 61 | 15.05 | 14.98 | 66.733 | 66.738 | 66.741 | 0 | 59 |
| PSP go | sky-merge | 67 | 16.74 | 14.98 | 66.728 | 66.739 | 66.747 | 39 | 0 |
| PPSSPP | stable | 124 | 30.84 | 29.97 | 33.367 | 33.367 | 33.367 | 39 | 78 |
| PPSSPP | sky-limit | 162 | 40.46 | 29.97 | 16.684 | 33.367 | 33.367 | 39 | 39 |
| PPSSPP | sky-copy | 201 | 50.20 | 29.97 | 16.684 | 33.366 | 33.367 | 39 | 0 |
| PPSSPP | sky-merge | 201 | 50.20 | 29.97 | 16.684 | 33.366 | 33.367 | 39 | 0 |

1 枚あたりの平均 ms。末列だけ最大値。命令生成とメッシュ生成などは CPU の内訳で、一部 GE と並行。GE 待ちは CPU が完了を待った時間で、GE 自体の実行時間は計測していない。

| 環境 | 描画 | CPU | 進行 | 命令生成 | 調査 | メッシュ | 遠景 | GE待ち | VBlank待ち | 最大更新 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| PSP go | stable | 25.803 | 1.350 | 11.369 | 2.076 | 8.136 | 0.330 | 30.916 | 9.711 | 12.704 |
| PSP go | sky-merge | 21.309 | 1.250 | 9.288 | 2.130 | 4.491 | 1.570 | 31.502 | 6.923 | 15.523 |
| PPSSPP | stable | 11.846 | 0.205 | 2.233 | 0.682 | 7.857 | 0.476 | 8.323 | 12.250 | 11.954 |
| PPSSPP | sky-limit | 5.733 | 0.158 | 2.233 | 0.522 | 2.099 | 0.332 | 8.319 | 10.658 | 6.687 |
| PPSSPP | sky-copy | 5.099 | 0.128 | 2.233 | 0.459 | 1.652 | 0.241 | 8.311 | 6.506 | 12.571 |
| PPSSPP | sky-merge | 4.461 | 0.128 | 2.233 | 0.459 | 1.014 | 0.241 | 8.311 | 7.144 | 9.284 |

描画と書き戻しは 1 枚あたりの平均。最終列は計測中に記録した空き。

| 環境 | 方式 | 面 | 頂点 | 描画命令 | 行列変更 | テクスチャ変更 | 書き戻しB | 補完最大 | 待ち最大 | メッシュ最大B | 空きB |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| PSP go | stable | 22169.0 | 88676.0 | 550.0 | 157.0 | 2.0 | 3021.6 | 0 | 1 | 3067904 | 52247296 |
| PSP go | sky-merge | 22170.0 | 88679.8 | 550.0 | 157.0 | 2.0 | 20257.0 | 0 | 0 | 3091968 | 52247296 |
| PPSSPP | stable | 22169.9 | 88679.7 | 550.0 | 157.0 | 2.0 | 12877.7 | 0 | 1 | 3084288 | 19740928 |
| PPSSPP | sky-limit | 22170.0 | 88679.9 | 550.0 | 157.0 | 2.0 | 9117.4 | 0 | 1 | 3091968 | 19740672 |
| PPSSPP | sky-copy | 22170.0 | 88679.9 | 550.0 | 157.0 | 2.0 | 6752.3 | 0 | 0 | 3091968 | 19740160 |
| PPSSPP | sky-merge | 22170.0 | 88679.9 | 550.0 | 157.0 | 2.0 | 6752.3 | 0 | 0 | 3091968 | 19740928 |

PPSSPP の 4 枚の画面は同一。全試験で中心欠落、地形補完、容量による拒否は 0。実機の sky-merge は更新のたびに書き戻すため転送量と最大更新時間が増加した。平均は約 11% 向上したが、1% Low は変わらず、VBlank は 240 回中 173 回を逃した。通常版の 30 fps と実効 59.94 fps のどちらの達成も示さない。

### 視野外の面と造石機の交互更新

前節と同じ負荷と試験時間。PSP go は c99d4bc と 71b3b47、PPSSPP は 8d22e2f と 71b3b47。PPSSPP の sky-window を 71b3b47 でも再計測し、平均 fps、更新数、終点の画面が一致した。全試験で差し替え 39 回、更新待ち・補完・中心欠落・生成拒否は 0。sky-cycle はこのうち 37 回で前のメッシュを再利用した。

フレーム時間は ms。差し替えは生成数から初期の 169 を引いた値。待ちは処理中または待ち行列が残るフレーム数。

| 環境 | 描画 | 枚数 | fps | 1%Low | p50 | p95 | p99 | 差し替え | 待ち |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| PSP go | sky-window | 67 | 16.74 | 14.98 | 66.727 | 66.737 | 66.743 | 39 | 0 |
| PSP go | sky-cycle | 80 | 19.82 | 14.98 | 50.050 | 50.060 | 66.736 | 39 | 0 |
| PPSSPP | sky-merge | 201 | 50.20 | 29.97 | 16.684 | 33.366 | 33.367 | 39 | 0 |
| PPSSPP | sky-slabs | 201 | 50.20 | 29.97 | 16.684 | 33.366 | 33.367 | 39 | 0 |
| PPSSPP | sky-window | 201 | 50.20 | 29.97 | 16.684 | 33.366 | 33.367 | 39 | 0 |
| PPSSPP | sky-cycle | 238 | 59.45 | 35.96 | 16.683 | 16.684 | 16.684 | 39 | 0 |

1 枚あたりの平均 ms。末列だけ最大値。命令生成とメッシュ生成などは CPU の内訳で、一部 GE と並行。GE 待ちは CPU が完了を待った時間で、GE 自体の実行時間は計測していない。

| 環境 | 描画 | CPU | 進行 | 命令生成 | 調査 | メッシュ | 遠景 | GE待ち | VBlank待ち | 最大更新 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| PSP go | sky-window | 19.639 | 1.237 | 7.826 | 2.133 | 4.506 | 1.567 | 26.799 | 13.296 | 15.514 |
| PSP go | sky-cycle | 15.210 | 1.059 | 9.306 | 0.687 | 0.211 | 1.308 | 26.308 | 8.927 | 16.005 |
| PPSSPP | sky-merge | 4.461 | 0.128 | 2.233 | 0.459 | 1.014 | 0.241 | 8.311 | 7.144 | 9.284 |
| PPSSPP | sky-slabs | 4.227 | 0.128 | 1.999 | 0.459 | 1.014 | 0.241 | 7.516 | 8.173 | 9.284 |
| PPSSPP | sky-window | 4.500 | 0.128 | 2.272 | 0.459 | 1.014 | 0.241 | 6.784 | 8.631 | 9.284 |
| PPSSPP | sky-cycle | 3.151 | 0.108 | 2.272 | 0.136 | 0.046 | 0.204 | 6.783 | 6.885 | 9.447 |

描画と書き戻しは 1 枚あたりの平均。最終列は計測中に記録した空き。

| 環境 | 方式 | 面 | 頂点 | 描画命令 | 行列変更 | テクスチャ変更 | 書き戻しB | 補完最大 | 待ち最大 | メッシュ最大B | 空きB |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| PSP go | sky-window | 19421.0 | 77683.9 | 491.0 | 156.0 | 2.0 | 20257.0 | 0 | 0 | 3091968 | 52242176 |
| PSP go | sky-cycle | 19421.0 | 77683.9 | 491.0 | 156.0 | 2.0 | 16965.2 | 0 | 0 | 3091968 | 52238848 |
| PPSSPP | sky-merge | 22170.0 | 88679.9 | 550.0 | 157.0 | 2.0 | 6752.3 | 0 | 0 | 3091968 | 19740928 |
| PPSSPP | sky-slabs | 20296.0 | 81183.9 | 495.0 | 156.0 | 2.0 | 6752.3 | 0 | 0 | 3091968 | 19740160 |
| PPSSPP | sky-window | 19421.0 | 77683.9 | 491.0 | 156.0 | 2.0 | 6752.3 | 0 | 0 | 3091968 | 19735808 |
| PPSSPP | sky-cycle | 19421.0 | 77684.0 | 491.0 | 156.0 | 2.0 | 5702.6 | 0 | 0 | 3091968 | 19732480 |

PSP go の sky-merge → sky-window は GE 完了待ちが 4.704 ms 減ったが、VBlank 待ちが 6.373 ms 増えた。どちらも 3 周期 28 枚・4 周期 39 枚。実機の最終画像は同じ tick 3188 で一致した。

sky-cycle は 3 周期 78 枚・4 周期 2 枚。VBlank 待ちを除いた経過は sky-window の 46.449 ms から 41.528 ms へ短縮。メッシュ生成の平均は 4.506 → 0.211 ms。命令生成の平均は 7.826 → 9.306 ms、最大更新も 15.514 → 16.005 ms に増えた。全体の平均は stable より約 31.7% 高いが 1% Low は 14.98 fps のまま。単発試験での差であり、実機で 30 fps と 59.94 fps はともに未達。

[再利用条件と映像比較](optimization-history.md#造石機で前のメッシュを使い直す)。[実機の生産と保存の照合](foundry.md#psp-go-で上下の回収を確認)。

### 操作版で 7 設備の島を開く

ab250bd の操作試験。PPSSPP、シード 7、詳細 13×13、遠景 512 m、通常の照明と機械の模様を使用。通常設定と、下層の再利用と周期的な地形の差し替えを加えた cycle を比較した。実機向け計測の sky-window はこの比較には含めない。メニューから 7 設備の島を読み込み、自由飛行で再開し、近くから塔と造石機を眺めた後にポーズして保存する。通常版の保存領域から隔離し、計測はゲームに復帰後の区間 2 のみ。ディスクの入出力、メニューと再開直後の 1 回目の画面交換は除外した。

```sh
python3 tools/automation/check_demo.py --time-play --group foundry
python3 tools/automation/check_demo.py --time-play --group foundry --preview-cycle
```

| PPSSPP | 枚数 | 平均 fps | 1% Low | p50 ms | p95 ms | p99 ms | CPU ms | GE 待ち ms | VBlank 待ち ms | 逃した VBlank | 待ち件数の累計 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 通常の設定 | 183 | 39.89 | 29.97 | 33.366 | 33.367 | 33.367 | 6.822 | 7.739 | 10.506 | 92 | 49 |
| cycle | 269 | 58.63 | 29.97 | 16.683 | 16.684 | 33.367 | 3.035 | 7.800 | 6.218 | 6 | 2 |

中心欠落、補完、拒否は 0。遠景の最大はどちらも 951 µs。開始はともに tick 2953、最後は 3226 と 3227。182 組で tick、座標、向き、操作が一致し、うち 136 組で描画数と更新待ちも一致した。試験版で 43 回の再利用を検出した。ロード、稼働中 2 枚、保存の 4 枚の画像は一致。保存はそれぞれ PC の同じ tick と全バイト一致。1% Low は変わらず単発計測のため試験版にとどめた。

### トラップタワーの上から箱まで飛ぶ

27efcef。シード 7、13×13、遠景 512 m、VSync あり、各 4 秒。上昇 30 tick、前進 155 tick、70 tick 目から 132 tick 下降する自由飛行。通常の入力で座標 (25,84,29) から (17,60,17) に進んだ。プレイヤーは同じチャンク内を移動し、塔のある範囲は稼働を続けた。高度 200 m の滑空や境界越えの性能とは区別する。各試験で差し替え 39 回、sky-cycle で 37 回再利用した。

フレーム時間は ms。差し替えは生成数から初期の 169 を引いた値。待ちは処理中または待ち行列が残るフレーム数。

| 環境 | 描画 | 枚数 | fps | 1%Low | p50 | p95 | p99 | 差し替え | 待ち |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| PSP go | sky-cycle | 80 | 19.82 | 14.98 | 50.051 | 50.057 | 66.734 | 39 | 0 |
| PPSSPP | sky-window | 201 | 50.20 | 29.97 | 16.684 | 33.366 | 33.367 | 39 | 0 |
| PPSSPP | sky-cycle | 238 | 59.45 | 35.96 | 16.683 | 16.684 | 16.684 | 39 | 0 |

1 枚あたりの平均 ms。末列だけ最大値。命令生成とメッシュ生成などは CPU の内訳で、一部 GE と並行。GE 待ちは CPU が完了を待った時間で、GE 自体の実行時間は計測していない。

| 環境 | 描画 | CPU | 進行 | 命令生成 | 調査 | メッシュ | 遠景 | GE待ち | VBlank待ち | 最大更新 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| PSP go | sky-cycle | 17.266 | 1.185 | 11.323 | 0.686 | 0.212 | 1.317 | 22.610 | 10.565 | 16.002 |
| PPSSPP | sky-window | 4.353 | 0.159 | 2.094 | 0.459 | 1.014 | 0.241 | 6.063 | 9.500 | 9.285 |
| PPSSPP | sky-cycle | 3.049 | 0.134 | 2.145 | 0.136 | 0.046 | 0.204 | 6.003 | 7.766 | 9.447 |

描画と書き戻しは 1 枚あたりの平均。最終列は計測中に記録した空き。

| 環境 | 方式 | 面 | 頂点 | 描画命令 | 行列変更 | テクスチャ変更 | 書き戻しB | 補完最大 | 待ち最大 | メッシュ最大B | 空きB |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| PSP go | sky-cycle | 17663.0 | 70652.6 | 445.1 | 149.4 | 2.0 | 16981.4 | 0 | 0 | 3091968 | 52240640 |
| PPSSPP | sky-window | 17670.9 | 70684.1 | 445.1 | 149.4 | 2.0 | 6766.6 | 0 | 0 | 3091968 | 19738112 |
| PPSSPP | sky-cycle | 17652.4 | 70610.2 | 444.7 | 149.4 | 2.0 | 5716.8 | 0 | 0 | 3091968 | 19734272 |

実機 sky-cycle の更新は 3 周期 78 枚、4 周期 2 枚。VBlank 待ち以外は平均 39.889 ms。地形補完、生成拒否、中心欠落、衝突は 0。全試験で終点 tick 3191 の PC に回収数、保存長と CRC32 が一致した。実機の比較対象は固定視点と違い 1 方式のみ。

PPSSPP の再現は `python3 tools/automation/run_benchmark.py --target ppsspp --scenario walk --view tower-pass --duration 4 --renderer sky-cycle --capture`。固定刻みの映像は `python3 tools/automation/record.py tower-pass --duration 4 --renderer sky-cycle --keep-source`。後者で sky-window と 120 枚の圧縮前の RGB が一致した。101 種類の画像があり、停止後の重複を含む。録画の毎秒 30 枚は処理能力の評価に使わない。

## 3 台同時の地形更新

b2a752a の `tower-lines`。詳細 13×13、遠景 512 m、標準クリップ、VSync あり、各 4 秒。sky-window に複数の変更区画の待ち順を追加したのが sky-fair。sky-cycle のメッシュ再利用は使わない。造石機が 1 台だった試験とは向き、仰角、高度、編集数が異なる。

| 対象 | 平均 fps | 1% Low | p50 / p95 / p99 ms | CPU ms | GE 待ち ms | VBlank 待ち ms | 公開 | 待ちあり / 枚数 |
|---|---:|---:|---|---:|---:|---:|---:|---:|
| PPSSPP sky-window | 30.84 | 29.97 | 33.367 / 33.367 / 33.367 | 11.054 | 6.728 | 14.637 | 117 | 78 / 124 |
| PPSSPP sky-fair | 30.84 | 29.97 | 33.367 / 33.367 / 33.367 | 11.065 | 6.728 | 14.626 | 117 | 78 / 124 |
| PSP go sky-fair | 15.49 | 14.98 | 66.733 / 66.737 / 66.748 | 25.065 | 27.189 | 12.300 | 56 | 59 / 62 |

各時間は 1 枚の平均。実機はシミュレーション 2.092、地形調査 3.745、面生成 6.062、遠景 2.440、描画命令生成 8.449 ms。GE 待ちは CPU 側の同期にかかった時間。GE の演算時間は未測定。全 3 試験で中心の欠落、補完、拒否は 0。

PPSSPP は両方式で各 39 回公開、各 38 回の素材の切り替え、同じ画面を取得。実機では 236 tick 進み、左から公開は 19 / 19 / 18 回、石があったのは 10 / 10 / 11 回、公開間の切り替えは 11 / 12 / 12 回。初期表示と各回の表示時間はこの切り替え回数に含まない。待ちの最大は 3 区画。実機の全フレームを録画した値ではない。

[固定刻みの映像](foundry.md#3-台の造石機と上下の回収箱)で負荷が高い場合の見落としを比較できる。同じ公開数でも見え方が改善した。実機では地形更新に余裕がなく、実効 59.94 fps に届いていない。

### 複数の造石機の頂点を再利用する

同じ 3 台の島、13×13、512 m、各 4 秒。sky-bank は 3 地点の前の頂点を保持。sky-batch はさらに、待ち行列の先頭も再利用可能なら続けて反映する。[処理の条件](optimization-history.md#3-か所の頂点を保持する)を参照。PPSSPP の両方を 67605cc で実行。実機は順に db8d65c、67605cc。変更前の sky-fair は b2a752a。

| PSP go | 平均 fps | 1% Low | p50 / p95 / p99 ms | 公開 | 再利用 | 待ちあり / 枚数 | 書き戻し B |
|---|---:|---:|---|---:|---:|---:|---:|
| sky-fair | 15.49 | 14.98 | 66.733 / 66.737 / 66.748 | 56 | 0 | 59 / 62 | 1,973,632 |
| sky-bank | 19.57 | 14.97 | 50.050 / 66.725 / 66.818 | 74 | 67 | 76 / 79 | 2,592,928 |
| sky-batch | 19.57 | 14.98 | 50.050 / 66.730 / 66.738 | 107 | 100 | 10 / 79 | 2,405,216 |

| 1 枚平均 ms | CPU | 調査 | 面生成 | 遠景 | 命令生成 | GE 待ち | VBlank 待ち |
|---|---:|---:|---:|---:|---:|---:|---:|
| 実機 sky-fair | 25.065 | 3.745 | 6.062 | 2.440 | 8.449 | 27.189 | 12.300 |
| 実機 sky-bank | 17.824 | 1.533 | 0.639 | 2.442 | 9.043 | 26.891 | 6.368 |
| 実機 sky-batch | 16.780 | 2.007 | 0.639 | 1.394 | 8.279 | 27.115 | 7.186 |
| PPSSPP sky-bank | 4.218 | 0.387 | 0.120 | 0.600 | 2.532 | 6.725 | 6.163 |
| PPSSPP sky-batch | 3.941 | 0.387 | 0.120 | 0.230 | 2.532 | 6.725 | 6.440 |

調査には再利用の照合も含む。CPU の内訳の一部を掲載。GE 待ちはホスト CPU が完了を待った時間。PSP go の最大更新時間は 14.885 → 15.565 ms と増えた。両者とも VBlank を 163 回逃しており、1% Low の改善や 30 fps の達成は確認できない。

PPSSPP で sky-fair の 30.84 fps から sky-bank の 58.45 fps まで改善した。sky-bank と sky-batch はともに 234 枚、58.45 fps、1% Low 29.97、p50 / p95 / p99 は 16.683 / 16.684 / 33.367 ms、117 回中 111 回の再利用、最大更新 9.802 ms。待ちが残る枚数は 78 → 4、書き戻し量 4,087,968 → 2,600,864 B。実機でも公開回数を増やせたが、フレーム時間の改善は頂点再利用の段階で止まった。比較用に保持する。

## 操作版で造石機を 3 台同時に動かす

255d224 の島と 6c0c9be の比較機能を使用。PPSSPP の計測版、13×13、512 m、VSync あり。プレイ中のポーズメニューで 2 番目の島を選び、上階と造石機を見渡す位置から 4.6 秒間操作せずに待って保存。比較したのは再開から次のポーズまでの区間のみ。初期の島やメニューの時間は含めない。既存の [PSP go の描画試験](#複数の造石機の頂点を再利用する)とは視点をそろえたが、動作時間、UI、搬送処理、描画素材が異なる。

```sh
source tools/setup/env.sh
python3 tools/automation/check_demo.py --group cutters --time-play
for mode in cycle fair bank batch; do
    python3 tools/automation/check_demo.py --group cutters --time-play --preview-"$mode"
done
```

| 方式 | 平均 fps | 1% Low | p50 / p95 / p99 ms | 更新待ちあり / 枚数 | 逃した VBlank |
|---|---:|---:|---|---:|---:|
| stable | 30.51 | 29.97 | 33.367 / 33.367 / 33.367 | 135 / 140 | 135 |
| cycle | 30.51 | 29.97 | 33.367 / 33.367 / 33.367 | 90 / 140 | 135 |
| fair | 30.51 | 29.97 | 33.367 / 33.367 / 33.367 | 90 / 140 | 135 |
| bank | 58.63 | 29.97 | 16.683 / 16.684 / 33.367 | 91 / 269 | 6 |
| batch | 58.63 | 29.97 | 16.683 / 16.684 / 33.367 | 4 / 269 | 6 |

| 方式 | CPU ms | うち遠景同期 ms | GE 完了待ち ms | VBlank 待ち ms | 再利用 |
|---|---:|---:|---:|---:|---:|
| stable | 11.209 | 0.317 | 8.500 | 13.058 | 無効 |
| cycle | 10.857 | 0.948 | 8.570 | 13.341 | 0 |
| fair | 10.913 | 0.939 | 8.504 | 13.350 | 0 |
| bank | 3.771 | 0.493 | 8.509 | 4.772 | 138 |
| batch | 3.522 | 0.182 | 8.509 | 5.021 | 138 |

時間は 1 枚あたりの平均。遠景は `horizon_us`、GE 完了待ちは CPU 側の同期待ちで、GE の演算時間は未計測。再利用は最後の島の累計。5 方式とも中心欠落、拒否、遠景補完、VBlank を挟まない交換は 0。

bank と batch は 269 枚すべてで相対 tick、視点、入力が一致し、182 枚で面数、呼出数、補完数、待ち数も一致。読込、開始、終了前、保存後の画像 4 枚は同一。両方式で交換が 2 周期かかったのは相対 tick 5、7、9、11、13、15。最初の 6 回を含めて実効 59.94 fps は未達。batch で改善したのは反映待ちと遠景同期の平均時間。通常版の既定値は変更しない。

最初の 3 方式は 275 tick 後に上と下で羽が各 6 → 7 個、3 台とも箱の玄武岩が 165 → 187 個。後の 2 方式は 276 tick 後に各 7 個、各 188 個。経過が 1 tick 異なるので、保存はそれぞれ同じ時点で PC と全バイト照合した。前者は 11,847 B、後者は 11,877 B。計測を外した通常版と batch でも同じ結果。

## 読込時の地形に最初に戻るとき

0e5cc6f の `--preview-initial` と `sky-initial`。[3 台分の同時反映](#複数の造石機の頂点を再利用する)に、最初に読み込んだ面を再利用する処理を追加。全条件で詳細 13×13、遠景 512 m、標準クリップ、VSync あり。操作版は再開から 4.6 秒、専用試験は各 4 秒。1 枚に要した VBlank が 0 回の交換はなかった。1% Low は PPSSPP 29.97、実機 14.97〜14.98 fps。

| 測定 | 平均 fps | p50 / p95 / p99 ms | 再利用 | 更新待ちあり / 枚数 | 逃した VBlank |
|---|---:|---|---:|---:|---:|
| PPSSPP 操作版 batch | 58.63 | 16.683 / 16.684 / 33.367 | 138 | 4 / 269 | 6 |
| PPSSPP 操作版 initial | 59.29 | 16.683 / 16.684 / 33.366 | 141 | 2 / 272 | 3 |
| PPSSPP 専用 sky-batch | 58.45 | 16.683 / 16.684 / 33.367 | 111 | 4 / 234 | 6 |
| PPSSPP 専用 sky-initial | 59.20 | 16.683 / 16.684 / 33.366 | 114 | 2 / 237 | 3 |
| PSP go sky-batch | 19.57 | 50.050 / 66.730 / 66.738 | 100 | 10 / 79 | 163 |
| PSP go sky-initial | 16.67 | 66.727 / 66.740 / 66.812 | 103 | 8 / 67 | 174 |

| 新方式、平均 ms | CPU | GE 完了待ち | VBlank 待ち |
|---|---:|---:|---:|
| PPSSPP 操作版 | 3.432 | 8.512 | 4.920 |
| PPSSPP 専用 | 3.836 | 6.728 | 6.326 |
| PSP go 専用 | 20.521 | 26.403 | 13.055 |

操作版では同じ視点、相対 tick、入力の 268 枚を確認し、うち 266 枚は描画数と待ち数も一致。読込から保存までの画像 4 枚はすべて同一。両方とも 276 tick、各箱に玄武岩 188 個、羽は上下とも 7 個。11,877 B の保存全体が PC と一致。計測を外した initial でも同じ結果。7 設備と 32 灯も再確認した。

PSP go では画面交換までに 4 周期かかった枚数が 5 / 79 → 40 / 67 に増えた。CPU の描画命令生成は平均 8.279 → 10.896 ms。地形調査は 2.007 → 2.489、面生成は 0.639 → 0.759、遠景は 1.394 → 1.644 ms。最大更新は 15.565 → 16.397 ms。新方式は 109 回中 103 回を再利用し、書き戻しは 2,448,352 B。CPU 側の GE 完了待ちから GE の処理時間は求められない。両版とも終点で 20,798 面、83,192 頂点、554 回の描画。各 1 回のため、[遅くなった要因](optimization-history.md#最初に読み込んだ面の再利用)の特定には至っていない。実効 59.94 fps は未達。

```sh
python3 tools/automation/check_demo.py --group cutters --time-play --preview-initial
python3 tools/automation/run_benchmark.py --target ppsspp --scenario walk --view tower-lines --duration 4 --renderer sky-initial --capture
python3 tools/automation/record.py tower-lines --duration 4 --renderer sky-initial --keep-source
```

## 造石機の待ち件数から反映数を求める

PPSSPP の操作版で `--group cutters --time-play` を付けて記録した 2 つのフォルダーを指定する。

```sh
python3 tools/automation/play_timing.py cutters "$BEFORE" "$AFTER"
```

`before.cutter_work` と `after.cutter_work` は、島を読んでメニューを閉じてから保存画面を開くまでの第 2 区間だけを使う。PC の `foundry` で同じセーブを復元し、2,952 tick から 300 tick を 1 tick ずつ進めて、6 tick ごとに (0, 0)、(1, 0)、(2, 0) のみが変わることを検査した。新しい周期が始まると、前の未反映分は新しい変更に置き換わり、3 区画の更新が必要になる。そこから処理途中の 1 件も含むフレーム末の待ち件数を引くと、何区画を反映したか推定できる。視点が違う、再開の START 以外の入力がある、1 周期以上時刻が飛ぶ、補完や容量不足がある場合などは集計しない。

| 方式 | 周期数 | 上書き | 最後の待ち | 反映数の推定 | 3 区画同時の枚数 |
|---|---:|---:|---:|---:|---:|
| stable | 45 | 88 | 2 | 45 | 0 |
| cycle | 45 | 0 | 0 | 135 | 0 |
| fair | 45 | 0 | 0 | 135 | 0 |
| bank | 46 | 0 | 2 | 136 | 0 |
| batch | 46 | 0 | 0 | 138 | 44 |
| initial | 46 | 0 | 0 | 138 | 45 |

反映数 `inferred_publications` は `cycles` の 3 倍から `superseded` と `remaining` を引いた値。上書きは表示待ちの旧状態を数える。箱の中身と、他の区間も含む再利用回数は別に計測した。

| initial の分類 | 枚数 | 平均 CPU ms | 平均 GE 完了待ち ms | CPU と待ちの合計の最大 ms | 逃した VBlank |
|---|---:|---:|---:|---:|---:|
| 更新なし | 224 | 2.525 | 8.517 | 11.064 | 0 |
| 1 区画 | 3 | 11.890 | 8.504 | 20.926 | 3 |
| 3 区画 | 45 | 7.385 | 8.487 | 16.213 | 0 |

`by_count` のキーは更新なしの `idle`、未完のまま反映 0 件の `partial`、反映した区画数の 1、2、3。観測した分類だけ出す。各時間は µs で、CPU、GE 完了待ち、VBlank 待ち、遠景同期の平均を記録。最大値 `peak_cpu_ge_us` はフレームごとに CPU と GE 完了待ちを足した値で、VBlank 待ちとバッファ交換を除く。初回の 3 枚で遅れた。再利用できた 45 枚でも最大値は 1 周期の約 0.47 ms 手前。GE の実処理時間は不明。PSP go の専用試験にこの区間別のログはなく、分類結果は PPSSPP に限る。

## 満杯から中央の造石機を再開

2533aeb の tower-unload、sky-cycle。PSP go で 4 秒 80 フレーム、平均 19.98 fps、1% Low 19.95 fps、p95 50.06 ms、p99 50.12 ms。1 フレームあたり CPU 13.672 ms、GE 同期待ち 23.965 ms、VBlank 待ち 12.390 ms。同期に要した CPU 側の時間から GE の総実行時間は求めない。メッシュ再利用は 23 / 25、拒否、持ち越し、中心欠落、補完は 0。PPSSPP は 59.95 fps。[再稼働は中央だけ](foundry.md#実機で満杯の中央の箱を空ける)のため 3 台同時の比較や Balanced 達成の判定には使わない。

### 浅瀬の透明度と距離別の負荷

506e865 の[水面の試験](experiments.md#水面を透かしたときの岸と水槽)。PPSSPP、ソフトウェア描画、垂直同期あり。13×13、512 m を維持し、立ち位置を固定して通常の視点操作で右へ 24 tick、左へ 24 tick。準備済みの島を読み直した後の操作区間だけを比較した。水面の有無、GPU 以外の負荷、画角が異なる場面同士を比較しない。

| 場所・上限 | CPU µs | GE 完了待ち µs | VBlank 待ち µs | 追加配列容量 B |
|---|---:|---:|---:|---:|
| 海岸・不透明 | 2,462 | 4,564 | 9,655 | 0 |
| 海岸・4 m | 2,518 | 4,631 | 9,531 | 58,392 |
| 海岸・8 m | 2,487 | 4,827 | 9,367 | 120,024 |
| 水槽・不透明 | 2,694 | 8,657 | 5,329 | 0 |
| 水槽・4 m | 2,801 | 8,570 | 5,310 | 30,744 |
| 水槽・8 m | 2,808 | 8,592 | 5,281 | 45,720 |

各条件 275 区間。平均 59.940 fps、1% Low 59.938 fps。p50 / p95 / p99 は 16.683 / 16.684 / 16.684 ms。交換ごとに 1 VBlank、中心欠落・補完・拒否・透過の上限到達は 0。表は 1 区間あたりの平均と、終了時点の水面関連の配列容量。GPU の処理時間は未測定。CPU が長くなると完了待ちが短く見える場合がある。固定位置での結果であり、視点を平行移動して地形を作る費用と実機の 60 fps は未検証。

不透明、4 m、8 m の PBP の SHA-256 先頭は順に 24b5a3e7、97b45764、b95fe236。各場所で初期状態、tick ごとの入力、各交換時のカメラ、保存が 3 方式で一致。PC の全バイト照合は海岸 78 B、水槽 9,017 B。合計 480 枚を撮影し、2 本の横並び動画を作成。各方式で 19 枚目の左上の陸・空と表示は一致。赤成分の変化した画素は不透明から 4 m / 8 m で海岸 9,824 / 17,024、水槽 5,161 / 14,359。砂の段差や床の市松模様を確認した。8 m でも沖は青く平坦に見え、砂の上に細い線が残る。歩行、低い視点、深場と夜間は採用前に検証する。

### 歩いて海に出入りする場合

[砂浜の固定入力](experiments.md#砂浜と水中を歩いて往復する)、40bea94 相当の水中描画。PPSSPP の 13×13、512 m、VSync、275 tick。開始時と終了時は岸、途中で水面を出入りする。CPU、GE 完了待ち、VBlank 待ちは区間平均の ms。GE の実行時間は未測定。

| 水面 | 区間 | fps | 1% Low | p50 / p95 / p99 ms | CPU | GE 待ち | VBlank 待ち | 逃した VBlank | 追加配列 B |
|---|---:|---:|---:|---|---:|---:|---:|---:|---:|
| 不透明 | 273 | 59.50 | 35.96 | 16.683 / 16.684 / 16.684 | 4.394 | 3.582 | 8.826 | 2 | 0 |
| 4 m | 259 | 56.45 | 29.97 | 16.683 / 33.366 / 33.367 | 8.173 | 1.986 | 7.552 | 16 | 77,016 |
| 8 m | 227 | 49.48 | 19.98 | 16.683 / 33.367 / 50.050 | 10.514 | 2.134 | 7.560 | 48 | 156,888 |

追加配列は水上の透過用。全方式で各カメラを PC の同じ tick と照合し、223 B の保存が一致。中心欠落・拒否 0、補完最大 13。遠景更新の最大は 0.990〜0.991 ms、各 28 区間で 0.5 ms を超えた。水面の透過と地形更新を個別に調べる必要がある。実機の同じ歩行は未測定。

### 水面付近の切り取りを減らす

[浮上後の高さを保つ修正](experiments.md#水面での跳ね返りと上陸)後の d2f91c1 相当を基準に、ff7fb0e の水面の試験版だけで変換後の四角形を分類。PSP go では未測定。上の砂浜と同じ 275 tick、PPSSPP ソフトウェア描画、VSync、13×13、512 m。不透明は同じバイナリを両方の比較で使用。浮上前の 8 m の測定値 49.48 fps はカメラ経路が変わるので下表の差に含めない。

| 水面 | 切取り | 区間 | fps | 1% Low | p50 / p95 / p99 ms | CPU ms | GE 待ち ms | VBlank 待ち ms | 逃した VBlank |
|---|---|---:|---:|---:|---|---:|---:|---:|---:|
| 不透明 | なし | 273 | 59.50 | 35.96 | 16.683 / 16.684 / 16.684 | 4.385 | 3.553 | 8.865 | 2 |
| 4 m | 従来 | 259 | 56.45 | 29.97 | 16.683 / 33.366 / 33.367 | 9.563 | 1.919 | 6.229 | 16 |
| 4 m | 分類 | 266 | 57.98 | 29.97 | 16.683 / 16.684 / 33.367 | 6.914 | 1.906 | 8.424 | 9 |
| 8 m | 従来 | 197 | 42.94 | 19.98 | 16.684 / 50.050 / 50.050 | 13.038 | 2.201 | 8.047 | 78 |
| 8 m | 分類 | 254 | 55.36 | 29.97 | 16.683 / 33.367 / 33.367 | 9.095 | 1.981 | 6.983 | 21 |

水面で移動する 150〜210 tick のうち、両方で描画された 4 m の 61 組、8 m の 31 組で平均 CPU は 13.647 → 7.437 ms、27.084 → 11.396 ms。GE 完了待ちは同じ範囲で 1.175 → 1.175、1.218 → 1.217 ms。CPU 側の待ちを GPU 実処理時間として扱わない。追加配列の容量は各 58,392 / 156,888 B で変化なし。全条件で中心欠落と拒否 0、補完の最大 13。[画像の比較](optimization-history.md#水面と水底の切り取りを省略する条件)も実施。実効 59.94 fps は未達。

### 高床の夜に自然出現を待つ

[高床の試験](foundry.md#den-なしの高床と開放した水路)、島 7、安定描画、13×13、512 m、観察台で静止、各 4 秒。カメラと描画距離を固定。PC で 540 tick まで準備し、出現から回収まで 239 tick をそれぞれの環境で進めた。

| 環境 | フレーム | fps | 1% Low | p50 / p95 / p99 ms | CPU ms | 描画命令生成 ms | GE 待ち ms | VBlank 待ち ms |
|---|---:|---:|---:|---|---:|---:|---:|---:|
| PPSSPP | 240 | 59.95 | 59.94 | 16.683 / 16.684 / 16.684 | 2.193 | 2.014 | 5.771 | 8.714 |
| [PSP go](../hardware/psp-go.md#自然出現する高床の夜) | 120 | 29.85 | 24.26 | 33.370 / 33.424 / 33.426 | 7.264 | 6.512 | 23.662 | 2.559 |

描画命令生成は CPU の内数。1 フレーム平均 16,489 面、65,959 頂点、372 呼出、行列 140.45 回、テクスチャ 2 回。書き戻しは PPSSPP 88 B、実機 104 B。実機は地形を含めた初期化 3.258 秒、メッシュのピーク 3,166,208 B、終了時空き 52,145,920 B、実行中のメッシュ生成 0、遠景同期平均 0.053 ms。両方で補完・待ち・中心欠落・拒否は 0。実機は 241 VBlank で 120 回交換し、待ちなし交換 0。GE 同期待ちだけで約 23.7 ms を占める。GPU 実行時間は直接測定していない。実効 59.94 fps は未達。同じ島で近距離と遠景の提出を別々に調べる。

### 流水による移動と砂浜の往復

[水路](experiments.md#流れを横切るチャンク境界)の比較は 4 秒、シード 7、13×13、512 m、安定描画、予算 14 ms、VSync あり。両環境でシミュレーションは 239 tick 進んだ。CPU は命令生成を含む。GE 待ちは CPU が完了を待った時間。GE の実行時間は直接測っていない。

| 水路 | 交換 | 平均 fps | 1% Low | p50 / p95 / p99 ms | CPU ms | 命令生成 ms | GE 待ち ms | VBlank 待ち ms |
|---|---:|---:|---:|---|---:|---:|---:|---:|
| PPSSPP | 239 | 59.70 | 44.95 | 16.683 / 16.684 / 16.684 | 3.234 | 2.410 | 6.108 | 7.407 |
| [PSP go](../hardware/psp-go.md#無操作で水路を下る) | 88 | 21.80 | 19.96 | 50.001 / 50.109 / 50.110 | 10.307 | 6.891 | 25.167 | 10.381 |

| 1 フレーム平均 | 面 | 頂点 | 呼出 | 行列 | テクスチャ | 書戻 B | メッシュ ms | 遠景同期 ms | 補完 / 待ち |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| PPSSPP | 18,736 | 74,969 | 471.93 | 176.97 | 2 | 2,106 | 0.332 | 0.074 | 0.38 / 0.38 |
| PSP go | 18,561 | 74,268 | 467.68 | 176.00 | 2 | 4,685 | 1.479 | 0.441 | 1.05 / 1.05 |

メッシュのピークは共に 3,172,352 B、終了時空きは順に 19,636,992 B と 52,139,008 B。初期 169 と移動時 13 チャンク。中心欠落・拒否とも 0。補完と待ちは最大 13 件。実機は 242 VBlank で 88 回交換し、待ちなし交換 0。シミュレーションは平均 0.361 ms。GE 完了待ちだけで 16.68 ms を超える。遠景同期は平均が目標内だがピークと経路全体の安定性は保証できない。実効 59.94 fps は未達。

自然海の比較は [砂浜の検査](experiments.md#砂浜と水中を歩いて往復する)の入力を更新した PPSSPP 計測版。視点は各表示時点の tick で PC と照合、275 tick 後の保存 223 B は全条件一致。3 方式とも中心欠落 0、補完ピーク 13。旧入力と速度が異なるので以前の砂浜の測定値とは直接比較しない。

| 水面 | 交換間隔数 | 平均 fps | 1% Low | p50 / p95 / p99 ms | CPU ms | GE 待ち ms | VBlank 待ち ms | 余分な VBlank | 水面 B |
|---|---:|---:|---:|---|---:|---:|---:|---:|---:|
| 不透明 | 273 | 59.50 | 35.96 | 16.683 / 16.684 / 16.684 | 4.146 | 3.798 | 8.859 | 2 | 0 |
| 4 m | 267 | 58.20 | 29.97 | 16.683 / 16.684 / 16.684 | 7.058 | 1.765 | 8.357 | 8 | 58,392 |
| 8 m | 254 | 55.36 | 29.97 | 16.683 / 33.367 / 33.367 | 9.672 | 1.822 | 6.565 | 21 | 156,888 |

4 m の透過でも手前の砂の段差を見通せる。距離を伸ばすと CPU 時間と取り逃す VBlank が増えた。透過は実験用として維持する。

### 水路と夜の塔で描画を分ける

fa3318f の `--terrain-pass`。PPSSPP でのみ実行する。照明・空・操作案内・カメラを含むゲームの更新を維持し、詳細 169 チャンクと遠景 361 パッチを全条件で生成する。描画の提出を分けて負荷を調べた。部分表示は画質も距離も目標の対象外。CPU 時間の中に命令生成が含まれる。いずれも VSync あり。異なるフレーム間隔で進むのでフレーム平均と終点の値を分ける。

| 4 秒の経路 | 提出 | 交換数 | 終点の面 / 頂点 / 呼出 | 平均 CPU / 命令生成 ms | 平均 GE 待ち / VBlank 待ち ms |
|---|---|---:|---|---|---|
| 水路 | 両方 | 239 | 19,002 / 76,008 / 477 | 3.234 / 2.410 | 6.108 / 7.407 |
| 水路 | 詳細 | 240 | 12,639 / 50,556 / 370 | 2.717 / 1.895 | 5.118 / 8.844 |
| 水路 | 遠景 | 240 | 6,363 / 25,452 / 107 | 1.472 / 0.650 | 0.981 / 14.226 |
| 夜の塔 | 両方 | 240 | 16,489 / 65,956 / 372 | 2.194 / 2.014 | 5.771 / 8.714 |
| 夜の塔 | 詳細 | 240 | 11,045 / 44,180 / 274 | 1.717 / 1.537 | 4.873 / 10.089 |
| 夜の塔 | 遠景 | 240 | 5,444 / 21,776 / 98 | 0.882 / 0.702 | 0.861 / 14.936 |

各経路で終点の面・頂点・呼出は詳細と遠景の和が全表示と一致。水路は全 3 条件で 329 tick、生成 182、補完合計 91。塔は 779 tick、生成 169、補完 0。初期保存と終点 CRC32、中心欠落と生成拒否 0 を確認。遠景を除くと左側の岸の隙間を含め水路で 8,080 画素、夜の塔で 34,622 画素が変わった。詳細を除くと 98,963、39,043 画素が変わった。描画の重なりや同期位置が変わるため、それぞれの GE 待ちを足しても GPU 実行時間は求められない。

### 水路と夜の塔で視野外の詳細を省く

612305f で既存の `window` を同じ 2 場面に適用した。16 m の高さごとの判定と、視錐台の境界を通る面の範囲を使う。両方の地形を描画し、解像度 480×272、詳細 13×13、遠景 512 m を維持した。映像の比較は[固定時刻の試験](experiments.md#水路と夜の塔の描画比較)を参照。

| 環境 / 経路 | 方式 | 平均面 / 呼出 | 命令生成 ms | CPU ms | GE 待ち ms | VBlank 待ち ms | 平均 / 1% Low fps |
|---|---|---|---:|---:|---:|---:|---|
| PPSSPP 水路 | stable | 18,736 / 471.9 | 2.410 | 3.234 | 6.108 | 7.407 | 59.70 / 44.95 |
| PPSSPP 水路 | window | 15,968 / 415.0 | 2.519 | 3.343 | 4.676 | 8.729 | 59.70 / 44.95 |
| PPSSPP 夜の塔 | stable | 16,489 / 372 | 2.014 | 2.194 | 5.771 | 8.714 | 59.95 / 59.94 |
| PPSSPP 夜の塔 | window | 11,258 / 254 | 1.871 | 2.051 | 3.064 | 11.564 | 59.95 / 59.94 |
| PSP go 夜の塔 | stable | 16,489 / 372 | 6.512 | 7.264 | 23.662 | 2.559 | 29.85 / 24.26 |
| PSP go 夜の塔 | window | 11,258 / 254 | 5.300 | 6.156 | 14.293 | 12.897 | 29.98 / 29.95 |

PPSSPP では送信面数が水路 14.78%、夜の塔 31.72% 減。水路では CPU が 0.109 ms 増えた。どちらも交換数や 1% Low は変わらなかった。

[PSP go](../hardware/psp-go.md#夜の塔で視野外の面を減らす)で夜の塔を比較。各 120 回の交換、VBlank 待ちを除いた経過は 30.939 → 20.461 ms。p50 / p95 / p99 は 33.370 / 33.424 / 33.426 → 33.364 / 33.379 / 33.384 ms。2 周期 119 枚と 3 周期 1 枚から全 120 枚が 2 周期になった。実験版は平均 45,035 頂点、行列 137.44 回、テクスチャ 2 回、書戻し 104 B。実行中のメッシュ生成なし、遠景同期平均 0.055 ms、メッシュピーク 3,166,208 B、終了時空き 52,102,400 B。中心欠落、生成拒否、補完、待ち行列、待ちなし交換は全て 0。

安定版との比較はそれぞれ別時刻の短い単発試験で、1% Low は少数のフレームに左右される。実機で GE 待ちは 9.369 ms 短くなったが VBlank 待ちは 10.338 ms 長くなった。描画と生成の重なりもあるため実 GPU 時間は不明。16.68 ms の目標には足りない。歩行や旋回中の実機性能も未測定。通常版は維持する。

### 浅い水路で模様を動かす負荷

[水路の内壁を修正](experiments.md#水路の内壁から森が見える問題)してから、4 m 透過の静止模様と流水の向きに沿う模様を比較。PPSSPP のソフトウェア描画、通常のプレイ経路に計測を追加。詳細 13×13、遠景 512 m、VSync あり。保存済みの島をロードし、メニューを閉じた後の約 4.59 秒。GE 待ちは CPU 側の同期待ち。GPU の実処理時間は未計測。

| 視点 | CPU ms 静止 → 流動 | GE 待ち ms | VBlank 待ち ms | fps / 1% Low 両版 | 水関連の確保 B 両版 |
|---|---|---|---|---|---:|
| 岸から東向きの流れ | 3.195 → 3.331 | 9.239 → 9.239 | 4.246 → 4.111 | 59.94 / 59.94 | 6,552 |
| 岸から西向きの流れ | 3.195 → 3.331 | 9.239 → 9.238 | 4.246 → 4.111 | 59.94 / 59.94 | 6,552 |
| 流される視点 | 3.867 → 3.907 | 6.042 → 6.042 | 6.832 → 6.793 | 59.72 / 44.95 | 7,512 |
| 海岸で旋回 | 2.520 → 2.526 | 4.631 → 4.631 | 9.529 → 9.524 | 59.94 / 59.94 | 58,392 |
| 水槽で旋回 | 2.808 → 2.813 | 8.565 → 8.565 | 5.307 → 5.302 | 59.94 / 59.94 | 30,744 |

全行 p50 / p95 / p99 は 16.683 / 16.684 / 16.684 ms。流されると 275 VBlank に交換 274 回、詳細の補完最大 13、遠景同期 0.5 ms 超 14 枚。ほかは各 275 回、補完 0。中心欠落、生成拒否、水の頂点不足は 0。静止模様の内壁修正前は流される視点で CPU 3.725 ms、GE 待ち 6.041 ms。壁の追加と模様の費用を分けた。

内壁修正後の砂浜往復は不透明 / 4 m / 8 m の順に 59.50 / 58.20 / 55.36 fps。1% Low は 35.96 / 29.97 / 29.97 fps、VBlank の取りこぼしは 2 / 8 / 21 回。模様の流動なし。PPSSPP の短時間測定に限定。通常版への採用と実機の達成判定は保留。

### 流水の高さを反映する費用

[同じ岸での操作](experiments.md#水源を回収して流れを戻す)。PPSSPP ソフトウェア描画。4 m の流れる模様 c9151b26 → これに高さと地形交換時の保持を加えた 6c1ee2c4。各 1 回、各 275 VBlank。CPU と GE 完了待ちは 1 枚あたりの平均。GE 待ちは CPU が同期で止まった時間。GPU 実行時間は測っていない。下表の平均と 1% Low は各組で同じ。日時やカメラを補間せず、同じ tick と位置と向きの数を比較した。

| 場面 | 共通視点 | fps / 1% Low | CPU ms | GE 待ち ms | 水面用領域 B |
|---|---:|---:|---:|---:|---:|
| 東向き | 275 | 59.94 / 59.94 | 3.331 → 3.357 | 9.239 → 9.227 | 6,552 → 9,948 |
| 西向き | 275 | 59.94 / 59.94 | 3.331 → 3.357 | 9.238 → 9.226 | 6,552 → 9,948 |
| 流送 | 273 | 59.72 / 44.95 | 3.907 → 3.977 | 6.042 → 6.035 | 7,512 → 10,908 |
| 回収と再設置 | 247 | 54.06 / 29.97 | 4.465 → 4.663 | 9.378 → 9.364 | 6,552 → 9,948 |
| 海岸を旋回 | 275 | 59.94 / 59.94 | 2.526 → 2.541 | 4.631 → 4.617 | 58,392 → 58,876 |
| 水槽を旋回 | 275 | 59.94 / 59.94 | 2.813 → 2.827 | 8.565 → 8.555 | 30,744 → 34,140 |

流送は 274 枚、最大 13 チャンクを遠景で補完。回収と再設置は 248 枚、27 回の VBlank 超過、p95 は 33.367 ms。残る 4 場面は各 275 枚。全場面で水面バッファの上限超過なし。回収時は描画を遅らせる対策でメッシュを待つ間も再判定が必要。CPU 平均で約 0.20 ms 増えた。比較は各 1 回で、個々の処理の単独費用や実機の余裕は判断できない。

[PSP go の確認](../hardware/psp-go.md#水面の変更後に造石機と二層の塔を再確認)は傾斜を無効にした専用の造石機。19.16 fps。通常版の速度目標と傾斜版の実機検証は引き続き未達。

## 曲がる水路の下降

7c959ee、Balanced、標準描画、VSync あり。上段の角、Z 境界の 2 m 落下、下段の X 境界を無操作で通過する。4 秒の自己解放用試験。新規生成からのプレイ時間は含めない。

|環境|平均 / 1% Low fps|p50 / p95 / p99 ms|CPU ms|GE 完了待ち ms|VBlank 待ち ms|平均面 / 頂点 / 呼出|
|---|---:|---:|---:|---:|---:|---:|
|PPSSPP|59.70 / 44.95|16.683 / 16.684 / 16.684|3.741|7.429|5.579|20,130 / 80,532 / 445.7|
|PSP go|19.98 / 19.97|50.050 / 50.062 / 50.067|13.248|29.093|7.685|19,833 / 79,346 / 440.3|

実機は 4.00304 秒で 80 枚、240 VBlank、待たずに交換した枚数 0。VBlank 待ちを除いても平均 42.353 ms かかる。GE 完了待ちは CPU 側の値。ハードウェアの処理時間を直接測定していない。行列 117.2 回、テクスチャ 2 回、書き戻し 9,340 B/枚。生成 195、拒否と中心の欠落 0、待ちと遠景補完は平均 2.638、補完最大 13、更新最大 22.547 ms。下を向いたこの水路では安定版でも 30 fps を維持できない。定点の夜の塔と比較して流体ロジックの増分を推定できない。

## 落ち口と下段のフレーム時間

4a1e5c7。PPSSPP で同じ 4 秒の初期状態、通常の VSync、全地形・HUD あり、生成予算 14 ms。stable → window → window → stable の順。各方式内で同じ値を再現。両方とも 239 tick 後、CRC 522676426、生成 195、中心欠落と拒否 0、補完最大 13。固定 30 Hz で別途 120 枚を記録したところ、圧縮前の RGB 全てが一致。中央の連続同一画像は両方 4/119。固定刻みの映像は FPS 測定から除いた。

|方式|fps / 1% Low|p99 ms|平均面 / 呼出|CPU ms|GE 完了待ち ms|逃した VBlank|
|---|---:|---:|---:|---:|---:|---:|
|stable|59.70 / 44.95|16.684|20,130 / 445.7|3.741|7.429|1|
|window|59.20 / 29.97|33.366|18,125 / 411.2|3.934|6.310|3|

追加の `--timeline` で各工程を分解した。上段の境界移動では地形調査 2.574、メッシュ生成 9.871、LOD 1.228 ms。描画命令の生成は 2.315 → 2.427 ms。下段の発行時には 2.578 → 2.788 ms。いずれも同期の開始時には GE 完了待ちが 0.007 ms 以下となり、カリングで削った GE の仕事がフレーム短縮につながらなかった。特に上段から 9 件目の発行付近で調査と生成が計 14.363 ms に達し、両方式とも 1 回落とした。区間時計の合計と 1 周の実時間には計測の外側の処理がある。

### 生成予算だけを変える

`python3 tools/automation/run_benchmark.py --target ppsspp --scenario walk --view bend --duration 4 --renderer stable --timeline --budget-ms 8` の末尾だけを差し替える。各段階の間で中断するため上限を超える場合がある。処理時間は VBlank 待ちを除く CPU + GE 完了待ち。連続補完は各境界で最後の詳細チャンクが揃うまでのフレーム時間の合計。

|目安 ms|fps / 1% Low|最大処理 ms|調査＋生成最大 ms|補完枚数 / チャンク・枚|上段 / 下段の連続補完 ms|
|---|---:|---:|---:|---:|---:|
|14|59.70 / 44.95|18.070|14.363|26 / 182|233.6 / 216.9|
|8|59.95 / 59.94|15.569|11.866|34 / 232|317.0 / 250.2|
|6|59.95 / 59.94|14.223|8.756|37 / 260|350.4 / 266.9|
|4|59.95 / 59.94|13.233|6.759|55 / 374|450.4 / 467.1|
|2|59.95 / 59.94|13.233|5.654|91 / 626|800.8 / 717.4|

全条件で最後の待ちと補完 0、遠景の更新最大 1.038 ms、0.5 ms 超 28 枚。window を 8 ms で追試すると最大処理 15.714 ms、補完 232、平均 59.95 fps。実機の結果に外挿しない。

14 と 8 ms はさらに `python3 tools/automation/record.py bend --duration 4 --coverage --per-tick --keep-source --budget-ms 8` と `frame_diff.py <14ms> <8ms> --check-coverage` で比較した。撮影は開始時の 90 tick を除いて 1〜240。補完が残った最長時間は 13 → 19 枚。両版とも 26 件全て解消し、中心から 6 チャンク離れた外周のみ。詳細の配置が同じ 217 枚の RGB は完全一致。全 240 枚では 18 枚の計 12,496 画素が変わり、最大は 92 tick の 1,314 画素。正面の遠い丘で樹木の出現が遅れる。2 ms に下げ続ける利点はこの区間では見つからなかった。

### 処理を分割して残り時間で中断する

ddd3d2a と 42901dc。生成上限を 14 ms に戻し `--renderer` を変更。PPSSPP の水路だけで `--timeline` を使用した。まずマスクを使い、次に生成を分割し、最後に待ち件数と経過時間を見て継続を判断する。判定は工程の間にある。

|方式|調査＋生成の最大 ms|最大処理 ms|補完枚数 / チャンク・枚|上段 / 下段 ms|
|---|---:|---:|---:|---:|
|stable|14.363|18.070|26 / 182|233.6 / 216.9|
|masks|13.691|17.397|26 / 182|233.6 / 216.9|
|slices|13.727|17.471|26 / 182|233.6 / 216.9|
|adaptive|12.800|16.537|27 / 186|250.2 / 216.9|
|adaptive-15|12.799|16.537|30 / 205|266.9 / 250.2|

全て 59.70 fps、1% Low 44.95 fps、239 tick、CRC 522676426。adaptive はフレーム開始後 15.5 ms を目安に継続を決める。15.0 ms で止めるのが adaptive-15。上段の残り 4 件で最も重いフレームが 93 番から 94 番に移り、16.537 ms の処理時間と 33.367 ms の表示間隔は変わらなかった。時間の判定前に実行中の工程は中断できない。最大処理時間だけで VBlank に間に合うとは判定しない。

固定 240 枚で stable と比較。adaptive は 236 枚の配置一致、2 枚で計 877 画素差。adaptive-15 は 221 枚の配置一致、11 枚で計 5,606 画素差。どちらも詳細配置が同じフレームには画素差なし、26 件とも解消。次は停止時刻を一律に早めず、時間のかかる工程の直前で残り時間と比較する。

## 二層の塔で中央の箱を空ける

[a94f7b2 の実機試験](../hardware/psp-go.md#落下判定の変更後に中央の箱を空ける)。PSP go、安定描画、詳細 13×13、遠景 512 m、予算 14 ms、4 秒 1 回。68 枚で 242 VBlank、平均 16.85 fps、1% Low 14.98 fps。p50 / p95 / p99 は 66.731 / 66.735 / 66.737 ms。VBlank を挟まない交換 0。中心欠落、遠景補完、生成拒否は 0、待ち最大 1 件。

|1 枚平均|CPU 全体|うち命令生成|うちメッシュ|うち遠景同期|GE 同期待ち|VBlank 待ち|
|---|---:|---:|---:|---:|---:|---:|
|ms|18.008|8.058|5.515|0.246|31.034|10.305|

1 枚あたり 22,570 面、90,280 頂点、585 呼出、行列 191.0 回、テクスチャ 2 回、書き戻し 1,982 B。実行中の空き 52,186,112 B。GE 完了待ちは CPU の待ち時間。GE の実処理時間は不明。前の 2533aeb の同じ視点の sky-cycle は 19.98 fps。描画方式と実装時点が両方違うため、今回の物理変更単独の差にはできない。安定版と同じリビジョンの PPSSPP で描画だけを切り替えて比較する。

### 二層塔の同じ状態で描画を比較

a00ffd3、PPSSPP ソフトウェア描画、島 7、Balanced の 13×13 と遠景 512 m。安定版 → sky-cycle → sky-cycle → 安定版の順に各 4 秒。最後の試行はホストの画像検査 2 ファイルに未コミット変更があった。描画コードはビルド後まで変更せず、同じ方式の各 2 回で表の全項目を再現した。

|方式|平均 / 1% Low fps|p50 / p95 / p99 ms|枚数|面 / 呼出の平均|CPU ms|メッシュ ms|命令生成 ms|GE 同期待ち ms|VBlank 待ち ms|
|---|---|---|---:|---:|---:|---:|---:|---:|---:|
|安定版|47.46 / 29.97|16.684 / 33.367 / 33.367|190|22,571 / 585|5.661|2.042|2.705|7.598|7.809|
|sky-cycle|59.95 / 59.94|16.683 / 16.684 / 16.684|240|18,900 / 491|3.453|0.036|2.543|5.979|7.247|

全 4 回で終了時の 480×272 の RGB が一致。17,597 tick、保存 11,867 B、CRC32 112818829 が PC と一致。空の画面や地形省略による比較ではない。sky-cycle は以前からの複合実験で、区画のカリングや反復する造石機のメッシュ再利用が含まれる。再利用の効きにくい視点での性能や途中の全画面一致、実機での 59.94 fps は示さない。

### 回収中の造石機を実機で比較

[安定描画](../hardware/psp-go.md#落下判定の変更後に中央の箱を空ける) a94f7b2 と [sky-cycle](../hardware/psp-go.md#二層塔で回収を再開したときの高速描画) 612ff96。各 4 秒、同じ島と入力、同じ視点、13×13、512 m、14 ms、222 / 111 MHz、各 242 VBlank。間に入った岸の修正は投影の手前限界が 0.30 m の専用試験では動作しない。別のビルドで各 1 回の参考値。

|方式|枚数|平均 / 1% Low fps|p50 / p95 / p99 ms|CPU ms|メッシュ ms|命令生成 ms|遠景同期 ms|GE 待ち ms|VBlank 待ち ms|
|---|---:|---|---|---:|---:|---:|---:|---:|---:|
|安定版|68|16.85 / 14.98|66.731 / 66.735 / 66.737|18.008|5.515|8.058|0.246|31.034|10.305|
|sky-cycle|80|19.82 / 14.99|50.050 / 50.061 / 66.731|17.795|0.178|12.459|0.885|22.493|10.155|

sky-cycle はメッシュを 23 回再利用。平均 18,900 面、75,599 頂点、491 呼出、行列 189.0 回、テクスチャ 2 回、書き戻し 13,284 B。実行中の空き 52,170,240 B。待ち行列、中心欠落、遠景補完、生成拒否、VBlank を挟まない交換は 0。平均 FPS は 17.6% 高いが、1% Low はほぼ変化なし。メッシュ生成は短縮したものの、命令生成が 4.401 ms 増え、遠景同期も目標の 0.5 ms を超えた。GE 待ちは 8.541 ms 短縮したが 1 VBlank を超える。GE の稼働時間は未計測。実機での常用切替は保留。

### sky-copy で中央の箱を空ける

[実機](../hardware/psp-go.md#造石機の下側を再利用した試験) と PPSSPP の専用試験、76729fb。13×13・512 m、222 / 111 MHz、14 ms、4 秒。直前の処理結果を保持する sky-cycle と区別し、照明の更新範囲の限定と下段コピーを組み合わせた。CPU と同期の時間は 1 枚当たり。GE 待ちは CPU が待った時間。

|環境|枚数 / VBlank|平均 / 1% Low fps|p50 / p95 / p99 ms|CPU ms|メッシュ ms|命令生成 ms|遠景同期 ms|GE 待ち ms|VBlank 待ち ms|
|---|---:|---|---|---:|---:|---:|---:|---:|---:|
|PSP go|72 / 241|17.91 / 14.98|50.057 / 66.736 / 66.740|16.963|2.534|9.054|0.979|30.766|8.088|
|PPSSPP|215 / 240|53.70 / 29.97|16.683 / 33.367 / 33.367|4.154|0.553|2.688|0.155|7.611|6.853|

平均 22,571 面、90,282 頂点、585 呼出、行列 191 回、テクスチャ 2 回。書き戻しは実機 14,760 B、PPSSPP 4,943 B、実行中の空きは各 52,176,640 B、19,674,624 B。両者とも中心欠落・補完・生成拒否・待ち行列・VBlank のない交換は 0。終了は実機 17,596 tick、PPSSPP 17,597 tick。各終点は PC と一致。過去の安定版よりメッシュ時間は短く、GE 待ちは約 31 ms のまま。単発での平均 fps 差にはプログラムの版の違いも含む。

### 通常操作で造石機を狙い続ける

PPSSPP の計測版。二層の DEN 塔で中央の造石機だけを動かし、縁に立って L を押し続ける。詳細 13×13、遠景 512 m、同じ視点、同じ入力。ロード画面とメニューを除いた第 2 区間、17,449〜17,723 tick の 275 VBlank を比較した。計測版は画面の手前境界の処理が通常版と異なる。実機の [箱の試験](#sky-copy-で中央の箱を空ける) と分ける。

```sh
FC_EDIT_COPY=sections python3 tools/automation/check_demo.py --time-play --group quarry
FC_EDIT_COPY=prefix python3 tools/automation/check_demo.py --time-play --group quarry
```

|編集時の方式|枚数|平均 / 1% Low fps|p50 / p95 / p99 ms|CPU ms|GE 待ち ms|VBlank 待ち ms|遠景同期 ms|生成待ちが残る枚数|
|---|---:|---|---|---:|---:|---:|---:|---:|
|区間ごと c8b36cb9|185|40.32 / 29.97|16.683 / 33.367 / 33.367|6.787|9.688|8.322|0.242|45|
|下側をまとめる 91875df2|230|50.13 / 29.97|16.683 / 33.367 / 33.367|4.067|9.689|6.189|0.195|0|

- 同じ tick・姿勢・ボタンの 185 組のうち、140 組は面数も待ち行列も一致。残りは全て切り替わる瞬間。PC で 6 tick ごとに石が交代することを検査。計測版では切替直後を避けて面数を集計し、水が見える時は 21,533 面、玄武岩がある時は 21,530 面と識別できた。切替時に前の面数だったのは 45 → 0 枚。これは固定視点での指標で、別の島の形状一致の根拠にはしない。
- 両方とも 479 呼出、中心欠落・補完・生成拒否なし。遠景同期の最大はともに 0.991 ms。VBlank を 2 回使ったフレームが 90 → 45 枚。CPU の作業時間は短縮したが GE の同期待ちはほぼ同じ。GPU 自体の処理時間は未計測。平均・下位ともに目標未達。

## 3 台の造石機と上下の塔を再測定

80bc343、専用 `tower-lines`、sky-batch、詳細 13×13、遠景 512 m、標準クリップ、VSync あり。上下の DEN と横に並んだ造石機を動かし、定位置から見る。通常版で上下の箱を順に操作する[別の試験](foundry.md#上下に並べた造石機の再開)と区別する。

|環境と試行|枚数|平均 / 1% Low fps|p50 / p95 / p99 ms|CPU ms|GE 待ち ms|VBlank 待ち ms|遠景同期 ms|
|---|---:|---|---|---:|---:|---:|---:|
|PSP go 前回|79|19.57 / 14.98|50.050 / 66.730 / 66.738|16.780|27.115|7.186|1.394|
|PSP go 今回|78|19.49 / 14.98|50.051 / 66.731 / 66.735|17.666|26.693|6.950|1.347|

- 今回は 4.003 秒、240 VBlank、交換のなかった VBlank は 162 回、同期なしの交換は 0。待機時間は CPU が完了を待った時間。GE の実行時間や画像の走査は直接測っていない。前回との差は 1 枚。最適化の効果とは判定できない。PPSSPP 事前比較は 58.45 fps。実機での 30 fps、59.94 fps、遠景同期 0.5 ms はこの場面で未達。
- 1 枚平均でシミュレーション 1.634、変更確認 2.054、メッシュ 0.680、描画命令生成 9.172 ms。20,794.4 面、83,177.6 頂点、554 呼出、行列 196 回、テクスチャ 2 回、書き戻し 30,836 B。待ちが残るのは 10 / 78 枚。最大更新 15.754 ms。初期の 169 件以後に 107 件生成、100 件再利用。補完、中心欠落、生成拒否はいずれも 0。メッシュ最大 3,131,200 B、空き 52,146,944 B。
- [給電・復元の記録](../hardware/psp-go.md#横に並べた造石機と上下の落下の再確認)。次は同じ描画量で命令生成と GE 待ちを別々に比べる。通常版や安定設定は切り替えない。

## 新規ワールドから海への移動と注水

[シード 8111 の操作](experiments.md#作ったバケツを海まで運ぶ)を固定 tick で再生。PPSSPP ソフトウェア描画、13×13、512 m、VSync あり。各起動で復元した世界の区間だけを集計。表は画像の抽出間隔に依存しない全交換の記録。CPU と待ち時間は 1 枚平均。GE 実行時間は未計測。

|場面と透過範囲|枚数|平均 / 1% Low fps|p50 / p95 / p99 ms|CPU / GE 待ち / VBlank 待ち ms|交換のない VBlank|水面用 B|
|---|---:|---|---|---|---:|---:|
|海まで、不透明|388|59.79 / 47.95|16.683 / 16.684 / 16.684|3.352 / 5.747 / 7.624|1|0|
|海まで、4 m|387|59.63 / 39.96|16.683 / 16.684 / 16.684|3.712 / 5.694 / 7.360|2|49,368|
|海まで、8 m|372|57.32 / 29.97|16.683 / 16.684 / 33.367|4.537 / 5.658 / 7.247|17|82,776|
|注水、不透明|235|58.94 / 29.97|16.683 / 16.684 / 33.367|3.157 / 5.260 / 8.547|4|0|
|注水、4 m|231|57.93 / 29.97|16.683 / 16.684 / 33.367|4.134 / 5.199 / 7.926|8|49,368|
|注水、8 m|228|57.18 / 29.97|16.683 / 16.684 / 33.367|5.304 / 5.062 / 7.119|11|82,776|

初回の自動判定で外周の遠景補完まで欠落として拒否した。チャンク [0,0] から [1,0] へ移った 3,000 tick を調べ直すと、新しい外周 1 列が 13 → 0 と毎交換減少。計 13 枚、延べ 91 区画。中心の欠落、生成拒否、保存時の未処理は 0。移動しない区間の補完、境界以外の補完、減らない列は引き続き失敗にする。

8 m は 4 m より海底が早く見えるが、海までの区間で CPU が平均 0.825 ms 増えた。4 m を次の比較の基準に残す。海水補充の比較は 4 m のまま、海まで 59.79 / 47.95、注水 57.93 / 29.97 fps、水面 49,176 B。各 1 回で効果は確定できない。PSP 実機の 59.94 fps 達成には数えない。

## 二層の塔と自動農場

264948a の [収穫と再播種](foundry.md#二層の塔を動かしながら自動農場を見る)。`tower-farm`、13×13、512 m、島 7、安定描画、14 ms、VSync あり。各 4 秒 1 回。PSP go のクロックは 222 / 111 MHz。

|対象|枚|平均 / 1% Low fps|p50 / p95 / p99 ms|CPU / GE 待ち / VBlank 待ち ms|描画命令生成 / メッシュ / 遠景同期 ms|
|---|---:|---|---|---|---|
|PPSSPP|124|30.97 / 29.97|33.367 / 33.367 / 33.367|12.430 / 7.339 / 12.515|2.433 / 8.075 / 0.470|
|PSP go|61|15.18 / 14.97|66.733 / 66.737 / 66.789|25.634 / 28.597 / 11.652|9.666 / 8.739 / 0.383|

実機は 1 枚に平均 21,595 面、86,380 頂点、557 命令、行列 187.97 回、テクスチャ 2 回、書き戻し 3,956 B。シミュレーション 1.565 ms、地形確認 2.030 ms。メモリの空き 52,172,800 B、最大連続 51,841,024 B、メッシュ最大 3,092,480 B。中心欠落、遠景補完、生成拒否は 0。待ち行列は平均 0.97、最大 2。241 VBlank のうち 180 回で交換なし。GE 待ちは CPU 側の同期時間で、GPU の実行時間は未計測。遠景同期はこの視点では 0.5 ms を下回った。フレーム全体では 30 fps にも届いていない。

### 農場で照明と再利用を一つずつ比較

5c9dd0d、d6b8483。上と同じ 4 秒、PPSSPP のソフトウェア描画。CPU、メッシュ生成、描画命令生成、GE 待ち、VBlank 待ちは 1 枚平均の ms。CPU に生成時間を含む。安定描画から window へは視野判定だけを変更。別に安定描画から sky-limit 以降へ順に処理を追加した。

|描画|平均 / 1% Low fps|交換なし / 240|CPU|メッシュ|命令生成|GE 待ち|VBlank 待ち|待ち行列の累計|
|---|---|---:|---:|---:|---:|---:|---:|---:|
|stable|30.97 / 29.97|116|12.430|8.075|2.433|7.339|12.515|80|
|window|30.97 / 29.97|116|12.338|8.075|2.325|5.538|14.409|80|
|sky-limit|50.20 / 29.97|39|5.546|1.755|2.433|7.340|7.029|42|
|sky-copy|50.20 / 29.97|39|5.515|1.713|2.433|7.340|7.061|1|
|sky-merge|50.20 / 29.97|39|4.877|1.075|2.433|7.340|7.699|1|
|sky-window|50.20 / 29.97|39|4.768|1.075|2.325|5.535|9.613|1|
|sky-cycle|58.95 / 29.97|4|3.431|0.107|2.325|5.536|7.994|1|

window は終点の 21,592 面と 557 呼出を 17,862 面と 457 呼出に削減。待ち時間が減っても次の VBlank に間に合わず交換数は同じだった。照明の再計算範囲を制限する sky-limit で交換数が 124 → 201。sky-copy と sky-merge も CPU 負荷を減らすが、sky-window まで 201 枚。sky-cycle は生成 209 回のうち 35 回再利用し 236 枚。p50 / p95 / p99 は 16.683 / 16.684 / 33.367 ms。1% Low は全て 29.97 fps。

全条件で最終画面の 480×272 RGB が一致。中心欠落、補完、生成拒否は 0。保存は終了した tick ごとに PC と照合。3,280 tick では CRC32 1616874327、3,281 tick では 1171080038。安定版、window、sky-cycle は同じ 240 tick の映像も比較。30 Hz の復号後の全 120 枚と保存の長さ 10,411 B、CRC32 3953226274 が一致した。固定視点での結果で、移動時の境界と画質は別に検証する。

### 実機で農場のメッシュを再利用

[1490ca9](../hardware/psp-go.md#農場の反復状態を再利用) の sky-cycle も同じ視点と入力で 4 秒 1 回。複数の最適化を含む。安定版との結果差を再利用だけの効果には数えない。

|方式|枚数|平均 / 1% Low fps|p50 / p95 / p99 ms|CPU / GE 待ち / VBlank 待ち ms|メッシュ / 遠景同期 ms|
|---|---:|---|---|---|---|
|stable|61|15.18 / 14.97|66.733 / 66.737 / 66.789|25.634 / 28.597 / 11.652|8.739 / 0.383|
|sky-cycle|79|19.74 / 14.98|50.050 / 50.059 / 66.734|16.677 / 21.224 / 12.756|0.488 / 1.317|

sky-cycle は平均 17,864 面、71,454 頂点、457.5 呼出、行列 183.97 回、テクスチャ 2 回。描画命令生成 9.400 ms、シミュレーション 1.207 ms、地形確認 0.769 ms。生成 209、再利用 35、待ち行列の累計 1、中心欠落・生成拒否・遠景補完 0。空き 52,165,376 B、最大連続 51,833,600 B。書き戻しは 3,956 → 17,985 B に増加。安定版は 170 回の生成で待ち行列の累計が 59。処理できた地形の更新回数が違うため、遠景同期時間は同じ更新回数の比較ではない。

実機はどちらも 3,279 tick まで。最後の 480×272 RGB と RAM 上の保存長、CRC32 が一致。実際の再利用中の映像は PPSSPP のみ。交換のない VBlank が 240 回中 161 回あり、実効 59.94 fps に届かない。平均は約 30% 向上したが 1% Low はほぼ不変で、遠景同期も 0.5 ms を超える。実験のまま残す。

### 浅瀬の編集をチャンク単位で読む

ad48198 と ba7e4b9 相当。PPSSPP のソフトウェア描画、VSync、詳細 13×13、遠景 512 m、各 1 回。平らな 4 m の透過のみ。水路は `check_shallows.capture` の refill と drift、造石機は `tower-water` と `sky-shallows`。変更したのは浅瀬を調べ直す際の編集の読み方。各時刻は 1 枚あたりの平均 ms。GE 待ちは CPU が同期で止まった時間で、GPU の実行時間は未測定。

| 条件 | 交換数 | fps / 1% Low | CPU 変更前 → 後 | GE 待ち | VBlank 待ち 変更前 → 後 | 追加配列 B |
|---|---:|---:|---:|---:|---:|---:|
| 水源を回収して再設置 | 259 | 56.45 / 29.97 | 3.996 → 3.934 | 9.372 | 4.344 → 4.405 | 6,552 |
| 水路を流される | 274 | 59.72 / 44.95 | 3.974 → 3.948 | 6.037 | 6.730 → 6.756 | 7,512 |
| 稼働する造石機と二層の塔 | 238 | 59.45 / 35.96 | 4.325 → 4.016 | 6.607 | 5.886 → 6.195 | 5,976 |

水路では開始位置と操作を揃え、276 tick 後に PC の保存各 1,234 B と一致。流送は 274 点の視点も一致。20 Hz の画像は各 80 組、造石機は最後の 1 組がそれぞれ同一。交換数は変わらず、短縮分の大部分が VBlank 待ちに回った。

[PSP go](../hardware/psp-go.md#造石機と二層の塔で浅瀬の編集をまとめる)は変更後の専用試験のみ。80 枚、平均 19.82 fps、1% Low 14.98 fps、p50 / p95 / p99 は 50.051 / 50.119 / 66.734 ms。平均 CPU 17.738、うち命令生成 12.047、GE 完了待ち 26.731、VBlank 待ち 5.975 ms。平均 18,987.5 面、76,042.7 頂点、556 呼出、行列 150 回、テクスチャ 2 回、書き戻し 17,311 B。メッシュ 17.664 ms と遠景同期 99.983 ms は区間合計。補完、中心欠落、生成待ち、拒否は 0。以前の 19.16 fps は別の変更も含み、今回の効果だけを比較できない。実効 59.94 fps は未達。

### 同じ造石機で浅瀬の有無を比べる

専用の `tower-water` で不透明な sky-cycle と透過 4 m の sky-shallows を比較。高さ、模様の流動、滝は両方とも無効。比較したのは平らな水の上面と水底・内壁の描画。詳細 13×13、遠景 512 m、地形準備は 14 ms、再利用あり。各 1 回。PPSSPP の透過ありは上の検索改善後の測定。[PSP go の起動と検査](../hardware/psp-go.md#給水路の対照を同じ時刻で照合)は別々の 4 秒試験。各欄の時間は 1 枚平均 ms。

| 環境 | 水 | 枚数 | fps / 1% Low | CPU | GE 完了待ち | VBlank 待ち |
|---|---|---:|---:|---:|---:|---:|
| PPSSPP | 不透明 | 238 | 59.45 / 35.96 | 3.738 | 6.747 | 6.334 |
| PPSSPP | 透過 | 238 | 59.45 / 35.96 | 4.016 | 6.607 | 6.195 |
| PSP go | 不透明 | 80 | 19.82 / 14.98 | 14.655 | 27.755 | 8.035 |
| PSP go | 透過 | 80 | 19.82 / 14.98 | 17.738 | 26.731 | 5.975 |

PSP go 不透明は p50 / p95 / p99 が 50.050 / 50.069 / 66.742 ms。命令生成は平均 9.224 → 12.047 ms。実機の CPU は 3.083 ms 長く、GE 完了待ちは 1.024 ms 短い。並行処理中に CPU の仕事が増えると待ち時間が短く見えるため、GPU が速くなったとは判断できない。2 回とも 37 メッシュ再利用、中心欠落・補完・拒否・待ち 0。透過を外しても 60 fps に必要な 16.68 ms には遠い。通常 PBP で流れる水を有効にした場合や共同プレイの費用は含まない。

### 屋根の下で溶岩をくむ

`check_demo.py --time-play --group bucket --liquid roof-lava` と、同じ指定に `--lava-light` を追加した場合を比較。PPSSPP のソフトウェア描画、VSync、詳細 13×13、遠景 512 m。比較元 100122c4、発光 3914498a。島の読み込み前、製作中、保存後を除き、R を連続して押した区間を含むメニュー間の全交換を対象にした。回収は区間 3、再設置は区間 2。`play_timing.py roof-lava-fill` と `roof-lava-pour` に両試験のディレクトリを渡す。各 1 回。時刻は ms、待ちは CPU 側の計測。

| 操作 | 溶岩光 | 枚数 | fps | 1% Low | CPU | GE 完了待ち | VBlank 待ち | 余分な VBlank | CPU と GE 待ちの合計の最大値 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 回収 | なし | 165 | 58.18 | 29.97 | 3.337 | 9.638 | 4.211 | 5 | 19.506 |
| 回収 | あり | 164 | 57.82 | 29.97 | 3.624 | 9.638 | 4.028 | 6 | 23.355 |
| 再設置 | なし | 269 | 58.63 | 29.97 | 3.286 | 9.641 | 4.126 | 6 | 19.497 |
| 再設置 | あり | 267 | 58.20 | 29.97 | 3.541 | 9.641 | 3.998 | 8 | 23.309 |

各 p50 / p95 / p99 は 16.683 / 16.684 / 33.367。中心欠落、補完、拒否はいずれも 0。相対 tick、視点と入力が合うのは回収 160 組、再設置 261 組。そのうち描画面数、地形呼出数、補完と生成待ちも同じなのは 153 と 252 組。R を押し始めた直後に発光ありの生成待ちは 3。水路を横切る光と編集を更新する CPU 費用が増えた。GE 実行時間は不明。通常版と実機には導入していない。[画面と保存の確認](experiments.md#屋根付き水路の溶岩光)。

### 造石機で溶岩光の到達範囲を絞る

[操作と判定](experiments.md#発光がある造石機の検査)。PPSSPP、同じソフトウェア描画、VSync、詳細 13×13、遠景 512 m。島 7 で二層の塔を稼働しながら L を長押しする。17,449〜17,723 tick。275 tick の間に玄武岩の有無が 45 回切り替わる。3 方式とも箱の個数は 999、29、999。保存全体が PC と一致した。各 1 回。単位は ms。

| 溶岩光 | PBP の先頭 | 交換数 | fps / 1% Low | CPU | GE 待ち | VBlank 待ち | p50 / p95 / p99 | 生成待ちの残る画面 |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| なし | 339e3abf | 230 | 50.13 / 29.97 | 4.054 | 9.686 | 6.204 | 16.683 / 33.367 / 33.367 | 0 |
| あり | efaecb4b | 140 | 30.51 / 29.97 | 13.108 | 9.659 | 10.001 | 33.367 / 33.367 / 33.367 | 135 |
| あり、範囲を限定 | 4d9ca77d | 140 | 30.51 / 29.97 | 12.973 | 9.660 | 10.135 | 33.367 / 33.367 / 33.367 | 90 |

表示の中心欠落、地形補完と拒否は全て 0。余分な VBlank は 45、135、135。全交換の面数が対照の周期に一致。画像は別途 30 Hz で抽出し、各 120 枚とも照準と形状の矛盾はなかった。対照と発光ありで相対 tick・視点・入力が揃うのは 104 組。発光 2 方式では 140 組全てが揃い、120 組の抽出画像も同一だった。変更後は待ちが残る場合の最大件数が 3 → 2、CPU は平均 0.135 ms 短縮。CPU と GE 待ちの和の最大値は 26.525 → 26.526。交換が遅れた回数は同じ。実機の効果は不明。

同じ 3 ビルドで上の屋根付き水路も再測定。対照と発光ありは初回の同じ方式と各 169 枚が完全に一致した。発光 2 方式では回収中の CPU 平均 3.650 → 3.628、再設置中は 3.566 → 3.552。各 164 枚と 267 枚の tick、視点、入力が一致。169 枚の全画像も同一で、保存の検証も通過した。平均 57.82 と 58.20 fps に変化はない。

### 二層の塔と造石機三台のフレーム時間

[前回](#3-台の造石機と上下の塔を再測定)と同じ sky-batch、島 7、詳細 13×13、遠景 512 m、4 秒、VSync、222 / 111 MHz。溶岩光は無効。単位は 1 画面平均 ms。各版の試行は 1 回。

| PSP go | 交換 | fps / 1% Low | CPU | シミュレーション | 変更確認 | メッシュ | 遠景同期 | 命令生成 | GE 待ち | VBlank 待ち |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 80bc343 | 78 | 19.49 / 14.98 | 17.666 | 1.634 | 2.054 | 0.680 | 1.347 | 9.172 | 26.693 | 6.950 |
| bfd5bc0 | 66 | 16.49 / 14.98 | 21.143 | 1.953 | 2.554 | 1.046 | 1.669 | 11.102 | 26.166 | 13.332 |

4.003 秒、240 VBlank、未交換 174 回、同期なしの交換 0。p50 / p95 / p99 は 66.731 / 66.735 / 66.744 ms。CPU の増加 3.477 ms 中、命令生成が 1.930 ms。面 20,794.0、頂点 83,176.1、呼出 554、行列 196、テクスチャ 2 は前回に近い。GE 待ちは CPU の待ち時間。実行時間の増加は判定できない。命令生成の内訳とビルドによる差を次に切り分ける。終点は前回より 1 tick 早い。

書き戻し 36,397 B、未処理あり 11/66、最大 3 件、最大更新 15.859 ms。再利用 97/105、メッシュ最大 3,139,392 B。中心欠落、補完、拒否 0。空き 52,147,456 B。PPSSPP 向けビルドは 58.45 fps。[実機の回収と復元](../hardware/psp-go.md#二層の塔と造石機を三台同時に動かした結果)。

### 光のある造石機で三つの地形を再利用

[前の比較](#造石機で溶岩光の到達範囲を絞る)と同じ PPSSPP、島、視点、13×13、512 m、VSync、9.4 秒に再開し 14 秒にポーズ。各 1 回。単位は 1 画面平均 ms。光は範囲限定。保持、まとめて反映、[縁が同じときの遠景処理](optimization-history.md#縁を変えない編集)の順に一つずつ条件を変更。通常 PBP への採用は保留。

| 方式 | PBP 先頭 | 交換 / VBlank | fps | CPU | GE 待ち | VBlank 待ち | p50 / p95 / p99 | 待ちが残る画面 | 遠景最大 |
|---|---|---|---:|---:|---:|---:|---|---:|---:|
| 範囲限定 | 4d9ca77d | 140 / 275 | 30.51 | 12.973 | 9.660 | 10.135 | 33.367 / 33.367 / 33.367 | 90 | 0.917 |
| 1 件 spare | 595400b6 | 140 / 275 | 30.51 | 13.263 | 9.629 | 9.876 | 33.367 / 33.367 / 33.367 | 90 | 0.992 |
| 3 件 bank | cebfaa44 | 264 / 275 | 57.54 | 4.099 | 9.652 | 3.625 | 16.683 / 16.684 / 33.367 | 91 | 0.992 |
| 一括 batch | a377cc4e | 226 / 276 | 49.08 | 4.027 | 9.655 | 6.689 | 16.683 / 33.367 / 33.367 | 4 | 0.992 |
| 一括と縁の比較 rim | fca2a7bc | 264 / 275 | 57.54 | 3.652 | 9.654 | 4.070 | 16.683 / 16.684 / 33.367 | 4 | 0.002 |

1% Low は全て 29.97 fps。補完、拒否、中心欠落は 0。GE の列は完了まで CPU が待った値。bank は 3 区画を別々に処理し、tick と視点・入力が rim と合う 264 組中、描画面数、呼出数、補完、待ち件数も一致するのは 177 組。両者の 30 Hz の抽出 120 枚は全て一致した。batch と rim は 226 組で時刻と全項目が合うが、抽出画像の 36 枚は差がある。batch は 17,466 tick 以降の切替 44 回全てで 1 VBlank を超えた。rim は 5 回。待ち行列と表示速度を同時に改善できたが実効 59.94 fps には届かない。

spare は 0 件、残りの 3 方式は 138 件を再利用。生成数はいずれも 179 件。これは復元時に保持できなかった分と操作区間外を含む終了時の値。メッシュ最大は 3,118,720 → 3,126,912 B、終了時に確保中の履歴と退避用の管理領域は 16,608 → 57,872 B。アロケーター等を含む RAM 全量や履歴のピークではない。

[時刻をそろえる追試](experiments.md#造石機で追加の画面交換を調べる)では bank、batch、rim が順に 263、225、263 交換、各 274 VBlank。時刻をそろえた結果は上の表と分ける。

### 実機で造石機三台の遠景更新を省く

[今回の対照](#二層の塔と造石機三台のフレーム時間)に四辺の検査だけを追加。詳細 13×13、512 m、島 7、VSync、222 / 111 MHz、各 4 秒 1 回。溶岩光は無効。1 画面平均 ms。GE 待ちは CPU 側の同期待ち。

| PSP go | 交換 / VBlank | fps / 1% Low | CPU | GE 待ち | VBlank 待ち | 遠景同期 | p50 / p95 / p99 |
|---|---|---|---:|---:|---:|---:|---|
| bfd5bc0 sky-batch | 66 / 240 | 16.49 / 14.98 | 21.143 | 26.166 | 13.332 | 1.669 | 66.731 / 66.735 / 66.744 |
| ae2b7e3 sky-rims | 77 / 241 | 19.16 / 14.98 | 18.613 | 26.135 | 7.444 | 0.225 | 50.051 / 66.733 / 66.739 |

sky-rims の実時間 4.020 秒。交換のなかった VBlank 164、同期なし 0。シミュレーション 1.687、変更確認 2.187、メッシュ 0.894、命令生成 10.916。20,794.1 面、83,176.6 頂点、554 呼出、行列 196、テクスチャ 2。空き 52,147,200 B。最大更新 15.859 → 13.685 ms。遠景同期合計 110.147 → 17.290 ms。書き戻し合計 2,402,176 → 1,704,192 B。どちらも再利用 97/105、メッシュ最大 3,139,392 B、更新待ちあり 11 画面、最大 3 件、補完・拒否・中心欠落 0。[両階の回収と復元](../hardware/psp-go.md#四辺が変わらない場合の遠景の比較)。

この定点で遠景同期の平均が 0.5 ms を下回った。実機の最大値や移動時の保証はない。80bc343 の sky-batch は 19.49 fps だった。今回の平均の差を他のビルドでも再現できるかは未確認。1% Low は改善せず、30 fps と 59.94 fps は未達。

PPSSPP では両方式とも 234 交換、平均 58.45 fps、終点 3,191 tick、111/117 件再利用。遠景同期合計 54.654 → 9.644 ms、書き戻し 2,600,864 → 1,868,832 B。面数・頂点数の合計、終了画面、RAM 検査の長さと CRC32 は同じ。別の固定周期録画は終点 3,192 tick、15 Hz、60 枚分の RGBA が全バイト一致。画面で 3 台ともそれぞれ 14 回変化。左奥の塔からの回収は右上の TOP 6 LOW 6 → TOP 6 LOW 7 → TOP 7 LOW 7 で確認できる。視点が遠く落下中の個体は小さい。

```sh
python3 tools/automation/run_benchmark.py --target ppsspp --scenario walk --view tower-lines --duration 4 --renderer sky-rims --capture
python3 tools/automation/record.py tower-lines --duration 4 --renderer sky-rims --keep-source
```

対照は sky-batch。操作中の造石機 1 台と比べるには[発光のある試験](#光のある造石機で三つの地形を再利用)を使う。

### 発光の色と画面交換

PPSSPP のみ。13×13、512 m、VSync あり、操作中の全交換。rim、tone、hue で下記の値は表の桁まで同じ。GE 待ちは CPU 側の待ち時間。GPU が作業した時間は分離測定していない。

| 操作 | 交換 | 平均 fps | 1% Low | p50 / p95 / p99 ms | 平均 CPU / GE 待ち / VBlank 待ち ms | 余分な VBlank |
|---|---:|---:|---:|---|---|---:|
| 溶岩をくむ | 164 | 57.82 | 29.97 | 16.683 / 16.684 / 33.367 | 3.589 / 9.599 / 4.102 | 6 |
| 注ぎ直す | 267 | 58.20 | 29.97 | 16.683 / 16.684 / 33.367 | 3.526 / 9.603 / 4.051 | 8 |
| 造石機を採掘 | 264 | 57.54 | 29.97 | 16.683 / 16.684 / 33.367 | 3.652 / 9.653 / 4.070 | 11 |

実機の 59.94 fps 達成や高速化を示す差はない。色の調整はメッシュ生成時のみ。造石機は同じ 3 区画を再利用するので、動きながら新しい地形を生成するときの費用は未検証。[同一視点の検査](experiments.md#明るい石と溶岩の色を比べる)。

### 流れる溶岩の描画費用

PPSSPP のプレイ計測版、13×13 と遠景 512 m、VSync あり。hue は固定した模様。current は近くの面を調べ、streams は先に区画内の流れる溶岩の有無を調べる。83ef5de の初回は current の造石機で CPU 3.980 ms。以下は 8996d1e と同じソースで current と streams を再比較した値。光量、色、メッシュ再利用、境界の比較、入力は共通。

| 操作 | 平均 CPU ms　hue / current / streams | 平均 GE 待ち ms　current / streams | 平均 VBlank 待ち ms　current / streams | 交換 | 平均 fps | 1% Low |
|---|---|---|---|---:|---:|---:|
| 溶岩をくむ | 3.589 / 3.713 / 3.667 | 9.508 / 9.549 | 4.070 / 4.075 | 164 | 57.82 | 29.97 |
| 注ぎ直す | 3.526 / 3.708 / 3.661 | 9.494 / 9.536 | 3.978 / 3.984 | 267 | 58.20 | 29.97 |
| 造石機を採掘 | 3.652 / 3.983 / 3.752 | 9.490 / 9.620 | 3.902 / 4.003 | 264 | 57.54 | 29.97 |

各条件の p50 / p95 / p99 は 16.683 / 16.684 / 33.367 ms。遠景同期の最大は 0.002 ms。GE 待ちは CPU が完了を待つ時間で、GPU の実行時間は測っていない。事前判定の有無で各 tick の照準、入力、位置、面数、呼出数、地形の補完と待ち件数は全 695 交換で一致。造石機は毎回 479 呼出し。照明なしの対照は 230 交換、50.13 fps、1% Low 29.97 fps。造石機の保存と画面は [前倒しと通常の 2 回](experiments.md#造石機で追加の画面交換を調べる)で検査。各方式とも 263 交換と 264 交換で反映遅れ 0。

[屋根のある水路](experiments.md#溶岩の流れる方向と回収)で current と streams の 169 枚、採掘の 120 枚と保存画面 1 枚がそれぞれ一致。事前判定で水路の平均 CPU は約 0.05 ms、造石機では 0.231 ms 短縮。静止版よりは負荷が高い。どの方式でも 1% Low に改善はなく、実機での結果は未取得。

### 曲がり角と溶岩の滝で増える呼び出し

PPSSPP、13×13、遠景 512 m、VSync あり。[回収と再設置](experiments.md#曲がる溶岩と滝)で streams と falls の差を測った。時間は操作区間の平均 ms。fps と余分な垂直同期の回数はどちらも同じ。GE 完了待ちは CPU 側の同期待ちで、GE 自体の実行時間は未測定。

| 水路と操作 | 交換数 | 平均 fps | CPU 前 / 後 | GE 待ち 後 | VBlank 待ち 後 | 余分な VBlank |
|---|---:|---:|---:|---:|---:|---:|
| 曲がり角でくむ | 168 | 59.23 | 2.929 / 2.933 | 8.131 | 5.815 | 2 |
| 曲がり角へ注ぐ | 271 | 59.07 | 2.898 / 2.908 | 8.133 | 5.885 | 4 |
| 滝の上でくむ | 166 | 58.53 | 3.128 / 3.131 | 8.131 | 5.820 | 4 |
| 滝の上へ注ぐ | 269 | 58.63 | 3.056 / 3.068 | 8.133 | 5.851 | 6 |

4 区間の 1% Low は 29.97 fps。p50 / p95 は 16.683 / 16.684 ms。p99 は回収が 33.366、再設置が 33.367 ms。遠景同期の最大は 0.002 ms、地形補完は 0。全 874 交換で入力、視点、面数、地形の待ち件数が一致。曲がり角の 253 交換と滝の 246 交換では呼出数が 2 増えた。滝は注いだ直後に 3 増える交換がほかに 5 回。画面を更新するまでの遅れは改善していない。

対照の屋根付き直線と造石機では 695 交換で呼出数も一致。直線で 169 枚、造石機で 121 枚の PNG が同一。造石機は両方とも平均 57.54 fps、CPU 3.752 ms。1 回ずつの比較であり、実機の速度差は未測定。
