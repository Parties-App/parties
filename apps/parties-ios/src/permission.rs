//! When iOS is to ask the user whether the client may show notifications.
//!
//! When the first of them is turned on in the settings, and at once: then the
//! user knows what the question is about. While all are off nobody is asked,
//! for there is nothing to show. One that is on since an earlier run asks iOS
//! again, which answers for the user, without a question, if they have
//! answered: so nothing is written down here.

/// The question, until it was asked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoticeQuestion {
    /// The settings want a notification of any kind.
    is_wanted: bool,
    /// The application takes input. With a question of iOS over it, it does not.
    in_front: bool,
    was_asked: bool,
}

/// Each says whether iOS is to ask now, which is so once in a run.
impl NoticeQuestion {
    /// The settings want notifications from now on, or none any more.
    #[must_use]
    pub fn wanted(&mut self, any: bool) -> bool {
        self.is_wanted = any;
        self.asks()
    }

    /// The application came to the front.
    #[must_use]
    pub fn came_to_the_front(&mut self) -> bool {
        self.in_front = true;
        self.asks()
    }

    /// The application takes no input any more.
    pub fn left_the_front(&mut self) {
        self.in_front = false;
    }

    fn asks(&mut self) -> bool {
        let now = self.is_wanted && self.in_front;
        now && !core::mem::replace(&mut self.was_asked, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An application in front of its user, with everything off.
    fn started() -> NoticeQuestion {
        let mut question = NoticeQuestion::default();
        assert!(!question.came_to_the_front(), "nothing is wanted");
        question
    }

    #[test]
    fn nobody_is_asked_while_all_are_off() {
        let mut question = started();
        assert!(!question.wanted(false));
        question.left_the_front();
        assert!(!question.came_to_the_front());
    }

    #[test]
    fn the_first_that_is_turned_on_asks_at_once_and_only_once() {
        let mut question = started();
        assert!(question.wanted(true));
        // The question itself takes the input away and gives it back.
        question.left_the_front();
        assert!(!question.came_to_the_front());
        assert!(!question.wanted(false));
        assert!(!question.wanted(true), "off and on again");
    }

    /// The settings are read before the window is there.
    #[test]
    fn one_that_is_on_since_an_earlier_run_asks_with_the_window() {
        let mut question = NoticeQuestion::default();
        assert!(!question.wanted(true));
        assert!(question.came_to_the_front());
    }

    #[test]
    fn nobody_is_asked_while_they_are_away() {
        let mut question = started();
        question.left_the_front();
        assert!(!question.wanted(true));
        assert!(question.came_to_the_front());
    }

    #[test]
    fn one_that_was_turned_off_while_they_were_away_asks_nothing() {
        let mut question = started();
        question.left_the_front();
        assert!(!question.wanted(true));
        assert!(!question.wanted(false));
        assert!(!question.came_to_the_front());
        assert!(question.wanted(true), "nobody was asked yet");
    }
}
