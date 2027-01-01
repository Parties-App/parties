//! A plugin on its way from a file to a party: the dialog of the shell, the
//! reading, and the sending.
//!
//! Each of these may take minutes, and the dialog as long as the user likes, so
//! none of them holds a place of the effects. The window holds what is on its
//! way ([`AddingBook`]), and each step has one of two ends. It says what became
//! of it, also when it panicked. Or the window holds it no longer (it was
//! stopped, the session is over), and the driver lets go of it: nothing more is
//! sent. The core keeps every one of its own waits within a bound.

use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;

use parties_core::{
    AddPluginError, AddStep, Engine, PluginFileError, RequestError, SessionHandle, TransferError,
};
use parties_proto::v2;
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinSet;

use super::super::effect::{AddingCall, AddingDone, Outcome, PluginAnswer, PluginDone};
use super::super::files::{ChooseFiles, FileRequest};
use super::super::limits::MAX_PLUGIN_FILE_DIALOGS;
use super::super::source::SessionKey;
use super::super::view::AddingBook;
use super::wishes::want;
use super::{Input, Shared};
use crate::l10n::tag;
use crate::model::AddNumber;
use crate::view_model::ShellModel;

/// What is still wanted of the plugins on their way.
pub(super) struct Adding {
    /// What the window holds as the last turn left it, by its numbers.
    wanted: watch::Sender<Vec<AddNumber>>,
    /// A place for each dialog of the shell that is open.
    choices: Arc<Semaphore>,
}

impl Default for Adding {
    fn default() -> Self {
        Self {
            wanted: watch::Sender::default(),
            choices: Arc::new(Semaphore::new(MAX_PLUGIN_FILE_DIALOGS)),
        }
    }
}

impl Adding {
    /// Takes over what the window holds after a turn.
    pub(super) fn keep(&self, book: &AddingBook) {
        want(&self.wanted, book.numbers().collect());
    }
}

/// One step of the file with this number, and where its answer goes.
struct Step {
    shared: Arc<Shared>,
    model: ShellModel,
    session: SessionKey,
    number: AddNumber,
}

impl Step {
    fn tell(&self, done: AddingDone) {
        let outcome = Outcome::Plugins(Box::new(PluginAnswer {
            session: self.session,
            done: PluginDone::Adding(self.number, done),
        }));
        self.shared.background(&self.model, Input::Outcome(outcome));
    }

    async fn run(&self, party: Option<SessionHandle>, call: AddingCall) -> AddingDone {
        match call {
            AddingCall::Choose => {
                let ask = self.shared.options.files.clone();
                let choices = &self.shared.adding.choices;
                AddingDone::Chosen(choose(ask, choices).await)
            }
            AddingCall::Read(path) => AddingDone::Read(read(party, path).await.map(Arc::new)),
            AddingCall::Send { file, turns_on } => {
                let Some(party) = party else {
                    return not_sent(AddPluginError::Disconnected);
                };
                let mut told = Told::default();
                let on_step = |step| {
                    if let Some(done) = told.news(step) {
                        self.tell(done);
                    }
                };
                let result = party.add_plugin(&file, on_step).await;
                let turned_on = match result.is_ok() && turns_on {
                    true => Some(turn_on(&party, file.id.clone()).await),
                    false => None,
                };
                AddingDone::Added { result, turned_on }
            }
        }
    }
}

/// The file the user chooses. The dialog keeps its place for as long as it is
/// open, also when nobody waits for it any more.
async fn choose(ask: Option<ChooseFiles>, places: &Arc<Semaphore>) -> Option<PathBuf> {
    let place = Arc::clone(places).try_acquire_owned().ok()?;
    let ask = ask?;
    let chosen = tokio::task::spawn_blocking(move || {
        let _place = place;
        ask(&FileRequest::Plugin, &|| {})
    });
    chosen.await.ok()?.ok()?.into_iter().next()
}

