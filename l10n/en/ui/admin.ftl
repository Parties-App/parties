### The settings of a party, for who runs it: members, roles, channels, join
### codes, bans, the audit log.

# $count (Number) - the people in the room
admin-people-now = { $count ->
    [one] 1 person in the room now
   *[other] { $count } people in the room now
}

# $count (Number) - the permissions the channel overrides
# $total (Number) - the permissions there are
# $role (String) - the name of the role
overrides-count = { $count } of { $total } overridden for { $role }

# The same for a role whose name is not known.
# $count (Number) - the permissions the channel overrides
# $total (Number) - the permissions there are
overrides-count-this-role = { $count } of { $total } overridden for this role

audit-title = Audit log
audit-nothing-of-kind = Nothing of this kind in the entries that are loaded.
bans-unknown-key = Unknown key
bans-unban = Unban
bans-title = Bans
bans-hint = A banned key cannot join, even with a valid join code.
bans-empty = Nobody is banned.

# The columns of the bans in a narrow window: two things in one column.
bans-column-name-fingerprint = Name, fingerprint

bans-column-reason-by = Reason, banned by
bans-column-name = Name
bans-column-fingerprint = Fingerprint
bans-column-reason = Reason
bans-column-by = Banned by
admin-channels = Channels
admin-voice-rooms = Voice rooms
admin-text-channels = Text channels
admin-new-channel = New channel
admin-channels-hint = A channel moves up and down from its menu in the channel list.
admin-voice-room = Voice room
admin-text-channel = Text channel
admin-channel-name = Name
admin-channel-name-placeholder = The name of the channel
admin-channel-topic = Topic
admin-channel-topic-placeholder = One line about the channel
admin-channel-limit = User limit

# What one member may do in the channel, after "Effective for" and the name of the permission. Tight.
effective-allowed = Allowed

effective-denied = Denied

# Before a list the member is chosen from; the permission and "Allowed" or "Denied" follow in the same line.
effective-for = Effective for

# A button: add a role to the list.
overrides-add = Add

overrides-inherit-hint = Inherit uses the role's permission.
overrides-title = Permission overrides

# $count (Number) - the members who hold a role
roles-members = { $count ->
    [one] 1 member
   *[other] { $count } members
}

codes-revoke = Revoke
codes-create = Create join code

# The columns of the join codes; in a narrow window two things stand in the first one.
codes-column-code-by = Code, created by

codes-column-code = Code
codes-column-by = Created by

# The role a new member gets with the code.
codes-column-role = Grants role

codes-column-expires = Expires
codes-column-status = Status
codes-none-such = No such codes.
codes-stored-hashed = Codes are stored hashed. The full code is shown once, when it is created.
codes-limits = Limits
codes-per-member = Unused codes per member
codes-per-member-hint = Keeps one person from handing out too many at once
codes-role = Role
codes-new = New join code
codes-new-hint = Choose who it is for. It is made when you press Create code.
codes-note = Note
codes-note-placeholder = Who this code is for
codes-make = Create code
codes-send-privately = Send it to the person privately. It names the party's address and key, and is shown only once.
codes-copy = Copy code
codes-show-qr = Or show it as a QR code to scan.

# Over the role and the expiry the code was made with.
codes-settings-used = Settings used

codes-no-note = No note
admin-members-none-match = Nobody the page has loaded matches.
admin-members-search-key = Search by name or fingerprint
admin-members-search = Search by name

# A filter that is not set.
admin-members-any-role = Any role

admin-members-sorted = Sorted by role

# The columns of the members; in a narrow window two things stand in one.
admin-members-column-seen-key = Last seen, key

admin-members-column-seen = Last seen
admin-members-column-member-joined = Member, joined
admin-members-column-role = Role
admin-members-column-member = Member
admin-members-column-joined = Joined
admin-members-column-key = Key

# $visible (Number) - the members that match the search
# $loaded (Number) - the members the list has so far
admin-members-match = { $visible } of the { $loaded } loaded members match

