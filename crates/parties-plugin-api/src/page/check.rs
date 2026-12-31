//! The rules a page is held to before anybody sees it
//! (docs/architecture/21-plugins.md, section 5.2).

use std::collections::{BTreeSet, HashSet};

use parties_proto::limits::MAX_PAGE_PICTURES;
use parties_proto::links::is_link;
use parties_proto::plugins::page::check_picture_name;
use parties_proto::plugins::{PluginError, check_timed};
use parties_proto::v2::plugin_argument::Value;
use parties_proto::v2::plugin_text::Kind;

use super::{
    Element, Entrance, Fill, Length, Node, Page, Picture, Placement, ProgressValue, Sides, Size,
    Slider, Style, Text, words,
};
use crate::limits::{
    MAX_DEGREES, MAX_FIELD_CHARS, MAX_ICON_NAME_LEN, MAX_MEASURE, MAX_PAGE_DEPTH, MAX_PAGE_KEY_LEN,
    MAX_PAGE_LINK_LEN, MAX_PAGE_MEMBERS, MAX_PAGE_NODES, MAX_PAGE_TEXT_LEN, MAX_SCALE, MAX_SHARE,
    MAX_SLIDER_END, MAX_SLIDER_STEPS, MIN_SLIDER_STEP,
};
use crate::place::is_packed_picture;
use crate::shown::shown;

/// Which rule a page breaks.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PageFault {
    /// It has no root.
    #[error("the page has no nodes")]
    Empty,
    /// It has too many nodes.
    #[error("the page has {0} nodes, {MAX_PAGE_NODES} are allowed")]
    TooManyNodes(usize),
    /// Its nodes lie too deep in each other.
    #[error("more than {MAX_PAGE_DEPTH} nodes of the page lie in each other")]
    TooDeep,
    /// Its texts are too long together.
    #[error("the texts and names of the page have more than {MAX_PAGE_TEXT_LEN} bytes")]
    TooMuchText,
    /// It names too many members.
    #[error("the page names more than {MAX_PAGE_MEMBERS} members")]
    TooManyMembers,
    /// It names more given pictures than an activity can have.
    #[error("the page names more than {MAX_PAGE_PICTURES} pictures of the server part")]
    TooManyPictures,
    /// A difference that belongs to another page.
    #[error("the difference does not fit the page: {0}")]
    Unfit(&'static str),
    /// One of its nodes breaks a rule.
    #[error("the node \"{key}\": {fault}")]
    Node {
        /// Its key, as far as it can be shown.
        key: String,
        /// The rule.
        fault: NodeFault,
    },
}

/// Which rule a node breaks.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NodeFault {
    /// Its key is too long, is none, or has a character that no name has.
    #[error("a key has 1 to {MAX_PAGE_KEY_LEN} bytes, and nothing in it that cannot be seen")]
    Key,
    /// Another one has the same key.
    #[error("another node has the same key")]
    KeyTwice,
    /// A child that is not there or stands before it.
    #[error("its child {0} is not behind it in the list")]
    Child(u32),
    /// Two nodes have it as a child, or one has it twice.
    #[error("it lies in more than one place")]
    TwoParents,
    /// Nothing leads to it.
    #[error("it lies in no other node")]
    NoParent,
    /// It is of a kind that holds nothing.
    #[error("nothing can lie in a node of its kind")]
    HoldsNothing,
    /// Its place in the other one would be scaled a second time, and a third.
    #[error("a scene cannot lie in another one, at any depth")]
    SceneInScene,
    /// A number is none, or out of its range.
    #[error("{0} is no number, or out of its range")]
    Number(&'static str),
    /// No name of a picture, of a symbol, of a message or of an argument.
    #[error("there cannot be {0} of the name \"{1}\"")]
    Name(&'static str, String),
    /// A slider without a length, or with steps nobody can count.
    #[error(
        "a slider ends at least {MIN_SLIDER_STEP} behind its beginning, and its step is 0, or at \
         least that and a millionth of the end that is further from 0"
    )]
    Slider,
    /// A field takes less than it holds, or more than it may.
    #[error("a text field takes 1 to {MAX_FIELD_CHARS} characters, and no fewer than are in it")]
    Field,
    /// An address nobody opens.
    #[error("its address is no link, or has more than {MAX_PAGE_LINK_LEN} bytes")]
    Link,
    /// A text or a time breaks a rule they have everywhere.
    #[error("{0}")]
    Text(PluginError),
}

