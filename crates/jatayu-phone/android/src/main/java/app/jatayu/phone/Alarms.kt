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
  private const val MAX = 100

  /**
   * Show these at their times in place of every one scheduled before. Each
   * item: `{id, title, body?, url?, quiet, at (seconds since 1970), private}`.
   */
  fun schedule(context: Context, items: JSONArray) {
    val list = ArrayList<JSONObject>()
    for (i in 0 until items.length()) items.optJSONObject(i)?.let { list.add(it) }
    apply(context, list)
  }

  /** After a reboot: arm again what was scheduled. */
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
    apply(context, list)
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

    val now = System.currentTimeMillis()
    val upcoming = items
      .filter { it.optString("id").isNotEmpty() && it.optLong("at") * 1000 > now }
      .sortedBy { it.optLong("at") }
      .take(MAX)
    for (item in upcoming) {
      set(manager, item.optLong("at") * 1000, pending(context, item.optString("id"), item))
    }
    prefs.edit().putString(KEY_ITEMS, JSONArray(upcoming).toString()).apply()
  }

  /** The broadcast for one item; with `item` null, only enough to cancel it. */
  private fun pending(context: Context, id: String, item: JSONObject?): PendingIntent {
    val intent = Intent(context, AlarmReceiver::class.java).apply {
      putExtra("id", id)
      if (item != null) {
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