# $loaded (Number) - the members the list has so far
# $total (Number) - how many there are in all
admin-members-showing = Showing { $loaded } of { $total } members

# The menu of a member.
member-menu-roles = Change roles

member-menu-nickname = Change nickname
member-menu-server-unmute = Remove server mute

# Mute the member for everyone in the party.
member-menu-server-mute = Server mute

# Tell the administrators of the party about the member.
member-menu-report = Report

# Remove the member from the party. They may come back.
member-menu-kick = Kick

member-menu-ban = Ban

# The heading over the list of roles, beside the next message. Tight.
roles-title = Roles

# Over the list of roles: a role further up outranks the ones under it.
roles-order = Higher outranks lower

roles-new = New role
roles-everyone-holds = Every member holds this role

# $more (Number) - how many are not shown
roles-more-members = and { $more } more

# Give the role to a member.
roles-add-member = Add member

roles-hint = Higher roles win. You can edit roles below your own.
roles-name-placeholder = The name of the role
roles-name = Role name
roles-colour = Colour
roles-everyone-hint = What every member may do. It keeps its name and its place at the end of the order.
roles-hoisted = Show separately in the member list
roles-mentionable = Allow anyone to mention this role
roles-permissions-add = A member's other roles add to these permissions.

# On a permission that was changed and is not saved yet. Tight.
roles-changed = Changed

roles-administrator-hint = Administrators bypass channel overrides. Give this only to people you trust like yourself.
roles-permissions = Permissions
roles-permissions-hint = Applies in every channel unless a channel overrides it

# What the fields of the profile would change of the party, while it is not saved. Tight.
profile-change-name = A new name
profile-change-description = A new description
profile-change-both = A new name and a new description

# In the same place: why the party would not take what is in the fields. Tight.
profile-name-empty = A party needs a name

# $most (Number) - how many characters it may have
profile-name-long = The name is too long: { $most } characters at most

profile-name-forbidden = The name has a character that is not allowed

# $most (Number) - how many characters it may have
profile-description-long = The description is too long: { $most } characters at most

# $most (Number) - how many lines it may have
profile-description-lines = The description is too long: { $most } lines at most

profile-description-forbidden = The description has a character that is not allowed
party-settings-back = Back to channels
party-settings-hidden = You may not see this

# Under the storage in use, which stands above it in large digits: "48 GB", and here "of 100 GB".
# $total (String) - a size with its unit
party-stat-storage-total = of { $total }

party-stat-members = Members

# Under the number of members.
# $count (Number) - how many
party-stat-members-new = { $count } joined this month

party-stat-online = Online

# $count (Number) - how many
party-stat-online-voice = { $count } in voice right now

# Under the number of voice rooms.
# $used (Number) - the voice rooms somebody is in
# $channels (Number) - the text channels of the party
party-stat-rooms-used =
    { $channels ->
        [one] { $used } in use · { $channels } text channel
       *[other] { $used } in use · { $channels } text channels
    }

party-stat-storage = Storage
party-picture = Party picture
party-picture-hint = Shown to its members on Home, in the title bar and above the channels.
party-name-placeholder = The name of the party
party-description-placeholder = What this party is for
party-profile = Profile
party-name = Party name
party-description = Description
party-description-hint = Only people who can open this page see this.

# Who may join the party and how. A heading.
party-access = Access

party-address = Address
party-address-hint = Read-only. Set on the server host.
party-key = Party key fingerprint
party-key-hint = People compare this when they join
party-join-policy = Who can join
party-join-channel = Where the party says who joined
party-join-channel-hint = A text channel; new members are greeted there

# What the role editor would change, while it is not saved.
# $permission (String) - the name of the permission: "Ban members"
# $role (String) - the name of the role
roles-change-permission-on = { $permission } turned on for { $role }

# $permission (String) - the name of the permission: "Ban members"
# $role (String) - the name of a role
roles-change-permission-off = { $permission } turned off for { $role }

# In place of the name, for a permission this version does not know.
roles-change-a-permission = A permission

# $role (String) - the name of the role
roles-change-name = A new name for { $role }

