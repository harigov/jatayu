package app.jatayu.phone

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import android.util.Log
import org.json.JSONArray
import org.json.JSONObject

/**
 * Notifications set for a time, shown by Android's alarm clock service
 * ([AlarmReceiver]) even when the app's process is long gone. The computer
 * decides what and when; the phone only keeps the appointments.
 *
 * Each call to [schedule] replaces everything scheduled before. The list is
 * kept in preferences so [rearm] can set the alarms again after a restart,
 * which clears them.
 */
object Alarms {
  private const val TAG = "Jatayu"
  private const val PREFS = "jatayu_alarms"
  private const val KEY_ITEMS = "items"
  private const val KEY_HIDDEN_TITLE = "hiddenTitle"
  private const val KEY_CAREFUL = "careful"
  private const val SHOWN_PREFS = "jatayu_shown"
  private const val MAX = 100

  // No notification is shown with no words under its title. Each of these has
  // one cause, so that a vague one says which it was (docs/relay.md).

  /** The phone is set to hide the words. */
  private const val HIDDEN_WORDS = "Something new in Jatayu."

  /** The words are private, or there were none. */
  const val OPEN_WORDS = "Open Jatayu to read this."

  /** How late a reminder may be and still be shown after a restart. */
  private const val LATE_MS = 24 * 60 * 60 * 1000L

  /** How long a reminder shown is remembered, for a push that comes late. */
  private const val SHOWN_MS = 3 * 24 * 60 * 60 * 1000L

  /**
   * Show these at their times in place of every one scheduled before. Each
   * item: `{id, key, title, body?, url?, quiet, at (seconds since 1970), private}`.
   */
  @Synchronized
  fun schedule(context: Context, items: JSONArray) {
    val now = System.currentTimeMillis()
    val list = ArrayList<JSONObject>()
    for (i in 0 until items.length()) {
      val item = items.optJSONObject(i) ?: continue
      if (item.optLong("at") * 1000 > now) list.add(item)
    }
    apply(context, list)
  }

