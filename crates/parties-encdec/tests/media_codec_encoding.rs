//! What the MediaCodec encoder decides without a phone.

use parties_encdec::backends::media_codec::encoder_rules::{
    ASKED_AGAIN_AFTER, FIRST_UNIT_WAIT, KeyframeWish, LEAST_DISTANCE_US, MAX_PICTURES_INSIDE,
    NoParameterSets, PicturesInside, UNIT_WAIT, unit_to_send,
};
use parties_encdec::backends::media_codec::input_picture::InputPicture;
use parties_encdec::backends::media_codec::picture_layout::{OutputFormat, color};
use parties_encdec::backends::media_codec::{HardwareEncoder, first_encoder_of_each_codec};
use parties_encdec::{Codec, I420Frame};

fn encoder(codec: Codec, name: &str) -> HardwareEncoder {
    HardwareEncoder {
        codec,
        name: name.to_owned(),
        color_formats: vec![color::SEMI_PLANAR],
        constant_bitrate: true,
    }
}

#[test]
fn the_first_encoder_of_h264_and_of_h265_is_taken() {
    let taken = first_encoder_of_each_codec(vec![
        encoder(Codec::Av1, "av1"),
        encoder(Codec::H265, "hevc"),
        encoder(Codec::H264, ""),
        encoder(Codec::H264, "avc"),
        encoder(Codec::H264, "avc.second"),
    ]);
    let names: Vec<_> = taken.iter().map(|encoder| encoder.name.as_str()).collect();
    assert_eq!(names, ["hevc", "avc"]);
}

// ── The pictures inside ──────────────────────────────────────────────────

#[test]
fn a_unit_has_the_timestamp_of_its_picture() {
    let mut inside = PicturesInside::new();
    let first = inside.goes_in(0, 70).expect("room");
    let second = inside.goes_in(33_000, 80).expect("room");
    let third = inside.goes_in(66_000, 90).expect("room");
    assert_eq!(inside.came_out(first), Some(70));
    // The encoder left the second out, and is a little off with the third.
    assert!(second < third);
    assert_eq!(inside.came_out(third - 11), Some(90));
    assert_eq!(inside.came_out(third), None, "it had its unit");
    assert!(!inside.waits());
}

#[test]
fn times_grow_whatever_the_clock_says() {
    let mut inside = PicturesInside::new();
    let times: Vec<_> = [0, 0, -5, 40_000]
        .into_iter()
        .map(|now| inside.goes_in(now, 0).expect("room"))
        .collect();
    assert!(
        times
            .windows(2)
            .all(|pair| pair[1] - pair[0] >= LEAST_DISTANCE_US),
        "{times:?}"
    );
    assert_eq!(times[3], 40_000);
}

/// An encoder that keeps one picture back costs one wait, and none after it.
#[test]
fn an_encoder_that_keeps_a_picture_back_is_waited_for_once() {
    let mut inside = PicturesInside::new();
    assert_eq!(inside.longest_wait(), FIRST_UNIT_WAIT);
    let mut before = inside.goes_in(0, 0).expect("room");
    assert!(inside.waits());
    inside.waited_in_vain();
    assert_eq!(inside.longest_wait(), UNIT_WAIT);
    for number in 1..20_i64 {
        let time = inside.goes_in(number * 33_000, number).expect("room");
        assert_eq!(inside.came_out(before), Some(number - 1));
        assert!(!inside.waits(), "picture {number}");
        before = time;
    }
    // It was only late: it is empty when the next picture comes, and is waited
    // for again.
    assert_eq!(inside.came_out(before), Some(19));
    inside.goes_in(1_000_000, 20).expect("room");
    assert!(inside.waits());
}

#[test]
fn an_encoder_that_gives_nothing_has_stalled() {
    let mut inside = PicturesInside::new();
    for number in 0..MAX_PICTURES_INSIDE {
        let now = i64::try_from(number).expect("a few") * 33_000;
        assert!(inside.goes_in(now, 0).is_some());
    }
    assert_eq!(inside.goes_in(9_000_000, 0), None);
}

// ── Keyframes ────────────────────────────────────────────────────────────

#[test]
fn a_new_encoder_begins_with_a_keyframe_and_is_not_asked() {
    let mut wish = KeyframeWish::of_a_new_encoder();
    assert!(wish.is_open());
    assert!(!wish.asks(true));
    wish.came();
    assert!(!wish.is_open());
    assert!(!wish.asks(false));
}

