# HW-01　Media Engine の先行事例

**NOT TESTED ON HARDWARE / DO NOT DEPLOY**

**ME を使った実機処理、PSPLink 上での処理、PSP go での処理にはそれぞれ実例がある。** 調査した公開資料と既存記録では、N1000・6.61 LME-2.3・既存 PSPLink で任意の ME ワーカーを安全に終了し、音声・映像を復元し、PRX を自己解放して同一セッションで次の PRX が動くところまでを確認できなかった。停止と元の状態への復帰が採否を分ける。

[全 24 件の固定版・行番号・権限・停止・キャッシュ・ライセンスを収録した CSV](prior-art.csv) ・ [PSPLink の監査](psplink-compatibility.md) ・ [Go 固有の検討](psp-go-compatibility.md) ・ [方式比較](backend-selection.md)

## 根拠の扱い

- **ソース** は特定コミットの対象ファイルで確認した分岐や宣言を示す。コンパイル条件、別ビルド、当該機での成功は個別に扱う。
- **報告** は開発者の実験記録または README の動作確認表を指す。機種別のログや対象バイナリの実行を今回再確認したわけではない。報告が言及する試験時のコミットと、報告文を固定したコミットは異なる場合がある。
- **判断** は FarCraft の制約を当てはめた結果。「不明」は、読んだ資料の範囲で裏付けを得られなかったことを示す。世界中での不存在を主張しない。
- GitHub 公開ソース、開発者の技術記事、PSP コミュニティで PSPLink、PRX、Go、6.61、LME、MIST、終了・復帰・停止不具合の組合せを調べた。配布物の名称、動画の題名、署名欄にある機種表記だけの結果は証拠から外した。公開テキストのみを参照し、ファームウェア、ゲームデータ、バイナリ、第三者コードを成果物に含めていない。

## 重点 8 項目の結果

