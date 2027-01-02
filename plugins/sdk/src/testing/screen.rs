//! One page of a client part in a test.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use parties_plugin_api::page::{Action, Cues, Page, is_packed_sound};

use super::node::checked;
use super::{Clock, MAX_ROUNDS, TestParty, read};
use crate::client::{Client, ClientPart, Context, Stage};
use crate::message::{read as read_message, write};
use crate::wit::client::Input;
use crate::wit::client::parties::plugin::ui::{Element, Node, Size};
use crate::{Member, MemberId, Talk};

type FromPage<C> = <<C as ClientPart>::Talk as Talk>::FromPage;
type FromServer<C> = <<C as ClientPart>::Talk as Talk>::FromServer;

/// The client, as a client part in a test reaches it. In the sandbox there is
/// `client/outside.rs` in its place.
#[derive(Default)]
pub(crate) struct Outside {
    clock: Clock,
    takes_nothing: Cell<bool>,
    sent: RefCell<Vec<Vec<u8>>>,
    wake_at: Cell<Option<u64>>,
    /// What it takes of sounds, by the rule of a client.
    takes: RefCell<Cues>,
    /// The page was told last that it is seen.
    is_seen: Cell<bool>,
    cues: RefCell<Vec<String>>,
}

impl Outside {
    pub(crate) fn now(&self) -> u64 {
        self.clock.now()
    }

    pub(crate) fn send(&self, data: &[u8]) -> bool {
        let takes = !self.takes_nothing.get();
        if takes {
            self.sent.borrow_mut().push(data.to_owned());
        }
        takes
    }

    pub(crate) fn wake_after(&self, ms: u32) {
        self.wake_at.set(Some(self.now() + u64::from(ms)));
    }

    pub(crate) fn cue(&self, sound: &str) -> bool {
        assert!(
            is_packed_sound(sound),
            "no client plays a sound of the name {sound:?}: it is the path of a .wav below assets/"
        );
        let now = Duration::from_millis(self.now());
        let takes = self.takes.borrow_mut().takes(now, self.is_seen.get());
        if takes {
            self.cues.borrow_mut().push(sound.to_owned());
        }
        takes
    }
}

/// A page somebody has open. Every page the plugin makes is checked by the
/// rules of a client, and a test fails where a client would show nothing.
///
/// What can be used is found by its label or its key: `"Ring"`, or for a
/// message its id, `"ring"`.
pub struct TestPage<C: ClientPart> {
    stage: Stage<C>,
    outside: Rc<Outside>,
    context: Context,
    nodes: Vec<Node>,
    /// Those of the page before.
    nodes_before: Vec<Node>,
    page: Option<Page>,
}

impl<C: ClientPart> TestPage<C> {
    /// The page of this member, in a window of 960 by 640 with a pointer, in
    /// English.
    #[must_use]
    pub fn new(member: MemberId) -> Self {
        let party = TestParty::new();
        Self::of(party.member(member), party.clock.clone())
    }

    pub(super) fn of(me: Member, clock: Clock) -> Self {
        let outside = Rc::new(Outside {
            clock,
            ..Outside::default()
        });
        let context = Context {
            me,
            place: Size {
                width: 960.0,
                height: 640.0,
            },
            touch: false,
            dark: true,
            still: false,
            seen: true,
            language: "en".to_owned(),
        };
        let mut page = Self {
            stage: Stage::new(Rc::clone(&outside)),
            outside,
            context: context.clone(),
            nodes: Vec::new(),
            nodes_before: Vec::new(),
            page: None,
        };
        page.update(Input::Context(context));
        page
    }

    fn update(&mut self, input: Input) {
        if let Input::Context(context) = &input {
            self.outside.is_seen.set(context.seen);
        }
        if self.stage.update(input) {
            self.nodes_before = std::mem::replace(&mut self.nodes, self.stage.page());
            let page = checked(self.nodes.clone());
            self.page = Some(page.unwrap_or_else(|fault| {
                panic!("no client shows this page: {fault}\n{:#?}", self.nodes)
            }));
        }
    }

    /// Looks at the client part itself, and at how much waits to be sent.
    pub fn look<T>(&self, look: impl FnOnce(&C, &Client<C>) -> T) -> T {
        self.stage.with_part(look).expect("it was opened")
    }

    pub(super) fn member(&self) -> MemberId {
        self.context.me.id
    }

    /// The nodes of the page, for what the methods below do not answer: the
    /// first is the root, and each names what lies in it by its place here.
    #[must_use]
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// The node with this key.
    ///
    /// # Panics
    ///
    /// When there is none.
    #[must_use]
    pub fn node(&self, key: &str) -> &Node {
        let node = self.nodes.iter().find(|node| node.key == key);
        node.unwrap_or_else(|| panic!("nothing has the key {key:?}: {}", self.names()))
    }

