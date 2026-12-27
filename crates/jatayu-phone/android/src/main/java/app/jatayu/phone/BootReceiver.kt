package app.jatayu.phone

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/**
 * Brings the focus guard, the scheduled notifications and a session under way back after the phone
 * restarts or the app is updated, when it was on: nothing else would, since the app itself may not
 * be opened for days. Both broadcasts are among the few moments Android
 * lets an app in the background start a foreground service, and `specialUse`
 * is a type it allows from boot.
 */
class BootReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    when (intent.action) {
      Intent.ACTION_BOOT_COMPLETED, Intent.ACTION_MY_PACKAGE_REPLACED -> {
        if (GuardService.shouldRun(context)) GuardService.start(context)
        // A restart clears every alarm, so the notifications set for later
        // are set again.
        Alarms.rearm(context)
        // A session under way goes back on the Lock Screen.
        Sittings.restore(context)
      }
      // The clock was moved: what was passed over is shown, the rest set again.
      Intent.ACTION_TIME_CHANGED, Intent.ACTION_TIMEZONE_CHANGED -> Alarms.rearm(context)
    }
  }
}
