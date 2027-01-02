//! What the user can ask for from the main window.
//!
//! A control never changes state itself: it sends a [`Command`] through
//! [`ShellModel::dispatch`](crate::view_model::ShellModel::dispatch). Whoever
//! owns the state (the client core later, the fixture core today) answers by
//! applying a new state to the view model.

mod activities;
mod admin;
mod plugins;
mod reports;

use parties_update::FeatureName;

pub use self::{
    activities::ActivityCommand, admin::AdminCommand, plugins::PluginCommand,
    reports::ReportCommand,
};
use crate::{
    model::{
        AdminChannel, AppSwitch, ChannelId, CodecChoice, Corner, HotkeyAction, InputMode, KeyChord,
        KeyHome, ListField, MentionQuery, MessageId, PartyId, PartySettingsPage, Pasted,
        PictureStep, Presence, RestoreMethod, RoomId, Secret, SettingsPage, ShareKind, StreamName,
        StreamSource, UpdateChannel, UserId, View, WholeScreen,
    },
    theme::LightId,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Show Home, Settings or a party (the switcher in the title bar).
    ShowView(View),
    /// Go back to the place the window was on before this one, or forward
    /// again to the one it went back from (`model::history`).
    GoBack,
    GoForward,
    /// Open a text channel in the chat panel.
    SelectChannel(ChannelId),
    /// Open the menu of a message of the chat.
    OpenMessageMenu(MessageId),
    /// Answer a message: the next message the composer sends refers to it.
    ReplyTo(MessageId),
    /// Stop answering; the draft stays.
    CancelReply,
    /// Put one of the user's messages into the composer to change it.
    EditMessage(MessageId),
    /// Stop editing and keep the message as it was.
    CancelEdit,
    /// Add the user's reaction with an emoji to a message, or take it
    /// away. Any one emoji.
    React {
        message: MessageId,
        emoji: String,
    },
    /// An emoji of the picker was taken: it becomes the first of the
    /// recent ones. What it was taken for is done apart from this: the
    /// composer put it into the text where the caret was, or
    /// [`Command::React`] made it a reaction.
    EmojiUsed(String),
    /// Pin a message of the channel, or unpin it.
    TogglePin(MessageId),
    /// Copy the text of a message.
    CopyMessage(MessageId),
    /// Open an address in the browser of the system. It is taken only if it
    /// is one link and nothing else ([`parties_proto::links::is_link`]).
    OpenLink(String),
    /// Copy the address of a link.
    CopyLink(String),
    /// Ask before a message is deleted for everyone.
    AskDeleteMessage(MessageId),
    /// Send a message again that the party did not take.
    RetryMessage(MessageId),
    /// Load the messages before the first one listed.
    LoadOlderMessages,
    /// Open the list of the pinned messages of the chat, or close it.
    TogglePinned,
    /// Open the search of the chat, or close it.
    ToggleSearch,
    /// Search the chat for the text in the search field.
    RunSearch,
    /// Close whichever list hangs from the header of the chat.
    CloseChatDrawer,
    /// The end of the chat, where its newest message is, came into the view
    /// of the panel or left it. The panel says so by itself, when it
    /// changes.
    ChatEndInView {
        channel: ChannelId,
        in_view: bool,
    },
    /// Go to the end of the chat, where its newest message is, from
    /// wherever the user reads.
    ShowNewestMessages,
    /// Go to a message a list of the header shows.
    JumpToMessage(MessageId),
    /// Choose a file to attach to the message being written.
    AttachFile,
    /// Attach what was pasted to the message being written: files, or a
    /// picture that is no file yet.
    AttachPasted(Pasted),
    /// Take a file off the message being written, by its id.
    RemoveUpload(u64),
    /// Save a file of a message to this device, or ask for it again
    /// after it broke off. By the id of the attachment.
    DownloadAttachment(u64),
    /// Stop saving a file.
    CancelDownload(u64),
    /// Show an image of a message where the message is, for a user who
    /// turned "Show images in chat" off. By the id of the attachment.
    ShowImage(u64),
    /// Open the menu of a picture: of a message, or of the one in the
    /// viewer. By the id of the attachment.
    OpenPictureMenu(u64),
    /// Look at a picture of a message at its full size. By the id of the
    /// attachment.
    OpenPicture(u64),
    /// Close the viewer.
    ClosePicture,
    /// Look at the picture before or after the one in the viewer, of the
    /// same message.
    StepPicture(PictureStep),
    /// Ask again for the full picture in the viewer that did not come.
    RetryPicture,
    /// Show the images of a chat by themselves, or only the ones the user
    /// asks for ("Show images in chat" on the Appearance page).
    SetShowChatImages(bool),
    /// The composer is writing a mention: the `@` and what was typed behind
    /// it, up to the caret. `None` when the text at the caret is no mention
    /// any more. The composer sends it when that changed, not with every
    /// key.
    SetMentionQuery(Option<MentionQuery>),
    /// Move the choice of the mention list one row up (a negative number)
    /// or down.
    MoveMention(i32),
    /// Take a row of the mention list, by its place; `None` takes the
    /// chosen one. Its name takes the place of what was typed.
    PickMention(Option<usize>),
    /// Close the mention list and leave the text as it is.
    CloseMentions,
    /// Join a voice room, leaving the current one.
    JoinRoom(RoomId),
    /// Leave the current voice room.
    LeaveRoom,
    /// Show the voice room the user is in, in the middle panel.
    ShowRoom,
    /// Show the chat of the selected text channel there.
    ShowChat,
    /// Show neither: a phone has only lists of the party in front. The chat
    /// is not looked at from then on, and does not come back by itself.
    ShowLists,
    /// Watch only this stream of the user's room: the screen or the camera of
    /// the member who shares it, who may share both. It takes the place of
    /// all that is on the canvas. Streams in windows of their own stay.
    WatchStream(UserId, StreamSource),
    /// Watch this stream beside the others, at the end of the canvas. With
    /// [`MAX_WATCHED`](crate::model::MAX_WATCHED) streams nothing is added.
    AddStream(StreamName),
    /// Stop watching this one stream, on the canvas or in its own window.
    LeaveStream(StreamName),
    /// Open or close the diagnostics card of a watched stream.
    SetStreamDiagnostics(StreamName, bool),
    /// Open the diagnostics card of a share of the user over the room
    /// (the screen or the camera), or close the one that is open.
    SetShareDiagnostics(Option<StreamSource>),
    /// Do not hear the sound of a watched stream, or hear it again.
    SetStreamMuted(StreamName, bool),
    /// How loud the user hears the sound of a watched stream, in percent.
    SetStreamVolume(StreamName, i32),
    /// Move a watched stream to a window of its own: a small one that stays
    /// above the others. Those that are in such windows stay there.
    PopOutStream(StreamName),
    /// Put a stream that is in a window of its own back into the main window,
    /// where it stood among the others. On Home, on Settings and on another
    /// party than that of its room, the main window goes to that room.
    ReturnStream(StreamName),
    /// Put every stream that is in a window of its own back there.
    ReturnStreams,
    /// Stop watching every stream on the canvas. The room shows its tiles
    /// again. A stream in a window of its own stays.
    CloseStream,
    /// Show the camera of the member whose screen this is as a small picture
    /// on the stream, or put it away.
    SetStreamCameraShown(StreamName, bool),
    /// Let that small picture rest in a corner of the stream: where a drag
    /// let it go.
    MoveStreamCamera(StreamName, Corner),
    /// Show a stream of the canvas, or the page of an activity, on the whole
    /// screen, or with none go back into the window. What is not on the canvas
    /// changes nothing.
    SetFullscreen(Option<WholeScreen>),
    ToggleMute,
    /// Mute the user, or lift their mute. For who decided by a state that may
    /// be of a moment ago: said twice it is the same, and a toggle is not.
    SetMuted(bool),
    ToggleDeafen,
    /// Open the menu of the ways a phone is heard by.
    OpenSoundMenu,
    /// Hear the voice room on this device
    /// ([`SoundWay::device`](crate::model::SoundWay)) for as long as the user
    /// stays in it. Nothing is saved: the device of the settings is another.
    HearRoomOn(String),
    /// Open the Stream menu, or close it when it is open.
    ToggleStreamMenu,
    /// Open the presence menu, or close it when it is open.
    TogglePresenceMenu,
    /// Close whichever menu is open above the voice block.
    CloseMenus,
    /// Start or stop sharing one source.
    ToggleStream(StreamSource),
    SetPresence(Presence),
    /// Choose a file as the user's picture: the "Change picture" row of the
    /// presence menu, and "Choose from photos" of a phone.
    ChangePicture,
    /// Open the sheet of a phone that takes a photo ("Take a photo", "Choose
    /// from photos"): for a new picture of the user, or for another one in
    /// place of the picture being adjusted. `CloseMenus` leaves it.
    OpenOwnPictureMenu,
    /// Take the user's picture with the camera of the phone, for what
    /// `OpenOwnPictureMenu` says.
    TakePicture,
    SetLight(LightId),
    /// Blur what is behind the glass, or draw solid panels ("Reduce
    /// transparency" on the Appearance page is the opposite of this).
    SetBackdropBlur(bool),
    /// Move less ("Reduce motion" on the Appearance page), or as designed.
    SetReduceMotion(bool),
    /// Open a page of Settings.
    ShowSettingsPage(SettingsPage),
    /// Remove every picture and every part of a plugin kept on this device
    /// ("Clear" on the Storage page).
    ClearStorage,
    /// Go back to having no picture.
    RemovePicture,
    /// Open the list of a field that shows one of several choices.
    OpenList(ListField),
    /// Take a choice of the open list, by its place in it.
    ChooseListOption(usize),
    /// Choose another file in place of the picture being adjusted.
    ChooseAnotherPicture,
    /// Zoom the picture being adjusted in (a positive number of percent)
    /// or out. The slider itself is edited in place.
    NudgeCropZoom(i32),
    /// Show the whole picture again, around its middle.
    ResetCrop,
    /// Take what is in the frame as the user's picture.
    SaveCrop,
    /// Close the dialog and keep the picture the user had.
    CancelCrop,
    /// Take the text of the display name field as the user's name.
    CommitDisplayName,
    /// Change the name the user goes by in one party.
    EditPartyName(PartyId),
    /// Remove one of the user's keys, by its id.
    RemoveKey(u32),
    /// Ask for one touch of a hardware key, by its id, and link it to every
    /// connected party that lacks it. Nothing while a key is being asked.
    LinkKey(u32),
    /// "Later": no party asks for a key until the next start. Nothing is
    /// saved.
    PutOffKeyLink,
    AddPasskey,
    AddHardwareKey,
    ShowRecoveryPhrase,
    SetInputMode(InputMode),
    SetNoiseSuppression(bool),
    SetEchoCancellation(bool),
    SetAutomaticGain(bool),
    /// Turn the test of the microphone on, or off again: while it is on
    /// the user hears their own microphone on the output device.
    TestMicrophone,
    /// Play the test sound once on the output device.
    TestOutput,
    /// Start or stop the camera preview on the Video and sharing page.
    SetCameraPreview(bool),
    /// The codec a screen share asks for.
    SetPreferredCodec(CodecChoice),
    /// Whether a screen share sends the sound of what is shared.
    SetShareAudio(bool),
    /// Start capturing a new shortcut for an action: the next keys the user
    /// presses become it.
    CaptureHotkey(HotkeyAction),
    /// Stop capturing without changing the shortcut.
    CancelHotkeyCapture,
    /// Give an action a shortcut, or take it away.
    SetHotkey(HotkeyAction, Option<KeyChord>),
    /// Take every shortcut away. A capture and the question of a clash end
    /// with them.
    ClearHotkeys,
    /// The keys captured for `action` are the shortcut of
    /// `holder`: the page asks which of the two keeps them. The shell sends
    /// it.
    HotkeyClash {
        action: HotkeyAction,
        holder: HotkeyAction,
        keys: KeyChord,
    },
    /// The shortcuts work only while the window is in front, or everywhere
    /// again. The shell sends it; it changes nothing where that is known for
    /// the whole run.
    SetHotkeysHeldBack(bool),
    /// Let the shortcuts work everywhere: the system asks, or shows where
    /// it keeps the answer.
    AllowHotkeysEverywhere,
    /// The answer to a clash: this action keeps the keys, the other has none
    /// any more, or the capture is dropped when it is the action that had
    /// them.
    KeepHotkeyFor(HotkeyAction),
    /// Turn a setting of the App and notifications page on or off.
    SetAppSwitch(AppSwitch, bool),
    /// Update to the releases of this channel from now on, and look for
    /// one. A feature that is followed is left.
    SetUpdateChannel(UpdateChannel),
    /// Open the dialog of features and ask the feed for them.
    OpenFeatures,
    /// Ask for the features again, in the dialog.
    LoadFeatures,
    /// Close the dialog of features; what is followed stays.
    CloseFeatures,
    /// Follow this feature from now on, look for its build, and close the
    /// dialog.
    FollowFeature(FeatureName),
    /// Look for an update now.
    CheckForUpdates,
    /// Restart into the update that is ready. In a voice room it asks
    /// first.
    RestartToUpdate,
    /// Open the folder with the log files in the file manager.
    OpenLogsFolder,
    /// Switch to the next light of the table.
    CycleLight,
    /// Add or remove the user's own reaction; `index` is the reaction's
    /// position under the message.
    ToggleReaction {
        message: MessageId,
        index: usize,
    },
    /// Show or hide the members panel.
    ToggleMembersPanel,
    /// Send the composer's draft to the open channel.
    SendDraft,
    /// Try again to reach a party that is offline.
    RetryParty(PartyId),
    /// Open the menu of a party card of Home, or close it when it is open.
    ToggleHomeMenu(PartyId),
    /// Ask before a party is taken off this device's list. The membership
    /// stays: nothing is sent to the party.
    AskForgetParty(PartyId),
    /// Open the join dialog with its field empty, the only field a join
    /// code is pasted into. A join code names the party's address and key:
    /// there is no other way to add a party, and none is needed.
    JoinWithCode,
    /// Open the join dialog with this link in its field: one that was opened
    /// outside the window (in a browser, in a chat of another program, on the
    /// command line). Its author chose the host it names, so that host is
    /// asked nothing until the user presses "Join" or writes another text.
    JoinWithLink(Secret<String>),
    /// Close the join dialog without joining.
    CancelJoin,
    /// Join with what the dialog holds.
    ContinueJoin,
    /// Trust the key the user was shown, and enter: the six words of the
    /// key a party presents, or the hash a join code names its key by
    /// ([`TrustKind::asks_about`](crate::model::TrustKind::asks_about)). It
    /// does nothing when another key is asked about by now.
    TrustParty(String),
    /// Leave the check of a party's key without trusting it.
    CancelTrust,
    /// Whether the key becomes the party's pin when it is trusted.
    SetRememberKey(bool),
    /// Copy the fingerprint of the party's key.
    CopyPartyKey,
    /// Copy the user's key fingerprint to the clipboard.
    CopyFingerprint,
    /// Open the settings of the party in view, on a page.
    ShowPartySettings(PartySettingsPage),
    /// Go back from the party's settings to its channels.
    ClosePartySettings,
    /// Open the menu of the party, or close it when it is open.
    TogglePartyMenu,
    /// Open the dialog of a new join code from the party menu: it asks the
    /// role, the lifetime and the note, makes the code, and shows it once.
    CreatePartyJoinCode,
    /// Ask for the name of a new voice room (`true`) or text channel.
    AskCreateChannel {
        voice: bool,
    },
    /// Ask for a new name for a channel.
    AskRenameChannel(AdminChannel),
    /// Ask before a channel is deleted.
    AskDeleteChannel(AdminChannel),
    /// Ask before the user leaves the party in view.
    AskLeaveParty,
    /// Whether the text channel being created is private.
    SetPromptPrivate(bool),
    /// Open the menu of a channel of the channel list.
    OpenChannelMenu(AdminChannel),
    /// Open the settings of the party on a channel.
    ShowChannelSettings(AdminChannel),
    /// Open the card of a member of the members panel, or close it when it
    /// is theirs that is open.
    ToggleProfileCard(UserId),
    /// Do not hear the member of the open card, or hear them again.
    SetMutedForMe(bool),
    /// Copy the fingerprint of the member of the open card.
    CopyMemberFingerprint,
    /// Stop trying to get back to the party that was lost.
    CancelReconnect,
    /// Leave the voice room for sure: as [`Command::LeaveRoom`], and when
    /// the party of the room is lost, stop trying to get back to it, or the
    /// user would be in the room again.
    GiveUpRoom,
    /// Send a short notice away, by its id.
    DismissToast(u32),
    /// Start sharing a source after asking what exactly, or stop sharing
    /// it. A screen asks in the share dialog, a camera in the camera menu,
    /// music in the music menu.
    ChooseShare(StreamSource),
    /// Share the window the user works in at once, as the last screen or
    /// window was shared, or stop sharing the screen.
    ShareActiveWindow,
    /// Show the sources of one kind in the share dialog.
    SetShareKind(ShareKind),
    /// Choose a source in the share dialog, by its id.
    SelectShareSource(u32),
    /// Whether the sound of what is shared goes with it.
    SetShareWithAudio(bool),
    /// Look again for what can be shared.
    RefreshShareSources,
    /// Share the chosen source into the room.
    StartSharing,
    /// Close the share dialog without sharing.
    CancelShare,
    /// Choose a camera in the camera menu, by its id.
    SelectCamera(u32),
    /// Look again for the cameras of the machine.
    RefreshCameras,
    /// Turn the chosen camera on: it becomes a stream of the room.
    StartCamera,
    /// Close the camera menu without turning a camera on.
    CloseCameraMenu,
    /// Go on with the camera of the other side of the phone, in the stream
    /// that runs. In the camera menu that is
    /// [`SelectCamera`](Self::SelectCamera).
    TurnCamera,
    /// Close the camera menu, and show what the application may do in the
    /// settings of the phone. That is the shell's to carry out.
    OpenPhoneSettings,
    /// Choose what to share as music in the music menu, by its id.
    SelectMusicSource(u32),
    /// Look again for what can be shared as music.
    RefreshMusicSources,
    /// Share what is chosen in the music menu into the room.
    StartMusic,
    /// Close the music menu without sharing.
    CloseMusicMenu,
    /// Do not hear the music a member shares, or hear it again.
    SetMusicMuted(UserId, bool),
    /// How loud the music a member shares is for the user, in percent.
    SetMusicVolume(UserId, i32),
    /// Choose where the new key will live.
    SetKeyHome(KeyHome),
    /// Make an identity with the name in the field.
    CreateIdentity,
    /// Go from creating an identity to bringing one back.
    ShowRestore,
    /// Choose how the key to bring back was kept.
    SetRestoreMethod(RestoreMethod),
    /// Choose the key file to restore from.
    ChooseKeyFile,
    /// Go back from restoring to creating an identity.
    BackToCreate,
    /// Bring the identity back with what the step holds: read the phrase
    /// and show the fingerprint of its key first, then store it once the
    /// user says it is theirs.
    RestoreIdentity,
    /// Ask whether to remove the identity from this device, to make or
    /// bring back another.
    UseAnotherIdentity,
    /// Copy the recovery phrase.
    CopyRecoveryPhrase,
    /// Save the recovery phrase as a file.
    SaveRecoveryPhrase,
    /// The user says they wrote the recovery phrase down, or takes it back.
    SetPhraseWritten(bool),
    /// Leave the recovery phrase behind and enter the application.
    FinishBackup,
    /// Go on from the dialog about a key: make the passkey, add the key,
    /// give the PIN, try again.
    KeyDialogAccept,
    /// Take the way around the dialog offers: another key, this device, the
    /// recovery phrase.
    KeyDialogAlternative,
    /// Close the dialog about a key and change nothing. It ends the request
    /// to a key that is under way, also one without a dialog in this window:
    /// the card and the row of a key that is asked for a touch send it.
    KeyDialogCancel,
    /// Show the PIN as it is typed, or hide it again.
    SetPinShown(bool),
    /// Edit the user's own name in this party, in place.
    StartRename,
    /// Take the edited name as the user's name in this party.
    CommitRename,
    /// Stop editing the name and keep the old one.
    CancelRename,
    /// Go through with what the small dialog holds.
    AcceptPrompt,
    /// Close the small dialog and change nothing.
    CancelPrompt,
    /// Move a channel one place up in the list of its kind, or one down.
    MoveChannel {
        channel: AdminChannel,
        up: bool,
    },
    /// A press on a row of the dialog that picks people or roles, by the
    /// number of the row's id: the pick itself, or a tick where several
    /// rows are chosen.
    Pick(u64),
    /// Read the licences of what others made, unless they were read.
    ReadLicences,
    /// Something the settings of the party ask for.
    Admin(AdminCommand),
    /// Something about reporting, or about what was reported.
    Reports(ReportCommand),
    /// Something about the plugins of the party.
    Plugins(PluginCommand),
    /// Something about what they run in the voice channels.
    Activities(ActivityCommand),
}

impl Command {
    /// Whether the user goes on typing after it, wherever they gave it.
    pub(crate) const fn typing_goes_on(&self) -> bool {
        matches!(
            self,
            Self::SendDraft
                | Self::PickMention(_)
                | Self::RetryMessage(_)
                | Self::ShowNewestMessages
        )
    }
}
