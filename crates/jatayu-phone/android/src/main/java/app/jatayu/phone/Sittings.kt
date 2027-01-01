package app.jatayu.phone

import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import app.tauri.plugin.Channel
import app.tauri.plugin.JSObject
import org.json.JSONArray
import org.json.JSONObject
import java.time.Instant
import java.util.UUID

/**
 * A session done step by step, on the Lock Screen: one ongoing notification
 * with the current card and what can be pressed on it.
 *
 * It works with the app's process gone and with no signal. The cards are kept
 * in preferences; a press ([SittingReceiver]) is written to a queue there
 * before anything else happens, the notification goes on to the next card by
 * itself, and the app sends the queue to the vault when it can. The end of a
 * rest or a timed step is an alarm of its own, apart from the reminders' ([Alarms]), which
 * replace all of theirs at once.
 *
 * The words are the cards', which the app has already made fit for a Lock
 * Screen; only the buttons' names are the phone's.
 */
object Sittings {
  private const val TAG = "Jatayu"
  private const val PREFS = "jatayu_sitting"
  private const val KEY_STATE = "state"
  private const val KEY_PRESSES = "presses"

  private const val CHANNEL = "jatayu.phone.sessions"
  private const val REST_CHANNEL = "jatayu.phone.rest-over"
  private const val NOTIFICATION_ID = 7407
  // Notification.EXTRA_REQUEST_PROMOTED_ONGOING, public from API 36.1.
  private const val REQUEST_PROMOTED_ONGOING = "android.requestPromotedOngoing"

  /**
   * After a restart, a session begun longer ago than this is not shown again,
   * and a notification nobody has touched for this long takes itself down: the
   * app closes such a session, but may not run to say so.
   */
  private const val STALE_MS = 4 * 60 * 60 * 1000L

  // One request code each: extras alone do not tell pending intents apart.
  private const val REQUEST_MAIN = 74071
  private const val REQUEST_FEWER = 74072
  private const val REQUEST_MORE = 74073
  private const val REQUEST_SKIP = 74074
  private const val REQUEST_DISMISSED = 74075
  private const val REQUEST_REST = 74076
  private const val REQUEST_OPEN = 74077

  const val ACTION_PRESS = "app.jatayu.phone.SITTING_PRESS"
  const val ACTION_DISMISSED = "app.jatayu.phone.SITTING_DISMISSED"
  const val ACTION_REST_OVER = "app.jatayu.phone.SITTING_REST_OVER"
  const val EXTRA_TYPE = "type"
  const val EXTRA_STEP = "step"
  const val EXTRA_REPS = "reps"
  const val EXTRA_SECONDS = "seconds"

  /** Where a press is made known while the app runs (`watchSitting`). */
  @Volatile
  var channel: Channel? = null

  /** Show these cards, in place of any shown before. */
  @Synchronized
  fun show(context: Context, cards: JSONObject) {
    val now = System.currentTimeMillis()
    val before = read(context)
    val same = before != null && before.sitting == cards.optString("sitting")
    if (same && cards.optInt("rev") < before!!.rev) return
    // The app can get here ahead of a late alarm; the rest is still said to be over.
    val rang = before?.settle(now) == true
    val state = SittingState(cards)
    // What was pressed here and has not reached the app is done again, so the
    // card does not step back. Not `more`: the clock sent may have it already.
    val queued = presses(context)
    for (i in 0 until queued.length()) {
      val press = queued.optJSONObject(i) ?: continue
      if (press.optString("sitting") != state.sitting || press.optString("type") == "more") continue
      val at = runCatching { Instant.parse(press.optString("at")).toEpochMilli() }.getOrDefault(now)
      state.press(press.optString("type"), press.optInt("step"), 0, at)
    }
    state.settle(now)
    if (same && before!!.json.optInt("dismissed", -1) == state.step) state.json.put("dismissed", state.step)
    save(context, state)
    arm(context, state, now)
    post(context, state, rang && before?.step == state.step && !Background.foreground)
  }

  /** Take it all down. What was pressed stays queued until the app has sent it. */
  @Synchronized
  fun hide(context: Context) {
    alarms(context).cancel(restAlarm(context))
    NotificationManagerCompat.from(context).cancel(NOTIFICATION_ID)
    preferences(context).edit().remove(KEY_STATE).apply()
  }

