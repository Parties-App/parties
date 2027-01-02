//! The letters of a page. In a scene they grow and shrink with it, but none is
//! smaller than a person can read: there the text is made larger than its role says
//! and is cut to the place it has.

use lurq::{
    app::App,
    components::{Text, TextInput},
    core::Signal,
    layout::Size,
    node::color::Color,
};

use super::scene::Zoom;
use crate::theme::{
    TextRole,
    typography::{paragraph_no_smaller, size_no_smaller, text_input_no_smaller, text_no_smaller},
};

/// No text is smaller on the screen.
const LEAST: f32 = 11.0;
/// So large at most a text is made for that. In what is drawn smaller yet, a twelfth
/// of its size and less, nothing could be read, and is not drawn: the letters are
/// pictures of this size for the graphics card, and there are many of them.
const MOST: f32 = 128.0;
/// What is drawn less large than this has no letters.
pub(super) const SMALLEST: f32 = LEAST / MOST;

#[derive(Clone, Copy)]
pub(super) struct Letters {
    /// The least size of a letter where it is laid out. `None` when none is drawn.
    least: Option<f32>,
}

impl Letters {
    pub fn of(zoom: Zoom) -> Self {
        Self {
            least: (zoom.least >= SMALLEST).then(|| zoom.laid_out(LEAST)),
        }
    }

    /// One line, which is cut where it has no room.
    pub fn line(self, role: TextRole, ink: Color, words: &str) -> Text {
        let (words, least) = self.readable(words);
        text_no_smaller(role, ink, words, least)
    }

    /// As many lines as it needs.
    pub fn lines(self, role: TextRole, ink: Color, words: &str) -> Text {
        let (words, least) = self.readable(words);
        paragraph_no_smaller(role, ink, words, least)
    }

    /// What is written into a field of one line.
    pub fn input(
        self,
        role: TextRole,
        ink: Color,
        placeholder: Color,
        value: Signal<String>,
    ) -> TextInput {
        text_input_no_smaller(role, (ink, placeholder), value, self.least.unwrap_or(0.0))
    }

    /// How large these words are in one line.
    pub fn size_of(self, app: &App, role: TextRole, words: &str) -> Size {
        let (words, least) = self.readable(words);
        size_no_smaller(app, role, words, least)
    }

    fn readable(self, words: &str) -> (&str, f32) {
        self.least.map_or(("", 0.0), |least| (words, least))
    }
}
