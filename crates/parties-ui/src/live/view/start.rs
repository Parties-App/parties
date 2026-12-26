//! What the window of a client that has just started begins with.

use super::ViewState;
use crate::live::LiveOptions;
use crate::live::source::{ClientData, IdentityData};
use crate::model::Licences;

impl ViewState {
    /// The window over what the client database holds, in a host that gives
    /// the core `options`.
    pub(in crate::live) fn at_start(client: &ClientData, options: &LiveOptions) -> Self {
        let name = &client.settings.account.display_name;
        let mut view = Self::new(client.identity.is_some(), name);
        // The identity is on record and its key is not in the keystore:
        // the data was copied from another computer, or the system's
        // credential is gone. Its recovery phrase brings it back.
        // A key that is not at hand is brought back before anything else:
        // by its phrase, its passkey or its hardware key.
        if let Some(step) = client.identity.as_ref().and_then(IdentityData::locked_step) {
            view.onboarding = Some(step);
        }
        view.licences = options.licences.is_some().then(Licences::default);
        view
    }
}
