#!/bin/sh
# Puts a built program together with its Info.plist, texts, icon, privacy
# manifest and the licences of what others made into Parties.app. Runs on a Mac with Xcode.
#
#     export IPHONEOS_DEPLOYMENT_TARGET=26.0
#     cargo build -p parties-ios --target aarch64-apple-ios-sim
#     sh apps/parties-ios/bundle.sh simulator \
#         target/aarch64-apple-ios-sim/debug/parties-ios target/ios
#
#     bundle.sh simulator|device PROGRAM FOLDER [LICENCES]
#
# LICENCES is the licences.json that belongs to the program, which this makes in
# target/ios/licences (for the simulator with --target aarch64-apple-ios-sim):
#
#     cargo run -p parties-release -- licences ios --out target/ios/licences
#
# Without it the application has no page with them, which is right for a trial
# and for nothing that is given to others.
#
# The version is the one of the workspace. A build for the App Store is given its
# own, and a number that is higher for each upload of this version:
#
#     PARTIES_VERSION=2.0.0 PARTIES_BUILD=1 sh apps/parties-ios/bundle.sh device ...
#
# Each is one to three numbers with dots between them, and either may be left
# out: the number of the build is the version then. PARTIES_VERSION changes the bundle
# alone. What the program says of itself was compiled in, so for a release
# .github/scripts/set_version.py puts the version into the workspace before the
# build. archive.sh refuses a program that says another version than its bundle.
#
# FOLDER/Parties.app is made anew. For the simulator it is signed ad hoc, which
# takes no identity; the entitlements are in the program (build.rs). For a
# phone it is not signed: no phone takes it before somebody has signed it with
# a profile of their own. Nothing here knows a team or an account.
#
# lurq needs nothing before the build since 0.87.0. A start in the simulator needs one line of wgpu-hal changed before the build:
# packaging/macos/patch-wgpu-hal.sh.
set -eu

fail() {
    echo "bundle.sh: $1" >&2
    exit 1
}

[ $# = 3 ] || [ $# = 4 ] || fail "usage: bundle.sh simulator|device PROGRAM FOLDER [LICENCES]"
case $1 in
simulator) platform=iphonesimulator named=iPhoneSimulator built=IOSSIMULATOR ;;
device) platform=iphoneos named=iPhoneOS built=IOS ;;
*) fail "the first word is simulator or device, not '$1'" ;;
esac
program=$2
folder=$3
licences=${4-}
[ -f "$program" ] || fail "there is no program at $program"
[ $# = 3 ] || [ -s "$licences" ] || fail "there are no licences at '$licences'"

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
app=$folder/Parties.app
info=$app/Info.plist

# What the program was built for is written in it.
build=$(xcrun vtool -show-build "$program")
echo "$build" | grep -q "platform $built\$" || fail "$program is not built for the $1"
oldest=$(plutil -extract MinimumOSVersion raw "$here/res/Info.plist")
echo "$build" | grep -q "minos $oldest\$" ||
    fail "$program is not built for iOS $oldest: set IPHONEOS_DEPLOYMENT_TARGET=$oldest"

# Whether $1 is one to three numbers with dots between them.
is_numbers() {
    case $1 in
    *[!0-9.]*) return 1 ;;
    esac
    echo "$1" | grep -Eqx '(0|[1-9][0-9]*)(\.(0|[1-9][0-9]*)){0,2}'
}

compiled=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml")
# A version of the App Store is numbers alone; what follows a dash is ours.
compiled=${compiled%%-*}
[ -n "$compiled" ] || fail "Cargo.toml names no version"
version=${PARTIES_VERSION-$compiled}
number=${PARTIES_BUILD-$version}
is_numbers "$version" || fail "the version '$version' is not one to three numbers, such as 2.0.0"
is_numbers "$number" || fail "the build '$number' is not one to three numbers, such as 1"
[ "$version" = "$compiled" ] ||
    echo "bundle.sh: the bundle says $version, and the program $compiled if it was built from this workspace" >&2

rm -rf "$app"
mkdir -p "$app"
cp "$program" "$app/Parties"
cp "$here/res/PrivacyInfo.xcprivacy" "$app/"
printf 'APPL????' > "$app/PkgInfo"
# Its name is known to src/licences.rs.
if [ -n "$licences" ]; then
    cp "$licences" "$app/licences.json"
