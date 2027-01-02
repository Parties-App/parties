//! What `--open` and the step `open:` show: the dialogs, menus and cards the
//! example can start with.

use std::path::Path;

use parties_ui::{
    Command, ShellModel,
    commands::AdminCommand,
    fixtures::{
        self, MESSAGE_SARA, Pictures, ROOM_LATE_NIGHT,
        hotkeys::{on_linux, push_to_talk_on_linux},
    },
    model::{
        AdminChannel, AppSwitch, KeyReader, ListField, Pasted, StreamSource, Unread, Unseen, UserId,
    },
};

use crate::usage;

#[path = "open/activities.rs"]
mod activities;
#[path = "open/page.rs"]
pub mod page;
#[path = "open/party_plugins.rs"]
mod party_plugins;
#[path = "open/plugins.rs"]
mod plugins;
#[path = "open/reports.rs"]
mod reports;
#[path = "open/viewer.rs"]
mod viewer;

/// The design's pictures: files Pencil generated into the repository's
/// `images/` folder. Without them the fixture falls back to monograms.
pub fn pictures() -> Pictures {
    Pictures::from_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../images"))
}

/// Opens what `--open` names, the way a person would: with commands.
pub fn open_at_start(model: &ShellModel, what: &str) {
    let typed = |name: &str| model.prompt_name_signal().set(name.to_owned());
    match what {
        "party-menu" => model.dispatch(Command::TogglePartyMenu),
        "create-room" => {
            model.dispatch(Command::AskCreateChannel { voice: true });
            typed("Strategy");
        }
        "create-channel" => {
            model.dispatch(Command::AskCreateChannel { voice: false });
            typed("strategy-notes");
        }
        "rename" => model.dispatch(Command::AskRenameChannel(AdminChannel::Voice(
            ROOM_LATE_NIGHT,
        ))),
        // The dialog that asks about a new code, and the code it made.
        "join-code-ask" => model.dispatch(Command::CreatePartyJoinCode),
        "join-code" => {
            model.dispatch(Command::CreatePartyJoinCode);
            model.dispatch(Command::AcceptPrompt);
        }
        "profile" => model.dispatch(Command::ToggleProfileCard(UserId(2))),
        // The room while members share music, and the card of one of them.
        "music" => model.apply(fixtures::glass_music(&pictures())),
        "music-card" => {
            model.apply(fixtures::glass_music(&pictures()));
            model.dispatch(Command::ToggleProfileCard(UserId(2)));
        }
        // "people-3", "people-12-music": the room with so many people in it.
        people if people.starts_with("people-") => {
            let (count, music) = match people["people-".len()..].split_once('-') {
                Some((count, "music")) => (count, true),
                Some(_) => ("", false),
                None => (&people["people-".len()..], false),
            };
            match count.parse() {
                Ok(count) => model.apply(fixtures::glass_people(&pictures(), count, music)),
                Err(_) => usage("--open people-<count> or people-<count>-music"),
            }
        }
        // A chat whose messages hold links.
        "links" => model.apply(fixtures::glass_links(&pictures())),
        // "strip-3-2", "strip-3-2-popped": a stream that is watched over a
        // strip of three streams and two people.
        strip if strip.starts_with("strip-") => {
            let mut parts = strip["strip-".len()..].split('-');
            let mut count = || parts.next()?.parse().ok();
            let (Some(streams), Some(people)) = (count(), count()) else {
                usage("--open strip-<streams>-<people> or strip-<streams>-<people>-popped");
            };
            let mut state = fixtures::glass_strip(&pictures(), streams, people);
            if let (Some("popped"), Some(view)) = (parts.next(), state.watching.streams.first_mut())
            {
                view.popped_out = true;
            }
            model.apply(state);
        }
        // "canvas-3", "canvas-5-mixed": so many streams watched at once, all
        // of the shape of a screen or each of another. "canvas-8-of-9": one
        // more is shared. "canvas-3-apart-1": the last is in its own window.
        canvas if canvas.starts_with("canvas-") => {
            let parts: Vec<&str> = canvas.split('-').skip(1).collect();
            let number = |text: &str| -> usize {
                text.parse().unwrap_or_else(|_| {
                    usage("--open canvas-<streams>[-mixed|-of-<shared>|-apart-<streams>]")
                })
            };
            let count = number(parts[0]);
            let (shared, apart, sizes) = match parts[1..] {
                ["mixed"] => (count, 0, &fixtures::MIXED[..]),
                ["of", shared] => (number(shared), 0, &fixtures::MIXED[..1]),
                ["apart", apart] => (count, number(apart), &fixtures::MIXED[..1]),
                [] => (count, 0, &fixtures::MIXED[..1]),
                _ => (number(""), 0, &[][..]),
            };
            let mut state = fixtures::glass_canvas(&pictures(), shared);
            state.watching.streams.truncate(count);
            for view in state.watching.streams.iter_mut().rev().take(apart) {
                view.popped_out = true;
            }
            let surfaces = fixtures::canvas_pictures(&state, sizes);
            model.apply(state);
            model.set_stream_surfaces(surfaces);
        }
        // Members of whom nothing is told under their names.
        "quiet-members" => model.apply(fixtures::glass_quiet_members(&pictures())),
        "channel-menu" => model.dispatch(Command::OpenChannelMenu(AdminChannel::Voice(
            ROOM_LATE_NIGHT,
        ))),
        "kick" => model.dispatch(Command::Admin(AdminCommand::KickMember(UserId(5)))),
        // The join dialog as Home's button opens it: its field empty.
        "join" => model.dispatch(Command::JoinWithCode),
        "crop" => {
            model.dispatch(Command::ChangePicture);
            model.crop_zoom_signal().set(160);
            model.crop_center_signal().set((0.5, 0.45));
        }
        "phrase" => model.dispatch(Command::ShowRecoveryPhrase),
        // The link of the code the Join codes page just created.
        "qr" => model.dispatch(Command::Admin(AdminCommand::ShowJoinQr)),
        "list" => model.dispatch(Command::OpenList(ListField::InputDevice)),
        "pick-holder" => model.dispatch(Command::Admin(AdminCommand::AddRoleHolder)),
        "pick-roles" => model.dispatch(Command::Admin(AdminCommand::ChangeMemberRoles(UserId(4)))),
        "nickname" => model.dispatch(Command::Admin(AdminCommand::ChangeMemberNickname(UserId(
            4,
        )))),
        // "newest-quiet", "newest-some", "newest-12": the button down to the
        // newest message, and what it says.
        newest if newest.starts_with("newest-") => {
            let unseen = match &newest["newest-".len()..] {
                "quiet" => Unseen::Nothing,
                "some" => Unseen::Unknown,
                count => count.parse().map(Unseen::Count).unwrap_or_else(|_| {
                    usage("--open newest-quiet, newest-some or newest-<count>")
                }),
            };
            model.apply(fixtures::glass_chat_behind(&pictures(), unseen));
        }
        "message-menu" => model.dispatch(Command::OpenMessageMenu(MESSAGE_SARA)),
        "pinned" => model.dispatch(Command::TogglePinned),
        "search" => {
            model.dispatch(Command::ToggleSearch);
            model.chat_search_signal().set("the".to_owned());
            model.dispatch(Command::RunSearch);
        }
        // The composer answering a message, with two files attached.
        "reply" => {
            model.dispatch(Command::ReplyTo(MESSAGE_SARA));
            model.dispatch(Command::AttachFile);
            model.dispatch(Command::AttachFile);
            model
                .draft_signal()
                .set("Both are in the pins now".to_owned());
        }
        // The card of the stream the user watches: ivan's screen.
        "diagnostics" => {
            model.dispatch(Command::WatchStream(UserId(4), StreamSource::Screen));
            let screen = (UserId(4), StreamSource::Screen);
            model.dispatch(Command::SetStreamDiagnostics(screen, true));
        }
        // The card of the user's own screen share, over the tiles.
        "share-diagnostics" => {
            let mut now = model.snapshot();
            fixtures::diagnostics::open_share(&mut now);
            model.apply(now);
        }
        // Ten files on the message being written: as many as it takes.
        "ten-files" => {
            let files = (1..=10).map(|n| format!("Match report {n}.pdf").into());
            model.dispatch(Command::AttachPasted(Pasted::Files(files.collect())));
        }
        // The overlay, as the switch of the App page and the hotkey show it.
        "overlay" => model.dispatch(Command::SetAppSwitch(AppSwitch::DiagnosticsOverlay, true)),
        // The App page with the sound "Off", and of a user who asked not to
        // be disturbed.
        "sound-off" => model.apply(fixtures::app::with_sound_off(model.snapshot())),
        "do-not-disturb" => model.apply(fixtures::app::with_do_not_disturb(model.snapshot())),
        // A page of Settings of a user who set no shortcut, and of one who
        // chose push to talk without a key.
        "no-shortcuts" => model.apply(fixtures::without_shortcuts(model.snapshot())),
        "no-talk-key" => model.apply(fixtures::push_to_talk_without_a_key(model.snapshot())),
        // The same pages in a client that reads no keys, and the voice page of
        // a user who chose push to talk before.
        "keys-not-on-system" => keys_unread(model, false, Unread::NotOnThisSystem),
        "keys-off" => keys_unread(model, false, Unread::OffForThisRun),
        "no-talk-not-on-system" => keys_unread(model, true, Unread::NotOnThisSystem),
        "no-talk-off" => keys_unread(model, true, Unread::OffForThisRun),
        // The page of the shortcuts on Linux, where they are heard everywhere and
        // in front only, and the voice page of somebody who chose push to talk
        // where a key is heard in front only, with a key and without.
        "keys-on-linux" => model.apply(on_linux(model.snapshot(), KeyReader::Everywhere)),
        "keys-in-front" => model.apply(on_linux(model.snapshot(), KeyReader::InFrontForGood)),
        "talks-in-front" => talks_in_front(model, true),
        "no-talk-in-front" => talks_in_front(model, false),
        // "key-unlock", "key-pin" and the others: a dialog about a key.
        key if key.starts_with("key-") => {
            let name = &key["key-".len()..];
            match fixtures::glass_key_dialog(&Pictures::none(), name) {
                Some(state) => {
                    let mut now = model.snapshot();
                    now.key_dialog = state.key_dialog;
                    model.apply(now);
                }
                None => usage(&format!("unknown dialog about a key: {name}")),
            }
        }
        other if page::page(Some(other), None).is_some() => {}
        other if fixtures::app::show_updates(model, other) => {}
        other if viewer::open(model, other) => {}
        other if reports::open(model, other) => {}
        other if activities::open(model, other).is_some() => {}
        other if plugins::open(model, other) => {}
        other if party_plugins::open(model, other) => {}
        other => usage(&format!(
            "unknown --open {other}: use party-menu, channel-menu, profile, create-room, create-channel, rename, \
             join-code-ask, join-code, kick, join, crop, phrase, qr, list, pick-holder, pick-roles, nickname, \
             message-menu, picture-menu[-corner], viewer[-<state>], music, music-card, people-<count>, \
             people-<count>-music, strip-<streams>-<people>[-popped], canvas-<streams>[-mixed|-of-<shared>|-apart-<streams>], \
             quiet-members, page-music[-<w>x<h>], page-poker[-<w>x<h>], newest-<count>, newest-quiet, \
             newest-some, pinned, search, reply, ten-files, diagnostics, \
             share-diagnostics, overlay, sound-off, do-not-disturb, no-shortcuts, no-talk-key, \
             keys-not-on-system, keys-off, no-talk-not-on-system, no-talk-off, keys-on-linux, keys-in-front, \
             talks-in-front, no-talk-in-front, key-<name>, plugin-chat, plugin-pinned, plugin-reply, plugin-menu, \
             party-plugins[-<state>], activities[-<menu|kinds|many|end|line-menu|trust[-long]>], \
             activity-page-[music-|strip-|beside-<streams>-]<width>, activity-page-<what its frame says>, \
             storage-<both|pictures|plugins|nothing|no-place>, \
             report[-person|-ready|-sending|-refused[-long]] or \
             reports-<message|person|settled|deleted|hidden|long|settling|loading|failed|none|none-open|refused>"
        )),
    }
}

/// The window on show where a key is heard in front only, of a user who chose
/// push to talk.
fn talks_in_front(model: &ShellModel, has_key: bool) {
    let reader = KeyReader::InFrontForGood;
    model.apply(push_to_talk_on_linux(model.snapshot(), reader, has_key));
}

/// The window on show in a client that reads no keys, for the reason `why`.
fn keys_unread(model: &ShellModel, push_to_talk: bool, why: Unread) {
    let state = model.snapshot();
    model.apply(if push_to_talk {
        fixtures::hotkeys::push_to_talk_unread(state, why)
    } else {
        fixtures::hotkeys::with_keys_unread(state, why)
    });
}
