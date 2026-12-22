package app.jatayu.phone

import android.text.InputType
import android.view.inputmethod.EditorInfo
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class KeyboardLayoutsTest {
  private val kinds = listOf(
    0,
    InputType.TYPE_CLASS_TEXT,
    InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS,
    InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI,
    InputType.TYPE_CLASS_NUMBER,
    InputType.TYPE_CLASS_PHONE,
    InputType.TYPE_CLASS_DATETIME,
  )

  @Test
  fun every_face_fills_its_rows_and_can_be_deleted_from_and_left() {
    for (type in kinds) for (layer in KeyLayer.values()) {
      val rows = KeyboardLayouts.rows(layer, type)
      assertEquals("$layer has four rows", 4, rows.size)
      for (row in rows) {
        val width = row.sumOf { it.width.toDouble() }
        // The second row of letters is nine keys, centred.
        assertTrue("$layer $type: $width", width == 10.0 || (layer == KeyLayer.LETTERS && width == 9.0))
      }
      val keys = rows.flatten()
      assertEquals(1, keys.count { it.kind == KeyKind.DELETE })
      assertEquals(1, keys.count { it.kind == KeyKind.ENTER })
      for (key in keys.filter { it.kind == KeyKind.LAYER }) assertTrue(key.layer != layer)
    }
  }

  @Test
  fun the_letters_are_all_there_with_the_digits_held_on_the_top_row() {
    val rows = KeyboardLayouts.rows(KeyLayer.LETTERS)
    val typed = rows.flatten().filter { it.kind == KeyKind.TEXT }.map { it.text }
    assertEquals(('a'..'z').map { it.toString() }.toSet(), typed.filter { it[0].isLetter() }.toSet())
    assertEquals("1234567890", rows[0].joinToString("") { it.held.orEmpty() })
  }

  @Test
  fun a_field_opens_on_the_keys_it_needs() {
    assertEquals(KeyLayer.LETTERS, KeyboardLayouts.first(InputType.TYPE_CLASS_TEXT))
    assertEquals(KeyLayer.DIGITS, KeyboardLayouts.first(InputType.TYPE_CLASS_PHONE))
    val email = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS
    assertEquals("@", KeyboardLayouts.rows(KeyLayer.LETTERS, email)[3][1].text)
    assertEquals(",", KeyboardLayouts.rows(KeyLayer.LETTERS, InputType.TYPE_CLASS_TEXT)[3][1].text)
  }

  @Test
  fun enter_starts_a_line_where_the_field_says_so() {
    val send = EditorInfo.IME_ACTION_SEND
    assertEquals(send, KeyboardLayouts.action(send))
    assertEquals(EditorInfo.IME_ACTION_NONE, KeyboardLayouts.action(send or EditorInfo.IME_FLAG_NO_ENTER_ACTION))
  }
}
