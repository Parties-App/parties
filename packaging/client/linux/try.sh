#!/usr/bin/env bash
# Tries a package of the client in a system that has nothing of it, and that is
# thrown away afterwards: a container, or a folder with a system of its own.
#
#   try.sh install <package>                 as root
#   try.sh run <package> <folder>            with pictures of the window in <folder>
#   try.sh remove <package>                  as root; not for an AppImage
#
# In Debian 12, Ubuntu 24.04 and Fedora. `run` starts the client as a user
# does, with the sound and the keyring of the system: never where somebody
# works. Its window is on an X server without a screen. `HOME` is the same for
# all three, and whoever runs them can write there without the rights of root:
# the keyring has to.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
step=${1:?install, run or remove}
package="$(readlink -f "${2:?the package is missing}")"
kind="${package##*.}"

display=47
keyring=/opt/keyring
link='parties://voice.example.org:7800/j/7KQ2M-9X01T#h=wHKbXBP-AmMUZKp0amHsnA'
desktop_file=/usr/share/applications/org.parties.client.desktop
# What the client opens while it runs, so that no package tool asks for it.
opened=(
    libX11.so.6 libX11-xcb.so.1 libXcursor.so.1 libXi.so.6 libdbus-1.so.3
    libvulkan.so.1 libxkbcommon.so.0 libxkbcommon-x11.so.0
)

fail() {
    echo "FAILED: $1" >&2
    exit 1
}

command -v find > /dev/null || fail "find is not installed, and nothing would look for what is left behind"

has_library() {
    ldconfig -p | grep -F "$1 (libc6,x86-64" > /dev/null
}

# What carries our name outside of the folders of this trial and of the user. Put
# it into a variable first: only so an error of `find` ends the script.
ours() {
    find / -xdev \( -path /proc -o -path "$HOME" -o -path "$here" -o -path "${package%/*}" \) -prune \
        -o -iname '*parties*' -print
}

# ----- install -----

tools() {
    if command -v dnf > /dev/null; then
        dnf install -y -q --setopt=install_weak_deps=False xorg-x11-server-Xvfb dbus-daemon desktop-file-utils \
            glib2 gnome-keyring mesa-vulkan-drivers procps-ng python3
        install -D -t "$keyring/usr/bin" /usr/bin/gnome-keyring-daemon
        return
    fi
    apt-get install -y -qq --no-install-recommends xvfb dbus dbus-daemon desktop-file-utils libglib2.0-bin \
        mesa-vulkan-drivers procps python3 libgck-1-0 libgcr-base-3-1 libcap-ng0
    # Without what it depends on: that is GTK, which brings the libraries that
    # a package or the AppImage may have forgotten.
    (cd /tmp && apt-get download -qq gnome-keyring && dpkg-deb --extract gnome-keyring_*.deb "$keyring")
}

install_it() {
    export DEBIAN_FRONTEND=noninteractive
    local found
    found="$(ours)"
    [ -z "$found" ] || fail "something of the client is here already: $found"
    case $kind in
        deb)
            apt-get update -qq
            # Only what the package asks for, to see that it asks for enough.
            apt-get install -y -qq --no-install-recommends "$package"
            ;;
        rpm) dnf install -y -q --setopt=install_weak_deps=False "$package" ;;
        AppImage)
            apt-get update -qq
            apt-get install -y -qq --no-install-recommends libx11-6 libx11-xcb1 libvulkan1 libstdc++6
            ;;
    esac
    if [ "$kind" = AppImage ]; then
        tools
        (cd /tmp && rm -rf squashfs-root && "$package" --appimage-extract 'usr/lib/*' > /dev/null)
        for library in $(ls /tmp/squashfs-root/usr/lib); do
            if ! has_library "$library"; then
                echo "only in the AppImage: $library"
            elif [[ " ${opened[*]} " == *" $library "* ]]; then
                fail "$library is in the system: the AppImage would not be missed"
            else
                echo "in the AppImage, and in the system for the X server of this trial: $library"
            fi
        done
    else
        for library in "${opened[@]}"; do
            has_library "$library" || fail "the package does not ask for $library"
        done
        echo "the package brought all of: ${opened[*]}"
        parties --version
        tools
        desktop-file-validate "$desktop_file"
    fi
}

# ----- run -----

# without_rights <command>...: as root, without what lets root do anything
without_rights() {
    setpriv --inh-caps=-all --bounding-set=-all "$@"
}

# Those that run. One that has ended stays in the list of processes until its
# parent asks after it, and the first process of a container of GitHub, which
# is the parent of what a desktop starts, never asks.
client() {
    pgrep -x --runstates D,R,S,T parties || true
}

# For the message of a failure: with those that ended, which have a Z.
processes() {
    ps -C parties -o pid=,ppid=,stat=,args= || echo none
}