# $role (String) - the name of a role
roles-change-colour = A new colour for { $role }

# $role (String) - the name of a role
roles-change-hoisted-on = Separate listing turned on for { $role }

# $role (String) - the name of a role
roles-change-hoisted-off = Separate listing turned off for { $role }

# $role (String) - the name of a role
roles-change-mentionable-on = Mentions turned on for { $role }

# $role (String) - the name of a role
roles-change-mentionable-off = Mentions turned off for { $role }

# $count (Number) - the changes, never just one
# $role (String) - the name of the role
roles-changes = { $count } changes to { $role }

# How often a join code can be used, and for how long.
# $uses (Number) - how often it can be used
code-works = { $uses ->
    [one] Works once.
   *[other] Works { $uses } times.
}

# $uses (Number) - how often it can be used
# $date (String) - when it stops working: "11 Nov 2026 21:40"
code-works-until = { $uses ->
    [one] Works once, until { $date }.
   *[other] Works { $uses } times, until { $date }.
}

# $uses (Number) - how often it can be used
# $time (String) - how long it works from now: "24 hours"
code-works-within = { $uses ->
    [one] Works once, within { $time }.
   *[other] Works { $uses } times, within { $time }.
}

# The pages of the party settings, in the list on the left.
party-page-overview = Overview

party-page-channels = Channels
party-page-roles = Roles
party-page-members = Members
party-page-plugins = Plugins
party-page-codes = Join codes
party-page-bans = Bans
party-page-audit = Audit log

# A heading: the bans are listed under the audit log.
party-page-audit-title = Audit log and bans

# The line under the title of each page.
party-page-overview-summary = Name, picture and how people reach this party.

party-page-channels-summary = Rooms, their settings and who can do what in each.
party-page-roles-summary = Group permissions into roles and decide who outranks whom.
party-page-members-summary = Everyone who has joined, with their roles and keys.
party-page-plugins-summary = Games and tools this server runs for the party. Members open them from a voice channel.
party-page-codes-summary = A join code lets one new person in, once. After that the party remembers their key.
party-page-bans-summary = Keys that are kept out, and who banned them.
party-page-audit-summary = What changed, who changed it, and who is kept out.

# Who can join, in a list, each with the line beside the list.
join-policy-open = Anyone

join-policy-password = Password required
join-policy-code = Join code required
join-policy-approval = Approval required
join-policy-open-hint = Anyone with the address can join
join-policy-password-hint = New people need the party's password
join-policy-code-hint = New people need a code from a member
join-policy-approval-hint = A moderator lets new people in

# The filters above the list of members.
members-filter-all = All

members-filter-online = Online
members-filter-offline = Offline
member-key-hardware = Hardware key
member-key-software = Software key

# The filters above the list of join codes.
codes-filter-all = All

codes-filter-unused = Unused
codes-filter-used = Used
codes-filter-mine = Created by me

# The state of a join code.
code-unused = Unused

code-used = Used
code-expired = Expired
code-revoked = Revoked

# The filters above the audit log.
audit-filter-all = All

audit-filter-members = Members
audit-filter-roles = Roles
audit-filter-channels = Channels
audit-filter-codes = Join codes

# In the audit log: the server itself did it, by one of its rules.
audit-server = Server

# What a channel says of a permission.
override-deny = Deny

override-inherit = Inherit
override-allow = Allow
delete-role-nobody = Nobody holds it. Channels lose the overrides they have for it.

# $count (Number) - the members who have the role, never none
# $role (String) - the role they keep: "everyone"
delete-role-holders =
    { $count ->
        [one] Its { $count } holder keeps { $role }. Channels lose the overrides they have for it.
       *[other] Its { $count } holders keep { $role }. Channels lose the overrides they have for it.
    }

# $role (String) - the name of the role
delete-role-title = Delete { $role }?

# The question before a member is banned, and the word on its button.
# $name (String) - the name of a member
ban-title = Ban { $name }?

ban-body = They leave the party now, and their key cannot join again, even with a valid join code.
ban-accept = Ban

