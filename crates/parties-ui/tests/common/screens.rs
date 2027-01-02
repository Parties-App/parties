//! Every screen the fixtures draw, for the tests that look at all of them.

use lurq::app::{App, Tree};
use parties_ui::{
    Command, Shell, ShellModel,
    commands::AdminCommand,
    fixtures::{
        self, ATTACHMENT_SCOREBOARD, MESSAGE_SARA, Pictures, ROOM_LATE_NIGHT,
        hotkeys::{on_linux, push_to_talk_on_linux, push_to_talk_unread, with_keys_unread},
        party_plugins::{self, QUIZ_NIGHT, READING_CORNER, WORD_DUEL},
    },
    model::{
        AdminChannel, AppSwitch, FullPicture, KeyReader, ListField, PartySettingsPage, Pasted,
        PluginsOffer, PluginsState, SettingsPage, ShellState, Unread, Unseen, UserId,
        VoiceBlockMenu,
    },
    theme::{
        self,
        metrics::{WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH},
    },
};

use super::{audit::Node, over_stream, tree_for};

mod activities;

/// Ten files, as many as a message takes, with names of every length.
pub fn ten_files() -> Pasted {
    let names = (1..=10).map(|n| format!("Match report{}", " 20261223".repeat(n)));
    Pasted::Files(names.map(Into::into).collect())
}

/// The sizes a window is audited at, in logical pixels: the smallest, the
/// ones between, and a maximised window of a 4K monitor at 200 %, 150 %
/// and 100 %.
pub const SIZES: [(u32, u32); 9] = [
    (WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT),
    (1280, 720),
    (1366, 768),
    (1440, 900),
    (1600, 900),
    (1920, 1080),
    (2160, 1350),
    (2560, 1440),
    (3840, 2160),
];

/// The ids of what keeps the keyboard while it is open, the topmost first: a
/// press beside it, or Escape, closes it, and nothing else is in reach.
const LAYERS: [&str; 16] = [
    "list-popup",
    "message-menu",
    "picture-menu",
    "member-menu",
    "stream-menu",
    "presence-menu",
    "party-menu-list",
    "channel-menu",
    "home-party-menu",
    "activity-menu",
    "activity-line-menu",
    "activity-page-menu",
    "emoji-picker",
    "dialog-layer",
    "picture-viewer",
    "profile-card",
];

/// The layer of [`LAYERS`] that is on top.
pub fn on_top(nodes: &[Node]) -> Option<&'static str> {
    LAYERS
        .into_iter()
        .find(|layer| nodes.iter().any(|node| node.id.as_deref() == Some(layer)))
}

/// A screen: its name, the state it starts from and what is done to it.
pub struct Screen {
    pub name: String,
    pub state: ShellState,
    open: Vec<Command>,
    /// Its names are the longest a party admits
    /// ([`fixtures::with_long_names`]).
    pub long: bool,
}

fn screen(name: &str, state: ShellState) -> Screen {
    Screen {
        name: name.to_owned(),
        state,
        open: Vec::new(),
        long: false,
    }
}

fn opened(name: &str, state: ShellState, open: impl IntoIterator<Item = Command>) -> Screen {
    Screen {
        name: name.to_owned(),
        state,
        open: open.into_iter().collect(),
        long: false,
    }
}

/// `screen` with the longest names ([`fixtures::with_long_names`]).
fn long(mut screen: Screen) -> Screen {
    screen.name = format!("long names / {}", screen.name);
    screen.state = fixtures::with_long_names(screen.state);
    screen.long = true;
    screen
}

/// `state` with a menu of the voice block open.
fn with_menu(mut state: ShellState, menu: VoiceBlockMenu) -> ShellState {
    state.open_menu = Some(menu);
    state
}

/// `state` with the viewer on its picture, which came to `full`.
fn viewing(state: ShellState, full: FullPicture) -> ShellState {
    let model = ShellModel::new(state);
    model.dispatch(Command::OpenPicture(ATTACHMENT_SCOREBOARD));
    let mut state = model.snapshot();
    if let Some(viewer) = &mut state.chat.viewer {
        viewer.full = full;
        // One of several, so that the arrows are there.
        (viewer.place, viewer.count) = (2, 3);
    }
    state
}