  /** After a restart or an update, which take the notification and the alarm with them. */
  @Synchronized
  fun restore(context: Context) {
    val state = read(context) ?: return
    val now = System.currentTimeMillis()
    val started = state.startedAt
    if (started == null || now - started >= STALE_MS) {
      hide(context)
      return
    }
    state.settle(now)
    save(context, state)
    arm(context, state, now)
    post(context, state, false)
  }

  /** A button: queued, then the next card, without waiting for the app. */
  fun press(context: Context, type: String, step: Int, reps: Int?, seconds: Int?) {
    if (pressed(context, type, step, reps, seconds)) {
      try {
        channel?.send(JSObject())
      } catch (e: Exception) {
        Log.w(TAG, "sitting: could not say a press was queued", e)
      }
      // Android may freeze the app as soon as the press is over, unsent.
      if (!Background.foreground) Background.soon(context)
    }
  }

  @Synchronized
  private fun pressed(context: Context, type: String, step: Int, reps: Int?, seconds: Int?): Boolean {
    val state = read(context) ?: return false
    val now = System.currentTimeMillis()
    val moved = state.settle(now)
    val took = state.press(type, step, seconds ?: 0, now)
    if (!moved && !took) return false
    val press = if (!took) null else JSONObject()
      .put("op", UUID.randomUUID().toString())
      .put("at", Instant.ofEpochMilli(now).toString())
      .put("sitting", state.sitting)
      .put("type", type)
      .put("step", step)
      .putOpt("reps", reps)
      .putOpt("seconds", seconds)
    save(context, state, press)
    arm(context, state, now)
    post(context, state, false)
    return took
  }

  /** The rest's alarm: on to the next card, and said aloud unless the app is on screen. */
  @Synchronized
  fun restOver(context: Context, now: Long) {
    val state = read(context) ?: return
    if (!state.settle(now)) {
      val due = state.alarmAt
      if (due != null && due <= now) {
        // A timed step's time is up: said, and it waits to be ended. Said
        // even when the card was swiped away.
        state.json.remove("dismissed")
        save(context, state)
        post(context, state, !Background.foreground, state.alarmTitle)
      } else {
        // Early by the phone's clock: set again, or it would never be said.
        arm(context, state, now)
      }
      return
    }
    save(context, state)
    arm(context, state, now)
    post(context, state, !Background.foreground)
  }

  @Synchronized
  fun dismissed(context: Context, step: Int) {
    val state = read(context) ?: return
    if (state.step != step) return
    state.json.put("dismissed", step)
    save(context, state)
  }

  /** What was pressed and not yet acknowledged. */
  @Synchronized
  fun presses(context: Context): JSONArray =
    try {
      JSONArray(preferences(context).getString(KEY_PRESSES, null) ?: "[]")
    } catch (e: Exception) {
      Log.w(TAG, "sitting: the queued presses could not be read", e)
      JSONArray()
    }

  /** Forget the presses the app has sent. */
  @Synchronized
  fun pressesDone(context: Context, ops: Set<String>) {
    val queued = presses(context)
    val left = JSONArray()
    for (i in 0 until queued.length()) {
      val press = queued.optJSONObject(i) ?: continue
      if (press.optString("op") !in ops) left.put(press)
    }
    preferences(context).edit().putString(KEY_PRESSES, left.toString()).commit()
  }

  // ----- Kept ------------------------------------------------------------------

