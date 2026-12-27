//! The video codecs of the phone as `VideoCodecs.java` tells them. Nothing here
//! calls the system, so it is tested without a phone.

use parties_encdec::Codec;
use parties_encdec::backends::media_codec::{HardwareDecoder, HardwareEncoder, mime_type};

/// How many lines Java has for each codec: the type of the video, its name,
/// whether it can what is asked of its kind (`true`), and the numbers of its
/// colour formats with commas between them. A decoder is asked for the feature
/// `low-latency`, an encoder for a constant bitrate.
const LINES_PER_CODEC: usize = 4;

/// The most codecs of one list that are read. A phone lists a few for each
/// type.
const MAX_CODECS: usize = 64;

/// The most colour formats of one codec that are read. The decoders of the
/// emulator list six; the rest of what a phone lists would not be asked for.
const MAX_COLOR_FORMATS: usize = 64;

/// The end of the name of a codec for protected video
/// (`MediaCodec.createByCodecName`): it is listed beside the ordinary one,
/// and a decoder of it gives no picture that may be read.
const PROTECTED: &str = ".secure";

/// A codec as Java tells it.
struct Listed {
    codec: Codec,
    name: String,
    can: bool,
    color_formats: Vec<i32>,
}

/// The decoders in what `VideoCodecs.decoders` returns, in its order: those of
/// a codec the client knows whose pictures may be read.
#[must_use]
pub fn decoders(lines: &[String]) -> Vec<HardwareDecoder> {
    read(lines)
        .map(|listed| HardwareDecoder {
            codec: listed.codec,
            name: listed.name,
            color_formats: listed.color_formats,
            low_latency: listed.can,
        })
        .collect()
}

/// The encoders in what `VideoCodecs.encoders` returns, in its order: those of
/// a codec the client knows.
#[must_use]
pub fn encoders(lines: &[String]) -> Vec<HardwareEncoder> {
    read(lines)
        .map(|listed| HardwareEncoder {
            codec: listed.codec,
            name: listed.name,
            color_formats: listed.color_formats,
            constant_bitrate: listed.can,
        })
        .collect()
}

fn read(lines: &[String]) -> impl Iterator<Item = Listed> + '_ {
    lines
        .chunks_exact(LINES_PER_CODEC)
        .take(MAX_CODECS)
        .filter_map(|told| {
            let codec = codec_of(&told[0])?;
            let name = told[1].clone();
            (!name.ends_with(PROTECTED)).then(|| Listed {
                codec,
                name,
                can: told[2] == "true",
                color_formats: color_formats(&told[3]),
            })
        })
}

/// The codec Android calls `mime`. Types are compared without their case.
fn codec_of(mime: &str) -> Option<Codec> {
    Codec::ALL
        .into_iter()
        .find(|&codec| mime_type(codec).eq_ignore_ascii_case(mime))
}

fn color_formats(numbers: &str) -> Vec<i32> {
    numbers
        .split(',')
        .take(MAX_COLOR_FORMATS)
        .filter_map(|number| number.parse().ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &[&str]) -> Vec<String> {
        text.iter().map(|&line| line.to_owned()).collect()
    }

    /// What the emulator with Android 16 answers.
    #[test]
    fn decoders_are_read_in_their_order() {
        let read = decoders(&lines(&[
            "video/hevc",
            "c2.goldfish.hevc.decoder",
            "false",
            "2130708361,2135033992,19,21,20,39",
            "video/av01",
            "c2.vendor.av1.decoder",
            "true",
            "21",
        ]));
        assert_eq!(
            read,
            [
                HardwareDecoder {
                    codec: Codec::H265,
                    name: "c2.goldfish.hevc.decoder".to_owned(),
                    color_formats: vec![0x7F00_0789, 0x7F42_0888, 19, 21, 20, 39],
                    low_latency: false,
                },
                HardwareDecoder {
                    codec: Codec::Av1,
                    name: "c2.vendor.av1.decoder".to_owned(),
                    color_formats: vec![21],
                    low_latency: true,
                },
            ]
        );
    }

    /// What a phone may answer; none was asked.
    #[test]
    fn encoders_say_whether_they_hold_a_bitrate() {
        let read = encoders(&lines(&[
            "video/avc",
            "c2.vendor.avc.encoder",
            "true",
            "2130708361,2135033992,21",
            "video/hevc",
            "c2.vendor.hevc.encoder",
            "false",
            "19",
        ]));
        let told: Vec<_> = read
            .iter()
            .map(|encoder| (encoder.codec, encoder.constant_bitrate))
            .collect();
        assert_eq!(told, [(Codec::H264, true), (Codec::H265, false)]);
        assert_eq!(read[0].name, "c2.vendor.avc.encoder");
        assert_eq!(read[1].color_formats, [19]);
    }

    #[test]
    fn protected_and_unknown_decoders_are_left_out() {
        let read = decoders(&lines(&[
            "video/avc",
            "c2.vendor.avc.decoder.secure",
            "false",
            "21",
            "video/x-vnd.on2.vp9",
            "c2.vendor.vp9.decoder",
            "false",
            "21",
            "VIDEO/AVC",
            "c2.vendor.avc.decoder",
            "false",
            "21",
        ]));
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].name, "c2.vendor.avc.decoder");
    }

    #[test]
    fn what_cannot_be_read_is_left_out() {
        assert_eq!(decoders(&[]), []);
        let odd = decoders(&lines(&[
            "video/avc",
            "first",
            "yes",
            "x,,99999999999,21,",
            "video/avc",
            "cut",
        ]));
        assert_eq!(odd.len(), 1);
        assert_eq!(odd[0].color_formats, [21]);
        assert!(!odd[0].low_latency);
    }

    #[test]
    fn a_list_without_an_end_is_cut() {
        let numbers = "21,".repeat(500);
        let many = lines(&["video/avc", "a", "false", &numbers].repeat(500));
        let read = decoders(&many);
        assert_eq!(read.len(), MAX_CODECS);
        assert_eq!(read[0].color_formats.len(), MAX_COLOR_FORMATS);
    }
}
