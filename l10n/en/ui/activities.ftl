### What the plugins of a party run in its voice channels: the lines in the
### list of channels, the menu "Activities" in the head of a channel, and the
### page of one of them in its frame.
### People know "Activities", "Poker", "Music"; the word "plugin" is not said
### here.

# The button in the head of a voice channel, and the title of its menu. Tight
# on the button: about 14 letters.
activities-title = Activities

# Under the title of the menu.
# $channel (String) - the voice channel
activities-hint = Everybody in { $channel } can join in.

# An activity whose name is not here yet.
activities-unnamed = An activity

# Read aloud by a screen reader: the line of an activity in the list.
# $status (String) - what the activity says of itself, or its name
# $channel (String) - the voice channel it runs in
activities-line = { $status }, activity in { $channel }

# The button of a row of the menu. Tight: about 8 letters.
activities-start = Start

# The same button, read aloud by a screen reader.
# $name (String) - the activity: "Poker"
activities-start-named = Start { $name }

# In the place of the line under the name of an activity, while the party is
# asked for it.
activities-starting = Starting

# The line under the name of an activity that runs.
# $who (String) - the member who started it
activities-started-by = Started by { $who }

# The same with what the activity says of itself.
# $who (String) - the member who started it
# $status (String) - for example "4 at the table"
activities-started-by-status = Started by { $who }, { $status }

# Why an activity cannot be started. Each is the one line under its name.
# Tight: about 45 letters.
activities-may-join = You may join here, but not start
activities-may-not = You may not use activities here
activities-muted = You are muted here, so you cannot start it
activities-not-in-room = You are not in this channel
# $count (Number) - how many activities one member may start
activities-started-most = You have { $count } running. End one first.

# What became of a start. Each is the one line under the name of the activity,
# beside the button "Start". Tight: about 35 letters.
activities-failed = It did not start. Try again.
activities-failed-denied = You may not start it here.
activities-failed-gone = It is not here any more.
activities-failed-not-in-room = You are not in this channel.
activities-failed-full = There is no room for it now.
activities-failed-rate = Too fast. Wait a moment.
activities-failed-lost = The connection was lost.
activities-failed-silent = The party did not answer.

# In the menu of a line: end an activity for everybody in the channel.
activities-end = End for everybody

# $name (String) - the activity: "Poker"
activities-end-title = End { $name } for everybody?

# Under that title.
# $people (Number) - how many people are in the channel, the user included
# $channel (String) - the voice channel
activities-end-body = { $people ->
    [0] Nobody is in { $channel } now.
    [one] It stops for the one person in { $channel }.
   *[other] It stops for all { $people } people in { $channel }.
}

# Below that, for whoever has its page open.
activities-end-alone = If only you want to leave, close the page.

# A notice: another member ended an activity.
# $who (String) - who ended it
# $name (String) - the activity: "Poker"
# $channel (String) - the voice channel it ran in
activities-ended-by = { $who } ended { $name }. It stopped for everybody in { $channel }.

# The line of an activity whose page is open, read aloud by a screen reader.
# $status (String) - what the activity says of itself, or its name
# $channel (String) - the voice channel it runs in
activities-line-open = { $status }, activity in { $channel }, open

# The button of a row of the menu that opens the page of what runs. Tight: about
# 8 letters.
activities-open = Open

# The same button, read aloud by a screen reader.
# $name (String) - the activity: "Poker"
activities-open-named = Open { $name }

# The question before the first page of an activity in a party.
# $name (String) - the activity
# $party (String) - the party
activities-trust-title = Open { $name } in { $party }?

# Under that title.
# $name (String) - the activity
# $maker (String) - who made it, as they call themselves
activities-trust-body = { $name } was made by { $maker } and comes from this party, not from Parties. It will see your name, that you have its page open, and what you do on it.

# Below that.
activities-trust-once = You are asked once for each activity in a party.

# The frame of a page, read aloud by a screen reader.
# $name (String) - the activity
# $who (String) - the member who started it
activities-page-named = { $name }, activity started by { $who }

# The cross in the bar of the frame, read aloud by a screen reader.
# $name (String) - the activity
activities-page-close = Close { $name }

# Two icons in the bar, one in the place of the other: the page on all of the monitor,
# and back into the window.
activities-page-whole-screen = Whole screen
activities-page-leave-screen = Leave the whole screen

# The three dots in a narrow bar: who started the activity, and its end.
activities-page-more = More

# In the middle of a page while it is fetched and made ready for the first time.
# $name (String) - the activity
activities-page-ready-title = Getting { $name } ready
activities-page-ready-text = This takes a few seconds, and only this once.
activities-page-ready-waits = It waits until another page is ready.
# The same after the page was open: the party starts the activity again.
activities-page-ready-again = Starting again.

# A page that did not open. The first is the title of all of them.
# $name (String) - the activity
activities-page-failed-title = { $name } could not be opened
# $party (String) - the party
activities-page-failed-sent = { $party } did not send the page. Check your connection, then try again.
activities-page-failed-room = There is no room for it now. Try again in a moment.
activities-page-failed-here = It does not work on this computer. Tell the owner of the party.

# A page that was closed because it hung.
# $name (String) - the activity
activities-page-silent-title = { $name } stopped answering
activities-page-silent-text = Its page was closed for you. For the others it goes on.

# A page that was closed because it broke the rules.
# $name (String) - the activity
activities-page-fault-title = { $name } was closed
activities-page-fault-text = Its page has a fault. If this comes again, tell the owner of the party.

# The party has a newer version than the page that was open.
# $name (String) - the activity
activities-page-updated-title = { $name } was updated
# $party (String) - the party
activities-page-updated-text = { $party } has a newer version of it.

# Somebody ended the activity while its page was open.
# $who (String) - who ended it
# $name (String) - the activity
activities-page-ended-title = { $who } ended { $name }
# $channel (String) - the voice channel
activities-page-ended-text = It stopped for everybody in { $channel }.

# It ended by itself.
# $name (String) - the activity
activities-page-over-title = { $name } is over

activities-page-denied-title = You cannot open this here any more

# The buttons of a page that is over. Tight: about 14 letters.
activities-page-try-again = Try again
activities-page-open-again = Open again
activities-page-open-it = Open it

# Parties ended while the page was open, and it is opened for the first time
# since.
# $name (String) - the activity
activity-ended-title = Open { $name } again?

# The sentence under that title: the page was open then.
# $name (String) - the activity
activity-ended-open = Parties ended unexpectedly while { $name } was open. It may have been a power cut, or something else.

# The same where it was on its way to be open.
# $name (String) - the activity
activity-ended-ready = Parties ended unexpectedly while { $name } was getting ready. It may have been a power cut, or something else.

# The button that opens it all the same.
activity-ended-anyway = Open anyway

# The same button, read aloud by a screen reader.
# $name (String) - the activity
activity-ended-anyway-named = Open { $name } anyway
