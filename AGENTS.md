# FarCraft PSP  作業ガイド

- 文書は日本語。Rust を中心に独自の探索・滑空・建築デモを開発する。既存ゲームの実装や素材は取り込まない。
- Git は作業単位で保存する。MIT の表記を維持する。公開前に差分と履歴を確認し、まとまりごとに origin の main に通常の push を行う。
- コミットの名義は利用者が指定した Git 設定を使う。未設定、不一致、公開可否が不明な場合は先に確認し、仮の名前やメールアドレスを作らない。個人の Git 設定値を本文や追跡ファイルに転記しない。履歴の修正は今回限りで、以後も通常の push に限定する。
- SDK、取得したソース、絶対パスを含む設定は .local/ に、成果物は build/ に、
  実測・キャプチャは results/ に隔離する。秘密情報、端末 ID、個人名、マウント先を記録しない。
- システム設定や Rust の既定値は変更しない。実機は USB モードと対象領域を確認する。
  既存データを上書きせず、FW、プラグイン、flash、クロックを変更しない。
- HostFS は専用ディレクトリ、通信はループバックだけに限定する。pspsh と MCP は排他で使う。
  応答が不明な起動・リセットを再送しない。電源や発熱に異常があれば停止する。
- 検証済みの範囲を記載する。エミュレーター、模擬試験、実機の結果を区別する。

README の公開用映像は `docs/showcase/` の確認済み GIF 3 本と無音 MP4 1 本。差し替え時は独自素材だけのプレイ画面を使い、映り込み、全トラック、メタデータ、容量と英日両方のリンクを検査する。元の録画、セーブ、実行ファイル、ログは含めない。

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

- 再開時に docs/development/status.md と backlog.md を確認する。基準版は b21af13。
- 通常操作に組み込んだ機能と、独立試験で確認した機能を区別する。既存セーブを実験に使わない。
- PC と PPSSPP の試験を継続し、温度欠測の実機を長時間稼働させない。通信試験は実機から分離する。

