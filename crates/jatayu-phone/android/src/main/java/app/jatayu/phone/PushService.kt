package app.jatayu.phone

import android.util.Log
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import org.json.JSONArray
import org.json.JSONObject

/**
 * What Firebase hands the app: a data message whose only field, `sealed`, is
 * what the computer sealed for this phone ([Sealed]). Opened, it is the
 * push's payload as JSON: `{kind, title, body?, tag, url, call?, ...}`.
 *
 * A withdrawal cancels scheduled reminders and shows nothing. A call rings
 * ([Ringer]); a notice, a missed call or a test is an ordinary
 * notification, posted as the shell posts one, so tapping it opens the app
 * where `url` says. Anything that does not open is dropped: there is nobody
 * to tell, and a half-read message must not ring.
 */
class PushService : FirebaseMessagingService() {
  /**
   * A new token. Nothing to do here: the shell asks for the token each time
   * the app starts and tells the computer when it differs.
   */
  override fun onNewToken(token: String) {
    Log.d(TAG, "A new push token was issued")
  }

  override fun onMessageReceived(message: RemoteMessage) {
    val sealed = message.data["sealed"] ?: return
    val payload = try {
      val keys = Push.keys(applicationContext)
      JSONObject(String(Sealed.open(Sealed.fromBase64url(sealed), keys.key, keys.public, keys.auth), Charsets.UTF_8))
    } catch (e: Exception) {
      Log.w(TAG, "A push could not be opened", e)
      return
    }
    // Reminders scheduled here that are no longer coming: nothing to show, and
    // so no title.
    if (payload.optString("kind") == "withdraw") {
      try {
        withdraw(payload.optJSONArray("withdraw"))
      } catch (e: Exception) {
        Log.w(TAG, "Reminders could not be withdrawn", e)
      }
      return
    }
    val title = payload.optString("title", "").ifBlank { return }
    val body = payload.optString("body", "").takeIf { it.isNotBlank() }
    val url = payload.optString("url", "").takeIf { it.isNotBlank() }
    val tag = payload.optString("tag", "").ifBlank { "jatayu-push" }
    val call = payload.optString("call", "").takeIf { it.isNotBlank() }
    // A reminder's moment: the app may have it scheduled, and it is shown once.
    val at = payload.optLong("at", 0)

    try {
      when (payload.optString("kind")) {
        "call" -> if (call != null) Ringer.ring(applicationContext, call, title, body, url)
        else -> {
          // The call that was ringing is over: it was not answered.
          if (call != null) Ringer.cancel(applicationContext, call)
          if (at > 0) {
            if (!Alarms.claim(applicationContext, tag, at)) return
            Alarms.drop(applicationContext, tag, at)
          }
          Notifications(applicationContext)
            .post(tag, title, body ?: Alarms.OPEN_WORDS, url, quiet = false)
        }
      }
    } catch (e: Exception) {
      Log.w(TAG, "A push could not be shown", e)
    }
  }

  /** Cancel and forget each scheduled reminder of `gone`: `{key, at}`. */
  private fun withdraw(gone: JSONArray?) {
    if (gone == null) return
    for (i in 0 until gone.length()) {
      val one = gone.optJSONObject(i) ?: continue
      Alarms.drop(applicationContext, one.optString("key"), one.optLong("at"))
    }
  }

  private companion object {
    const val TAG = "JatayuPush"
  }
}
