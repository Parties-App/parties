//! What a window goes on to show of the reports while the client does not
//! hold them: it lets go of the lists with their page and with the
//! connection, and loads them anew after that.

use std::sync::{Arc, Mutex, PoisonError};

use lurq::components::Column;

use crate::{
    model::{PartyId, PartySettingsPage, Reports, ReportsState},
    theme::Animated,
    view_model::ShellModel,
};

/// How much of old lists still shows: as much as of a page under the loss of
/// its connection.
const OLD: f32 = 0.5;

/// The lists as they were drawn last. Whoever draws them keeps one of these
/// for as long as they are to come back.
#[derive(Default)]
pub(super) struct KeptReports(Mutex<Drawn>);

#[derive(Default)]
struct Drawn {
    party: Option<PartyId>,
    reports: Arc<Reports>,
}

/// What there is to draw.
pub(super) struct ReportsNow {
    pub(super) reports: Arc<Reports>,
    /// It is what there was: the client does not hold it, and nothing can be
    /// done with it before the lists have come anew.
    pub(super) is_old: bool,
}

impl KeptReports {
    /// Lets go of the lists once the user may not read them any more, or is in
    /// another party or in none. Whoever keeps them where they are not drawn
    /// calls this in every render: when the user may read them again, there is
    /// nothing of before.
    pub(super) fn follow(&self, model: &ShellModel) {
        let is_theirs = model.party().access.reads_reports();
        let party = model.switcher().connected;
        let mut drawn = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !is_theirs || drawn.party != party {
            *drawn = Drawn::default();
        }
    }

    /// What the state has of the reports, or what it had of them.
    pub(super) fn now(&self, model: &ShellModel) -> ReportsNow {
        self.follow(model);
        let mut drawn = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let is_in_front = model.party_settings() == Some(PartySettingsPage::Reports)
            && model.party().access.reads_reports();
        let mut is_old = false;
        if is_in_front {
            let now = model.reports();
            is_old =
                now.state == ReportsState::Loading && drawn.reports.state == ReportsState::Ready;
            if !is_old {
                *drawn = Drawn {
                    party: model.switcher().connected,
                    reports: Arc::new(now),
                };
            }
        }
        ReportsNow {
            reports: Arc::clone(&drawn.reports),
            is_old,
        }
    }
}

/// `part` of the lists, dim and deaf while it `is_old`.
pub(super) fn aged(part: Column, is_old: bool) -> Column {
    let part = part.follows_state();
    if is_old {
        part.class("dim").opacity(OLD).inert(true)
    } else {
        part.opacity(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        fixtures::{self, Pictures},
        model::ShellState,
    };

    fn change(model: &ShellModel, change: impl FnOnce(&mut ShellState)) {
        let mut state = model.snapshot();
        change(&mut state);
        model.apply(state);
    }

    fn is_empty(kept: &KeptReports, model: &ShellModel) -> bool {
        let now = kept.now(model);
        !now.is_old && now.reports.is_empty()
    }

    /// What was let go of does not come back with the right or the party.
    #[test]
    fn nothing_is_kept_of_what_may_not_be_read_or_is_of_another_party() {
        type Change = fn(&mut ShellState);
        let losses: [Change; 3] = [
            |state| state.party.access.pages.clear(),
            |state| state.switcher.connected = Some(PartyId(77)),
            |state| state.switcher.connected = None,
        ];
        for lose in losses {
            let model = ShellModel::new(fixtures::glass_reports(&Pictures::none(), None));
            let kept = KeptReports::default();
            let before = model.snapshot();
            assert!(!is_empty(&kept, &model));
            change(&model, |state| {
                state.party_admin.reports = Reports::default()
            });
            assert!(kept.now(&model).is_old);
            change(&model, lose);
            kept.follow(&model);
            change(&model, |state| {
                state.party = before.party;
                state.switcher = before.switcher;
            });
            assert!(is_empty(&kept, &model));
        }
    }
}
