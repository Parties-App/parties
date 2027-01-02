//! The life of a page, as the client and the plugin see it.

mod model;

use crate::client::build::{
    Axis, Curve, Picture, Shadow, TextAlign, TextRole, ThemeColor, avatar, button,
    button_with_picture, column, countdown, divider, field, given, icon, image, left, linear, link,
    motion, packed, place, progress, radial, rgb, row, scene, scroll, slider, sortable, stack,
    stopwatch, text, toggle,
};
use crate::client::{
    Client, ClientPart, Context, Event, EventOf, MAX_WAITING, Node, PRESS_MEANT_BEFORE_MS,
};
use crate::message::{SendError, Talk};
use crate::testing::TestPage;
use crate::text::{message, timed};

struct Numbers;

impl Talk for Numbers {
    type FromPage = u32;
    type FromServer = Vec<u32>;
}

/// Sends the numbers it is told to, and keeps what became of it.
struct Sender {
    refused: Vec<(u32, SendError)>,
    heard: Vec<Event<Vec<u32>, Act>>,
}

#[derive(Clone, Debug, PartialEq)]
enum Act {
    Send(u32),
    WakeAfter(u32),
    Nothing,
}

impl ClientPart for Sender {
    type Talk = Numbers;
    type Act = Act;

    fn open(client: &mut Client<Self>) -> Self {
        client.cue("open.wav");
        Self {
            refused: Vec::new(),
            heard: Vec::new(),
        }
    }

    fn update(&mut self, event: EventOf<Self>, client: &mut Client<Self>) {
        let orders = match &event {
            Event::Act(act) => vec![act.clone()],
            Event::Said(numbers) => numbers.iter().map(|number| Act::Send(*number)).collect(),
            _ => Vec::new(),
        };
        self.heard.push(event);
        for order in orders {
            match order {
                Act::Send(number) => {
                    if let Err(error) = client.send(&number) {
                        self.refused.push((number, error));
                    }
                }
                Act::WakeAfter(ms) => client.wake_after(ms),
                Act::Nothing => client.same_page(),
            }
        }
    }

    fn page(&self, context: &Context) -> Node<Act> {
        column()
            .with(text(format!("{} events", self.heard.len())))
            .with(text(context.me.name.clone()))
            .with(button("Wake", Act::WakeAfter(250)))
            .with(button("Nothing", Act::Nothing))
            .into()
    }
}

fn woke(page: &TestPage<Sender>) -> usize {
    page.look(|part, _| {
        part.heard
            .iter()
            .filter(|event| **event == Event::Woke)
            .count()
    })
}

#[test]
fn what_does_not_go_waits_in_order_and_goes_when_there_is_room() {
    let mut page = TestPage::<Sender>::new(1);
    page.hear(&vec![0]);
    page.takes_nothing(true);
    let most = MAX_WAITING as u32;
    page.hear(&(1..=most + 2).collect());
    let refused = page.look(|part, client| {
        assert_eq!(client.waiting(), MAX_WAITING);
        part.refused.clone()
    });
    // The plugin is told of each that does not wait.
    assert_eq!(
        refused,
        [(most + 1, SendError::Full), (most + 2, SendError::Full)]
    );
    assert_eq!(page.said(), [0]);
    page.takes_nothing(false);
    page.hear(&vec![99]);
    let expected: Vec<u32> = (1..=most).chain([99]).collect();
    assert_eq!(page.said(), expected);
    page.look(|_, client| assert_eq!(client.waiting(), 0));
}

/// The client refuses too many messages at once without saying when there is
/// room again.
#[test]
fn what_waits_goes_without_a_word_of_the_client() {
    let mut page = TestPage::<Sender>::new(1);
    page.takes_nothing(true);
    page.hear(&vec![1, 2]);
    page.pass(1000);
    assert_eq!(page.said(), Vec::<u32>::new());
    page.takes_nothing_silently(false);
    // What could go at once does not overtake what waits.
    page.hear(&vec![3]);
    assert_eq!(page.said(), Vec::<u32>::new());
    page.pass(100);
    assert_eq!(page.said(), [1, 2, 3]);
    assert_eq!(woke(&page), 0, "the plugin did not ask to be woken");
}

#[test]
fn a_plugin_is_woken_once_at_its_time_while_messages_wait() {
    let mut page = TestPage::<Sender>::new(1);
    page.takes_nothing(true);
    page.hear(&vec![1]);
    page.press("Wake");
    page.pass(249);
    assert_eq!(woke(&page), 0);
    page.pass(1);
    assert_eq!(woke(&page), 1);
    page.pass(5000);
    assert_eq!(woke(&page), 1);
    // A later call takes the place of an earlier one.
    page.press("Wake");
    page.pass(200);
    page.press("Wake");
    page.pass(249);
    assert_eq!(woke(&page), 1);
    page.pass(1);
    assert_eq!(woke(&page), 2);
}

#[test]
fn a_page_is_made_after_an_event_and_not_when_the_plugin_says_it_is_the_same() {
    let mut page = TestPage::<Sender>::new(7);
    assert_eq!(page.cues(), ["open.wav"]);
    assert_eq!(page.texts(), ["0 events", "Member 7", "Wake", "Nothing"]);
    page.change(|context| context.me.name = "Olena".to_owned());
    assert_eq!(page.texts()[..2], ["1 events", "Olena"]);
    page.press("Nothing");
    assert!(page.shows("1 events"), "no page was asked for");
    page.hear_bytes(&[9]);
    assert!(page.shows("3 events"));
    page.look(|part, _| assert!(matches!(part.heard[2], Event::Garbled(_))));
}

