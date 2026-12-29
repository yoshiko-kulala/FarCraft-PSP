# FarCraft PSP　Media Engine 実機移行研究

**NO-GO　NOT TESTED ON HARDWARE / DO NOT DEPLOY**

対象は PSP go（PSP-N1000）、6.61 LME-2.3、起動済みの PSPLink を維持する構成。基点は ME-41 の 4342b9813ac8f85ba7b7eff0635bfa404237658c。研究先は research/me-hardware 専用 worktree で、通常版と既存 ME 研究版のコード、設定、作業ツリーを変更していない。実機への接触、列挙、状態照会、転送、起動を行っていない。

## 結論

PSP go で ME を使った他環境の報告と、別機種で PSPLink を併用した実験は見つかった。現構成で独自処理を開始し、異常が起きても既存サービスを復元し、最後の ME 参照を断って自己解放できる一連の証拠は得られなかった。応答がないときにコードとデータを保持すれば、毎回自己解放する要件と両立しない。PSPLink の画面取得と ME 用領域の競合報告も考慮した。

このため、実機用の初期化・停止は無効とした。CPU 対照を残し、固定長データ、状態遷移、電源・メモリ・復帰の判定をオフラインで実装した。ゲームの処理は PPSSPP ONLY と PC で確認した。**CPU 限定の T00 も今回は投入不可**。実機 512 m / 60 fps は未検証。

## 読み方

|資料|確認できること|
|---|---|
|[先行事例](prior-art.md)・[一覧](prior-art.csv)|24 件のソース、機種、報告、ライセンス|
|[PSPLink](psplink-compatibility.md)・[Go](psp-go-compatibility.md)|常駐資源、区画、機種と CFW の証拠の限界|
|[方式比較](backend-selection.md)・[全列](backend-selection.csv)|12 案の採否と必要な条件|
|[構成](architecture.md)・[配置と所有権](cache-coherency.md)|PPSSPP 起動部と分離した実装、受渡しの制約|
|[ABI](abi.md)・[静的解析](static-analysis.md)|整数ワーカーの到達範囲とゲームの未解決箇所|
|[終了](lifecycle.md)・[障害](failure-recovery.md)|停止証跡、GE フェンス、隔離と再利用の判断|
|[メモリ](memory-budget.md)・[試験結果](test-results.md)|24 / 51 / 55 MiB の見積り、回帰・異常・耐久実測|
|[試験計画](hardware-test-plan.md)・[移行判定](readiness.md)|自動進行を止める条件と 18 項目の判定|
|[次回への引継ぎ](next-session.md)|再現手順、成果物の所在、再検討できる条件|

HW-17 で PPSSPP の独立した転送試験を追加。HW-18 は CPU 候補の親子ロードと失敗経路、HW-19 はキャッシュ順序、CPU 先着時のセッション衝突、別スレッド間の移動、同視点 RGB を検査した。HW-20 はプロセッサ別作業域を使って近景を処理し、仮想 ME でも CPU と比較した。

ソースと資料はプロジェクトの MIT 条件を維持する。[第三者ソフトウェア一覧](../../../THIRD_PARTY_NOTICES.md) を参照。外部の ME 実装、FW、SDK、実行バイナリ、個体情報、生ログを Git の公開物に含めない。参照 URL は根拠の特定用で、既存実装の再配布許諾を意味しない。
