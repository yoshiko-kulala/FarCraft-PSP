# FarCraft PSP

[日本語](README.ja.md) · [Development setup (ja)](docs/development/setup.md) · [Hardware guide (ja)](docs/hardware/psp-go.md)

FarCraft PSP is an independent voxel engine research project for the PlayStation Portable. Rust is the primary candidate, with C++ as a reference. The target devices are the 64 MB PSP-2000, PSP-3000 and PSP go.

The original C++ and Rust triangle probes remain regression tests. The Rust engine now draws seven fixed workloads and compares geometry formats in PPSSPP. Hardware results for the new workloads are pending.

[Development plan (ja)](docs/development/autonomous-plan.md) · [Progress (ja)](docs/development/progress.md) · [Benchmarks (ja)](docs/benchmarks/experiments.md)

## Run without a console

Use Ubuntu 24.04 x86-64 with Git, Python 3.12, wget and the standard Ubuntu package tools. Use a checkout path without spaces. The setup downloads SDKs and dependencies into `.local/` and leaves your global Rust toolchain and shell profile alone.

```bash
git clone https://github.com/yoshiko-kulala/FarCraft-PSP.git
cd FarCraft-PSP
./tools/setup/check_environment.sh
./tools/setup/install.sh
python3 -m unittest discover -s tests -v
python3 tools/automation/run_benchmark.py --target ppsspp --language rust --duration 2 --capture
python3 tools/automation/run_benchmark.py --target ppsspp --scenario ridge --mode i8 --duration 2 --capture
```

Switch to `--language cpp` for the PSPSDK probe. To build only, run
`./tools/setup/build.sh rust ppsspp 10`. The PRX and EBOOT.PBP are in
`build/rust/`. The headless emulator checks execution and rendering.
Use a console for performance measurements.

## Run on a PSP go

The device must already support running homebrew. This project does not install firmware. Read the [PSP go guide](docs/hardware/psp-go.md) before writing to storage.

1. Inspect and install the bundled udev rule for the active desktop user. Reload the rules before launching PSPLink.
2. In USB storage mode, verify the mount point of the internal **SS** volume. Run `python3 tools/device/install_link.py "$MOUNT"` with that mount point. The installer creates a new `PSP/GAME/PVLINK` directory and refuses to overwrite it.
3. Safely eject the volume, leave USB storage mode and launch PSPLink from System Storage. Leave the cable in place. Start `./tools/device/bridge.sh` in a separate terminal.
4. Close competing clients. Check the connection and run a short test with external power.

```bash
python3 tools/device/status.py --live
python3 tools/automation/run_benchmark.py --target psp --language rust --duration 10
```

Each run gets a new ID. Logs, JSON and CSV are saved under `results/`. The runner checks the binary, timing samples, module exit and free memory. It stops on errors. Never retry a launch or reset with an unknown outcome until you have checked the device. Keep the bridge on loopback and HostFS limited to its dedicated directory. Only run trusted builds.

## Results and scope

A PSP go completed **100 consecutive one-second Rust runs** with distinct PRX hashes and no manual intervention. These are VSync-paced triangle tests. Available memory varied with the launch path. See [measurement conditions and limitations](docs/benchmarks/phase-0.md) before comparing results.

[Roadmap](ROADMAP.md) · [Research notes](docs/research/engine.md) · [Troubleshooting](docs/troubleshooting/phase-0.md) · [Changelog](CHANGELOG.md)

## License

[MIT](LICENSE) © 2026 yoshiko-kulala. See [third-party notices](THIRD_PARTY_NOTICES.md) for SDKs, libraries and tools. No game source, commercial assets or firmware are bundled.
