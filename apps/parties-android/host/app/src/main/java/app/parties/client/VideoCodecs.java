package app.parties.client;

import android.media.MediaCodecInfo;
import android.media.MediaCodecInfo.CodecCapabilities;
import android.media.MediaCodecInfo.EncoderCapabilities;
import android.media.MediaCodecList;

import java.util.ArrayList;
import java.util.List;
import java.util.function.Predicate;

/** The video codecs the phone has in hardware, which the library knows no other way to. */
final class VideoCodecs {
  private VideoCodecs() {}

  /**
   * Four lines for each decoder and each type it decodes, best first as the system lists them: the type, the name,
   * whether it has the feature "low-latency", and the numbers of its colour formats with commas between them.
   */
  static String[] decoders() {
    // The value of `FEATURE_LowLatency`, a constant since Android 11. An older system knows no such feature.
    return list(false, can -> can.isFeatureSupported("low-latency"));
  }

  /** The same for each encoder. Its third line is whether it can hold a constant bitrate. */
  static String[] encoders() {
    return list(true, can -> can.getEncoderCapabilities()
        .isBitrateModeSupported(EncoderCapabilities.BITRATE_MODE_CBR));
  }

  private static String[] list(boolean encoders, Predicate<CodecCapabilities> asked) {
    List<String> lines = new ArrayList<>();
    for (MediaCodecInfo info : new MediaCodecList(MediaCodecList.REGULAR_CODECS).getCodecInfos()) {
      // An alias is a second name of a codec that is listed as well.
      if (info.isEncoder() != encoders || info.isAlias() || !info.isHardwareAccelerated()) {
        continue;
      }
      for (String type : info.getSupportedTypes()) {
        if (type.startsWith("video/")) {
          CodecCapabilities can = info.getCapabilitiesForType(type);
          lines.add(type);
          lines.add(info.getName());
          lines.add(String.valueOf(asked.test(can)));
          lines.add(joined(can.colorFormats));
        }
      }
    }
    return lines.toArray(new String[0]);
  }

  private static String joined(int[] numbers) {
    StringBuilder text = new StringBuilder();
    for (int number : numbers) {
      text.append(text.length() == 0 ? "" : ",").append(number);
    }
    return text.toString();
  }
}
