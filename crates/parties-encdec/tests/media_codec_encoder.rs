//! The MediaCodec encoder on Android. What it makes of moving pictures is
//! decoded with OpenH264 and compared with them.
//!
//! Built with cargo for the emulator or a phone, pushed to `/data/local/tmp`
//! and run there with `--ignored --nocapture`. Which encoders are tried is
//! said by `H264_ENCODER` and `H265_ENCODER`; without one it is the encoder
//! the system prefers for the codec, which in the emulator is one on the
//! processor. `COLOR_FORMAT` is the number of the layout it is given pictures
//! in, NV12 without it.

#![cfg(all(
    target_os = "android",
    feature = "software-h264",
    feature = "software-av1"
))]

#[expect(
    dead_code,
    reason = "the streams are made for the tests of the decoder too"
)]
mod streams;

use std::thread::sleep;
use std::time::{Duration, Instant};

use ndk::media::media_codec::MediaCodec;
use parties_encdec::backends::media_codec::picture_layout::color;
use parties_encdec::backends::media_codec::{HardwareEncoder, MediaCodecEncoderFactory, mime_type};
use parties_encdec::bitstream::annexb::parameter_sets;
use parties_encdec::{
    Codec, EncodedFrame, EncoderConfig, EncoderFactory, GpuFrame, I420Frame, Surface, VideoEncoder,
};
use streams::{picture, software};

/// The distance of two pictures of a camera.
const PICTURE: Duration = Duration::from_millis(33);

/// The most the luma of a decoded picture may be off, on the average.
const MOST_OFF: f64 = 8.0;

fn encoder(codec: Codec, width: u32, height: u32) -> Option<Box<dyn VideoEncoder>> {
    let variable = match codec {
        Codec::H265 => "H265_ENCODER",
        _ => "H264_ENCODER",
    };
    let name = std::env::var(variable).ok().or_else(|| {
        let preferred = MediaCodec::from_encoder_type(mime_type(codec))?;
        preferred.name().ok()
    });
    let Some(name) = name else {
        println!("this system does not encode {codec}: not tested");
        return None;
    };
    let color_format = std::env::var("COLOR_FORMAT")
        .ok()
        .and_then(|number| number.parse().ok())
        .unwrap_or(color::SEMI_PLANAR);
    println!("{codec}: {name}, layout {color_format}");
    let factory = MediaCodecEncoderFactory::new(vec![HardwareEncoder {
        codec,
        name,
        color_formats: vec![color_format],
        constant_bitrate: true,
    }]);
    let config = EncoderConfig {
        fps: 30,
        bitrate: 2_000_000,
        ..EncoderConfig::new(width, height)
    };
    Some(factory.create(&config, codec).expect("the encoder is made"))
}

/// Encodes pictures with the numbers `numbers` at the pace of a camera, and
/// takes what comes, late units too. The picture `keyframe` is asked to be
/// one.
fn encode(
    encoder: &mut dyn VideoEncoder,
    (width, height): (u32, u32),
    numbers: core::ops::Range<usize>,
    keyframe: Option<usize>,
) -> Vec<EncodedFrame> {
    let mut units = Vec::new();
    let mut longest = Duration::ZERO;
    for number in numbers {
        let source = picture(width, height, number);
        let frame = GpuFrame::from_i420(source, i64::try_from(number).expect("a few"));
        let started = Instant::now();
        units.extend(
            encoder
                .encode(&frame, keyframe == Some(number))
                .expect("it encodes"),
        );
        longest = longest.max(started.elapsed());
        sleep(PICTURE);
        units.extend(core::iter::from_fn(|| encoder.take_finished()));
    }
    println!("the longest call took {longest:?}");
    units
}

/// How far the luma of two pictures is apart on the average.
fn apart(a: &I420Frame, b: &I420Frame) -> f64 {
    let sum: u64 = a
        .y()
        .iter()
        .zip(b.y())
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum();
    sum as f64 / a.y().len() as f64
}

/// What every stream has to be.
fn check(units: &[EncodedFrame], codec: Codec) {
    assert!(units[0].keyframe, "the first is a keyframe");
    assert!(units.is_sorted_by(|a, b| a.timestamp < b.timestamp));
    for unit in units.iter().filter(|unit| unit.keyframe) {
        assert!(
            parameter_sets(codec, &unit.data).is_some(),
            "without its sets"
        );
    }
}

#[test]
#[ignore = "needs an encoder of Android"]
fn h264_is_what_went_in_and_has_keyframes_when_asked() {
    for size in [(1280, 720), (720, 1280), (404, 720)] {
        println!("{}x{}", size.0, size.1);
        let Some(mut encoder) = encoder(Codec::H264, size.0, size.1) else {
            return;
        };
        let units = encode(encoder.as_mut(), size, 0..60, Some(30));
        check(&units, Codec::H264);
        assert!(units.len() >= 55, "{} units of 60 pictures", units.len());
        let keyframes: Vec<_> = units
            .iter()
            .filter(|unit| unit.keyframe)
            .map(|unit| unit.timestamp)
            .collect();
        println!("keyframes at {keyframes:?}");
        assert_eq!(keyframes.len(), 2, "one at the start and the one asked for");
        assert!((30..36).contains(&keyframes[1]));
        let mut decoder = software(Codec::H264);
        for unit in &units {
            let shown = decoder
                .decode(unit)
                .expect("it decodes")
                .expect("a picture a unit");
            let Surface::I420(shown) = &shown.surface else {
                panic!("OpenH264 gives I420");
            };
            let number = usize::try_from(unit.timestamp).expect("a number");
            let off = apart(shown, &picture(size.0, size.1, number));
            assert!(off < MOST_OFF, "picture {number} is off by {off}");
        }
    }
}

#[test]
#[ignore = "needs an encoder of Android"]
fn h265_has_its_parameter_sets() {
    let size = (1280, 720);
    let Some(mut encoder) = encoder(Codec::H265, size.0, size.1) else {
        return;
    };
    let units = encode(encoder.as_mut(), size, 0..30, Some(15));
    check(&units, Codec::H265);
    assert_eq!(units.iter().filter(|unit| unit.keyframe).count(), 2);
}

/// The rate follows while the encoder runs, without a new one.
#[test]
#[ignore = "needs an encoder of Android"]
fn a_lower_bitrate_makes_smaller_units() {
    let size = (1280, 720);
    let Some(mut encoder) = encoder(Codec::H264, size.0, size.1) else {
        return;
    };
    let bytes = |units: &[EncodedFrame]| -> usize {
        // Without the keyframe at the start.
        units.iter().skip(10).map(|unit| unit.data.len()).sum()
    };
    let before = bytes(&encode(encoder.as_mut(), size, 0..90, None));
    encoder.set_bitrate(300_000);
    let after = bytes(&encode(encoder.as_mut(), size, 90..180, None));
    println!("{before} bytes, then {after}");
    assert!(after * 2 < before);
}
