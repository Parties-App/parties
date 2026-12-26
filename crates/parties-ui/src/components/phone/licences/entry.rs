//! The page of one licence: what is known of the thing it is of, and under
//! that its texts.
//!
//! A text may have half a megabyte, and an entry several texts. How high a
//! paragraph is shows only once it is laid out, so the page is the
//! virtualized list of the toolkit, as the messages of a channel are: only
//! the rows near the view are built. The others count as high as [`estimate`]
//! takes them for.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
};

use lurq::{
    app::{component::Component, ctx::Ctx},
    components::{Column, Row, VirtualizedList},
    core::ElementRef,
    layout::text_style::TextAlign,
    node::Element,
};

use super::OpenLicence;
use crate::{
    components::{
        control::Said,
        phone::{
            frame::{Frame, GAP, MARGIN},
            long_list::indicator,
            navigation::Navigation,
            panel::{LOW_WIDTH, middle, panel, panels},
            setting_rows::{SETTING, rule, says_that, words},
            sheet_parts::{RULE, SPACE},
        },
        surface::FILL,
        tokens,
    },
    model::{Inset, LicenceBlock, LicencePart, LicenceText, Licences, SetWords},
    msg,
    theme::{
        TextRole, Tokens,
        typography::{paragraph, text},
    },
};

/// Space over the first part of an entry.
const OVER_PARTS: f32 = 4.0;
/// Around a text, and between two of its paragraphs.
const BETWEEN: f32 = 12.0;
/// A name longer than this may not be seen whole in the head of the page.
const HEAD_HOLDS: usize = 24;
/// How far a paragraph is moved in.
const LITTLE: f32 = 12.0;
const MUCH: f32 = 24.0;

/// What a letter and a capital take of a line, and how high a line is: a
/// guess, until the paragraph is laid out.
const LETTER: f32 = 6.6;
const CAPITAL: f32 = 8.6;
const LINE: f32 = 20.0;

/// How the name and the value of a part stand to each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stands {
    Beside,
    Under,
}

/// What a row of the page is.
#[derive(Clone, Debug, PartialEq, Eq)]
enum What {
    Part {
        name: &'static str,
        value: SetWords,
        id: &'static str,
        stands: Stands,
    },
    /// Between two parts, between those and a text, and between two texts.
    Between,
    /// "Text 1 of 2".
    Number { number: usize, count: usize },
    /// A block of a text, by its place in it.
    Set(Arc<LicenceText>, usize),
    /// There is no text.
    Nothing,
}

/// A row of the page, with the space over and under it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PageRow {
    place: usize,
    over: f32,
    under: f32,
    what: What,
}

/// The rows of a page from its top to its end.
#[derive(Default)]
struct Rows(Vec<PageRow>);

impl Rows {
    fn push(&mut self, over: f32, what: What) {
        self.0.push(PageRow {
            place: self.0.len(),
            over,
            under: 0.0,
            what,
        });
    }

    /// What is known of `part`.
    fn parts(&mut self, part: &LicencePart) {
        let (beside, under) = (Stands::Beside, Stands::Under);
        let is_long = part.name.chars().count() > HEAD_HOLDS;
        let name = is_long.then(|| part.name.clone());
        let licence = Some(part.licence.clone()).filter(|licence| !licence.is_empty());
        let authors = Some(part.all_authors()).filter(|authors| !authors.is_empty());
        let (version, part_of) = (part.version.clone(), part.part_of.clone());
        let known = [
            (msg::phone_licence_name(), name, "phone-licence-name", under),
            (
                msg::phone_version(),
                version,
                "phone-licence-version",
                beside,
            ),
            (
                msg::phone_licence_terms(),
                licence,
                "phone-licence-terms",
                beside,
            ),
            (
                msg::phone_licence_authors(),
                authors,
                "phone-licence-authors",
                under,
            ),
            (
                msg::phone_licence_part_of(),
                part_of,
                "phone-licence-part-of",
                beside,
            ),
            (
                msg::phone_licence_source(),
                part.source.clone(),
                "phone-licence-source",
                under,
            ),
        ];
        for (name, value, id, stands) in known {
            let Some(value) = value else {
                continue;
            };
            let is_first = self.0.is_empty();
            if !is_first {
                self.push(0.0, What::Between);
            }
            let over = if is_first { OVER_PARTS } else { 0.0 };
            self.push(
                over,
                What::Part {
                    name,
                    value: value.into(),
                    id,
                    stands,
                },
            );
        }
    }

