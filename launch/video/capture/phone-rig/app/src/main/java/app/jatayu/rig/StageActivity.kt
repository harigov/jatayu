package app.jatayu.rig

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Bundle
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.util.Base64
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import app.jatayu.phone.R
import org.json.JSONObject

/** The app the keyboard is up over: a plain messaging app of no brand, a
 *  letter being written, or a page to sign in on. What it shows is JSON in
 *  base64, in the extra `scene`:
 *
 *    { kind: 'messages', name, note, day, messages: [{ me, text }], field, select: [from, to] }
 *    { kind: 'mail', title, to, subject, field, select }
 *    { kind: 'signin', title, email, focus: 'email' | 'password' }
 *
 *  A scene of the kind already up changes what it names and leaves the rest,
 *  the field and the keyboard with it. */
class StageActivity : Activity() {
  private val ink = 0xFF1E1D1B.toInt()
  private val quiet = 0xFF6D6963.toInt()
  private val line = 0xFFE7E4DF.toInt()
  private val accent = 0xFF2F6B5E.toInt()
  private val mine = 0xFFDCEBE6.toInt()
  private val theirs = 0xFFF1F0ED.toInt()

  private var kind = ""
  private lateinit var root: LinearLayout
  private lateinit var title: TextView
  private lateinit var note: TextView
  private lateinit var face: TextView
  private lateinit var list: LinearLayout
  private lateinit var scroll: ScrollView
  private lateinit var send: ImageView
  private lateinit var to: TextView
  private lateinit var subject: TextView
  private var field: Field? = null
  private var secret: Field? = null