# look <name of the picture>: until the window is there
look() {
    python3 "$here/look.py" "$display" parties "$pictures/$1.png" || fail "$1: there is no window"
    [ "$(client | wc -l)" = 1 ] || fail "$1: there is not one client: $(processes)"
}

end_the_client() {
    kill "$(client)"
    for _ in $(seq 20); do
        [ -n "$(client)" ] || return 0
        sleep 1
    done
    fail "the client does not end: $(processes)"
}

# The program that opens links after a start, as the client wrote it.
names_itself() {
    grep -Fx "TryExec=$1" "$HOME/.local/share/applications/org.parties.client.links.desktop" ||
        fail "the client names another program than $1 for links"
}

libraries_of_the_client() {
    echo "libraries the client has open:"
    awk '$NF ~ /\.so/ { print "  " $NF }' "/proc/$(client)/maps" | sort -u
}

run_package() {
    # Before the first start only the package can say who opens links.
    handlers="$(gio mime x-scheme-handler/parties)"
    [[ $handlers == *org.parties.client.desktop* ]] || fail "the desktop has nobody for links: $handlers"
    gio open "$link"
    look link
    first="$(client)"
    tr '\0' ' ' < "/proc/$first/cmdline" | grep -F "$link" || fail "the client did not get the link"
    [ "$(readlink "/proc/$first/exe")" = /usr/bin/parties ] || fail "another program runs"
    libraries_of_the_client
    names_itself /usr/bin/parties
    gio open "$link"
    sleep 5
    [ "$(client)" = "$first" ] || fail "it was client $first, and after a second link it is: $(processes)"
    end_the_client
    gio launch "$desktop_file"
    look menu
    end_the_client
}

run_appimage() {
    rm -f "$HOME/.local/share/applications/org.parties.client.links.desktop"
    "$package" "${@:2}" > "$pictures/$1.log" 2>&1 &
    look "$1"
    exe="$(readlink "/proc/$(client)/exe")"
    echo "it runs as $exe"
    libraries_of_the_client
    for library in /tmp/squashfs-root/usr/lib/libxkbcommon-x11* /tmp/squashfs-root/usr/lib/libXcursor*; do
        grep -F "${exe%/bin/parties}/lib/$(basename "$library")" "/proc/$(client)/maps" > /dev/null ||
            fail "$(basename "$library") is not the one of the AppImage"
    done
    names_itself "$package"
    end_the_client
}

session() {
    # It wants to lock memory, which a container refuses, and ends when it
    # cannot give the rights of root up. A copy asks for nothing, and here it
    # has nothing to give up.
    cp "$keyring/usr/bin/gnome-keyring-daemon" /tmp/keyring-daemon
    printf trial | without_rights /tmp/keyring-daemon --unlock --components=secrets > /dev/null
    # The client does not start without it, and it is on the bus a moment later.
    gdbus wait --session --timeout 20 org.freedesktop.secrets
    if [ "$kind" != AppImage ]; then
        run_package
        return
    fi
    run_appimage unpacked --appimage-extract-and-run
    if [ -c /dev/fuse ]; then
        run_appimage mounted
    else
        echo "not tried: the AppImage mounted, for want of FUSE"
    fi
}

run_it() {
    mkdir -p "$pictures" "$HOME" /tmp/.X11-unix
    # In a container job of GitHub it is of somebody else, and in Fedora nobody
    # may write to /root.
    without_rights test -w "$HOME" || fail "the keyring could not write to HOME, $HOME"
    unset DISPLAY WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS
    Xvfb ":$display" -screen 0 1600x1000x24 -nolisten tcp > "$pictures/xvfb.log" 2>&1 &
    trap 'kill %1' EXIT
    sleep 2
    DISPLAY=":$display" dbus-run-session -- bash "$here/try.sh" session "$package" "$pictures"
}

# ----- remove -----

remove_it() {
    local found
    case $kind in
        deb) DEBIAN_FRONTEND=noninteractive apt-get remove -y -qq parties ;;
        rpm) dnf remove -y -q parties ;;
        *) fail "an AppImage is not installed" ;;
    esac
    found="$(ours)"
    [ -z "$found" ] || fail "this was left behind: $found"
    [ -d "$HOME/.local/share/Parties" ] || fail "the data of the user is gone"
    [ -f "$HOME/.local/share/applications/org.parties.client.links.desktop" ] ||
        fail "the file of the client in the folder of the user is gone"
    if gio open "$link" 2> /dev/null; then
        fail "something still opens links"
    fi
    echo "nothing of the package is left; the data of the user is there"
}

pictures=${3:-}
case $step in
    install) install_it ;;
    run) pictures="$(realpath -m "${3:?the folder for the pictures is missing}")" && run_it ;;
    session) session ;;
    remove) remove_it ;;
    *) fail "install, run or remove, and not $step" ;;
esac