  /**
   * After a restart or a change of the clock: arm again what was scheduled. One
   * whose moment passed meanwhile is shown now, unless it is a day old.
   */
  @Synchronized
  fun rearm(context: Context) {
    val stored = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY_ITEMS, null)
      ?: return
    val list = ArrayList<JSONObject>()
    try {
      val array = JSONArray(stored)
      for (i in 0 until array.length()) array.optJSONObject(i)?.let { list.add(it) }
    } catch (e: Exception) {
      Log.w(TAG, "alarms: the stored list could not be read", e)
      return
    }
    val since = System.currentTimeMillis() - LATE_MS
    apply(context, list.filter { it.optLong("at") * 1000 > since })
  }

  /**
   * How much a reminder shows from now on: `hidden`, that title and
   * [HIDDEN_WORDS] in place of every one; `careful`, [OPEN_WORDS] for the body
   * where the words are private. Asked as each one is shown ([words]).
   */
  fun showWords(context: Context, hidden: JSONObject?, careful: Boolean) {
    context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
      .putString(KEY_HIDDEN_TITLE, hidden?.optString("title"))
      .putBoolean(KEY_CAREFUL, careful)
      .apply()
  }

  /** `title` and `body` as this phone shows them now. */
  fun words(context: Context, title: String, body: String?, private: Boolean): Pair<String, String> {
    val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
    val hidden = prefs.getString(KEY_HIDDEN_TITLE, null)
    return when {
      hidden != null -> hidden to HIDDEN_WORDS
      private && prefs.getBoolean(KEY_CAREFUL, false) -> title to OPEN_WORDS
      else -> title to (body?.takeIf { it.isNotBlank() } ?: OPEN_WORDS)
    }
  }

  /**
   * Whether the reminder `key` set for `at` (seconds since 1970) is still to be
   * shown, and from now on it is not: the alarm and a push may both bring it,
   * and whichever comes first shows it.
   */
  @Synchronized
  fun claim(context: Context, key: String, at: Long): Boolean {
    val shown = context.getSharedPreferences(SHOWN_PREFS, Context.MODE_PRIVATE)
    val name = "$at $key"
    if (shown.contains(name)) return false
    val now = System.currentTimeMillis()
    val editor = shown.edit()
    for ((old, since) in shown.all) if (since is Long && now - since > SHOWN_MS) editor.remove(old)
    // On disk before going on: the process may not outlive the broadcast.
    editor.putLong(name, now).commit()
    return true
  }

  /** Take the alarm for the reminder `key` set for `at` off the list: it has been shown. */
  @Synchronized
  fun drop(context: Context, key: String, at: Long) {
    remove(context) { it.optString("key") == key && it.optLong("at") == at }
  }

  /** The alarm `id` has gone off: it is not to be set again after a restart. */
  @Synchronized
  fun done(context: Context, id: String) {
    remove(context) { it.optString("id") == id }
  }

  private fun remove(context: Context, which: (JSONObject) -> Boolean) {
    val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
    val stored = prefs.getString(KEY_ITEMS, null) ?: return
    val manager = context.getSystemService(Context.ALARM_SERVICE) as AlarmManager
    try {
      val array = JSONArray(stored)
      val left = JSONArray()
      for (i in 0 until array.length()) {
        val item = array.optJSONObject(i) ?: continue
        if (which(item)) manager.cancel(pending(context, item.optString("id"), null)) else left.put(item)
      }
      if (left.length() != array.length()) prefs.edit().putString(KEY_ITEMS, left.toString()).commit()
    } catch (e: Exception) {
      Log.w(TAG, "alarms: the stored list could not be read", e)
    }
  }

  /** Wake at `at` (Unix ms): exactly when the phone allows it, else near it. */
  fun set(manager: AlarmManager, at: Long, intent: PendingIntent) {
    try {
      if (Build.VERSION.SDK_INT < 31 || manager.canScheduleExactAlarms()) {
        manager.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, intent)
      } else {
        manager.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, intent)
      }
    } catch (e: SecurityException) {
      Log.w(TAG, "alarms: exact alarms are not allowed, setting an inexact one", e)
      manager.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, intent)
    }
  }

  private fun apply(context: Context, items: List<JSONObject>) {
    val manager = context.getSystemService(Context.ALARM_SERVICE) as AlarmManager
    val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    // Cancel what was scheduled before.
    val before = prefs.getString(KEY_ITEMS, null)
    if (before != null) {
      try {
        val array = JSONArray(before)
        for (i in 0 until array.length()) {
          val id = array.optJSONObject(i)?.optString("id") ?: continue
          manager.cancel(pending(context, id, null))
        }
      } catch (e: Exception) {
        Log.w(TAG, "alarms: the earlier list could not be read", e)
      }
    }

    // A few seconds on, for one already due: after a restart.
    val soonest = System.currentTimeMillis() + 5_000
    val upcoming = items
      .filter { it.optString("id").isNotEmpty() }
      .sortedBy { it.optLong("at") }
      .take(MAX)
    for (item in upcoming) {
      val at = item.optLong("at") * 1000
      set(manager, if (at > System.currentTimeMillis()) at else soonest, pending(context, item.optString("id"), item))
    }
    prefs.edit().putString(KEY_ITEMS, JSONArray(upcoming).toString()).apply()
  }

  /** The broadcast for one item; with `item` null, only enough to cancel it. */
  private fun pending(context: Context, id: String, item: JSONObject?): PendingIntent {
    val intent = Intent(context, AlarmReceiver::class.java).apply {
      putExtra("id", id)
      if (item != null) {
        putExtra("key", item.optString("key"))
        putExtra("at", item.optLong("at"))
        putExtra("title", item.optString("title"))
        if (!item.isNull("body")) putExtra("body", item.optString("body"))
        if (!item.isNull("url")) putExtra("url", item.optString("url"))
        putExtra("quiet", item.optBoolean("quiet", false))
        putExtra("private", item.optBoolean("private", false))
      }
    }
    return PendingIntent.getBroadcast(
      context,
      id.hashCode(),
      intent,
      PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )
  }
}