impl Page {
    /// Checks what a client part gave and makes a page of it. What nobody can
    /// read in a text is no fault and is left out of the page
    /// ([`readable`](parties_proto::plugins::readable)); its lengths count as
    /// they were given.
    ///
    /// # Errors
    ///
    /// A [`PageFault`] with the first rule that is broken.
    pub fn check(mut nodes: Vec<Node>) -> Result<Self, PageFault> {
        match nodes.len() {
            0 => return Err(PageFault::Empty),
            count if count > MAX_PAGE_NODES => return Err(PageFault::TooManyNodes(count)),
            _ => {}
        }
        check_shape(&nodes)?;
        let mut contents = Contents::default();
        for node in &nodes {
            contents.add(node)?;
        }
        for node in &mut nodes {
            words::clean(node);
        }
        Ok(Self {
            nodes: in_order(nodes),
        })
    }
}

/// The fault of this node.
fn at(node: &Node, fault: NodeFault) -> PageFault {
    PageFault::Node {
        key: shown(&node.key),
        fault,
    }
}

/// Whether the nodes make one tree that is not too deep.
fn check_shape(nodes: &[Node]) -> Result<(), PageFault> {
    // How deep each lies. It is known before the node is looked at, for its
    // parent stands before it.
    let mut depths = vec![0; nodes.len()];
    depths[0] = 1;
    // Whether it is in a scene, or is one.
    let mut in_scene = vec![false; nodes.len()];
    for (index, node) in nodes.iter().enumerate() {
        let depth = depths[index];
        if depth == 0 {
            return Err(at(node, NodeFault::NoParent));
        }
        if depth > MAX_PAGE_DEPTH {
            return Err(PageFault::TooDeep);
        }
        if !node.children.is_empty() && !node.element.holds_others() {
            return Err(at(node, NodeFault::HoldsNothing));
        }
        if matches!(node.element, Element::Scene(_)) {
            if in_scene[index] {
                return Err(at(node, NodeFault::SceneInScene));
            }
            in_scene[index] = true;
        }
        for child in &node.children {
            let place = usize::try_from(*child).ok();
            let place = place.filter(|place| *place > index && *place < nodes.len());
            let Some(place) = place else {
                return Err(at(node, NodeFault::Child(*child)));
            };
            if depths[place] != 0 {
                return Err(at(&nodes[place], NodeFault::TwoParents));
            }
            depths[place] = depth + 1;
            in_scene[place] = in_scene[index];
        }
    }
    Ok(())
}

/// The nodes of a tree, each before what lies in it and that in its order.
fn in_order(nodes: Vec<Node>) -> Vec<Node> {
    let mut order = Vec::with_capacity(nodes.len());
    let mut places = vec![0; nodes.len()];
    let mut next = vec![0_u32];
    while let Some(index) = next.pop() {
        let index = index as usize;
        places[index] = u32::try_from(order.len()).unwrap_or(u32::MAX);
        order.push(index);
        next.extend(nodes[index].children.iter().rev());
    }
    let mut nodes: Vec<_> = nodes.into_iter().map(Some).collect();
    let mut ordered = Vec::with_capacity(order.len());
    for mut node in order.into_iter().filter_map(|index| nodes[index].take()) {
        for child in &mut node.children {
            *child = places[*child as usize];
        }
        ordered.push(node);
    }
    ordered
}

