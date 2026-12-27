package app.parties.client;

import android.Manifest;
import android.app.Activity;
import android.content.Context;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.os.Build;

import androidx.annotation.Nullable;

import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;

/**
 * The questions for permissions. Each is asked once in a run of the program, but for the camera, which is asked for each
 * time the user turns it on; and never two dialogs at once: the system answers a second request by itself, with nothing,
 * while the first is on the screen.
 */
final class Permissions {
  private static final int REQUEST = 1;

  /** What can be asked for, in the order it is asked. */
  private static final String[] QUESTIONS = {
    Manifest.permission.RECORD_AUDIO,
    Manifest.permission.POST_NOTIFICATIONS,
    Manifest.permission.CAMERA,
  };

  private enum Question {
    WANTED,
    ON_THE_SCREEN,
    /** On the screen, and nobody waits for the answer any more. */
    FORGOTTEN,
    ANSWERED,
    REFUSED_FOR_GOOD;

    boolean isOnTheScreen() {
      return this == ON_THE_SCREEN || this == FORGOTTEN;
    }
  }

  private final Activity activity;

  /** What was wanted in this run, and what came of it. Only the main thread goes on from {@code WANTED}. */
  private final Map<String, Question> questions = new ConcurrentHashMap<>();

  /** The questions of the last request that Android had a reason to explain: those it does put on the screen. */
  private final Set<String> explainable = new HashSet<>();

  /** The main thread writes it. */
  private volatile boolean inFront;

  Permissions(Activity activity) {
    this.activity = activity;
  }

  boolean isGranted(String permission) {
    return activity.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED;
  }

  /** Whether the window is before the user, and not even a question of the system over it. */
  boolean isInFront() {
    return inFront;
  }

  /** Whether the user is asked, or will be. Not when all who waited have forgotten it before it came to that. */
  boolean isOpen(String permission) {
    Question question = questions.get(permission);
    return question != null && !isAnswered(question);
  }

  /** Whether the user was asked in this run and has answered. */
  boolean isAnswered(String permission) {
    return isAnswered(questions.get(permission));
  }

  private static boolean isAnswered(@Nullable Question question) {
    return question == Question.ANSWERED || question == Question.REFUSED_FOR_GOOD;
  }

  /** Whether the user has refused, and the system puts the question on the screen no more: only its settings help. */
  boolean isRefusedForGood(String permission) {
    return questions.get(permission) == Question.REFUSED_FOR_GOOD;
  }

  /** Asks as soon as the window is in front and no other question is. On any thread, and as often as one likes. */
  void want(String... permissions) {
    activity.runOnUiThread(() -> {
      for (String permission : permissions) {
        questions.putIfAbsent(permission, Question.WANTED);
      }
      ask();
    });
  }

  /** As {@link #want}, also when the question was answered. What was answered before does not count any more. */
  void wantAgain(String permission) {
    questions.compute(permission, (key, before) ->
        before != null && before.isOnTheScreen() ? Question.ON_THE_SCREEN : Question.WANTED);
    activity.runOnUiThread(this::ask);
  }

  /**
   * Nobody waits for the answer any more. On any thread. A question that is on the screen stays there, and is not asked
   * again when it is taken away unanswered.
   */
  void forget(String permission) {
    questions.computeIfPresent(permission, (key, before) -> switch (before) {
      case WANTED -> null;
      case ON_THE_SCREEN -> Question.FORGOTTEN;
      default -> before;
    });
  }

  /** On the main thread, from the activity. */
  void setInFront(boolean inFront) {
    this.inFront = inFront;
    ask();
  }

  /** On the main thread, from the activity. No result at all means that the question was taken away unanswered. */
  void onAnswer(int request, int[] results) {
    if (request != REQUEST) {
      return;
    }
    for (String asked : QUESTIONS) {
      questions.computeIfPresent(asked, (permission, before) -> {
        if (!before.isOnTheScreen()) {
          return before;
        }
        if (results.length > 0) {
          return answered(permission);
        }
        return before == Question.FORGOTTEN ? null : Question.WANTED;
      });
    }
  }

  /**
   * What the answer means. Android does not say that it did not ask. It has a reason for an explanation between the first
   * refusal and the last one, and before the first as little as after the last. The two are told apart by whether there
   * was one, or a permission, before, in whatever run of the program. So a user who closes the first question unanswered
   * is asked again, and the last refusal is one like the first: only the question after it is not asked any more.
   */
  private Question answered(String permission) {
    SharedPreferences decided = activity.getPreferences(Context.MODE_PRIVATE);
    if (activity.shouldShowRequestPermissionRationale(permission) || isGranted(permission)) {
      decided.edit().putBoolean(permission, true).apply();
      return Question.ANSWERED;
    }
    if (explainable.contains(permission)) {
      return Question.ANSWERED;
    }
    return decided.getBoolean(permission, false) ? Question.REFUSED_FOR_GOOD : Question.ANSWERED;
  }

  private void ask() {
    if (!inFront || questions.values().stream().anyMatch(Question::isOnTheScreen)) {
      return;
    }
    List<String> open = new ArrayList<>();
    explainable.clear();
    for (String permission : QUESTIONS) {
      // In one step: another thread may forget it meanwhile.
      if (isAsked(permission) && !isGranted(permission)
          && questions.replace(permission, Question.WANTED, Question.ON_THE_SCREEN)) {
        open.add(permission);
        if (activity.shouldShowRequestPermissionRationale(permission)) {
          explainable.add(permission);
        }
      }
    }
    if (!open.isEmpty()) {
      activity.requestPermissions(open.toArray(new String[0]), REQUEST);
    }
  }

  /** Before Android 13 every application may show notifications. */
  private static boolean isAsked(String permission) {
    return !permission.equals(Manifest.permission.POST_NOTIFICATIONS)
        || Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU;
  }
}
