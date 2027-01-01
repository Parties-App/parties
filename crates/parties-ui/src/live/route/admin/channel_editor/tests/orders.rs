//! The life of a typed name, in every order of what may happen to it.

use super::*;

/// What may come next. Each begins with what was typed before it, so several
/// things happen in one turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// A space after the name on show.
    Space,
    /// Another name.
    Name,
    /// The name that the party has, typed out.
    Back,
    Enter,
    /// The party tells that the channel has the name that was sent.
    Taken,
    /// The same, and that somebody else gave it another one: in one turn.
    TakenAndRenamed,
    Renamed,
    Ok,
    /// Refused, or out of time.
    Failed,
    OtherPage,
    OtherParty,
}

const STEPS: [Step; 11] = [
    Step::Space,
    Step::Name,
    Step::Back,
    Step::Enter,
    Step::Taken,
    Step::TakenAndRenamed,
    Step::Renamed,
    Step::Ok,
    Step::Failed,
    Step::OtherPage,
    Step::OtherParty,
];
const LENGTH: usize = 5;

/// A name that was sent and whose save is not over.
#[derive(Clone)]
struct Sent {
    name: String,
    then: Then,
    /// The party said so, or told of it.
    is_answered: bool,
    is_taken: bool,
    /// The window saw the channel with this name.
    is_seen: bool,
    /// Somebody else was first: the party refuses it.
    is_late: bool,
}

/// The page, and what the user wants of it, in the plainest words.
#[derive(Clone)]
struct Life {
    page: Page,
    /// The name the party has.
    now: String,
    /// The name the user wants and the party does not have as far as they can
    /// know.
    wanted: Option<String>,
    sent: Option<Sent>,
    names: usize,
}

impl Life {
    fn new_name(&mut self) -> String {
        self.names += 1;
        format!("Name {}", self.names)
    }

    fn is_on_its_way(&self) -> bool {
        self.sent.as_ref().is_some_and(|sent| !sent.is_seen)
    }

    /// Goes one step on, and `false` when there is nothing to step on.
    fn goes(&mut self, step: Step) -> bool {
        match step {
            Step::Space => {
                let shown = self.wanted.as_ref().unwrap_or(&self.now);
                self.page.types(&format!("{shown} "));
            }
            Step::Name => {
                let name = self.new_name();
                self.page.types(&name);
                self.wanted = Some(name);
            }
            Step::Back => {
                self.page.types(&self.now);
                // While another is on its way that is a change.
                self.wanted = self.is_on_its_way().then(|| self.now.clone());
            }
            Step::Enter => return self.enters(),
            Step::Taken | Step::TakenAndRenamed => return self.is_taken(step),
            Step::Renamed => {
                // What the party answered OK to comes before this.
                let sent = self.sent.as_mut().filter(|sent| !sent.is_taken);
                if let Some(sent) = sent {
                    if sent.is_answered {
                        return false;
                    }
                    sent.is_late = true;
                }
                let name = self.new_name();
                self.renamed(&name);
            }
            Step::Ok | Step::Failed => return self.is_answered(step == Step::Ok),
            Step::OtherPage => {
                for page in [PartySettingsPage::Overview, PartySettingsPage::Channels] {
                    self.page.does(Command::ShowPartySettings(page));
                }
            }
            Step::OtherParty => {
                self.page.turn_of(|view, _| {
                    view.leave_party_view();
                    Vec::new()
                });
                let channels = PartySettingsPage::Channels;
                self.page.does(Command::ShowPartySettings(channels));
                (self.wanted, self.sent) = (None, None);
            }
        }
        true
    }

    fn renamed(&mut self, name: &str) {
        name.clone_into(&mut self.now);
        self.page.lobby(|row| row.name = name.to_owned());
    }

