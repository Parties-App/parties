//! The card over the voice block that asks for the touch of a hardware key a
//! party lacks, and the same in the row of the key on the Keys page
//! (`docs/design/specs/hardware-key-touch.md`).

mod common;
#[path = "key_request/place.rs"]
mod place;
#[path = "key_request/presses.rs"]
mod presses;
#[path = "key_request/setting.rs"]
mod setting;
#[path = "key_request/way_in.rs"]
mod way_in;
