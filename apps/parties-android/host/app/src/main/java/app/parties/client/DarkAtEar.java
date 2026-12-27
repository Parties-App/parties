package app.parties.client;

import android.content.Context;
import android.os.PowerManager;
import android.util.Log;

import androidx.annotation.Nullable;

/**
 * Has the system turn the screen off while the phone is at the ear, so that no cheek presses anything.
 *
 * <p>The library says when a voice room is heard there, through {@link MainActivity}. It counts only while the window is
 * on the screen: a hand over the sensor would take the picture of another application away otherwise. The system turns
 * the screen off without stopping the activity, so the window does not end this by it. Everything here is on the main
 * thread.
 */
final class DarkAtEar {
  private static final String LOG = "Parties";

  /** Null on a device without the sensor, which keeps its light. */
  private final @Nullable PowerManager.WakeLock lock;

  private boolean wanted;
  private boolean shown;

  DarkAtEar(Context context) {
    PowerManager power = context.getSystemService(PowerManager.class);
    if (power.isWakeLockLevelSupported(PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK)) {
      lock = power.newWakeLock(PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK, "Parties:ear");
      lock.setReferenceCounted(false);
    } else {
      lock = null;
      Log.i(LOG, "no sensor turns the screen off at the ear");
    }
  }

  /** Whether the user hears a voice room at the ear. */
  void want(boolean wanted) {
    this.wanted = wanted;
    follow();
  }

  /** Whether the window is on the screen. Android stops an activity before it destroys it, so nothing is held after it. */
  void show(boolean shown) {
    this.shown = shown;
    follow();
  }

  private void follow() {
    boolean holds = wanted && shown;
    if (lock == null || lock.isHeld() == holds) {
      return;
    }
    if (holds) {
      lock.acquire();
    } else {
      // A stream that opens or a room that ends would light the screen at the cheek. It stays dark until the phone is
      // taken away from there.
      lock.release(PowerManager.RELEASE_FLAG_WAIT_FOR_NO_PROXIMITY);
    }
  }
}