  override fun onCreate(saved: Bundle?) {
    super.onCreate(saved)
    WindowCompat.setDecorFitsSystemWindows(window, false)
    root = column().apply { setBackgroundColor(Color.WHITE) }
    ViewCompat.setOnApplyWindowInsetsListener(root) { view, insets ->
      val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.ime())
      view.setPadding(0, bars.top, 0, bars.bottom)
      insets
    }
    setContentView(root)
    show(intent)
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    show(intent)
  }

  private fun show(intent: Intent) {
    val given = intent.getStringExtra("scene")
    val scene = if (given == null) JSONObject().put("kind", "messages")
    else JSONObject(String(Base64.decode(given, Base64.DEFAULT)))
    val wanted = scene.optString("kind", "messages")
    if (wanted != kind) {
      kind = wanted
      root.removeAllViews()
      field = null
      secret = null
      when (kind) {
        "mail" -> mail()
        "signin" -> signIn()
        else -> messages()
      }
    }
    if (scene.has("messages")) {
      list.removeAllViews()
      scene.optString("day").takeIf { it.isNotEmpty() }?.let { day(it) }
      val all = scene.getJSONArray("messages")
      for (i in 0 until all.length()) all.getJSONObject(i).let { bubble(it.getString("text"), it.optBoolean("me")) }
    }
    for ((key, view) in listOf("name" to "title", "title" to "title", "note" to "note", "to" to "to", "subject" to "subject", "email" to "email")) {
      if (!scene.has(key)) continue
      val text = scene.getString(key)
      when (view) {
        "title" -> title.text = text
        "note" -> { note.text = text; note.visibility = if (text.isEmpty()) View.GONE else View.VISIBLE }
        "to" -> to.text = text
        "subject" -> subject.text = text
        "email" -> field?.setText(text)
      }
      if (key == "name") face.text = text.take(1)
    }
    if (kind != "signin" && scene.has("field")) field?.put(scene.getString("field"))
    scene.optJSONArray("select")?.let { field?.setSelection(it.getInt(0), it.getInt(1)) }
    val focus = if (scene.optString("focus") == "password") secret else field
    focus?.let { f ->
      f.requestFocus()
      f.post { getSystemService(InputMethodManager::class.java).showSoftInput(f, 0) }
    }
    down()
  }

  // ----- the screens ------------------------------------------------------------

  private fun messages() {
    face = TextView(this).apply {
      gravity = Gravity.CENTER
      textSize = 17f
      typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
      setTextColor(accent)
      background = shape(mine, 20f)
    }
    title = words(18f, ink, "sans-serif-medium")
    note = words(13f, quiet).apply { visibility = View.GONE }
    root.addView(row().apply {
      setPadding(dp(6f), dp(6f), dp(6f), dp(8f))
      addView(icon(R.drawable.stage_back, ink))
      addView(face, box(dp(40f), dp(40f)).apply { marginStart = dp(4f); marginEnd = dp(12f) })
      addView(column().apply { addView(title); addView(note) }, box(0, WRAP_CONTENT, 1f))
      addView(icon(R.drawable.stage_more, quiet))
    })
    rule()
    list = column().apply {
      gravity = Gravity.BOTTOM
      setPadding(dp(14f), dp(12f), dp(14f), dp(10f))
    }
    scroll = ScrollView(this).apply {
      isFillViewport = true
      isVerticalScrollBarEnabled = false
      addView(list, MATCH_PARENT, WRAP_CONTENT)
      addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> down() }
    }
    root.addView(scroll, box(MATCH_PARENT, 0, 1f))
    send = icon(R.drawable.stage_send, Color.WHITE).apply {
      contentDescription = "Send message"
      setPadding(dp(12f), dp(12f), dp(10f), dp(12f))
      setOnClickListener { sendIt() }
    }
    field = field(InputType.TYPE_TEXT_FLAG_CAP_SENTENCES or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_AUTO_CORRECT).apply {
      id = R.id.field
      hint = "Message"
      maxLines = 6
      background = shape(theirs, 23f)
      setPadding(dp(18f), dp(11f), dp(18f), dp(12f))
      addTextChangedListener(object : TextWatcher {
        override fun afterTextChanged(text: Editable) = ready()
        override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
        override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
      })
    }
    root.addView(row().apply {
      gravity = Gravity.BOTTOM
      setPadding(dp(12f), dp(6f), dp(10f), dp(10f))
      addView(field, box(0, WRAP_CONTENT, 1f))
      addView(send, box(dp(46f), dp(46f)).apply { marginStart = dp(8f) })
    })
    ready()
  }

  private fun mail() {
    title = words(20f, ink, "sans-serif-medium").apply { text = "New message" }
    root.addView(row().apply {
      setPadding(dp(6f), dp(6f), dp(8f), dp(6f))
      addView(icon(R.drawable.stage_back, ink))
      addView(title, box(0, WRAP_CONTENT, 1f).apply { marginStart = dp(8f) })
      addView(icon(R.drawable.stage_send, accent))
    })
    to = words(16f, ink)
    subject = words(16f, ink, "sans-serif-medium")
    for ((name, view) in listOf("To" to to, "Subject" to subject)) {
      root.addView(row().apply {
        setPadding(dp(20f), dp(13f), dp(20f), dp(13f))
        addView(words(16f, quiet).apply { text = name }, box(dp(72f), WRAP_CONTENT))
        addView(view, box(0, WRAP_CONTENT, 1f))
      })
      rule()
    }
    field = field(InputType.TYPE_TEXT_FLAG_CAP_SENTENCES or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_AUTO_CORRECT).apply {
      id = R.id.field
      hint = "Write your message"
      background = null
      gravity = Gravity.TOP
      setLineSpacing(0f, 1.16f)
      setPadding(dp(20f), dp(16f), dp(20f), dp(16f))
    }
    root.addView(field, box(MATCH_PARENT, 0, 1f))
  }

  private fun signIn() {
    title = words(26f, ink, "sans-serif-medium").apply {
      text = "Sign in"
      setPadding(dp(24f), dp(56f), dp(24f), dp(20f))
    }
    root.addView(title)
    field = field(InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS).apply { hint = "Email" }
    secret = field(InputType.TYPE_TEXT_VARIATION_PASSWORD).apply { hint = "Password" }
    for ((view, name) in listOf(field!! to R.id.field, secret!! to R.id.secret)) {
      view.id = name
      view.setSingleLine()
      view.background = shape(Color.WHITE, 12f).apply { setStroke(dp(1.2f), 0xFFC9C5BE.toInt()) }
      view.setPadding(dp(16f), dp(15f), dp(16f), dp(15f))
      root.addView(view, box(MATCH_PARENT, WRAP_CONTENT).apply { setMargins(dp(24f), 0, dp(24f), dp(14f)) })
    }
    // Android sets a password's hint in a typewriter's letters.
    secret!!.typeface = Typeface.DEFAULT
    root.addView(words(16f, Color.WHITE, "sans-serif-medium").apply {
      text = "Sign in"
      gravity = Gravity.CENTER
      background = shape(accent, 25f)
    }, box(MATCH_PARENT, dp(50f)).apply { setMargins(dp(24f), dp(6f), dp(24f), 0) })
  }

  // ----- what the messaging app does ----------------------------------------------

  private fun ready() {
    send.background = shape(if (field?.text.isNullOrBlank()) 0xFFC7C3BC.toInt() else accent, 23f)
  }

  private fun sendIt() {
    val text = field?.text?.toString()?.trim().orEmpty()
    if (text.isEmpty()) return
    bubble(text, true)
    field?.setText("")
    down()
  }

  private fun day(text: String) = list.addView(
    words(13f, quiet).apply { this.text = text; gravity = Gravity.CENTER },
    box(MATCH_PARENT, WRAP_CONTENT).apply { setMargins(0, dp(4f), 0, dp(8f)) },
  )

  private fun bubble(text: String, me: Boolean) = list.addView(
    words(16f, ink).apply {
      this.text = text
      maxWidth = (resources.displayMetrics.widthPixels * 0.76f).toInt()
      setLineSpacing(0f, 1.08f)
      setPadding(dp(15f), dp(9f), dp(15f), dp(10f))
      background = shape(if (me) mine else theirs, 19f)
    },
    LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
      gravity = if (me) Gravity.END else Gravity.START
      topMargin = dp(6f)
    },
  )

  private fun down() {
    if (kind == "messages") scroll.post { scroll.scrollTo(0, list.height) }
  }

  // ----- parts --------------------------------------------------------------------

  private fun dp(value: Float) = (value * resources.displayMetrics.density + 0.5f).toInt()
  private fun column() = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
  private fun row() = LinearLayout(this).apply { gravity = Gravity.CENTER_VERTICAL }
  private fun box(w: Int, h: Int, weight: Float = 0f) = LinearLayout.LayoutParams(w, h, weight)
  private fun rule() = root.addView(View(this).apply { setBackgroundColor(line) }, MATCH_PARENT, dp(1f))

  private fun shape(color: Int, radius: Float) = GradientDrawable().apply {
    setColor(color)
    cornerRadius = dp(radius).toFloat()
  }

  private fun words(size: Float, color: Int, font: String? = null) = TextView(this).apply {
    textSize = size
    setTextColor(color)
    if (font != null) typeface = Typeface.create(font, Typeface.NORMAL)
  }

  private fun icon(id: Int, color: Int) = ImageView(this).apply {
    setImageDrawable(getDrawable(id)?.mutate()?.apply { setTint(color) })
    setPadding(dp(10f), dp(10f), dp(10f), dp(10f))
    layoutParams = LinearLayout.LayoutParams(dp(44f), dp(44f))
  }

  private fun field(type: Int) = Field(this).apply {
    inputType = InputType.TYPE_CLASS_TEXT or type
    textSize = 17f
    setTextColor(ink)
    setHintTextColor(0xFF8D8983.toInt())
    highlightColor = 0xFFBFDCD3.toInt()
    caret = accent
  }
}

