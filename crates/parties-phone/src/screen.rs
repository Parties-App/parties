//! What the screen of the phone does for a stream: the bars of the system leave
//! one that fills the phone, and the light stays on while the user looks at one,
//! or while their own camera is on. And what it does for a voice room heard at
//! the ear: it goes dark while the phone is held there, as in a telephone call,
//! unless the user films themselves with it.
//!
//! All of it follows what the window shows. The feed of the window says that a
//! stream is to fill the phone in the middle of a turn, where nothing may
//! wait, so it is noted there and a task tells the phone. The task looks
//! after each turn: it polls nothing, and tells only of a change.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use parties_ui::ShellModel;
use parties_ui::model::{CenterView, OwnPicture, SelfState, SoundWayKind, View};
use tokio::sync::Notify;

/// What is asked of the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Screen {
    /// The bars of the system are away.
    pub hides_bars: bool,
    /// It does not go dark by itself.
    pub stays_lit: bool,
    /// It goes dark, and hears no finger, while the phone is at an ear. Not
    /// said before that ear can hear anything: a phone that lies under
    /// something keeps its light otherwise. Nor while the user's own camera is
    /// on: nobody films with a phone at the ear, and a hand over the sensor
    /// would take their own picture away.
    pub dark_at_ear: bool,
}

impl Screen {
    /// For what `model` shows, where a stream fills the phone or not. A
    /// stream is watched on behind a chat too, for its sound: the light is
    /// only for the page of the room, which has its picture. The user's own camera
    /// ends with a phone that locks itself, so it keeps the light on every page,
    /// and while only they see themselves.
    fn of(fills: bool, model: &ShellModel) -> Self {
        let me = model.me();
        let films = camera_is_on(&me);
        let in_its_room = matches!(model.switcher().view, View::Party(_))
            && model.center() == CenterView::Room
            && me.room_here().is_some();
        Self {
            hides_bars: fills,
            stays_lit: fills || films || in_its_room && model.stream_of_phone().is_some(),
            dark_at_ear: is_heard_at_the_ear(&me) && !films,
        }
    }
}

/// Whether the user is in a voice room whose sound goes to the ear now. It is
/// the way that is used and not the one that was chosen: a headset that
/// answers takes the sound, and nobody holds the phone to the ear then.
fn is_heard_at_the_ear(me: &SelfState) -> bool {
    let used = me.sound_way_used().map(|way| way.kind);
    me.room.is_some() && used == Some(SoundWayKind::Ear)
}

/// Whether the user's own camera is on, for the room, for themselves alone or on
/// its way from the one to the other, or about to be.
fn camera_is_on(me: &SelfState) -> bool {
    let shows_them = matches!(
        me.own_camera.picture,
        OwnPicture::Starting | OwnPicture::Running
    );
    me.streams.camera || me.own_camera.handed_on || shows_them
}

/// The screen of the phone.
pub trait ScreenDisplay: Send + Sync {
    /// The screen is like this from now on. A phone without one of them
    /// passes over it.
    fn set(&self, screen: Screen);
}

/// What the feed of the window leaves for the task. None of it waits.
#[derive(Debug, Default)]
pub struct ScreenWatch {
    fills: AtomicBool,
    turned: Notify,
}

impl ScreenWatch {
    /// The stream on show is to fill the phone, or not any more.
    pub fn fill(&self, fills: bool) {
        self.fills.store(fills, Ordering::Release);
        self.turned.notify_one();
    }

    /// The window may show something else now.
    pub fn look(&self) {
        self.turned.notify_one();
    }
}

