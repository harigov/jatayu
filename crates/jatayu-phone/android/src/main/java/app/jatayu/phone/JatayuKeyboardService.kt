package app.jatayu.phone

import android.Manifest
import android.annotation.SuppressLint
import android.app.KeyguardManager
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.Typeface
import android.inputmethodservice.InputMethodService
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.text.InputType
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.content.ContextCompat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import org.json.JSONObject
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.min

/** Jatayu's own keyboard: voice dictation, contextual rewriting and read-only
 *  agentic text completion, in a compact QWERTY that still types when the
 *  computer is out of reach. */
class JatayuKeyboardService : InputMethodService() {
  private val main = Handler(Looper.getMainLooper())
  private val io = CoroutineScope(SupervisorJob() + Dispatchers.IO)

  private lateinit var root: LinearLayout
  private lateinit var status: TextView
  private lateinit var dictateButton: Button
  private lateinit var askButton: Button
  private lateinit var rewriteButton: Button
  private lateinit var undoButton: Button
  private lateinit var previewBox: LinearLayout
  private lateinit var previewText: TextView
  private lateinit var insertButton: Button
  private lateinit var cancelButton: Button
  private val letterKeys = mutableListOf<Pair<Button, String>>()
  private var shift = false
  private var uiReady = false

  private var config: KeyboardConnection? = null
  private var clientConfig: KeyboardConnection? = null
  private var client: KeyboardClient? = null
  private var lockedOrSensitive = false
  private var statusLine = ""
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

  private var pendingText = ""
  private var pendingKind = ""
  private var pendingOriginal = ""
  private var pendingSelection = false
  private var undoLength = 0
  private var undoOriginal: String? = null
  private var undoText = ""
  private var undoSignature = ""

  override fun onCreateInputView(): View {
    letterKeys.clear()
    shift = false
    root = LinearLayout(this).apply {
      orientation = LinearLayout.VERTICAL
      setBackgroundColor(Color.rgb(27, 27, 31))
      setPadding(dp(4), dp(4), dp(4), dp(4))
    }
    status = TextView(this).apply {
      setTextColor(Color.rgb(180, 180, 190))
      textSize = 12f
      maxLines = 2
      gravity = Gravity.CENTER
      setPadding(dp(4), dp(2), dp(4), dp(2))
    }
    root.addView(status, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(28)))

    val actions = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
    dictateButton = actionButton("Dictate") { toggleDictation(false) }
    askButton = actionButton("Ask") { toggleDictation(true) }
    rewriteButton = actionButton("Rewrite") { startRewrite() }
    undoButton = actionButton("Undo") { undo() }
    actions.addView(dictateButton, rowParams())
    actions.addView(askButton, rowParams())
    actions.addView(rewriteButton, rowParams())
    actions.addView(undoButton, rowParams())
    root.addView(actions)

    previewBox = LinearLayout(this).apply {
      orientation = LinearLayout.VERTICAL
      visibility = View.GONE
      setPadding(dp(4), dp(4), dp(4), dp(4))
      setBackgroundColor(Color.rgb(38, 38, 44))
    }
    previewText = TextView(this).apply {
      setTextColor(Color.WHITE)
      textSize = 14f
      maxLines = 4
      setPadding(dp(6), dp(4), dp(6), dp(6))
    }
    previewBox.addView(previewText)
    val previewActions = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
    insertButton = actionButton("Insert") { insertPending() }
    cancelButton = actionButton("Cancel") { previewCancel() }
    previewActions.addView(insertButton, rowParams())
    previewActions.addView(cancelButton, rowParams())
    previewBox.addView(previewActions)
    root.addView(previewBox)

