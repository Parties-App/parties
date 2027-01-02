//! What a person does in the fields, sliders and switches of a page, and what is
//! in them.

use std::sync::Arc;

use lurq::{
    app::{
        ClipboardReader,
        events::{ClipboardContent, MouseButton},
    },
    layout::quad::{Quad, QuadContent},
};
use parties_plugin_api::page::Action;
use parties_ui::theme::{LightId, Tokens};

use super::page::PageHarness;

/// A recovery phrase of nobody: the first of the published ones.
pub const PHRASE: &str = "abandon abandon abandon abandon abandon abandon \
                          abandon abandon abandon abandon abandon about";

pub fn typed(key: &str, text: &str) -> Action {
    Action::Typed(key.to_owned(), text.to_owned())
}

pub fn entered(key: &str, text: &str) -> Action {
    Action::Entered(key.to_owned(), text.to_owned())
}

pub fn moved(key: &str, value: f32) -> Action {
    Action::Moved(key.to_owned(), value)
}

pub fn toggled(key: &str, on: bool) -> Action {
    Action::Toggled(key.to_owned(), on)
}

/// What the clipboard of a test holds. That of the computer is never read.
struct Clipboard(String);

impl ClipboardReader for Clipboard {
    fn read_text(&self) -> Option<String> {
        Some(self.0.clone())
    }

    fn read(&self) -> Option<ClipboardContent> {
        Some(ClipboardContent::text(self.0.clone()))
    }
}

impl PageHarness {
    /// Types into what has the keyboard, and the window draws each letter.
    pub fn types(&mut self, text: &str) {
        for letter in text.chars() {
            self.stroke(&letter.to_string());
            self.pass();
        }
    }

    /// A key goes down and up before the window draws.
    pub fn stroke(&mut self, key: &str) {
        let code = if key == " " { "Space" } else { key }.to_owned();
        self.tree
            .key_down(key.to_owned(), code.clone(), false, false, false);
        self.tree.key_up(key.to_owned(), code, false, false, false);
    }

    pub fn shift_tab(&mut self) {
        let tab = || "Tab".to_owned();
        self.tree.key_down(tab(), tab(), true, false, false);
        self.tree.key_up(tab(), tab(), true, false, false);
        self.pass();
    }

    /// Ctrl with this letter, or Cmd where that is the key.
    pub fn command(&mut self, letter: char) {
        let apple = cfg!(target_os = "macos");
        let code = format!("Key{}", letter.to_ascii_uppercase());
        self.tree.key_down_with_meta(
            letter.to_string(),
            code.clone(),
            false,
            !apple,
            false,
            apple,
        );
        self.tree
            .key_up_with_meta(letter.to_string(), code, false, !apple, false, apple);
        self.pass();
    }

    pub fn pastes(&mut self, text: &str) {
        let clipboard = Arc::new(Clipboard(text.to_owned()));
        self.tree.set_clipboard_reader(Some(clipboard as _));
        self.command('v');
    }

    /// What is written in the field.
    pub fn written(&mut self, key: &str) -> String {
        let field = self
            .tree
            .get_element_by_id_mut(&format!("in page:{key}-field"));
        let field = field.and_then(|field| field.as_text_input());
        field.unwrap_or_else(|| panic!("no field {key}")).value()
    }

    /// What an input method is composing there.
    pub fn composed(&mut self, key: &str) -> Option<String> {
        let field = self
            .tree
            .get_element_by_id_mut(&format!("in page:{key}-field"))?;
        field.as_text_input()?.composition()
    }

    /// How far along its length the slider stands, from 0 to 1.
    pub fn stands(&mut self, key: &str) -> f32 {
        let slider = self
            .tree
            .get_element_by_id_mut(&format!("in page:{key}-slider"));
        let slider = slider.and_then(|slider| slider.as_slider());
        let along = slider.unwrap_or_else(|| panic!("no slider {key}")).value();
        along / (1 << 20) as f32
    }

    /// Whether the switch is on, by where the knob stands in the track, which is 36
    /// wide. It is half a second on its way.
    pub fn is_on(&mut self, key: &str) -> bool {
        let [_, y, _, height] = self.bounds(key);
        let mut quads = self.quads();
        quads.retain(|quad| quad.y >= y && quad.y + quad.height <= y + height);
        let track = quads.iter().find(|quad| quad.width == 36.0);
        let track = track.unwrap_or_else(|| panic!("no switch {key}")).x;
        let is_knob = |quad: &&Quad| quad.width == quad.height && quad.width > 10.0;
        quads.iter().find(is_knob).expect("a knob").x > track + 10.0
    }

    /// The point of the slider that stands for this part of its length: the thumb
    /// stays inside of it, and is 16 wide.
    pub fn at_part(&mut self, key: &str, part: f32) -> (f32, f32) {
        let [x, y, width, height] = self.bounds(key);
        (x + 8.0 + part * (width - 16.0), y + height / 2.0)
    }

    /// Takes hold of the slider there.
    pub fn grips(&mut self, key: &str, part: f32) {
        let (x, y) = self.at_part(key, part);
        self.tree.mouse_move(x, y);
        self.tree.mouse_down(x, y, MouseButton::Left);
        self.pass();
    }

    /// Goes there with what it has hold of.
    pub fn drags(&mut self, key: &str, part: f32) {
        let (x, y) = self.at_part(key, part);
        self.tree.mouse_move(x, y);
        self.pass();
    }

    pub fn drops(&mut self, key: &str, part: f32) {
        let at = self.at_part(key, part);
        self.let_go(at);
    }
}

/// How high the hint of a button is. What says that nobody is told what is in a
/// field is higher.
const HINT: f32 = 26.0;

impl PageHarness {
    /// The frame of what the client draws over the page.
    pub fn drawn_over(&mut self) -> Option<[f32; 4]> {
        self.all_drawn_over().first().copied()
    }

    pub fn hint_frame(&mut self) -> Option<[f32; 4]> {
        let all = self.all_drawn_over();
        all.into_iter().find(|[.., height]| *height == HINT)
    }

    /// The frame of what says why nobody is told what is in a field.
    pub fn note_frame(&mut self) -> Option<[f32; 4]> {
        let all = self.all_drawn_over();
        all.into_iter().find(|[.., height]| *height != HINT)
    }

    fn all_drawn_over(&mut self) -> Vec<[f32; 4]> {
        let fill = Tokens::for_light(LightId::default()).menu.opaque().fill_top;
        let quads = self.quads().into_iter().filter(
            |quad| matches!(quad.content, QuadContent::Rect { color, .. } if color == fill),
        );
        let frames = quads.map(|quad| [quad.x, quad.y, quad.width, quad.height]);
        frames.collect()
    }
}

/// The text and the frame of the hint, if there is one.
pub fn hint(harness: &mut PageHarness) -> Option<(String, [f32; 4])> {
    let place = harness.drawn_over()?;
    let quads = harness.quads();
    let text = quads.iter().rev().find_map(|quad| match &quad.content {
        QuadContent::Text { text, .. } => Some(text.clone()),
        _ => None,
    });
    Some((text.expect("it has words"), place))
}
