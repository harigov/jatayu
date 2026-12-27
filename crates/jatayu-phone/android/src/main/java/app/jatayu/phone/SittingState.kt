package app.jatayu.phone

import org.json.JSONObject
import java.time.Instant

/**
 * A session's cards as the app last sent them (`SittingCards`,
 * `jatayu-core/src/sitting/cards.rs`) and how far along them the lock screen
 * has got: `at`, the card shown, and `dismissed`, the step whose notification
 * was swiped away. Both are kept in the same object, so it is stored whole.
 *
 * The cards come from where the session stands, as if Done were pressed each
 * time, so moving along them is all a press does here; what it does to the
 * session is the app's, from the queue ([Sittings]). Nothing here touches
 * Android, so it is tested without it (`SittingStateTest`).
 */
class SittingState(val json: JSONObject) {
  private val at: Int get() = json.optInt("at")

  /** The card shown; null when there is nothing left but to finish. */
  val card: JSONObject? get() = json.optJSONArray("cards")?.optJSONObject(at)

  /** The number of the step shown, or -1 with none left. */
  val step: Int get() = card?.optInt("step", -1) ?: -1

  val sitting: String get() = json.optString("sitting")
  val rev: Int get() = json.optInt("rev")
  val startedAt: Long? get() = time("startedAt")
  val endsAt: Long? get() = time("endsAt")
  val paused: Boolean get() = !json.isNull("pausedAt")

  /** When the rest shown is over, if one is running. */
  val restEndsAt: Long? get() = if (!paused && card?.optBoolean("movesOn") == true) endsAt else null

  /** When the phone is to make itself heard: the end of a rest, or of a timed step. */
  val alarmAt: Long? get() = if (!paused && card?.isNull("alarm") == false) endsAt else null

  /** What it says then. */
  val alarmTitle: String? get() = card?.optJSONObject("alarm")?.optString("title")?.ifEmpty { null }

  /** Whether an alarm is heard; the person can turn sessions' sounds off. */
  val sound: Boolean get() = json.optBoolean("sound", true)

  /** Move on past rests whose time is up, the only thing that happens with nothing pressed. */
  fun settle(now: Long): Boolean {
    var moved = false
    while (true) {
      val end = restEndsAt ?: break
      if (end > now) break
      enter(at + 1, end)
      moved = true
    }
    return moved
  }

  /** `done`, `skip` or `more` on the step numbered [pressed]; false when that is not the one shown. */
  fun press(type: String, pressed: Int, seconds: Int, now: Long): Boolean {
    val shown = card ?: return false
    if (step != pressed) return false
    when (type) {
      "done" -> enter(at + 1, now)
      // With no card to go to, a skip leads past the last one.
      "skip" -> enter(shown.optInt("afterSkip", Int.MAX_VALUE), now)
      "more" -> {
        val end = endsAt ?: return false
        // A press resumes a paused session, its clock put off by the time away.
        val away = time("pausedAt")?.let { now - it } ?: 0L
        json.remove("pausedAt")
        keepEnd(maxOf(end + away, now) + seconds * 1000L)
      }
      else -> return false
    }
    return true
  }

  /** Be on the card at [index] from [since]: a rest's clock starts, and a timed step's. */
  private fun enter(index: Int, since: Long) {
    json.put("at", index)
    json.remove("pausedAt")
    json.remove("endsAt")
    json.remove("dismissed")
    val next = card ?: return
    // A set held for a time waits to be told, on the screen of the app.
    if (!next.isNull("seconds") && next.optString("kind") != "set") {
      keepEnd(since + next.optInt("seconds") * 1000L)
    }
  }

  private fun keepEnd(millis: Long) {
    json.put("endsAt", Instant.ofEpochMilli(millis).toString())
  }

  private fun time(key: String): Long? =
    if (json.isNull(key)) null else runCatching { Instant.parse(json.optString(key)).toEpochMilli() }.getOrNull()
}