/// The task: it runs until it is aborted.
pub async fn follow(watch: Arc<ScreenWatch>, model: ShellModel, display: Arc<dyn ScreenDisplay>) {
    let mut told = Screen::default();
    loop {
        let screen = Screen::of(watch.fills.load(Ordering::Acquire), &model);
        if screen != told {
            display.set(screen);
            told = screen;
        }
        watch.turned.notified().await;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use parties_ui::Command;
    use parties_ui::fixtures::{Pictures, glass_room, glass_stream};
    use parties_ui::model::SoundWay;

    use super::*;

    const LIT: Screen = Screen {
        hides_bars: false,
        stays_lit: true,
        dark_at_ear: false,
    };
    const FILLED: Screen = Screen {
        hides_bars: true,
        stays_lit: true,
        dark_at_ear: false,
    };

    #[derive(Default)]
    struct Phone(Mutex<Vec<Screen>>);

    impl ScreenDisplay for Phone {
        fn set(&self, screen: Screen) {
            self.0.lock().expect("one thread").push(screen);
        }
    }

    /// Lets the task do all it can, and returns what the phone was told.
    async fn told(phone: &Phone) -> Vec<Screen> {
        for _ in 0..3 {
            tokio::task::yield_now().await;
        }
        core::mem::take(&mut *phone.0.lock().expect("one thread"))
    }

    #[tokio::test]
    async fn the_screen_stays_lit_only_where_the_picture_is() {
        let model = ShellModel::new(glass_stream(&Pictures::none()));
        let (watch, phone) = (Arc::new(ScreenWatch::default()), Arc::new(Phone::default()));
        let display = Arc::clone(&phone) as Arc<dyn ScreenDisplay>;
        let task = tokio::spawn(follow(Arc::clone(&watch), model.clone(), display));
        assert_eq!(told(&phone).await, [LIT], "a stream in its room");

        let party = model.switcher().view;
        for (command, expected) in [
            (Command::ShowChat, Screen::default()),
            (Command::ShowRoom, LIT),
            (Command::ShowView(View::Home), Screen::default()),
            (Command::ShowView(party), LIT),
            (Command::LeaveRoom, Screen::default()),
        ] {
            let what = format!("{command:?}");
            model.dispatch(command);
            watch.look();
            assert_eq!(told(&phone).await, [expected], "{what}");
            assert!(model.stream_of_phone().is_some() || what == "LeaveRoom");
        }
        // Their own camera, wherever they look.
        model.dispatch(Command::ShowView(View::Home));
        for (films, expected) in [(true, LIT), (false, Screen::default())] {
            let mut state = model.snapshot();
            state.me.streams.camera = films;
            model.apply(state);
            watch.look();
            assert_eq!(told(&phone).await, [expected], "{films}");
        }
        // And while only they see themselves, before they send it. The sheet that
        // says why there is no picture has no camera on.
        for (picture, expected) in [
            (OwnPicture::Starting, vec![LIT]),
            (OwnPicture::Running, vec![]),
            (OwnPicture::Refused, vec![Screen::default()]),
            (OwnPicture::Running, vec![LIT]),
            (OwnPicture::Failed, vec![Screen::default()]),
        ] {
            let mut state = model.snapshot();
            state.me.own_camera.picture = picture;
            model.apply(state);
            watch.look();
            assert_eq!(told(&phone).await, expected, "{picture:?}");
        }
        // Another turn that changes nothing of it.
        watch.look();
        assert_eq!(told(&phone).await, []);
        task.abort();
    }

    #[tokio::test]
    async fn the_bars_go_and_come_with_the_stream_that_fills_the_phone() {
        let model = ShellModel::new(glass_stream(&Pictures::none()));
        let (watch, phone) = (Arc::new(ScreenWatch::default()), Arc::new(Phone::default()));
        // Said before the task runs.
        watch.fill(true);
        let display = Arc::clone(&phone) as Arc<dyn ScreenDisplay>;
        let task = tokio::spawn(follow(Arc::clone(&watch), model, display));
        assert_eq!(told(&phone).await, [FILLED]);
        watch.fill(false);
        assert_eq!(told(&phone).await, [LIT]);

        // Back and there again before the phone was told: nothing changed
        // for it. The other way round the last word counts.
        watch.fill(true);
        watch.fill(false);
        assert_eq!(told(&phone).await, []);
        watch.fill(false);
        watch.fill(true);
        assert_eq!(told(&phone).await, [FILLED]);
        task.abort();
    }

    /// A phone with these ways to hear, the sound on that of `used`.
    fn ways(used: Option<SoundWayKind>) -> Vec<SoundWay> {
        let kinds = [
            SoundWayKind::Ear,
            SoundWayKind::Speaker,
            SoundWayKind::Bluetooth,
        ];
        let way = |kind| SoundWay {
            device: format!("{kind:?}"),
            kind,
            name: None,
            used: used == Some(kind),
        };
        kinds.into_iter().map(way).collect()
    }

    #[test]
    fn it_goes_dark_only_where_the_sound_really_goes_to_the_ear() {
        let mut me = glass_room(&Pictures::none()).me;
        assert!(me.room.is_some());
        for (used, expected) in [
            (Some(SoundWayKind::Ear), true),
            (Some(SoundWayKind::Speaker), false),
            (Some(SoundWayKind::Bluetooth), false),
            // No sound goes anywhere: a telephone call holds the room.
            (None, false),
        ] {
            me.sound_ways = ways(used);
            assert_eq!(is_heard_at_the_ear(&me), expected, "{used:?}");
        }
        // The ways of a phone are listed outside of a room too.
        me.sound_ways = ways(Some(SoundWayKind::Ear));
        me.room = None;
        assert!(!is_heard_at_the_ear(&me));
    }

    #[tokio::test]
    async fn the_screen_stays_on_at_the_ear_while_the_users_own_camera_is_on() {
        let mut state = glass_room(&Pictures::none());
        state.me.sound_ways = ways(Some(SoundWayKind::Ear));
        let model = ShellModel::new(state.clone());
        let (watch, phone) = (Arc::new(ScreenWatch::default()), Arc::new(Phone::default()));
        let display = Arc::clone(&phone) as Arc<dyn ScreenDisplay>;
        let task = tokio::spawn(follow(Arc::clone(&watch), model.clone(), display));
        let at_ear = Screen {
            dark_at_ear: true,
            ..Screen::default()
        };
        assert_eq!(told(&phone).await, [at_ear]);
        // From the sheet, where only they see themselves, into the room and off.
        for (picture, handed_on, sends, expected) in [
            (OwnPicture::Starting, false, false, vec![LIT]),
            (OwnPicture::Running, false, false, vec![]),
            (OwnPicture::Off, true, false, vec![]),
            (OwnPicture::Off, false, true, vec![]),
            (OwnPicture::Off, false, false, vec![at_ear]),
        ] {
            state.me.own_camera.picture = picture;
            state.me.own_camera.handed_on = handed_on;
            state.me.streams.camera = sends;
            model.apply(state.clone());
            watch.look();
            assert_eq!(
                told(&phone).await,
                expected,
                "{picture:?}, {handed_on}, {sends}"
            );
        }
        // The sheet that says why there is no picture has no camera on.
        for picture in [OwnPicture::Refused, OwnPicture::Failed] {
            state.me.own_camera.picture = picture;
            model.apply(state.clone());
            watch.look();
            assert_eq!(told(&phone).await, [], "{picture:?}");
        }
        task.abort();
    }

    #[tokio::test]
    async fn the_phone_hears_when_the_sound_comes_to_the_ear_and_leaves_it() {
        let mut state = glass_room(&Pictures::none());
        state.me.sound_ways = ways(Some(SoundWayKind::Ear));
        let model = ShellModel::new(state.clone());
        let (watch, phone) = (Arc::new(ScreenWatch::default()), Arc::new(Phone::default()));
        let display = Arc::clone(&phone) as Arc<dyn ScreenDisplay>;
        let task = tokio::spawn(follow(Arc::clone(&watch), model.clone(), display));
        let at_ear = Screen {
            dark_at_ear: true,
            ..Screen::default()
        };
        assert_eq!(told(&phone).await, [at_ear]);
        // The system moved the sound, and the user leaves later.
        for (used, expected) in [
            (SoundWayKind::Speaker, Screen::default()),
            (SoundWayKind::Ear, at_ear),
        ] {
            state.me.sound_ways = ways(Some(used));
            model.apply(state.clone());
            watch.look();
            assert_eq!(told(&phone).await, [expected], "{used:?}");
        }
        state.me.room = None;
        model.apply(state);
        watch.look();
        assert_eq!(told(&phone).await, [Screen::default()]);
        task.abort();
    }
}
