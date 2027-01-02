# FarCraft PSP

[日本語](README.ja.md) · [Development setup (ja)](docs/development/setup.md) · [PSP go guide (ja)](docs/hardware/psp-go.md)

Glide down a river valley, land on a beach and build a railway across the Tideglass islands. FarCraft PSP is an original voxel sandbox demo written in Rust for the 64 MB PSP-2000, PSP-3000 and PSP go.

| Glide along the coast | Dig and build | Send a cart back and forth |
|:---:|:---:|:---:|
| ![Flying over a river between the forest and the sea](docs/showcase/coast.gif) | ![Digging out turf and placing blocks with the nine-slot hotbar](docs/showcase/build.gif) | ![A cart passing a signal and reversing at the end of the track](docs/showcase/freight.gif) |

**[Download the gameplay video · 17 seconds · MP4 · 640 KiB](https://raw.githubusercontent.com/yoshiko-kulala/FarCraft-PSP/main/docs/showcase/gameplay.mp4)** · [Build and play](#build-and-play) · [Controls](#controls)

On a new island, look for palm-lined beaches, twin desert spires and mineral veins below the caves. The video also shows a bucket filling at the shore, a waterfall and a two-floor trap tower. These are silent PPSSPP captures from play sessions and scripted tests. The machines run on prepared islands. The tower uses an experimental renderer.

<details>
<summary>What has been tested on a PSP go?</summary>

The current build is tested in PPSSPP. A PSP go booted an earlier demo from the XMB and displayed terrain. Short PSPLink runs exercised walking, gliding, building and in-memory save recovery. In a [four-second trap tower test](docs/benchmarks/foundry.md#psp-go-で上下の回収を確認), both floors collected a plume. The experimental renderer completed 39 terrain updates, reusing 37 meshes. It averaged 19.82 fps, up from 15.05 fps in the same scene. A five-second flight at 200 m altitude and 30 m/s with a 512 m horizon averaged 29.08 fps at Phase 10 and 29.18 fps in the latest stable-renderer test on that PSP go. [The 59.94 fps target](docs/benchmarks/60fps.md) at 13×13 detailed chunks and 512 m remains open. File recovery was tested on the host and in PPSSPP. Saving to the PSP go’s internal storage remains unverified. No firmware, third-party game assets or prebuilt executables are included.

</details>

## Build and play

Use Ubuntu 24.04 x86-64 with Git, Python 3.12, wget and the standard Ubuntu package tools. Use a checkout path without spaces. Setup installs the SDKs and dependencies under `.local/` and leaves your system Rust toolchain and shell profile alone.

```bash
git clone https://github.com/yoshiko-kulala/FarCraft-PSP.git
cd FarCraft-PSP
./tools/setup/check_environment.sh
./tools/setup/install.sh
./tools/setup/demo.sh 7
```

Open **`build/demo/EBOOT.PBP`** in PPSSPP, or copy it into a new `PSP/GAME/FARCRAFT/` folder on a homebrew-capable PSP. The build argument is the world seed. The separate `build/demo/farcraft-psp.prx` is a short PSPLink test that unloads itself.

For the optional PPSSPP terrain preview, run `FC_SCENE=play FC_RENDER=splice-quads ./tools/setup/build.sh rust ppsspp 1` and open `build/preview-ppsspp/EBOOT.PBP` in PPSSPP. This build keeps 13×13 detailed chunks and a 512 m horizon. It uses its own three islands under `ms0:/PSP/FARCRAFT_PREVIEW`. To return to the standard renderer and saves, open `build/demo/EBOOT.PBP`. [Timed comparisons (ja)](docs/benchmarks/60fps.md#操作中の画面交換と同じ視点の比較) include missed refreshes while building. The preview is for PPSSPP only.

To try scheduling edits while the GE draws, run `FC_SCENE=play FC_RENDER=splice-quads FC_LIGHTING=deferred FC_EDIT_MS=auto ./tools/setup/build.sh rust ppsspp 1`. Open `build/preview-ppsspp-auto/EBOOT.PBP` in PPSSPP. The previews share the same three test islands. The target outline may move before the new surface appears. The [edit tests (ja)](docs/benchmarks/optimization-history.md#床の編集と次の区画の再計算) compare the two effects.

For dense islands, add `FC_MESH_ALLOC=early-words` to the automatic preview command above. Open `build/preview-ppsspp-auto-dense/EBOOT.PBP` in PPSSPP. This preview starts checking for reusable geometry earlier and compares four bytes at a time. It [covered all 169 chunks on one heavily edited island (ja)](docs/benchmarks/optimization-history.md#密集した島で頂点の共有を始める時期). Larger builds can still trigger DETAIL LIMIT. Use builds from f7d6b3a or later to avoid a crash when only the last face of a shared section differs.

The PBP adds 15 original patterns to distinguish rails, crates and machinery. Run `FC_EQUIPMENT=classic ./tools/setup/demo.sh 7` to build it with the earlier textures. The short PSPLink build always uses the earlier textures.

An optional PPSSPP build reuses terrain meshes when a machine alternates between two states. Run `FC_SCENE=play FC_LIGHTING=cycle ./tools/setup/build.sh rust ppsspp 1` and open `build/preview-ppsspp-cycle/EBOOT.PBP`. It uses the same three preview slots as the other experimental builds. The [seven-machine test](docs/benchmarks/60fps.md#操作版で-7-設備の島を開く) averaged 58.63 fps in PPSSPP. The [four-second flight down the tower](docs/benchmarks/60fps.md#トラップタワーの上から箱まで飛ぶ) averaged 19.82 fps on a PSP go with a different test build.

Try [flowing water](docs/benchmarks/experiments.md#浅い水路で流れる向きを見る) in the PPSSPP preview. Build the replay tool and both preview versions and run `python3 tools/automation/check_shallows.py --pack` with FFmpeg available. Extract the ZIP to a fresh directory and use its `memstick` as a separate Memory Stick. Open `build/timing-ppsspp-shallows-4-ripples/EBOOT.PBP`. Press START, select WORLD, choose a slot with Left or Right, press × twice and resume with START. The current flows right in slot 1 and left in slot 2. Release the stick in slot 3 to drift. This preview animates the tops of shallow horizontal streams within 4 m. The regular PBP starts with opaque water in BASIC. To try the [solo FLOW option](docs/controls.md#浅瀬を透かして流れを見る), press START, move down twice to LOOK SPEED, press SELECT and resume with START.

The [waterline comparison](docs/benchmarks/experiments.md#水源を回収して流れを戻す) adds a sloping stream and a survival channel. Build both variants in the linked instructions and run `python3 tools/automation/check_shallows.py --grade`. The local ZIP contains the PPSSPP preview and three slots. In slot 2, leave the camera still, hold L for half a second to collect the source, wait for the channel to drain and tap R to refill it. In the regular PBP, check saving and reloading with `python3 tools/automation/check_demo.py --group refill` for BASIC and add `--flow` for FLOW. The separate [lava lighting test](docs/benchmarks/experiments.md#屋根付き水路の溶岩光) runs in a PPSSPP timing build.

To [replace terrain patterns locally](docs/development/terrain-tiles.md), put your own opaque 16×16 PNGs and the example manifest under `.local/art/`. Use `python3 tools/automation/terrain_tiles.py .local/art/manifest.json` and copy the generated `TERRAIN.FCT` into the separate preview Memory Stick under `PSP/FARCRAFT_PREVIEW/`. Add `FC_LOCAL_TILES=1` to the flowing-water build command and open `build/timing-ppsspp-shallows-4-ripples-tiles/EBOOT.PBP` in PPSSPP. This first version changes brightness patterns for eight shared terrain groups. Water and lava share a pattern and retain their own tints. Missing or invalid files fall back to the built-in patterns.

For a [trap without a DEN](docs/benchmarks/foundry.md#den-なしの高床と開放した水路), run `python3 tools/automation/check_demo.py --natural-pack`. Open `build/demo/EBOOT.PBP` in PPSSPP with the ZIP’s `memstick` in its own fresh directory. Keep this pack separate from the other tower pack and existing saves. Press START, select WORLD, choose a slot, press × twice and resume with START. In slot 1, watch the open water channel about a second after resuming at night. Slot 2 shows the same channel by day. In slot 3, wait three seconds, then press Up to collect the plume in the underground chest.

To try a working two-floor trap tower, run `python3 tools/automation/check_demo.py --tower-pack --preview-batch`. It builds a playable comparison PBP, verifies all three slots and writes a save ZIP under `build/`. Extract into a fresh folder and use the extracted `memstick` as a separate PPSSPP Memory Stick. Keep existing saves separate. Open `build/preview-ppsspp-batch/EBOOT.PBP`, press START, select WORLD, choose a slot and press × twice. Press START to resume. Slot 1 overlooks three stone cutters, slot 2 shows the working upper den and slot 3 shows the same den stopped by a lever. Omit `--preview-batch` for the normal `build/demo/EBOOT.PBP` and its own ZIP. The [three-cutter comparison](docs/benchmarks/60fps.md#操作版で造石機を-3-台同時に動かす) measured 30.51 and 58.63 fps in PPSSPP.

When a machine replaces a block, your outline follows the new surface and mining starts over. The regular PBP now copies unchanged lower sections of small meshes during the terrain survey. Compare the previous schedule with `FC_EDIT_COPY=sections ./tools/setup/demo.sh 7`. Use `python3 tools/automation/check_demo.py --group quarry` to replay the [generator test](docs/benchmarks/experiments.md#造石機の表示と照準を合わせる) in PPSSPP, or set the same variable on that command for the old schedule.

Rooms with many PEARL lights update nearby shadows when you build. To compare the original lighting code, use `FC_LIGHTING=classic ./tools/setup/demo.sh 7`. The short PSPLink build keeps the earlier settings.

Use `FC_LIGHTING=deferred ./tools/setup/demo.sh 7` to try building edited meshes while the GE draws. The default is `local`. In a 10-second PPSSPP test with 40 lamp edits the experimental renderer presented 600 frames over 600 VBlanks. A separate fixed-rate recording showed some changes one frame later. Hardware performance remains unverified.

When building on large islands, the PBP shifts long runs of edits one record at a time. Use `FC_EDIT_SHIFT=bytes ./tools/setup/demo.sh 7` to compare the earlier implementation.

The PBP smooths cart movement in solo and shared play. Guests see the host and cart move together between confirmed positions. Build mode shows the exact occupied cell. When the host is riding, guests start beside the track and face the direction of travel. A guest who falls outside the active area returns near the host in free flight. Use `FC_CARTS=step ./tools/setup/demo.sh 7` for the previous exterior view.

On a PSP go in USB storage mode, identify the internal **SS** volume with `lsblk -o NAME,MODEL,SIZE,FSTYPE,MOUNTPOINT`. Set `MOUNT` to its mount point and run `python3 tools/device/install_link.py "$MOUNT" --demo`. The installer verifies the device and files, and stops if the folder exists. Safely eject the volume, leave USB storage mode, then open **Game → System Storage → FarCraft PSP**. PSPLink is optional for normal play.

## Controls

| Action | PSP controls |
|---|---|
| Move, look around | Analog stick, □ / ○ left and right, △ / × up and down |
| Run, jump while exploring | L, R |
| Swim against a current | Push the stick upstream. Release it to drift. Hold L outside build mode to swim faster. Waterfalls slow your ascent. |
| Swim up and stay afloat | Hold R, or hold L and R together in build mode. Move toward a level bank to climb out. Release to sink in deep water |
| Jump while building on foot | Press L and R together. Release both, then tap R to place a block under your feet during the jump |
| Glide, fold wings | D-pad up. Steer with the stick, boost with R, brake with L |
| Build, return to exploration | D-pad down. Left / right select a material. Hold L to remove or R to place |
| Pause, see controls | START. Use up / down to select, × to confirm |
| Free flight | Choose FREE FLIGHT. R rises, L descends outside build mode |
| Backpack | SELECT while building. Choose with D-pad, rotate with △, assign to the active slot with ×, cancel with ○ |
| Debug overlay | SELECT while exploring |
| Invert vertical look | Pause, highlight LOOK SPEED and press △ |
| See through shallow water | In the standard PBP, press START, highlight LOOK SPEED and press SELECT to switch from BASIC to FLOW. Press START to resume. |
| Exit | START, up, × |

In build mode, the yellow frame marks your target. In survival, the top left shows the material you are aiming at and how many you carry. The hotbar shows EQUIPPED when the selected pick or guard is in use. N counts spares, and TOOL and DEF show the remaining durability. The hit that breaks a guard still deals half damage, rounded up. When DEF reaches zero, select GUARD and press R to equip a spare. The green frame shows where R will place the selected block or cart. Carts go above the rail even when you aim from the side. If the spot is blocked, your stack is empty or you need a different surface, look for a hint above the hotbar.

While you hold L to mine in survival, the green placement preview disappears. BASALT FULL means you already carry 999 basalt. Make room for the named item to start mining. FLOW NO DROP means clearing a flowing cell gives you no item. Use an empty bucket on a source to collect liquid.

In shared survival, everyone draws from the same pack. When another player takes the last slot for a material, mining that material stops. It starts over once there is space. With compatible builds, guests see the mining bar and full-stack warning confirmed by the host. With an older peer, the guest may still see the green placement outline while digging.

In survival, refine basalt or shale in a kiln. Open the backpack, select BUCKET on page 4, press START to spend 3 ALLOY, then × to assign it. Aim at a water or lava source and tap R. The selected slot changes to WATER PAIL or LAVA PAIL. Release R, aim at a solid surface with space next to it and tap R to pour. Flowing liquid cannot fill a bucket. The filled pails are on page 5.

[FLOW](docs/controls.md#浅瀬を透かして流れを見る) is an experimental solo display option. Look down at water up to 3 m deep within 4 m of the camera. You can see the bed, the slope of a shallow stream and the direction of its texture. Deep water stays opaque. Movement and saves use the same rules in both settings. Co-op uses BASIC and restarting the game resets the option. The menu has been tested in PPSSPP. Only a separate transparency test has run on PSP go.

In the standard build, taking seawater leaves a gap that persists after loading. In the [two-player shore test](docs/development/multiplayer.md#二人で同じ海水を取る), the first player to finish collecting a source adds either a water block or a filled bucket to the shared pack. [The shore test](docs/benchmarks/experiments.md#作ったバケツを海まで運ぶ) starts from a new survival island, then uses PPSSPP input playback to compare shallow water and an optional refill rule.

For a [first crop](docs/controls.md#最初の畑), craft FIELD and SEED from two MEADOW and one EARTH. Plant on top of the field, pour water beside it and check the seed's light and moisture hints. When the crop turns yellow, hold L to collect one GRAIN and one SEED. Replant the seed and harvest again. Two GRAIN make one RATION. Assign it to a slot with × and press R in build mode to eat.

**Save compatibility** — [v3 saves](docs/development/save-format.md#バケツを含む-v3) require a bucket-aware build, even if the bucket is stored in a chest. This build reads v1 and v2. Use matching builds for multiplayer.

**Save manually before exiting.** In the pause menu select SAVE WORLD and press ×. If a fresh game would replace a saved world, SLOT IN USE asks for a second ×. Press START to cancel or use ← / → on the save row to select SAVE COPY. A copy requires an empty slot. Once SAVED AND VERIFIED appears, future saves go to that slot and the original stays intact.

If SAVE CONFLICT appears, two valid files with the same generation number differ. Check the file names, seeds and simulation ticks. Press X to load the first file or R to load the second. The D-pad cancels the choice. Both originals stay protected. Use SAVE COPY to continue in an empty slot.

If you see BACKUP LOADED   COPY ONLY, one generation could not be read safely. The original slot stays protected even if the other file disappears. The same protection applies after choosing one of two conflicting saves. Select COPY ONLY in the pause menu, then press Left or Right to pick an empty slot. Once SAVE COPY appears, press × to save and switch to that slot. Check for SAVED AND VERIFIED before leaving.

On the next launch select WORLD, choose a slot with ← / → and press × twice. Loading discards unsaved changes. The demo keeps two generations in `PSP/FARCRAFT_DEV/` on internal storage when available, otherwise on the memory stick. Each of the three slots has its own two generations. In WORLD, press △ to cycle through six seeds and □ twice to start in an empty slot. Save to keep the new island. The current limit is 65,536 changed cells.

When a saved island needs more than 8 MiB of nearby meshes, the game can share distant vertices and use up to 448 KiB of the savings for nearby terrain. The view still reaches 512 m. When space is tight, repeated structures can share vertices in their top sections. If the shape is identical but some materials differ, the game shares up to two runs of identical faces and keeps the rest separate. It also skips off-screen faces while sharing. Use `FC_MESH_ALLOC=windowed ./tools/setup/demo.sh 7` to require identical sections, `FC_MESH_ALLOC=shared` to share identical sections without the extra culling, or `FC_MESH_ALLOC=reserve` to turn off both changes.

If `DETAIL LIMIT` appears, some nearby chunks may show older or lower-detail terrain. Your edits are still part of the world and can be saved. Turning the camera alone will not retry a failed rebuild. The game retries after nearby edits, a change of chunk or a reduction in mesh memory use. The warning clears when all nearby chunks are up to date. [Dense building tests](docs/benchmarks/optimization-history.md#素材が異なる密集建築) show where this happens.

When you reload a nearby save in solo play, FarCraft can reuse natural terrain from the same seed and generator. It rebuilds the borders, edited areas and distant structures. [PPSSPP comparisons](docs/benchmarks/optimization-history.md#同じ島の遠景を保持する) cover five saves.

FLIGHT TEST runs a separate five-second route at 200 m altitude and 30 m/s with a 512 m horizon. Use external power, supervise the console and stop with START if necessary. Check battery and temperature before any device test. Placed water and lava flow. Natural seas are still. Distant trees and buildings have limited detail.

### Shared islands and machinery

Turn grass and soil into irrigated fields, then link harvesters to collection pipes. Power gates and movable blocks with traces, timers and pressure plates. Cargo carts shuttle items between chests. Tuft and Keel leave plumes for a sail. Choose survival to mine, refine ore, craft gear, eat and set a camp. In creative mode you can fly freely and build without spending resources.

In survival, use a CAMP to set your return point. The game looks for another landing spot if the camp is blocked, lava is falling directly onto it, or a nearby lava flow can reach your feet or head. It checks up to three horizontal steps, even in a sleeping chunk. If lava covers the surrounding area, you respawn farther away. After a death, follow RECOVER to collect your items. A second death preserves the first collection point. Make room in your backpack if some items stay behind.

| Action | Controls |
|---|---|
| Creative / survival | Highlight the second pause item and press △ |
| Craft, drop, page through items | START, □, L / R in the backpack |
| Equip PICK or GUARD, eat a RATION | Select the slot in build mode and tap R. No target needed |
| Operate a machine or board a cart | Face the machine or rail in build mode and press up |
| Check a rail route | Aim at a rail in build mode. The map points north. NEXT shows the exit and slope, WAIT marks a blocked path, and POWER shows input strength. On an empty rail the preview uses your placement direction |
| Ride a cart | The north-up map follows your seat and shows the next track, slope and signal. Look around with the face buttons. Press up or select LEAVE CART in the pause menu to get off |
| Unload or collect a cart | In build mode, aim at the rail. Press up to unload the entire stack, L to collect an empty cart, or R to place the selected cart. `FREE UP 1` means you need to move one item of the same type out of your pack first. Only the host can unload or collect |
| Use a storage container | In build mode, press up to put one selected item into an empty container or take an entire stack. Only the host can withdraw items in a room. On a filter, up sets the item to sort |
| Route items | Aim at a FILTER in build mode and press Up to select the current hotbar item. Matching items go straight ahead. Others turn right. The panel reports the active direction and destination stock |
| Inspect a trap tower | Aim at a DEN in build mode. The panel shows incoming power and the light level one block above. Keels need light 4 or lower, an open cell or flowing water, and no power. |
| Inspect equipment | Aim at a CUTTER or REAPER in build mode to see its direction, power, required input and any blockage. Empty the attached chest with Up when the bag has room. |
| Inspect a kiln | Aim at a KILN in build mode. The meter shows the direction, recipe and progress. Put raw material in a chest behind the kiln and keep a matching or empty container in front. Emptying the input resets progress. A blocked output holds the batch at 19/20 |
| Move part of a stack | Aim at a CHEST in build mode and press SELECT. Up stores the selected hotbar item, down takes the item in the chest. Left and right adjust by one, L and R by ten. Triangle switches between one and the maximum that fits. Cross confirms once. Square opens the pack and Circle closes the panel. Only the host can open this panel in a room |
| Attack | Left while exploring |
| Race 100 m | Highlight FLIGHT TEST and press △. Survival requires a SAIL and consumes one BOOST per burst |
| Resume a race | Save during flight to keep your start point, time, remaining boost and best result for this world |
| Local co-op in PPSSPP | Pause on RESUME. Both players must use the same play style. □ hosts, △ searches, up/down selects an island, × joins, START leaves |

**Survival co-op (TEAM)** shares the host’s pack with everyone who joins. Open a room only with trusted players nearby. Guests can spend resources, craft and eat. HP, hunger and the hotbar are personal. Only the host equips tools and armor. If the host dies, anyone can recover the pack. A guest’s death leaves the pack in place. The world keeps running while you browse the pack. START crafts in the pack. Close it with ○ before using START to leave. The host can save manually after leaving. Guest progress in the room is temporary.

If a chest or pipe empties while you hold L in a room, release L and press it again after you see the empty container. When a delivery changes the displayed stack, the host ignores an outdated transfer request. Check the new quantity before pressing up again.

If **STOCK CHANGED** appears in the chest panel, the counts are live. The last successful transfer stays visible until the next input. Press Up to store or Down to take, choose the quantity again starting at one, then press Cross. If the target itself changed, close the panel and aim again.

When you join a host on the same island, FarCraft can reuse nearby terrain that neither player has changed. It checks for updates between rows of distant terrain. Build with `FC_ROOM_LOAD=full ./tools/setup/demo.sh 7` to compare a full rebuild.

The island list shows up to four nearby hosts. Match the four-digit room number with your host. Each ad hoc room supports one host and up to three guests. Use only with trusted peers. Guest edits stay with the host. On compatible versions, SPACE BLOCKED warns when another player's body crosses into the cell you are aiming at. After a disconnection, the guest checks whether the returning host supports this preview. With older versions or a missed reply, a green outline can still appear in an occupied cell. The host always checks placement. If the host stops responding, REJOIN keeps the last received view visible while the game waits for the same host. Press START to leave. Guests return to their own island on exit. While LOADING ISLE shows the progress of terrain generation, updates from the host continue. Press START to cancel. The PSPLink build excludes the room. On isolated loopback, four PPSSPP players placed, removed and replaced blocks on the same wall. Only the host can ride a passenger cart. Physical multiplayer is untested.

## Verify without a console

```bash
source tools/setup/env.sh
(cd engine && cargo test --locked --release)
python3 -m unittest discover -s tests -v
cargo run --manifest-path engine/Cargo.toml --locked --release --example foundry
cargo run --manifest-path engine/Cargo.toml --locked --example crew
python3 tools/automation/check_demo.py
unshare --user --map-root-user --net python3 tools/automation/check_adhoc.py
python3 tools/automation/check_saves.py --changes 65536
python3 tools/automation/run_benchmark.py --target ppsspp --scenario glide --mode high --duration 5 --repeat 3
```

Run `cargo run --locked --manifest-path engine/Cargo.toml --example first_materials` on PC to mine, craft a pick and return to the surface on all six islands, with and without a reload. Run `python3 tools/automation/check_demo.py --group first_tools` to start empty-handed on island 8111, mine materials, build a kiln, craft a pipe, climb out and reload the save in PPSSPP. Use `--group shafts` to resume the six PC mining saves in PPSSPP and check the return trip. Add `--shaft-seed 7` to run a single island. Use `--group replacement` to finish wearing out a pick on island 8111, craft another underground and climb back out. To repeat a test with the same package, add `--reuse-pbp` followed by the SHA-256 printed on the PBP line.

The full replay suite drives the normal PBP through building, saving, relaunching, loading, flight and exit. Run `python3 tools/automation/check_demo.py --group fauna` to compare a save with 48 moving animals against the PC simulation. Use `--group yard` to reload falling sand and gravel alongside 96 item stacks. Use `--group chest` for partial stacks and a kiln restart. Use `--group den` to inspect the upper floor of a working trap tower with power, light or a wall blocking spawns. Use `--group natural_trap` to resume a naturally spawned animal mid-fall and collect its drop from a chest. Use `--group swim` to surface in build mode. With `--group dive`, leave build mode, hold R to surface and release it to sink. Use `--group current` to drift across a chunk boundary in a prepared channel. All three runs check the entire save against PC playback. Use `--group machine` to inspect stone cutters and a reaper, and `--group unload` to restart one full production line at a time. Use `--group kiln` to check active, full and empty kilns against PC saves and inspect the meter with FFmpeg. With `--group warehouse`, 1,024 idle pipes and ejectors share the island with a working conveyor and kiln. Empty devices wake on incoming stock. Use `--group sorting` to redirect a filter with 1,024 blocked lines nearby. Loaded conveyors wait for a free slot or a route change. Set `FC_DEPOT_POLICY=poll` with either warehouse or sorting to restore periodic checks. Results stay in `results/`. The original Rust and C++ probes are available with `--scenario hello --language rust` or `--language cpp`. The PSP go ran 100 consecutive one-second Rust triangle probes. Emulator timing cannot establish console performance.

[Roadmap](ROADMAP.md) · [Progress](docs/development/status.md) · [Rendering experiments](docs/benchmarks/60fps.md) · [Automation](docs/benchmarks/foundry.md) · [Measurements](docs/benchmarks/scoreboard.md) · [Experiments](docs/benchmarks/experiments.md) · [Hardware tests](docs/benchmarks/phase-0.md) · [Known issues](docs/development/known-issues.md) · [Changelog](CHANGELOG.md)

## License

[MIT](LICENSE) © 2026 yoshiko-kulala. See [third-party notices](THIRD_PARTY_NOTICES.md) for SDKs, libraries and tools.