/// Every screen, dialog, menu and page the fixtures draw. They come from a
/// function each kind: a state is large, and what a function makes of them
/// lies on its stack all at once.
pub fn screens() -> Vec<Screen> {
    let mut all = before_a_party();
    all.extend(rooms_and_streams());
    all.extend(menus_and_dialogs());
    all.extend(pages());
    all.extend(without_keys());
    all.extend(reports());
    all.extend(plugins());
    all.extend(activities::screens());
    all.extend(with_long_names());
    all
}

/// The pages of Settings that differ in a client that reads no keys, or hears
/// them only while its window is in front.
fn without_keys() -> Vec<Screen> {
    let mut all = Vec::new();
    for why in [Unread::NotOnThisSystem, Unread::OffForThisRun] {
        let settings = |page| fixtures::glass_settings(&Pictures::none(), page);
        all.push(screen(
            &format!("no shortcuts, {why:?}"),
            with_keys_unread(settings(SettingsPage::Hotkeys), why),
        ));
        all.push(screen(
            &format!("no push to talk, {why:?}"),
            push_to_talk_unread(settings(SettingsPage::VoiceAndAudio), why),
        ));
    }
    let settings = |page| fixtures::glass_settings(&Pictures::none(), page);
    let in_front = KeyReader::InFrontForGood;
    all.push(screen(
        "shortcuts heard in front",
        on_linux(settings(SettingsPage::Hotkeys), in_front),
    ));
    for has_key in [true, false] {
        let voice = settings(SettingsPage::VoiceAndAudio);
        all.push(screen(
            &format!("push to talk heard in front, a key: {has_key}"),
            push_to_talk_on_linux(voice, in_front, has_key),
        ));
    }
    all
}

/// The first run, Home, the join dialog, and the states of single settings.
fn before_a_party() -> Vec<Screen> {
    let none = Pictures::none();
    let settings = |page| fixtures::glass_settings(&none, page);
    let updates = |what: &str| {
        let page = settings(SettingsPage::AppAndNotifications);
        let state = fixtures::app::with_updates(page, what).expect("a state of the updates");
        screen(&format!("updates, {what}"), state)
    };
    vec![
        screen("links in messages", fixtures::glass_links(&none)),
        screen(
            "the sound off",
            fixtures::app::with_sound_off(settings(SettingsPage::AppAndNotifications)),
        ),
        screen(
            "do not disturb",
            fixtures::app::with_do_not_disturb(settings(SettingsPage::AppAndNotifications)),
        ),
        screen(
            "no shortcut set",
            fixtures::without_shortcuts(settings(SettingsPage::Hotkeys)),
        ),
        screen(
            "push to talk without a key",
            fixtures::push_to_talk_without_a_key(settings(SettingsPage::VoiceAndAudio)),
        ),
        updates("none"),
        updates("feature"),
        updates("removed"),
        updates("data"),
        updates("long"),
        updates("looking"),
        updates("failed"),
        updates("list-0"),
        updates("list"),
        updates("list-100"),
        screen("welcome", fixtures::glass_welcome(&none)),
        screen("restore", fixtures::glass_restore(&none)),
        screen("backup", fixtures::glass_backup(&none)),
        screen("home", fixtures::glass_home(&none)),
        screen("home without parties", fixtures::glass_home_with(&none, 0)),
        screen("home with 12 parties", fixtures::glass_home_with(&none, 12)),
        screen("home with 40 parties", fixtures::glass_home_with(&none, 40)),
        screen("join", fixtures::glass_join(&none)),
        opened(
            "join, empty",
            fixtures::glass_home(&none),
            [Command::JoinWithCode],
        ),
    ]
}

