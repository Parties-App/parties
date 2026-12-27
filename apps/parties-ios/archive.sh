#!/bin/sh
# Makes an Xcode archive of a Parties.app that bundle.sh made for a phone, and
# has Xcode make of it what the App Store takes. Runs on a Mac with Xcode, in a
# terminal there: signing takes the unlocked login keychain (sign.sh), and Xcode
# the account that is signed in to it.
#
#     release=target/aarch64-apple-ios/release
#     sh apps/parties-ios/archive.sh check target/ios/Parties.app $release/parties-ios.dSYM target/ios
#
#     archive.sh check|upload APP SYMBOLS FOLDER
#
# check writes FOLDER/Parties.ipa, and no build goes to App Store Connect.
# upload sends the build there, and nothing else in this repository does.
# Both leave FOLDER/Parties.xcarchive. With both, Xcode asks Apple for the
# certificate and the profile of the App Store, and makes what is missing
# in the account of whoever runs this. What an earlier run left in FOLDER goes
# first, so that what is there is of this run.
#
# APP itself stays as it is. SYMBOLS is the debug information build.sh made
# with the program. docs/architecture/18-ios-client.md, "To TestFlight", has all the steps.
#
# What is printed names no person and no team, unless a path given here does.
# The archive names them, and so may FOLDER/xcodebuild.log, where all is that
# Xcode said: no line of it is printed.
set -eu

fail() {
    echo "archive.sh: $1" >&2
    exit 1
}

[ $# = 4 ] || fail "usage: archive.sh check|upload APP SYMBOLS FOLDER"
case $1 in
check) destination=export ;;
upload) destination=upload ;;
*) fail "the first word is check or upload, not '$1'" ;;
esac
app=$2
symbols=$3
folder=$4
here=$(cd "$(dirname "$0")" && pwd)
archive=$folder/Parties.xcarchive
log=$folder/xcodebuild.log

# Whether the folder $1, or the nearest one above it that is there, is $2 or lies in it.
lies_in() {
    at=$1
    while [ ! -d "$at" ]; do at=$(dirname "$at"); done
    at=$(CDPATH= cd -- "$at" 2> /dev/null && pwd -P) || fail "$1 cannot be opened"
    while [ ! "$at" -ef "$2" ]; do
        [ "$at" != / ] || return 1
        at=$(dirname "$at")
    done
}
for given in "$app" "$symbols"; do
    ! lies_in "$given" "$archive" || fail "$given is in $archive, which is made anew: name the one it was made of"
    ! lies_in "$folder" "$given" || fail "$folder is in $given, which is to stay as it is: name another folder"
done

work=$(mktemp -d)
made=no
finish() {
    status=$?
    rm -rf "$work"
    [ "$made" = yes ] || rm -rf "$archive"
    exit "$status"
}
trap finish EXIT
trap 'exit 1' HUP INT PIPE TERM
rm -rf "$archive"
rm -f "$folder/Parties.ipa" "$log"

# Has a tool look at something, and puts what it says into the file `said`. Behind
# a pipe nobody would see that it failed, and nothing found would look like nothing wrong.
said=$work/said
look() {
    "$@" > "$said" 2> /dev/null && [ -s "$said" ] || fail "the check with '$1' did not work, so nothing is known"
}

# What nobody but us may have. Each of these is looked at before anything is signed.
[ -f "$app/Info.plist" ] || fail "the second word is no bundle of an application: there is no Info.plist in it"
of_the_app() {
    plutil -extract "$1" raw "$app/Info.plist" 2> /dev/null
}
id=$(of_the_app CFBundleIdentifier) || fail "the Info.plist names no identifier"
version=$(of_the_app CFBundleShortVersionString) || fail "the Info.plist names no version"
number=$(of_the_app CFBundleVersion) || fail "the Info.plist names no number of the build"
program=$app/$(of_the_app CFBundleExecutable) && [ -f "$program" ] || fail "the program is not in $app"
[ -n "$(echo "$version" | tr -d 0.)" ] ||
    fail "the version is $version: give bundle.sh the one of the release in PARTIES_VERSION"
[ "$(of_the_app DTPlatformName)" = iphoneos ] || fail "$app was not made by bundle.sh for a device"
[ -s "$app/licences.json" ] || fail "$app has no licences of others: give bundle.sh the licences.json"
# build.rs put it there. A name after a dash is ours, and bundle.sh leaves it out too.
xcrun segedit "$program" -extract __TEXT __version "$work/version" 2> /dev/null && [ -s "$work/version" ] ||
    fail "the program does not say its version: build it with build.sh"
compiled=$(cat "$work/version")
[ "${compiled%%-*}" = "$version" ] ||
    fail "the bundle says $version, and the program $compiled: .github/scripts/set_version.py comes before build.sh"
