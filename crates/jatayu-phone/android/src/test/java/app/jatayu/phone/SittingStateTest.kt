package app.jatayu.phone

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.Instant

/** How the Lock Screen moves along a session's cards with the app away. */
class SittingStateTest {
  private val start = Instant.parse("2026-12-28T18:00:00Z").toEpochMilli()

  private fun state() = SittingState(
    JSONObject(
      """
      {"sitting": "s", "startedAt": "2026-12-28T18:00:00Z", "pausedAt": null, "endsAt": null, "cards": [
        {"step": 5, "kind": "set", "seconds": null, "movesOn": false, "afterSkip": 2},
        {"step": 6, "kind": "rest", "seconds": 180, "movesOn": true, "afterSkip": 2},
        {"step": 7, "kind": "do", "seconds": 60, "movesOn": false, "afterSkip": 3},
        {"step": 8, "kind": "set", "seconds": 45, "movesOn": false, "afterSkip": 4}
      ]}
      """,
    ),
  )

  @Test
  fun aTimedStepWithWordsForItsEndSetsAnAlarmAndStaysWhereItIs() {
    val state = state()
    state.json.getJSONArray("cards").getJSONObject(2)
      .put("alarm", JSONObject().put("title", "Time\u2019s up").put("body", "1 of 2"))
    assertTrue(state.press("done", 5, 0, start))
    assertNull(state.alarmAt)
    assertTrue(state.settle(start + 180_000))
    assertEquals(start + 240_000, state.alarmAt)
    assertEquals("Time\u2019s up", state.alarmTitle)
    assertFalse(state.settle(start + 240_000))
    assertEquals(7, state.step)
  }

  @Test
  fun doneStartsTheRestAndItsEndMovesOn() {
    val state = state()
    assertTrue(state.press("done", 5, 0, start))
    assertEquals(6, state.step)
    assertEquals(start + 180_000, state.restEndsAt)
    assertFalse(state.settle(start + 179_000))
    assertTrue(state.settle(start + 200_000))
    assertEquals(7, state.step)
    // The timed step's clock ran from the end of the rest, and waits to be ended.
    assertEquals(start + 240_000, state.endsAt)
    assertNull(state.restEndsAt)
    assertFalse(state.settle(start + 900_000))
  }

  @Test
  fun skipGoesPastTheRestOfASkippedSet() {
    val state = state()
    assertTrue(state.press("skip", 5, 0, start))
    assertEquals(7, state.step)
  }

  @Test
  fun aSkipWithNoCardToGoToLeavesNothing() {
    val state = state()
    state.json.getJSONArray("cards").getJSONObject(0).put("afterSkip", JSONObject.NULL)
    assertTrue(state.press("skip", 5, 0, start))
    assertNull(state.card)
  }

  @Test
  fun aPressOnAStepNoLongerShownDoesNothing() {
    val state = state()
    state.press("done", 5, 0, start)
    assertFalse(state.press("done", 5, 0, start))
    assertEquals(6, state.step)
  }

  @Test
  fun moreAddsToTheClock() {
    val state = state()
    state.press("done", 5, 0, start)
    assertTrue(state.press("more", 6, 30, start + 10_000))
    assertEquals(start + 210_000, state.endsAt)
  }

  @Test
  fun aPressEndsAPauseWithTheClockPutOff() {
    val state = state()
    state.press("done", 5, 0, start)
    state.json.put("pausedAt", Instant.ofEpochMilli(start + 10_000).toString())
    assertNull(state.restEndsAt)
    assertTrue(state.press("more", 6, 30, start + 70_000))
    assertFalse(state.paused)
    assertEquals(start + 270_000, state.endsAt)
  }

  @Test
  fun aHeldSetWaitsAndTheLastCardLeavesNothing() {
    val state = state()
    state.press("skip", 5, 0, start)
    state.press("done", 7, 0, start)
    assertEquals(8, state.step)
    assertNull(state.endsAt)
    assertTrue(state.press("done", 8, 0, start))
    assertNull(state.card)
    assertEquals(-1, state.step)
  }
}
