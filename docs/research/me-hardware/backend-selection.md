# HW-03　実機バックエンド方式の選定

**NOT TESTED ON HARDWARE / DO NOT DEPLOY**

実機 ME の判定は **NO-GO**。今回は独立したデータ形式と PC の障害試験を採用し、実機側は無効、CPU を対照とする。PPSSPP ONLY は従来の回帰用に隔離する。CPU の試験を含め実機投入は許可されていない。

[全 12 案の比較表 CSV](backend-selection.csv) では機種、CFW、PSPLink、権限、モジュール、初期化、終了、復元、反復、キャッシュ、Rust、性能、RAM、MIT 採用条件、ハング時の復旧と出典を個別に記載した。上流の時間と容量の記載は該当プロジェクトの値、HW-10 は当研究での試算である。

## 判定の基準

方式 ID の先頭は依頼の分類に合わせ、A を既存ライブラリ、B をフレームワーク、C を標準機能、D を独立バックエンド、E を CPU に割り当てた。**判定列は別の尺度**である。

- **A**　現制約内の PC・PPSSPP・静的検査で実装と検証を進められる。実機の許可は含まない。
- **B**　対象環境での追加確認が必要。未承認のまま実機へ進めない。
- **C**　現状で採用できない。実装可能な経路の裏付けと、権限や試験範囲に関する利用者の追加判断が必要。判断だけで安全性が確定することはない。
- **D**　調査した現行の方式は機能不足または終了・共存要件の違反により除外する。

|方式 ID|方式|判定|理由|
|---|---|---|---|
|A1|libpspme 固定版|D|調査版は表示用の雛形で ME 演算の実装がない|
|A2|MediaEngine PRX 型|D|起動領域の置換と強制リセットを伴い、元の状態に戻す処理が見当たらない|
|B1|MIST の既定補助 PRX|D|上流の待ち API では完了と上限到達を識別できず、補助 PRX と登録先の解放も未証明|
|B2|MIST の PRX_FREE を前提に再設計|C|現在の CFW における特権呼出しの有無と利用可否の判断が先決。現行 Wait のままでは D|
|B3|custom-core 既定初期化|D|既存イベント処理を置き換え、アンロード時の復元が確認できない|
|B4|Safe Task 系の復元付き派生方式|D|失敗時の領域保持と再起動、通常終了の ExitGame が制約に反する|
|C1|標準 AV サービスを地形処理に使う案|D|標準の映像・音声 API に任意地形演算の契約を確認できない|
|C2|標準 AV サービスの復帰を確認する将来試験|B|副作用検査として有用。任意ジョブの代替にはならず、対象での試験が必要|
|D1|独立した通信形式と PC 上の模擬制御|A|ME の実起動を含めず、データの妥当性と所有権、障害時の判断を比較できる|
|D2|独立した実機 ME バックエンド|C|起動経路と最終参照の消滅を証明できない。既存環境に許される権限の特定から必要|
|E1|CPU バックエンドと既存 CPU 処理|A|ME 所有権が一度も渡っていない場合、または返却確認後のみ CPU を使用|
|E2|将来の CPU 単発対照 HW-T00|B|新しい PRX の自己解放、同一セッションとメモリ回復は実機確認が必要|

## 採否を決めた差

### 1　開始できても、安全に離れられるか

