package app.parties.client;

import android.Manifest;
import android.app.Activity;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.provider.MediaStore;
import android.util.Log;

import androidx.annotation.Nullable;
import androidx.core.content.FileProvider;

import java.io.File;

/**
 * A photo that the user takes of themselves with the camera application of the phone.
 *
 * <p>The library calls the methods by their names, from {@code src/phone_photos.rs}, on a thread that may block. The
 * rules are in {@code src/photos.rs}; this does what it is told. No name and no address is logged.
 */
final class Photo {
  /** The number of the request for {@link Activity#onActivityResult}; {@link Files} has another. */
  static final int REQUEST = 2;

  /** The answers of {@link #mayUseCamera}, which {@code src/java_numbers.rs} has too. */
  private static final int YES = 0;
  private static final int ASKED = 1;
  private static final int NO = 2;
  private static final int NOT_ASKED_AGAIN = 3;

  private static final String LOG = "Parties";
  private static final int NO_QUESTION = 0;

  /** What the camera application may do with the one file it is shown: some read what they wrote. */
  private static final int ACCESS = Intent.FLAG_GRANT_WRITE_URI_PERMISSION | Intent.FLAG_GRANT_READ_URI_PERMISSION;

  private final Activity activity;
  private final Permissions permissions;

  /**
   * The number the library knows the open question by, and the file that was shown. On the main thread. An activity the
   * system made anew has none: a photo that was taken after the process before it ended is nobody's.
   */
  private int open = NO_QUESTION;
  private @Nullable Uri shown;

  Photo(Activity activity, Permissions permissions) {
    this.activity = activity;
    this.permissions = permissions;
  }

  /** Whether the phone has a camera, on whichever side, and an application that takes a photo with it. */
  boolean canBeTaken() {
    PackageManager packages = activity.getPackageManager();
    return packages.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)
        && new Intent(MediaStore.ACTION_IMAGE_CAPTURE).resolveActivity(packages) != null;
  }

  /**
   * A permission counts once the window is in front: the user may give it in the settings of the phone, and an
   * application starts no other from behind. A question that is not open any more is a no: a camera that waited for the
   * answer too may have closed and taken it with it.
   */
  int mayUseCamera() {
    // Read first: the permission is there before its question is answered.
    boolean isOpen = permissions.isOpen(Manifest.permission.CAMERA);
    if (permissions.isGranted(Manifest.permission.CAMERA)) {
      return permissions.isInFront() ? YES : ASKED;
    }
    if (isOpen) {
      return ASKED;
    }
    return permissions.isRefusedForGood(Manifest.permission.CAMERA) ? NOT_ASKED_AGAIN : NO;
  }

  void askForCamera() {
    permissions.wantAgain(Manifest.permission.CAMERA);
  }

  void forgetQuestion() {
    permissions.forget(Manifest.permission.CAMERA);
  }

  /**
   * Has the user take a photo into this file, which only the application that takes it may write to, until it is done.
   * The answer goes to {@link Files#chosen}. Android refuses this to an application that names the camera among its
   * permissions and was not given it.
   */
  void take(int number, String path) {
    activity.runOnUiThread(() -> {
      try {
        Uri file = FileProvider.getUriForFile(activity, activity.getPackageName() + ".photos", new File(path));
        Intent camera = new Intent(MediaStore.ACTION_IMAGE_CAPTURE)
            .putExtra(MediaStore.EXTRA_OUTPUT, file)
            .addFlags(ACCESS);
        activity.startActivityForResult(camera, REQUEST);
        open = number;
        shown = file;
      } catch (RuntimeException refused) {
        // There is none any more, or it may not be started: the permission went meanwhile.
        Log.w(LOG, "no photo can be taken: " + refused.getClass().getSimpleName());
        Files.chosen(number, null);
      }
    });
  }

  /** On the main thread, from the activity. The user went back without a photo when there is no result. */
  void onAnswer(int result) {
    int number = open;
    open = NO_QUESTION;
    if (shown != null) {
      activity.revokeUriPermission(shown, ACCESS);
      shown = null;
    }
    if (number != NO_QUESTION) {
      Files.chosen(number, result == Activity.RESULT_OK ? new String[] {"taken"} : new String[0]);
    }
  }
}