|調査点|最も近い一次資料|今回の条件での判断|
|---|---|---|
|1. PSPLink を維持した ME 利用|[Slim での実験 L28-30](https://github.com/mcidclan/psp-media-engine-cracking-the-unknown/blob/f921778663f0c72d929006bacba9f7d0390de49f/README.md#L28-L30) は 6.61 Pro-C の PSPLINK で反復し、通常起動との初期状態差も報告。[PSP-2000 での音声試験 L2561-2568](https://github.com/bruder-grimm/re4_psp/blob/29853c66c8e1d991cd53a8830cfb2d5fd613166c/docs/devlog.md#L2561-L2568) は ARK 6.61 と PSPLink を明記。|試験中の併用例あり。最初から最後まで同一の接続を維持したという保証は不明。|
|2. PSPLink 経由の PRX から ME 利用|[映像プローブと結果 L54-84](https://github.com/dreikk91/persona4-psp/blob/70afdd8ba08f06b369b5326392d48e35725768a9/docs/audio_video_hang.md#L54-L84)、[本編 PRX の報告 L139-160](https://github.com/dreikk91/persona4-psp/blob/70afdd8ba08f06b369b5326392d48e35725768a9/docs/audio_video_hang.md#L139-L160) で FW デコーダと音声再開を確認。[呼出元 L283-326](https://github.com/dreikk91/persona4-psp/blob/70afdd8ba08f06b369b5326392d48e35725768a9/port/video.c#L283-L326) も確認。|システム経由は該当例あり。対象機・CFW で任意 Rust ワーカーを起動できた根拠は不明。|
|3. ME 使用後の正常復帰|[実験間の停止 L637-638](https://github.com/bruder-grimm/re4_psp/blob/29853c66c8e1d991cd53a8830cfb2d5fd613166c/docs/devlog.md#L637-L638) は実行中の外部リセットでフリーズし、アプリ側から先に終了すると 5 回連続で正常終了したとの報告。[同プロジェクトの試験条件 L259-265](https://github.com/bruder-grimm/re4_psp/blob/29853c66c8e1d991cd53a8830cfb2d5fd613166c/docs/me.md#L259-L265) にリセット利用も明記。|5 回の終了後のリセット有無、モジュールの完全な自己解放、同一セッションでのメモリ回復は不明。|
|4. Go での起動と終了|[Go の M2 動作 L163-174](https://github.com/Luxotick/PSPotify-ME/blob/f66d29b770677b8d15e931beeceb582822e6c698/README.md#L163-L174)、[N1000 の動作確認表 L18-23](https://github.com/kan8223-dotcom/psp-pmdvis/blob/18fb0b141c5a993626f244562c0f7eebdc3d08ff/README.ja.md#L18-L23)。[前者の終了 L334-355](https://github.com/Luxotick/PSPotify-ME/blob/f66d29b770677b8d15e931beeceb582822e6c698/main.c#L334-L355) と [後者の終了 L3466-3489](https://github.com/kan8223-dotcom/psp-pmdvis/blob/18fb0b141c5a993626f244562c0f7eebdc3d08ff/main.c#L3466-L3489) は ExitGame へ進む。|Go の動作報告あり。後者は CPU 代替経路あり。Go での停止確認・Link 維持・次回起動の連続記録は不明。|
|5. 6.61 LME-2.3 との共存|[既存記録 L5-7](https://github.com/yoshiko-kulala/FarCraft-PSP/blob/4342b9813ac8f85ba7b7eff0635bfa404237658c/docs/hardware/psp-go.md#L5-L7) と [通常 PRX の実績 L3-7](https://github.com/yoshiko-kulala/FarCraft-PSP/blob/4342b9813ac8f85ba7b7eff0635bfa404237658c/docs/benchmarks/experiments.md#L3-L7)。|CPU 版のみ。CFW は申告値。Pro-C や ARK での動作を LME の根拠にはできない。|
|6. 音声・動画の復元|[独自コアから FW デコーダへの引渡しと復帰 L1137-1144](https://github.com/bruder-grimm/re4_psp/blob/29853c66c8e1d991cd53a8830cfb2d5fd613166c/docs/devlog.md#L1137-L1144) は PSP-2000 で補助 PRX を使用し、Go 未試験と明記。[別件の映像再生後の音声再開 L139-149](https://github.com/dreikk91/persona4-psp/blob/70afdd8ba08f06b369b5326392d48e35725768a9/docs/audio_video_hang.md#L139-L149) は FW 機能間の交代。|部分的な成功例あり。両方の標準機能が任意タスクの後に正常復元される保証は不明。[標準 MP3 処理への干渉報告 L23-29](https://github.com/Luxotick/PSPotify-ME/blob/f66d29b770677b8d15e931beeceb582822e6c698/docs/IMPLEMENTATION.md#L23-L29) もある。|
|7. 再起動なしの反復|[ARK の MIST 試験 L223-231](https://github.com/bruder-grimm/re4_psp/blob/29853c66c8e1d991cd53a8830cfb2d5fd613166c/docs/me.md#L223-L231) は以前の版で 640 件の浮動小数点結果一致、1,000 往復失敗なし。|同一初期化内でのジョブ反復を支持する。PRX 自己解放後の ME 再初期化は別の条件。|
|8. フリーズ・終了失敗|[リンクも停止した事例 L11-14](https://github.com/bruder-grimm/re4_psp/blob/29853c66c8e1d991cd53a8830cfb2d5fd613166c/docs/me.md#L11-L14)、[画像取得と RPC 停止 L261-303](https://github.com/dreikk91/persona4-psp/blob/70afdd8ba08f06b369b5326392d48e35725768a9/docs/audio_video_hang.md#L261-L303)、[電源・クロック処理との競合 L299-304](https://github.com/Reyanon/reirem/blob/681662221e4996cd32a74a43f129962f4dfcf52f/psp/src/me_sound.c#L299-L304)、[スリープ後の入出力に関する注意 L39-41](https://github.com/mcidclan/psp-media-engine-mist/blob/5c5743fcfbd237e43b40e783d314a1f8edbe1b60/samples/h264-mist/README.md#L39-L41)。|障害事例あり。既存 Link の維持が絶対条件のため、未確認時に再起動で回復する方式を除外。|

## 実装を読んで分かった制約

### 基盤、古い方式、エミュレータ

- [PSPDEV L3-9](https://github.com/pspdev/pspdev/blob/99dee465c534679f16cc7e0d9fc6a5b92d759d7d/README.md#L3-L9) は開発環境を構築する。[PSPSDK のモジュール API L130-163](https://github.com/pspdev/pspsdk/blob/6958d673dc3f52e90c52e8f45ab079ec2941a04a/src/user/pspmodulemgr.h#L130-L163) と [MPEG API L95-104](https://github.com/pspdev/pspsdk/blob/6958d673dc3f52e90c52e8f45ab079ec2941a04a/src/mpeg/pspmpeg.h#L95-L104) に既存機能の入口がある。これらの API 群から任意の地形演算を標準サービスとして呼び出す契約は見つからなかった。
- **libpspme** の調査版は [表示関数 L1-6](https://github.com/pspdev/libpspme/blob/a5d98ebc57032b05844d98e5479fb0a6754261e7/src/lib/me.c#L1-L6)、[カーネルモジュールの雛形 L7-33](https://github.com/pspdev/libpspme/blob/a5d98ebc57032b05844d98e5479fb0a6754261e7/src/module/main.c#L7-L33)、[呼出例 L54-61](https://github.com/pspdev/libpspme/blob/a5d98ebc57032b05844d98e5479fb0a6754261e7/examples/basic/main.c#L54-L61) が中心。README から想像される ME 実行と停止の実装は確認できない。一方 **MediaEngine** は [ME の処理ループ L80-101](https://github.com/pspdev/MediaEngine/blob/4037f58a04b0dd9ee3fabece7621a3131f455af2/main.c#L80-L101) と [初期化・強制停止 L107-172](https://github.com/pspdev/MediaEngine/blob/4037f58a04b0dd9ee3fabece7621a3131f455af2/main.c#L107-L172) がある。[完了待ち L4-30](https://github.com/pspdev/MediaEngine/blob/4037f58a04b0dd9ee3fabece7621a3131f455af2/me.c#L4-L30) に期限がなく、KillME や module_stop から以前のサービスの復元は導けない。
- [Daedalus 開発者の 2007 年の記録](https://strmnnrmn.blogspot.com/2007/11/media-engine.html) は音声処理の移管でキャッシュ、ランタイム、動的確保、システムコールを課題に挙げた。後の [DaedalusX64 の条件付きロード L52-88](https://github.com/DaedalusX64/daedalus/blob/580c0c409358db332149fc2903c610449434f8fc/Source/HLEAudio/Plugin/PSP/AudioPluginPSP.cpp#L52-L88) と [音声処理 L245-251](https://github.com/DaedalusX64/daedalus/blob/580c0c409358db332149fc2903c610449434f8fc/Source/HLEAudio/Plugin/PSP/AudioPluginPSP.cpp#L245-L251) で実装も確認した。[PSPLink の引数例 L224-233](https://github.com/DaedalusX64/daedalus/blob/580c0c409358db332149fc2903c610449434f8fc/Source/SysPSP/main.cpp#L224-L233) は起動方法の説明にとどまる。
- [ReiREM L1028-1062](https://github.com/Reyanon/reirem/blob/681662221e4996cd32a74a43f129962f4dfcf52f/psp/src/me_sound.c#L1028-L1062) はワーカーの完了待ちとシステム復帰を別に扱う。[再実行時の停止や FW 差 L363-384](https://github.com/Reyanon/reirem/blob/681662221e4996cd32a74a43f129962f4dfcf52f/psp/src/me_sound.c#L363-L384) に関する注記は重要である。モジュールの差し替えやカーネルの状態操作をここから導入しない。

### MIST、独自コア、FW が利用中の機能

- [Reload L3-20](https://github.com/mcidclan/psp-media-engine-reload/blob/006ac291d03ce0fb35b2df1567ad55b838e1da17/README.md#L3-L20) は後続資料優先の注意がある。旧 [Safe Task L1-16](https://github.com/mcidclan/psp-media-engine-safe-task/blob/c4c60104b7fbf99929da3459cda663f9c7cc7a67/README.md#L1-L16) は保守終了。[旧版の待ち L141-162](https://github.com/mcidclan/psp-media-engine-safe-task/blob/c4c60104b7fbf99929da3459cda663f9c7cc7a67/me-stask.c#L141-L162) は上限に達した場合にも処理中ビットを消し成功値を返す。失敗時に所有権を返す設計としては使えない。
- [MIST の説明 L10-45](https://github.com/mcidclan/psp-media-engine-mist/blob/5c5743fcfbd237e43b40e783d314a1f8edbe1b60/README.md#L10-L45) では FW の動作を保ちながらタスクを実行する。[作者の説明 L38-46](https://github.com/mcidclan/psp-media-engine-mist/blob/5c5743fcfbd237e43b40e783d314a1f8edbe1b60/MIST.md#L38-L46) は ME の再起動が必要と明記。[初期化付近と登録 L53-100](https://github.com/mcidclan/psp-media-engine-mist/blob/5c5743fcfbd237e43b40e783d314a1f8edbe1b60/me-mist.c#L53-L100) でも割り込み禁止中の制御領域変更、DMACPLUS 経由の表の書き換えを確認した。[Finish と Wait L231-288](https://github.com/mcidclan/psp-media-engine-mist/blob/5c5743fcfbd237e43b40e783d314a1f8edbe1b60/me-mist.c#L231-L288) ではタスク終了と待ち回数上限の区別が呼出側へ返らない。個別タスクが終了しても、登録先の復元、発行済みの処理や遅延イベントの消滅、PRX への参照解消を追加で要する。
- [custom-core の開始 L248-298](https://github.com/mcidclan/psp-media-engine-custom-core/blob/c7ca195503b525f1695584bc651a14176f66a4f0/me-core-custom.c#L248-L298) はハンドラを登録して ME の起動領域を変更する。[カーネル補助 L41-64](https://github.com/mcidclan/psp-media-engine-custom-core/blob/c7ca195503b525f1695584bc651a14176f66a4f0/kernel/main.c#L41-L64) は名前の一部で既存ハンドラを選んで差し替える。module_stop に元のハンドラを戻す実装は見当たらない。システムが PRX を参照し続けるおそれがある。
- [uOFW の RPC 待ち L127-169](https://github.com/uofw/uofw/blob/c82c4ba34114948ac5e0c67a8c5372ef7d9f8032/src/kd/me_wrapper/me_wrapper.c#L127-L169) と [システムイベント L186-233](https://github.com/uofw/uofw/blob/c82c4ba34114948ac5e0c67a8c5372ef7d9f8032/src/kd/me_wrapper/me_wrapper.c#L186-L233) から、既存サービスも応答を必要とすることが分かる。[ARK-4 の特権呼出し L264-289](https://github.com/PSP-Archive/ARK-4/blob/7c03c3735503dc3fad999f4687b890fefef6467d/core/systemctrl/src/kubridge.c#L264-L289) が使える環境でも、FW の所有物が自由に変更できるという保証にはならない。
- ゲーム側の [ジョブ領域確認とキャッシュライン分離 L804-852](https://github.com/bruder-grimm/re4_psp/blob/730385dc42669e28afe6d338a16726be1b487c20/port/glue/me_task.c#L804-L852) は設計の参考になる。[終了待ち L893-909](https://github.com/bruder-grimm/re4_psp/blob/730385dc42669e28afe6d338a16726be1b487c20/port/glue/me.c#L893-L909) と [スリープ処理 L19-58](https://github.com/bruder-grimm/re4_psp/blob/730385dc42669e28afe6d338a16726be1b487c20/port/glue/me_worker.cpp#L19-L58) の時間制限は応答の有無を区別する目的に限って参考にする。上限後の ME リセットは採用しない。

### Rust と PPSSPP の境界

[rust-psp の PRX 開始 L241-263](https://github.com/overdrivenpotato/rust-psp/blob/dced052df3a85cdd2de18f15d8bfbf809129c766/psp/src/lib.rs#L241-L263) と [アロケータ L19-48](https://github.com/overdrivenpotato/rust-psp/blob/dced052df3a85cdd2de18f15d8bfbf809129c766/psp/src/alloc_impl.rs#L19-L48) はメイン CPU のシステム機能に依存する。ワーカーにこれらの呼出経路を持ち込まない。[既存の Rust ワーカー試験 L9-18](https://github.com/yoshiko-kulala/FarCraft-PSP/blob/4342b9813ac8f85ba7b7eff0635bfa404237658c/docs/research/me/overview.md#L9-L18) は回帰比較の根拠である。[PPSSPP の実装 L579-616](https://github.com/hrydgard/ppsspp/blob/facf1f401c5fe1cf56c66463352c80ec1f2f7419/Core/MIPS/MeCore.cpp#L579-L616) には仮想時間外の初期処理と、効果なしと判定する一部のキャッシュ関数がある。エミュレータ上の結果からキャッシュ同期、起動時間、実機での停止保証は求められない。

## 調査対象と版の索引

CSV には完全なコミット ID、複数の行番号 URL、ライセンス根拠、各事例の対象機と権限、終了・キャッシュ・採否を記載した。下表は各行の最初の参照先。旧開発記録は公開ツリーから外れたため、それを含む過去のコミットに固定した。ライセンス欄は一次資料の表示を示し、依存物、他者由来のファイル、ゲーム素材の権利まで含めない。調査で得た上流の ME コードは転載せず、ライブラリとしても組み込まない。

|事例|固定版と主要出典|根拠の種類|FarCraft の判断|
|---|---|---|---|
|PSPDEV v20261203|[99dee465 · README.md 3-9](https://github.com/pspdev/pspdev/blob/99dee465c534679f16cc7e0d9fc6a5b92d759d7d/README.md#L3-L9)|上流の説明|既存環境の参照に限定|
|PSPSDK|[6958d673 · src/user/pspmodulemgr.h 130-163](https://github.com/pspdev/pspsdk/blob/6958d673dc3f52e90c52e8f45ab079ec2941a04a/src/user/pspmodulemgr.h#L130-L163)|宣言|既存 API 契約の確認に採用|
|PSPLinkUSB 4.0.1|[48569aaa · psplink/main.c 316-403](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/psplink/main.c#L316-L403)|実装・対象機の過去記録は別行|操作しない。partition 4 と終了フックに留意|
|FarCraft 通常の PRX|[4342b981 · docs/hardware/psp-go.md 5-7](https://github.com/yoshiko-kulala/FarCraft-PSP/blob/4342b9813ac8f85ba7b7eff0635bfa404237658c/docs/hardware/psp-go.md#L5-L7)|既存の実測記録と終了経路|次回の CPU 対照に限る|
|libpspme|[a5d98ebc · src/lib/me.c 1-6](https://github.com/pspdev/libpspme/blob/a5d98ebc57032b05844d98e5479fb0a6754261e7/src/lib/me.c#L1-L6)|実装|固定版に ME 実行処理なし|
|PSPDEV MediaEngine|[4037f58a · main.c 80-101](https://github.com/pspdev/MediaEngine/blob/4037f58a04b0dd9ee3fabece7621a3131f455af2/main.c#L80-L101)|実装|待ちに上限なし。元の状態に戻す証拠なし|
|DaedalusX64|[580c0c40 · Source/HLEAudio/Plugin/PSP/AudioPluginPSP.cpp 52-88](https://github.com/DaedalusX64/daedalus/blob/580c0c409358db332149fc2903c610449434f8fc/Source/HLEAudio/Plugin/PSP/AudioPluginPSP.cpp#L52-L88)|条件付き実装|設計参照のみ|
|custom-core|[c7ca1955 · me-core-custom.c 248-298](https://github.com/mcidclan/psp-media-engine-custom-core/blob/c7ca195503b525f1695584bc651a14176f66a4f0/me-core-custom.c#L248-L298)|実装|システムから PRX への参照が残り得る|
|Safe Task 旧版|[c4c60104 · README.md 1-16](https://github.com/mcidclan/psp-media-engine-safe-task/blob/c4c60104b7fbf99929da3459cda663f9c7cc7a67/README.md#L1-L16)|実装と作者の説明|保守終了。上限到達を完了とみなせない|
|MIST|[5c5743fc · README.md 10-45](https://github.com/mcidclan/psp-media-engine-mist/blob/5c5743fcfbd237e43b40e783d314a1f8edbe1b60/README.md#L10-L45)|実装と作者の説明|短い処理への分割だけ参考|
|MIST H.264|[5c5743fc · samples/h264-mist/main.c 262-295](https://github.com/mcidclan/psp-media-engine-mist/blob/5c5743fcfbd237e43b40e783d314a1f8edbe1b60/samples/h264-mist/main.c#L262-L295)|サンプルと注意書き|ExitGame が制約に反する|
|Cracking the Unknown|[f9217786 · README.md 4-14](https://github.com/mcidclan/psp-media-engine-cracking-the-unknown/blob/f921778663f0c72d929006bacba9f7d0390de49f/README.md#L4-L14)|作者の実験記録|同一セッションでの終了保証は不明|
|Media Engine Reload|[006ac291 · README.md 3-20](https://github.com/mcidclan/psp-media-engine-reload/blob/006ac291d03ce0fb35b2df1567ad55b838e1da17/README.md#L3-L20)|過去の調査ノート|更新済み別資料を優先|
|uOFW|[c82c4ba3 · src/kd/me_wrapper/me_wrapper.c 39-58](https://github.com/uofw/uofw/blob/c82c4ba34114948ac5e0c67a8c5372ef7d9f8032/src/kd/me_wrapper/me_wrapper.c#L39-L58)|FW 再構成ソース|ロック、電源、終了の依存関係を参照|
|ARK-4|[7c03c373 · core/systemctrl/src/kubridge.c 264-289](https://github.com/PSP-Archive/ARK-4/blob/7c03c3735503dc3fad999f4687b890fefef6467d/core/systemctrl/src/kubridge.c#L264-L289)|別 CFW の実装|LME の API 対応や配置の代用不可|
|PSP PMD Visualizer|[18fb0b14 · README.ja.md 18-27](https://github.com/kan8223-dotcom/psp-pmdvis/blob/18fb0b141c5a993626f244562c0f7eebdc3d08ff/README.ja.md#L18-L27)|実装と動作確認表|Go の報告。ME 稼働を機種別に確認できず|
|PSPotify-ME|[f66d29b7 · README.md 35-41](https://github.com/Luxotick/PSPotify-ME/blob/f66d29b770677b8d15e931beeceb582822e6c698/README.md#L35-L41)|実装と協力者による報告|初期状態不明時の拒否と失敗時の保持を参考|
|ReiREM|[68166222 · README.md 690-704](https://github.com/Reyanon/reirem/blob/681662221e4996cd32a74a43f129962f4dfcf52f/README.md#L690-L704)|実装と開発者コメント|終了時競合の事例に限定|
|re4_psp 開発記録|[29853c66 · docs/me.md 11-14](https://github.com/bruder-grimm/re4_psp/blob/29853c66c8e1d991cd53a8830cfb2d5fd613166c/docs/me.md#L11-L14)|当時の実装と開発者の試験報告|追加補助と再起動、設定依存で不採用|
|re4_psp 公開実装|[730385dc · README.md 6-14](https://github.com/bruder-grimm/re4_psp/blob/730385dc42669e28afe6d338a16726be1b487c20/README.md#L6-L14)|実装|領域境界と失敗経路のみ参照|
|persona4-psp 映像・音声|[70afdd8b · docs/audio_video_hang.md 54-84](https://github.com/dreikk91/persona4-psp/blob/70afdd8ba08f06b369b5326392d48e35725768a9/docs/audio_video_hang.md#L54-L84)|公開試験報告と実装|衝突リスクを停止条件へ反映|
|rust-psp|[dced052d · psp/src/lib.rs 232-263](https://github.com/overdrivenpotato/rust-psp/blob/dced052df3a85cdd2de18f15d8bfbf809129c766/psp/src/lib.rs#L232-L263)|実装|終了とアロケータを ME 処理から分離|
|PPSSPP v2.0.2|[facf1f40 · Core/MIPS/MeCore.cpp 123-154](https://github.com/hrydgard/ppsspp/blob/facf1f401c5fe1cf56c66463352c80ec1f2f7419/Core/MIPS/MeCore.cpp#L123-L154)|エミュレータ実装|PPSSPP ONLY の機能比較に限定|
|FarCraft ME 研究|[4342b981 · docs/research/me/overview.md 9-18](https://github.com/yoshiko-kulala/FarCraft-PSP/blob/4342b9813ac8f85ba7b7eff0635bfa404237658c/docs/research/me/overview.md#L9-L18)|既存の実測記録|アルゴリズム、回帰データ、CPU 対照のみ継承|
