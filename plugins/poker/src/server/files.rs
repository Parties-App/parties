//! The files of the sessions: one for each activity, called after its number.

use std::io;

use parties_plugin::ActivityId;
use parties_plugin::server::{Activity, Party};

use super::{Dealer, Server};
use crate::session::Session;

const PREFIX: &str = "session-";

/// How long after the start of a run the files nobody needs are looked for. By
/// then the plugin has heard of every activity there is: 64 at most, and they
/// wait for it when it starts.
pub const CLEANED_AFTER_MS: u64 = 60_000;

pub fn name(activity: ActivityId) -> String {
    format!("{PREFIX}{activity}")
}

/// The session an activity goes on with, and what was wrong with its file. One
/// that cannot be read, or holds what no session can be, is lost: it begins
/// anew, and the next that is kept takes its place.
pub fn session<D: Dealer>(
    party: &Party<Server<D>>,
    activity: &Activity,
) -> (Session, parties_plugin::Result) {
    let new = || Session::new(party.now());
    if !activity.resumed {
        // A file of this name is of a server that had another database.
        return (new(), remove(party, activity.id));
    }
    match party.load::<Session>(&name(activity.id)) {
        Ok(None) => (new(), Ok(())),
        Ok(Some(session)) if session.is_sound() => (session, Ok(())),
        Ok(Some(_)) => {
            let fault = "the file of the session does not add up; it begins anew";
            (new(), Err(fault.into()))
        }
        Err(error) => {
            let fault = format!("the session begins anew: {error}");
            (new(), Err(fault.into()))
        }
    }
}

pub fn remove<D: Dealer>(party: &Party<Server<D>>, activity: ActivityId) -> parties_plugin::Result {
    remove_file(party, &name(activity))
}

/// Takes the files of activities that are no more, and what was half written.
pub fn clean_up<D: Dealer>(party: &Party<Server<D>>) -> parties_plugin::Result {
    let needed: Vec<String> = party.activities().map(|one| name(one.id)).collect();
    let mut done = Ok(());
    for entry in std::fs::read_dir(party.folder())? {
        let file = entry?.file_name();
        let Some(file) = file.to_str().filter(|file| file.starts_with(PREFIX)) else {
            continue;
        };
        if !needed.iter().any(|needed| needed == file) {
            done = remove_file(party, file).and(done);
        }
    }
    done
}

fn remove_file<D: Dealer>(party: &Party<Server<D>>, name: &str) -> parties_plugin::Result {
    match std::fs::remove_file(party.folder().join(name)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}
