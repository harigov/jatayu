package app.jatayu.phone

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.os.IBinder
import android.os.PowerManager
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat

/**
 * Keeps the app going while it talks, reads aloud or listens with the screen
 * off: a foreground service that holds no logic of its own.
 *
 * Without one, Android takes the microphone from an app that is not in front
 * and may freeze its process, which ends a conversation, a reading or a
 * dictation when the phone locks. While it runs there is a quiet ongoing
 * notification saying what is going on ("Talking to Jatayu", "Reading aloud",
 * "Listening to you"), which opens the app when tapped, and a partial wake
 * lock, so the connection to the computer and the audio carry on.
 *
 * The app shell tells it what it is doing through the plugin's `audioHold`
 * ([update]): `microphone` when the app is hearing the person, `speaker` when
 * it is playing, each call replacing the last, neither to end it. It starts
 * with only the types that are needed -- `microphone` (and only when the
 * microphone permission is granted, which Android demands of the type),
 * `mediaPlayback` -- and moves between them as the shell's call changes.
 *
 * Android may refuse to let it into the foreground (a start from the
 * background, a missing permission). Then it stops itself and the app carries
 * on as it would have, which is until the screen locks: it never crashes the
 * app for it. It is never restarted by the system ([START_NOT_STICKY]): a
 * conversation does not survive its process, so there is nothing to bring
 * back.
 */
class AudioService : Service() {
  private var wake: PowerManager.WakeLock? = null

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    val microphone = intent?.getBooleanExtra(MICROPHONE, false) == true
    val speaker = intent?.getBooleanExtra(SPEAKER, false) == true
    if (!microphone && !speaker) {
      end()
      return START_NOT_STICKY
    }
    channel()
    if (!goForeground(microphone, speaker)) {
      end()
      return START_NOT_STICKY
    }
    hold()
    return START_NOT_STICKY
  }

  override fun onDestroy() {
    running = false
    release()
    super.onDestroy()
  }

  /** Let go of everything and stop. */
  private fun end() {
    running = false
    release()
    ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
    stopSelf()
  }

  // ----- Wake lock -----------------------------------------------------------

  /** Held for as long as sound goes on, and no longer than [WAKE_MS] whatever happens. */
  private fun hold() {
    try {
      val lock = wake ?: (getSystemService(Context.POWER_SERVICE) as PowerManager)
        .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "jatayu:audio")
        .also {
          it.setReferenceCounted(false)
          wake = it
        }
      // Asked again with each call: the timeout starts over.
      lock.acquire(WAKE_MS)
    } catch (e: RuntimeException) {
      Log.w(TAG, "audio: could not hold the wake lock", e)
    }
  }

  private fun release() {
    try {
      wake?.takeIf { it.isHeld }?.release()
    } catch (e: RuntimeException) {
      // Already released by its timeout.
    }
    wake = null
  }

  // ----- Notification --------------------------------------------------------

  private fun channel() {
    val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    val quiet = NotificationChannel(
      CHANNEL,
      getString(R.string.jatayu_phone_audio_channel),
      NotificationManager.IMPORTANCE_LOW,
    ).apply {
      description = getString(R.string.jatayu_phone_audio_channel_about)
      setShowBadge(false)
    }
    manager.createNotificationChannel(quiet)
  }

  private fun ongoing(microphone: Boolean, speaker: Boolean): Notification {
    val launch = packageManager.getLaunchIntentForPackage(packageName)?.let {
      PendingIntent.getActivity(this, 0, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }
    val title = when {
      microphone && speaker -> R.string.jatayu_phone_audio_talking
      microphone -> R.string.jatayu_phone_audio_listening
      else -> R.string.jatayu_phone_audio_reading
    }
    return NotificationCompat.Builder(this, CHANNEL)
      .setSmallIcon(R.drawable.jatayu_phone_notice)
      .setContentTitle(getString(title))
      .setContentText(getString(R.string.jatayu_phone_audio_tap))
      .setOngoing(true)
      .setOnlyAlertOnce(true)
      .setShowWhen(false)
      .setCategory(NotificationCompat.CATEGORY_SERVICE)
      .setPriority(NotificationCompat.PRIORITY_LOW)
      .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
      .apply { if (launch != null) setContentIntent(launch) }
      .build()
  }

  /**
   * Into the foreground with the types that are needed. Tried with every one
   * first, then with the speaker's alone when the microphone's was refused (a
   * start from the background may not take the microphone), so a reading
   * still goes on. False when Android would not have it at all:
   * `ForegroundServiceStartNotAllowedException` is an `IllegalStateException`,
   * a missing permission a `SecurityException`.
   */
  private fun goForeground(microphone: Boolean, speaker: Boolean): Boolean {
    val allowed = microphone && ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) ==
      PackageManager.PERMISSION_GRANTED
    val tries = mutableListOf<Pair<Int, Boolean>>()
    val playback = ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
    val capture = ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
    if (allowed) tries += (capture or (if (speaker) playback else 0)) to true
    if (speaker) tries += playback to false
    for ((type, heard) in tries) {
      try {
        ServiceCompat.startForeground(this, ONGOING_ID, ongoing(heard, speaker), type)
        return true
      } catch (e: IllegalStateException) {
        Log.w(TAG, "audio: Android would not let it run in the foreground now", e)
      } catch (e: SecurityException) {
        Log.w(TAG, "audio: Android would not let it run in the foreground", e)
      }
    }
    return false
  }

  companion object {
    private const val TAG = "Jatayu"
    private const val CHANNEL = "jatayu.phone.audio"
    private const val ONGOING_ID = 7403
    private const val MICROPHONE = "microphone"
    private const val SPEAKER = "speaker"

    /** A reading or a conversation that runs on and on is not left holding the phone awake for ever. */
    private const val WAKE_MS = 3 * 60 * 60 * 1000L

    /** The service is running (in this process). */
    @Volatile
    var running = false
      private set

    /**
     * Say what the app is doing with sound: start the service, change what
     * it holds, or end it when neither is wanted. False when Android refused
     * the start, which the app lives with.
     */
    fun update(context: Context, microphone: Boolean, speaker: Boolean): Boolean {
      val intent = Intent(context, AudioService::class.java)
        .putExtra(MICROPHONE, microphone)
        .putExtra(SPEAKER, speaker)
      if (!microphone && !speaker) {
        // Nothing to ask of a service that is not there; stopping it is all.
        if (running) context.stopService(intent)
        running = false
        return true
      }
      return try {
        // `startService`, not `startForegroundService`: the app is in front
        // when sound begins, or has this service already, so either is
        // allowed -- and the second crashes the app if the service is stopped
        // before it has gone into the foreground, which a conversation ended
        // as soon as it was begun would do.
        context.startService(intent)
        running = true
        true
      } catch (e: RuntimeException) {
        Log.w(TAG, "audio: Android would not start it now", e)
        false
      }
    }
  }
}