/// Reads the file, and how the party knows the plugin, in the language the
/// window is in.
async fn read(
    party: Option<SessionHandle>,
    path: PathBuf,
) -> Result<parties_core::PluginFile, PluginFileError> {
    let gone = PluginFileError::List(RequestError::NoSuchSession);
    let language = tag(parties_l10n::language());
    party.ok_or(gone)?.read_plugin(path, language).await
}

async fn turn_on(party: &SessionHandle, plugin_id: String) -> Result<(), RequestError> {
    let enabled = true;
    let enable = v2::EnablePlugin { plugin_id, enabled };
    party.request(enable).await.map(|_| ())
}

/// What the window was told of the sending last.
#[derive(Default)]
struct Told(Option<AddingDone>);

impl Told {
    /// What there is to tell of a step: a percent once, and that the party has
    /// the whole file once.
    fn news(&mut self, step: AddStep) -> Option<AddingDone> {
        let done = match step {
            AddStep::Sending { sent, of } => {
                let percent = u128::from(sent) * 100 / u128::from(of.max(1));
                AddingDone::Sent(u8::try_from(percent).unwrap_or(100).min(100))
            }
            AddStep::Checking | AddStep::Approving => AddingDone::Arrived,
        };
        let is_news = self.0.as_ref() != Some(&done);
        is_news.then(|| self.0.insert(done).clone())
    }
}

const fn not_sent(error: AddPluginError) -> AddingDone {
    AddingDone::Added {
        result: Err(error),
        turned_on: None,
    }
}

/// What a call that panicked comes to.
fn broken(call: &AddingCall) -> AddingDone {
    match call {
        AddingCall::Choose => AddingDone::Chosen(None),
        AddingCall::Read(_) => AddingDone::Read(Err(PluginFileError::Io(ErrorKind::Other))),
        AddingCall::Send { .. } => {
            not_sent(AddPluginError::Failed(TransferError::Io(ErrorKind::Other)))
        }
    }
}

impl Shared {
    /// Runs a step of a plugin that is added from a file, in a task of its own:
    /// until it has an answer, and no longer than the window waits for it.
    pub(super) fn add_plugin(
        self: &Arc<Self>,
        model: &ShellModel,
        engine: &Engine,
        session: SessionKey,
        number: AddNumber,
        call: AddingCall,
    ) {
        let party = Self::handle(engine, session);
        let step = Arc::new(Step {
            shared: Arc::clone(self),
            model: model.clone(),
            session,
            number,
        });
        let ends = Ends {
            number,
            wanted: self.adding.wanted.subscribe(),
            stopped: self.stopped(),
        };
        tokio::spawn(async move {
            let failed = broken(&call);
            let working = Arc::clone(&step);
            let work = async move { working.run(party, call).await };
            if let Some(done) = ends.first(work, failed).await {
                step.tell(done);
            }
        });
    }
}

/// When a step is over without an answer.
struct Ends {
    number: AddNumber,
    wanted: watch::Receiver<Vec<AddNumber>>,
    stopped: watch::Receiver<bool>,
}

impl Ends {
    /// The answer of `work`, or `failed` when it panicked. `None`: the window
    /// holds the number no longer, or the core stopped, and the work is over.
    async fn first(
        mut self,
        work: impl Future<Output = AddingDone> + Send + 'static,
        failed: AddingDone,
    ) -> Option<AddingDone> {
        // What is left of it ends with this.
        let mut working = JoinSet::new();
        working.spawn(work);
        let number = self.number;
        tokio::select! {
            biased;
            _ = self.wanted.wait_for(|numbers| !numbers.contains(&number)) => None,
            _ = self.stopped.wait_for(|stopped| *stopped) => None,
            done = working.join_next() => {
                Some(done.and_then(Result::ok).unwrap_or(failed))
            }
        }
    }
}

#[cfg(test)]
mod tests;