# The question before a member is kicked, and the word on its button.
# $name (String) - the name of a member
kick-title = Kick { $name }?

kick-body = They leave the party now. They can come back with a new join code.
kick-accept = Kick

# Shown for a moment after a press on a button.
copied-address = Address copied

copied-party-fingerprint = Key fingerprint copied
copied-join-code = Join code copied
copied-join-link = Join link copied

# The name a role starts with; the user changes it.
role-new-name = New role

## The audit log

# What somebody did. The name of who did it stands before each of these, as a
# text of its own in bold: "Jonas" "kicked Maks". A message that ends in
# "-unnamed" is for an entry that does not say whom or what.

# $channel (String) - the name of the channel
audit-channel-created = created channel { $channel }
audit-channel-created-unnamed = created channel (unnamed)

# $channel (String) - the name of the channel
audit-channel-edited = edited channel { $channel }
audit-channel-edited-unnamed = edited channel (unnamed)

# $channel (String) - the name of the channel
audit-channel-deleted = deleted channel { $channel }
audit-channel-deleted-unnamed = deleted channel (unnamed)

# $channel (String) - the name of the channel
audit-overrides-changed = changed the overrides of { $channel }
audit-overrides-changed-unnamed = changed the overrides of a channel

# $channel (String) - the name of the channel
audit-override-removed = removed an override of { $channel }
audit-override-removed-unnamed = removed an override of a channel

# $channel (String) - the name of the channel
audit-permissions-synced = synced the permissions of { $channel }
audit-permissions-synced-unnamed = synced the permissions of a channel

# $role (String) - the name of the role
audit-role-created = created role { $role }
audit-role-created-unnamed = created role (unnamed)

# $role (String) - the name of the role
audit-role-edited = edited role { $role }
audit-role-edited-unnamed = edited role (unnamed)

# $role (String) - the name of the role
audit-role-deleted = deleted role { $role }
audit-role-deleted-unnamed = deleted role (unnamed)

# $member (String) - the name of the member
audit-role-given = gave a role to { $member }
audit-role-given-unnamed = gave a role to a member

# $member (String) - the name of the member
audit-role-taken = took a role from { $member }
audit-role-taken-unnamed = took a role from a member

# $member (String) - the name of the member
audit-kicked = kicked { $member }
audit-kicked-unnamed = kicked a member

# $member (String) - the name of the member
audit-banned = banned { $member }
audit-banned-unnamed = banned a member

# $member (String) - the name of the member
audit-unbanned = unbanned { $member }
audit-unbanned-unnamed = unbanned a member

# $member (String) - the name of the member
audit-timed-out = timed out { $member }
audit-timed-out-unnamed = timed out a member

# $member (String) - the name of the member
audit-timeout-ended = ended the timeout of { $member }
audit-timeout-ended-unnamed = ended the timeout of a member

# $member (String) - the name of the member
audit-nickname = changed the nickname of { $member }
audit-nickname-unnamed = changed the nickname of a member

# $member (String) - the name of the member
audit-picture = removed the picture of { $member }
audit-picture-unnamed = removed the picture of a member

# $member (String) - the name of the member
audit-server-mute = changed the server mute of { $member }
audit-server-mute-unnamed = changed the server mute of a member

# $member (String) - the name of the member
audit-server-deafen = changed the server deafen of { $member }
audit-server-deafen-unnamed = changed the server deafen of a member

# $member (String) - the name of the member
audit-moved = moved { $member }
audit-moved-unnamed = moved a member

# $member (String) - the name of the member
audit-disconnected = disconnected { $member }
audit-disconnected-unnamed = disconnected a member

# $plugin (String) - the id of the plugin, such as org.example.music
audit-plugin-installed = installed the plugin { $plugin }
audit-plugin-installed-unnamed = installed a plugin

# $plugin (String) - the id of the plugin, such as org.example.music
audit-plugin-approved = approved what { $plugin } asks for
audit-plugin-approved-unnamed = approved what a plugin asks for

# $plugin (String) - the id of the plugin, such as org.example.music
audit-plugin-configured = changed the settings of { $plugin }
audit-plugin-configured-unnamed = changed the settings of a plugin