else
    echo "bundle.sh: no licences.json was given: Parties.app shows no licences of others" >&2
fi

sed -e "s/@VERSION@/$version/" -e "s/@BUILD@/$number/" "$here/res/Info.plist" > "$info"
plutil -insert CFBundleSupportedPlatforms -array "$info"
plutil -insert CFBundleSupportedPlatforms.0 -string "$named" "$info"

# What the App Store wants to know of the Xcode a bundle was made with. Xcode writes it into those it makes itself.
if [ "$1" = device ]; then
    xcode=$(xcode-select -p)
    of_the_sdk() {
        xcrun --sdk "$platform" "--show-sdk-$1"
    }
    made_with() {
        [ -n "$2" ] || fail "Xcode names no $1"
        plutil -insert "$1" -string "$2" "$info"
    }
    made_with DTPlatformName "$platform"
    made_with DTPlatformVersion "$(of_the_sdk platform-version)"
    made_with DTPlatformBuild \
        "$(plutil -extract ProductBuildVersion raw "$xcode/Platforms/$named.platform/version.plist")"
    made_with DTSDKName "$platform$(of_the_sdk version)"
    made_with DTSDKBuild "$(of_the_sdk build-version)"
    made_with DTXcode "$(plutil -extract DTXcode raw "$xcode/../Info.plist")"
    made_with DTXcodeBuild "$(xcodebuild -version | sed -n 's/^Build version //p')"
    made_with DTCompiler \
        "$(plutil -extract DefaultProperties.DEFAULT_COMPILER raw "$xcode/Platforms/$named.platform/Info.plist")"
    made_with BuildMachineOSBuild "$(sw_vers -buildVersion)"
fi

# The text of a message in l10n/<language>/ios-permissions.ftl.
permission() {
    sed -n "s/^$2 = //p" "$1/ios-permissions.ftl"
}

# In English in the Info.plist, which counts where a language lacks one, and in
# every language in the file iOS looks for.
for pair in NSMicrophoneUsageDescription:microphone NSCameraUsageDescription:camera NSLocalNetworkUsageDescription:local-network; do
    text=$(permission "$root/l10n/en" "${pair#*:}")
    [ -n "$text" ] || fail "there is no English text for ${pair%%:*}"
    plutil -insert "${pair%%:*}" -string "$text" "$info"
    for language in "$root"/l10n/*/; do
        [ -f "$language/ios-permissions.ftl" ] || continue
        text=$(permission "$language" "${pair#*:}")
        [ -n "$text" ] || continue
        texts=$app/$(basename "$language").lproj
        mkdir -p "$texts"
        printf '"%s" = "%s";\n' "${pair%%:*}" \
            "$(printf '%s' "$text" | sed 's/["\\]/\\&/g')" >> "$texts/InfoPlist.strings"
    done
done

# The icon and the colour of the launch screen, and what the Info.plist has to
# say of them.
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
xcrun actool "$here/res/Assets.xcassets" --compile "$app" --platform "$platform" \
    --minimum-deployment-target "$oldest" --target-device iphone --app-icon AppIcon \
    --output-partial-info-plist "$work/assets.plist" --output-format human-readable-text \
    --warnings --errors
[ -f "$app/Assets.car" ] || fail "actool made no Assets.car"
/usr/libexec/PlistBuddy -c "Merge $work/assets.plist" "$info" > /dev/null

plutil -convert binary1 "$info"
plutil -lint "$info" "$app/PrivacyInfo.xcprivacy" "$app"/*.lproj/InfoPlist.strings
for key in CFBundleIdentifier CFBundleIcons NSMicrophoneUsageDescription NSCameraUsageDescription; do
    plutil -extract "$key" json -o /dev/null "$info" 2> /dev/null ||
        plutil -extract "$key" raw "$info" > /dev/null || fail "the Info.plist lacks $key"
done

if [ "$1" = simulator ]; then
    otool -s __TEXT __entitlements "$app/Parties" | grep -q '^0' ||
        fail "the program has no entitlements for the simulator"
    codesign --force --sign - "$app"
    codesign --verify --strict "$app"
fi
echo "$app: $version ($number) for the $1"
