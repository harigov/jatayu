package app.jatayu.phone

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat

/**
 * Keeps the app's process going while the Rust half has work it cannot
 * drop when the app leaves the screen (an upload, a long sync): a
 * foreground service with a quiet "Jatayu is working on ..." notification
 * and no logic of its own. [Background.busy] starts and stops it.
 *
 * It ends itself after three hours at most, and when Android's own limit on
 * `dataSync` services (Android 15) runs out. It is never restarted by the
 * system ([START_NOT_STICKY]).
 */
class BusyService : Service() {
  private val handler = Handler(Looper.getMainLooper())
  private val giveUp = Runnable { stopSelf() }

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    val label = intent?.getStringExtra(LABEL) ?: "something"
    channel()
    try {
      ServiceCompat.startForeground(
        this,
        ONGOING_ID,
        ongoing(label),
        ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC,
      )
    } catch (e: IllegalStateException) {
      // ForegroundServiceStartNotAllowedException is one.
      Log.w(TAG, "busy: Android would not let it run in the foreground now", e)
      stopSelf()
      return START_NOT_STICKY
    } catch (e: SecurityException) {
      Log.w(TAG, "busy: Android would not let it run in the foreground", e)
      stopSelf()
      return START_NOT_STICKY
    }
    handler.removeCallbacks(giveUp)
    handler.postDelayed(giveUp, LIMIT_MS)
    return START_NOT_STICKY
  }

  /** Android 15's time limit on `dataSync` services is up. */
  override fun onTimeout(startId: Int, fgsType: Int) {
    stopSelf()
  }

  override fun onDestroy() {
    handler.removeCallbacks(giveUp)
    super.onDestroy()
  }

  private fun channel() {
    val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    val quiet = NotificationChannel(CHANNEL, "Working in the background", NotificationManager.IMPORTANCE_LOW)
      .apply {
        description = "Shown while Jatayu finishes work after you leave the app"
        setShowBadge(false)
      }
    manager.createNotificationChannel(quiet)
  }

  private fun ongoing(label: String): Notification {
    // Tapping it brings the app back.
    val launch = packageManager.getLaunchIntentForPackage(packageName)?.let {
      PendingIntent.getActivity(this, 0, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }
    return NotificationCompat.Builder(this, CHANNEL)
      .setSmallIcon(R.drawable.jatayu_phone_notice)
      .setContentTitle("Jatayu is working on $label")
      .setOngoing(true)
      .setOnlyAlertOnce(true)
      .setShowWhen(false)
      .setCategory(NotificationCompat.CATEGORY_SERVICE)
      .setPriority(NotificationCompat.PRIORITY_LOW)
      .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
      .apply { if (launch != null) setContentIntent(launch) }
      .build()
  }

  companion object {
    private const val TAG = "Jatayu"
    private const val CHANNEL = "jatayu.busy"
    private const val ONGOING_ID = 7405
    private const val LIMIT_MS = 3L * 60 * 60 * 1000

    /** The intent extra holding what the work is. */
    const val LABEL = "label"
  }
}
