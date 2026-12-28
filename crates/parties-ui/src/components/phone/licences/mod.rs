//! "Licences": what other people made and the application brings along, a
//! list of six hundred, and over it a page of each with the texts that go
//! with it, which the model has set to paragraphs.
//!
//! The file with all of it is read when the page is opened first
//! ([`Command::ReadLicences`]). Which entry is open is the phone's own, and
//! [`Navigation`] knows it.

mod entry;

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use lurq::{
    app::{component::Component, ctx::Ctx},
    components::{Button, Column, Row, Stack},
    layout::Alignment,
    node::Element,
};

pub(super) use self::entry::{Entry, EntryProps};
use super::{
    buttons::wide_button,
    frame::{Frame, GAP},
    long_list::{LongList, Placed, placed},
    navigation::Navigation,
    panel::{FIRST_PANEL, GROUP_TITLE, middle, on_its_way, panel, panels, says},
    rows::row,
    sheet_parts::SPACE,
};
use crate::{
    commands::Command,
    components::{
        control::Said,
        icon::{Icon, icon},
        surface::FILL,
        tokens,
        waits::Wait,
    },
    l10n::APP,
    model::{LicenceBook, LicencePart, Licences},
    msg,
    theme::{
        Animated, Enter, TextRole, Tokens,
        typography::{fixed, text},
    },
    view_model::ShellModel,
};

/// Around what is in the panel, and at the sides of a row.
const PADDING: f32 = GAP;
/// Height of an entry.
const ENTRY: f32 = 56.0;
/// How long the file may take before the page says that it waits.
const SAYS_IT_WAITS: Duration = Duration::from_millis(600);

/// Which licence a page over the list shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum OpenLicence {
    /// That of the application.
    #[default]
    Own,
    /// Of something others made, by its place in the file.
    Part(usize),
}

impl OpenLicence {
    fn part(self, book: &LicenceBook) -> Option<&LicencePart> {
        match self {
            Self::Own => None,
            Self::Part(place) => book.parts.get(place),
        }
    }

    /// The title of its page.
    pub(super) fn title(self, model: &ShellModel) -> String {
        let licences = model.app().licences;
        let book = licences.as_ref().and_then(Licences::book);
        let part = book.and_then(|book| self.part(book));
        part.map_or(APP, |part| &part.name).to_owned()
    }
}

/// The list, in place of which stands how far the file is while it was not
/// read.
pub(super) struct LicenceList {
    list: LongList,
    slow: Wait,
    appearing: Appearing,
}

/// How the list comes: in the place of the line that says that the page
/// waits, if that was there, or at once.
#[derive(Default)]
struct Appearing {
    has_said: AtomicBool,
}

impl Appearing {
    /// The page is drawn with `licences`, and `says_it_waits` or not.
    fn follow(&self, licences: &Licences, says_it_waits: bool) -> Option<Enter> {
        match licences {
            Licences::Unread | Licences::Reading => {
                self.has_said.store(says_it_waits, Ordering::Relaxed);
            }
            // What comes after this takes its place, and not that of the line.
            Licences::Failed => self.has_said.store(false, Ordering::Relaxed),
            Licences::Read(_) => {}
        }
        let has_said = self.has_said.load(Ordering::Relaxed);
        has_said.then_some(Enter::Fade)
    }
}

/// What stands on a line of the list.
enum Line<'a> {
    Own,
    /// Over what others made, and how much that is.
    Others(usize),
    Part(usize, &'a LicencePart),
}

impl Component for LicenceList {
    type Props = Navigation;