/// What the nodes hold together.
#[derive(Default)]
struct Contents<'a> {
    keys: HashSet<&'a str>,
    members: BTreeSet<u64>,
    /// The names of the given pictures.
    pictures: HashSet<&'a str>,
    /// The bytes of all names and texts.
    len: usize,
}

impl<'a> Contents<'a> {
    fn add(&mut self, node: &'a Node) -> Result<(), PageFault> {
        let broken = |fault| at(node, fault);
        if !words::is_key(&node.key) {
            return Err(broken(NodeFault::Key));
        }
        if !self.keys.insert(&node.key) {
            return Err(broken(NodeFault::KeyTwice));
        }
        self.len += node.key.len() + texts_len(node);
        if self.len > MAX_PAGE_TEXT_LEN {
            return Err(PageFault::TooMuchText);
        }
        self.members.extend(node.members());
        if self.members.len() > MAX_PAGE_MEMBERS {
            return Err(PageFault::TooManyMembers);
        }
        if let Some(Picture::Given(name)) = node.element.picture() {
            self.pictures.insert(name);
        }
        if self.pictures.len() > MAX_PAGE_PICTURES {
            return Err(PageFault::TooManyPictures);
        }
        node.texts()
            .try_for_each(words::check_text)
            .map_err(broken)?;
        check_element(&node.element).map_err(broken)?;
        check_style(&node.style).map_err(broken)
    }
}

/// The bytes of the texts of a node and of the names of its pictures and
/// symbols.
fn texts_len(node: &Node) -> usize {
    let element = &node.element;
    let own = match element {
        Element::Icon(name) => name.len(),
        Element::Button(button) => button.icon.as_ref().map_or(0, String::len),
        Element::TextField(field) => field.value.len() + field.icon.as_ref().map_or(0, String::len),
        Element::Link(link) => link.url.len(),
        _ => 0,
    };
    let picture = match element.picture() {
        Some(Picture::Packed(name) | Picture::Given(name)) => name.len(),
        None => 0,
    };
    own + picture + node.texts().map(text_len).sum::<usize>()
}

fn text_len(text: &Text) -> usize {
    match &text.kind {
        None => 0,
        Some(Kind::Plain(text)) => text.len(),
        Some(Kind::Message(message)) => {
            let arguments = message.arguments.iter().map(|argument| {
                let value = match &argument.value {
                    Some(Value::Text(text)) => text.len(),
                    _ => 0,
                };
                argument.name.len() + value
            });
            message.id.len() + arguments.sum::<usize>()
        }
    }
}

fn check_element(element: &Element) -> Result<(), NodeFault> {
    if let Some(picture) = element.picture() {
        check_picture(picture)?;
    }
    match element {
        Element::Scene(size) => check_size(size),
        Element::Icon(name) => check_icon(name),
        Element::Button(button) => button.icon.as_deref().map_or(Ok(()), check_icon),
        Element::TextField(field) => {
            let takes = (1..=MAX_FIELD_CHARS).contains(&field.most);
            let fits = takes && words::fits_field(&field.value, field.most);
            fits.then_some(()).ok_or(NodeFault::Field)?;
            field.icon.as_deref().map_or(Ok(()), check_icon)
        }
        Element::Slider(slider) => check_slider(slider),
        Element::Progress(progress) => match &progress.value {
            ProgressValue::Fixed(value) => within("its progress", *value, 0.0, 1.0),
            ProgressValue::Timed(timed) | ProgressValue::Left(timed) => {
                check_timed(timed).map_err(NodeFault::Text)
            }
        },
        Element::Link(link) => {
            let opens = link.url.len() <= MAX_PAGE_LINK_LEN && is_link(&link.url);
            opens.then_some(()).ok_or(NodeFault::Link)
        }
        _ => Ok(()),
    }
}

fn check_picture(picture: &Picture) -> Result<(), NodeFault> {
    let (is_one, name) = match picture {
        Picture::Packed(name) => (is_packed_picture(name), name),
        Picture::Given(name) => (check_picture_name(name).is_ok(), name),
    };
    if is_one {
        Ok(())
    } else {
        Err(NodeFault::Name("a picture", shown(name)))
    }
}

