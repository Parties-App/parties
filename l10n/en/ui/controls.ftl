### The names of the controls that show only an icon. A name is shown as a
### small tooltip when the pointer rests on the control and when the keyboard
### is on it, and it is what a screen reader says. Keep each as short as the
### label of a button: say what pressing it does.

# The round button in the title bar that goes to the next of the eight
# colours of the window.
control-next-light = Next light

# The three buttons of the window, as the system calls them.
control-minimise = Minimise
control-maximise = Maximise
control-restore = Restore

# The three dots of a party, a member, a message or a channel: opens its menu.
control-more = More

# The header of the panel of channels: opens the menu of the party.
control-party-menu = Party menu

# The "+" beside the headings of the voice rooms and the text channels.
control-add-room = Add a voice room
control-add-channel = Add a text channel

## The top of the chat

control-pinned = Pinned messages
control-search = Search messages
control-members = Members
control-chat = Chat

## Messages and the field they are written in

control-attach-file = Attach a file
control-emoji = Emoji
control-send = Send

# The round button over the messages, which goes to the end of the chat.
control-chat-newest = Go to the newest messages
# $count (Number) - the messages that came meanwhile
control-chat-newest-count = { $count ->
    [one] 1 new message. Go to it
   *[other] { $count } new messages. Go to the newest
}
# $count (Number) - the most that are counted: 99
control-chat-newest-many = More than { $count } new messages. Go to the newest
# It is not known how many.
control-chat-newest-some = New messages. Go to the newest

# $name (String) - the name of a file
control-download = Download { $name }

# $name (String) - the name of a file
control-stop-download = Stop downloading { $name }

# $name (String) - the name of the file of a picture in a message
control-open-picture = Open { $name }
control-previous-picture = Previous picture
control-next-picture = Next picture

# $name (String) - the name of a file that waits to be sent with a message
control-remove-upload = Remove { $name }

## Settings

control-copy-fingerprint = Copy the fingerprint

# $party (String) - the name of a party
control-edit-name-in = Change your name in { $party }

# $title (String) - what the shortcut does, such as "Mute"
control-unset-shortcut = Remove the shortcut: { $title }

control-refresh-cameras = Look for cameras again
control-refresh-sources = Look for windows and screens again

## Music

control-music-volume = Volume of the music
control-mute-music = Mute the music

## A stream

control-stream-camera = Camera of the person sharing
control-mute-stream = Mute the stream
control-stream-volume = Volume of the stream
control-diagnostics = Diagnostics
control-back-to-room = Back to the room
control-show-camera = Show the camera
control-pop-out = Show in a window of its own
control-fullscreen = Full screen
control-leave-fullscreen = Leave full screen
# All the streams the user watches in the middle of the window, as one thing.
control-canvas = Streams you watch

# The small pictures under the streams that are watched, one for each stream
# of the room. Also the title of the window a stream has for itself, which the
# taskbar shows.
# $member (String) - the name of a member
control-strip-screen = Screen of { $member }
# $member (String) - the name of a member
control-strip-camera = Camera of { $member }
control-strip-your-screen = Your screen
# The buttons on these pictures, each named by the stream it is for. "Watch"
# puts away the other streams, "Add" puts the stream beside them.
# $member (String) - the name of a member
control-strip-watch-screen = Watch only the screen of { $member }
# $member (String) - the name of a member
control-strip-watch-camera = Watch only the camera of { $member }
control-strip-watch-your-screen = Watch only your screen
control-strip-watch-your-camera = Watch only your camera
# $member (String) - the name of a member
control-strip-add-screen = Add the screen of { $member }
# $member (String) - the name of a member
control-strip-add-camera = Add the camera of { $member }
control-strip-add-your-screen = Add your screen
control-strip-add-your-camera = Add your camera
# $member (String) - the name of a member
control-strip-stop-screen = Stop watching the screen of { $member }
# $member (String) - the name of a member
control-strip-stop-camera = Stop watching the camera of { $member }
control-strip-stop-your-screen = Stop watching your screen
control-strip-stop-your-camera = Stop watching your camera
# $member (String) - the name of a member
control-strip-return-screen = Bring back the screen of { $member }
# $member (String) - the name of a member
control-strip-return-camera = Bring back the camera of { $member }
control-strip-return-your-screen = Bring back your screen
control-strip-return-your-camera = Bring back your camera
# The arrows over the ends of the row of small pictures.
control-strip-back = Scroll left
control-strip-more = Scroll right

## A picture that is being adjusted

# The frame: the picture is dragged in it, or moved with the arrow keys.
control-crop-frame = Move the picture
control-zoom = Zoom
control-zoom-in = Zoom in
control-zoom-out = Zoom out
control-reset-crop = Start over

## Party settings

# The search field over the list of members.
control-search-members = Search members
control-delete-role = Delete the role

# $member (String) - the name of a member who has the role in the editor
control-take-role = Take the role from { $member }

# The colours a role can have.
role-color-amber = Amber
role-color-pink = Pink
role-color-blue = Blue
role-color-violet = Violet
role-color-teal = Teal
role-color-green = Green
role-color-red = Red
role-color-grey = Grey

## The PIN of a hardware key

control-show-pin = Show the PIN
control-hide-pin = Hide the PIN

## The page of a plugin

# The cross in a field that has something in it.
control-clear-field = Clear the field
