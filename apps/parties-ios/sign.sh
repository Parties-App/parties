#!/bin/sh
# Signs a Parties.app that bundle.sh made for a phone, with a development
# profile and the key of whoever runs it. Runs on a Mac with Xcode, in a
# terminal there: the key is in the login keychain, which has to be unlocked.
#
#     sh apps/parties-ios/sign.sh target/ios/Parties.app
#
#     sign.sh APP [PROFILE]
#
# PROFILE is a .mobileprovision. Without it the script takes one of those Xcode
# keeps on this Mac: one for this very application before one for any, and of
# these the one that is valid longest. How to get one is in
# docs/architecture/18-ios-client.md, "The first trial on an iPhone".
#
# The key stays where it is: codesign uses it, and macOS may ask for that.
# What is printed names no person, team, certificate, profile or phone, so it
# may stand in a report.
set -eu

fail() {
    echo "sign.sh: $1" >&2
    exit 1
}

[ $# = 1 ] || [ $# = 2 ] || fail "usage: sign.sh APP [PROFILE]"

# The bundle.
[ -f "$1/Info.plist" ] || fail "the first word is no bundle of an application: there is no Info.plist in it"
app=$(CDPATH= cd -- "$1" && pwd)
name=$(basename "$app")
id=$(plutil -extract CFBundleIdentifier raw "$app/Info.plist" 2> /dev/null) || id=
case $id in
'' | *[!A-Za-z0-9.-]*) fail "the Info.plist of $name names no identifier of an application" ;;
esac
program=$(plutil -extract CFBundleExecutable raw "$app/Info.plist" 2> /dev/null) || program=
[ -n "$program" ] && [ -f "$app/$program" ] || fail "the program is not in $name"
program=$app/$program
build=$(xcrun vtool -show-build "$program" 2> /dev/null) ||
    fail "what $name was built for cannot be read: it holds no program, or Xcode is missing"
echo "$build" | grep -q 'platform IOS$' ||
    fail "$name is not built for a phone: make it with bundle.sh device"

work=$(mktemp -d)
begun=no

# Takes everything of a signature off the bundle.
strip() {
    rm -rf "$app/_CodeSignature" "$app/embedded.mobileprovision" 2> /dev/null
    codesign --remove-signature "$program" 2> /dev/null &&
        [ ! -e "$app/_CodeSignature" ] && [ ! -e "$app/embedded.mobileprovision" ]
}

# On every way out, and to its end whatever fails in it. A bundle whose signing
# began and did not end well keeps nothing of a signature, or is not to be used.
finish() {
    status=$?
    set +e
    trap - EXIT
    trap '' HUP INT PIPE TERM
    rm -rf "$work" 2> /dev/null || echo "sign.sh: a temporary folder with the profile could not be removed" >&2
    if [ "$begun" = yes ]; then
        if strip; then
            echo "sign.sh: $name has no signature now" >&2
        else
            echo "sign.sh: $name is not to be used: delete it and make it anew" >&2
        fi
    fi
    exit "$status"
}
trap finish EXIT
trap 'exit 1' HUP INT PIPE TERM

# The certificates whose key is here and can be used, by their SHA-1.
usable=$(security find-identity -v -p codesigning 2> /dev/null |
    sed -n 's/^ *[0-9]*) \([0-9A-F]\{40\}\) .*/\1/p')
now=$(date -u +%Y%m%d%H%M%S)

# Takes the property list out of the profile $1. Not with "security cms -D",
# which puts the certificates it meets into the keychain of the user (tried).
# Whether the profile is Apple's is looked at by the phone, and not here.
unwrap() {
    /usr/bin/openssl smime -verify -noverify -inform DER -in "$1" -out "$work/profile.plist"
}

# A value of the profile that was weighed last, and how many are in a list.
of_profile() {
    plutil -extract "$1" raw "$work/profile.plist" 2> /dev/null
}

count_of() {
    of_profile "$1" || echo 0
}

is_for_ios() {
    at=0
    while system=$(of_profile "Platform.$at"); do
        [ "$system" != iOS ] || return 0
        at=$((at + 1))
    done
    return 1
}

# A profile is for "PREFIX.app.example" or for "PREFIX.*". Sets `prefix` and
# `team`, and `rank`: 1 if it is for this very application, 0 for a wildcard.
is_for_the_application() {
    entitled=$(of_profile Entitlements.application-identifier) || return 1
    prefix=${entitled%%.*}
    covers=${entitled#*.}
    team=$(of_profile 'Entitlements.com\.apple\.developer\.team-identifier') || return 1
    case $prefix/$team in
    /* | */ | *[!A-Z0-9/]*) return 1 ;;
    esac
    rank=1
    [ "$covers" != "$id" ] || return 0
    rank=0
    case $covers in
    *'*') ;;
    *) return 1 ;;
    esac
    case $id in
    "${covers%?}"*) return 0 ;;
    esac
    return 1
}

is_for_development() {
    phones=$(count_of ProvisionedDevices)
    [ "$phones" -gt 0 ] && [ "$(of_profile Entitlements.get-task-allow)" = true ]
}