/// Asked once for a wish, however often it is repeated while the keyframe is
/// on its way, and again when none comes.
#[test]
fn one_wish_is_one_request() {
    let mut wish = KeyframeWish::of_a_new_encoder();
    wish.came();
    assert!(wish.asks(true));
    for _ in 1..ASKED_AGAIN_AFTER {
        assert!(!wish.asks(true));
    }
    assert!(wish.asks(false), "it was forgotten");
    assert!(!wish.asks(true));
    wish.came();
    assert!(wish.asks(true), "a wish of its own");
}

// ── Units ────────────────────────────────────────────────────────────────

const SETS: &[u8] = &[0, 0, 0, 1, 0x67, 1, 2, 0, 0, 0, 1, 0x68, 3];
const IDR: &[u8] = &[0, 0, 0, 1, 0x65, 9, 9];
const DELTA: &[u8] = &[0, 0, 0, 1, 0x41, 7];
const FILLER: &[u8] = &[0, 0, 0, 1, 0x0C, 0xFF, 0xFF, 0x80];

#[test]
fn a_keyframe_has_its_parameter_sets_once() {
    let sent = |unit: &[u8]| unit_to_send(Codec::H264, unit, SETS, true);
    let whole = [SETS, IDR].concat();
    assert_eq!(
        sent(IDR),
        Ok(Some(whole.clone())),
        "the encoder left them out"
    );
    assert_eq!(sent(&whole), Ok(Some(whole)), "it did not");
    let nobody_can_start = unit_to_send(Codec::H264, IDR, &[], true);
    assert_eq!(nobody_can_start, Err(NoParameterSets));
    let delta = unit_to_send(Codec::H264, DELTA, SETS, false);
    assert_eq!(delta, Ok(Some(DELTA.to_vec())));
}

/// The encoder left the picture out: that is no failure, whatever it calls
/// the unit.
#[test]
fn a_unit_with_nothing_in_it_is_passed_over() {
    for keyframe in [false, true] {
        assert_eq!(unit_to_send(Codec::H264, &[], &[], keyframe), Ok(None));
        assert_eq!(unit_to_send(Codec::H265, &[], SETS, keyframe), Ok(None));
    }
}

#[test]
fn filler_is_not_sent() {
    let padded = [DELTA, FILLER].concat();
    let sent = unit_to_send(Codec::H264, &padded, SETS, false);
    assert_eq!(sent, Ok(Some(DELTA.to_vec())));
    assert_eq!(unit_to_send(Codec::H264, FILLER, SETS, false), Ok(None));
}

// ── The layout of a picture ──────────────────────────────────────────────

/// 4 x 2 pixels, or 3 x 1 of them.
fn picture(width: u32, height: u32) -> I420Frame {
    let y = [1, 2, 3, 4, 5, 6, 7, 8];
    I420Frame::from_planes(width, height, &y, 4, &[11, 12], &[21, 22], 2).expect("a picture")
}

fn laid_out(color_format: i32, stride: i32, slice_height: i32) -> InputPicture {
    let format = OutputFormat {
        color_format: Some(color_format),
        stride: Some(stride),
        slice_height: Some(slice_height),
        ..OutputFormat::default()
    };
    InputPicture::of(&format, (4, 2)).expect("a layout")
}

#[test]
fn pairs_are_written_with_the_padding_of_the_codec() {
    let mut out = vec![9; 3];
    let layout = laid_out(color::SEMI_PLANAR, 6, 3);
    layout.write(&picture(4, 2), &mut out);
    assert_eq!(out.len(), layout.len());
    assert_eq!(out[0..4], [1, 2, 3, 4]);
    assert_eq!(out[6..10], [5, 6, 7, 8]);
    assert_eq!(out[18..], [11, 21, 12, 22]);
}

#[test]
fn planes_are_written_after_each_other() {
    let mut out = Vec::new();
    laid_out(color::PLANAR, 4, 2).write(&picture(4, 2), &mut out);
    assert_eq!(out, [1, 2, 3, 4, 5, 6, 7, 8, 11, 12, 21, 22]);
}

#[test]
fn a_picture_with_odd_sides_goes_on_with_its_edge() {
    let mut out = Vec::new();
    laid_out(color::SEMI_PLANAR, 4, 2).write(&picture(3, 1), &mut out);
    assert_eq!(out, [1, 2, 3, 3, 1, 2, 3, 3, 11, 21, 12, 22]);
}

#[test]
fn a_layout_that_is_not_known_or_not_sane_is_refused() {
    let refused = |color_format, stride| {
        let format = OutputFormat {
            color_format,
            stride,
            ..OutputFormat::default()
        };
        InputPicture::of(&format, (4, 2)).is_err()
    };
    assert!(!refused(Some(color::SEMI_PLANAR), None));
    assert!(refused(None, None));
    assert!(refused(Some(color::FLEXIBLE), None));
    assert!(refused(Some(color::SEMI_PLANAR), Some(i32::MAX)));
}
