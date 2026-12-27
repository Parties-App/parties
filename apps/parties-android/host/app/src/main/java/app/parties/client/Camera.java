package app.parties.client;

import android.Manifest;
import android.content.Context;
import android.graphics.ImageFormat;
import android.hardware.camera2.CameraAccessException;
import android.hardware.camera2.CameraCaptureSession;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraDevice;
import android.hardware.camera2.CameraManager;
import android.hardware.camera2.CaptureRequest;
import android.hardware.camera2.params.OutputConfiguration;
import android.hardware.camera2.params.SessionConfiguration;
import android.hardware.camera2.params.StreamConfigurationMap;
import android.hardware.display.DisplayManager;
import android.media.Image;
import android.media.ImageReader;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.SystemClock;
import android.util.Range;
import android.util.Size;
import android.view.Display;

import androidx.annotation.NonNull;
import androidx.annotation.Nullable;

import java.nio.ByteBuffer;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.Executor;

/**
 * One run of a camera, from its opening to its end, and the list of the cameras.
 *
 * <p>The library makes one of these for each run and calls the methods by their names, from {@code
 * src/phone_cameras.rs}, on the one thread that wants the pictures. The rules are there; this does what it is told. The
 * newest picture replaces one that was not fetched.
 *
 * <p>No method of a {@link CameraDevice} is called while the lock of this object is held: the system calls back with a
 * lock of its own.
 */
final class Camera {
  /** The answers of {@link #next}. From {@link #REFUSED} on they are reasons why there will be no picture any more. */
  private static final int NOTHING = 0;
  private static final int PICTURE = 1;
  private static final int REFUSED = 2;
  private static final int NOT_ASKED_AGAIN = 3;
  private static final int IN_USE = 4;
  private static final int DISABLED = 5;
  private static final int GONE = 6;
  private static final int FAILED = 7;

  /** One that the library reads, the newest one, and one for the camera to write. */
  private static final int IMAGES = 3;

  /** What the library wants to be opened. */
  private static final class Wanted {
    final String id;
    final Size size;
    final Range<Integer> rate;

    Wanted(String id, Size size, Range<Integer> rate) {
      this.id = id;
      this.size = size;
      this.rate = rate;
    }
  }

  private final Context context;
  private final Permissions permissions;

  /** What is opened once the user lets us. Only the thread of the library uses it. */
  private @Nullable Wanted wanted;

  /** The picture the library reads. Only its thread uses it. */
  private @Nullable Image held;

  // All of these under the lock of this object.
  private int ended = NOTHING;
  private @Nullable CameraDevice device;
  private @Nullable ImageReader reader;
  private @Nullable HandlerThread thread;
  private @Nullable Image latest;

  Camera(Context context, Permissions permissions) {
    this.context = context;
    this.permissions = permissions;
  }

