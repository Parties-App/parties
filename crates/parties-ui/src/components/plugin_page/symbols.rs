//! The symbols a page can ask for by name. The list is also in
//! `docs/architecture/21-plugins.md` section 5.2, for whoever writes a plugin:
//! a name that was published stays and stays that symbol.

use crate::components::icon::Icon;

/// Every symbol there is, by its name.
pub const SYMBOLS: &[(&str, Icon)] = &[
    ("arrow-down", Icon::ArrowDown),
    ("arrow-out", Icon::ArrowOut),
    ("arrow-right", Icon::ArrowRight),
    ("arrow-up", Icon::ArrowUp),
    ("bell", Icon::Bell),
    ("camera", Icon::Photo),
    ("caret-down", Icon::CaretDown),
    ("caret-left", Icon::CaretLeft),
    ("caret-right", Icon::CaretRight),
    ("caret-up", Icon::CaretUp),
    ("chat", Icon::Chat),
    ("check", Icon::Check),
    ("clock", Icon::Clock),
    ("close", Icon::Close),
    ("copy", Icon::Copy),
    ("download", Icon::Download),
    ("edit", Icon::Edit),
    ("file", Icon::File),
    ("fire", Icon::Fire),
    ("flag", Icon::Report),
    ("folder", Icon::Folder),
    ("globe", Icon::Globe),
    ("grip", Icon::Drag),
    ("hidden", Icon::Hidden),
    ("image", Icon::Image),
    ("info", Icon::Info),
    ("link", Icon::Link),
    ("lock", Icon::Lock),
    ("minus", Icon::Minus),
    ("more", Icon::More),
    ("music", Icon::Music),
    ("palette", Icon::Palette),
    ("people", Icon::Members),
    ("person", Icon::Profile),
    ("pin", Icon::Pin),
    ("play", Icon::Play),
    ("plus", Icon::Plus),
    ("poker-chip", Icon::PokerChip),
    ("refresh", Icon::Refresh),
    ("search", Icon::Search),
    ("settings", Icon::Settings),
    ("skip", Icon::SkipForward),
    ("smiley", Icon::Emoji),
    ("sort", Icon::Sort),
    ("sound", Icon::Speaker),
    ("sound-off", Icon::SpeakerOff),
    ("thumbs-up", Icon::ThumbsUp),
    ("ticket", Icon::Ticket),
    ("trash", Icon::Trash),
    ("visible", Icon::Watching),
    ("warning", Icon::Warning),
];

/// The symbol with this name. `None` for one the client does not have.
#[must_use]
pub fn symbol(name: &str) -> Option<Icon> {
    let place = SYMBOLS.binary_search_by_key(&name, |(name, _)| name);
    place.ok().map(|place| SYMBOLS[place].1)
}
