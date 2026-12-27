### What the client says outside of its window on a desktop: the menu of its
### icon in the tray, the titles of the system's file dialogs; and a few
### notices in the window that only a desktop has. The notifications of the
### system are in shell.ftl.
###
### How these files work: docs/architecture/16-translation.md.

## The menu of the icon in the tray

tray-open = Open Parties
# Mutes the microphone, or lifts that.
tray-mute = Mute or unmute
# Mutes everybody else and the microphone, or lifts that.
tray-deafen = Deafen or undeafen
tray-quit = Quit

## The file dialogs of the system

dialog-key-file = Choose a key file
dialog-save-phrase = Save your recovery phrase
dialog-picture = Choose a picture
dialog-attach = Attach files
dialog-save-file = Save file
# The kinds of files such a dialog shows.
files-text = Text files
files-all = All files
files-pictures = Pictures

## Notices in the window

logs-not-opened = The logs folder could not be opened.
phrase-saved = Recovery phrase saved. Keep the file somewhere safe.
phrase-not-saved = The recovery phrase could not be saved there.
key-file-unknown = That file does not hold a recovery phrase. Other key files cannot be read yet.
# "Start with the system" was turned on in a client that was started with
# --data-dir, which changes nothing of the system.
autostart-own-data = This client has its own data directory, so it does not start with the system.
autostart-refused = The system did not let Parties change whether it starts at sign-in.
shortcuts-not-saved = The shortcuts could not be saved.
# The client was started with --no-hotkeys.
shortcuts-off = Shortcuts are turned off for this run.

## The client could not start
##
## Shown by the desktop, on Linux, to somebody who started Parties from a menu:
## there is no window that could say it. A title, and one of the texts under it.

start-failed-title = Parties could not start
# There is no program that keeps passwords.
start-no-keyring = Parties keeps your key in the keyring of your desktop, and none is running. Install GNOME Keyring or KDE Wallet, then open Parties again.
# The user closed the question for its password, or the keyring refused.
start-keyring-closed = The keyring that holds your key did not open. Open Parties again, and type the password of the keyring when it asks.
start-data-newer = A newer version of Parties was used on this computer, and this one cannot read its data. Install the newest version.
# Anything else.
start-failed = Check that the disk is not full, restart the computer and open Parties again.

## "Restart to update"

# Said when the user asks for it, or asks again while it is under way.
update-installing = The update is being installed. Parties restarts in a moment.
# It did not go through.
update-nothing = There is no update to install.
update-damaged = The update on the disk is damaged. Parties fetches it again.
update-publisher = The update is not signed by the publisher of Parties. It was not installed.
# On a Mac: the client puts the new version in its own place, and the user
# has no right to change that folder. A notice shows about 130 characters.
update-folder = You may not change the folder Parties is in, so it cannot update itself. Quit it, move it to a folder of your own and open it there.
update-system = This update does not run on the version of macOS this Mac has. Parties stays as it is.
# The user joined a voice room after they asked for the restart.
update-in-call = You joined a voice room, so Parties did not restart. The update stays ready.
update-not-started = The update could not be started.
