# FarCraft PSP third-party notices

The [MIT license](LICENSE) covers FarCraft PSP's own code and documentation.
This repository distributes source, build recipes and Cargo lockfiles. The
installer downloads external software into an ignored local directory.
It does not add SDK source trees, prebuilt archives, firmware, game assets
or linked binaries to this repository.

## PSP application dependencies

| Component | License and scope |
|---|---|
| [PSPSDK](https://github.com/pspdev/pspsdk/blob/6958d673dc3f52e90c52e8f45ab079ec2941a04a/LICENSE) | Three-clause BSD-style terms for the SDK, including the GU, GUM and debug libraries. See the [separate terms for PrxEncrypter](https://github.com/pspdev/pspsdk/tree/6958d673dc3f52e90c52e8f45ab079ec2941a04a/tools/PrxEncrypter). The probes use unencrypted PRX files. |
| [Newlib](https://github.com/pspdev/newlib/blob/2a0f1a4496dca7369475764b7955b30ada3df773/COPYING.NEWLIB) | The C/C++ runtime contains files under multiple licenses. Consult the file-level notices and COPYING.NEWLIB for linked objects. |
| [GCC runtime](https://www.gnu.org/licenses/gcc-exception-3.1.html) | GPL with the GCC Runtime Library Exception for applicable runtime files. |
| [rust-psp](https://github.com/overdrivenpotato/rust-psp/blob/dced052df3a85cdd2de18f15d8bfbf809129c766/LICENSE) | MIT, copyright © 2020 Marko Mijalkovic. The upstream license also retains PSPSDK notices. The SDK links its own bundled libunwind archive. Check the [upstream build inputs](https://github.com/overdrivenpotato/rust-psp/tree/dced052df3a85cdd2de18f15d8bfbf809129c766/libunwind) and [LLVM libunwind notices](https://github.com/llvm/llvm-project/blob/main/libunwind/LICENSE.TXT) before packaging that archive. |
| [Rust](https://github.com/rust-lang/rust/blob/master/COPYRIGHT) | MIT or Apache-2.0, with additional component notices. The PSP build compiles core, alloc, compiler builtins and panic support. |

The following dependencies are recorded in the [probe](experiments/rust/Cargo.lock),
[engine](engine/Cargo.lock) and [PSP app](app/Cargo.lock) lockfiles.
License expressions come from the resolved package manifests. The list includes
procedural macros and build-time dependencies.

| Crates | Declared license |
|---|---|
| bitflags 2.13.3, paste 1.0.15, proc-macro2 1.0.113, quote 1.0.47, rustversion 1.0.23, syn 3.0.12 | MIT OR Apache-2.0 |
| libm 0.2.16 | MIT |
| num_enum and num_enum_derive 0.7.7 | BSD-3-Clause OR MIT OR Apache-2.0 |
| unicode-ident 1.0.27 | (MIT OR Apache-2.0) AND [Unicode-3.0](https://www.unicode.org/license.txt) |
| unstringify 0.1.4 | Zlib OR MIT OR Apache-2.0 |

## Separately installed tools

- [PSPDEV](https://github.com/pspdev/pspdev/releases/tag/v20261203) contains tools with distinct licenses.
  [cargo-psp](https://github.com/overdrivenpotato/rust-psp/blob/dced052df3a85cdd2de18f15d8bfbf809129c766/cargo-psp/Cargo.toml) is MIT.
- [PSPLink, usbhostfs_pc, pspsh, RemoteJoy and the MCP server](https://github.com/pspdev/psplinkusb/blob/48569aaabd685356cefe653d0b54d62d5b892f5f/LICENSE)
  use the upstream three-clause BSD license. The device installer copies the
  full upstream license together with the locally built PSPLink files.
  Host tools use [libusb](https://github.com/libusb/libusb/blob/master/COPYING)
  (LGPL-2.1 or later), [Readline](https://www.gnu.org/software/readline/)
  (GPLv3), [Jansson](https://github.com/akheron/jansson/blob/master/LICENSE)
  (MIT) and [libpng](https://github.com/pnggroup/libpng/blob/libpng16/LICENSE)
  (libpng license).
- [PPSSPP v2.0.2](https://github.com/hrydgard/ppsspp/blob/v2.0.2/LICENSE.TXT)
  is a separate GPLv2 emulator with its own additional notices.
- Optional [Zig](https://ziglang.org/) and
  [Zig-PSP](https://github.com/zPSP-Dev/Zig-PSP/blob/1b43abfcf032777ecb4102533eef3110a2537014/LICENSE)
  are MIT-licensed. Zig-PSP also includes PSPSDK and rust-psp notices.
  The optional setup script adapts the downloaded SDK to a pinned Zig snapshot.

## Before distributing binaries

Recheck the exact linked objects and versions for each target. Include the
applicable copyright, permission and disclaimer texts with the distribution.
Review source availability obligations separately if distributing GPL or LGPL
tools. This inventory covers the source repository. It is not a complete
license bundle for a binary release.

[FFmpeg](https://ffmpeg.org/legal.html) is an optional external tool for encoding local
silent demo recordings and converting PNGs for the terrain preview.
Licensing depends on its build options. The Ubuntu 24.04 binary used for testing
includes GPL components and is not distributed here.

## Rendering research

[CrossCraft](https://github.com/CrossCraft/CrossCraft) (GPL-2.0) and
[Aether](https://github.com/AetherEngine/Aether) were read to compare
rendering architectures. No source, binaries or assets from those projects
are included or linked. See the [research notes](docs/research/crosscraft-analysis.md).

## Ad hoc transport

The PBP uses the existing rust-psp dependency's network imports and MIPS
calling-convention adapters. PPSSPP remains an external test tool. The
repository contains no firmware modules, networking server binaries or
device configuration.