    fn create(ctx: &mut Ctx) -> Self {
        Self {
            list: LongList::new(ctx),
            slow: Wait::new(ctx, SAYS_IT_WAITS),
            appearing: Appearing::default(),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        self.list.begin();
        let tokens = tokens(ctx);
        let frame = Frame::of(ctx);
        let navigation = ctx.props::<Navigation>().clone();
        let licences = navigation.model().app().licences.unwrap_or_default();
        let waits = matches!(licences, Licences::Unread | Licences::Reading);
        let says_it_waits = self.slow.follow(waits);
        let comes = self.appearing.follow(&licences, says_it_waits);
        let inside = match &licences {
            Licences::Failed => {
                let failed = failed(&tokens, navigation.model());
                return middle(&frame, failed).key("failed").height(FILL);
            }
            Licences::Unread | Licences::Reading if says_it_waits => {
                let words = msg::phone_licences_loading();
                let line = on_its_way(&tokens, words, "phone-licences-loading");
                let line = Stack::new().size(FILL, FILL).child(line);
                line.key("waits").entering(tokens.motion, Enter::Fade)
            }
            Licences::Unread | Licences::Reading => Stack::new().size(FILL, FILL),
            Licences::Read(book) => {
                let list = self.read(&tokens, &frame, &navigation, book);
                let list = Stack::new().size(FILL, FILL).key("list").child(list);
                match comes {
                    Some(enter) => list.entering(tokens.motion, enter),
                    None => list,
                }
            }
        };
        let panel = panel(&tokens, inside).id("phone-licences").flex(1.0);
        let page = panels().flex(1.0).child(panel);
        middle(&frame, page).key("panel").height(FILL)
    }

    fn after_layout(&self) {
        self.list.after_layout();
    }
}

impl LicenceList {
    fn read(
        &self,
        tokens: &Tokens,
        frame: &Frame,
        navigation: &Navigation,
        book: &Arc<LicenceBook>,
    ) -> Element {
        let around = (FIRST_PANEL + PADDING, frame.height);
        let is_stop = |line: &Line<'_>| !matches!(line, Line::Others(_));
        let list = self
            .list
            .list(&lines(book), around, is_stop, |line, stop| match line {
                Line::Own => {
                    let names = (APP, msg::phone_licences_own());
                    let row = licence_row(tokens, navigation, names, OpenLicence::Own);
                    let row = row.id("phone-licence-own").focus_row(stop);
                    ("own".to_owned(), row.into())
                }
                Line::Others(count) => ("others".to_owned(), others(tokens, *count).into()),
                Line::Part(place, part) => {
                    let names = (part.name.as_str(), &*licence_line(part));
                    let row = licence_row(tokens, navigation, names, OpenLicence::Part(*place));
                    let id = format!("phone-licence-{place}");
                    (id.clone(), row.id(id).focus_row(stop).into())
                }
            });
        let content = Column::new().width(FILL).padding(PADDING).child(list);
        self.list.scrolls(tokens, content).height(FILL).into()
    }
}

fn lines(book: &LicenceBook) -> Vec<Placed<Line<'_>>> {
    let count = book.parts.len();
    let others = (count > 0).then_some((Line::Others(count), GROUP_TITLE));
    let parts = book.parts.iter().enumerate();
    let parts = parts.map(|(place, part)| (Line::Part(place, part), ENTRY));
    let own = std::iter::once((Line::Own, ENTRY));
    placed(own.chain(others).chain(parts), 0.0)
}

/// The version of `part` and its licence, or what is known of the two.
fn licence_line(part: &LicencePart) -> String {
    match &part.version {
        Some(version) if part.licence.is_empty() => version.clone(),
        Some(version) => msg::phone_licences_line(version, &part.licence),
        None => part.licence.clone(),
    }
}

/// A row that leads to the texts of a licence, with a `line` under its name.
fn licence_row(
    tokens: &Tokens,
    navigation: &Navigation,
    (name, line): (&str, &str),
    licence: OpenLicence,
) -> Button {
    let words = Column::new()
        .flex(1.0)
        .child(text(TextRole::Label, tokens.text, name))
        .child(text(TextRole::Caption, tokens.text_muted, line));
    row(tokens, ENTRY)
        .padding_horizontal(PADDING)
        .called(&format!("{name}, {line}"))
        .on_click(navigation.on_press(move |navigation| navigation.open_licence(licence)))
        .child(words)
        .child(icon(Icon::Next, SPACE, tokens.text_muted))
}

/// The title over what others made.
fn others(tokens: &Tokens, count: usize) -> Row {
    let title = text(
        TextRole::Control,
        tokens.text_muted,
        msg::phone_licences_others(),
    );
    let count = fixed(TextRole::Control, tokens.text_muted, &count.to_string());
    Row::new()
        .id("phone-licences-others")
        .width(FILL)
        .height(GROUP_TITLE)
        .padding_horizontal(PADDING)
        .spacing(GAP)
        .align_items(Alignment::Center)
        .child(title)
        .child(count)
}

/// What the page says when the file could not be read, and the way to try
/// again.
fn failed(tokens: &Tokens, model: &ShellModel) -> Column {
    let (title, hint) = (
        msg::phone_licences_failed(),
        msg::phone_licences_failed_hint(),
    );
    let plain = (tokens.control, tokens.text);
    let again = wide_button(tokens, plain, Some(Icon::Retry), msg::common_try_again())
        .id("phone-licences-again")
        .on_click(model.command(Command::ReadLicences));
    Column::new()
        .width(FILL)
        .overflow_visible()
        .child(says(tokens, title, hint).id("phone-licences-failed"))
        .child(panels().child(again))
        .entering(tokens.motion, Enter::Fade)
}

#[cfg(test)]
mod tests {
    use super::{Appearing, Enter, Licences};

    #[test]
    fn the_list_fades_in_only_where_the_line_was_right_before_it() {
        let read = Licences::Read(std::sync::Arc::default());
        let fades = Some(Enter::Fade);
        let quick = Appearing::default();
        assert_eq!(quick.follow(&Licences::Reading, false), None);
        assert_eq!(quick.follow(&read, false), None);

        let slow = Appearing::default();
        assert_eq!(slow.follow(&Licences::Reading, false), None);
        assert_eq!(slow.follow(&Licences::Reading, true), fades);
        // The list may be drawn again before it is there.
        assert_eq!(slow.follow(&read, false), fades);
        assert_eq!(slow.follow(&read, false), fades);

        // The line was there, the file failed, and trying again was quick:
        // so quick, the second time, that nothing was drawn meanwhile.
        for waits_again in [true, false] {
            let tried = Appearing::default();
            assert_eq!(tried.follow(&Licences::Reading, true), fades);
            assert_eq!(tried.follow(&Licences::Failed, false), None);
            if waits_again {
                assert_eq!(tried.follow(&Licences::Reading, false), None);
            }
            assert_eq!(tried.follow(&read, false), None);
        }
    }
}