- 設備・採掘・照準・地形更新を変えたら [造石機を掘る試験](docs/benchmarks/60fps.md#通常操作で造石機を狙い続ける) を行う。`check_demo.py --group quarry` は準備した島での通常操作。`--group quarry_place` で手で回収する場合と機械に取り込まれる場合の個数を比較する。`--time-play` の全交換と 30 Hz の抽出画像を区別する。実機の `tower-unload` は別の操作と視点。

## 長期開発の優先順位

- 再開時は [完成度監査](docs/development/feature-audit.md)、[検証キュー](docs/development/backlog.md)、[計画](ROADMAP.md) を読む。Phase 11〜30、実機保護、Git の手順、安定描画版と 59.94 fps の比較研究を継続する。ME 研究用の別 worktree とブランチには触れない。
- Minecraft Java Edition の公開された遊び方や観察可能な挙動を主な技術参考とし、通常操作での移動、流体、建築、採掘、戦闘、回路、鉄道、物流、サバイバル、共同プレイを磨く。独自の Rust 実装、世界、名前、利用可能な素材を使う。既存ゲームのコード、素材、固有の登場人物や表現は取り込まない。手続き生成テクスチャは仮素材とする。
- S は監査、重大な不具合、保存互換性と実際のプレイ。A は水・溶岩、素材管理、UI・持ち物、Mob の共通処理、自然出現、序盤。B は生物の種類、農業・飼育、経験値、戦闘と装備、自動化、通信。独自要素の数を増やすより既存の遊びを優先する。
- 機能ごとに A〜F の完成度と PC・PPSSPP・実機の検証結果を分け、実測、未検証、次の操作を監査に残す。E は制約、理由、影響を記録する。専用試験、準備済みの島の操作、新規ワールドからの通常プレイを区別する。性能試験の成功だけで完成扱いしない。
- 480×272 の画像と動画を自分でも見て、識別しにくい素材や文字、ちらつき、欠落、操作上の詰まりを記録する。回路・設備は固定時刻の状態と保存全体を異なる描画間隔で比較する。DEN 版と自然出現版の塔を分ける。

- [地形素材](docs/development/terrain-tiles.md)の比較には検査用に生成した模様を使う。外部素材の一覧と PNG はローカルに保ち、保存ファイル・変換結果・比較映像を公開履歴から除く。復元試験ではコピー先だけでなく保護中の原本と、保存操作前の案内も確認する。

- 流体を変更したときは[通常版の回収・再起動・再設置](docs/benchmarks/experiments.md#空の水路を読み直して再設置)と[試験版の水面と保存](docs/benchmarks/experiments.md#水源を回収して流れを戻す)を分けて検査する。試験版の違いを通常版や実機の到達点として扱わない。

- 持ち物・保存の変更では [v3 の対象](docs/development/save-format.md#バケツを含む-v3)を確認し、旧世代の再符号化、収納・死亡回収・共有在庫と画面を検査する。バケツは通常 PBP の `check_demo.py --group first_bucket`（新規の島での製作と復元）と `--group bucket`（準備した水路で回収・再起動・再設置）を区別する。

- 流れと搬送の変更は [曲がる水路](docs/development/simulation.md#曲がり角と落ち口の搬送)を含めて検証する。`cargo test --locked --manifest-path engine/Cargo.toml --example current --example shallows`、通常 PPSSPP 版の `check_demo.py --group bend --group elbow` で泳ぎと照準の方向を確認する。滝の比較とフレーム記録は [PPSSPP 専用](docs/benchmarks/60fps.md#落ち口と下段のフレーム時間)。実機の保護条件を緩めない。

- 生物の移動、落下、回収を変更したら [満杯の出口](docs/benchmarks/experiments.md#満杯の回収口と曲がり角の渋滞)で上段と下段の両方を確認する。自然出現の 4 水路は [PC で 1 時間](docs/benchmarks/foundry.md#自然出現で回収を30分止める)。実機には従来の短時間試験の制約を適用する。

- 共有バッグ・通信・採掘表示を変更したら [二人の採掘](docs/development/multiplayer.md#二人で最後の一個を掘る) で在庫と退出後の保存を検査する。PPSSPP の通信は隔離した仮想ループバックで行う。新版同士のゲージと旧版混在時の表示を区別する。

- 収納・搬入・共有在庫を変更したら、[3 箱の通常操作](docs/benchmarks/foundry.md#上下に並べた造石機の再開)と[共有中の補充と退出](docs/development/multiplayer.md#共有バッグと補充中の箱)を確認する。保留した数量、実際の個数、最後に移した数を区別し、確定前の更新と長押しを含める。

- バケツ・海岸を変更したら通常 PBP の `first_bucket` で新規作成した島から、[海まで歩いて砂浜へ注ぐ操作](docs/benchmarks/experiments.md#作ったバケツを海まで運ぶ)を検証する。後半の `FC_SHORE` は PPSSPP 専用の入力再生。自然の海水を補う `FC_SEA_REFILL` は 4 m 透過と組にした独立試験。通常版の資源収支と混同しない。[海水と置いた水の回収](docs/benchmarks/experiments.md#海水と設置済みの水源をバケツで回収する)を比較する場合は同じ入力と前世代で所持品を確認する。水源にバケツを要求する方式は実験専用。

- バケツと共有在庫の変更時は[二人で同じ海水を取る](docs/development/multiplayer.md#二人で同じ海水を取る)操作で採掘と回収の順序を入れ替え、訪問者の退出前後の取得個数とホストの保存を検査する。

- 畑、種、光量、成長、収穫の変更時は[バケツで最初の畑を潤す](docs/benchmarks/experiments.md#作ったバケツで畑を潤す)手順で確認。水なしと水ありを分け、通常版の案内、途中保存、収穫後の復元を確認する。[植え直しと食事](docs/benchmarks/experiments.md#収穫した種から次の食事へ)には前回の収穫から得た保存を使い、アイコン、種の残数、空腹ゲージと保存の両世代を照合する。[二層の塔と自動収穫](docs/benchmarks/foundry.md#二層の塔を動かしながら自動農場を見る)は別の専用試験。

全水源の回収規則を変える試験では [バケツを持たない水路](docs/benchmarks/experiments.md#バケツのない水路を土で止める)の止水と回収を両方試す。`check_intake.py all --plug` と `check_intake.py all` で前後の保存と画面を確認し、[同じ水源への同時入力](docs/development/multiplayer.md#同じ水源をふさぐ操作と回収が重なる場合)を PC で確認する。

貨車や移動体の保存を変更したら[満載と前世代への復旧](docs/benchmarks/experiments.md#貨車の積荷と水入りバケツの空き)を確認する。上限 64 と手持ち 999 を区別し、荷下ろし、回収、軌道、原本とコピーを調べる。共有の回収操作では[応答が届かないままの再参加](docs/development/multiplayer.md#水をくんだ結果が届く前に再参加する)も試す。

車両、線路、通信の照準や L 長押しの変更後は [発車直後の線路](docs/development/multiplayer.md#車両が発車した直後の線路)を確認する。押した時点で実際に車両を狙っていたか、離すまで線路を掘らないか、押し直すと掘れるかを区別する。

水面・カメラ設定の変更後は通常 PBP で [浅瀬と滝](docs/benchmarks/experiments.md#通常版で浅瀬と滝を切り替える)を確認する。`check_demo.py --group water_menu` と `--group water_cascade` で長押し、再切替と保存、`--group bucket --liquid water`、`--group bucket --liquid lava`、`--group refill`、`--group bend`、`--group elbow` はそれぞれ初期値と `--flow` で検査。[共同プレイ](docs/development/multiplayer.md#一人用の水面設定と共有の海岸)の入退室も隔離した PPSSPP で比較。実機の給水路は自己解放する専用試験に限り、通常 PBP の検証と区別する。

照明、流体、出現条件の変更では[溶岩の明るさ](docs/development/simulation.md#溶岩の明るさと暗所の判定)も確認。PPSSPP と FFmpeg による[屋根と造石機の比較](docs/benchmarks/experiments.md#発光がある造石機の検査)は計測専用。通常版、Phase 0 や実機用 PRX に試験設定を引き継がない。PC の `cargo test --release --locked --manifest-path engine/Cargo.toml --lib --example bucket --example foundry --all-features` で従来の照明と発光ありの保存、搬送、地形更新を検査する。

流れる溶岩の描画は [回収と再設置](docs/benchmarks/experiments.md#溶岩の流れる方向と回収) で源、岸、下流、空の水路を区別する。PC の `cargo test --locked --manifest-path engine/Cargo.toml --features molten-motion --example bucket` を実行する。PPSSPP は `check_demo.py --time-play --group bucket --liquid roof-lava` に `--lava-reuse hue`、`current`、`streams` を個別に指定。造石機でも同じ比較を行う。発光と流れは計測版限定。

曲がり角と落下する溶岩の検査は [計測版の 2 水路](docs/benchmarks/experiments.md#曲がる溶岩と滝) で `--liquid lava-bend` と `--liquid lava-drop`、`--lava-reuse streams` と `--lava-reuse falls` を組み合わせる。PC で `cargo test --locked --manifest-path engine/Cargo.toml --features molten-falls --lib --example bucket` を使い、途中復元と再開直後の更新も照合。実機用には組み込まない。

自然出現の距離を変更したら [水路の近くと離れた足場](docs/development/multiplayer.md#自然出現する水路と二人の距離)を隔離した PPSSPP で比較し、DEN の通電・占有と自然出現の距離制限を分けて検査する。[PC の地下と高床の 1 時間](docs/benchmarks/foundry.md#参加者までの距離による自然出現の制限)は移動中や実機通信とは別に記録する。

共同サバイバルの参加位置を変更したら [5 マスの足場に入る 4 人](docs/development/multiplayer.md#共同サバイバルで狭い足場に入る)を確認する。入室順に依存しない初期位置、照準の周囲の視界、食料を消費した人数とホストの保存を検査。通信は引き続き PPSSPP の隔離したループバックだけを使う。

初期装備・CAMP・採掘時間や収穫を変えたら、[島 8111 の拠点と食事](docs/benchmarks/experiments.md#素手から屋根のある拠点と食事まで)を確認する。`first_gear` はアイコンと登録前後の案内を含む。画面比較はメニューを閉じてから同じ時間で撮り、セーブは畑の更新予定も含めて検査する。海までの入力再生、通常版の収穫、[海中での死亡と回収](docs/benchmarks/experiments.md#海中の荷物を拠点から取りに戻る)を区別する。復帰・呼吸・防具・回収場所の変更では `check_camp.py` で食事後からの 2 世代を照合し、通常版の `--turn` で方角も確認。旧形式の空の回収地点が読めることと、実際に荷物のある地点だけ案内することを確認する。上下、満杯、収納と回収の組み合わせは通常版 [check_recovery.py](docs/benchmarks/experiments.md#持ち切れない荷物と上下の回収) で検査する。

拠点の登録や着地を変更したら [頭上の空きと登録先](docs/benchmarks/experiments.md#拠点の上が塞がれた場合) を確認する。`check_recovery.py --case set --case other` は足元、`--island` は `first_gear` の `armored.fcs` から頭の位置を塞ぐ。PPSSPP の登録・撤去と PC だけの死亡試験を分ける。

呼吸と防具の変更後は [酸素切れで再起動](docs/benchmarks/experiments.md#水中で空気が切れてから再起動) も確認する。`check_camp.py --air` の最初の移動は入力再生版、同じ保存からの浮上と放置は通常版。`guard` と `guard_reload` は落下時の防具の回帰検査。