# $plugin (String) - the id of the plugin, such as org.example.music
audit-plugin-channels = changed the channels of { $plugin }
audit-plugin-channels-unnamed = changed the channels of a plugin

# $plugin (String) - the id of the plugin, such as org.example.music
audit-plugin-turned-on = turned { $plugin } on
audit-plugin-turned-on-unnamed = turned a plugin on

# $plugin (String) - the id of the plugin, such as org.example.music
audit-plugin-turned-off = turned { $plugin } off
audit-plugin-turned-off-unnamed = turned a plugin off

# $plugin (String) - the id of the plugin, such as org.example.music
audit-plugin-removed = removed the plugin { $plugin }
audit-plugin-removed-unnamed = removed a plugin
audit-settings = changed the party's settings
audit-claimed = claimed the party
audit-channels-reordered = reordered the channels
audit-roles-reordered = reordered the roles
audit-left = left the party
audit-message-deleted = deleted a message
audit-message-pinned = pinned a message
audit-message-unpinned = unpinned a message
audit-code-created = created a join code
audit-code-used = joined with a join code
audit-code-revoked = revoked a join code
audit-lockout = locked an address out after wrong join codes
audit-report-settled = settled a report
audit-report-dealt-with = settled a report as dealt with
audit-report-dismissed = settled a report: nothing to do
audit-unknown = did something this version does not know

# $reason (String) - what a moderator wrote, not translated
# $date (String) - a day: "14 Mar 2026"
ban-reason-until = { $reason }, until { $date }

# Who banned the key, and when.
# $by (String) - the name of a member, or "Server"
# $when (String) - "6 Nov 2026 23:30"
ban-by-when = { $by }, { $when }

# After what somebody did.
# $reason (String) - what a moderator wrote, not translated
audit-reason = : { $reason }

# The first row of the roles: the one who owns the party.
role-owner = Owner

# When a member was seen last, in a column.
seen-online = Online now

member-former = A former member

# In the note of a join code: who used it.
# $member (String) - the name of the member
code-used-by = by { $member }

code-never-used = Never used

# In the list of the bans.
ban-no-reason = No reason given

# Which rule decided whether a member may do something in a channel.
decided-by-owning = Decided by owning the party

# $role (String) - the name of a role
decided-by-administrator = Decided by the Administrator permission of { $role }

# $member (String) - the name of the member
decided-by-timeout = Decided by the timeout of { $member }

# $member (String) - the name of the member
decided-by-member-override = Decided by the override for { $member } in this channel

# $role (String) - the name of a role
decided-by-role-override = Decided by the { $role } override in this channel

decided-by-everyone-override = Decided by the everyone override in this channel
decided-by-everyone = Decided by what everyone may do

# $role (String) - the name of a role
decided-by-role = Decided by the role { $role }

# $member (String) - the name of the member
decided-by-roles = Decided by the roles of { $member }

# $member (String) - the name of the member
decided-by-none = No role of { $member } grants it

## The page "Plugins"

# The list, and what stands in it when the party has none.
plugins-installed = Installed
plugins-none = Nothing yet. Add one from a file.
plugins-none-other = Nothing yet. Adding plugins is for the owner of the party.

# How a plugin stands, the second line of its row.
plugins-is-on = On
plugins-is-off = Off
plugins-is-checking = Being checked
plugins-is-preparing = Getting ready
plugins-is-new = Off until you approve it
plugins-is-new-other = Off until the owner approves it
plugins-is-update = Off until you approve the update
plugins-is-update-other = Off until the owner approves the update
plugins-is-incomplete = Off until it is set up
plugins-is-without-room = Off, no room beside the others
plugins-is-missing = Its file is missing
plugins-is-unreadable = Could not be read

# $time (String) - the time of day: "18:41"
plugins-is-stopped-until = Stopped, starts again at { $time }

plugins-is-stopped-briefly = Stopped, starts again in a moment
plugins-is-stopped = Stopped
plugins-is-off-since = Off since the server ended
plugins-is-unknown = Not running

