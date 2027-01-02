//! The client part as a component.

use std::borrow::Cow;

use wit_component::ComponentEncoder;

use crate::Error;

/// How a component begins; a module has another version there.
const COMPONENT: &[u8] = b"\0asm\x0d\0\x01\0";

/// The compiler makes a module for `wasm32-unknown-unknown`, in which the SDK
/// put what its component imports and exports. What is a component already
/// stays as it is.
pub(crate) fn of_client(code: &[u8]) -> Result<Cow<'_, [u8]>, Error> {
    if code.starts_with(COMPONENT) {
        return Ok(Cow::Borrowed(code));
    }
    let encoder = ComponentEncoder::default().module(code);
    let made = encoder.and_then(|mut encoder| encoder.encode());
    made.map(Cow::Owned)
        .map_err(|error| Error::NoClient(format!("{error:#}")))
}