    /// Every text and label of the page in the order they are read, each as
    /// [`read`](super::read) says it.
    #[must_use]
    pub fn texts(&self) -> Vec<String> {
        let mut texts = Vec::new();
        let mut open = vec![0_usize];
        while let Some(node) = open.pop().and_then(|at| self.nodes.get(at)) {
            texts.extend(label(&node.element));
            let children = node.children.iter().rev();
            open.extend(children.map(|child| *child as usize));
        }
        texts
    }

    /// Whether one of the texts is this.
    #[must_use]
    pub fn shows(&self, text: &str) -> bool {
        self.texts().iter().any(|one| one == text)
    }

    fn names(&self) -> String {
        self.texts().join(" | ")
    }

    /// What is called so and is of this kind.
    fn find(&self, name: &str, is_kind: impl Fn(&Element) -> bool) -> String {
        self.find_among(&self.nodes, name, is_kind)
    }

    fn find_among(&self, nodes: &[Node], name: &str, is_kind: impl Fn(&Element) -> bool) -> String {
        let is_called = |node: &&Node| {
            let label = label(&node.element);
            let is_label = |label: &str| label == name || label.split('(').next() == Some(name);
            node.key == name || label.as_deref().is_some_and(is_label)
        };
        let of_kind = nodes.iter().filter(|node| is_kind(&node.element));
        let mut called = of_kind.filter(is_called);
        let found = called.next();
        let found = found.unwrap_or_else(|| {
            panic!(
                "there is no {name:?} that could be used like this: {}",
                self.names()
            )
        });
        assert!(
            called.next().is_none(),
            "there are several {name:?}: give them keys"
        );
        found.key.clone()
    }

    /// Somebody looked at the page and then did this.
    ///
    /// # Panics
    ///
    /// When nobody can do it on this page.
    fn act(&mut self, input: Input, action: &Action) {
        let takes = self.page.as_ref().is_some_and(|page| page.takes(action));
        assert!(takes, "nobody can do this on the page: {action:?}");
        self.stage.see();
        self.update(input);
    }

    /// Presses a button, like all of these as somebody who has looked at the
    /// page for long enough to mean what is there
    /// ([`PRESS_MEANT_BEFORE_MS`](crate::client::PRESS_MEANT_BEFORE_MS)).
    ///
    /// # Panics
    ///
    /// Like all of these, when there is none that is called so and can be used.
    pub fn press(&mut self, button: &str) {
        let key = self.find(button, is_button);
        self.act(Input::Pressed(key.clone()), &Action::Pressed(key));
    }

    /// Presses a button in this moment, whether or not the page changed just
    /// now under the finger.
    pub fn press_at_once(&mut self, button: &str) {
        let key = self.find(button, is_button);
        self.update(Input::Pressed(key));
    }

    /// Presses a button of the page before this one in this moment, as a finger
    /// does that comes down twice: the second press was on its way when the page
    /// changed, and is heard for as long as nobody can have seen the new one.
    pub fn press_what_was_there(&mut self, button: &str) {
        let key = self.find_among(&self.nodes_before, button, is_button);
        self.update(Input::Pressed(key));
    }

    /// Writes this into a field, in place of what is there. No more goes in than
    /// the field takes.
    pub fn write(&mut self, field: &str, text: &str) {
        let (key, text) = self.fill(field, text);
        let action = Action::Typed(key.clone(), text.clone());
        self.act(Input::Typed((key, text)), &action);
    }

    /// The key of a field, and what of a text it takes.
    fn fill(&self, field: &str, text: &str) -> (String, String) {
        let key = self.find(field, |one| matches!(one, Element::TextField(_)));
        let most = match &self.node(&key).element {
            Element::TextField(field) => usize::from(field.most),
            _ => 0,
        };
        (key, text.chars().take(most).collect())
    }

    /// Writes this into a field and presses Enter.
    pub fn enter(&mut self, field: &str, text: &str) {
        self.write(field, text);
        let (key, text) = self.fill(field, text);
        let action = Action::Entered(key.clone(), text.clone());
        self.act(Input::Entered((key, text)), &action);
    }

    /// Moves a slider. It stands where it is given, whatever its steps are, and at
    /// an end for what is beyond.
    pub fn slide(&mut self, slider: &str, value: f32) {
        let is_slider = |one: &Element| matches!(one, Element::Slider(slider) if slider.enabled);
        let key = self.find(slider, is_slider);
        let value = match &self.node(&key).element {
            Element::Slider(slider) => value.clamp(slider.least, slider.most),
            _ => value,
        };
        let action = Action::Moved(key.clone(), value);
        self.act(Input::Moved((key, value)), &action);
    }

