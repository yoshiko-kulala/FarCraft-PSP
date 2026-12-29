# PSP 描画設計の比較

CrossCraft f97342ba6a7a184b03dae005a73812ae4e04d4d8 の [依存定義](https://github.com/CrossCraft/CrossCraft/blob/f97342ba6a7a184b03dae005a73812ae4e04d4d8/build.zig.zon) は Aether の 0aa461bbda4d5a5db0748dfee6b442cea39fe87b を指定する。解析したエンジン側の 2 ファイルはこの版。
[CrossCraft のライセンス](https://github.com/CrossCraft/CrossCraft/blob/f97342ba6a7a184b03dae005a73812ae4e04d4d8/LICENSE) は GPL-2.0。設計比較のみ行い、ソース、素材、派生コード、依存関係は取り込まない。FarCraft の処理は既存の MIT の Rust 実装から独自に開発する。

| 調査箇所 | 観察結果 | FarCraft の実験方針 |
|---|---|---|
| [capabilities.zig](https://github.com/CrossCraft/CrossCraft/blob/f97342ba6a7a184b03dae005a73812ae4e04d4d8/src/capabilities.zig) | PSP の機種別メモリ枠、視距離設定 4、投影遠端 132、生成予算 4 ms。表示同期も別設定 | 512 m と 13×13 を固定して時間配分だけ比較する |
| [mesher.zig](https://github.com/CrossCraft/CrossCraft/blob/f97342ba6a7a184b03dae005a73812ae4e04d4d8/src/client/meshing/mesher.zig) | 境界込みのスナップショットを取得し、圧縮、面数算出、連結判定、頂点出力を段階化 | 既存のビット列と連続配列を再利用し、生成中の区間を分割する |
| [world.zig](https://github.com/CrossCraft/CrossCraft/blob/f97342ba6a7a184b03dae005a73812ae4e04d4d8/src/client/world/world.zig) | 同時に進めるセクションを絞り、各ステップの経過時間を同じ予算に積算する | 進行方向と残り件数を併用し、欠落と補完の継続も追う |
| [ChunkMesh.zig](https://github.com/CrossCraft/CrossCraft/blob/f97342ba6a7a184b03dae005a73812ae4e04d4d8/src/client/world/chunk/ChunkMesh.zig) | 不透明、透過、流体を区別し不透明面は方向別の範囲をもつ。未確定の接続は開通扱い | 不透明面の向きによる除外は既存。洞窟での過剰除外は基準との画面比較で検出する |
| [Camera.zig](https://github.com/CrossCraft/CrossCraft/blob/f97342ba6a7a184b03dae005a73812ae4e04d4d8/src/client/player/Camera.zig) | フレームごとに視錐台を更新し、一辺 16 の区間の包囲箱を保守的に判定 | 現在の列単位の判定と鉛直区間別の費用を比較する |
| [gfx.zig](https://github.com/AetherEngine/Aether/blob/0aa461bbda4d5a5db0748dfee6b442cea39fe87b/platform/psp/gfx.zig) | リスト 2 本、表示モード別の色バッファ、完了・表示の管理、借用する動的領域の再利用条件を分離 | PSPLink に割り込みを追加しない。完了待ち前には非公開の次世代だけを編集する |
| [mesh.zig](https://github.com/AetherEngine/Aether/blob/0aa461bbda4d5a5db0748dfee6b442cea39fe87b/platform/graphics/mesh.zig) | 頂点の借用とコピー、保持期間、16 bit 索引を明記 | 既存の所有権と公開時交換を維持し、実験では GPU が参照中の領域を隔離する |

各機能と表示条件が異なるため他プロジェクトの数値を FarCraft の性能推定に使わない。
