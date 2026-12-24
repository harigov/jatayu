package app.jatayu.phone

import android.Manifest
import android.annotation.SuppressLint
import android.app.KeyguardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.ColorStateList
import android.graphics.Canvas
import android.graphics.Typeface
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.inputmethodservice.InputMethodService
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.Settings
import android.text.InputType
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.ExtractedTextRequest
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import org.json.JSONObject
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/** Jatayu's own keyboard: voice dictation, contextual rewriting and read-only
 *  agentic text completion, over keys that look and behave as the phone's own
 *  do ([KeyboardPad]) and still type when the computer is out of reach.
 *
 *  The bar over the keys is where Gboard has its own: Ask and Rewrite at one
 *  end and the microphone at the other. When there is something to say -- why
 *  Jatayu cannot help here, what is being heard -- the words take the place of
 *  the buttons.
 *
 *  What is dictated goes in the field while it is being said, as composing text
 *  does, and the written-up text takes its place at the end. A request to Ask
 *  is only heard: its words stay in the bar. */
class JatayuKeyboardService : InputMethodService(), KeyboardPadListener {
  private val main = Handler(Looper.getMainLooper())
  private val io = CoroutineScope(SupervisorJob() + Dispatchers.IO)

  private lateinit var root: LinearLayout
  private lateinit var theme: KeyboardTheme
  private lateinit var pad: KeyboardPad
  private lateinit var message: TextView
  private lateinit var micButton: ImageView
  private lateinit var askButton: View
  private lateinit var rewriteButton: View
  private lateinit var undoButton: View
  private lateinit var previewBox: LinearLayout
  private lateinit var previewText: TextView
  private lateinit var insertButton: TextView
  private var uiReady = false

  private var config: KeyboardConnection? = null
  private var clientConfig: KeyboardConnection? = null
  private var client: KeyboardClient? = null
  private var lockedOrPrivate = false
  /** The field is nobody's business but the person's ([KeyboardPrivacy]). */
  private var inPrivate = false
  /** What the bar says, or empty to show its buttons. */
  private var statusLine = ""
  /** What touching those words does. */
  private var statusTap: (() -> Unit)? = null
  private val clearNotice = Runnable { setStatus("") }
  private var lastSpaceAt = 0L
  private var openedType = -1
  private var actionSignature = ""

  private var dictation: KeyboardDictation? = null
  private var dictationMode = ""
  private var dictationContext = ""
  private var dictationApp = ""
  private var recording = false
  private var audioThread: Thread? = null
  private var audioRecord: AudioRecord? = null
  private var recordingStop: AtomicBoolean? = null
  private var dictationSeq = 0

  /** Dictated words are in the field, composing: still to be changed. */
  private var inField = false
  private var inFieldText = ""
  /** A space, where they follow on from a word. */
  private var inFieldLead = ""
  /** What was selected, which they took the place of. */
  private var inFieldReplaced = ""
  /** The field has been seen to say where they are. Not every one does. */
  private var inFieldSeen = false
  /** The app began the field again, and they are ordinary text in it now. */
  private var inFieldPlain = false

  private var pendingText = ""
  private var pendingKind = ""
  private var pendingOriginal = ""
  private var pendingSelection = false
  private var undoLength = 0
  private var undoOriginal: String? = null
  private var undoText = ""
  private var undoSignature = ""

