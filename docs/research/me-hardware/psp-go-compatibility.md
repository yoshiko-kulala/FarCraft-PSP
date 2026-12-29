# PSP go / 6.61 LME-2.3 で言えること

**NOT TESTED ON HARDWARE / DO NOT DEPLOY**

**Go での ME 利用には先例がある。既存の PSPLink 上で終了まで保証できる方式は不明。** 同一個体、同一 CFW、同一セッションでの自作 ME コード実行、元のサービスへの復帰、PRX 自己解放と再実行の組合せを採用条件とする。異なる機種の成功例を合算してこの条件を満たしたとは判定しない。

## 既知の範囲

|論点|根拠|制約・未確認項目|
|---|---|---|
|対象機|[過去の環境記録 L5-7](https://github.com/yoshiko-kulala/FarCraft-PSP/blob/4342b9813ac8f85ba7b7eff0635bfa404237658c/docs/hardware/psp-go.md#L5-L7) は PSP-N1000、FW 6.61、PSPLink v4.0.1。LME-2.3 は使用者申告。|開発用の版番号が一致しても CFW の実装、権限、設定、パッチ、ロード状態は不明。現在の状態取得は行っていない。|
|通常の CPU 実行|[短時間の反復試験 L3-7](https://github.com/yoshiko-kulala/FarCraft-PSP/blob/4342b9813ac8f85ba7b7eff0635bfa404237658c/docs/benchmarks/experiments.md#L3-L7) はメモリ回復を 100 回確認。|別の PRX での既往実績。独自 ME、GE の処理中停止、音声復元は未確認。|
|Go での音源処理|[PMD の動作確認表 L18-27](https://github.com/kan8223-dotcom/psp-pmdvis/blob/18fb0b141c5a993626f244562c0f7eebdc3d08ff/README.ja.md#L18-L27) は N1000 と ARK-4 を記載。[起動 L3253-3276](https://github.com/kan8223-dotcom/psp-pmdvis/blob/18fb0b141c5a993626f244562c0f7eebdc3d08ff/main.c#L3253-L3276) は成否で ME と CPU を選ぶ。|機種別の ME 稼働ログは不明。[ME 側 L1356-1359](https://github.com/kan8223-dotcom/psp-pmdvis/blob/18fb0b141c5a993626f244562c0f7eebdc3d08ff/main.c#L1356-L1359) は完了値を halt より先に書き、[終了側 L3466-3489](https://github.com/kan8223-dotcom/psp-pmdvis/blob/18fb0b141c5a993626f244562c0f7eebdc3d08ff/main.c#L3466-L3489) は待ち上限を超えても ExitGame に進む。Link を維持する停止証明には使えない。|
|Go での Vorbis|[PSPotify 対象機種と FW L35-41](https://github.com/Luxotick/PSPotify-ME/blob/f66d29b770677b8d15e931beeceb582822e6c698/README.md#L35-L41)、[第三者確認 L163-174](https://github.com/Luxotick/PSPotify-ME/blob/f66d29b770677b8d15e931beeceb582822e6c698/README.md#L163-L174) は Go の M2 起動を報告。[開始時判定 L210-231](https://github.com/Luxotick/PSPotify-ME/blob/f66d29b770677b8d15e931beeceb582822e6c698/main.c#L210-L231) で機種と FW 等を絞る。|Go 内蔵ストレージは当該報告の試験外。[復元設計 L85-100](https://github.com/Luxotick/PSPotify-ME/blob/f66d29b770677b8d15e931beeceb582822e6c698/docs/IMPLEMENTATION.md#L85-L100) は失敗時に領域を保持して再起動に依存。[終了処理 L334-355](https://github.com/Luxotick/PSPotify-ME/blob/f66d29b770677b8d15e931beeceb582822e6c698/main.c#L334-L355) も自己解放を保証しない。|
|別 FW の Go|[ReiREM の機種差 L363-384](https://github.com/Reyanon/reirem/blob/681662221e4996cd32a74a43f129962f4dfcf52f/psp/src/me_sound.c#L363-L384)、[識別処理 L517-532](https://github.com/Reyanon/reirem/blob/681662221e4996cd32a74a43f129962f4dfcf52f/psp/src/me_sound.c#L517-L532) には 6.20 の Go と別 FW の相違に関する開発者コメントがある。|6.61 の Go に同じ配置や関数表を当てはめる根拠はない。[クロックと RPC L299-304](https://github.com/Reyanon/reirem/blob/681662221e4996cd32a74a43f129962f4dfcf52f/psp/src/me_sound.c#L299-L304)、[復元順序 L591-616](https://github.com/Reyanon/reirem/blob/681662221e4996cd32a74a43f129962f4dfcf52f/psp/src/me_sound.c#L591-L616) の競合事例にも注意。|
|他の CFW のカーネル機能|ARK-4 に [宣言 L171-189](https://github.com/PSP-Archive/ARK-4/blob/7c03c3735503dc3fad999f4687b890fefef6467d/common/include/kubridge.h#L171-L189) と [実装 L264-289](https://github.com/PSP-Archive/ARK-4/blob/7c03c3735503dc3fad999f4687b890fefef6467d/core/systemctrl/src/kubridge.c#L264-L289) がある。MIST の [PRX_FREE 分岐 L16-37](https://github.com/mcidclan/psp-media-engine-mist/blob/5c5743fcfbd237e43b40e783d314a1f8edbe1b60/me-mist-kcall.c#L16-L37) はこの種の権限移行を前提にしている。|6.61 LME-2.3 に同一機能が同じ条件で存在する証拠は見つからない。PSPLink 本体がカーネル PRX であるだけでは、ゲーム側の呼出権限を得られない。|
|実機 ME の状態|[RPC L39-58](https://github.com/uofw/uofw/blob/c82c4ba34114948ac5e0c67a8c5372ef7d9f8032/src/kd/me_wrapper/me_wrapper.c#L39-L58)、[電源イベント L186-233](https://github.com/uofw/uofw/blob/c82c4ba34114948ac5e0c67a8c5372ef7d9f8032/src/kd/me_wrapper/me_wrapper.c#L186-L233) はシステムによる共有を示す。|CFW 名の ME と副プロセッサの Media Engine は別の概念。LME の名称から専用 API や未使用を推定しない。|

## 領域の取り扱い

[既存の実測 L49-58](https://github.com/yoshiko-kulala/FarCraft-PSP/blob/4342b9813ac8f85ba7b7eff0635bfa404237658c/docs/benchmarks/phase-0.md#L49-L58) と [再集計 L11-20](https://github.com/yoshiko-kulala/FarCraft-PSP/blob/4342b9813ac8f85ba7b7eff0635bfa404237658c/docs/benchmarks/experiments.md#L11-L20) で、同じ対象でも partition 2 の容量が変わった。すべて過去の値であり、現在の状態を表さない。

|partition 2|待機時の空き合計と最大連続空き|容量との差|記録数|
|---:|---:|---:|---:|
|24 MiB|25,149,440 B|16,384 B|1|
|51 MiB|53,456,640 B|20,736 B|112|
|55 MiB|57,650,944 B|20,736 B|6|

記録数は保存分 119 件の内訳。別資料で言及される試行回数とは集計範囲が異なる。差額から全常駐モジュールの使用量は求められない。[拡張要求 L6-8](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/bootstrap/Makefile#L6-L8) は容量を保証しない。[ARK の領域調整 L131-171](https://github.com/PSP-Archive/ARK-4/blob/7c03c3735503dc3fad999f4687b890fefef6467d/core/compat/psp/high_mem.c#L131-L171) は CFW 側に依存する具体例であり、LME の同一挙動や差の原因を示さない。

- partition 2 の CPU 可用容量、ME が安全に参照できる共有範囲、GE が参照するデータの寿命は個別に検証する。拡張領域の全域を ME 対応とみなさない。領域を確保できても現在の所有者、連続性、別名アドレス、上下限、両端のキャッシュライン、最終参照の返却が不明なら共有を拒否する。
- partition 4、旧 ME 領域、システムのイベント管理領域は予約扱いとする。[スクリーンショットとの衝突事例](psplink-compatibility.md) を含め、確認目的の読み出しも行わない。
- 内蔵ストレージと Memory Stick Micro は [過去資料 L14-18](https://github.com/yoshiko-kulala/FarCraft-PSP/blob/4342b9813ac8f85ba7b7eff0635bfa404237658c/docs/hardware/psp-go.md#L14-L18) で区別される。パスの自動変換、補助 PRX の展開先、書き込み可能性を仮定しない。今回の実装では機器・既存 HostFS のどちらにもファイルを作らない。

## 実機移行を再検討する条件

1. Go と LME の対象版について、既存構成を変えずに利用可能な権限、補助機能の有無、初期状態、共有可能な領域を一次資料で特定する。追加の設定や常駐物を必要とする方式は除外する。
2. 特権が必要な方式は保留。開始途中の失敗を含め、既存サービスへの全参照とハンドラが元に戻る根拠、コード・スタックを安全に解放できる最後の時点、失敗時にリンクを巻き込まない仕組みが必要。
3. 別途許可された将来の段階でも最初の候補は CPU のみ。電源、温度、応答、モジュール集合、メモリ回復のどれかが不明なら先へ進めない。CPU の成功は ME 開始の許可にならない。
4. ME での反復、音声・映像の正常復帰、スリープやクロックイベントとの干渉、キャッシュの実効性は実機固有。既存 USB 接続を損なう条件での試験は対象外。PPSSPP の [初期化とモデル L123-154](https://github.com/hrydgard/ppsspp/blob/facf1f401c5fe1cf56c66463352c80ec1f2f7419/Core/MIPS/MeCore.cpp#L123-L154) から Go 上の動作や性能を推定しない。

[先行事例](prior-art.md) ・ [共存性監査](psplink-compatibility.md) ・ [候補判定](backend-selection.md)