/// Which symbols there are is known to the client that draws them. One it does
/// not have stays empty.
fn check_icon(name: &str) -> Result<(), NodeFault> {
    let letter = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
    if (1..=MAX_ICON_NAME_LEN).contains(&name.len()) && name.bytes().all(letter) {
        Ok(())
    } else {
        Err(NodeFault::Name("a symbol", shown(name)))
    }
}

/// Its value, the share of its length it stands at and the number of its steps
/// are numbers, and an `f32` tells each step from the next.
///
/// The length is what is left between two ends that were rounded to an `f32`
/// each, and may miss the least one by as much: 0.501 is 0.00099999 above 0.5.
fn check_slider(slider: &Slider) -> Result<(), NodeFault> {
    let (least, most, step) = (slider.least, slider.most, slider.step);
    for end in [least, most] {
        within("an end of a slider", end, -MAX_SLIDER_END, MAX_SLIDER_END)?;
    }
    within("the value of a slider", slider.value, least, most)?;
    within("the step of a slider", step, 0.0, MAX_SLIDER_END)?;
    let further = least.abs().max(most.abs());
    let is_counted = step >= MIN_SLIDER_STEP && step * MAX_SLIDER_STEPS >= further;
    let rounded = further * f32::EPSILON;
    let is_long = most > least && most - least + rounded >= MIN_SLIDER_STEP;
    if is_long && (step == 0.0 || is_counted) {
        Ok(())
    } else {
        Err(NodeFault::Slider)
    }
}

fn check_style(style: &Style) -> Result<(), NodeFault> {
    for length in [style.width, style.height] {
        match length {
            Length::Content => {}
            Length::Share(share) => within("a share", share, 0.0, MAX_SHARE)?,
            Length::Pixels(pixels) => within("a length", pixels, 0.0, MAX_MEASURE)?,
        }
    }
    let Sides {
        top,
        right,
        bottom,
        left,
    } = style.padding;
    let padding = [top, right, bottom, left].map(|side| ("its padding", side));
    let others = [("its gap", style.gap), ("its radius", style.radius)];
    for (what, measure) in padding.into_iter().chain(others) {
        within(what, measure, 0.0, MAX_MEASURE)?;
    }
    within("its opacity", style.opacity, 0.0, 1.0)?;
    if let Some(Fill::Linear { degrees, .. }) = style.fill {
        within(
            "the direction of its fill",
            degrees,
            -MAX_DEGREES,
            MAX_DEGREES,
        )?;
    }
    if let Some(place) = &style.place {
        check_placement(place)?;
    }
    if let Some(Entrance { place, opacity }) = &style.entrance {
        within("the opacity it comes from", *opacity, 0.0, 1.0)?;
        if let Some(place) = place {
            check_placement(place)?;
        }
    }
    Ok(())
}

fn check_placement(place: &Placement) -> Result<(), NodeFault> {
    within("its place", place.x, -MAX_MEASURE, MAX_MEASURE)?;
    within("its place", place.y, -MAX_MEASURE, MAX_MEASURE)?;
    within("its turn", place.degrees, -MAX_DEGREES, MAX_DEGREES)?;
    within("its scale", place.scale, 0.0, MAX_SCALE)
}

/// A scene is scaled to its place, which nothing without an extent can be.
fn check_size(size: &Size) -> Result<(), NodeFault> {
    for side in [size.width, size.height] {
        within("a side of the scene", side, 1.0, MAX_MEASURE)?;
    }
    Ok(())
}

/// A number that is none is in no range.
fn within(what: &'static str, value: f32, least: f32, most: f32) -> Result<(), NodeFault> {
    if (least..=most).contains(&value) {
        Ok(())
    } else {
        Err(NodeFault::Number(what))
    }
}