/** A text field whose caret stands still: in a film made of still pictures a
 *  blinking one is there in some and not in others. */
class Field(context: Context) : EditText(context) {
  var caret = Color.BLACK
  private val paint = Paint()

  init {
    isCursorVisible = false
    importantForAutofill = IMPORTANT_FOR_AUTOFILL_NO
  }

  /** What is in it now, as if typed, with the cursor after it. */
  fun put(words: String) {
    setText(words)
    setSelection(text.length)
  }

  /** No spelling checker's red lines under names. */
  override fun isSuggestionsEnabled() = false

  override fun onDraw(canvas: Canvas) {
    super.onDraw(canvas)
    val at = selectionStart
    val lines = layout ?: return
    if (!isFocused || at < 0 || at != selectionEnd) return
    val line = lines.getLineForOffset(at)
    val thick = resources.displayMetrics.density * 2
    // Clear of the hint's first letter.
    val x = compoundPaddingLeft + lines.getPrimaryHorizontal(at) - (if (text.isEmpty()) thick * 1.5f else 0f)
    paint.color = caret
    canvas.drawRect(x, extendedPaddingTop + lines.getLineTop(line).toFloat(), x + thick,
      extendedPaddingTop + lines.getLineBottom(line).toFloat(), paint)
  }
}
