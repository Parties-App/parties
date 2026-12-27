//! The computer stays awake during a call.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::System::Power::{
    PowerCreateRequest, PowerRequestDisplayRequired, PowerRequestSystemRequired, PowerSetRequest,
};
use windows_sys::Win32::System::SystemServices::POWER_REQUEST_CONTEXT_VERSION;
use windows_sys::Win32::System::Threading::{
    POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
};

use crate::services::ServiceError;

/// The computer stays awake for as long as this lives: closing the handle
/// takes the request back.
#[derive(Debug)]
pub struct StayAwake(#[expect(dead_code, reason = "held, not read")] OwnedHandle);

impl StayAwake {
    /// Asks for it; with `screen`, the screen stays on as well.
    ///
    /// # Errors
    ///
    /// What the system reports.
    pub fn ask(screen: bool) -> Result<Self, ServiceError> {
        let mut reason: Vec<u16> = "In a voice room\0".encode_utf16().collect();
        let context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: reason.as_mut_ptr(),
            },
        };
        // SAFETY: the context says that it holds one string, which is
        // zero-terminated and lives until the call has copied it.
        let request = unsafe { PowerCreateRequest(&raw const context) };
        if request.is_null() || request == INVALID_HANDLE_VALUE {
            return Err(ServiceError::failed(std::io::Error::last_os_error()));
        }
        // SAFETY: the handle is a new one of the system, valid, and owned
        // by nobody else.
        let request = unsafe { OwnedHandle::from_raw_handle(request) };
        let kinds = [
            Some(PowerRequestSystemRequired),
            screen.then_some(PowerRequestDisplayRequired),
        ];
        for kind in kinds.into_iter().flatten() {
            // SAFETY: the handle is that of a power request, and is open.
            if unsafe { PowerSetRequest(request.as_raw_handle(), kind) } == 0 {
                return Err(ServiceError::failed(std::io::Error::last_os_error()));
            }
        }
        Ok(Self(request))
    }
}
