//! How long the nodes of a page are: a length counts as written, a share is of
//! what holds it, and how something is aligned says nothing of how long it is.

mod common;

use common::page::PageHarness;
use parties_plugin_api::page::{
    Align, Element, Length, Progress, ProgressValue, Shape, TextRole, Weight,
};
use parties_ui::fixtures::plugin_pages::{Thing, plain};

const ALIGNS: [Align; 4] = [Align::Start, Align::Center, Align::End, Align::Stretch];

fn aligned(holder: Thing, align: Align) -> Thing {
    holder.styled(|style| style.align = align)
}

/// The page is as large as the window, 800 by 600, and holds `thing`.
fn alone(thing: Thing) -> PageHarness {
    PageHarness::new(Thing::stack("root").filling().reaching().holding([thing]))
}

fn size(harness: &mut PageHarness, key: &str) -> [f32; 2] {
    let [_, _, width, height] = harness.bounds(key);
    [width, height]
}

fn button(key: &str) -> Thing {
    Thing::button(key, Weight::Normal, "Go")
}

fn bar(key: &str) -> Thing {
    let progress = Progress {
        label: plain("How far it is"),
        shape: Shape::Bar,
        value: ProgressValue::Fixed(0.5),
    };
    Thing::progress(key, progress)
}

fn text(key: &str) -> Thing {
    Thing::line(key, TextRole::Body, "some words")
}

#[test]
fn what_has_a_share_across_keeps_its_length_along() {
    for align in ALIGNS {
        let link = Thing::link("link", TextRole::Body, "a link", "https://example.org/");
        let column = aligned(Thing::column("it").wide(420.0), align).holding([
            button("own").filling(),
            button("said").filling().high(60.0),
            link.filling().high(50.0),
            text("words").filling().high(70.0),
        ]);
        let mut harness = alone(column);
        assert_eq!(size(&mut harness, "own"), [420.0, 34.0], "{align:?}");
        assert_eq!(size(&mut harness, "said"), [420.0, 60.0], "{align:?}");
        assert_eq!(size(&mut harness, "link"), [420.0, 50.0], "{align:?}");
        assert_eq!(size(&mut harness, "words"), [420.0, 70.0], "{align:?}");

        let link = Thing::link("link", TextRole::Body, "a link", "https://example.org/");
        let row = aligned(Thing::row("it").high(100.0), align).holding([
            button("said").reaching().wide(120.0),
            link.reaching().wide(130.0),
            text("words").reaching().wide(20.0),
        ]);
        let mut harness = alone(row);
        assert_eq!(size(&mut harness, "said"), [120.0, 100.0], "{align:?}");
        assert_eq!(size(&mut harness, "link"), [130.0, 100.0], "{align:?}");
        assert_eq!(size(&mut harness, "words"), [20.0, 100.0], "{align:?}");
    }
}

#[test]
fn a_length_across_counts_whatever_the_line_does() {
    for align in ALIGNS {
        let shared = |thing: Thing| thing.styled(|style| style.height = Length::Share(1.0));
        let column = aligned(Thing::column("it").sized(100.0, 300.0), align).holding([
            button("less").wide(60.0),
            text("words").wide(50.0),
            Thing::row("more").sized(140.0, 10.0),
            // The rest of the column is its height.
            shared(button("shared").wide(150.0)),
        ]);
        let mut harness = alone(column);
        assert_eq!(size(&mut harness, "less"), [60.0, 34.0], "{align:?}");
        assert_eq!(size(&mut harness, "words")[0], 50.0, "{align:?}");
        assert_eq!(size(&mut harness, "more"), [140.0, 10.0], "{align:?}");
        assert_eq!(size(&mut harness, "shared")[0], 150.0, "{align:?}");
        // What is longer than the line leaves it where it is aligned to.
        let left = harness.bounds("more")[0];
        let expected = match align {
            Align::Start | Align::Stretch => 0.0,
            Align::Center => -20.0,
            Align::End => -40.0,
        };
        assert_eq!(left, expected, "{align:?}");
    }
}

/// `holder` with what wants the whole across, as a card over something and as
/// the page itself: both times it is as large as what is in it.
fn assert_hugs(holder: impl Fn() -> Thing, across: usize, long: f32) {
    for align in ALIGNS {
        let picture = Thing::row("picture").sized(300.0, 200.0);
        let over = Thing::stack("stack").sized(300.0, 200.0);
        let mut harness = alone(over.holding([picture, aligned(holder(), align)]));
        assert_eq!(size(&mut harness, "it")[across], long, "{align:?}");
        let mut harness = PageHarness::new(aligned(holder(), align));
        assert_eq!(size(&mut harness, "it")[across], long, "root, {align:?}");
    }
}

#[test]
fn what_is_as_long_as_its_content_is_no_longer_for_a_share_in_it() {
    let mut harness = alone(text("words"));
    let [wide, high] = size(&mut harness, "words");
    assert_hugs(
        || Thing::column("it").holding([text("words"), bar("bar")]),
        0,
        wide,
    );
    let line = || Thing::new("line", Element::Divider);
    assert_hugs(
        || Thing::row("it").holding([text("words"), line()]),
        1,
        high,
    );
    // A share along it is as long as what asks for it: there is nothing left.
    let shared = || Thing::row("shared").filling().holding([text("more")]);
    let mut harness = alone(text("more"));
    let more = size(&mut harness, "more")[0];
    let row = || Thing::row("it").holding([text("words"), shared()]);
    assert_hugs(row, 0, wide + more);
}

#[test]
fn how_far_a_bar_is_says_nothing_of_how_much_room_it_takes() {
    let card = Thing::column("it").holding([Thing::row("wide").sized(90.0, 10.0), bar("bar")]);
    let mut harness = alone(card);
    assert_eq!(size(&mut harness, "it")[0], 90.0);
    assert_eq!(size(&mut harness, "bar"), [90.0, 3.0]);
}
