//! The bridge to `VideoCodecs.java`, which has Android's `MediaCodecList`.

use std::time::Instant;

use jni::jni_str;
use parties_encdec::backends::media_codec::{MediaCodecDecoderFactory, MediaCodecEncoderFactory};

use crate::java::{Activity, JavaError, text_lines, with_java};
use crate::video_lists;

/// The decoders of this phone. None when Java does not answer: the streams
/// are decoded on the processor then.
pub fn decoders(activity: &Activity) -> MediaCodecDecoderFactory {
    let started = Instant::now();
    let told = with_java(|env| text_lines(env, activity.object(), jni_str!("videoDecoders")));
    let decoders = video_lists::decoders(&known(told));
    tracing::info!(took = ?started.elapsed(), ?decoders, "the phone was asked for its video decoders");
    MediaCodecDecoderFactory::new(decoders)
}

/// The encoders of this phone. None when Java does not answer: the camera is
/// encoded on the processor then.
pub fn encoders(activity: &Activity) -> MediaCodecEncoderFactory {
    let started = Instant::now();
    let told = with_java(|env| text_lines(env, activity.object(), jni_str!("videoEncoders")));
    let encoders = video_lists::encoders(&known(told));
    tracing::info!(took = ?started.elapsed(), ?encoders, "the phone was asked for its video encoders");
    MediaCodecEncoderFactory::new(encoders)
}

fn known(told: Result<Vec<String>, JavaError>) -> Vec<String> {
    told.unwrap_or_else(|error| {
        tracing::warn!(%error, "the video codecs of the phone are not known");
        Vec::new()
    })
}