  /**
   * Five lines for each camera that gives pictures in colour: its id, which side of the phone it is on ({@code
   * CameraMetadata.LENS_FACING_*}), how far its sensor is turned in degrees, its sizes, each with the shortest time from
   * one picture to the next in nanoseconds ("1280x720x33333333", with commas between them), and its rates ("15-30"). One
   * that cannot be read is left out.
   */
  static String[] list(Context context) throws CameraAccessException {
    CameraManager manager = context.getSystemService(CameraManager.class);
    List<String> lines = new ArrayList<>();
    for (String id : manager.getCameraIdList()) {
      CameraCharacteristics about;
      try {
        about = manager.getCameraCharacteristics(id);
      } catch (CameraAccessException | IllegalArgumentException error) {
        // Unplugged since it was listed, or its maker lists what it does not describe.
        continue;
      }
      StreamConfigurationMap map = about.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP);
      Size[] sizes = map == null ? null : map.getOutputSizes(ImageFormat.YUV_420_888);
      Range<Integer>[] rates = about.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES);
      if (sizes == null || rates == null) {
        continue;
      }
      List<String> modes = new ArrayList<>();
      for (Size size : sizes) {
        long shortest = map.getOutputMinFrameDuration(ImageFormat.YUV_420_888, size);
        modes.add(size.getWidth() + "x" + size.getHeight() + "x" + shortest);
      }
      List<String> ranges = new ArrayList<>();
      for (Range<Integer> rate : rates) {
        ranges.add(rate.getLower() + "-" + rate.getUpper());
      }
      lines.add(id);
      lines.add(String.valueOf(about.get(CameraCharacteristics.LENS_FACING)));
      lines.add(String.valueOf(about.get(CameraCharacteristics.SENSOR_ORIENTATION)));
      lines.add(String.join(",", modes));
      lines.add(String.join(",", ranges));
    }
    return lines.toArray(new String[0]);
  }

  /** Opens it as soon as the user lets us, whom this asks. It does not wait: {@link #next} tells what came of it. */
  void open(String id, int width, int height, int slowest, int fastest) {
    wanted = new Wanted(id, new Size(width, height), new Range<>(slowest, fastest));
    if (!permissions.isGranted(Manifest.permission.CAMERA)) {
      permissions.wantAgain(Manifest.permission.CAMERA);
    }
  }

  /** Whether there is a picture, for which it waits so long, or why there will be none. {@link #done} lets go of it. */
  int next(int milliseconds) throws InterruptedException {
    long until = SystemClock.uptimeMillis() + milliseconds;
    if (wanted != null) {
      if (permissions.isGranted(Manifest.permission.CAMERA)) {
        Wanted now = wanted;
        wanted = null;
        begin(now);
      } else if (permissions.isAnswered(Manifest.permission.CAMERA)) {
        return permissions.isRefusedForGood(Manifest.permission.CAMERA) ? NOT_ASKED_AGAIN : REFUSED;
      }
    }
    synchronized (this) {
      while (latest == null && ended == NOTHING) {
        long left = until - SystemClock.uptimeMillis();
        if (left <= 0) {
          return NOTHING;
        }
        wait(left);
      }
      if (ended != NOTHING) {
        return ended;
      }
      held = latest;
      latest = null;
      return PICTURE;
    }
  }

  /**
   * Of the picture: its width and height, how many bytes the rows of its first plane and of the two others are apart, how
   * many bytes two values in a row of those are apart, and how often the display is turned by a quarter.
   */
  int[] shape() {
    Image.Plane[] planes = held.getPlanes();
    Display display = context.getSystemService(DisplayManager.class).getDisplay(Display.DEFAULT_DISPLAY);
    return new int[] {
      held.getWidth(),
      held.getHeight(),
      planes[0].getRowStride(),
      planes[1].getRowStride(),
      planes[1].getPixelStride(),
      display.getRotation(),
    };
  }

  /** A plane of the picture: Y, U or V. It is the memory of the camera until {@link #done}. */
  ByteBuffer plane(int index) {
    return held.getPlanes()[index].getBuffer();
  }

  /** The library has read the picture. */
  void done() {
    if (held != null) {
      held.close();
      held = null;
    }
  }

  /** Ends it at whatever point it is, and lets go of the camera at once. */
  void close() {
    wanted = null;
    permissions.forget(Manifest.permission.CAMERA);
    end(GONE);
    done();
    ImageReader last;
    synchronized (this) {
      last = reader;
      reader = null;
    }
    // Not in `end`, which another thread may call while the library reads a picture: this takes its memory away.
    if (last != null) {
      last.close();
    }
  }

  private void begin(Wanted wanted) {
    HandlerThread own = new HandlerThread("camera");
    own.start();
    Handler handler = new Handler(own.getLooper());
    // What the system says when the thread is over: that a camera is open after all, which must be closed again.
    Executor executor = command -> {
      if (!handler.post(command)) {
        command.run();
      }
    };
    ImageReader pictures = ImageReader.newInstance(
        wanted.size.getWidth(), wanted.size.getHeight(), ImageFormat.YUV_420_888, IMAGES);
    pictures.setOnImageAvailableListener(this::arrived, handler);
    synchronized (this) {
      thread = own;
      reader = pictures;
    }
    CameraManager manager = context.getSystemService(CameraManager.class);
    try {
      manager.openCamera(wanted.id, executor, new Opening(pictures, wanted.rate, executor));
    } catch (CameraAccessException error) {
      end(reasonOf(error));
    } catch (SecurityException error) {
      // The user took the permission back this very moment.
      end(REFUSED);
    } catch (IllegalArgumentException error) {
      // An external one that was unplugged.
      end(GONE);
    }
  }

  /** On the thread of the camera, where an exception nobody catches would end the whole application. */
  private void arrived(ImageReader from) {
    try {
      take(from);
    } catch (IllegalStateException | UnsupportedOperationException error) {
      // More pictures are out than there may be, or they are not of the format that was asked for.
      end(FAILED);
    }
  }

  private synchronized void take(ImageReader from) {
    if (ended != NOTHING) {
      return;
    }
    if (latest != null) {
      latest.close();
    }
    latest = from.acquireLatestImage();
    notifyAll();
  }

  /** Ends it for this reason, on any thread. The first one counts. */
  private void end(int reason) {
    CameraDevice camera;
    synchronized (this) {
      if (ended != NOTHING) {
        return;
      }
      ended = reason;
      camera = device;
      device = null;
      if (latest != null) {
        latest.close();
        latest = null;
      }
      if (thread != null) {
        thread.quitSafely();
        thread = null;
      }
      notifyAll();
    }
    if (camera != null) {
      camera.close();
    }
  }

  private static int reasonOf(CameraAccessException error) {
    switch (error.getReason()) {
      case CameraAccessException.CAMERA_IN_USE:
      case CameraAccessException.MAX_CAMERAS_IN_USE:
        return IN_USE;
      case CameraAccessException.CAMERA_DISABLED:
        return DISABLED;
      case CameraAccessException.CAMERA_DISCONNECTED:
        return GONE;
      default:
        return FAILED;
    }
  }

  /** What a camera throws besides, whose text says nothing to a user. */
  private static int reasonOf(RuntimeException error) {
    // The user took the permission back this very moment.
    return error instanceof SecurityException ? REFUSED : FAILED;
  }

  private static int reasonOf(int error) {
    switch (error) {
      case CameraDevice.StateCallback.ERROR_CAMERA_IN_USE:
      case CameraDevice.StateCallback.ERROR_MAX_CAMERAS_IN_USE:
        return IN_USE;
      case CameraDevice.StateCallback.ERROR_CAMERA_DISABLED:
        return DISABLED;
      default:
        return FAILED;
    }
  }

  /** What becomes of the camera the system was asked for. */
  private final class Opening extends CameraDevice.StateCallback {
    private final ImageReader pictures;
    private final Range<Integer> rate;
    private final Executor executor;

    Opening(ImageReader pictures, Range<Integer> rate, Executor executor) {
      this.pictures = pictures;
      this.rate = rate;
      this.executor = executor;
    }

    @Override
    public void onOpened(@NonNull CameraDevice camera) {
      boolean late;
      synchronized (Camera.this) {
        late = ended != NOTHING;
        if (!late) {
          device = camera;
        }
      }
      if (late) {
        camera.close();
        return;
      }
      try {
        film(camera);
      } catch (CameraAccessException error) {
        end(reasonOf(error));
      } catch (IllegalStateException | IllegalArgumentException | SecurityException error) {
        // It was closed meanwhile, which has its reason already, or it does not take what it listed itself.
        end(reasonOf(error));
      }
    }

    @Override
    public void onDisconnected(@NonNull CameraDevice camera) {
      end(GONE);
      camera.close();
    }

    @Override
    public void onError(@NonNull CameraDevice camera, int error) {
      end(reasonOf(error));
      camera.close();
    }

    private void film(CameraDevice camera) throws CameraAccessException {
      CaptureRequest.Builder request = camera.createCaptureRequest(CameraDevice.TEMPLATE_RECORD);
      request.addTarget(pictures.getSurface());
      request.set(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, rate);
      camera.createCaptureSession(new SessionConfiguration(
          SessionConfiguration.SESSION_REGULAR,
          Collections.singletonList(new OutputConfiguration(pictures.getSurface())),
          executor,
          new Filming(request.build())));
    }
  }

  /** What becomes of the pictures the open camera was asked for. */
  private final class Filming extends CameraCaptureSession.StateCallback {
    private final CaptureRequest request;

    Filming(CaptureRequest request) {
      this.request = request;
    }

    @Override
    public void onConfigured(@NonNull CameraCaptureSession session) {
      try {
        session.setRepeatingRequest(request, null, null);
      } catch (CameraAccessException error) {
        end(reasonOf(error));
      } catch (IllegalStateException | IllegalArgumentException | SecurityException error) {
        end(reasonOf(error));
      }
    }

    @Override
    public void onConfigureFailed(@NonNull CameraCaptureSession session) {
      end(FAILED);
    }
  }
}
