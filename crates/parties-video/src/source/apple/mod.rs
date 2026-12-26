//! What macOS and iOS do alike: the cameras through AVFoundation, and the
//! pictures of the system in CoreVideo buffers.
//!
//! | Module | What it does |
//! |---|---|
//! | `camera` | The cameras: their list and their capture. What the two systems do differently is in `camera::macos` and `camera::ios` |
//! | `inbox` | Where the system leaves a picture for the capture thread |
//! | `picture` | A buffer of the system as a frame of the pipelines |
//! | `transfer` | The scaler and the preview reader of such buffers, and the change of their colours |
//! | `offered` | iOS: which cameras of a phone are offered, and which of their modes |
//! | `reasons` | iOS: why a camera cannot be used, or stopped |
//! | `upright` | iOS: how a picture is turned to stand upright |
//!
//! The last three and `inbox` call nothing of the system. They are built
//! for the tests of every platform too.

#[cfg(target_vendor = "apple")]
pub mod camera;
pub(super) mod inbox;
#[cfg(target_vendor = "apple")]
pub(super) mod picture;
#[cfg(target_vendor = "apple")]
pub mod transfer;

#[cfg(any(target_os = "ios", test))]
mod offered;
#[cfg(any(target_os = "ios", test))]
mod reasons;
#[cfg(any(target_os = "ios", test))]
mod upright;