look strings -a "$program"
paths=$(grep -c /Users/ "$said") || [ "$paths" = 0 ]
[ "$paths" = 0 ] || fail "$paths texts in the program name a folder of a user of a Mac: build it with build.sh"
look nm -u "$program"
! grep -Eqx '_f?statv?fs' "$said" ||
    fail "the program calls statfs or its like, and PrivacyInfo.xcprivacy gives Apple no reason for it"

# Where cargo says it is there is a link to it.
symbols=$(CDPATH= cd -- "$symbols" 2> /dev/null && pwd -P) ||
    fail "there is no debug information at $3: build.sh makes it"
uuid() {
    look dwarfdump --uuid "$1"
    awk '{ print $2, $3 }' "$said"
}
built=$(uuid "$program")
described=$(uuid "$symbols")
[ -n "$built" ] && [ "$built" = "$described" ] ||
    fail "the debug information at $3 is not the one of this program"

# The compiler says of each unit whether it was optimized.
look dwarfdump --debug-info --recurse-depth=0 "$symbols"
unit=$(grep -A 4 '"apps/parties-ios/src/main.rs/@/' "$said") ||
    fail "the debug information at $3 has nothing of our own code: build.sh makes one that has"
echo "$unit" | grep -q 'DW_AT_APPLE_optimized.*true' || fail "the program is no release build: build it with build.sh"

mkdir -p "$archive/Products/Applications" "$archive/dSYMs"
signed=$archive/Products/Applications/Parties.app
ditto "$app" "$signed" 2> /dev/null && ditto "$symbols" "$archive/dSYMs/Parties.app.dSYM" 2> /dev/null ||
    fail "the application and its debug information could not be copied into $archive"
# For development. Xcode signs anew when it exports, as with an archive of its own.
sh "$here/sign.sh" "$signed"

# sign.sh put the team into the entitlements, from the profile it found.
look codesign --display --entitlements - --xml "$signed"
team=$(plutil -extract 'com\.apple\.developer\.team-identifier' raw "$said" 2> /dev/null) ||
    fail "the signature names no team"
codesign --display --verbose=2 "$signed" > "$said" 2>&1 || fail "the signature cannot be read"
signer=$(sed -n 's/^Authority=//p' "$said" | sed -n 1p)
[ -n "$signer" ] || fail "the signature does not say who signed"

# As Xcode writes it. Without ApplicationProperties it takes an archive for none of an application.
about=$archive/Info.plist
plutil -create xml1 "$about"
put() {
    plutil -insert "$1" "$2" "$3" "$about"
}
put ArchiveVersion -integer 2
put CreationDate -date "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
put Name -string Parties
put SchemeName -string Parties
plutil -insert ApplicationProperties -dictionary "$about"
put ApplicationProperties.ApplicationPath -string Applications/Parties.app
put ApplicationProperties.Architectures -json '["arm64"]'
put ApplicationProperties.CFBundleIdentifier -string "$id"
put ApplicationProperties.CFBundleShortVersionString -string "$version"
put ApplicationProperties.CFBundleVersion -string "$number"
put ApplicationProperties.SigningIdentity -string "$signer"
put ApplicationProperties.Team -string "$team"
plutil -lint -s "$about"
made=yes

options=$work/options.plist
plutil -create xml1 "$options"
plutil -insert method -string app-store-connect "$options"
plutil -insert destination -string "$destination" "$options"
plutil -insert signingStyle -string automatic "$options"
plutil -insert teamID -string "$team" "$options"
plutil -insert uploadSymbols -bool true "$options"
# Else Xcode may give the build another number than the one it was given here.
plutil -insert manageAppVersionAndBuildNumber -bool false "$options"

# Says what $2 is about if a line with $1 is in what Xcode said. The texts are those in Xcode 27.2.
known() {
    ! grep -Eq "$1" "$log" || echo "archive.sh: Xcode's log speaks of this: $2" >&2
}
if ! xcodebuild -exportArchive -archivePath "$archive" -exportPath "$work/out" \
    -exportOptionsPlist "$options" -allowProvisioningUpdates > "$log" 2>&1; then
    known 'No Accounts|Failed to Use Accounts' "no account in Xcode can be used for App Store Connect"
    known 'does not have permission to create' "the account may not make the certificate or the profile"
    known 'No profiles for ' "there is no profile of the App Store for $id"
    known 'previously uploaded version' "the number of the build, $number, has to be higher than that of the last upload"
    known 'cannot be registered to your development team|No suitable application records were found' \
        "$id is not an application of this team"
    fail "Xcode did not finish. All it said is in $log, which names you and your team: do not hand it on"
fi

if [ "$1" = check ]; then
    mv "$work/out"/*.ipa "$folder/Parties.ipa"
    echo "$folder/Parties.ipa: $id $version ($number). No build was sent."
else
    echo "$id $version ($number) was sent to App Store Connect."
fi
