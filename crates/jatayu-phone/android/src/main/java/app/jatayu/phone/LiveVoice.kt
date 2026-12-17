package app.jatayu.phone

import app.tauri.plugin.Channel

/**
 * What a conversation with the assistant is doing right now, as the app shell
 * last told the plugin through `liveVoice` (docs/plans/phone.md, "A
 * conversation shown live"): the phase it is in, whether the microphone is
 * muted, and when it began.
 *
 * It is the state only, never a word of the conversation: the notification
 * built from it is seen on the Lock Screen by whoever holds the phone.
 *
 * @property phase `starting`, `listening`, `hearing`, `thinking`, `speaking`,
 * `waiting` or `paused`; anything else is read as no phase at all ([LiveWords]).
 * @property muted nothing the person says is heard.
 * @property sinceMs when the conversation began, Unix milliseconds; the
 * notification's chronometer counts up from it by itself.
 */
data class LiveState(val phase: String, val muted: Boolean, val sinceMs: Long)

/**
 * The current [LiveState] and the channel its buttons answer through.
 *
 * Both are set from the plugin's thread and read from the service's and the
 * receiver's, so both are `@Volatile`; neither is persisted, because a
 * conversation does not survive its process. [AudioService] builds the live
 * notification whenever [state] is set, and the plain one when it is null, so
 * a state set while the service is not yet running is still honoured the
 * moment it goes into the foreground.
 */
object LiveVoice {
  /** The conversation as last reported; null when none is shown. */
  @Volatile
  var state: LiveState? = null

  /** Where the Mute and End presses go: the Rust side's channel (`watchLive`). Null until it is watched. */
  @Volatile
  var channel: Channel? = null
}

/**
 * What the live notification says. Pure functions, so they are tested
 * without Android ([LiveVoiceTest]); the words are the table in
 * docs/plans/phone.md, the same ones the iPhone's Live Activity shows.
 */
object LiveWords {
  /** The app's name, which leads the title. */
  const val NAME = "Jatayu"

  /** The word for a muted conversation, which replaces the phase's. */
  const val MUTED = "Muted"

  /**
   * The phase's word, or null for a phase this version does not know (the
   * shell may one day send a new one, and an old phone must not say
   * something wrong for it).
   */
  fun word(phase: String): String? = when (phase) {
    "starting" -> "Starting"
    "listening" -> "Listening"
    "hearing" -> "Hearing you"
    "thinking" -> "Thinking"
    "speaking" -> "Speaking"
    "waiting" -> "Waiting for you"
    "paused" -> "Paused"
    else -> null
  }

  /**
   * The notification's title: `Jatayu · Listening`. Muted overrides the
   * phase's word (`Jatayu · Muted`), as it does on the iPhone: the one thing
   * the person looking at the Lock Screen must not be wrong about is whether
   * they are being heard. An unknown phase is just `Jatayu`.
   */
  fun title(state: LiveState): String {
    val word = if (state.muted) MUTED else word(state.phase)
    return if (word == null) NAME else "$NAME · $word"
  }

  /** The label of the first button: what pressing it does, so `Unmute` while muted. */
  fun muteIsUnmute(state: LiveState): Boolean = state.muted
}