    /// `texts` under what is there already.
    fn texts(&mut self, texts: &[Arc<LicenceText>]) {
        if texts.is_empty() {
            self.text([What::Nothing]);
        }
        for (index, text) in texts.iter().enumerate() {
            let number = (texts.len() > 1).then_some(What::Number {
                number: index + 1,
                count: texts.len(),
            });
            let blocks = (0..text.blocks.len()).map(|block| What::Set(Arc::clone(text), block));
            self.text(number.into_iter().chain(blocks));
        }
    }

    /// One text, whose rows are `rows`.
    fn text(&mut self, rows: impl IntoIterator<Item = What>) {
        if !self.0.is_empty() {
            self.push(0.0, What::Between);
        }
        for what in rows {
            self.push(BETWEEN, what);
        }
        if let Some(last) = self.0.last_mut() {
            last.under = BETWEEN;
        }
    }
}

/// The page of `licence`, a row for each of its parts and paragraphs.
fn rows(licence: OpenLicence, licences: &Licences) -> Vec<PageRow> {
    let mut rows = Rows::default();
    let Some(book) = licences.book() else {
        return rows.0;
    };
    match licence {
        OpenLicence::Own => rows.texts(std::slice::from_ref(&book.own)),
        OpenLicence::Part(_) => {
            if let Some(part) = licence.part(book) {
                rows.parts(part);
                rows.texts(&part.texts);
            }
        }
    }
    rows.0
}

/// How high `row` will be in a panel `width` wide.
fn estimate(row: &PageRow, width: f32) -> f32 {
    let inside = width - 2.0 * SPACE;
    let high = match &row.what {
        What::Part {
            stands: Stands::Beside,
            ..
        } => SETTING,
        What::Part { value, .. } => 2.0 * GAP + 2.0 + LINE + set_in(value, inside),
        What::Between => RULE,
        What::Number { .. } | What::Nothing => LINE,
        What::Set(text, block) => match &text.blocks[*block] {
            LicenceBlock::Rule => RULE,
            LicenceBlock::Title(lines) => lines.iter().map(|line| set_in(line, inside)).sum(),
            LicenceBlock::Paragraph { inset, words } => set_in(words, inside - space(*inset)),
        },
    };
    row.over + high + row.under
}

/// How high `words` are in lines `width` long.
fn set_in(words: &SetWords, width: f32) -> f32 {
    let letter = if words.in_capitals { CAPITAL } else { LETTER };
    let length = words.count as f32 * letter;
    (length / width.max(letter)).ceil().max(1.0) * LINE
}

const fn space(inset: Inset) -> f32 {
    match inset {
        Inset::None => 0.0,
        Inset::Little => LITTLE,
        Inset::Much => MUCH,
    }
}

#[derive(Clone, PartialEq)]
pub(in crate::components::phone) struct EntryProps {
    pub(in crate::components::phone) navigation: Navigation,
    pub(in crate::components::phone) licence: OpenLicence,
}

/// The page. Its rows are made once: what was read stays as it is.
pub(in crate::components::phone) struct Entry {
    rows: Arc<Vec<PageRow>>,
    panel: ElementRef,
    built: Arc<Built>,
    turned: Mutex<Turned>,
}

/// Where the rows are that are built, by their place. A row takes its element
/// with it.
#[derive(Default)]
struct Built(Mutex<BTreeMap<usize, Weak<ElementRef>>>);

impl Built {
    fn rows(&self) -> MutexGuard<'_, BTreeMap<usize, Weak<ElementRef>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The first row that reaches below `top` in what was laid out last.
    fn first_under(&self, top: f32) -> Option<usize> {
        let mut rows = self.rows();
        rows.retain(|_, row| row.strong_count() > 0);
        let is_under = |row: &ElementRef| row.y() + row.height() > top;
        let mut rows = rows.iter();
        let first = rows.find(|(_, row)| row.upgrade().is_some_and(|row| is_under(&row)));
        first.map(|(place, _)| *place)
    }
}

/// The page when it got another width: its paragraphs have other heights
/// then, and the one that was read is brought back into view.
#[derive(Clone, Copy, Default)]
struct Turned {
    width: f32,
    /// What was at the top.
    reads: Option<usize>,
    /// Counts the times.
    times: u64,
}

impl Component for Entry {
    type Props = EntryProps;

