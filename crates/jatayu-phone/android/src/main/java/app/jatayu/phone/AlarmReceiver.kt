package app.jatayu.phone

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log

/**
 * Shows a notification [Alarms] set for this moment. It runs when the app's
 * process is otherwise dead, so it uses nothing but the context it is given.
 */
class AlarmReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    val id = intent.getStringExtra("id") ?: return
    val title = intent.getStringExtra("title") ?: return
    try {
      Notifications(context).post(
        id,
        title,
        intent.getStringExtra("body"),
        intent.getStringExtra("url"),
        intent.getBooleanExtra("quiet", false),
      )
    } catch (e: SecurityException) {
      // Notifications are off for the app: nothing to show.
      Log.w("Jatayu", "alarms: notifications are not allowed", e)
    }
  }
}