/// What a party is asked about before it opens, its chat and its rooms.
fn rooms_and_streams() -> Vec<Screen> {
    let none = Pictures::none();
    let party = || fixtures::glass_shell(&none);
    let room = || fixtures::glass_room(&none);
    vec![
        screen("trust", fixtures::glass_trust(&none)),
        screen("key changed", fixtures::glass_key_changed(&none)),
        screen("notices", fixtures::glass_notices(&none)),
        screen("party", party()),
        screen("room", room()),
        screen("streams", fixtures::glass_streams(&none)),
        screen("stream previews", fixtures::glass_stream_previews(&none)),
        screen("stream", fixtures::glass_stream(&none)),
        screen("stream with a camera", fixtures::glass_stream_camera(&none)),
        screen("streams in the strip", fixtures::glass_strip(&none, 3, 2)),
        screen("many in the strip", fixtures::glass_strip(&none, 8, 20)),
        screen("popped out", fixtures::glass_pop_out(&none)),
        screen("share", fixtures::glass_share(&none)),
        screen("camera menu", fixtures::glass_camera_menu(&none)),
        screen("music menu", fixtures::glass_music_menu(&none)),
        screen("music in the rooms", fixtures::glass_music(&none)),
        screen("a room of one", fixtures::glass_people(&none, 1, false)),
        screen("a room of twelve", fixtures::glass_people(&none, 12, true)),
        screen("a room of forty", fixtures::glass_people(&none, 40, false)),
        opened(
            "profile card with music",
            fixtures::glass_music(&none),
            [Command::ToggleProfileCard(UserId(2))],
        ),
        screen("crop", fixtures::glass_crop(&none)),
        screen(
            "share diagnostics",
            fixtures::glass_share_diagnostics(&none),
        ),
        screen("overlay", fixtures::glass_overlay(&none)),
    ]
}

/// What lies over a view.
fn menus_and_dialogs() -> Vec<Screen> {
    let none = Pictures::none();
    let party = || fixtures::glass_shell(&none);
    let room = || fixtures::glass_room(&none);
    let admin = |page| fixtures::glass_party_settings(&none, page);
    let settings = |page| fixtures::glass_settings(&none, page);
    vec![
        opened("party menu", party(), [Command::TogglePartyMenu]),
        opened(
            "channel menu",
            party(),
            [Command::OpenChannelMenu(AdminChannel::Voice(
                ROOM_LATE_NIGHT,
            ))],
        ),
        opened(
            "profile card",
            party(),
            [Command::ToggleProfileCard(UserId(2))],
        ),
        opened(
            "create a room",
            party(),
            [Command::AskCreateChannel { voice: true }],
        ),
        opened(
            "create a channel",
            party(),
            [Command::AskCreateChannel { voice: false }],
        ),
        opened(
            "rename",
            party(),
            [Command::AskRenameChannel(AdminChannel::Voice(
                ROOM_LATE_NIGHT,
            ))],
        ),
        opened("join code, asked", party(), [Command::CreatePartyJoinCode]),
        opened(
            "join code",
            party(),
            [Command::CreatePartyJoinCode, Command::AcceptPrompt],
        ),
        opened(
            "kick",
            party(),
            [Command::Admin(AdminCommand::KickMember(UserId(5)))],
        ),
        opened(
            "message menu",
            party(),
            [Command::OpenMessageMenu(MESSAGE_SARA)],
        ),
        opened(
            "picture menu",
            party(),
            [Command::OpenPictureMenu(ATTACHMENT_SCOREBOARD)],
        ),
        screen("picture viewer", viewing(party(), FullPicture::Ready)),
        screen(
            "picture viewer, not loaded",
            viewing(party(), FullPicture::Failed),
        ),
        screen(
            "picture viewer, no picture",
            viewing(party(), FullPicture::NotShown),
        ),
        opened(
            "picture viewer, its menu",
            viewing(party(), FullPicture::Ready),
            [Command::OpenPictureMenu(ATTACHMENT_SCOREBOARD)],
        ),
        screen(
            "new messages further down",
            fixtures::glass_chat_behind(&none, Unseen::Count(120)),
        ),
        screen(
            "newer messages than the list has",
            fixtures::glass_chat_behind(&none, Unseen::Unknown),
        ),
        opened("pinned", party(), [Command::TogglePinned]),
        opened("search", party(), [Command::ToggleSearch]),
        opened(
            "reply",
            party(),
            [
                Command::ReplyTo(MESSAGE_SARA),
                Command::AttachFile,
                Command::AttachFile,
            ],
        ),
        opened("ten files", party(), [Command::AttachPasted(ten_files())]),
        screen("stream menu", with_menu(room(), VoiceBlockMenu::Stream)),
        screen("presence menu", with_menu(room(), VoiceBlockMenu::Presence)),
        opened(
            "the overlay over the room",
            room(),
            [Command::SetAppSwitch(AppSwitch::DiagnosticsOverlay, true)],
        ),
        opened(
            "a list of a field",
            settings(SettingsPage::VoiceAndAudio),
            [Command::OpenList(ListField::InputDevice)],
        ),
        opened(
            "the recovery phrase",
            settings(SettingsPage::Keys),
            [Command::ShowRecoveryPhrase],
        ),
        opened(
            "the picture of the profile",
            settings(SettingsPage::Profile),
            [Command::ChangePicture],
        ),
        opened(
            "the QR code of a join link",
            admin(PartySettingsPage::JoinCodes),
            [Command::Admin(AdminCommand::ShowJoinQr)],
        ),
        opened(
            "a holder for a role",
            admin(PartySettingsPage::Roles),
            [Command::Admin(AdminCommand::AddRoleHolder)],
        ),
        opened(
            "the roles of a member",
            admin(PartySettingsPage::Members),
            [Command::Admin(AdminCommand::ChangeMemberRoles(UserId(4)))],
        ),
        opened(
            "the nickname of a member",
            admin(PartySettingsPage::Members),
            [Command::Admin(AdminCommand::ChangeMemberNickname(UserId(
                4,
            )))],
        ),
    ]
}