# Sets `ends`, as a number that can be compared, and `until`, to be read.
is_valid() {
    until=$(of_profile ExpirationDate) || return 1
    ends=$(echo "$until" | tr -dc 0-9)
    [ "$ends" -gt "$now" ]
}

# Sets `identity`.
has_a_key() {
    at=0
    while certificate=$(of_profile "DeveloperCertificates.$at"); do
        identity=$(echo "$certificate" | base64 -D | shasum | cut -c 1-40 | tr a-f A-F)
        ! echo "$usable" | grep -qxF "$identity" || return 0
        at=$((at + 1))
    done
    return 1
}

# Sets `lacks` to the first thing the profile $1 lacks, in the order they are
# looked at, or to 7 for nothing.
weigh() {
    lacks=1
    unwrap "$1" 2> /dev/null || return 0
    lacks=2
    is_for_ios || return 0
    lacks=3
    is_for_the_application || return 0
    lacks=4
    is_for_development || return 0
    lacks=5
    is_valid || return 0
    lacks=6
    has_a_key || return 0
    lacks=7
}

# Ends the script with the thing number $1 that is missing, 0 for any profile.
refuse() {
    again="In Xcode, run an empty iOS App project with the identifier $id on the phone: that makes such a profile."
    case $1 in
    0) what="There is no profile where Xcode keeps them." ;;
    1) what="The profile cannot be read." ;;
    2) what="There is no profile for iOS." ;;
    3) what="There is no profile for $id." ;;
    4) what="There is no development profile for $id, which names phones and lets Xcode start the application." ;;
    5) what="The profile for $id is over." ;;
    *)
        what="The key to the profile for $id is not in the keychain of this Mac, or its certificate is not valid."
        again="In the settings of Xcode, at your account, make a certificate for Apple Development. $again"
        ;;
    esac
    fail "$what $again Nothing was changed."
}

# Sets `profile` to the best that fits. If none does, tells what the one lacks
# that came closest.
search() {
    closest=0
    best=0
    for file in "$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles"/*.mobileprovision \
        "$HOME/Library/MobileDevice/Provisioning Profiles"/*.mobileprovision; do
        [ -f "$file" ] || continue
        weigh "$file"
        [ "$lacks" -le "$closest" ] || closest=$lacks
        [ "$lacks" = 7 ] || continue
        if [ "$rank$ends" -gt "$best" ]; then
            best=$rank$ends
            profile=$file
        fi
    done
    [ "$best" != 0 ] || refuse "$closest"
}

if [ $# = 2 ]; then
    [ -f "$2" ] || fail "the second word is no file: it is to be a .mobileprovision"
    # Signing replaces that one, and takes it away when it fails.
    [ ! "$2" -ef "$app/embedded.mobileprovision" ] ||
        fail "the second word is the profile in $name itself: name one outside of it, or none"
    profile=$2
else
    search
fi
# From here on it is this copy that counts, whatever happens to the file.
chosen=$work/chosen.mobileprovision
cat "$profile" 2> /dev/null > "$chosen" || refuse 1
weigh "$chosen"
[ "$lacks" = 7 ] || refuse "$lacks"

# What the client may do. No more, because a phone takes nothing that is not in
# the profile, and the client asks for nothing more: the call of iOS, its sound
# in the background and notifications made on the phone take no entitlement.
# The keychain group is the application's own, as in build.rs, and only that.
cat > "$work/wanted.plist" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>application-identifier</key>
    <string>$prefix.$id</string>
    <key>com.apple.developer.team-identifier</key>
    <string>$team</string>
    <key>get-task-allow</key>
    <true/>
    <key>keychain-access-groups</key>
    <array>
        <string>$prefix.$id</string>
    </array>
</dict>
</plist>
EOF

# Runs a command of codesign. What it complains of is told without the names in
# quotes, the team, the certificate and the folders, one of which is a person's.
discreetly() {
    "$@" 2> "$work/said" && return 0
    sed -e 's/".*"/"..."/' -e "s/$team/.../g" -e 's/[0-9A-Fa-f]\{40\}/.../g' -e 's#/[^:]*/##g' "$work/said" >&2
    return 1
}

begun=yes
rm -f "$app/embedded.mobileprovision" 2> /dev/null || fail "the profile in $name cannot be replaced"
cp "$chosen" "$app/embedded.mobileprovision" 2> /dev/null || fail "the profile cannot be put into $name"
discreetly codesign --force --sign "$identity" --timestamp=none \
    --entitlements "$work/wanted.plist" --generate-entitlement-der "$app" ||
    fail "codesign did not sign. It takes an unlocked login keychain: run this in a terminal on the Mac, not over SSH"
discreetly codesign --verify --strict "$app" || fail "the signature does not hold"
discreetly codesign --display --entitlements - --xml "$app" > "$work/signed.plist" ||
    fail "the entitlements cannot be read back"
plutil -convert xml1 "$work/wanted.plist" "$work/signed.plist" > /dev/null ||
    fail "the entitlements cannot be read back"
cmp -s "$work/wanted.plist" "$work/signed.plist" || fail "the program has other entitlements than it was given"
cmp -s "$chosen" "$app/embedded.mobileprovision" || fail "the profile in $name is not the one that was chosen"
begun=no

echo "$name is signed as $id. The profile is valid until $until and names $phones device(s)."