    /// Turns a switch on or off.
    pub fn turn(&mut self, toggle: &str, on: bool) {
        let is_toggle = |one: &Element| matches!(one, Element::Toggle(toggle) if toggle.enabled);
        let key = self.find(toggle, is_toggle);
        let action = Action::Toggled(key.clone(), on);
        self.act(Input::Toggled((key, on)), &action);
    }

    /// Moves a thing of a [`sortable`](crate::client::build::sortable) before
    /// another one, or to the end, each by its key.
    pub fn move_before(&mut self, thing: &str, before: Option<&str>) {
        let before = before.map(str::to_owned);
        let action = Action::MovedTo(thing.to_owned(), before.clone());
        self.act(Input::MovedTo((thing.to_owned(), before)), &action);
    }

    /// The server part says something.
    ///
    /// # Panics
    ///
    /// When the message is none that could be sent.
    pub fn hear(&mut self, message: &FromServer<C>) {
        let message = write(message, crate::server::MAX_MESSAGE_LEN);
        self.hear_bytes(&message.expect("a message that can be sent"));
    }

    /// These bytes come from the server part.
    pub fn hear_bytes(&mut self, data: &[u8]) {
        self.update(Input::Message(data.to_owned()));
    }

    /// The client tells the names of the members on the page.
    pub fn meet(&mut self, members: &[Member]) {
        self.update(Input::Members(members.to_owned()));
    }

    /// The window, the language or the theme becomes another one.
    pub fn change(&mut self, change: impl FnOnce(&mut Context)) {
        change(&mut self.context);
        self.update(Input::Context(self.context.clone()));
    }

    /// What the page said since it was asked last.
    ///
    /// # Panics
    ///
    /// When the server part could not read it: its lists have too many things.
    #[must_use]
    pub fn said(&mut self) -> Vec<FromPage<C>> {
        let said = self.said_bytes().into_iter();
        let said = said.map(|data| read_message(&data).expect("what the server part can read"));
        said.collect()
    }

    pub(super) fn said_bytes(&mut self) -> Vec<Vec<u8>> {
        self.outside.sent.take()
    }

    /// Whether the client takes nothing to send from now on, as when the
    /// server part is behind. With `false` it takes everything again and says
    /// so.
    pub fn takes_nothing(&mut self, takes_nothing: bool) {
        self.outside.takes_nothing.set(takes_nothing);
        if !takes_nothing {
            self.update(Input::Room);
        }
    }

    /// The same without a word, as when all pages of the member say too much.
    #[cfg(test)]
    pub(crate) fn takes_nothing_silently(&mut self, takes_nothing: bool) {
        self.outside.takes_nothing.set(takes_nothing);
    }

    /// The sounds the client took since this was asked last. It takes what a
    /// client does: four a second, and one in ten seconds of a page that is not
    /// seen.
    #[must_use]
    pub fn cues(&mut self) -> Vec<String> {
        self.outside.cues.take()
    }

    /// So much time passes, and the page is woken when it asked for it.
    pub fn pass(&mut self, ms: u64) {
        let end = self.outside.now() + ms;
        while let Some(at) = self.next_wake(end) {
            self.outside.clock.go_to(at);
            self.wake();
        }
        self.outside.clock.go_to(end);
    }

    /// When it is to be woken, if it is until then.
    pub(super) fn next_wake(&self, end: u64) -> Option<u64> {
        self.outside.wake_at.get().filter(|at| *at <= end)
    }

    /// Wakes it when it is time.
    ///
    /// # Panics
    ///
    /// When it asks for that again and again without time passing.
    pub(super) fn wake(&mut self) {
        for _ in 0..MAX_ROUNDS {
            if self.next_wake(self.outside.now()).is_none() {
                return;
            }
            self.outside.wake_at.set(None);
            self.update(Input::Tick);
        }
        panic!("the page asks to be woken now without an end");
    }
}

fn is_button(element: &Element) -> bool {
    matches!(element, Element::Button(button) if button.enabled)
}

/// What a node says or is called.
fn label(element: &Element) -> Option<String> {
    let text = match element {
        Element::Text(label) => &label.text,
        Element::Button(button) => &button.label,
        Element::TextField(field) => &field.label,
        Element::Slider(slider) => &slider.label,
        Element::Toggle(toggle) => &toggle.label,
        Element::Progress(progress) => &progress.label,
        Element::Link(link) => &link.label,
        _ => return None,
    };
    Some(read(text))
}