# Under the name of a plugin and what it says it is.
# $version (String) - "1.2.0"
# $publisher (String) - who made it, by its own word
plugins-about = Version { $version }, made by { $publisher }.

# The same when nobody is named, as before the server has read the plugin.
# $version (String) - "1.2.0"
plugins-about-version = Version { $version }

# Beside the switch of a plugin.
plugins-switch-on = On
plugins-switch-off = Off

plugins-approve-new = Approve and turn on
plugins-approve-update = Approve
plugins-manage-only = You can turn it on and off, choose its channels and change its settings. Adding, approving and removing plugins is for the owner of the party.

# What is to be said of a plugin, each with a line under it.
plugins-checking = The server is reading this plugin
plugins-checking-text = It has just started. This takes a moment.
plugins-unreadable = The server could not read this plugin
plugins-unreadable-text = Nothing was changed. The next start of the server tries again, or you add its file once more.
plugins-unreadable-text-other = Nothing was changed. The next start of the server tries again.
plugins-missing = The file of this plugin is missing or damaged
plugins-missing-text = Add it once more and turn the plugin on. Its settings are still here.
plugins-missing-text-other = The owner of the party has to add it once more. Its settings are still here.
plugins-new = It waits for your approval
plugins-new-other = It waits for the owner of the party
plugins-new-text = It is installed and does nothing until what it may do is approved.
plugins-update-text = The new version is installed and stays off until you approve what it asks for now.
plugins-update-text-other = The new version is installed and stays off until the owner of the party approves what it asks for now.
plugins-incomplete = Something is still missing
plugins-incomplete-text = Fill in what is marked below and save. It then starts by itself.
plugins-without-room = There is no room for it beside the others
plugins-without-room-text = The plugins that are on use all this server has for them. Turn another one off, and this one starts by itself.

# $time (String) - the time of day: "18:41"
plugins-stopped-until = It stopped and starts again at { $time }

plugins-stopped-briefly = It stopped and starts again in a moment
plugins-stopped = It stopped and does not start again by itself
plugins-stopped-retry = Turn it off and on to try once more.
plugins-ended-preparing = The server ended while it got this plugin ready
plugins-ended-preparing-text = That is why the plugin is off. Turn it on to try once more.

# A heading: a text of the plugin itself stands under it.
plugins-says = Before you use it

# Why a plugin stopped. What to do about it follows.
plugins-because-fault = The plugin has a fault.
plugins-because-memory = It used more memory than it may.
plugins-because-no-answer = It took too long to answer.
plugins-because-server = The server could not do its part, and the plugin is not to blame.

# $publisher (String) - who made the plugin, by its own word
plugins-goes-on = If this goes on, turn it off and ask { $publisher } for a newer version.

plugins-goes-on-server = If this goes on, tell whoever runs the server.

# What a plugin may do, each with what that means.
plugins-may = What it may do
plugins-may-new = New
plugins-may-nothing = Only show its page and keep its own files. It hears nobody, reads no chat and has no internet.

# $place (String) - an address: "*.example.org"
plugins-may-reach = Reach { $place } on the internet

plugins-may-reach-one = That one address, and nothing else.

# $place (String) - an address: "*.example.org"
# $count (Number) - how many other addresses
plugins-may-reach-more = Reach { $place } and { $count } more on the internet

# $places (String) - the addresses: "example.org, *.example.net"
plugins-may-reach-list = { $places }. Nothing else.

plugins-may-reach-all = Reach all of the internet
plugins-may-reach-all-hint = It can send what it knows to anybody.
plugins-may-play = Play sound in voice channels
plugins-may-play-hint = Everybody there hears it. Each sets its volume for themselves.

# $commands (String) - what is typed in the chat: "/play, /skip and /queue"
plugins-may-answer = Answer { $commands }

plugins-may-answer-hint = It sees what is typed behind these commands, and no other message.
plugins-may-write = Write in chat
plugins-may-write-hint = Its messages carry its own name, never that of a member.
plugins-may-read = Read messages
plugins-may-read-hint = Only in channels where you turn this on.
plugins-may-hear = Hear what is said
plugins-may-hear-hint = Only in channels where you turn this on. Everybody there sees it.