  private fun preferences(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

  private fun read(context: Context): SittingState? {
    val stored = preferences(context).getString(KEY_STATE, null) ?: return null
    return try {
      SittingState(JSONObject(stored))
    } catch (e: Exception) {
      Log.w(TAG, "sitting: the stored cards could not be read", e)
      null
    }
  }

  /** On disk before going on: the process may not outlive the broadcast. */
  private fun save(context: Context, state: SittingState, press: JSONObject? = null) {
    val editor = preferences(context).edit().putString(KEY_STATE, state.json.toString())
    if (press != null) editor.putString(KEY_PRESSES, presses(context).put(press).toString())
    editor.commit()
  }

  // ----- The rest's alarm --------------------------------------------------------

  private fun alarms(context: Context) = context.getSystemService(Context.ALARM_SERVICE) as AlarmManager

  private fun restAlarm(context: Context): PendingIntent =
    broadcast(context, REQUEST_REST, Intent(ACTION_REST_OVER))

  private fun arm(context: Context, state: SittingState, now: Long) {
    val manager = alarms(context)
    val intent = restAlarm(context)
    val at = state.alarmAt
    if (at == null || at <= now) manager.cancel(intent) else Alarms.set(manager, at, intent)
  }

  // ----- The notification --------------------------------------------------------

  private fun post(context: Context, state: SittingState, alert: Boolean, title: String? = null) {
    if (state.json.has("dismissed") && state.json.optInt("dismissed") == state.step) return
    val manager = NotificationManagerCompat.from(context)
    if (!manager.areNotificationsEnabled()) return
    val system = channels(context)
    val loud = alert &&
      system.getNotificationChannel(REST_CHANNEL)?.importance != NotificationManager.IMPORTANCE_NONE
    try {
      val channel = if (loud) REST_CHANNEL else CHANNEL
      manager.notify(NOTIFICATION_ID, notification(context, state, channel, title))
    } catch (e: SecurityException) {
      Log.w(TAG, "sitting: notifications are not allowed", e)
    }
  }

  private fun notification(
    context: Context,
    state: SittingState,
    channel: String,
    said: String?,
  ): Notification {
    val card = state.card
    val name = text(state.json, "name")
    val line = card?.let { text(it, "line") }
    val place = card?.let { text(it, "place") }
    // With every card pressed past, only the app can finish the session.
    val title =
      said ?: if (card == null) context.getString(R.string.jatayu_phone_sitting_over) else text(card, "title")
    val body = if (card == null) context.getString(R.string.jatayu_phone_sitting_finish) else line ?: place
    val builder = NotificationCompat.Builder(context, channel)
      .setSmallIcon(R.drawable.jatayu_phone_notice)
      .setContentTitle(title ?: name)
      .setContentText(body)
      // Where in the session it is goes in the header when the line has the text.
      .setSubText(if (line != null) place ?: name else name)
      .setTimeoutAfter(STALE_MS)
      .setOngoing(true)
      .setOnlyAlertOnce(channel == CHANNEL)
      .setSilent(channel == REST_CHANNEL && !state.sound)
      .setCategory(NotificationCompat.CATEGORY_PROGRESS)
      .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
      .setDeleteIntent(
        broadcast(context, REQUEST_DISMISSED, about(state, ACTION_DISMISSED)),
      )
      .addExtras(Bundle().apply { putBoolean(REQUEST_PROMOTED_ONGOING, true) })
    opening(context)?.let { builder.setContentIntent(it) }

    // The phone counts by itself: down to the end of a clock, else up from the start.
    val ends = state.endsAt
    val since = ends ?: state.startedAt
    if (state.paused || since == null) {
      builder.setShowWhen(false)
    } else {
      builder.setShowWhen(true).setWhen(since).setUsesChronometer(true).setChronometerCountDown(ends != null)
    }

    if (card != null) {
      builder.setProgress(card.optInt("total"), card.optInt("done"), false)
      actions(context, state, card, builder)
    }

    val note = builder.build()
    val chip = card?.let { text(it, "chip") }
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.BAKLAVA || chip == null) return note
    // The status bar chip's words, which the compat builder cannot set yet.
    return Notification.Builder.recoverBuilder(context, note).setShortCriticalText(chip).build()
  }

