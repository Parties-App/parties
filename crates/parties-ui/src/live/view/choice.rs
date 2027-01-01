//! What is chosen of a list that changes by itself.

/// What is on show once the list that was `before` changed: what was chosen
/// while it `is_there`, else the next that is, else the one before it.
pub fn stays_or_next<Id: Clone + PartialEq>(
    before: &[Id],
    chosen: &Id,
    is_there: impl Fn(&Id) -> bool,
) -> Option<Id> {
    let place = before.iter().position(|id| id == chosen)?;
    let (above, from_it) = before.split_at(place);
    let mut near = from_it.iter().chain(above.iter().rev());
    near.find(|id| is_there(id)).cloned()
}
