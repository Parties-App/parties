//! Apple VideoToolbox on macOS and iOS: decoding of H.264, H.265 and AV1,
//! encoding of H.264 and H.265.
//!
//! # What is here
//!
//! - `decoder` (Apple systems): `VideoToolboxDecoder` and its factory. Its
//!   pictures stay in the CoreVideo buffers they were decoded into, for a
//!   renderer that draws those, or are copied into memory.
//! - `encoder` (Apple systems): `VideoToolboxEncoder` and its factory.
//! - The bitstream work is in [`crate::bitstream`]: parameter sets, Annex B to
//!   and from length-prefixed units, the `av1C` record.

#[cfg(target_vendor = "apple")]
mod decoder;
#[cfg(target_vendor = "apple")]
mod encoder;

#[cfg(target_vendor = "apple")]
pub use self::decoder::{
    CoreVideoBuffer, VideoToolboxDecoder, VideoToolboxDecoderFactory, hardware_decodes,
};
#[cfg(target_vendor = "apple")]
pub use self::encoder::{VideoToolboxEncoder, VideoToolboxEncoderFactory};
