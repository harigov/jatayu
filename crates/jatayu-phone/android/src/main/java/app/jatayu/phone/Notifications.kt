package app.jatayu.phone

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import app.tauri.plugin.Channel
import app.tauri.plugin.JSObject
import org.json.JSONObject

/**
 * The phone's notifications on Android: showing one through the system,
 * taking one down, and hearing that one was tapped. Asking permission is the
 * plugin's (`PhonePlugin`), which owns the request callbacks. It decides
 * nothing: the shell (`jatayu-app/src/phone/notify.rs`) says what to post.
 *
 * Android shows a notification in front too, as a banner, so there is nothing
 * to do for that. A closed app is reached by Firebase Cloud Messaging
 * ([PushService]), which posts through here and rings through [Ringer].
 *
 * A tap starts the app's launcher activity with the address as an extra; the
 * plugin hands it to [opened] from `onNewIntent`, and from the intent that
 * started the app. It is kept until the shell takes it. A notification posted
 * with no address opens the recent ones ([RECENT]). The Answer button of a
 * ringing call starts the app the same way, with the call id as an extra
 * instead ([Ringer]).
 */
class Notifications(private val context: Context) {
  private val manager = NotificationManagerCompat.from(context)
  private val lock = Any()
  private var opened: String? = null
  private var watcher: Channel? = null

  /** Show `id`, or replace it when it is up already. */
  fun post(id: String, title: String, body: String?, url: String?, quiet: Boolean) {
    channels()
    val note = NotificationCompat.Builder(context, if (quiet) QUIET_CHANNEL else CHANNEL)
      .setSmallIcon(R.drawable.jatayu_phone_notice)
      .setContentTitle(title)
      .setCategory(NotificationCompat.CATEGORY_MESSAGE)
      .setPriority(if (quiet) NotificationCompat.PRIORITY_LOW else NotificationCompat.PRIORITY_DEFAULT)
      .setAutoCancel(true)
      .apply {
        if (body != null) {
          setContentText(body)
          setStyle(NotificationCompat.BigTextStyle().bigText(body))
        }
        if (quiet) setSilent(true)
        opening(id, url)?.let { setContentIntent(it) }
      }
      .build()
    manager.notify(id, NOTIFICATION_ID, note)
  }

  fun clear(ids: List<String>) {
    for (id in ids) manager.cancel(id, NOTIFICATION_ID)
  }

  /** What a tap does: the app, with where in it to go. */
  private fun opening(id: String, url: String?): PendingIntent? {
    val launch = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return null
    // Single top, so a running app is told (`onNewIntent`) rather than only
    // brought to the front.
    launch.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
    launch.putExtra(EXTRA_URL, url ?: RECENT)
    return PendingIntent.getActivity(
      context,
      id.hashCode(),
      launch,
      PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )
  }

  private fun channels() {
    val system = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    val loud = NotificationChannel(
      CHANNEL,
      context.getString(R.string.jatayu_phone_notice_channel),
      NotificationManager.IMPORTANCE_DEFAULT,
    ).apply {
      description = context.getString(R.string.jatayu_phone_notice_channel_about)
    }
    val quiet = NotificationChannel(
      QUIET_CHANNEL,
      context.getString(R.string.jatayu_phone_notice_quiet_channel),
      NotificationManager.IMPORTANCE_LOW,
    ).apply {
      description = context.getString(R.string.jatayu_phone_notice_quiet_channel_about)
      setShowBadge(false)
    }
    system.createNotificationChannel(loud)
    system.createNotificationChannel(quiet)
  }

  /**
   * The activity was started or brought back by an intent: when a tap on one
   * of our notifications made it, keep where it goes, and tell the watcher; when
   * the Answer button of a call did, tell [Ringer].
   */
  fun heard(intent: Intent?) {
    // Reopened from Recents after the system stopped the app: the intent is the
    // one that first made the activity, whose tap was followed long ago.
    if (intent == null || intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
    // Once: the same intent comes back with a rotation or a restart.
    intent.getStringExtra(Ringer.EXTRA_CALL)?.let { call ->
      intent.removeExtra(Ringer.EXTRA_CALL)
      Ringer.answered(context, call)
    }
    val url = intent.getStringExtra(EXTRA_URL) ?: return
    intent.removeExtra(EXTRA_URL)
    val channel = synchronized(lock) {
      opened = url
      watcher
    }
    channel?.send(JSObject().put("url", url))
  }

  /** The address of the last tap, once. */
  fun take(): String? = synchronized(lock) {
    val url = opened
    opened = null
    url
  }

  fun watch(channel: Channel) {
    synchronized(lock) { watcher = channel }
  }

  companion object {
    private const val CHANNEL = "jatayu.phone.notices"
    private const val QUIET_CHANNEL = "jatayu.phone.notices.quiet"
    private const val NOTIFICATION_ID = 1

    /** The intent extra a tap carries the address in. */
    const val EXTRA_URL = "jatayu.notification.url"

    /**
     * The list of recent notifications, `jatayu_core::notice::address::RECENT`:
     * where a tap goes when there is nothing better, so that none opens the app
     * on whatever was there before.
     */
    const val RECENT = "/?settings=activity&part=recent"

    /** `{ url }`, the key written even when there is none. */
    fun answer(url: String?): JSObject = JSObject().put("url", url ?: JSONObject.NULL)
  }
}
