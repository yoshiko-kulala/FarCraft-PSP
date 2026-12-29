#!/usr/bin/env bash
# Ubuntu 24.04 amd64. No sudo, shell profile changes, or global rustup overrides.
set -euo pipefail
umask 077
source "$(dirname "$0")/env.sh"
cd "$ROOT"
[[ $(dpkg --print-architecture) == amd64 && $(. /etc/os-release; echo "$ID:$VERSION_ID") == ubuntu:24.04 ]] ||
    { echo "Ubuntu 24.04 amd64 専用です" >&2; exit 1; }
mkdir -p "$LOCAL"/{bin,cache,src,hostfs}
cache=$LOCAL/cache

fetch() {
    local file=$cache/$1 url=$2 digest=$3
    if ! echo "$digest  $file" | sha256sum --status -c -; then
        wget -q --show-progress -T 45 -t 3 -O "$file.part" "$url"
        echo "$digest  $file.part" | sha256sum -c -
        mv "$file.part" "$file"
    fi
}

source_archive() {
    local name=${1//\//-}
    fetch "$name.tgz" "https://codeload.github.com/$1/tar.gz/$2" "$3"
    if [[ ! -f $LOCAL/src/$name/.revision ]]; then
        mkdir -p "$LOCAL/src/$name"
        tar xzf "$cache/$name.tgz" --strip-components=1 -C "$LOCAL/src/$name"
        echo "$2" > "$LOCAL/src/$name/.revision"
    fi
    [[ $(cat "$LOCAL/src/$name/.revision") == "$2" ]]
}

host_tools() (
    mkdir -p "$cache/debs"
    cd "$cache/debs"
    packages=(gcc g++ cpp-13-x86-64-linux-gnu make cmake ninja-build pkg-config
              libusb-1.0-0-dev libusb-1.0-0 libreadline-dev libreadline8t64
              libjansson-dev libjansson4 libpng-dev libpng16-16t64 zlib1g-dev
              libgmp-dev libmpfr-dev libmpc-dev)
    if [[ ! -f /usr/include/stdio.h ]]; then packages+=(libc6-dev linux-libc-dev); fi
    # Include already-installed -dev packages so the pkg-config sysroot is coherent.
    apt-get -s --no-install-recommends install "${packages[@]}" > plan.txt
    awk '/^Inst /{print $2}' plan.txt > deps.txt
    printf '%s\n' "${packages[@]}" >>deps.txt
    sort -u deps.txt | xargs -r apt-get download
    for file in *.deb; do dpkg-deb -x "$file" "$LOCAL/sys"; done
    ln -sfn ../sys/usr/bin/gcc "$LOCAL/bin/cc"
    touch "$LOCAL/sys/.ready"
)
if [[ ! -f $LOCAL/sys/.ready ]]; then host_tools; fi

fetch pspdev.tar.gz https://github.com/pspdev/pspdev/releases/download/v20261203/pspdev-ubuntu-latest-x86_64.tar.gz \
    31a0ce300f9d8551fb0687a6272459216015dbdfabc2ecbfddb1ac4ce1e7d6b0
if [[ ! -x $PSPDEV/bin/psp-g++ ]]; then tar xzf "$cache/pspdev.tar.gz" -C "$LOCAL"; fi
grep -q '^pspsdk 6958d673dc3f52e90c52e8f45ab079ec2941a04a ' "$PSPDEV/build.txt"

fetch PPSSPP.AppImage https://github.com/hrydgard/ppsspp/releases/download/v2.0.2/PPSSPP-v2.0.2-anylinux-x86_64.AppImage \
    39c8fbfa9f36794d92f674213e02c5c5ba3a3accab1cb72c6c7c1eb4f2887298
if [[ ! -x $LOCAL/squashfs-root/bin/PPSSPPHeadless ]]; then
    chmod +x "$cache/PPSSPP.AppImage"
    (cd "$LOCAL"; "$cache/PPSSPP.AppImage" --appimage-extract >/dev/null)
fi

source_archive pspdev/psplinkusb 48569aaabd685356cefe653d0b54d62d5b892f5f \
    81898d80b9bbcda08e4ff887d6f17f2b7b8ea4c867530845c9f3810459429aa8
(
    cd "$LOCAL/src/pspdev-psplinkusb"
    if [[ ! -f release/psplink/EBOOT.PBP ]]; then make -f Makefile.psp release; fi
    make -C tools/remotejoy
    export PKG_CONFIG_SYSROOT_DIR=$LOCAL/sys CPATH=$HOST/include:$HOST/include/x86_64-linux-gnu
    make -C usbhostfs_pc
    make -C pspsh -j4
    make -C mcp -j4
    make -C mcp check
    install -m755 mcp/psplink-mcp pspsh/pspsh usbhostfs_pc/usbhostfs_pc "$LOCAL/bin/"
)

source_archive overdrivenpotato/rust-psp dced052df3a85cdd2de18f15d8bfbf809129c766 \
    f65994d0231874671b0d8c3f6b3a6bb9ab373fe7330d8b14fb238b4699d5b2f8
if [[ ! -x $CARGO_HOME/bin/rustup ]]; then
    fetch rustup-init https://static.rust-lang.org/rustup/archive/1.29.4/x86_64-unknown-linux-gnu/rustup-init \
        dd881cd289f588cae10e098b675fe77e2dc66cba7246a2ef2381f33a0f363c13
    chmod +x "$cache/rustup-init"
    "$cache/rustup-init" -y --default-toolchain none --profile minimal --no-modify-path
fi
channel=$(python3 -c 'import tomllib;print(tomllib.load(open("rust-toolchain.toml","rb"))["toolchain"]["channel"])')
rustup toolchain install "$channel" --profile minimal --component rust-src,rustfmt --no-self-update
if [[ ! -x $CARGO_HOME/bin/cargo-psp ]]; then
    cargo install --locked --path "$LOCAL/src/overdrivenpotato-rust-psp/cargo-psp"
fi
rustc --print target-list | grep -x mipsel-sony-psp
"$ROOT/tools/setup/build.sh" cpp ppsspp
"$ROOT/tools/setup/build.sh" rust ppsspp