# $size (String) - "200 MB"
plugins-may-keep = Keep { $size } of files on this server

plugins-may-keep-hint = In its own folder. It sees no others.
plugins-may-unknown = This version of Parties does not know it. Update Parties to approve it.

# What can be set of a plugin. What a setting is called and what it may be
# comes from the plugin.
plugins-settings = Settings

# In place of a secret that was given: nobody can read it again. The button
# puts an empty field there.
plugins-secret-set = There is one
plugins-secret-replace = Replace

plugins-choose-roles = Choose roles

# Under the title of the dialog behind it.
# $setting (String) - what the plugin calls the setting
# $plugin (String) - the name of a plugin
plugins-choose-roles-text = { $plugin }: { $setting }. What is chosen is saved with the other settings.

# Behind two of them.
# $count (Number) - how many others
plugins-setting-more-roles = +{ $count }

plugins-setting-role-gone = A role that was chosen here was deleted.
plugins-setting-needed = It cannot start without this.

# What is wrong with a value, under its field.
# $most (Number) - how many characters there may be
plugins-setting-too-long = { $most } characters at most.
plugins-setting-one-line = One line of plain text, please.
plugins-setting-number = This is not a number.

# Also behind what the plugin says of the setting.
# $least (String) - the smallest number: "0"
# $most (String) - the largest
plugins-setting-range = From { $least } to { $most }.
# $least (String) - the smallest number: "0"
# $next (String) - the one after it: "5"
# $most (String) - what none may be over
plugins-setting-step = Only { $least }, { $next } and so on, up to { $most }.
plugins-setting-choose = Choose one of the values.
# $most (Number) - how many roles there may be
plugins-setting-roles = { $most } roles at most.
plugins-setting-no-role = One of these roles was just deleted. Look again, then save.

# In the bar under the page.
# $setting (String) - what the plugin calls the setting
# $plugin (String) - the name of a plugin
plugins-settings-change = { $plugin }: { $setting }
# $count (Number) - how many settings
# $plugin (String) - the name of a plugin
plugins-settings-changes = { $count ->
    [one] { $plugin }: 1 setting
   *[other] { $plugin }: { $count } settings
}
plugins-setting-wrong = One of the settings is not right.
plugins-settings-too-much = This is too much text to save at once. Shorten some of it.

# Where a plugin works.
plugins-channels = Channels
plugins-choose-channels = Choose channels

# $channels (String) - the names of two: "Lounge, Late night"
# $count (Number) - how many others
plugins-channels-more = { $channels } and { $count } more

plugins-channels-none = In no channel

# $channels (String) - the names of some: "Lounge and Late night"
plugins-channels-elsewhere = { $channels }, and others you do not see

plugins-channels-only-elsewhere = Only in channels you do not see
plugins-channels-elsewhere-text = It works in other channels too, which you do not see. They stay as they are.

# $plugin (String) - the name of a plugin
plugins-channels-title = Where { $plugin } works

# What a plugin uses of the server.
plugins-uses = What it uses

# $memory (String) - "31 MB"
# $files (String) - "48 MB"
plugins-uses-both = { $memory } of memory now, and { $files } of files.

# $memory (String) - "31 MB"
plugins-uses-memory = { $memory } of memory now.

# $files (String) - "48 MB"
plugins-uses-files = { $files } of files.

plugins-uses-unknown = Its files are not counted yet.

# The question before a plugin is removed.
# $plugin (String) - the name of a plugin
plugins-remove-title = Remove { $plugin }?

plugins-remove-text = It ends in every channel at once, and its settings are deleted.
plugins-keep-files = Keep its files

# $size (String) - "48 MB"
plugins-keep-files-hint = { $size }. If you add it again, it goes on from them.

plugins-keep-files-hint-unknown = If you add it again, it goes on from them.

