//! A card as it is drawn: its picture, and what lies over it in its shape.

use parties_plugin::client::Any;
use parties_plugin::client::build::{Color, Fill, Length, Picture};
use parties_plugin::testing::TestPage;

use super::scene::Point;
use crate::page::Page;

pub struct Drawn {
    /// `cards/qh.png`, or `back.png`.
    pub picture: String,
    /// It has a veil, for it does not count.
    pub is_pale: bool,
    /// It has a line around it, for it does.
    pub has_line: bool,
    pub at: Point,
    pub size: Point,
    pub degrees: f32,
}

/// How large something in the scene is.
pub fn pixels(size: (Length, Length)) -> Point {
    let (Length::Pixels(width), Length::Pixels(height)) = size else {
        panic!("{size:?}")
    };
    (width, height)
}

/// The card with this key.
pub fn card(page: &TestPage<Page>, key: &str) -> Drawn {
    let node = page.node(key);
    assert!(matches!(node.element, Any::Stack), "{key}");
    let mut children = node.children.iter().map(|at| &page.nodes()[*at as usize]);
    let picture = children.next().expect("a picture");
    let Any::Image(Picture::Packed(name)) = &picture.element else {
        panic!("{key} is a picture first")
    };
    let shape = |at: u32| {
        let style = &page.nodes()[at as usize].style;
        format!("{:?} {:?} {}", style.width, style.height, style.radius)
    };
    let own = &node.style;
    let own = format!("{:?} {:?} {}", own.width, own.height, own.radius);
    assert!(node.children.iter().all(|at| shape(*at) == own), "{key}");
    let place = node.style.place.as_ref().expect("it is in the scene");
    let mut drawn = Drawn {
        picture: name.clone(),
        is_pale: false,
        has_line: false,
        at: (place.x, place.y),
        size: pixels((node.style.width, node.style.height)),
        degrees: place.degrees,
    };
    for over in children {
        drawn.has_line |= over.style.border.is_some();
        if let Some(fill) = &over.style.fill {
            // Dark enough to see it, and not so much that it cannot be read.
            let Fill::Solid(Color::Rgba((_, _, _, much))) = fill else {
                panic!("{fill:?}")
            };
            assert!((0x60..=0xB0).contains(much), "{much}");
            drawn.is_pale = true;
        }
        assert_eq!(over.style.opacity, 1.0);
    }
    // Nothing shines through any card.
    assert_eq!((node.style.opacity, picture.style.opacity), (1.0, 1.0));
    drawn
}

/// The keys of the cards on a page that begin so.
pub fn keys(page: &TestPage<Page>, begin: &str) -> Vec<String> {
    let nodes = page.nodes().iter();
    // What a card is made of is no card.
    let in_scene = nodes.filter(|node| node.style.place.is_some());
    let keys = in_scene.filter(|node| node.key.starts_with(begin));
    keys.map(|node| node.key.clone()).collect()
}
