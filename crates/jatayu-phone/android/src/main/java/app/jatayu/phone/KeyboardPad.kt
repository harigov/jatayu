package app.jatayu.phone

import android.annotation.SuppressLint
import android.content.Context
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.drawable.Drawable
import android.os.Build
import android.os.SystemClock
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.view.accessibility.AccessibilityNodeInfo
import android.view.inputmethod.EditorInfo
import android.widget.Button
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/** The keyboard's colours: Gboard's. From Android 12 they are the phone's own
 *  palette, made from its wallpaper, at the tones Gboard takes them; before
 *  that, Gboard's plain light and dark. */
class KeyboardTheme(context: Context) {
  val dark = context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK ==
    Configuration.UI_MODE_NIGHT_YES
  val background: Int
  val key: Int
  val keyPressed: Int
  val special: Int
  val specialPressed: Int
  val enter: Int
  val accent: Int
  val onKey: Int
  val onSpecial: Int
  val onEnter: Int
  val onAccent: Int
  /** Hints on keys, and the bar's words. */
  val quiet: Int
  /** The bubble over a pressed key. */
  val bubble: Int

  init {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
      fun c(id: Int) = context.getColor(id)
      if (dark) {
        background = mix(c(android.R.color.system_neutral1_900), c(android.R.color.system_neutral1_800), 0.2f)
        key = mix(c(android.R.color.system_neutral1_800), c(android.R.color.system_neutral1_700), 0.18f)
        keyPressed = c(android.R.color.system_neutral1_600)
        special = c(android.R.color.system_accent2_700)
        specialPressed = c(android.R.color.system_accent2_600)
        accent = c(android.R.color.system_accent1_200)
        onKey = c(android.R.color.system_neutral1_100)
        onSpecial = c(android.R.color.system_accent2_100)
        onAccent = c(android.R.color.system_accent1_800)
        quiet = c(android.R.color.system_neutral2_200)
        bubble = c(android.R.color.system_neutral1_700)
      } else {
        background = mix(c(android.R.color.system_neutral1_50), c(android.R.color.system_neutral1_100), 0.2f)
        key = Color.WHITE
        keyPressed = c(android.R.color.system_neutral1_200)
        special = c(android.R.color.system_accent2_100)
        specialPressed = c(android.R.color.system_accent2_200)
        accent = c(android.R.color.system_accent1_600)
        onKey = c(android.R.color.system_neutral1_900)
        onSpecial = c(android.R.color.system_accent2_700)
        onAccent = Color.WHITE
        quiet = c(android.R.color.system_neutral2_700)
        bubble = Color.WHITE
      }
      enter = special
      onEnter = onSpecial
    } else if (dark) {
      background = 0xFF202124.toInt()
      key = 0xFF3C4043.toInt()
      keyPressed = 0xFF5F6368.toInt()
      special = 0xFF303134.toInt()
      specialPressed = 0xFF5F6368.toInt()
      accent = 0xFF8AB4F8.toInt()
      onKey = 0xFFE8EAED.toInt()
      onSpecial = 0xFFE8EAED.toInt()
      onAccent = 0xFF202124.toInt()
      enter = accent
      onEnter = onAccent
      quiet = 0xFF9AA0A6.toInt()
      bubble = 0xFF5F6368.toInt()
    } else {
      background = 0xFFE8EAED.toInt()
      key = Color.WHITE
      keyPressed = 0xFFDADCE0.toInt()
      special = 0xFFCDD0D6.toInt()
      specialPressed = 0xFFBDC1C6.toInt()
      accent = 0xFF1A73E8.toInt()
      onKey = 0xFF202124.toInt()
      onSpecial = 0xFF3C4043.toInt()
      onAccent = Color.WHITE
      enter = accent
      onEnter = onAccent
      quiet = 0xFF5F6368.toInt()
      bubble = Color.WHITE
    }
  }

  private fun mix(a: Int, b: Int, t: Float): Int = Color.rgb(
    (Color.red(a) + (Color.red(b) - Color.red(a)) * t).toInt(),
    (Color.green(a) + (Color.green(b) - Color.green(a)) * t).toInt(),
    (Color.blue(a) + (Color.blue(b) - Color.blue(a)) * t).toInt(),
  )
}

/** Whether letters are typed as capitals: not, for the next one, or until
 *  Shift is pressed again. */
enum class Shift { OFF, ONCE, LOCKED }

