#!/usr/bin/env bash
# Makes the packages of the client for Linux on x86-64 out of one build:
#
#   Parties-<version>-linux-x86_64.AppImage, .deb and .rpm
#
#   packages.sh <version> [<folder for the packages>]     `dist` without one
#
# It builds nothing. In Debian 12, whose C library is the oldest the packages
# are for, from the root of the repository:
#
#   apt-get install build-essential curl file cmake nasm python3 patchelf desktop-file-utils \
#     libxcursor1 libxi6 libxkbcommon-x11-0
#   cargo install cargo-deb --version 3.8.0 --locked
#   cargo install cargo-generate-rpm --version 0.21.1 --locked
#   python3 .github/scripts/set_version.py <version>
#   CARGO_PROFILE_RELEASE_DEBUG=line-tables-only RUSTFLAGS="-C link-arg=-Wl,--build-id=sha1" \
#     cargo build --release --locked -p parties-desktop
#   cargo run --locked -p parties-release -- licences client --out target/licences
#
# The debug information goes to `symbols/`, for whoever reads crash reports. The
# metadata of the .deb and the .rpm is in apps/parties-desktop/Cargo.toml.
set -euo pipefail

version=${1:?the version is missing}
out=${2:-dist}
here=packaging/client/linux
program=target/release/parties

said="$("$program" --version)"
if [ "$said" != "Parties $version" ]; then
    echo "$program is not version $version: it says $said" >&2
    exit 1
fi
desktop-file-validate "$here/org.parties.client.desktop"
sh packaging/server/linux/debug-files.sh symbols "$program"

mkdir -p "$out"
file="$out/Parties-$version-linux-x86_64"
# `~` sorts below the end of a version for both, so a test version is older
# than the version it is for. The files keep the hyphen: GitHub changes a name
# with a `~` in it.
numbered="$(sed 's/-/~/' <<< "$version")"
cargo deb -p parties-desktop --no-build --no-strip --deb-version "$numbered-1" --output "$file.deb"
cargo generate-rpm -p apps/parties-desktop --output "$file.rpm" \
    --set-metadata "version = \"$(tr - _ <<< "$numbered")\""
bash "$here/appimage.sh" "$program" "$file.AppImage"
ls -l "$out"
