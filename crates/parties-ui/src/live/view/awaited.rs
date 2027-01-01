/// What the user makes on a page, until the party tells of it. What is on show
/// meanwhile stays as usable as before: the answer may come and the news
/// never. Choosing something else ends the waiting, and so does leaving the
/// page, and changing what is on show: the new one would take its place, and
/// with it what was changed and not saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Awaited<Id> {
    /// The user asked for one, and chose and changed nothing else since.
    is_wanted: bool,
    id: Option<Id>,
    /// The page was open at the last turn.
    was_open: bool,
}

impl<Id> Default for Awaited<Id> {
    fn default() -> Self {
        Self {
            is_wanted: false,
            id: None,
            was_open: false,
        }
    }
}

impl<Id> Awaited<Id> {
    /// The party is asked to make one.
    pub fn ask(&mut self) {
        self.is_wanted = true;
    }

    /// The party made it.
    pub fn made(&mut self, id: Id) {
        self.id = self.is_wanted.then_some(id);
    }

    /// The user chose something else, or goes on with what is on show.
    pub fn forget(&mut self) {
        self.is_wanted = false;
        self.id = None;
    }

    /// Every turn: what was waited for, once it `is_there`.
    pub fn arrived(&mut self, is_open: bool, is_there: impl Fn(&Id) -> bool) -> Option<Id> {
        if self.was_open && !is_open {
            self.forget();
        }
        self.was_open = is_open;
        self.id.take_if(|id| is_there(id))
    }
}
