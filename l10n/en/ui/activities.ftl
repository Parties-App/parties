### What the plugins of a party run in its voice channels: the lines in the
### list of channels, and the menu "Activities" in the head of a channel.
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
activities-failed-runs = It runs here already.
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

# A notice: another member ended an activity.
# $who (String) - who ended it
# $name (String) - the activity: "Poker"
# $channel (String) - the voice channel it ran in
activities-ended-by = { $who } ended { $name }. It stopped for everybody in { $channel }.