  private fun actions(
    context: Context,
    state: SittingState,
    card: JSONObject,
    builder: NotificationCompat.Builder,
  ) {
    fun add(label: String, request: Int, type: String, reps: Int? = null, seconds: Int? = null) {
      val intent = about(state, ACTION_PRESS).putExtra(EXTRA_TYPE, type)
      if (reps != null) intent.putExtra(EXTRA_REPS, reps)
      if (seconds != null) intent.putExtra(EXTRA_SECONDS, seconds)
      builder.addAction(0, label, broadcast(context, request, intent))
    }

    val main = text(card, "button")
    val skip = context.getString(R.string.jatayu_phone_sitting_skip)
    if (card.optString("kind") == "rest") {
      if (main != null) add(main, REQUEST_MAIN, "skip")
      add(context.getString(R.string.jatayu_phone_sitting_more_rest), REQUEST_MORE, "more", seconds = 30)
      return
    }
    if (card.optString("kind") == "ask") {
      // Its answer is written in the app. Done here would leave it blank.
      if (main != null) builder.addAction(0, main, opening(context))
    } else if (main != null) {
      add(main, REQUEST_MAIN, "done")
    }
    val reps = card.optInt("reps")
    if (!card.isNull("seconds")) {
      // Only a clock that is running can be given more.
      if (state.endsAt != null) {
        add(context.getString(R.string.jatayu_phone_sitting_more_step), REQUEST_MORE, "more", seconds = 60)
      }
    } else if (reps > 1) {
      val fewer = reps - 1
      val label = context.resources.getQuantityString(R.plurals.jatayu_phone_sitting_reps, fewer, fewer)
      add(label, REQUEST_FEWER, "done", reps = fewer)
    }
    add(skip, REQUEST_SKIP, "skip")
  }

  private fun text(json: JSONObject, key: String): String? =
    if (json.isNull(key)) null else json.optString(key).ifEmpty { null }

  /**
   * An intent about the step shown. The step is in its data too, so that each
   * step has pending intents of its own: with one shared, a second tap before
   * the notification is redrawn would carry the next step's number, and be
   * taken for a press on that.
   */
  private fun about(state: SittingState, action: String): Intent =
    Intent(action)
      .setData(Uri.parse("jatayu-sitting://${state.sitting}/${state.step}"))
      .putExtra(EXTRA_STEP, state.step)

  private fun broadcast(context: Context, request: Int, intent: Intent): PendingIntent =
    PendingIntent.getBroadcast(
      context,
      request,
      intent.setClass(context, SittingReceiver::class.java),
      PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

  /** A tap: the app, on the session. */
  private fun opening(context: Context): PendingIntent? {
    val launch = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return null
    launch.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
    launch.putExtra(Notifications.EXTRA_URL, "/?sessions=1")
    return PendingIntent.getActivity(
      context,
      REQUEST_OPEN,
      launch,
      PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )
  }

  private fun channels(context: Context): NotificationManager {
    val system = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    // Default importance keeps it in sight on the Lock Screen; with no sound it changes quietly.
    val sessions = NotificationChannel(
      CHANNEL,
      context.getString(R.string.jatayu_phone_sitting_channel),
      NotificationManager.IMPORTANCE_DEFAULT,
    ).apply {
      description = context.getString(R.string.jatayu_phone_sitting_channel_about)
      setSound(null, null)
      enableVibration(false)
      setShowBadge(false)
      lockscreenVisibility = Notification.VISIBILITY_PUBLIC
    }
    val rest = NotificationChannel(
      REST_CHANNEL,
      context.getString(R.string.jatayu_phone_rest_channel),
      NotificationManager.IMPORTANCE_HIGH,
    ).apply {
      description = context.getString(R.string.jatayu_phone_rest_channel_about)
      enableVibration(true)
      setShowBadge(false)
      lockscreenVisibility = Notification.VISIBILITY_PUBLIC
    }
    system.createNotificationChannel(sessions)
    system.createNotificationChannel(rest)
    return system
  }
}

/** The buttons, the swipe away and the end of a rest. Only the app's own pending intents reach it. */
class SittingReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    val step = intent.getIntExtra(Sittings.EXTRA_STEP, -1)
    when (intent.action) {
      Sittings.ACTION_PRESS -> {
        val type = intent.getStringExtra(Sittings.EXTRA_TYPE) ?: return
        Sittings.press(context, type, step, number(intent, Sittings.EXTRA_REPS), number(intent, Sittings.EXTRA_SECONDS))
      }
      Sittings.ACTION_DISMISSED -> Sittings.dismissed(context, step)
      Sittings.ACTION_REST_OVER -> Sittings.restOver(context, System.currentTimeMillis())
    }
  }

  private fun number(intent: Intent, key: String): Int? =
    if (intent.hasExtra(key)) intent.getIntExtra(key, 0) else null
}