# What concerns all plugins at once.
plugins-all-off = The server turned all plugins off
plugins-all-off-text = It ended three times within ten minutes while plugins were on. It cannot tell which one was the cause, or whether one was. Turn them on again one at a time.
plugins-all-off-leave = Leave the rest off
# This looks at the roles alone. A channel may allow it all the same.
plugins-nobody-may = No role has the permission for activities
plugins-nobody-may-text = Unless a channel allows it, only administrators can use them.
plugins-allow-everybody = Allow everybody

# A plugin from a file: the button, and what stands over the page while the
# file is read and on its way.
plugins-add-from-file = Add from a file
plugins-reading = Reading the file

# $percent (String) - how much of the file was sent: "40%"
plugins-sending = Sending, { $percent }

# The same without the number, for those who are told of each step as it begins.
plugins-sending-begins = Sending
plugins-checking-file = Checking
plugins-stop = Stop

# A file whose name has nothing in it that anybody can see. It stands for the
# name: "This file is not a plugin."
plugins-file-unnamed = This file

# The question before a plugin is sent to the party.
# $plugin (String) - the name of a plugin
plugins-add-title = Add { $plugin }?

# $plugin (String) - the name of a plugin
plugins-update-title = Update { $plugin }?

# $version (String) - "1.2.0"
# $publisher (String) - who made it, by its own word
plugins-add-text = Version { $version }. { $publisher } stands in the file as its maker; nobody has checked that.

# $version (String) - "1.2.0"
# $old (String) - the version the party has: "1.1.0"
# $publisher (String) - who made it, by its own word
plugins-update-text-file = Version { $version } takes the place of { $old }. { $publisher } stands in the file as its maker; nobody has checked that.

# A heading: what the plugin may do stands under it.
plugins-will-be-able = It will be able to
plugins-trust = It runs on this server. Add only what you trust.
plugins-approve-and-add = Approve and add
plugins-approve-and-update = Approve and update

# When adding a plugin did not work. The titles first.
plugins-file-refused = This file cannot be added

# $plugin (String) - the name of a plugin
plugins-not-added = { $plugin } was not added

# $plugin (String) - the name of a plugin
plugins-not-updated = { $plugin } was not updated

# $plugin (String) - the name of a plugin
plugins-not-approved = { $plugin } was not approved

# $plugin (String) - the name of a plugin
plugins-may-be-missing = { $plugin } may not have arrived

plugins-choose-another = Choose another file

# $file (String) - the name of the file
plugins-file-none = { $file } is not a plugin. The file of a plugin ends in .pplug.

# $file (String) - the name of the file
plugins-file-damaged = { $file } is damaged. Get it once more from whoever made it.

# $file (String) - the name of the file
# $most (String) - "64.0 MB"
plugins-file-too-large = { $file } is too large. A plugin has { $most } at most.

# $file (String) - the name of the file
plugins-file-newer = { $file } was made for a newer server. Update the server first, then add it.

# $file (String) - the name of the file
plugins-file-older = { $file } was made for an older server. Ask whoever made it for a newer version.

# $file (String) - the name of the file
plugins-file-unreadable = { $file } could not be read on this computer.

plugins-file-changed = The file is not the one you saw any more. Choose it once more.
plugins-add-another = Somebody else is adding a plugin right now. Try again in a moment.

# $plugin (String) - the name of a plugin
plugins-add-removing = The files of the { $plugin } that was removed are still being deleted. Try again in a moment. If that does not help, restart the server.

# $most (Number) - how many plugins a party may have
plugins-add-full = The party has { $most } plugins, and that is the most. Remove one first.

plugins-add-disconnected = The connection was lost on the way. Look at the list when you are back.

# $plugin (String) - the name of a plugin
plugins-add-other-file = The party has another file of { $plugin } now than the one you saw. Look at it in the list.

# In a notice, when the question about a plugin waits to be answered once more.
# "Plugins" is the page of the party settings.
plugins-add-look-again = The party has something else of it now. Look at it again in Plugins.

# Why not follows.
plugins-add-not-approved = The file arrived, the approval did not. Look at it in the list.