    fn create(ctx: &mut Ctx) -> Self {
        let props = ctx.props::<EntryProps>();
        let licences = props.navigation.model().app().licences.unwrap_or_default();
        Self {
            rows: Arc::new(rows(props.licence, &licences)),
            panel: ctx.element_ref(),
            built: Arc::default(),
            turned: Mutex::default(),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let frame = Frame::of(ctx);
        let room = frame.width - frame.left - frame.right - 2.0 * MARGIN;
        let width = if frame.low { room.min(LOW_WIDTH) } else { room };
        let turned = self.turn(width);
        let built = Arc::clone(&self.built);
        let list = VirtualizedList::new_shared(ctx, Arc::clone(&self.rows))
            .reveal_key(turned.reads.map(|place| place.to_string()))
            .reveal_request(turned.times)
            .scrollbar(indicator(&tokens))
            .estimate_height(move |row: &PageRow| estimate(row, width))
            .width(FILL)
            .max_height(FILL)
            .mount_keyed::<Line, _, _, _>(
                |row: &PageRow| row.place,
                move |row: &PageRow| LineProps {
                    row: row.clone(),
                    built: Arc::clone(&built),
                },
            );
        let list = Column::new().size(FILL, FILL).child(list);
        let panel = panel(&tokens, list).id("phone-licence").flex(1.0);
        let panel = panel.ref_element(self.panel.clone());
        middle(&frame, panels().flex(1.0).child(panel)).height(FILL)
    }
}

impl Entry {
    /// What to bring back into view on a page that is `width` wide now.
    fn turn(&self, width: f32) -> Turned {
        let mut turned = self.turned.lock().unwrap_or_else(PoisonError::into_inner);
        if (turned.width - width).abs() > f32::EPSILON {
            let is_other = turned.width > 0.0;
            turned.width = width;
            if is_other {
                turned.reads = self.built.first_under(self.panel.y());
                turned.times += 1;
            }
        }
        *turned
    }
}

struct LineProps {
    row: PageRow,
    built: Arc<Built>,
}

impl PartialEq for LineProps {
    fn eq(&self, other: &Self) -> bool {
        self.row == other.row && Arc::ptr_eq(&self.built, &other.built)
    }
}

/// One row, built while it is near the view.
struct Line {
    element: Arc<ElementRef>,
}

impl Component for Line {
    type Props = LineProps;

    fn create(ctx: &mut Ctx) -> Self {
        let element = Arc::new(ctx.element_ref());
        let props = ctx.props::<LineProps>();
        props
            .built
            .rows()
            .insert(props.row.place, Arc::downgrade(&element));
        Self { element }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let row = &ctx.props::<LineProps>().row;
        Column::new()
            .ref_element(ElementRef::clone(&self.element))
            .width(FILL)
            .padding_top(row.over)
            .padding_bottom(row.under)
            .child(draw(&tokens, &row.what))
    }
}

fn draw(tokens: &Tokens, what: &What) -> Element {
    let inside = |inset: f32| {
        Column::new()
            .width(FILL)
            .padding_left(SPACE + inset)
            .padding_right(SPACE)
    };
    match what {
        What::Part {
            name,
            value,
            id,
            stands,
        } => part(tokens, (name, &value.words), id, *stands).into(),
        What::Between => rule(tokens, SPACE).into(),
        What::Number { number, count } => {
            let words = msg::phone_licence_text(*number, *count);
            let title = text(TextRole::Control, tokens.text_muted, &words);
            let title = title.id(format!("phone-licence-text-{number}"));
            inside(0.0).child(title).into()
        }
        What::Nothing => {
            let words = msg::phone_licence_no_text();
            let words = paragraph(TextRole::Detail, tokens.text_muted, words);
            inside(0.0).child(words.id("phone-licence-no-text")).into()
        }
        What::Set(text, block) => {
            let line = |line: &SetWords| {
                paragraph(TextRole::Detail, tokens.text_body, &line.words).width(FILL)
            };
            match &text.blocks[*block] {
                LicenceBlock::Rule => rule(tokens, SPACE).into(),
                LicenceBlock::Title(lines) => {
                    let lines = lines.iter().map(line);
                    let lines = lines.map(|line| line.text_align(TextAlign::Center));
                    lines.fold(inside(0.0), Column::child).into()
                }
                LicenceBlock::Paragraph { inset, words } => {
                    inside(space(*inset)).child(line(words)).into()
                }
            }
        }
    }
}

/// Something that is known of what others made: its `name`, and what it is.
fn part(tokens: &Tokens, (name, value): (&str, &str), id: &str, stands: Stands) -> Row {
    let row = match stands {
        Stands::Beside => {
            says_that(tokens, name, (TextRole::Control, value), id).padding_horizontal(SPACE)
        }
        Stands::Under => {
            let value = paragraph(TextRole::Detail, tokens.text_muted, value);
            let words = words(tokens, (name, tokens.text), None)
                .child(value.id(format!("{id}-value")).width(FILL));
            Row::new()
                .id(id)
                .width(FILL)
                .padding_horizontal(SPACE)
                .padding_vertical(GAP)
                .child(words)
        }
    };
    row.called(&format!("{name}, {value}"))
}

#[cfg(test)]
#[path = "entry_tests.rs"]
mod tests;