#[test]
fn a_part_that_was_told_nothing_of_its_page_draws_none() {
    use crate::wit::client::Input;

    let stage = crate::client::Stage::<Sender>::new(std::rc::Rc::default());
    assert!(!stage.update(Input::Tick));
    assert!(stage.page().is_empty());
}

/// Everything there is, once.
struct Everything {
    acts: Vec<String>,
}

impl ClientPart for Everything {
    type Talk = Numbers;
    type Act = String;

    fn open(_client: &mut Client<Self>) -> Self {
        Self { acts: Vec::new() }
    }

    fn update(&mut self, event: EventOf<Self>, _client: &mut Client<Self>) {
        if let Event::Act(act) = event {
            self.acts.push(act);
        }
    }

    fn page(&self, _context: &Context) -> Node<String> {
        let now = 1_000_000;
        let card = button_with_picture("Ace", packed("cards/ace.png"), "ace".to_owned())
            .place(place(40.0, 50.0).turned(12.0).scaled(1.5).above(3))
            .motion(motion(250).after(20).along(Curve::Settle))
            .comes_from(place(200.0, 0.0))
            .fades_in()
            .shadow(Shadow::Small);
        let seat = stack()
            .with(avatar(7))
            .with(progress("time left", left(timed(now, now + 9000))).ring())
            .name("Frost, 3,160 chips");
        let list = [3, 1, 2].map(|song| (song, text(format!("Song {song}")).lines(1)));
        let moved = |song, before| format!("{song} before {before:?}");
        scroll(Axis::Vertical)
            .with(scene(400.0, 300.0).width(400.0).height(300.0).with(card))
            .with(seat)
            .with(
                row()
                    .gap(4.0)
                    .fill(linear(90.0, ThemeColor::Surface, rgb(1, 2, 3)))
                    .with(icon("bell").name("a bell"))
                    .with(image(given("cover")).fill(radial(rgb(1, 1, 1), rgb(2, 2, 2))))
                    .with(divider()),
            )
            .with(
                text(message("rang").member("who", 7))
                    .text_align(TextAlign::End)
                    .said(),
            )
            .with(link("the source", "https://example.org/").role(TextRole::Caption))
            .with(countdown(now + 1).role(TextRole::Title))
            .with(stopwatch(now))
            .with(progress("the song", timed(now, now + 5)))
            .with(progress("the file", 0.5))
            .with(
                button("Leave", "left".to_owned())
                    .danger()
                    .icon("close")
                    .bare(),
            )
            .with(button("Later", "later".to_owned()).enabled(false).quiet())
            .with(
                field("Search", "a song")
                    .most(40)
                    .icon("search")
                    .clear()
                    .on_typed(|text| format!("typed {text}"))
                    .on_enter(|text| format!("entered {text}")),
            )
            .with(slider("Raise", 20.0, 20.0..=400.0, |to| format!("raise to {to}")).step(20.0))
            .with(toggle("Shuffle", false, |on| format!("shuffle: {on}")))
            .with(sortable(list, moved))
            .with_all(Some(image(Picture::Given("one more".to_owned()))))
            .into()
    }
}

#[test]
fn everything_a_page_can_have_is_taken_by_a_client_and_heard_of() {
    let mut page = TestPage::<Everything>::new(1);
    page.press("Ace");
    page.press("Leave");
    page.write("Search", "jazz");
    page.enter("Search", "blues");
    page.slide("Raise", 60.0);
    page.turn("Shuffle", true);
    page.move_before("2", Some("3"));
    page.move_before("3", None);
    let acts = page.look(|part, _| part.acts.clone());
    let expected = [
        "ace",
        "left",
        "typed jazz",
        "typed blues",
        "entered blues",
        "raise to 60",
        "shuffle: true",
        "2 before Some(3)",
        "3 before None",
    ];
    assert_eq!(acts, expected);
    assert!(page.shows("rang(who: 7)"));
}

#[test]
#[should_panic(expected = "there is no \"Later\" that could be used like this")]
fn a_button_that_is_off_cannot_be_pressed_in_a_test() {
    TestPage::<Everything>::new(1).press("Later");
}

/// Its button is called the same and means another number with each it is told.
struct Raise(u32);

impl ClientPart for Raise {
    type Talk = Numbers;
    type Act = u32;

    fn open(_client: &mut Client<Self>) -> Self {
        Self(0)
    }

    fn update(&mut self, event: EventOf<Self>, client: &mut Client<Self>) {
        match event {
            Event::Said(numbers) => self.0 = numbers[0],
            Event::Act(number) => client.send(&number).expect("room"),
            _ => {}
        }
    }

    fn page(&self, _context: &Context) -> Node<u32> {
        button("Raise", self.0).into()
    }
}

#[test]
fn a_press_is_for_what_was_seen() {
    let mut page = TestPage::<Raise>::new(1);
    page.hear(&vec![100]);
    page.pass(1000);
    page.hear(&vec![500]);
    page.press("Raise");
    page.pass(PRESS_MEANT_BEFORE_MS);
    page.press("Raise");
    assert_eq!(page.said(), [100, 500]);
}