/// Every page of the settings and of those of a party, and every dialog
/// about a key.
fn pages() -> Vec<Screen> {
    let none = Pictures::none();
    let admin = |page| fixtures::glass_party_settings(&none, page);
    let settings = |page| fixtures::glass_settings(&none, page);
    let mut all = Vec::new();
    for page in SettingsPage::ALL {
        all.push(screen(
            &format!("settings / {}", page.slug()),
            settings(page),
        ));
    }
    for page in PartySettingsPage::ALL {
        all.push(screen(
            &format!("party settings / {}", page.slug()),
            admin(page),
        ));
    }
    for name in fixtures::KEY_DIALOGS {
        if let Some(state) = fixtures::glass_key_dialog(&none, name) {
            all.push(screen(&format!("key dialog / {name}"), state));
        }
    }
    for name in fixtures::KEY_REQUESTS {
        let states = [
            ("key request", fixtures::glass_key_request(&none, name)),
            ("key missing", fixtures::glass_key_missing(&none, name)),
        ];
        for (what, state) in states {
            let state = state.expect("a state of the key");
            all.push(screen(&format!("{what} / {name}"), state.clone()));
            all.push(long(screen(&format!("{what} / {name}"), state)));
        }
    }
    all
}

/// The dialog that reports, and the page with a report opened.
fn reports() -> Vec<Screen> {
    let none = Pictures::none();
    let mut all = Vec::new();
    for (name, shown) in [
        ("a report of a message", fixtures::REPORT_MAKS),
        ("a report of a person", fixtures::REPORT_IVAN),
        ("a settled report", fixtures::REPORT_SETTLED),
    ] {
        all.push(screen(name, fixtures::glass_reports(&none, Some(shown))));
    }
    for (name, about_message) in [("report a message", true), ("report a person", false)] {
        let dialog = fixtures::glass_report_dialog(&none, about_message);
        all.push(screen(name, dialog));
    }
    all
}

