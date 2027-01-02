//! Why a party did not do what it was asked.

use parties_core::RequestError;

use super::in_span;
use crate::l10n::sentences;
use crate::model::permission_copy::copy_of;
use crate::msg;

/// The sentence for a request that did not succeed: what a toast shows.
pub fn request_error_text(error: &RequestError) -> String {
    match error {
        RequestError::PermissionDenied { missing, rule, .. } => {
            let named = missing
                .iter()
                .find_map(|flag| copy_of(flag).map(|copy| (copy.label)()));
            match (named, rule) {
                (Some(label), _) => msg::error_permission(label),
                (None, Some(_)) => msg::error_rank().to_owned(),
                (None, None) => msg::error_not_allowed().to_owned(),
            }
        }
        RequestError::NotFound { .. } => msg::error_gone().to_owned(),
        RequestError::RateLimited { retry_after, .. } => {
            msg::error_rate_limited(&in_span(*retry_after))
        }
        RequestError::Invalid { .. }
        | RequestError::RefusedSetting { .. }
        | RequestError::RefusedPackage { .. } => msg::error_value().to_owned(),
        RequestError::Conflict { .. } | RequestError::PluginConflict { .. } => {
            msg::error_conflict().to_owned()
        }
        RequestError::LimitExceeded { .. } => msg::error_limit().to_owned(),
        RequestError::FailedPrecondition { .. } => msg::error_precondition().to_owned(),
        RequestError::Unsupported => msg::error_unsupported().to_owned(),
        RequestError::Internal { .. } => msg::error_internal().to_owned(),
        RequestError::UnknownStatus { .. } | RequestError::MalformedResponse => {
            msg::error_unreadable_answer().to_owned()
        }
        RequestError::NotConnected | RequestError::NoSuchSession => {
            msg::error_not_connected().to_owned()
        }
        RequestError::Disconnected => msg::error_connection_lost().to_owned(),
        RequestError::TimedOut => msg::error_timed_out().to_owned(),
        RequestError::Busy => msg::error_busy().to_owned(),
        RequestError::TooLarge => msg::error_too_long().to_owned(),
        RequestError::BadRequest => msg::error_too_much_asked().to_owned(),
        RequestError::Aborted { .. } => msg::error_aborted().to_owned(),
    }
}

/// What the window says when a party refuses to make a join code because
/// its host configured no public address: a join code holds the address,
/// so a party that was not told its own makes none.
pub fn no_join_codes() -> &'static str {
    msg::error_no_join_codes()
}

/// What failed, and why: "Could not create the channel. You are not
/// allowed to do that." `failed` is the first of the two sentences.
pub fn refused(failed: &str, error: &RequestError) -> String {
    sentences(failed, &request_error_text(error))
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use parties_perm::Permissions;

    use super::*;

    #[test]
    fn a_missing_permission_is_named_and_the_server_text_is_not_shown() {
        let error = RequestError::PermissionDenied {
            missing: Permissions::KICK_MEMBERS,
            rule: None,
            message: "<script>".to_owned(),
        };
        let text = refused(&msg::failed_kick("Maks"), &error);
        assert!(text.starts_with("Could not kick Maks. You need the permission"));
        assert!(!text.contains("script"));

        let ranked = RequestError::PermissionDenied {
            missing: Permissions::EMPTY,
            rule: Some(parties_perm::Rule::H5),
            message: String::new(),
        };
        assert_eq!(
            request_error_text(&ranked),
            "Your roles do not rank high enough for that."
        );
    }

    #[test]
    fn a_rate_limit_says_when_to_try_again() {
        let error = RequestError::RateLimited {
            retry_after: Duration::from_millis(1500),
            class: parties_proto::limits::RateClass::Admin,
        };
        assert_eq!(
            request_error_text(&error),
            "Too many requests. Try again in 2 s."
        );
    }
}