  override fun onCreateInputView(): View {
    theme = KeyboardTheme(this)
    root = object : LinearLayout(this) {
      // Over the bar as well as the keys: the top row's bubbles reach it.
      override fun dispatchDraw(canvas: Canvas) {
        super.dispatchDraw(canvas)
        canvas.save()
        canvas.translate(pad.left.toFloat(), pad.top.toFloat())
        pad.drawBubbles(canvas)
        canvas.restore()
      }
    }.apply {
      orientation = LinearLayout.VERTICAL
      setBackgroundColor(theme.background)
    }
    root.addView(makePreview())
    root.addView(makeBar(), LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(48)))
    pad = KeyboardPad(this, theme, this)
    root.addView(pad)
    clearOfNavigation()
    uiReady = true
    updateBar()
    return root
  }

  private fun makeBar(): View {
    // Only its icon: beside the other two its name would push the microphone
    // off a narrow phone.
    undoButton = ImageView(this).apply {
      setImageDrawable(sized(R.drawable.jatayu_keyboard_undo, 18))
      scaleType = ImageView.ScaleType.CENTER_INSIDE
      setPadding(dp(8), dp(8), dp(8), dp(8))
      background = pressable(rounded(theme.key, 17))
      contentDescription = "Undo"
      setOnClickListener { undo() }
    }
    askButton = chip(R.drawable.jatayu_keyboard_ask, "Ask") { toggleDictation(true) }
    rewriteButton = chip(R.drawable.jatayu_keyboard_rewrite, "Rewrite") { startRewrite() }
    message = TextView(this).apply {
      setTextColor(theme.quiet)
      textSize = 14f
      maxLines = 1
      gravity = Gravity.CENTER_VERTICAL
      setPadding(dp(9), 0, dp(4), 0)
      compoundDrawablePadding = dp(6)
      accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
      setOnClickListener { statusTap?.invoke() }
    }
    micButton = ImageView(this).apply {
      scaleType = ImageView.ScaleType.CENTER
      setOnClickListener { toggleDictation(false) }
    }
    return LinearLayout(this).apply {
      orientation = LinearLayout.HORIZONTAL
      gravity = Gravity.CENTER_VERTICAL
      setPadding(dp(5), 0, dp(5), 0)
      for (button in listOf(askButton, rewriteButton, undoButton)) {
        val wide = if (button === undoButton) dp(34) else ViewGroup.LayoutParams.WRAP_CONTENT
        addView(button, LinearLayout.LayoutParams(wide, dp(34)).apply { marginEnd = dp(8) })
      }
      addView(message, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f))
      addView(micButton, LinearLayout.LayoutParams(dp(36), dp(36)))
    }
  }

  private fun makePreview(): View {
    previewText = TextView(this).apply {
      setTextColor(theme.onKey)
      textSize = 16f
      maxLines = 4
      ellipsize = TextUtils.TruncateAt.END
      setPadding(dp(14), dp(12), dp(14), dp(4))
    }
    insertButton = wordButton("Insert", filled = true) { insertPending() }
    val cancel = wordButton("Cancel", filled = false) { clearPreview() }
    val actions = LinearLayout(this).apply {
      orientation = LinearLayout.HORIZONTAL
      gravity = Gravity.END
      setPadding(dp(8), 0, dp(8), dp(8))
      val size = { LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(40)) }
      addView(cancel, size())
      addView(insertButton, size().apply { marginStart = dp(4) })
    }
    previewBox = LinearLayout(this).apply {
      orientation = LinearLayout.VERTICAL
      visibility = View.GONE
      background = rounded(theme.key, 14)
      addView(previewText)
      addView(actions)
      layoutParams = LinearLayout.LayoutParams(
        ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT,
      ).apply { setMargins(dp(6), dp(6), dp(6), 0) }
    }
    return previewBox
  }

  /** Keep the keys clear of the system's own row underneath, and paint that
   *  row as the keyboard's. */
  private fun clearOfNavigation() {
    ViewCompat.setOnApplyWindowInsetsListener(root) { view, insets ->
      val bars = insets.getInsets(
        WindowInsetsCompat.Type.navigationBars() or WindowInsetsCompat.Type.displayCutout(),
      )
      // Under a keyboard the row holds the buttons that put it away and change
      // it, and is taller than the bar the insets speak of.
      val bottom = if (bars.bottom > 0) max(bars.bottom, dp(48)) else 0
      view.setPadding(bars.left, 0, bars.right, bottom)
      insets
    }
    window?.window?.let {
      @Suppress("DEPRECATION")
      it.navigationBarColor = theme.background
      WindowCompat.getInsetsController(it, root).isAppearanceLightNavigationBars = !theme.dark
    }
  }

  private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()

  private fun rounded(color: Int, radius: Int) = GradientDrawable().apply {
    setColor(color)
    cornerRadius = dp(radius).toFloat()
  }

  /** What marks Jatayu's own buttons off from the keys: the iPhone's
   *  `KeyboardGlint`, blue through violet to pink. */
  private val glint = intArrayOf(0xFF2980FA.toInt(), 0xFF8C5CF5.toInt(), 0xFFED4D99.toInt())

  /** A shape that shows a touch inside its own edge. */
  private fun pressable(shape: GradientDrawable) =
    RippleDrawable(ColorStateList.valueOf(theme.keyPressed), shape, null)

  private fun View.touchable() {
    val found = TypedValue()
    if (context.theme.resolveAttribute(
        android.R.attr.selectableItemBackgroundBorderless, found, true)) {
      foreground = ContextCompat.getDrawable(context, found.resourceId)
    }
  }

  /** A capsule of what the keys are made of. */
  private fun chip(icon: Int, label: String, run: () -> Unit): View = TextView(this).apply {
    text = label
    textSize = 14f
    typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
    setTextColor(theme.onKey)
    gravity = Gravity.CENTER_VERTICAL
    setPadding(dp(11), 0, dp(14), 0)
    compoundDrawablePadding = dp(6)
    setCompoundDrawables(sized(icon, 18), null, null, null)
    background = pressable(rounded(theme.key, 17))
    setOnClickListener { run() }
  }

  private fun sized(icon: Int, size: Int, tint: Int? = null): Drawable? =
    getDrawable(icon)?.mutate()?.apply {
      if (tint != null) setTint(tint)
      setBounds(0, 0, dp(size), dp(size))
    }

  private fun wordButton(label: String, filled: Boolean, run: () -> Unit) = TextView(this).apply {
    text = label
    textSize = 14f
    gravity = Gravity.CENTER
    setPadding(dp(18), 0, dp(18), 0)
    setTextColor(if (filled) theme.onAccent else theme.onSpecial)
    if (filled) background = rounded(theme.accent, 20)
    touchable()
    setOnClickListener { run() }
  }

  // ----- what the keys do ---------------------------------------------------------

  override fun onText(text: String) {
    typing()
    val ic = currentInputConnection ?: return
    if (text == " " && secondSpace()) {
      ic.beginBatchEdit()
      ic.deleteSurroundingText(1, 0)
      ic.commitText(". ", 1)
      ic.endBatchEdit()
      return
    }
    ic.commitText(text, 1)
  }

  /** Two spaces quickly after a word are a full stop, as on the phone's own
   *  keyboard. */
  private fun secondSpace(): Boolean {
    val type = editorInfo()?.inputType ?: 0
    if (type and InputType.TYPE_MASK_CLASS != InputType.TYPE_CLASS_TEXT) return false
    val now = SystemClock.uptimeMillis()
    val quick = now - lastSpaceAt < 1100
    lastSpaceAt = now
    if (!quick || lockedOrPrivate) return false
    val before = beforeCursor(2)
    if (before.length < 2 || before[1] != ' ') return false
    lastSpaceAt = 0
    return before[0].isLetterOrDigit() || before[0] in ")]\"'"
  }

  override fun onDelete() = deleteOne()

  override fun onEnter() = enter()

  override fun onGlobe() = globe()

  override fun onMoveCursor(by: Int) {
    typing()
    val ic = currentInputConnection ?: return
    val field = if (editorInfo()?.inputType == 0) null else ic.getExtractedText(ExtractedTextRequest(), 0)
    if (field == null) {
      // A terminal, a game: arrow keys are all it takes.
      repeat(abs(by)) {
        sendDownUpKeyEvents(if (by < 0) KeyEvent.KEYCODE_DPAD_LEFT else KeyEvent.KEYCODE_DPAD_RIGHT)
      }
      return
    }
    // Set, not walked there with arrow keys: past the end of the words those
    // take the person to the next field.
    val most = abs(by)
    val moved = if (by < 0) {
      val text = beforeCursor(most * 2)
      -(text.length - text.offsetByCodePoints(text.length, -min(most, text.codePointCount(0, text.length))))
    } else {
      val text = afterCursor(most * 2)
      text.offsetByCodePoints(0, min(most, text.codePointCount(0, text.length)))
    }
    val at = field.startOffset + (if (by < 0) field.selectionStart else field.selectionEnd) + moved
    if (moved != 0 && at >= 0) ic.setSelection(at, at)
  }

  override fun onUpdateSelection(
    oldStart: Int, oldEnd: Int, newStart: Int, newEnd: Int, candidatesStart: Int, candidatesEnd: Int,
  ) {
    super.onUpdateSelection(oldStart, oldEnd, newStart, newEnd, candidatesStart, candidatesEnd)
    followInField(newStart, newEnd, candidatesEnd)
    capitalise()
  }

  /** A capital where the field wants one: the start of a sentence, a name. */
  private fun capitalise() {
    if (!uiReady) return
    val type = editorInfo()?.inputType ?: 0
    pad.autoShift(type != 0 && (currentInputConnection?.getCursorCapsMode(type) ?: 0) != 0)
  }

  /** The keys and the field, never a full-screen editor in between. */
  override fun onEvaluateFullscreenMode(): Boolean = false

  private fun fieldSignature(): String =
    "${editorInfo()?.packageName.orEmpty()}:${editorInfo()?.inputType ?: 0}"

  override fun onStartInputView(info: EditorInfo?, restarting: Boolean) {
    super.onStartInputView(info, restarting)
    if (restarting && inField && info != null && !isPrivate(info) && fieldSignature() == actionSignature) {
      // The same field, begun again because its words changed: ours did.
      currentInputConnection?.finishComposingText()
      inFieldPlain = true
      inFieldSeen = false
      pad.again(info.imeOptions)
      return
    }
    cancelDictation()
    clearPreview()
    clearUndo()
    actionSignature = ""
    lastSpaceAt = 0
    val type = info?.inputType ?: 0
    // Some apps begin the same field again as its words change.
    if (restarting && type == openedType) pad.again(info?.imeOptions ?: 0)
    else pad.open(type, info?.imeOptions ?: 0, KeyboardPrivacy.isPassword(type))
    openedType = type
    capitalise()
    refreshStatus(info)
  }

  override fun onFinishInputView(finishingInput: Boolean) {
    cancelDictation()
    clearPreview()
    clearUndo()
    super.onFinishInputView(finishingInput)
  }

  private fun refreshStatus(info: EditorInfo?) {
    val loaded = KeyboardStore.load(this)
    if (loaded != clientConfig) {
      clientConfig = loaded
      client = loaded?.let { KeyboardClient(it) }
    }
    config = loaded
    val keyguard = getSystemService(Context.KEYGUARD_SERVICE) as? KeyguardManager
    val locked = keyguard?.isDeviceLocked == true || keyguard?.isKeyguardLocked == true
    inPrivate = !locked && info != null && isPrivate(info)
    lockedOrPrivate = locked || inPrivate
    when {
      locked -> setStatus("Unlock this phone to use Jatayu")
      inPrivate -> setStatus("Voice and Ask are off in private fields")
      config == null -> needsApp("Tap to open Jatayu and connect this keyboard")
      else -> {
        setStatus("")
        check(client ?: return)
      }
    }
  }

  /** Ask the computer whether it is there, and say so only if it is not. */
  private fun check(current: KeyboardClient) {
    io.launch {
      try {
        current.ping()
      } catch (e: KeyboardError) {
        main.post {
          if (current !== client || lockedOrPrivate || dictation != null) return@post
          problem(e)
        }
      }
    }
  }

  /** Say what the computer said no with. A token it no longer knows is
   *  forgotten, so that the app makes a new one the next time it opens. */
  private fun problem(e: KeyboardError) {
    when (e.code) {
      "unauthorized" -> {
        KeyboardStore.load(this)?.let { if (it == config) KeyboardStore.clear(this) }
        config = null
        if (!lockedOrPrivate) needsApp("Tap to open Jatayu and reconnect this keyboard")
      }
      "locked" -> notice("Unlock the vault on your computer")
      "network" -> notice("Can't reach your computer")
      else -> notice(e.message ?: "Can't reach your computer")
    }
  }

  private fun needsApp(text: String) = setStatus(text) {
    packageManager.getLaunchIntentForPackage(packageName)?.let {
      startActivity(it.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }
  }

  private fun isPrivate(info: EditorInfo): Boolean = KeyboardPrivacy.isPrivate(
    info.inputType, info.imeOptions, info.privateImeOptions, info.hintText, info.label, info.fieldName,
  )

  /** Show the bar's buttons, or what it has to say in their place. */
  private fun updateBar() {
    if (!uiReady) return
    val ready = !lockedOrPrivate && config != null
    val listening = dictation != null
    val buttons = ready && !listening && statusLine.isEmpty()
    fun View.show(on: Boolean) { visibility = if (on) View.VISIBLE else View.GONE }
    askButton.show(buttons)
    rewriteButton.show(buttons)
    undoButton.show(buttons && undoLength > 0)
    message.text = statusLine
    message.isClickable = statusTap != null
    message.setCompoundDrawables(
      if (inPrivate) sized(R.drawable.jatayu_keyboard_lock, 14, theme.quiet) else null, null, null, null,
    )
    // What is being heard is read at its end, where the new words are.
    message.ellipsize = if (listening) TextUtils.TruncateAt.START else TextUtils.TruncateAt.END
    micButton.show(ready)
    micButton.background = pressable(
      GradientDrawable().apply {
        shape = GradientDrawable.OVAL
        if (listening) {
          orientation = GradientDrawable.Orientation.TL_BR
          colors = glint
        } else {
          setColor(theme.key)
        }
      },
    )
    micButton.contentDescription = if (listening) "Stop" else "Dictate"
    micButton.setImageDrawable(
      getDrawable(if (listening) R.drawable.jatayu_keyboard_stop else R.drawable.jatayu_keyboard_mic),
    )
  }

  /** Say `text` in the bar until something else is said. */
  private fun setStatus(text: String, tap: (() -> Unit)? = null) {
    main.removeCallbacks(clearNotice)
    statusLine = text
    statusTap = tap
    updateBar()
  }

  /** Say `text` for a moment, then give the buttons back. */
  private fun notice(text: String) {
    // An answer that comes late must not cover why Jatayu is off here.
    if (lockedOrPrivate) return
    setStatus(text)
    main.postDelayed(clearNotice, 4000)
  }

  private fun editorInfo(): EditorInfo? = currentInputEditorInfo

  private fun beforeCursor(max: Int): String =
    currentInputConnection?.getTextBeforeCursor(max, 0)?.toString().orEmpty()

  private fun afterCursor(max: Int): String =
    currentInputConnection?.getTextAfterCursor(max, 0)?.toString().orEmpty()

  private fun selectedText(): String =
    currentInputConnection?.getSelectedText(0)?.toString().orEmpty()

  private fun editorContext(): String {
    val before = beforeCursor(1200).takeLast(1000)
    val selected = selectedText().take(2000)
    val after = afterCursor(1200).take(1000)
    return before + selected + after
  }

  private fun clearUndo() {
    undoLength = 0
    undoOriginal = null
    undoText = ""
    undoSignature = ""
    updateBar()
  }

  private fun toggleDictation(ask: Boolean) {
    if (dictation != null) {
      finishDictation()
      return
    }
    if (lockedOrPrivate || config == null) return
    if (ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO)
      != PackageManager.PERMISSION_GRANTED
    ) {
      setStatus("Tap to allow Jatayu the microphone") {
        startActivity(
          Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null))
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )
      }
      return
    }
    val current = client ?: return
    dictationMode = if (ask) "ask" else "dictate"
    dictationContext = editorContext()
    dictationApp = editorInfo()?.packageName.orEmpty()
    actionSignature = fieldSignature()
    settleInField()
    clearUndo()
    clearPreview()
    setStatus(if (ask) "Listening for your request…" else "Listening…")
    val seq = ++dictationSeq
    val session = current.dictate(object : KeyboardDictationListener {
      override fun onHeard(text: String) {
        main.post {
          if (seq != dictationSeq || dictation == null) return@post
          // Nothing after all, of what seemed to be something, is shown as that.
          if (dictationMode == "dictate" && (text.isNotBlank() || inField) && showInField(text)) return@post
          if (text.isNotBlank()) showLiveTranscript(text)
        }
      }

      override fun onEnded(text: String, reason: String) {
        main.post {
          if (seq != dictationSeq) return@post
          stopAudio()
          dictation = null
          if (reason == "cancelled" || reason == "failed") {
            settleInField()
            clearPreview()
            notice(if (reason == "failed") "Dictation failed" else "Cancelled")
            return@post
          }
          if (text.isBlank()) {
            finishInField("")
            clearPreview()
            notice("Nothing heard")
            return@post
          }
          val mode = dictationMode
          val context = dictationContext
          val app = dictationApp
          if (mode == "ask") {
            setStatus("Thinking…")
            io.launch { runAsk(text, context, app) }
          } else {
            setStatus("Writing it up…")
            io.launch { runDictateCleanup(text, context, app, seq) }
          }
        }
      }

      override fun onError(message: String, code: String) {
        main.post {
          if (seq != dictationSeq) return@post
          stopAudio()
          dictation = null
          settleInField()
          clearPreview()
          problem(KeyboardError(code, message))
        }
      }
    })
    dictation = session
    updateBar()
    startAudio(session)
  }

  @SuppressLint("MissingPermission")
  private fun startAudio(session: KeyboardDictation) {
    if (recording) return
    recording = true
    val stop = AtomicBoolean(false)
    recordingStop = stop
    val minBuffer = AudioRecord.getMinBufferSize(
      16000, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT,
    ).coerceAtLeast(3200)
    val record = try {
      AudioRecord(
        MediaRecorder.AudioSource.MIC,
        16000,
        AudioFormat.CHANNEL_IN_MONO,
        AudioFormat.ENCODING_PCM_16BIT,
        minBuffer * 2,
      )
    } catch (_: Exception) {
      noMicrophone()
      return
    }
    // Another app may hold it: the recorder is made, but never ready.
    if (record.state != AudioRecord.STATE_INITIALIZED) {
      record.release()
      noMicrophone()
      return
    }
    audioRecord = record
    audioThread = Thread {
      try {
        record.startRecording()
        val buffer = ShortArray(1600)
        while (!stop.get()) {
          val read = record.read(buffer, 0, buffer.size)
          if (read > 0) session.sendAudio(buffer.copyOf(read))
        }
      } catch (_: Exception) {
      } finally {
        try { record.stop() } catch (_: Exception) {}
        try { record.release() } catch (_: Exception) {}
      }
    }.also { it.start() }
  }

  private fun noMicrophone() {
    recording = false
    cancelDictation()
    notice("The microphone could not be opened")
  }

  private fun stopAudio() {
    recordingStop?.set(true)
    recordingStop = null
    recording = false
    audioThread?.interrupt()
    audioThread = null
    audioRecord = null
  }

  private fun finishDictation() {
    if (dictation == null) return
    stopAudio()
    dictation?.stop()
    setStatus("Finishing…")
  }

  private fun cancelDictation() {
    dictationSeq++
    val session = dictation
    dictation = null
    session?.cancel()
    stopAudio()
    settleInField()
    clearPreview()
    updateBar()
  }

  /** Show the words heard so far in the field, in place of those shown before.
   *  False when this is not the field they are for, or it takes no words that
   *  are still to change (a terminal, a game). */
  private fun showInField(heard: String): Boolean {
    if (lockedOrPrivate || fieldSignature() != actionSignature || editorInfo()?.inputType == 0) return false
    val ic = currentInputConnection ?: return false
    if (!inField) {
      val before = beforeCursor(1)
      val follows = before.isNotEmpty() && !before[0].isWhitespace() && before[0] !in "([{\"'“‘"
      inFieldLead = if (follows) " " else ""
      inFieldReplaced = selectedText()
      inFieldText = ""
      inFieldSeen = false
      inFieldPlain = false
      inField = true
    }
    val words = if (heard.isBlank()) "" else inFieldLead + heard
    if (words != inFieldText && !putInField(ic, words, false)) stopForCursor()
    return true
  }

  /** Put `words` in place of those shown, to stay or still to change. False
   *  when they are no longer where they were put. */
  private fun putInField(ic: InputConnection, words: String, stay: Boolean): Boolean {
    ic.beginBatchEdit()
    try {
      if (inFieldPlain && inFieldText.isNotEmpty()) {
        if (beforeCursor(inFieldText.length) != inFieldText) return false
        ic.deleteSurroundingText(inFieldText.length, 0)
      }
      inFieldPlain = false
      if (stay) ic.commitText(words, 1) else ic.setComposingText(words, 1)
      inFieldText = words
      return true
    } finally {
      ic.endBatchEdit()
    }
  }

  /** Somebody touched the field somewhere else, or it settled the words
   *  itself: putting them in again would write them twice. */
  private fun followInField(start: Int, end: Int, composingEnd: Int) {
    if (!inField || inFieldPlain || inFieldText.isEmpty()) return
    if (composingEnd >= 0) inFieldSeen = true
    if (inFieldSeen && (start != composingEnd || end != composingEnd)) stopForCursor()
  }

  private fun stopForCursor() {
    cancelDictation()
    notice("Stopped: the cursor moved")
  }

  /** Leave the words in the field as they are. Undo takes them out, and puts
   *  back what they took the place of. */
  private fun settleInField() {
    if (!inField) return
    inField = false
    currentInputConnection?.finishComposingText()
    undoInField()
  }

  private fun undoInField() {
    if (inFieldText.isNotEmpty()) {
      undoLength = inFieldText.length
      undoText = inFieldText
      undoOriginal = inFieldReplaced.ifEmpty { null }
      undoSignature = actionSignature
    }
    inFieldText = ""
  }

  /** Put `text` in the field in place of the words shown there. When it is
   *  empty, what they took the place of is put back. */
  private fun finishInField(text: String) {
    if (!inField) return
    val ic = currentInputConnection
    val same = !lockedOrPrivate && fieldSignature() == actionSignature
    // Said before the field answers that nothing is composing any more.
    inField = false
    val words = if (text.isEmpty()) inFieldReplaced else inFieldLead + text
    if (ic == null || !same || !putInField(ic, words, true)) ic?.finishComposingText()
    else if (text.isEmpty()) inFieldText = ""
    undoInField()
    setStatus("")
  }

  /** A key was pressed: the words shown are kept as they are, and what was
   *  still to come of them is not waited for. */
  private fun typing() {
    if (inField) {
      cancelDictation()
      setStatus("")
    }
    clearUndo()
  }

  private fun showLiveTranscript(text: String) = setStatus(text.takeLast(200))

  private fun runAsk(instruction: String, context: String, app: String) {
    val current = client ?: return
    try {
      val args = JSONObject()
        .put("text", instruction)
        .put("app", app)
        .put("context", context)
      val result = current.call("ask_assistant", args)
      val text = result.optString("result", "")
      main.post {
        if (text.isBlank()) notice("No answer came back") else showPreview(text, "ask", "", false)
      }
    } catch (e: KeyboardError) {
      main.post { problem(e) }
    }
  }

  private fun runDictateCleanup(transcript: String, context: String, app: String, seq: Int) {
    val current = client ?: return
    try {
      val args = JSONObject()
        .put("text", transcript)
        .put("app", app)
        .put("context", context)
        .put("clean", true)
      val result = current.call("dictate", args)
      val text = result.optString("result", transcript)
      main.post { showDictated(text.ifBlank { transcript }, seq) }
    } catch (e: KeyboardError) {
      // Keep what was heard rather than losing it when the computer refuses.
      main.post { showDictated(transcript, seq) }
    }
  }

  /** What was dictated, written up: in place of the words in the field, or to
   *  be put there when they could not be shown in it. */
  private fun showDictated(text: String, seq: Int) {
    if (seq != dictationSeq) return
    if (inField) finishInField(text) else showPreview(text, "dictate", "", false)
  }

  private fun startRewrite() {
    if (lockedOrPrivate || config == null) return
    val selected = selectedText()
    val before = beforeCursor(1000).takeLast(500)
    val target = if (selected.isNotEmpty()) selected else before
    if (target.isBlank()) {
      notice("Select some text, or put the cursor after it")
      return
    }
    actionSignature = fieldSignature()
    clearUndo()
    clearPreview()
    val context = editorContext()
    val app = editorInfo()?.packageName.orEmpty()
    setStatus("Rewriting…")
    io.launch {
      val current = client ?: return@launch
      try {
        val args = JSONObject()
          .put("text", target)
          .put("action", "improve")
          .put("app", app)
          .put("context", context)
        val result = current.call("rewrite_selection", args)
        val rewritten = result.optString("result", "")
        main.post {
          if (rewritten.isBlank()) notice("Nothing came back to insert")
          else showPreview(rewritten, "rewrite", target, selected.isNotEmpty())
        }
      } catch (e: KeyboardError) {
        main.post { problem(e) }
      }
    }
  }

  private fun showPreview(text: String, kind: String, original: String, selection: Boolean) {
    if (lockedOrPrivate || fieldSignature() != actionSignature) {
      notice("The field changed. Try again.")
      return
    }
    pendingText = text
    pendingKind = kind
    pendingOriginal = original
    pendingSelection = selection
    previewText.text = text
    previewBox.visibility = View.VISIBLE
    insertButton.text = if (kind == "rewrite") "Replace" else "Insert"
    setStatus("")
  }

  private fun clearPreview() {
    if (!uiReady) return
    pendingText = ""
    pendingKind = ""
    pendingOriginal = ""
    pendingSelection = false
    previewText.text = ""
    previewBox.visibility = View.GONE
  }

  private fun insertPending() {
    val ic = currentInputConnection ?: return
    val text = pendingText
    if (text.isBlank()) return
    if (lockedOrPrivate || fieldSignature() != actionSignature) {
      notice("The field changed. Try again.")
      clearPreview()
      return
    }
    if (pendingKind == "rewrite") {
      if (pendingSelection) {
        val selected = ic.getSelectedText(0)?.toString().orEmpty()
        if (selected != pendingOriginal) {
          notice("The selection changed. Try Rewrite again.")
          clearPreview()
          return
        }
        ic.commitText(text, 1)
      } else {
        val before = ic.getTextBeforeCursor(pendingOriginal.length + 4, 0)?.toString().orEmpty()
        if (!before.endsWith(pendingOriginal)) {
          notice("The text changed. Try Rewrite again.")
          clearPreview()
          return
        }
        ic.beginBatchEdit()
        ic.deleteSurroundingText(pendingOriginal.length, 0)
        ic.commitText(text, 1)
        ic.endBatchEdit()
      }
      undoOriginal = pendingOriginal
    } else {
      ic.commitText(text, 1)
      undoOriginal = null
    }
    undoLength = text.length
    undoText = text
    undoSignature = actionSignature
    pendingText = ""
    pendingKind = ""
    pendingOriginal = ""
    pendingSelection = false
    previewText.text = ""
    previewBox.visibility = View.GONE
    updateBar()
  }

  private fun undo() {
    if (undoLength <= 0) return
    val ic = currentInputConnection ?: return
    if (lockedOrPrivate || fieldSignature() != undoSignature) {
      clearUndo()
      return
    }
    val count = undoLength
    val before = ic.getTextBeforeCursor(count, 0)?.toString()
    if (before != undoText) {
      clearUndo()
      return
    }
    val original = undoOriginal
    clearUndo()
    ic.deleteSurroundingText(count, 0)
    if (!original.isNullOrEmpty()) ic.commitText(original, 1)
  }

  private fun deleteOne() {
    typing()
    val ic = currentInputConnection ?: return
    // A field with no type -- a terminal, a game -- takes key presses only.
    if (editorInfo()?.inputType == 0) {
      sendDownUpKeyEvents(KeyEvent.KEYCODE_DEL)
      return
    }
    val selected = ic.getSelectedText(0)
    if (!selected.isNullOrEmpty()) {
      ic.commitText("", 1)
    } else if (!ic.deleteSurroundingTextInCodePoints(1, 0)) {
      ic.sendKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DEL))
      ic.sendKeyEvent(KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_DEL))
    }
  }

  private fun enter() {
    typing()
    val info = editorInfo()
    val noAction = ((info?.imeOptions ?: 0) and EditorInfo.IME_FLAG_NO_ENTER_ACTION) != 0
    if (noAction || !sendDefaultEditorAction(true)) {
      val action = info?.imeOptions?.and(EditorInfo.IME_MASK_ACTION)
      if (!noAction && action != null && action != EditorInfo.IME_ACTION_NONE) {
        currentInputConnection?.performEditorAction(action)
      } else {
        currentInputConnection?.commitText("\n", 1)
      }
    }
  }

  private fun globe() {
    val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
    imm?.showInputMethodPicker()
  }

  override fun onDestroy() {
    main.removeCallbacks(clearNotice)
    cancelDictation()
    io.cancel()
    super.onDestroy()
  }
}