    /// Enter: only what the user wants is sent, and not twice.
    fn enters(&mut self) -> bool {
        // Two on their way are in `texts`.
        let sent = self.sent.as_ref();
        if sent.is_some_and(|sent| sent.is_seen || self.wanted.as_ref() != Some(&sent.name)) {
            return false;
        }
        let wanted = self.wanted.clone().filter(|_| self.sent.is_none());
        let asked = self.page.commit();
        let name = asked.as_ref().and_then(|(_, update)| update.name.clone());
        assert_eq!(name, wanted);
        if let (Some((ask, _)), Some(name)) = (asked, name) {
            self.sent = Some(Sent {
                name,
                then: ask.then,
                is_answered: false,
                is_taken: false,
                is_seen: false,
                is_late: false,
            });
        }
        true
    }

    fn is_taken(&mut self, step: Step) -> bool {
        let sent = self.sent.as_mut();
        let Some(sent) = sent.filter(|sent| !sent.is_taken && !sent.is_late) else {
            return false;
        };
        sent.is_taken = true;
        sent.is_seen = step == Step::Taken;
        let (name, is_over) = (sent.name.clone(), sent.is_seen || sent.is_answered);
        if is_over {
            self.wanted.take_if(|wanted| *wanted == name);
        }
        if sent.is_answered {
            self.sent = None;
        }
        let name = match step {
            Step::Taken => name,
            _ => self.new_name(),
        };
        self.renamed(&name);
        true
    }

    fn is_answered(&mut self, is_ok: bool) -> bool {
        let sent = self.sent.as_mut();
        let Some(sent) = sent.filter(|sent| !sent.is_answered && !(is_ok && sent.is_late)) else {
            return false;
        };
        let then = sent.then.clone();
        let revision = data(&mut self.page.sources).channels.get(LOBBY);
        let revision = revision.expect("the Lobby").revision;
        if is_ok {
            sent.is_answered = true;
            if sent.is_taken {
                let name = sent.name.clone();
                let is_there = |wanted: &mut String| *wanted == name || *wanted == self.now;
                self.wanted.take_if(is_there);
                self.sent = None;
                self.page.answers(then, Ok(Answer::Saved(revision)));
            } else {
                // The change is still to come.
                let after = revision + 1;
                self.page.answers(then, Ok(Answer::Saved(after)));
            }
        } else {
            self.sent = None;
            self.wanted.take_if(|wanted| *wanted == self.now);
            self.page.answers(then, Err(RequestError::TimedOut));
        }
        true
    }

    /// The field shows what the user wants, or else what the party has, and a
    /// topic takes along no name but one that is wanted.
    fn is_right(&self, steps: &[Step]) {
        let state = self.page.toolkit.shown(&self.page.view, &self.page.sources);
        let shown = state.party_admin.channels.name;
        let wanted = self.wanted.as_ref();
        assert_eq!(shown.trim_end(), wanted.unwrap_or(&self.now), "{steps:?}");

        let mut page = self.page.clone();
        page.writes(|held| held.admin_channel_topic = "Roses".to_owned());
        let (_, update) = page.commit().expect("a topic");
        let on_its_way = self.sent.as_ref().filter(|sent| !sent.is_seen);
        let on_its_way = on_its_way.map(|sent| &sent.name);
        let sends = wanted.filter(|wanted| on_its_way != Some(*wanted));
        assert_eq!(update.name.as_ref(), sends, "{steps:?}");
    }

    fn goes_on(&self, steps: &mut Vec<Step>, seen: &mut usize) {
        for step in STEPS {
            let mut life = self.clone();
            steps.push(step);
            if life.goes(step) {
                life.is_right(steps);
                *seen += 1;
                if steps.len() < LENGTH {
                    life.goes_on(steps, seen);
                }
            }
            steps.pop();
        }
    }
}

/// Whatever comes after whatever: nobody loses what they typed, and nobody
/// takes back what somebody else changed.
#[test]
fn a_typed_name_is_right_in_every_order() {
    let life = Life {
        page: Page::open(),
        now: "Lobby".to_owned(),
        wanted: None,
        sent: None,
        names: 0,
    };
    let mut seen = 0;
    life.goes_on(&mut Vec::new(), &mut seen);
    assert!(seen > 10_000, "{seen}");
}
