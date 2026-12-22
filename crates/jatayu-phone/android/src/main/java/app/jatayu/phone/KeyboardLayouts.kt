package app.jatayu.phone

import android.text.InputType
import android.view.inputmethod.EditorInfo

/** What a key does. */
enum class KeyKind { TEXT, SHIFT, DELETE, SPACE, ENTER, GLOBE, LAYER }

/** The faces of the keyboard. */
enum class KeyLayer { LETTERS, SYMBOLS, MORE, DIGITS }

/** One key: what it does and types, how many tenths of the row it takes, and
 *  what holding it types instead. */
data class KeySpec(
  val kind: KeyKind,
  val text: String = "",
  val width: Float = 1f,
  val held: String? = null,
  val layer: KeyLayer? = null,
  /** Beside the space bar, and coloured as the keys that type nothing. */
  val edge: Boolean = false,
  /** At an end of the bottom row, and round. */
  val pill: Boolean = false,
)

/** Where every key is. The arrangement is Gboard's, key for key, so hands that
 *  know the phone's own keyboard already know this one; a change here should
 *  be checked against it. Nothing in this file draws or touches Android's
 *  views, so it is tested on the JVM. */
object KeyboardLayouts {
  /** The width every full row adds up to. */
  const val ROW = 10f

  private fun letters(row: String, held: String = ""): List<KeySpec> =
    row.mapIndexed { i, c -> KeySpec(KeyKind.TEXT, c.toString(), held = held.getOrNull(i)?.toString()) }

  private fun texts(vararg row: String, width: Float = 1f): List<KeySpec> =
    row.map { KeySpec(KeyKind.TEXT, it, width) }

  private fun layer(label: String, to: KeyLayer, width: Float = 1.5f) =
    KeySpec(KeyKind.LAYER, label, width, layer = to)

  private val delete = KeySpec(KeyKind.DELETE, width = 1.5f)

  /** The bottom row. `lead` is the key beside the layer key: a comma, or what
   *  the field is likely to need there. */
  private fun bottom(to: KeySpec, lead: String) = listOf(
    to.copy(pill = true),
    KeySpec(KeyKind.TEXT, lead, edge = true),
    KeySpec(KeyKind.GLOBE),
    KeySpec(KeyKind.SPACE, " ", 4f),
    KeySpec(KeyKind.TEXT, ".", edge = true),
    KeySpec(KeyKind.ENTER, width = 1.5f, pill = true),
  )

  /** The rows of `layer`, for a field of `inputType` (`EditorInfo.inputType`). */
  fun rows(layer: KeyLayer, inputType: Int = 0): List<List<KeySpec>> = when (layer) {
    KeyLayer.LETTERS -> listOf(
      letters("qwertyuiop", held = "1234567890"),
      letters("asdfghjkl"),
      listOf(KeySpec(KeyKind.SHIFT, width = 1.5f)) + letters("zxcvbnm") + delete,
      bottom(layer("?123", KeyLayer.SYMBOLS), lead(inputType)),
    )
    KeyLayer.SYMBOLS -> listOf(
      texts("1", "2", "3", "4", "5", "6", "7", "8", "9", "0"),
      texts("@", "#", "$", "_", "&", "-", "+", "(", ")", "/"),
      listOf(layer("=\\<", KeyLayer.MORE)) + texts("*", "\"", "'", ":", ";", "!", "?") + delete,
      bottom(layer("ABC", KeyLayer.LETTERS), ","),
    )
    KeyLayer.MORE -> listOf(
      texts("~", "`", "|", "•", "√", "π", "÷", "×", "§", "∆"),
      texts("£", "¢", "€", "¥", "^", "°", "=", "{", "}", "\\"),
      listOf(layer("?123", KeyLayer.SYMBOLS)) + texts("%", "©", "®", "™", "✓", "[", "]") + delete,
      bottom(layer("ABC", KeyLayer.LETTERS), "<").map { if (it.text == ".") it.copy(text = ">") else it },
    )
    KeyLayer.DIGITS -> digits(inputType)
  }

  /** The pad for number, phone and date fields: three columns of digits and
   *  one for what goes between them. */
  private fun digits(inputType: Int): List<List<KeySpec>> {
    val (side, low) = when (inputType and InputType.TYPE_MASK_CLASS) {
      InputType.TYPE_CLASS_PHONE -> listOf("-", "+") to listOf("*", "0", "#")
      InputType.TYPE_CLASS_DATETIME -> listOf("/", ":") to listOf("-", "0", ".")
      else -> listOf("-", " ") to listOf(",", "0", ".")
    }
    fun wide(vararg row: String) = texts(*row, width = 2.5f)
    return listOf(
      wide("1", "2", "3", side[0]),
      wide("4", "5", "6") +
        if (side[1] == " ") KeySpec(KeyKind.SPACE, " ", 2.5f) else KeySpec(KeyKind.TEXT, side[1], 2.5f),
      wide("7", "8", "9") + delete.copy(width = 2.5f),
      wide(*low.toTypedArray()) + KeySpec(KeyKind.ENTER, width = 2.5f),
    )
  }

  private fun lead(inputType: Int): String {
    if (inputType and InputType.TYPE_MASK_CLASS != InputType.TYPE_CLASS_TEXT) return ","
    return when (inputType and InputType.TYPE_MASK_VARIATION) {
      InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS,
      InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS -> "@"
      InputType.TYPE_TEXT_VARIATION_URI -> "/"
      else -> ","
    }
  }

  /** The face a field opens with. */
  fun first(inputType: Int): KeyLayer = when (inputType and InputType.TYPE_MASK_CLASS) {
    InputType.TYPE_CLASS_NUMBER, InputType.TYPE_CLASS_PHONE, InputType.TYPE_CLASS_DATETIME -> KeyLayer.DIGITS
    else -> KeyLayer.LETTERS
  }

  /** What Enter does in a field, as an `EditorInfo.IME_ACTION_*`:
   *  `IME_ACTION_NONE` where it starts a new line. */
  fun action(imeOptions: Int): Int =
    if (imeOptions and EditorInfo.IME_FLAG_NO_ENTER_ACTION != 0) EditorInfo.IME_ACTION_NONE
    else imeOptions and EditorInfo.IME_MASK_ACTION
}
