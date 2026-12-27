#!/bin/sh
# Builds the program for a phone as the App Store gets it. Runs on a Mac with
# Xcode and Rust's target aarch64-apple-ios.
#
#     sh apps/parties-ios/build.sh
#
# Beside the usual release build it does two things, for this build alone:
#
# - The debug information goes into a folder of its own, parties-ios.dSYM, and
#   out of the program, as for the client for macOS
#   (docs/architecture/11-quality-and-release.md, section 5.8). A crash report
#   of the App Store cannot be read without it.
# - A program names the source file of every place that can fail, with the
#   folders of the computer it was built on and so with the name of its user.
#   Those folders get short names, as in the client for Android
#   (apps/parties-android/build.ps1).
#
# The program and the folder are where cargo puts them: target/aarch64-apple-ios/release.
set -eu

fail() {
    echo "build.sh: $1" >&2
    exit 1
}

[ $# = 0 ] || fail "it takes no arguments"
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
IPHONEOS_DEPLOYMENT_TARGET=$(plutil -extract MinimumOSVersion raw apps/parties-ios/res/Info.plist)
export IPHONEOS_DEPLOYMENT_TARGET

built=${CARGO_TARGET_DIR:-$root/target}
sysroot=$(rustc --print sysroot)
# Neither compiler takes a path with a space in it this way.
case $HOME$root$built$sysroot${CARGO_HOME-} in
*[[:space:]]*) fail "a folder it builds in has a space in its path" ;;
esac
# Where two fit the last one counts, for both compilers. The repository has a name too: without one
# dsymutil leaves everything of ours out of the debug information, and says nothing of it (tried).
for name in "$HOME=/home" "$root=/parties" "${CARGO_HOME:-$HOME/.cargo}=/cargo" "$sysroot=/rust" "$built=/target"; do
    RUSTFLAGS="${RUSTFLAGS-} --remap-path-prefix=$name"
    CFLAGS_aarch64_apple_ios="${CFLAGS_aarch64_apple_ios-} -ffile-prefix-map=$name"
    CXXFLAGS_aarch64_apple_ios="${CXXFLAGS_aarch64_apple_ios-} -ffile-prefix-map=$name"
done
export RUSTFLAGS CFLAGS_aarch64_apple_ios CXXFLAGS_aarch64_apple_ios
# It would hide RUSTFLAGS.
unset CARGO_ENCODED_RUSTFLAGS

CARGO_PROFILE_RELEASE_DEBUG=line-tables-only CARGO_PROFILE_RELEASE_SPLIT_DEBUGINFO=packed \
    CARGO_PROFILE_RELEASE_STRIP=debuginfo \
    cargo build --release -p parties-ios --bin parties-ios --target aarch64-apple-ios
