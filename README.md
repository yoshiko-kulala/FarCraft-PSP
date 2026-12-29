# FarCraft PSP

[日本語](README.ja.md) · [Development setup (ja)](docs/development/setup.md) · [PSP go guide (ja)](docs/hardware/psp-go.md)

Explore the Tideglass islands on a PlayStation Portable. Walk through forests, glide over river valleys, and build with a nine-slot hotbar. New islands include palm-lined beaches, twin desert spires and mineral veins below the caves. FarCraft PSP is an original Rust voxel sandbox demo for the 64 MB PSP-2000, PSP-3000 and PSP go.

The demo runs in PPSSPP. A PSP go booted the demo from the XMB and displayed terrain. Short PSPLink runs exercised walking, gliding, building and in-memory save recovery. A five-second flight at 200 m altitude and 30 m/s with a 512 m horizon averaged 29.08 fps on that PSP go. File recovery was tested on the host and in PPSSPP. Saving to the PSP go’s internal storage remains unverified. No firmware, game assets or prebuilt executables are included.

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

On a PSP go in USB storage mode, identify the internal **SS** volume with `lsblk -o NAME,MODEL,SIZE,FSTYPE,MOUNTPOINT`. Set `MOUNT` to its mount point and run `python3 tools/device/install_link.py "$MOUNT" --demo`. The installer verifies the device and files, and stops if the folder exists. Safely eject the volume, leave USB storage mode, then open **Game → System Storage → FarCraft PSP**. PSPLink is optional for normal play.

## Controls

| Action | PSP controls |
|---|---|
| Move, look around | Analog stick, □ / ○ left and right, △ / × up and down |
| Run, jump | L, R |
| Glide, fold wings | D-pad up. Steer with the stick, boost with R, brake with L |
| Build, return to exploration | D-pad down. Left / right select a material. Hold L to remove or R to place |
| Pause, see controls | START. Use up / down to select, × to confirm |
| Free flight | Choose FREE FLIGHT. R rises, L descends outside build mode |
| Backpack | SELECT while building. Choose with D-pad, rotate with △, assign to the active slot with ×, cancel with ○ |
| Debug overlay | SELECT while exploring |
| Invert vertical look | Pause, highlight LOOK SPEED and press △ |
| Exit | START, up, × |

**Save manually before exiting.** In the pause menu select SAVE WORLD. Wait for SAVED AND VERIFIED. On the next launch select WORLD, choose a slot with ← / → and press × twice. Loading discards unsaved changes. The demo keeps two generations in `PSP/FARCRAFT_DEV/` on internal storage when available, otherwise on the memory stick. Each of the three slots has its own two generations. In WORLD, press △ to cycle through six seeds and □ twice to start in an empty slot. Save to keep the new island. The current limit is 65,536 changed cells.

FLIGHT TEST runs a separate five-second route at 200 m altitude and 30 m/s with a 512 m horizon. Use external power, supervise the console and stop with START if necessary. Check battery and temperature before any device test. Water is static and distant terrain omits player edits until the detailed chunks return.

## Verify without a console

```bash
source tools/setup/env.sh
(cd engine && cargo test --locked --release)
python3 -m unittest discover -s tests -v
python3 tools/automation/check_demo.py
python3 tools/automation/check_saves.py --changes 65536
python3 tools/automation/run_benchmark.py --target ppsspp --scenario glide --mode high --duration 5 --repeat 3
```

The replay drives the normal PBP through building, saving, relaunching, loading, flight and exit. Results stay in `results/`. The original Rust and C++ probes are available with `--scenario hello --language rust` or `--language cpp`. The PSP go ran 100 consecutive one-second Rust triangle probes. Emulator timing cannot establish console performance.

[Roadmap](ROADMAP.md) · [Progress](docs/development/progress.md) · [Measurements](docs/benchmarks/scoreboard.md) · [Experiments](docs/benchmarks/experiments.md) · [Hardware tests](docs/benchmarks/phase-0.md) · [Known issues](docs/development/known-issues.md) · [Changelog](CHANGELOG.md)

## License

[MIT](LICENSE) © 2026 yoshiko-kulala. See [third-party notices](THIRD_PARTY_NOTICES.md) for SDKs, libraries and tools.
