package app.jatayu.phone

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.media.AudioAttributes
import android.media.RingtoneManager
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.Person
import app.tauri.plugin.Channel
import app.tauri.plugin.JSObject

/**
 * The assistant calling the phone: a full-screen incoming-call notification
 * that rings, for 45 seconds at most. It is what the computer's call becomes
 * on Android (iPhone has CallKit).
 *
 * The notification decides nothing and says nothing but who is calling. Its
 * buttons are heard here: Answer starts the app with the call id in the
 * intent ([Notifications.heard] hands it to [answered]); Decline is a
 * broadcast ([CallReceiver]). Either one is `{action, call}` for the shell,
 * sent at once when it is watching ([watch]) and kept for [take] when it is
 * not (the app was started by the ring).
 */
object Ringer {
  private const val CHANNEL = "jatayu.phone.calls"
  private const val NOTIFICATION_TAG = "jatayu.call"
  private const val RING_MS = 45_000L

  /** The intent extra the Answer button carries the call id in. */
  const val EXTRA_CALL = "jatayu.call.id"
  const val ACTION_DECLINE = "app.jatayu.phone.CALL_DECLINE"

  private val lock = Any()
  private var watcher: Channel? = null
  private var pending: JSObject? = null

  fun ring(context: Context, call: String, title: String, body: String?, url: String?) {
    val manager = NotificationManagerCompat.from(context)
    if (!manager.areNotificationsEnabled()) return
    channel(context)
    // Every app has a launcher activity; with none there is nothing to answer into.
    val launch = launcher(context) ?: return

    val caller = Person.Builder().setName(title.ifBlank { "Jatayu" }).setImportant(true).build()
    val note = NotificationCompat.Builder(context, CHANNEL)
      .setSmallIcon(R.drawable.jatayu_phone_notice)
      .setContentTitle(title)
      .setCategory(NotificationCompat.CATEGORY_CALL)
      .setPriority(NotificationCompat.PRIORITY_MAX)
      .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
      .setOngoing(true)
      .setTimeoutAfter(RING_MS)
      .setStyle(NotificationCompat.CallStyle.forIncomingCall(caller, declining(context, call), answering(context, call, launch)))
      // On Android 14 and later, an app that was not allowed full-screen
      // intents is still heard: the system shows this as a heads-up instead.
      .setFullScreenIntent(opening(context, call, url, launch), true)
      .apply { if (body != null) setContentText(body) }
      .build()
    note.flags = note.flags or Notification.FLAG_INSISTENT
    manager.notify(NOTIFICATION_TAG, id(call), note)
  }

  /** Stop ringing. Fine for a call that is not ringing. */
  fun cancel(context: Context, call: String) {
    NotificationManagerCompat.from(context).cancel(NOTIFICATION_TAG, id(call))
  }

  /** The person pressed Answer: the app was brought forward with the call. */
  fun answered(context: Context, call: String) {
    cancel(context, call)
    record("answer", call)
  }

  /** The person pressed Decline. */
  fun declined(context: Context, call: String) {
    cancel(context, call)
    record("end", call)
  }

  private fun record(action: String, call: String) {
    val event = JSObject().put("action", action).put("call", call)
    val channel = synchronized(lock) {
      if (watcher == null) pending = event
      watcher
    }
    channel?.send(event)
  }

  fun watch(channel: Channel) {
    synchronized(lock) { watcher = channel }
  }

  /** The last answer or decline nobody was watching for, once; null when there is none. */
  fun take(): JSObject? = synchronized(lock) {
    val event = pending
    pending = null
    event
  }

  private fun id(call: String): Int = call.hashCode()

  /** Answer: the app, with the call id. */
  private fun answering(context: Context, call: String, launch: Intent): PendingIntent =
    PendingIntent.getActivity(
      context,
      id(call),
      Intent(launch).putExtra(EXTRA_CALL, call),
      PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

  /** The screen over the lock: the app, at the call's conversation, without answering. */
  private fun opening(context: Context, call: String, url: String?, launch: Intent): PendingIntent =
    PendingIntent.getActivity(
      context,
      id(call) xor 1,
      Intent(launch).apply { if (url != null) putExtra(Notifications.EXTRA_URL, url) },
      PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

  private fun declining(context: Context, call: String): PendingIntent {
    val decline = Intent(context, CallReceiver::class.java).setAction(ACTION_DECLINE).putExtra(EXTRA_CALL, call)
    return PendingIntent.getBroadcast(
      context, id(call), decline, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )
  }

  private fun launcher(context: Context): Intent? =
    context.packageManager.getLaunchIntentForPackage(context.packageName)?.apply {
      // Single top, so a running app is told (`onNewIntent`) rather than only
      // brought to the front.
      addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
    }

  private fun channel(context: Context) {
    val system = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    val ring = NotificationChannel(
      CHANNEL,
      context.getString(R.string.jatayu_phone_calls_channel),
      NotificationManager.IMPORTANCE_HIGH,
    ).apply {
      description = context.getString(R.string.jatayu_phone_calls_channel_about)
      setSound(
        RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE),
        AudioAttributes.Builder()
          .setUsage(AudioAttributes.USAGE_NOTIFICATION_RINGTONE)
          .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
          .build(),
      )
      enableVibration(true)
      vibrationPattern = longArrayOf(0, 800, 600, 800, 600)
      lockscreenVisibility = Notification.VISIBILITY_PUBLIC
    }
    system.createNotificationChannel(ring)
  }
}

/** Decline on the ringing notification. Only its own pending intent reaches it. */
class CallReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    if (intent.action != Ringer.ACTION_DECLINE) return
    val call = intent.getStringExtra(Ringer.EXTRA_CALL) ?: return
    Ringer.declined(context, call)
  }
}
