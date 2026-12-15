package app.jatayu.phone

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.IBinder
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat

/**
 * Keeps the app's process running while the person signs in to a provider in
 * the browser: a foreground service with a quiet "Finishing sign-in..."
 * notification and no logic of its own.
 *
 * Without one Android freezes an app that is not in front within seconds,
 * and the code the provider sends back to the app's own 127.0.0.1 would
 * arrive at a process that is not listening. The shell ends it (through
 * [AuthSession.close]) as soon as the code is in, the sign-in is cancelled or
 * ten minutes have passed; the `dataSync` type is the one that fits a wait of
 * that length (`shortService` ends after about three minutes).
 *
 * Android may refuse to let it into the foreground. Then it stops itself and
 * the sign-in goes on as it can: the person may come back to the app, and the
 * loopback is still there if the process was not frozen. It is never
 * restarted by the system ([START_NOT_STICKY]).
 */
class SignInService : Service() {
  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    channel()
    try {
      ServiceCompat.startForeground(
        this,
        ONGOING_ID,
        ongoing(),
        ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC,
      )
    } catch (e: IllegalStateException) {
      // ForegroundServiceStartNotAllowedException is one.
      Log.w(TAG, "sign-in: Android would not let it run in the foreground now", e)
      stopSelf()
    } catch (e: SecurityException) {
      Log.w(TAG, "sign-in: Android would not let it run in the foreground", e)
      stopSelf()
    }
    return START_NOT_STICKY
  }

  private fun channel() {
    val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    val quiet = NotificationChannel(
      CHANNEL,
      getString(R.string.jatayu_phone_signin_channel),
      NotificationManager.IMPORTANCE_LOW,
    ).apply {
      description = getString(R.string.jatayu_phone_signin_channel_about)
      setShowBadge(false)
    }
    manager.createNotificationChannel(quiet)
  }

  private fun ongoing(): Notification {
    // Tapping it brings the app back, which is also the way out of a browser
    // that did not return by itself.
    val launch = packageManager.getLaunchIntentForPackage(packageName)?.let {
      PendingIntent.getActivity(this, 0, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }
    return NotificationCompat.Builder(this, CHANNEL)
      .setSmallIcon(R.drawable.jatayu_phone_notice)
      .setContentTitle(getString(R.string.jatayu_phone_signin_title))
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

  companion object {
    private const val TAG = "Jatayu"
    private const val CHANNEL = "jatayu.phone.signin"
    private const val ONGOING_ID = 7404

    /** Start it. False when Android refused, which the sign-in lives with. */
    fun start(context: Context): Boolean = try {
      context.startService(Intent(context, SignInService::class.java))
      true
    } catch (e: IllegalStateException) {
      Log.w(TAG, "sign-in: could not start the service", e)
      false
    } catch (e: SecurityException) {
      Log.w(TAG, "sign-in: could not start the service", e)
      false
    }

    /** Stop it; nothing happens if it is not running. */
    fun stop(context: Context) {
      context.stopService(Intent(context, SignInService::class.java))
    }
  }
}
