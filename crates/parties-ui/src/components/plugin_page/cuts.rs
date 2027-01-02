//! What cuts a scene on its page: the page itself, and every holder around the scene
//! that scrolls or is round. What lies in the scene and goes along under the edge of one
//! of them is seen in another size in every picture.

use std::sync::Arc;

use lurq::core::ElementRef;
use parties_plugin_api::page::{Element, Node};

use super::{look::LINE, on_screen::sides_of};

/// All of them around something, the page first.
#[derive(Clone, PartialEq)]
pub(super) struct Cuts(Arc<[Cut]>);

#[derive(Clone)]
struct Cut {
    /// Of what draws it. None of the page.
    number: Option<u64>,
    place: ElementRef,
    /// So wide is the line around it, which nothing in it is drawn over.
    line: f32,
}

/// One that is drawn by the same is the same.
impl PartialEq for Cut {
    fn eq(&self, other: &Self) -> bool {
        (self.number, self.line) == (other.number, other.line)
    }
}

impl Cuts {
    /// Of a page that lies there.
    pub fn of_page(place: &ElementRef) -> Self {
        Self(Arc::new([Cut {
            number: None,
            place: place.clone(),
            line: 0.0,
        }]))
    }

    /// Whether what lies in `node` ends at its frame. What lies in a scene ends at that
    /// in any case.
    pub fn has(node: &Node) -> bool {
        match node.element {
            Element::Scroll(_) => true,
            Element::Row | Element::Column | Element::Stack => node.style.radius > 0.0,
            _ => false,
        }
    }

    /// The same for what lies in `node`, which is laid out at `place`.
    pub fn and(&self, number: u64, place: &ElementRef, node: &Node) -> Self {
        let cut = Cut {
            number: Some(number),
            place: place.clone(),
            line: node.style.border.map_or(0.0, |_| LINE),
        };
        Self(self.0.iter().cloned().chain([cut]).collect())
    }

    pub fn places(&self) -> impl Iterator<Item = &ElementRef> {
        self.0.iter().map(|cut| &cut.place)
    }

    /// Where the page lies.
    pub fn page(&self) -> &ElementRef {
        &self.0[0].place
    }

    /// What is seen in each of them: its left and its upper side, its right and its lower.
    pub fn all(&self) -> impl Iterator<Item = [f32; 4]> {
        self.0.iter().map(Cut::sides)
    }
}

impl Cut {
    fn sides(&self) -> [f32; 4] {
        let [left, top, right, bottom] = sides_of(&self.place);
        let line = self.line;
        [left + line, top + line, right - line, bottom - line]
    }
}