[MediaEngine L146-172](https://github.com/pspdev/MediaEngine/blob/4037f58a04b0dd9ee3fabece7621a3131f455af2/main.c#L146-L172) の KillME は強制的な ME リセットに依存する。[custom-core L41-64](https://github.com/mcidclan/psp-media-engine-custom-core/blob/c7ca195503b525f1695584bc651a14176f66a4f0/kernel/main.c#L41-L64) は外部のイベントハンドラに参照を残し得る。[MIST L231-288](https://github.com/mcidclan/psp-media-engine-mist/blob/5c5743fcfbd237e43b40e783d314a1f8edbe1b60/me-mist.c#L231-L288) はタスク完了を示す値と待ち回数超過を区別して呼出側に返さない。[PMD L1356-1359](https://github.com/kan8223-dotcom/psp-pmdvis/blob/18fb0b141c5a993626f244562c0f7eebdc3d08ff/main.c#L1356-L1359) は停止確認値を出した後も命令を実行する。最後の返信が届いた時点で実行先がまだ PRX 内にある可能性を、これらの実装から除外できない。

受付、計算結果、回収、停止要求、ME からの最終参照消滅、GE 参照完了、標準サービスへの復帰、PRX 消滅を区別する。最終状態を識別できない場合、隔離すると自己解放できず、自己解放すると参照先を失う。この矛盾は実機候補の棄却条件である。

### 2　補助 PRX が不要なら使えるか

[MIST の PRX_FREE L16-37](https://github.com/mcidclan/psp-media-engine-mist/blob/5c5743fcfbd237e43b40e783d314a1f8edbe1b60/me-mist-kcall.c#L16-L37) でもカーネル呼出しは残る。[初回の登録 L24-47](https://github.com/mcidclan/psp-media-engine-mist/blob/5c5743fcfbd237e43b40e783d314a1f8edbe1b60/me-mist-easy.h#L24-L47) から [初期化 L185-205](https://github.com/mcidclan/psp-media-engine-mist/blob/5c5743fcfbd237e43b40e783d314a1f8edbe1b60/me-mist.c#L185-L205) に進み、[ME の再起動 L38-46](https://github.com/mcidclan/psp-media-engine-mist/blob/5c5743fcfbd237e43b40e783d314a1f8edbe1b60/MIST.md#L38-L46) と [タスク表の変更 L84-100](https://github.com/mcidclan/psp-media-engine-mist/blob/5c5743fcfbd237e43b40e783d314a1f8edbe1b60/me-mist.c#L84-L100) を伴う。PSP 全体の再起動とは別だが、既存のシステム処理や起動前状態への影響が未解決である。[ARK 側の実装 L264-289](https://github.com/PSP-Archive/ARK-4/blob/7c03c3735503dc3fad999f4687b890fefef6467d/core/systemctrl/src/kubridge.c#L264-L289) は LME の実装を示さない。既存 PSPLink に特権処理を肩代わりさせる前提も採らない。追加の常駐物を入れない条件と、一時的な補助 PRX が安全に解放できる条件の両方を要する。

### 3　速度やメモリの証拠をどこまで使えるか

[以前の MIST 試験 L223-231](https://github.com/bruder-grimm/re4_psp/blob/29853c66c8e1d991cd53a8830cfb2d5fd613166c/docs/me.md#L223-L231) の 123 µs は PSP-2000 での当該ジョブの平均往復値。Go の初期化時間や FarCraft の地形処理能力への換算はできない。[映像への移行試験 L1137-1144](https://github.com/bruder-grimm/re4_psp/blob/29853c66c8e1d991cd53a8830cfb2d5fd613166c/docs/devlog.md#L1137-L1144) では独自ループからの引渡しに約 0.38 秒、戻りに約 25 ms を要したと報告された。切替のコストも別に測る必要がある。どちらも当研究で実測した値には含めない。

[メモリ予算](memory-budget.md) の 4 枠で 264,192 B は共有形式部分だけの値。1 枠案の総予算とは範囲が違う。現時点では動作中の ME から CPU へ切り替えて同じ領域を奪い返す設計を禁止する。

## 採用する構成と再評価の条件

- [制御モデル](../../../experiments/me-hardware/src/model.rs) は無効な実機用、CPU 用、模擬用を区別する。CPU への切替には未返却資源がないことを要求する。ME を起動した可能性が残れば実機試験を打ち切る。
- [共有形式](../../../experiments/me-hardware/src/lib.rs) は固定幅の値で渡す。Rust O32 と C EABI32 の関数の直接接続や、アプリのランタイムを ME 側で呼ぶ経路を採らない。[ABI 調査](abi.md) を参照。
- 再評価には、対象の Go と LME 上で利用可能な非破壊の権限経路、全ポインタとイベント参照の復元、最終停止位置、システムへの返却、停止未確認時にも既存 Link を損なわない根拠が必要。追加情報だけで解決しない場合は ME を引き続き無効にする。
- 将来の [試験計画](hardware-test-plan.md) で CPU 限定の HW-T00 と ME を扱う HW-T01 以降を分ける。いずれも本調査の実行範囲外。

[事例と固定版](prior-art.md) ・ [PSPLink 監査](psplink-compatibility.md) ・ [PSP go 個別評価](psp-go-compatibility.md)