/** What pressing the keys asks for. */
interface KeyboardPadListener {
  fun onText(text: String)
  fun onDelete()
  fun onEnter()
  fun onGlobe()
  /** The cursor, dragged along the space bar: characters right, or left when
   *  negative. */
  fun onMoveCursor(by: Int)
}

/** The keys: one view for each, laid out from [KeyboardLayouts]. The pad takes
 *  every touch itself and gives it to the nearest key, so the gaps between
 *  keys type and two thumbs can overlap; the views draw, and are what a
 *  screen reader finds and presses. */
@SuppressLint("ViewConstructor")
class KeyboardPad(
  context: Context,
  private val theme: KeyboardTheme,
  private val listener: KeyboardPadListener,
) : ViewGroup(context) {
  private val density = resources.displayMetrics.density
  private val landscape =
    resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
  /** Gboard's rows grow with the phone's width: 50dp on a 360dp phone, 59 on
   *  a 411dp one. */
  private val rowHeight =
    dp(if (landscape) 42f else (resources.configuration.screenWidthDp * 0.141f).coerceIn(48f, 62f))
  private val gapX = dp(5f)
  private val gapY = rowHeight * (if (landscape) 0.14f else 0.205f)
  private val side = dp(2.2f)

  private var layer = KeyLayer.LETTERS
  private var inputType = 0
  private var action = EditorInfo.IME_ACTION_NONE
  private var secret = false
  private var rows: List<List<KeyView>> = emptyList()
  private var shift = Shift.OFF
  private var shiftAt = 0L
  /** Shift pressed for the next letter: the field's own wish waits for it. */
  private var shiftByHand = false

  /** One finger: the key it is on, and what it has already done. */
  private class Press(var key: KeyView, var x: Float, val downX: Float) {
    var spent = false
    var dragging = false
    var timer: Runnable? = null
    var bubble: String = ""

    fun types() = !dragging && when (key.spec.kind) {
      KeyKind.TEXT, KeyKind.SPACE, KeyKind.ENTER -> true
      else -> false
    }
  }

  private val presses = LinkedHashMap<Int, Press>()

  init {
    setWillNotDraw(true)
    // The bubble over the top row is drawn past this view's own top.
    clipChildren = false
    clipToPadding = false
    build()
  }

  private fun dp(value: Float): Float = value * density

  /** Get ready for a field: the face it opens with, what Enter does there, and
   *  whether pressed keys may be shown large (not in a password). */
  fun open(inputType: Int, imeOptions: Int, secret: Boolean) {
    this.inputType = inputType
    this.action = KeyboardLayouts.action(imeOptions)
    this.secret = secret
    layer = KeyboardLayouts.first(inputType)
    shift = Shift.OFF
    shiftByHand = false
    build()
  }

  /** The same field, begun again by its app: only what Enter does may have
   *  changed. The face, Shift and a key being pressed stay as they are. */
  fun again(imeOptions: Int) {
    val next = KeyboardLayouts.action(imeOptions)
    if (next == action) return
    action = next
    refresh()
  }

  /** Capitals for the next letter, or not, as the field asks at the cursor.
   *  Leaves caps lock alone. */
  fun autoShift(on: Boolean) {
    if (shift == Shift.LOCKED || shiftByHand) return
    val next = if (on) Shift.ONCE else Shift.OFF
    if (next != shift) {
      shift = next
      refresh()
    }
  }

  private fun build() {
    cancelPresses()
    removeAllViews()
    rows = KeyboardLayouts.rows(layer, inputType).map { row ->
      row.map { spec -> KeyView(context, spec).also { addView(it) } }
    }
    refresh()
    // At once, and not only when asked to: a finger may be coming down now.
    place()
    requestLayout()
  }

  private fun refresh() {
    for (key in rows.flatten()) key.show()
  }

  private fun shown(spec: KeySpec): String =
    if (spec.kind == KeyKind.TEXT && layer == KeyLayer.LETTERS && shift != Shift.OFF) spec.text.uppercase()
    else spec.text

  // ----- where the keys are -----------------------------------------------------

  override fun onMeasure(widthSpec: Int, heightSpec: Int) {
    val height = (rows.size * rowHeight + dp(4f)).toInt()
    setMeasuredDimension(MeasureSpec.getSize(widthSpec), height)
  }

  override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) = place()

  private fun place() {
    if (width == 0) return
    val unit = (width - 2 * side) / KeyboardLayouts.ROW
    rows.forEachIndexed { y, row ->
      var x = side + (KeyboardLayouts.ROW - row.sumOf { it.spec.width.toDouble() }.toFloat()) * unit / 2
      val top = y * rowHeight
      for (key in row) {
        val w = key.spec.width * unit
        key.layout(
          (x + gapX / 2).toInt(), (top + gapY / 2).toInt(),
          (x + w - gapX / 2).toInt(), (top + rowHeight - gapY / 2).toInt(),
        )
        x += w
      }
    }
  }

  /** The key under a touch: its row, then the nearest in it, so that a touch
   *  in a gap or past the end of a short row still types. */
  private fun keyAt(x: Float, y: Float): KeyView? {
    if (rows.isEmpty()) return null
    val row = rows[(y / rowHeight).toInt().coerceIn(0, rows.size - 1)]
    return row.minByOrNull { max(max(it.left - x, x - it.right), 0f) }
  }

  // ----- touch --------------------------------------------------------------------

  override fun onInterceptTouchEvent(event: MotionEvent): Boolean = true

  @SuppressLint("ClickableViewAccessibility")
  override fun onTouchEvent(event: MotionEvent): Boolean {
    when (event.actionMasked) {
      MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
        val i = event.actionIndex
        // A second finger finishes what the first was on: fast typing
        // overlaps, and what is typed must come out in the order pressed.
        for (press in presses.values.toList()) if (press.types()) finish(press)
        down(event.getPointerId(i), event.getX(i), event.getY(i))
      }
      MotionEvent.ACTION_MOVE -> for (i in 0 until event.pointerCount) {
        presses[event.getPointerId(i)]?.let { move(it, event.getX(i), event.getY(i)) }
      }
      MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
        presses.remove(event.getPointerId(event.actionIndex))?.let { finish(it) }
      }
      MotionEvent.ACTION_CANCEL -> cancelPresses()
    }
    return true
  }

  private fun down(pointer: Int, x: Float, y: Float) {
    val key = keyAt(x, y) ?: return
    val press = Press(key, x, x)
    presses[pointer] = press
    key.isPressed = true
    performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
    when (key.spec.kind) {
      KeyKind.DELETE -> {
        listener.onDelete()
        press.spent = true
        repeatDelete(press)
      }
      KeyKind.SHIFT -> {
        pressShift()
        press.spent = true
      }
      KeyKind.TEXT -> {
        press.bubble = shown(key.spec)
        key.spec.held?.let { held ->
          later(press, ViewConfiguration.getLongPressTimeout().toLong()) {
            press.bubble = held
            performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
            invalidateBubble()
          }
        }
        invalidateBubble()
      }
      else -> {}
    }
  }

  private fun repeatDelete(press: Press, wait: Long = 400) {
    later(press, wait) {
      listener.onDelete()
      repeatDelete(press, 50)
    }
  }

  private fun later(press: Press, wait: Long, run: () -> Unit) {
    press.timer?.let { removeCallbacks(it) }
    val timer = Runnable { run() }
    press.timer = timer
    postDelayed(timer, wait)
  }

  private fun move(press: Press, x: Float, y: Float) {
    if (press.spent) return
    when (press.key.spec.kind) {
      KeyKind.SPACE -> {
        val step = dp(9f)
        if (!press.dragging && abs(x - press.downX) < dp(16f)) return
        if (!press.dragging) {
          press.dragging = true
          press.x = x
        }
        val by = ((x - press.x) / step).toInt()
        if (by != 0) {
          press.x += by * step
          listener.onMoveCursor(by)
        }
      }
      KeyKind.TEXT -> {
        val next = keyAt(x, y) ?: return
        // A finger that slides on to another letter means that letter.
        if (next === press.key || next.spec.kind != KeyKind.TEXT) return
        press.timer?.let { removeCallbacks(it) }
        press.key.isPressed = false
        press.key = next
        next.isPressed = true
        press.bubble = shown(next.spec)
        invalidateBubble()
      }
      else -> {}
    }
  }

  private fun finish(press: Press) {
    press.timer?.let { removeCallbacks(it) }
    press.key.isPressed = false
    if (!press.spent) {
      press.spent = true
      if (!press.dragging) act(press.key, press.bubble)
    }
    press.bubble = ""
    invalidateBubble()
  }

  private fun cancelPresses() {
    for (press in presses.values) {
      press.timer?.let { removeCallbacks(it) }
      press.key.isPressed = false
    }
    presses.clear()
    invalidateBubble()
  }

  override fun onDetachedFromWindow() {
    cancelPresses()
    super.onDetachedFromWindow()
  }

  /** What a key does, once pressed and let go. */
  private fun act(key: KeyView, text: String) {
    when (key.spec.kind) {
      KeyKind.TEXT -> {
        listener.onText(text)
        shiftByHand = false
        if (shift == Shift.ONCE) {
          shift = Shift.OFF
          refresh()
        }
      }
      KeyKind.SPACE -> {
        listener.onText(" ")
        // As the phone's own keyboard does: a space after a symbol means the
        // person is back to words.
        if (layer == KeyLayer.SYMBOLS || layer == KeyLayer.MORE) turnTo(KeyLayer.LETTERS)
      }
      KeyKind.LAYER -> key.spec.layer?.let { turnTo(it) }
      KeyKind.ENTER -> listener.onEnter()
      KeyKind.GLOBE -> listener.onGlobe()
      KeyKind.SHIFT -> pressShift()
      KeyKind.DELETE -> listener.onDelete()
    }
  }

  private fun turnTo(next: KeyLayer) {
    layer = next
    build()
  }

  /** Once for the next letter, twice quickly for all of them, again for none. */
  private fun pressShift() {
    val now = SystemClock.uptimeMillis()
    shift = when {
      shift == Shift.LOCKED -> Shift.OFF
      now - shiftAt < ViewConfiguration.getDoubleTapTimeout() -> Shift.LOCKED
      shift == Shift.ONCE -> Shift.OFF
      else -> Shift.ONCE
    }
    shiftAt = now
    shiftByHand = shift == Shift.ONCE
    refresh()
  }

  // ----- the bubble over a pressed key ----------------------------------------------

  private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
  private val box = RectF()

  private fun invalidateBubble() {
    (parent as? View)?.invalidate()
  }

  /** Draw the pressed letters large, over the keys and whatever is above them.
   *  The keyboard's root calls it, in this view's coordinates. */
  fun drawBubbles(canvas: Canvas) {
    if (secret) return
    for (press in presses.values) {
      if (press.bubble.isEmpty()) continue
      val key = press.key
      val w = max(key.width.toFloat(), dp(38f)) + dp(8f)
      val h = dp(if (landscape) 40f else 52f)
      val x = (key.left + key.width / 2f - w / 2).coerceIn(dp(2f), max(dp(2f), width - w - dp(2f)))
      val bottom = key.top - dp(2f)
      box.set(x, bottom - h, x + w, bottom)
      paint.color = theme.bubble
      paint.setShadowLayer(dp(3f), 0f, dp(1f), 0x55000000)
      canvas.drawRoundRect(box, dp(10f), dp(10f), paint)
      paint.clearShadowLayer()
      paint.color = theme.onKey
      paint.textSize = sp(if (landscape) 24f else 30f)
      paint.textAlign = Paint.Align.CENTER
      paint.typeface = Typeface.DEFAULT
      canvas.drawText(press.bubble, box.centerX(), box.centerY() - (paint.ascent() + paint.descent()) / 2, paint)
    }
  }

  /** Text on keys keeps to the keys: it does not grow with the phone's font
   *  size, as Gboard's does not. */
  private fun sp(value: Float): Float = value * density

  // ----- one key ------------------------------------------------------------------

  private inner class KeyView(context: Context, val spec: KeySpec) : View(context) {
    private val ink = Paint(Paint.ANTI_ALIAS_FLAG)
    private val face = RectF()
    private var icon: Drawable? = null

    init {
      isClickable = true
      isFocusable = false
      importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_YES
    }

    /** Take the look the pad's state gives this key. */
    fun show() {
      val id = when (spec.kind) {
        KeyKind.SHIFT -> when (shift) {
          Shift.OFF -> R.drawable.jatayu_keyboard_shift
          Shift.ONCE -> R.drawable.jatayu_keyboard_shift_on
          Shift.LOCKED -> R.drawable.jatayu_keyboard_shift_lock
        }
        KeyKind.DELETE -> R.drawable.jatayu_keyboard_delete
        KeyKind.GLOBE -> R.drawable.jatayu_keyboard_globe
        KeyKind.ENTER -> when (action) {
          EditorInfo.IME_ACTION_SEARCH -> R.drawable.jatayu_keyboard_search
          EditorInfo.IME_ACTION_SEND -> R.drawable.jatayu_keyboard_send
          EditorInfo.IME_ACTION_GO, EditorInfo.IME_ACTION_NEXT -> R.drawable.jatayu_keyboard_next
          EditorInfo.IME_ACTION_DONE -> R.drawable.jatayu_keyboard_done
          else -> R.drawable.jatayu_keyboard_return
        }
        else -> 0
      }
      icon = if (id == 0) null else context.getDrawable(id)?.mutate()?.apply { setTint(inkColor()) }
      contentDescription = when (spec.kind) {
        KeyKind.TEXT -> shown(spec)
        KeyKind.SPACE -> "Space"
        KeyKind.DELETE -> "Delete"
        KeyKind.SHIFT -> when (shift) {
          Shift.OFF -> "Shift"
          Shift.ONCE -> "Shift, on"
          Shift.LOCKED -> "Caps lock, on"
        }
        KeyKind.GLOBE -> "Next keyboard"
        KeyKind.LAYER -> when (spec.layer) {
          KeyLayer.LETTERS -> "Letters"
          KeyLayer.MORE -> "More symbols"
          else -> "Symbols"
        }
        KeyKind.ENTER -> when (action) {
          EditorInfo.IME_ACTION_SEARCH -> "Search"
          EditorInfo.IME_ACTION_SEND -> "Send"
          EditorInfo.IME_ACTION_GO -> "Go"
          EditorInfo.IME_ACTION_NEXT -> "Next"
          EditorInfo.IME_ACTION_DONE -> "Done"
          else -> "Enter"
        }
      }
      invalidate()
    }

    private fun special() = when (spec.kind) {
      KeyKind.SHIFT, KeyKind.DELETE, KeyKind.LAYER -> true
      // The keys beside the space bar.
      KeyKind.TEXT -> spec.edge
      else -> false
    }

    private fun inkColor() = when {
      spec.kind == KeyKind.ENTER -> theme.onEnter
      special() -> theme.onSpecial
      else -> theme.onKey
    }

    override fun drawableStateChanged() {
      super.drawableStateChanged()
      invalidate()
    }

    override fun onInitializeAccessibilityNodeInfo(info: AccessibilityNodeInfo) {
      super.onInitializeAccessibilityNodeInfo(info)
      info.className = Button::class.java.name
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) info.isTextEntryKey = true
    }

    /** A screen reader's press; fingers go through the pad. */
    override fun performClick(): Boolean {
      super.performClick()
      act(this, shown(spec))
      return true
    }

    override fun onDraw(canvas: Canvas) {
      face.set(0f, 0f, width.toFloat(), height.toFloat())
      ink.color = when {
        spec.kind == KeyKind.ENTER -> if (isPressed) theme.specialPressed else theme.enter
        special() -> if (isPressed) theme.specialPressed else theme.special
        else -> if (isPressed) theme.keyPressed else theme.key
      }
      // Gboard rounds the two ends of the bottom row to pills and everything
      // else to a corner.
      val round = if (spec.pill) face.height() / 2 else dp(6.5f)
      canvas.drawRoundRect(face, round, round, ink)
      ink.color = inkColor()
      icon?.let {
        val s = (min(dp(if (spec.kind == KeyKind.GLOBE) 22f else 25f), face.height() * 0.62f) / 2).toInt()
        val cx = width / 2
        val cy = height / 2
        it.setBounds(cx - s, cy - s, cx + s, cy + s)
        it.draw(canvas)
        return
      }
      val text = if (spec.kind == KeyKind.SPACE) "" else shown(spec)
      ink.textAlign = Paint.Align.CENTER
      ink.typeface = if (text.length > 1) Typeface.create("sans-serif-medium", Typeface.NORMAL) else Typeface.DEFAULT
      ink.textSize = sp(if (text.length > 1) 15f else if (landscape) 21f else 24f)
      canvas.drawText(text, face.centerX(), face.centerY() - (ink.ascent() + ink.descent()) / 2, ink)
      spec.held?.let {
        ink.color = theme.quiet
        ink.typeface = Typeface.DEFAULT
        ink.textSize = sp(10.5f)
        ink.textAlign = Paint.Align.RIGHT
        canvas.drawText(it, face.right - dp(3f), face.top + dp(10.5f), ink)
      }
    }
  }
}
