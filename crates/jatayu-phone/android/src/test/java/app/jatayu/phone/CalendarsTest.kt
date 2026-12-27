package app.jatayu.phone

import android.provider.CalendarContract.Reminders
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CalendarsTest {
  private fun id(phone: String, row: Long, account: String) =
    CalendarValues.calendarId(phone, row, "com.google", account, account)

  @Test
  fun aCalendarIsKnownByItsPhoneItsRowAndItsAccount() {
    val one = id("a1b2", 3, "asha@example.com")
    assertEquals(one, id("a1b2", 3, "asha@example.com"))
    assertNotEquals(one, id("c3d4", 3, "asha@example.com"))
    assertNotEquals(one, id("a1b2", 3, "ravi@example.com"))
    assertTrue(Regex("a1b2:3:[0-9a-f]{8}").matches(one))
  }

  @Test
  fun anAllDayEventEndsTheDayBeforeThePhoneSaysItDoes() {
    val day = 86_400_000L
    assertEquals("1970-01-02" to "1970-01-02", CalendarValues.days(day, 2 * day))
    assertEquals("1970-01-02" to "1970-01-04", CalendarValues.days(day, 4 * day))
    assertEquals("1970-01-02" to "1970-01-02", CalendarValues.days(day, day))
  }

  @Test
  fun aUidFallsBackToWhatThePhoneHas() {
    assertEquals("u", CalendarValues.uid("u", "o", "s", 4L, 9))
    assertEquals("o", CalendarValues.uid(null, "o", "s", 4L, 9))
    assertEquals("s", CalendarValues.uid("", null, "s", null, 9))
    assertEquals("local-4", CalendarValues.uid(null, null, null, 4L, 9))
    assertEquals("local-9", CalendarValues.uid(null, null, null, null, 9))
  }

  @Test
  fun whatGoogleMakesItselfIsNotTheirOwn() {
    assertEquals("birthdays", CalendarValues.kind("addressbook#contacts@group.v.calendar.google.com"))
    assertEquals("subscribed", CalendarValues.kind("en.usa#holiday@group.v.calendar.google.com"))
    assertEquals("subscribed", CalendarValues.kind("x@import.calendar.google.com"))
    assertEquals("own", CalendarValues.kind("asha@example.com"))
  }

  @Test
  fun anAlertIsSecondsBeforeAndMailIsNotOne() {
    assertEquals(-600L, CalendarValues.alert(10, Reminders.METHOD_ALERT))
    assertEquals(0L, CalendarValues.alert(0, Reminders.METHOD_DEFAULT))
    assertNull(CalendarValues.alert(10, Reminders.METHOD_EMAIL))
    assertNull(CalendarValues.alert(10, Reminders.METHOD_SMS))
    assertNull(CalendarValues.alert(Reminders.MINUTES_DEFAULT, Reminders.METHOD_ALERT))
  }

  @Test
  fun aColorLosesItsAlpha() {
    assertEquals("#1badf8", CalendarValues.color(0xFF1BADF8.toInt()))
    assertEquals("#000001", CalendarValues.color(0xFF000001.toInt()))
  }
}