/// The page of the plugins in each of its states, and its two dialogs.
fn plugins() -> Vec<Screen> {
    let none = Pictures::none();
    let mut all = Vec::new();
    for id in [WORD_DUEL, QUIZ_NIGHT, READING_CORNER] {
        let name = format!("party settings / plugins, {id}");
        all.push(screen(&name, party_plugins::glass_plugins(&none, id)));
    }
    let mut offers = party_plugins::glass_plugins_all_off(&none);
    party_plugins::edit(&mut offers, |page| page.nobody_may = PluginsOffer::Offered);
    let mut failed = party_plugins::glass_no_plugins(&none);
    party_plugins::edit(&mut failed, |page| page.state = PluginsState::Failed);
    let states = [
        ("all off, and nobody may", offers),
        ("failed", failed),
        ("none", party_plugins::glass_no_plugins(&none)),
        ("no room", party_plugins::glass_plugins_without_room(&none)),
        (
            "stopped for good",
            party_plugins::glass_plugins_stopped_for_good(&none),
        ),
        ("a new one", party_plugins::glass_plugins_new(&none)),
        (
            "its own word",
            party_plugins::glass_plugins_with_its_word(&none),
        ),
        (
            "a manager",
            party_plugins::glass_plugins_of_a_manager(&none),
        ),
        ("the channels", party_plugins::glass_plugin_channels(&none)),
        ("removing one", party_plugins::glass_plugin_remove(&none)),
        ("settings", party_plugins::glass_plugin_settings(&none)),
        ("wrong", party_plugins::glass_plugin_settings_wrong(&none)),
        (
            "missing",
            party_plugins::glass_plugin_settings_missing(&none),
        ),
    ];
    all.extend(states.map(|(name, state)| screen(&format!("plugins / {name}"), state)));
    all
}

/// Some of the same screens with the longest names a party admits.
fn with_long_names() -> Vec<Screen> {
    let none = Pictures::none();
    let party = || fixtures::glass_shell(&none);
    let room = || fixtures::glass_room(&none);
    let admin = |page| fixtures::glass_party_settings(&none, page);
    let settings = |page| fixtures::glass_settings(&none, page);
    [
        screen("home", fixtures::glass_home_with(&none, 12)),
        screen("party", party()),
        screen("room", room()),
        screen("streams", fixtures::glass_streams(&none)),
        screen("stream", fixtures::glass_stream(&none)),
        screen("stream with a camera", fixtures::glass_stream_camera(&none)),
        screen("streams in the strip", fixtures::glass_strip(&none, 3, 2)),
        screen("share", fixtures::glass_share(&none)),
        opened("party menu", party(), [Command::TogglePartyMenu]),
        opened(
            "profile card",
            party(),
            [Command::ToggleProfileCard(UserId(2))],
        ),
        opened("pinned", party(), [Command::TogglePinned]),
        screen("picture viewer", viewing(party(), FullPicture::Ready)),
        screen("settings / profile", settings(SettingsPage::Profile)),
        screen(
            "party settings / overview",
            admin(PartySettingsPage::Overview),
        ),
        screen(
            "party settings / members",
            admin(PartySettingsPage::Members),
        ),
        screen("party settings / roles", admin(PartySettingsPage::Roles)),
        screen(
            "party settings / channels",
            admin(PartySettingsPage::Channels),
        ),
        screen(
            "party settings / plugins",
            party_plugins::glass_plugins(&none, QUIZ_NIGHT),
        ),
        screen(
            "plugins / the channels",
            party_plugins::glass_plugin_channels(&none),
        ),
        screen(
            "plugins / removing one",
            party_plugins::glass_plugin_remove(&none),
        ),
    ]
    .map(long)
    .into()
}

/// The state of the window on `screen`.
pub fn state_of(screen: &Screen) -> ShellState {
    let model = ShellModel::new(screen.state.clone());
    for command in &screen.open {
        model.dispatch(command.clone());
    }
    model.snapshot()
}

/// `screen` in a window of `size`, laid out.
pub fn drawn(screen: &Screen, size: (u32, u32)) -> (App, Tree) {
    let mut app = App::new();
    theme::install(&mut app);
    let mut tree = tree_for(&app, false);
    tree.resize(size.0, size.1);
    let model = ShellModel::new(screen.state.clone());
    tree.mount_root::<Shell>(&mut app, model.clone());
    tree.pass_headless(&mut app);
    for command in &screen.open {
        model.dispatch(command.clone());
        tree.pass_headless(&mut app);
    }
    // Once more: what a pass asked to be drawn again has been.
    tree.pass_headless(&mut app);
    // The bar of a watched stream is there only under the pointer.
    over_stream(&mut app, &mut tree);
    (app, tree)
}
