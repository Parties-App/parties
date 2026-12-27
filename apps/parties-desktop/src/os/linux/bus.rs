//! Calls over D-Bus that hold nobody up: a thread of their own makes them,
//! and each has a limit. The shell calls from threads of a runtime and from
//! that of the window, where one cannot wait for a bus.

use std::time::Duration;

use zbus::DBusError as _;

use crate::services::ServiceError;

/// Runs `work` on this thread, in a runtime of its own. A connection made
/// there closes with it at the latest.
pub(super) fn wait_for<T>(work: impl Future<Output = T>) -> Result<T, ServiceError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map(|runtime| runtime.block_on(work))
        .map_err(ServiceError::failed)
}

/// Waits for `asking` for `limit` at most.
pub(super) async fn within<T>(
    limit: Duration,
    asking: impl Future<Output = zbus::Result<T>>,
) -> Result<T, ServiceError> {
    match tokio::time::timeout(limit, asking).await {
        Ok(answered) => answered.map_err(|error| reason(&error)),
        Err(_) => Err(ServiceError::failed(format_args!(
            "no answer in {} seconds",
            limit.as_secs_f32()
        ))),
    }
}

/// An error for the log. Of one a program of the desktop gave only the name:
/// its words may repeat what it was asked, a notification for one.
fn reason(error: &zbus::Error) -> ServiceError {
    match error {
        zbus::Error::MethodError(name, _, _) => ServiceError::failed(name),
        // The same with a name that D-Bus itself defines.
        zbus::Error::FDO(error) => ServiceError::failed(error.name()),
        other => ServiceError::failed(other),
    }
}
