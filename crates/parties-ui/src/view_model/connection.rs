//! Whether the party in front can be reached.

use super::ShellModel;
use crate::model::Reconnecting;

impl ShellModel {
    /// The loss of the party in front, while the client tries to get back to
    /// it.
    pub(crate) fn lost_in_front(&self) -> Option<Reconnecting> {
        let lost = self.reconnecting()?;
        let party = self.switcher().connected?;
        lost.is_of(party).then_some(lost)
    }
}
