package app.jatayu.phone

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log
import app.tauri.plugin.JSObject

/**
 * Receives the presses on the live notification's two buttons, Mute (or
 * Unmute) and End, and hands each to the app shell through the channel
 * `watchLive` left in [LiveVoice].
 *
 * It decides nothing and changes nothing itself: the shell mutes or ends the
 * conversation, then answers with a new `liveVoice` call, and only that
 * redraws the notification. So a press that finds no channel (the app was
 * closed, or never watched) is simply ignored, rather than showing a button
 * state that nothing backs.
 *
 * Not exported: the notification's pending intents name it explicitly, so no
 * other app can send it a press.
 */
class LiveVoiceReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    val action = when (intent.action) {
      MUTE -> "mute"
      END -> "end"
      else -> return
    }
    val channel = LiveVoice.channel ?: return
    try {
      channel.send(JSObject().put("action", action))
    } catch (e: Exception) {
      Log.w("Jatayu", "live: could not pass on a press", e)
    }
  }

  companion object {
    const val MUTE = "app.jatayu.phone.LIVE_MUTE"
    const val END = "app.jatayu.phone.LIVE_END"
  }
}
