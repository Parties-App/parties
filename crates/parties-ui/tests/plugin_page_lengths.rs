//! How long the nodes of a page are: a length counts as written, a share is of
//! what holds it, and how something is aligned says nothing of how long it is.

mod common;

use common::page::{PageHarness, give, wait_for};
use parties_plugin_api::page::{
    Align, Element, Length, Picture, Progress, ProgressValue, Shape, TextRole, Weight,
};
use parties_ui::fixtures::plugin_pages::{Thing, cover, plain};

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

fn picture(key: &str) -> Thing {
    Thing::image(key, "cover.png")
}

/// The page with `things` under a picture, once its file has come, which is as
/// wide and as high as `side`.
fn with_picture(side: u16, things: impl IntoIterator<Item = Thing>) -> PageHarness {
    let things = std::iter::once(picture("file")).chain(things);
    let mut harness = alone(Thing::column("things").holding(things));
    let file = cover(side.into(), [200, 100, 50], [200, 100, 50]);
    give(&mut harness, &Picture::Packed("cover.png".to_owned()), file);
    wait_for(&mut harness, "its size", |harness| {
        size(harness, "file") == [f32::from(side); 2]
    });
    harness
}

/// Makes a thing with this key.
type Made = fn(&str) -> Thing;

/// What knows its own size is as long as its line is wide where it asks for that,
/// and where the line stretches what asks for nothing.
#[test]
fn what_has_a_size_of_its_own_is_as_long_as_its_line_is_wide() {
    let kinds: [(&str, Made); 3] = [
        ("a picture", picture),
        ("a symbol", |key| Thing::sign(key, "close", "Remove")),
        ("a button", button),
    ];
    let asks = ALIGNS.map(|align| (align, Length::Share(1.0)));
    let all = asks.into_iter().chain([(Align::Stretch, Length::Content)]);
    for (align, across) in all {
        for (kind, thing) in kinds {
            let what = format!("{kind}, {align:?}, {across:?}");
            let over = |key| thing(key).styled(|style| style.width = across);
            let beside = |key| thing(key).styled(|style| style.height = across);
            let column = aligned(Thing::column("column").wide(200.0), align);
            let row = aligned(Thing::row("row").high(150.0), align);
            let mut harness = with_picture(
                80,
                [
                    Thing::row("apart").holding([thing("own")]),
                    column.holding([over("over"), over("over, 60").high(60.0)]),
                    row.holding([beside("beside"), beside("beside, 60").wide(60.0)]),
                ],
            );
            let [wide, high] = size(&mut harness, "own");
            assert_eq!(size(&mut harness, "over"), [200.0, high], "{what}");
            assert_eq!(size(&mut harness, "over, 60"), [200.0, 60.0], "{what}");
            assert_eq!(size(&mut harness, "beside"), [wide, 150.0], "{what}");
            assert_eq!(size(&mut harness, "beside, 60"), [60.0, 150.0], "{what}");
        }
    }
}

/// A file that is larger than the line, and a height that would make it wider
/// than that, make it no longer across.
#[test]
fn a_picture_that_has_the_whole_across_is_no_longer_than_that() {
    let asks = ALIGNS.map(|align| (align, Length::Share(1.0)));
    let all = asks.into_iter().chain([(Align::Stretch, Length::Content)]);
    for (align, across) in all {
        for side in [80, 300, 600] {
            let what = format!("{side}, {align:?}, {across:?}");
            let over = |key| picture(key).styled(|style| style.width = across);
            let beside = |key| picture(key).styled(|style| style.height = across);
            let shared = |key| over(key).styled(|style| style.height = Length::Share(1.0));
            let column = |key| aligned(Thing::column(key).wide(200.0), align);
            let row = aligned(Thing::row("row").high(150.0), align);
            let mut harness = with_picture(
                side,
                [
                    column("column").holding([over("over"), over("over, 250").high(250.0)]),
                    row.holding([beside("beside"), beside("beside, 250").wide(250.0)]),
                    column("both")
                        .high(300.0)
                        .holding([shared("one"), shared("two")]),
                ],
            );
            let own = f32::from(side);
            for (key, expected) in [
                ("over", [200.0, own]),
                ("over, 250", [200.0, 250.0]),
                ("beside", [own, 150.0]),
                ("beside, 250", [250.0, 150.0]),
                ("one", [200.0, 150.0]),
                ("two", [200.0, 150.0]),
            ] {
                assert_eq!(size(&mut harness, key), expected, "{key}: {what}");
            }
        }
    }
}

/// That is not so for what has a least size, for a pointer has to find it.
#[test]
fn a_button_keeps_its_own_size_in_a_line_that_is_shorter() {
    let sign = |key| Thing::sign(key, "close", "Remove");
    for align in ALIGNS {
        let column = aligned(Thing::column("column").wide(20.0), align);
        let mut harness = alone(column.holding([sign("it").filling()]));
        assert_eq!(size(&mut harness, "it"), [34.0, 34.0], "{align:?}");
    }
    let row = aligned(Thing::row("row").high(20.0), Align::Stretch);
    let mut harness = alone(row.holding([sign("sign"), button("words")]));
    assert_eq!(size(&mut harness, "sign")[1], 34.0);
    assert_eq!(size(&mut harness, "words")[1], 34.0);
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

/// Something behind the words that is as large as they are.
#[test]
fn a_stack_that_shares_what_its_line_has_not_is_as_large_as_what_is_in_it() {
    let [wide, high] = size(&mut alone(text("words")), "words");
    let card = || {
        let ground = Thing::row("ground").filling().reaching();
        let card = Thing::stack("card").filling().reaching();
        card.holding([ground, text("words")])
    };
    for holder in [Thing::row("it"), Thing::column("it")] {
        let mut harness = alone(holder.holding([text("before"), card()]));
        for key in ["card", "ground"] {
            assert_eq!(size(&mut harness, key), [wide, high], "{key}");
        }
    }
}

#[test]
fn how_far_a_bar_is_says_nothing_of_how_much_room_it_takes() {
    let card = Thing::column("it").holding([Thing::row("wide").sized(90.0, 10.0), bar("bar")]);
    let mut harness = alone(card);
    assert_eq!(size(&mut harness, "it")[0], 90.0);
    assert_eq!(size(&mut harness, "bar"), [90.0, 3.0]);
}
