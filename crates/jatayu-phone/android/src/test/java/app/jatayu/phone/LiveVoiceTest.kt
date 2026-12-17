package app.jatayu.phone

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** What the live notification says for each phase, muted or not. */
class LiveVoiceTest {
  private fun state(phase: String, muted: Boolean = false) = LiveState(phase, muted, 1_000L)

  @Test
  fun everyPhaseHasItsWord() {
    assertEquals("Jatayu · Starting", LiveWords.title(state("starting")))
    assertEquals("Jatayu · Listening", LiveWords.title(state("listening")))
    assertEquals("Jatayu · Hearing you", LiveWords.title(state("hearing")))
    assertEquals("Jatayu · Thinking", LiveWords.title(state("thinking")))
    assertEquals("Jatayu · Speaking", LiveWords.title(state("speaking")))
    assertEquals("Jatayu · Waiting for you", LiveWords.title(state("waiting")))
    assertEquals("Jatayu · Paused", LiveWords.title(state("paused")))
  }

  @Test
  fun mutedReplacesTheWordWhateverThePhase() {
    for (phase in listOf("starting", "listening", "hearing", "thinking", "speaking", "waiting", "paused", "nonsense")) {
      assertEquals("Jatayu · Muted", LiveWords.title(state(phase, muted = true)))
    }
  }

  @Test
  fun anUnknownPhaseIsJustTheName() {
    assertNull(LiveWords.word("dancing"))
    assertEquals("Jatayu", LiveWords.title(state("dancing")))
    assertEquals("Jatayu", LiveWords.title(state("")))
  }

  @Test
  fun theFirstButtonUnmutesWhileMuted() {
    assertEquals(true, LiveWords.muteIsUnmute(state("listening", muted = true)))
    assertEquals(false, LiveWords.muteIsUnmute(state("listening")))
  }
}
