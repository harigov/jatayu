package app.jatayu.phone

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.view.KeyEvent
import androidx.annotation.OptIn
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.IntentCompat
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.CommandButton
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaButtonReceiver
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionResult
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture

/**
 * Puts [AudioPlayer] on the lock screen, in the notification shade and under
 * the headset's buttons, and keeps the process running while it plays or has
 * not long been paused. The notification is Media3's own. It is not
 * [AudioService], which keeps a conversation or a reading in the page going.
 */
@OptIn(UnstableApi::class)
class PlayerService : MediaSessionService() {
  private var session: MediaSession? = null

  override fun onCreate() {
    super.onCreate()
    val player = AudioPlayer.of(this)
    val notification = DefaultMediaNotificationProvider.Builder(this)
      .setNotificationId(ONGOING_ID)
      .setChannelId(CHANNEL)
      .setChannelName(R.string.jatayu_phone_player_channel)
      .build()
    notification.setSmallIcon(R.drawable.jatayu_phone_notice)
    setMediaNotificationProvider(notification)
    val builder = MediaSession.Builder(this, player.forSystem()).setCallback(callback)
    packageManager.getLaunchIntentForPackage(packageName)?.let {
      builder.setSessionActivity(
        PendingIntent.getActivity(this, 0, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT),
      )
    }
    session = builder.build()
    player.service = this
    showButtons()
  }

