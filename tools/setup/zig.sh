#!/usr/bin/env bash
# Optional compiler experiment. Keep upstream source and build output private.
set -euo pipefail
source "$(dirname "$0")/env.sh"
mkdir -p "$LOCAL"/{cache,zig,bin,src}
cd "$LOCAL"
version=0.18.0-dev.2036+f914f9f60
rev=1b43abfcf032777ecb4102533eef3110a2537014
sdk=src/zPSP-Dev-Zig-PSP
if [[ ! -e cache/zig.tar.xz ]]; then
    wget -q --show-progress -O cache/zig.tar.xz "https://ziglang.org/builds/zig-x86_64-linux-$version.tar.xz"
fi
if [[ ! -e cache/zPSP-Dev-Zig-PSP.tgz ]]; then
    wget -q -O cache/zPSP-Dev-Zig-PSP.tgz "https://codeload.github.com/zPSP-Dev/Zig-PSP/tar.gz/$rev"
fi
sha256sum -c - <<'DIGESTS'
58da677df5653d1b00c63a86d029736ab510c86246b65f9257b1ee26e8c2f66f  cache/zig.tar.xz
2c247e114f4a31e01ca127fa51bdfccfaae69b8e23281efb686898aeeefa56b9  cache/zPSP-Dev-Zig-PSP.tgz
DIGESTS
if [[ ! -x zig/zig ]]; then tar xJf cache/zig.tar.xz -C zig --strip-components=1; fi
[[ $(zig/zig version) == "$version" ]]
ln -sfn ../zig/zig bin/zig
mkdir -p "$sdk"
if [[ ! -f "$sdk/.adapted" ]]; then
    tar xzf cache/zPSP-Dev-Zig-PSP.tgz -C "$sdk" --strip-components=1
    # Compiler changes between the SDK's minimum dev snapshot and this one.
    find "$sdk"/{src,tools,examples} -name '*.zig' -exec sed -i -E \
        's/\bpacked (struct|union)/bitpack \1/g;s/\.readAlloc\(/.readAllocAll(/g' {} +
    sed -i '/    .netAccept = netAccept,/d; /        .net_read =>/i\        .net_accept => |o| return .{ .net_accept = netAccept(null, o.socket_handle, o.options) catch |err| switch (err) { error.Canceled => return error.Canceled, else => |e| e } },' "$sdk/src/utils/Io.zig"
    touch "$sdk/.adapted"
fi
export ZIG_GLOBAL_CACHE_DIR=$LOCAL/cache/zig
cd "$sdk"
zig build -j3 -Doptimize=small
test -s zig-out/bin/hello_world/app.prx
test -s zig-out/bin/hello_world/EBOOT.PBP
