# 開発状況

[Phase 10 まで](progress.md) ・ [完了条件](backlog.md) ・ [性能表](../benchmarks/scoreboard.md) ・ [実験](../benchmarks/experiments.md)

再開時は Git の差分と AGENTS.md を先に確認する。試験環境を PC、PPSSPP、PSP go に分ける。
表に明記しない完了条件は未実装または未検証。従来の機能については Phase 10 の記録を参照。
実機は既存の PSPLink とブリッジを維持し、通常版や通信試験を起動しない。
温度情報なし。**実機試験は中断中**。[終了確認時の通信エラー](../hardware/psp-go.md#終了確認中の通信エラー)が発生した。復旧記録あり。再送せず PC と PPSSPP の検証を続ける。

| Phase | 対象 | 実装・検証済み | 残項目・次の確認 |
|---|---|---|---|
| 11 | 性能安定化 | 地形の連続面処理、高空キャッシュ、時間内訳、比較グラフ。PC、PPSSPP、PSP go。高空 29.18 fps | 1% Low は 19.98 fps。旧コースで再測定済み。移動・編集の先行記録は PPSSPP のみ。全機能使用時の負荷を検査 |
| 12 | 描画品質改善 | 地形の 8 模様、頂点の遮蔽、遠景樹木と建築の略画、手前の補間。PC、PPSSPP、PSP go 29.38 fps。[設備の 15 模様](../benchmarks/experiments.md#倉庫の外観と貨物の追跡)は PC・PPSSPP 通常版 | 樹種は 14、空と霧は 15。遠景は最大 512 セル。水面の流れは 18 |
| 13 | 建築・インベントリ | 9 枠、59 品目、連続建築、方向、反転、v2 持ち物。[密集した島の頂点共有と容量警告](../benchmarks/optimization-history.md#密集した島で遠景の容量を詳細地形に回す)、[容量不足後の再生成](../benchmarks/optimization-history.md#密集した島での旋回と再生成)、[設置枠と制限の表示](../benchmarks/experiments.md#設置枠と実際の設置先)。PC・PPSSPP 通常版 | [変更 65,026 件の再保存](../benchmarks/experiments.md#大規模な島への追加建築)を照合。[編集記録の移動](../benchmarks/optimization-history.md#編集記録の移動)は PPSSPP の大規模建築で 10 秒 59.94 fps。実機操作は未検証 |
| 14 | ワールド生成 | 7 環境、砂漠の双峰、樹形、二層空洞、鉱脈。PC 54 km、PPSSPP 新規・復元 | 新生成器の実機負荷と余裕を評価 |
| 15 | ライティング | 10 分周期、天空光、PEARL、地下の陰、局所伝播、時刻保存。PC、PPSSPP | [32 灯の作業場](../benchmarks/optimization-history.md#光源を並べた作業場)で PPSSPP 48.96 → 58.45 fps、通常版の保存を照合。[照明の連続編集](../benchmarks/optimization-history.md#pearl-を-20-回設置し-20-回撤去)は PPSSPP 10 秒で 51.95 → 59.94 fps。実機の夜間視認性と速度は未検証 |
| 16 | ワールド保存 | 3 枠各 2 世代、6 シード、新規作成と保護、再読込、[空き枠へのコピー、置換確認、同じ世代の 2 記録の選択と保護](save-format.md#保存先の保護)。PC、PPSSPP。[同じ島を開き直す時間](../benchmarks/optimization-history.md#同じ島を読み直すときの地形再利用)を PPSSPP で 5 条件比較。[遠景も再利用](../benchmarks/optimization-history.md#同じ島の遠景を保持する)して同じ島で 0.150〜0.284 秒 | [片方の読み取りエラーと元の枠の保護](save-format.md#読めない世代からの保護)を PC・PPSSPP で検査。設備・生物・イベントは 28 で保存を確認。[読込後の追加](../benchmarks/optimization-history.md#読み込んだ島への最初の追加)で編集用の確保量を抑えた。[密集した 3 枠の切り替え](../benchmarks/experiments.md#密集した島の切り替えと空きメモリ)を計測版で 12 回、通常版で 6 回照合。実機の保存は対象外 |
| 17 | 重力・物理 | 重力・支持・頭上停止・着地、予約と休止、[192 個が動く状態からの復元](../benchmarks/experiments.md#アイテムと落下ブロック)。PC、PPSSPP | 実機の高密度落下は未検証。1 回の描画でリスト容量を超える移動体は描画を省く |
| 18 | 流体 | 水・溶岩、下降、水平伝播、消失、接触造石、流向。PC、PPSSPP | 流向はアイテムと生物に適用済み。自然の海は静水 |
| 19 | 信号回路 | 信号 13 種、同時入力、遅延、記憶、検出、減衰。PC、PPSSPP | 全機器の実機手動操作は未検証 |
| 20 | 可動ブロック | 押出・引戻・扉、上限、競合、プレイヤー移動。PC、PPSSPP | PC で境界を越える荷物と来訪者、乗員の頭に当たるストロークを検査。実機の多重動作は未検証 |
| 21 | 鉄道 | 乗降、分岐、曲がり、坂、加速、検出、往復。PC、PPSSPP の通常操作で乗車・見回し・保存・再読込・降車。[分岐案内](simulation.md#分岐案内)、乗用車と空車・積載貨車の描き分け、[荷下ろしと回収](simulation.md#車両の回収) | [座席の不整合からの復帰](simulation.md#乗車時の衝突と保存)と[4 台での乗車同期](multiplayer.md#ホストが乗車している部屋)を検査。貨物の積み下ろしは 28 の往復輸送でも確認。乗車視点の補間は PC と PPSSPP で確認。[車外表示](simulation.md#外から見る車両)は PC と PPSSPP で確認。[ゲスト側の補間](multiplayer.md#ゲストから見た乗車中の移動)と[乗車中の再参加](multiplayer.md#乗車中に部屋を開き直す)も PC と PPSSPP で確認。実機の手動乗降は未検証 |
| 22 | アイテム物流 | ドロップ・合流・水路・箱・射出・仕分け・貨車。PC、PPSSPP。[描画を 192 個まで検査](../benchmarks/optimization-history.md#落下物とアイテムのまとめ描画) | 実機の高密度な輸送時の計測は未検証 |
| 23 | サバイバル基盤 | 採掘ゲージ、道具と防具、資源消費、手動レシピ、精錬。PC、PPSSPP | 通常版で[製作・装備・食事の保存](../benchmarks/experiments.md#統合と回帰)を検証。必要素材のバランスと実機操作は未確認 |
| 24 | プレイヤー状態 | 体力、食料、呼吸、浮上、防具、落下・溶岩ダメージ、CAMP、回収。PC、PPSSPP で落下死・復帰・18 個の回収と再保存 | [通常版で連続死亡・復帰](simulation.md#復帰と持ち物)の保存を照合。外周まで溶岩で埋まった場所は危険 |
| 25 | 生物・AI | Tuft と Keel、地形・照度、休止、追跡、回避、攻撃、死亡。[48 体の描画と保存](../benchmarks/experiments.md#生物の同時描画)。PC、PPSSPP | 実機の高密度試験は未検証。経路探索は 24 セルまで |
| 26 | 農業 | 水分、照明、収穫・再播種、箱までの搬送。PC、PPSSPP は作物の成長 | 1 時間の同時運転は 28 で確認。大規模農地の実機評価は未検証 |
| 27 | 滑空システム | SAIL、BOOST、衝突、[100 m 計時と加速中の保存・復元](../benchmarks/experiments.md#滑空競技の途中再開)、島ごとのベストと HUD。PC、PPSSPP | 実機での競技は未検証。先読みは待ち件数が減ったが実機 fps が下がり実験限定 |
| 28 | 統合ベンチマーク | [7 設備](../benchmarks/foundry.md)を PC 1 時間 × 2、PPSSPP 通常版で保存比較 | 実機の長時間負荷と保存は対象外。通信の差分試験にも利用 |
| 29 | マルチプレイ基盤 | [ホスト権威方式](multiplayer.md)、PC 3 プロセス、再同期と共同建築、[4 人の 1 時間の設備運転](../benchmarks/foundry.md#4-人の部屋で-1-時間)を PC 内で模擬 | 持ち物は一時的。[設備の差分転送](multiplayer.md#設備の転送量を比較する実験)を PC と PPSSPP で試作。初回の時刻差が基準を超えたため保留 |
| 30 | PSPマルチプレイ | [PBP のアドホック探索と共同建築](multiplayer.md#psp-アドホックと-ppsspp)。PPSSPP 4 台で建築・設備運転と退出、[共有状態を 39 件比較](multiplayer.md#変更セルと設備の全バイト比較)、[4 人の同時編集](multiplayer.md#4-人の同時編集)、[旋回中の同時建築](multiplayer.md#旋回中の同時建築)、[移動・旋回中の長押し](multiplayer.md#移動と旋回を伴う連続建築)、[同じ面への競合](multiplayer.md#同じ面に向けた建築)、[共有箱の保護](multiplayer.md#共有の在庫)、[7 設備を 4 台で 67.5 秒連続観測](multiplayer.md#7-設備の連続観測)、3 台で部屋選択、2 台で参加の取り消しと切断後の建築再開。[参加から画面交換まで](multiplayer.md#参加から最初の画面交換まで)を 3 方式で検査。[詳細の再利用と遠景の分割](multiplayer.md#地形再利用と初回の遠景生成)を[通常版でも検証](multiplayer.md#通常版での参加時間)し、同じ島で 1 秒未満。計測版で[68.72 秒で 285 件照合](multiplayer.md#地形を再利用した部屋の連続観測) | 実機間と実機での通信復旧、実機のアナログ入力による連続建築、4 台の PPSSPP での 1 時間運転、公開ルームは未検証 |

[追加の描画研究](../benchmarks/60fps.md) は Phase 11〜30 と並行する。13×13、512 m の実効 59.94 fps は実機未達。計測と比較研究を実装。PSP go の 11 条件を記録。[個別の実験](../benchmarks/optimization-history.md)で遠景同期 0.836 ms、[地中の判定を省く実験](../benchmarks/optimization-history.md#地中の素材判定の実機追試)で面生成 4.029 ms。異なるビルドで得た値。格子点を再利用した実験では同期 0.770 ms まで短縮したが平均 26.49 fps に低下した。[外周の先読み](../benchmarks/60fps.md#外周の先読み)は同期 0.668 ms、先読みを含めると 0.878 ms、29.48 fps。[外周の境界標本の再利用](../benchmarks/optimization-history.md#公開済みの辺から標高と色を再利用)は PPSSPP の高空で 0.189 → 0.162 ms。実機の目標の 0.5 ms と実効 59.94 fps は未達。

[4 m 区画の遮蔽](../benchmarks/optimization-history.md#視点から通れる区画に絞る遮蔽実験)は PC と PPSSPP の比較用。地下旋回で面数は減ったが、歩行・建築・高空・地下のすべてで動画に画素の差があり、高空の Low も低下した。通常版の設定を維持する。

[視錐台と面の座標の比較](../benchmarks/optimization-history.md#面の座標で描画範囲を絞る)は 5 場面の PPSSPP 計測で送信面数が 2.1〜15.6% 減少した。動画の RGB は一致したが、命令生成の時間が増えた。実機は未検証。通常版は密集した建築で実際に頂点を共有した場合だけ適用。

## 再開用の確認手順

1. AGENTS.md の保護条件と Git の差分を確認する。lattice と buried は比較専用。直近の実機試験では建築の END の後に一覧取得が失敗した。待機時のメモリ回復と例外なしは復旧ログで確認した。PSPLink とブリッジはそのままにし、実機での起動は中断したままにする。
2. `source tools/setup/env.sh` でローカル環境を設定し、`cargo test --locked --release --manifest-path engine/Cargo.toml` と `python3 -m unittest discover -s tests -q` を実行する。
3. `python3 tools/automation/check_demo.py --group all` が通常版と短時間版を生成し、PPSSPP でボタン操作を再生する。7 設備は [配置と計測](../benchmarks/foundry.md)、通信は [隔離試験](multiplayer.md) と照合する。
4. 描画実験では [条件一覧](../benchmarks/60fps.md) と [画像・速度の差](../benchmarks/optimization-history.md) を確認する。通常版との比較に使う動画は record.py の --keep-source で生成する。実機の表示達成とは分ける。

[通信形式の選択](multiplayer.md#参加時の転送方式の選択)は PPSSPP 計測版で新旧の同席と再参加を確認。通常版は従来形式。

[接続面の高さの取得](../benchmarks/optimization-history.md#詳細地形に隠れた遠景から高さを読む)は PC と PPSSPP で検証。実機での差は未検証。

[遠景格子の頂点共有](../benchmarks/optimization-history.md#遠景格子を直接描く)は PC と PPSSPP で検証。512 m の遠景を約 0.48 MiB 削減。実機の速度は未確認。

[遠景のメモリ配分変更後の統合試験](../benchmarks/experiments.md#遠景のメモリ配分変更後の統合試験)で PC と PPSSPP を照合。通常版の 21 グループと隔離した 4 台の部屋が終了した。各 192 個の密集建築で詳細は全 169 件。この時点では各 224 個で 11 件不足した。PSP go での動作、表示の滑らかさ、実機間通信は未検証。

[密集建築の最上段の共有](../benchmarks/optimization-history.md#同じ構造を繰り返す島の詳細地形)と共有時の画面外の面の除外を通常版に追加。PC と PPSSPP 計測版で 224 / 350 個の繰り返しが全 169 チャンクに復帰。全チャンクで異なる素材配列、描画が重い 350 個の島、実機での計測は課題として残る。

[密集建築の変更後の統合試験](../benchmarks/experiments.md#密集建築の変更後の統合試験)は PC の 1 時間分の 7 設備、PPSSPP 通常版の 21 グループで検証した。計測版で 3 島を 6 周し、最大連続領域は 3 周目以降に一致。長時間の繰り返し読み込みは未検証。

[接続面の並びを保った部分更新](../benchmarks/optimization-history.md#接続面の並びを保った部分更新)を比較用に追加。PC では転送範囲も検査した。PPSSPP の高空 512 m で平均 0.355 ms。録画 3 組の全画素が一致した。実機の 0.5 ms と実効 59.94 fps は未達。

[素材だけが違う密集建築](../benchmarks/optimization-history.md#素材が異なる密集建築)を PC と PPSSPP の通常版で検査。最上段の一部を共有し、1 個ずつ素材の異なる島で詳細 158 → 169 区画、広く素材を変えた場合は 158 → 167 区画になった。[設置と再読込](../benchmarks/experiments.md#素材を変えた建物での追加と撤去)、[3 枠の切り替え](../benchmarks/experiments.md#素材の異なる島と空きメモリ)を照合。実機の容量と読み込み速度は未検証。

[部分共有後の統合試験](../benchmarks/experiments.md#素材の部分共有後の通常操作)は通常版 21 グループの 43 起動、隔離した PPSSPP 4 台での 7 設備、PC でのゲーム内 1 時間の連続運転と途中復元を照合。[旋回中の違い](../benchmarks/optimization-history.md#視錐台の条件を揃えた比較)は中央の 2 枚を各入力回数で再現した。密集建築の表示範囲を広げたが、予算を超える建築への対応と実機での 59.94 fps は未達。

Phase 13、16、22、23 の[箱の数量指定](simulation.md#箱の数量指定)を通常版で実装。PC と PPSSPP のサバイバルで[一部の取り出し、追加と精錬中の再開](../benchmarks/experiments.md#収納と精錬中の再開)を照合。ゲストの制限は PC 上で確認。実機操作は未検証。

Phase 22、23、28 の[空の搬送機の更新](../benchmarks/optimization-history.md#空の搬送機の予約)を PC と通常版 PPSSPP で比較。1,024 台と 2 経路を合わせた島で [599 tick の到着数と途中の保存](../benchmarks/experiments.md#空の搬送機と稼働中の設備)を照合した。多数の機器を一斉に置いた直後の処理と実機での効果は引き続き検査対象。

[7 設備を入荷通知版で再検査](../benchmarks/foundry.md#空の搬送機を休止する版)。PC では 1 時間の単独運転、途中復元と 4 人の模擬通信を照合。通常版 PPSSPP では 7 設備の 274 tick と、別の倉庫で旧版が作った世代からの再開を検証した。

[箱と搬送機の変更後の通常操作](../benchmarks/experiments.md#箱と搬送機の変更後の通常操作)は PPSSPP で 23 グループ、48 起動。4 台による 7 設備の 41 件も照合した。実機試験の中断は継続。

[外周の走査を省く試験](../benchmarks/optimization-history.md#遠景外周の走査回数)は PC の 3 距離で頂点と転送順を照合し、PPSSPP で 512 m の高空・沿岸・建築の動画 270 組が一致した。1024 m の沿岸は同期 0.608 → 0.525 ms。実機の 0.5 ms と実効 59.94 fps は未達。

[中央 5×5 の重なりの判定](../benchmarks/optimization-history.md#中央のマスクを詳細側から作る)を独立に比較。PC の 384 状態と移動・切り替え、PPSSPP の 4 条件で検査した。512 m の高空で 0.587 → 0.547 ms。録画 3 組は全画素一致。通常版への適用と実機評価は保留。次は接続面と範囲判定の更新が重なる位置での転送と CPU 時間を検査する。

[マスクの実験を分離した後の通常版](../benchmarks/experiments.md#中央のマスクを実験用に分けた後の通常版)は PPSSPP 3 グループ、7 起動。23 グループの検証版および 4 台通信の検証版とは別に結果を確認した。

[窯の搬出待ち](../benchmarks/experiments.md#窯の搬出待ち)の修正と案内を通常版に反映。PC で原料入れ替えと満杯の窯 1,024 台、PPSSPP で稼働・満杯・空の 3 条件を照合。旧版ですでに別の原料に替えた保存データには元の材料の記録がない。実機の試験は引き続き中断。

[中央マスクと接続面の部分更新を併用](../benchmarks/optimization-history.md#接続面と中央のマスク)。PPSSPP の高空で 354.70 → 351.40 µs、建築は 24.78 µs のまま。描画範囲の設定を録画と共通化し、1024 m を含む 4 組の動画の画素と範囲を照合した。実機での再試験は保留。

[窯の変更後の 7 設備](../benchmarks/foundry.md#窯の変更後の設備と通信)は PC で単独と 4 人の模擬通信を再検査。PPSSPP 4 台の短時間試験で 41 件を照合した。録画経路の変更後にも通常版で 4 起動と 19 枚を再検査。[11 場面の安定版](../benchmarks/60fps.md#窯と録画の更新後の安定版)を記録。次は満杯の搬送先の再試行と、移動時の遠景の処理時間のばらつきを調べる。PSPLink 側の終了確認が不完全なため実機への再送は引き続き行わない。
