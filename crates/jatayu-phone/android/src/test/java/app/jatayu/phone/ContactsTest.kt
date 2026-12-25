package app.jatayu.phone

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ContactsTest {
  @Test
  fun aDateKeepsItsYearOnlyWhenItHasOne() {
    assertEquals("1984-03-09", ContactValues.day("1984-03-09"))
    assertEquals("1984-03-09", ContactValues.day("19840309"))
    assertEquals("1984-03-09", ContactValues.day("1984-03-09T00:00:00Z"))
    assertEquals("03-09", ContactValues.day("--03-09"))
    assertEquals("02-29", ContactValues.day("--0229"))
    assertEquals("03-09", ContactValues.day("1604-03-09"))
  }

  @Test
  fun aDateThatIsNoDateIsLeftOut() {
    assertNull(ContactValues.day("9 March"))
    assertNull(ContactValues.day("1984-13-01"))
    assertNull(ContactValues.day("--02-30"))
  }

  @Test
  fun aContactKeptOnlyHereIsTheSameOneUnderANewName() {
    val mum = ContactValues.personId("0r12-4F514F", "a1b2")
    assertEquals("a1b2:0r12", mum)
    assertEquals(mum, ContactValues.personId("0r12-2B4537412B", "a1b2"))
    assertNotEquals(mum, ContactValues.personId("0r12-4F514F", "c3d4"))
  }

  @Test
  fun aContactInAnAccountIsKnownByItsLookupKey() {
    for (key in listOf("3789i5f1a2b", "0r12-4F514F.3789i5f1a2b", "2059e..x")) {
      assertEquals(key, ContactValues.personId(key, "a1b2"))
    }
  }

  @Test
  fun aLongTextIsCutWithoutSplittingACharacter() {
    val face = "\uD83D\uDE00"
    assertEquals(face.repeat(500), ContactValues.clip(face.repeat(501)))
    assertEquals("Asha", ContactValues.clip("  Asha \n"))
  }
}