    addKeyRow("qwertyuiop")
    addKeyRow("asdfghjkl")
    addShiftRow()
    addBottomRow()
    uiReady = true
    return root
  }

  private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()

  private fun rowParams(): LinearLayout.LayoutParams =
    LinearLayout.LayoutParams(0, dp(44), 1f).apply {
      setMargins(dp(2), dp(2), dp(2), dp(2))
    }

  private fun actionButton(label: String, run: () -> Unit): Button = Button(this).apply {
    text = label
    isAllCaps = false
    textSize = 13f
    setTextColor(Color.WHITE)
    setBackgroundColor(Color.rgb(66, 66, 76))
    minWidth = 0
    minimumWidth = 0
    setPadding(0, 0, 0, 0)
    setOnClickListener { run() }
  }

  private fun keyButton(label: String, weight: Float, run: (Button) -> Unit): Button =
    Button(this).apply {
      text = label
      isAllCaps = false
      textSize = if (label.length > 1) 12f else 18f
      setTextColor(Color.WHITE)
      setBackgroundColor(Color.rgb(48, 48, 56))
      minWidth = 0
      minimumWidth = 0
      setPadding(0, 0, 0, 0)
      setOnClickListener { run(this) }
      layoutParams = LinearLayout.LayoutParams(0, dp(44), weight).apply {
        setMargins(dp(1), dp(1), dp(1), dp(1))
      }
    }

  private fun addKeyRow(letters: String) {
    val row = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
    for (letter in letters) {
      val button = keyButton(letter.toString(), 1f) { commit(it.text.toString()) }
      letterKeys.add(button to letter.toString())
      row.addView(button)
    }
    root.addView(row)
  }

  private fun addShiftRow() {
    val row = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
    val shiftKey = keyButton("Shift", 1.5f) { toggleShift() }
    row.addView(shiftKey)
    for (letter in "zxcvbnm") {
      val button = keyButton(letter.toString(), 1f) { commit(it.text.toString()) }
      letterKeys.add(button to letter.toString())
      row.addView(button)
    }
    val delete = keyButton("Del", 1.5f) { deleteOne() }
    row.addView(delete)
    root.addView(row)
  }

  private fun addBottomRow() {
    val row = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
    row.addView(keyButton("Globe", 1.4f) { globe() })
    row.addView(keyButton("Space", 4f) { commit(" ") })
    row.addView(keyButton("Enter", 1.4f) { enter() })
    root.addView(row)
  }

  private fun toggleShift() {
    shift = !shift
    for ((button, letter) in letterKeys) {
      button.text = if (shift) letter.uppercase() else letter
    }
  }

  private fun commit(text: String) {
    clearUndo()
    currentInputConnection?.commitText(text, 1)
  }

  private fun fieldSignature(): String =
    "${editorInfo()?.packageName.orEmpty()}:${editorInfo()?.inputType ?: 0}"

  override fun onStartInputView(info: EditorInfo?, restarting: Boolean) {
    super.onStartInputView(info, restarting)
    cancelDictation()
    clearPreview()
    clearUndo()
    actionSignature = ""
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
    val sensitive = info != null && isSensitive(info)
    lockedOrSensitive = locked || sensitive
    updateButtons()
    if (locked) {
      setStatus("Unlock this phone to use Jatayu")
      return
    }
    if (sensitive) {
      setStatus("Jatayu's AI is off in password and number fields")
      return
    }
    if (config == null) {
      setStatus("Set up the keyboard in Jatayu → Settings")
      return
    }
    setStatus("Connecting…")
    val current = client ?: return
    io.launch {
      try {
        current.ping()
        main.post { if (config != null && !lockedOrSensitive) setStatus("Jatayu ready") }
      } catch (e: KeyboardError) {
        main.post {
          if (config == null || lockedOrSensitive) return@post
          setStatus(
            when {
              e.code == "unauthorized" -> "Reconnect the keyboard in Jatayu"
              e.code == "locked" -> "Unlock the vault on your computer"
              else -> "Computer unreachable — typing still works"
            }
          )
        }
      }
    }
  }

  private fun isSensitive(info: EditorInfo): Boolean {
    val type = info.inputType
    val klass = type and InputType.TYPE_MASK_CLASS
    val variation = type and InputType.TYPE_MASK_VARIATION
    val password = klass == InputType.TYPE_CLASS_TEXT && variation in setOf(
      InputType.TYPE_TEXT_VARIATION_PASSWORD,
      InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD,
      InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD,
    )
    val noLearning = (info.imeOptions and EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING) != 0
    return password || noLearning || klass == InputType.TYPE_CLASS_NUMBER
  }

  private fun updateButtons() {
    if (!uiReady) return
    val ready = !lockedOrSensitive && config != null
    dictateButton.isEnabled = ready
    askButton.isEnabled = ready
    rewriteButton.isEnabled = ready
    undoButton.isEnabled = undoLength > 0
  }

  private fun setStatus(text: String) {
    statusLine = text
    if (uiReady) status.text = text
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
    if (uiReady) updateButtons()
  }

  private fun toggleDictation(ask: Boolean) {
    if (dictation != null) {
      finishDictation()
      return
    }
    if (lockedOrSensitive || config == null) return
    if (ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO)
      != PackageManager.PERMISSION_GRANTED
    ) {
      setStatus("Allow the microphone in Jatayu to dictate")
      return
    }
    val current = client ?: return
    dictationMode = if (ask) "ask" else "dictate"
    dictationContext = editorContext()
    dictationApp = editorInfo()?.packageName.orEmpty()
    actionSignature = fieldSignature()
    clearUndo()
    clearPreview()
    setStatus(if (ask) "Listening for your request…" else "Listening…")
    propagateActive(true)
    val seq = ++dictationSeq
    val session = current.dictate(object : KeyboardDictationListener {
      override fun onHeard(text: String) {
        main.post {
          if (seq != dictationSeq || dictation == null) return@post
          if (text.isNotBlank()) showLiveTranscript(text)
        }
      }

      override fun onEnded(text: String, reason: String) {
        main.post {
          if (seq != dictationSeq) return@post
          stopAudio()
          dictation = null
          propagateActive(false)
          if (reason == "cancelled" || reason == "failed") {
            clearPreview()
            setStatus(if (reason == "failed") "Dictation failed" else "Cancelled")
            return@post
          }
          if (text.isBlank()) {
            clearPreview()
            setStatus("Nothing heard")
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
            io.launch { runDictateCleanup(text, context, app) }
          }
        }
      }

      override fun onError(message: String, code: String) {
        main.post {
          if (seq != dictationSeq) return@post
          stopAudio()
          dictation = null
          propagateActive(false)
          clearPreview()
          setStatus(
            when {
              code == "unauthorized" -> "Reconnect the keyboard in Jatayu"
              code == "locked" -> "Unlock the vault on your computer"
              else -> message
            }
          )
        }
      }
    })
    dictation = session
    startAudio(session)
  }

  private fun propagateActive(active: Boolean) {
    if (!uiReady) return
    dictateButton.text = if (active && dictationMode == "dictate") "Stop" else "Dictate"
    askButton.text = if (active && dictationMode == "ask") "Stop" else "Ask"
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
      recording = false
      setStatus("The microphone could not be opened")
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
    propagateActive(false)
    if (uiReady) clearPreview()
  }

  private fun previewCancel() {
    if (dictation != null) finishDictation() else clearPreview()
  }

  private fun showLiveTranscript(text: String) {
    if (dictationMode == "ask") {
      setStatus("Listening: ${text.takeLast(80)}")
    } else {
      previewText.text = text
      previewBox.visibility = View.VISIBLE
      insertButton.visibility = View.GONE
      cancelButton.text = "Stop"
    }
  }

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
        if (text.isBlank()) setStatus("No answer came back") else showPreview(text, "ask", "", false)
      }
    } catch (e: KeyboardError) {
      main.post { setStatus(errorLine(e)) }
    }
  }

  private fun runDictateCleanup(transcript: String, context: String, app: String) {
    val current = client ?: return
    try {
      val args = JSONObject()
        .put("text", transcript)
        .put("app", app)
        .put("context", context)
        .put("clean", true)
      val result = current.call("dictate", args)
      val text = result.optString("result", transcript)
      main.post { showPreview(text.ifBlank { transcript }, "dictate", "", false) }
    } catch (e: KeyboardError) {
      // Keep what was heard rather than losing it when the computer refuses.
      main.post { showPreview(transcript, "dictate", "", false) }
    }
  }

  private fun startRewrite() {
    if (lockedOrSensitive || config == null) return
    val selected = selectedText()
    val before = beforeCursor(1000).takeLast(500)
    val target = if (selected.isNotEmpty()) selected else before
    if (target.isBlank()) {
      setStatus("Select some text, or put the cursor after it")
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
          if (rewritten.isBlank()) setStatus("Nothing came back to insert")
          else showPreview(rewritten, "rewrite", target, selected.isNotEmpty())
        }
      } catch (e: KeyboardError) {
        main.post { setStatus(errorLine(e)) }
      }
    }
  }

  private fun errorLine(e: KeyboardError): String = when {
    e.code == "unauthorized" -> "Reconnect the keyboard in Jatayu"
    e.code == "locked" -> "Unlock the vault on your computer"
    e.code == "forbidden" -> e.message ?: "The keyboard is not allowed to do that"
    else -> e.message ?: "The computer could not be reached"
  }

  private fun showPreview(text: String, kind: String, original: String, selection: Boolean) {
    if (lockedOrSensitive || fieldSignature() != actionSignature) {
      setStatus("The field changed — try again")
      return
    }
    pendingText = text
    pendingKind = kind
    pendingOriginal = original
    pendingSelection = selection
    previewText.text = text
    previewBox.visibility = View.VISIBLE
    insertButton.visibility = View.VISIBLE
    insertButton.text = if (kind == "rewrite") "Replace" else "Insert"
    cancelButton.text = "Cancel"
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
    if (lockedOrSensitive || fieldSignature() != actionSignature) {
      setStatus("The field changed — try again")
      clearPreview()
      return
    }
    if (pendingKind == "rewrite") {
      if (pendingSelection) {
        val selected = ic.getSelectedText(0)?.toString().orEmpty()
        if (selected != pendingOriginal) {
          setStatus("The selection changed — try Rewrite again")
          clearPreview()
          return
        }
        ic.commitText(text, 1)
      } else {
        val before = ic.getTextBeforeCursor(pendingOriginal.length + 4, 0)?.toString().orEmpty()
        if (!before.endsWith(pendingOriginal)) {
          setStatus("The text changed — try Rewrite again")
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
    if (uiReady) {
      previewText.text = ""
      previewBox.visibility = View.GONE
    }
    updateButtons()
  }

  private fun undo() {
    if (undoLength <= 0) return
    val ic = currentInputConnection ?: return
    if (lockedOrSensitive || fieldSignature() != undoSignature) {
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
    clearUndo()
    val ic = currentInputConnection ?: return
    val selected = ic.getSelectedText(0)
    if (!selected.isNullOrEmpty()) {
      ic.commitText("", 1)
    } else if (!ic.deleteSurroundingTextInCodePoints(1, 0)) {
      ic.sendKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DEL))
      ic.sendKeyEvent(KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_DEL))
    }
  }

  private fun enter() {
    clearUndo()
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
    cancelDictation()
    io.cancel()
    super.onDestroy()
  }
}
