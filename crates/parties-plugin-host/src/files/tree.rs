//! Which folder of a plugin lies in which, so that how deep a new one would
//! lie is known without a look at the disk.

use std::collections::HashMap;

use super::ledger::FileId;
use crate::limits::MAX_FOLDER_DEPTH;

/// The folders of a plugin. There are never more than it may have files.
#[derive(Debug)]
pub(super) struct Tree {
    outermost: FileId,
    /// Of each folder the one it lies in.
    within: HashMap<FileId, FileId>,
}

impl Tree {
    /// Only the folder of the plugin itself.
    pub(super) fn new(outermost: FileId) -> Self {
        Self {
            outermost,
            within: HashMap::new(),
        }
    }

    /// In how many folders this one lies. The one of the plugin lies in none,
    /// and of one that was never seen it is not known.
    pub(super) fn depth(&self, folder: FileId) -> Option<usize> {
        let mut folder = folder;
        for depth in 0..=MAX_FOLDER_DEPTH {
            if folder == self.outermost {
                return Some(depth);
            }
            folder = *self.within.get(&folder)?;
        }
        None
    }

    /// A folder was made or moved.
    pub(super) fn put(&mut self, folder: FileId, within: FileId) {
        self.within.insert(folder, within);
    }

    pub(super) fn gone(&mut self, folder: FileId) {
        self.within.remove(&folder);
    }

    /// How many folders it knows beside the one of the plugin.
    #[cfg(test)]
    pub(super) fn known(&self) -> usize {
        self.within.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(number: usize) -> FileId {
        (number as u64, 0)
    }

    /// Folders in each other, of which the innermost lies deepest.
    fn chain(depth: usize) -> Tree {
        let mut tree = Tree::new(id(0));
        for number in 1..=depth {
            tree.put(id(number), id(number - 1));
        }
        tree
    }

    #[test]
    fn a_folder_takes_what_is_in_it_along() {
        let mut tree = chain(5);
        tree.put(id(9), id(0));
        assert_eq!(tree.depth(id(0)), Some(0));
        assert_eq!(tree.depth(id(5)), Some(5));
        tree.put(id(3), id(9));
        assert_eq!(tree.depth(id(5)), Some(4));
        tree.gone(id(5));
        assert_eq!(tree.depth(id(5)), None);
    }

    #[test]
    fn nobody_goes_up_for_longer_than_a_folder_can_lie_deep() {
        let deepest = chain(MAX_FOLDER_DEPTH + 1);
        assert_eq!(deepest.depth(id(MAX_FOLDER_DEPTH)), Some(MAX_FOLDER_DEPTH));
        assert_eq!(deepest.depth(id(MAX_FOLDER_DEPTH + 1)), None);
        // Two that lie in each other, as no disk has them.
        let mut round = chain(2);
        round.put(id(1), id(2));
        assert_eq!(round.depth(id(2)), None);
    }
}