  override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = session

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    val result = super.onStartCommand(intent, flags, startId)
    // Android starting it again after ending the process: nothing is loaded.
    if (intent == null && AudioPlayer.current?.item == null) stopSelf()
    return result
  }

  /** The skip buttons, and Next while there is something next. */
  fun showButtons() {
    val item = AudioPlayer.current?.item ?: return
    val buttons = mutableListOf(
      button(backIcon(item.skipBackMs), SKIP_BACK, R.string.jatayu_phone_player_back, CommandButton.SLOT_BACK),
      button(
        forwardIcon(item.skipForwardMs),
        SKIP_FORWARD,
        R.string.jatayu_phone_player_forward,
        CommandButton.SLOT_FORWARD,
      ),
    )
    if (item.hasNext) {
      buttons += button(CommandButton.ICON_NEXT, NEXT, R.string.jatayu_phone_player_next, CommandButton.SLOT_OVERFLOW)
    }
    session?.setMediaButtonPreferences(buttons)
  }

  // Media3 draws only buttons with a command of the app's own, so the skips
  // are asked for that way and passed to the player's own.
  private fun button(icon: Int, action: String, name: Int, slot: Int): CommandButton =
    CommandButton.Builder(icon)
      .setSessionCommand(SessionCommand(action, Bundle.EMPTY))
      .setDisplayName(getString(name))
      .setSlots(slot)
      .build()

  private fun backIcon(ms: Long): Int = when (ms) {
    5_000L -> CommandButton.ICON_SKIP_BACK_5
    10_000L -> CommandButton.ICON_SKIP_BACK_10
    15_000L -> CommandButton.ICON_SKIP_BACK_15
    30_000L -> CommandButton.ICON_SKIP_BACK_30
    else -> CommandButton.ICON_SKIP_BACK
  }

  private fun forwardIcon(ms: Long): Int = when (ms) {
    5_000L -> CommandButton.ICON_SKIP_FORWARD_5
    10_000L -> CommandButton.ICON_SKIP_FORWARD_10
    15_000L -> CommandButton.ICON_SKIP_FORWARD_15
    30_000L -> CommandButton.ICON_SKIP_FORWARD_30
    else -> CommandButton.ICON_SKIP_FORWARD
  }

  private val callback = object : MediaSession.Callback {
    /**
     * A headset's Next. Media3 leaves "next" out of what the session offers
     * while the skip buttons have its place, and the press is then dropped.
     */
    override fun onMediaButtonEvent(
      session: MediaSession,
      controllerInfo: MediaSession.ControllerInfo,
      intent: Intent,
    ): Boolean {
      val press = IntentCompat.getParcelableExtra(intent, Intent.EXTRA_KEY_EVENT, KeyEvent::class.java)
      if (press?.keyCode != KeyEvent.KEYCODE_MEDIA_NEXT) {
        return super.onMediaButtonEvent(session, controllerInfo, intent)
      }
      if (press.action == KeyEvent.ACTION_DOWN && press.repeatCount == 0) AudioPlayer.current?.next()
      return true
    }

    override fun onConnect(
      session: MediaSession,
      controller: MediaSession.ControllerInfo,
    ): MediaSession.ConnectionResult {
      // The service has to be exported for the system to reach it, and a
      // controller reads the title and picture of what is loaded: only this
      // app, and what the system trusts with media.
      if (controller.packageName != packageName && !controller.isTrusted) {
        return MediaSession.ConnectionResult.reject()
      }
      val commands = MediaSession.ConnectionResult.DEFAULT_SESSION_COMMANDS.buildUpon()
      for (action in listOf(SKIP_BACK, SKIP_FORWARD, NEXT)) {
        commands.add(SessionCommand(action, Bundle.EMPTY))
      }
      return MediaSession.ConnectionResult.AcceptedResultBuilder(session)
        .setAvailableSessionCommands(commands.build())
        .build()
    }

    override fun onCustomCommand(
      session: MediaSession,
      controller: MediaSession.ControllerInfo,
      customCommand: SessionCommand,
      args: Bundle,
    ): ListenableFuture<SessionResult> {
      val player: Player = session.player
      when (customCommand.customAction) {
        SKIP_BACK -> player.seekBack()
        SKIP_FORWARD -> player.seekForward()
        NEXT -> player.seekToNext()
      }
      return Futures.immediateFuture(SessionResult(SessionResult.RESULT_SUCCESS))
    }
  }

  /**
   * Media3 asks to leave the foreground ten minutes after a pause at the
   * latest. Stay in it for longer (see [AudioPlayer.keepsForeground]), but
   * only when already there: entering it from the background may be refused.
   */
  override fun onUpdateNotification(session: MediaSession, startInForegroundRequired: Boolean) {
    val stay = isPlaybackOngoing && AudioPlayer.current?.keepsForeground() == true
    super.onUpdateNotification(session, startInForegroundRequired || stay)
  }

  /** The time a paused player is kept in the foreground is over. */
  fun review() {
    session?.let { onUpdateNotification(it, false) }
  }

  /**
   * The app was swiped away. A paused player lets go; a playing one goes on.
   * Tauri ends the process when its activity is destroyed, and where it does
   * the sound stops with it, whatever is decided here.
   */
  override fun onTaskRemoved(rootIntent: Intent?) {
    val player = AudioPlayer.current
    if (player?.playing == true) return
    player?.letGo()
    stopSelf()
  }

  override fun onDestroy() {
    val player = AudioPlayer.current
    if (player?.service === this) player.service = null
    session?.release()
    session = null
    // A paused player's notification is no longer the service's own, and
    // would be left behind.
    NotificationManagerCompat.from(this).cancel(ONGOING_ID)
    super.onDestroy()
  }

  private companion object {
    const val CHANNEL = "jatayu.phone.player"
    const val ONGOING_ID = 7406
    const val SKIP_BACK = "app.jatayu.phone.SKIP_BACK"
    const val SKIP_FORWARD = "app.jatayu.phone.SKIP_FORWARD"
    const val NEXT = "app.jatayu.phone.NEXT"
  }
}

/**
 * A headset's Play while the service is stopped. Media3's receiver starts the
 * service in the foreground, which crashes the app unless a notification
 * follows; with nothing loaded none would, so then it is not started.
 */
@OptIn(UnstableApi::class)
class PlayerButtonReceiver : MediaButtonReceiver() {
  override fun shouldStartForegroundService(context: Context, intent: Intent): Boolean =
    AudioPlayer.current?.canResume() == true
}
