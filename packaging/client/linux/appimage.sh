#!/usr/bin/env bash
# Makes the AppImage of the client: appimage.sh <program> <file to make>
# Called by packages.sh, in Debian 12 with what that names.
set -euo pipefail

program=$1 image=$2
here=packaging/client/linux
work=target/appimage
app="$work/Parties.AppDir"

# Of the releases of the project AppImage. The runtime is what an AppImage
# begins with; this one needs no libfuse2. Its licence speaks of what is
# compiled into it, and goes along.
tool_url=https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage
tool_sha=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
runtime_url=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
runtime_sha=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
licence_url=https://raw.githubusercontent.com/AppImage/type2-runtime/20251108/LICENSE
licence_sha=aa154fc9070614bbe7921f89db11efd1dba7a1f3a41685958110e2230f9c0ca1

# The libraries the client opens while it runs that a desktop may lack, and
# what they need themselves.
carried=(
    libXcursor.so.1 libXext.so.6 libXfixes.so.3 libXi.so.6 libXrender.so.1
    libxcb-xkb.so.1 libxkbcommon-x11.so.0 libxkbcommon.so.0
)
# What comes from the system: the list of the project says that these belong
# into no AppImage (https://github.com/AppImageCommunity/pkg2appimage, the file
# excludelist). A library that is in neither list ends the build.
#
# Opened while it runs, and not carried either: libX11, libX11-xcb, and
# libvulkan, the loader, which finds the drivers of the system. The list does
# not name libvulkan. Nor does it name libdbus-1, which file dialogs are asked
# for with: every desktop has it, and it would bring libsystemd along.
of_the_system=(
    ld-linux-x86-64.so.2 libc.so.6 libdl.so.2 libgcc_s.so.1 libm.so.6
    libpthread.so.0 librt.so.1 libstdc++.so.6 libX11.so.6 libxcb.so.1
)

# fetch <address> <SHA-256> <file>: once, and again when what is there is another
# file. Nothing gets the name before it was looked at.
fetch() {
    if echo "$2  $3" | sha256sum --check --status 2> /dev/null; then
        return
    fi
    curl -fsSL --retry 3 -o "$3.part" "$1"
    echo "$2  $3.part" | sha256sum --check --quiet
    mv "$3.part" "$3"
}

needs() {
    readelf --dynamic --wide "$1" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p'
}

# carry <library>: into the AppImage, with its licence
carry() {
    local from package
    from="$(ldconfig -p | awk -v name="$1" '$1 == name && /x86-64/ { print $NF; exit }')"
    if [ -z "$from" ]; then
        echo "$1 is not installed" >&2
        exit 1
    fi
    from="$(readlink -f "$from")"
    install -m 644 "$from" "$app/usr/lib/$1"
    # Debian 12 still knows some files by the path without `/usr`.
    package="$(dpkg -S "$from" 2> /dev/null || dpkg -S "${from#/usr}")"
    package="${package%%:*}"
    install -D -m 644 "/usr/share/doc/$package/copyright" "$app/usr/share/doc/$package/copyright"
}

mkdir -p "$work"
fetch "$tool_url" "$tool_sha" "$work/appimagetool"
fetch "$runtime_url" "$runtime_sha" "$work/runtime"
fetch "$licence_url" "$licence_sha" "$work/runtime-licence"

rm -rf "$app"
install -D -m 755 "$here/AppRun" "$app/AppRun"
install -D -m 755 "$program" "$app/usr/bin/parties"
install -D -m 644 "$here/org.parties.client.desktop" "$app/usr/share/applications/org.parties.client.desktop"
for icon in "$here"/icons/*.png; do
    side="$(basename "$icon" .png)"
    install -D -m 644 "$icon" "$app/usr/share/icons/hicolor/${side}x$side/apps/org.parties.client.png"
done
install -D -m 644 "$here/icons/scalable.svg" "$app/usr/share/icons/hicolor/scalable/apps/org.parties.client.svg"
install -D -m 644 -t "$app/usr/share/doc/parties" LICENSE target/licences/THIRD-PARTY-NOTICES.txt
install -D -m 644 "$work/runtime-licence" "$app/usr/share/doc/appimage-runtime/copyright"
# What the tool and the programs that show AppImages look for.
cp "$app/usr/share/applications/org.parties.client.desktop" "$app/"
cp "$here/icons/256.png" "$app/org.parties.client.png"

mkdir "$app/usr/lib"
for library in "${carried[@]}"; do
    carry "$library"
done
# A path of the old kind (DT_RPATH) holds for what the libraries need as well.
patchelf --force-rpath --set-rpath '$ORIGIN/../lib' "$app/usr/bin/parties"

for file in "$app/usr/bin/parties" "$app"/usr/lib/*; do
    for library in $(needs "$file"); do
        if [[ " ${carried[*]} ${of_the_system[*]} " != *" $library "* ]]; then
            echo "$file needs $library: neither carried nor known to be on every desktop" >&2
            exit 1
        fi
    done
done

chmod +x "$work/appimagetool"
# Unpacked, since containers have no FUSE.
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$work/appimagetool" --no-appstream \
    --runtime-file "$work/runtime" "$app" "$image"
