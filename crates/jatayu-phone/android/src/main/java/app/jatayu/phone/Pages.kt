package app.jatayu.phone

import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.Handler
import android.os.Looper
import android.print.PdfPrinter
import android.print.PrintAttributes
import android.util.Base64
import android.view.View
import android.view.ViewGroup
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import app.tauri.plugin.JSObject
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.UUID
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/**
 * Pages drawn to a picture or printed to a PDF by Android's own WebView, under
 * the same locks as the desktop's headless Chrome (docs/plans/phone-own-vault.md,
 * "Pages, natively"): no page scripts, no network, no files. The shared code has
 * already put the page's own content policy at the top; these locks are the
 * second wall.
 *
 * Everything touching a WebView happens on the UI thread, one page at a time
 * (the rest wait their turn), and the view is always taken down again.
 */
class Pages(private val activity: Activity) {
  private val ui = Handler(Looper.getMainLooper())
  private val waiting = ArrayDeque<(() -> Unit) -> Unit>()
  private var running = false

  /**
   * Draw the page in `args` (`{html, width, height?, scale, maxSide, maxPixels,
   * scripts}`) and answer `{png, width, height, contentWidth, contentHeight}`.
   * With `scripts`, the page's own inline scripts run (an interactive
   * infographic's still picture: its policy still forbids every fetch, and
   * the view loads nothing from outside) and are given a moment first.
   */
  fun draw(args: JSObject, done: (JSObject?, String?) -> Unit) {
    val html = args.optString("html", "")
    val width = max(1, args.optInt("width", 1))
    val height = if (args.isNull("height")) null else max(1, args.optInt("height", 1))
    val scale = max(1, args.optInt("scale", 2))
    val maxSide = args.optInt("maxSide", Int.MAX_VALUE)
    val maxPixels = args.optLong("maxPixels", Long.MAX_VALUE)
    val scripts = args.optBoolean("scripts", false)
    val density = activity.resources.displayMetrics.density
    enqueue { finished ->
      Session(
        html = html,
        scripts = scripts,
        widthPx = (width * density).roundToInt(),
        heightPx = ((height ?: DEFAULT_HEIGHT) * density).roundToInt(),
        work = { session -> session.drawing(width, height, scale, maxSide, maxPixels, density) },
        done = done,
        finished = finished,
      ).start()
    }
  }

  /**
   * Print the page in `args` (`{html, paperWidthMm, paperHeightMm, marginMm}`)
   * and answer `{pdf}`, base64.
   */
  fun print(args: JSObject, done: (JSObject?, String?) -> Unit) {
    val html = args.optString("html", "")
    val paperWidth = args.optDouble("paperWidthMm", 210.0)
    val paperHeight = args.optDouble("paperHeightMm", 297.0)
    val margin = args.optDouble("marginMm", 0.0)
    val density = activity.resources.displayMetrics.density
    enqueue { finished ->
      Session(
        html = html,
        widthPx = (mmToCssPx(paperWidth) * density).roundToInt(),
        heightPx = (mmToCssPx(paperHeight) * density).roundToInt(),
        work = { session -> session.printing(paperWidth, paperHeight, margin) },
        done = done,
        finished = finished,
      ).start()
    }
  }

  private fun mmToCssPx(mm: Double): Double = mm / 25.4 * 96.0

  /** Queue a page's job; it is handed the call to make when it is over. */
  private fun enqueue(job: (() -> Unit) -> Unit) {
    activity.runOnUiThread {
      waiting.addLast(job)
      next()
    }
  }

  private fun next() {
    if (running) return
    val job = waiting.removeFirstOrNull() ?: return
    running = true
    job {
      running = false
      next()
    }
  }

  /** One page in one WebView, from loading it to taking it down. */
  private inner class Session(
    private val html: String,
    /** The page's own scripts may run. Off for everything but [draw]'s `scripts`. */
    private val scripts: Boolean = false,
    private val widthPx: Int,
    private val heightPx: Int,
    private val work: (Session) -> Unit,
    private val done: (JSObject?, String?) -> Unit,
    private val finished: () -> Unit,
  ) {
    private val webView = WebView(activity)
    private var over = false
    private var loaded = false
    private var settled = false
    private val timeout = Runnable { end(null, "The page took too long to load") }
    // Its own, longer limit once the page is in: a long document's layout
    // and print take far more than its load, and the Rust side waits
    // `PAGE_LIMIT` (180 s) for the whole of it.
    private val workTimeout = Runnable { end(null, "The page took too long to draw or print") }

    fun start() {
      try {
        lock(webView.settings)
        lockFrames()
        webView.webViewClient = client()
        webView.translationX = -(widthPx * 3f)
        (activity.window.decorView as ViewGroup).addView(webView, FrameLayout.LayoutParams(widthPx, heightPx))
        ui.postDelayed(timeout, TIMEOUT_MS)
        webView.loadDataWithBaseURL(null, html, "text/html", "utf-8", null)
      } catch (e: Exception) {
        end(null, "The page could not be shown: ${e.message ?: e.javaClass.simpleName}")
      }
    }

    /** Settle once, and answer or fail once; always take the view down. */
    fun end(answer: JSObject?, error: String?) {
      if (over) return
      over = true
      ui.removeCallbacks(timeout)
      ui.removeCallbacks(workTimeout)
      try {
        (webView.parent as? ViewGroup)?.removeView(webView)
      } catch (e: Exception) {
        // Already gone.
      }
      try {
        webView.destroy()
      } catch (e: Exception) {
        // Already gone.
      }
      done(answer, error)
      finished()
    }

    /**
     * Take from every frame what [Reader.LOCKS] takes, before a script of
     * the page's runs. A WebView too old to be told so runs none of them.
     */
    private fun lockFrames() {
      if (!scripts) return
      if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
        WebViewCompat.addDocumentStartJavaScript(webView, Reader.LOCKS, setOf("*"))
      } else {
        webView.settings.javaScriptEnabled = false
      }
    }

    /**
     * The locks: nothing runs (unless [scripts]), nothing is fetched,
     * nothing is read from the phone.
     */
    private fun lock(settings: WebSettings) {
      settings.javaScriptEnabled = scripts
      settings.blockNetworkLoads = true
      settings.blockNetworkImage = true
      settings.allowFileAccess = false
      settings.allowContentAccess = false
      settings.domStorageEnabled = false
      settings.cacheMode = WebSettings.LOAD_NO_CACHE
    }

    private fun client() = object : WebViewClient() {
      override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
        if (request.url.toString().startsWith("data:")) return null
        return WebResourceResponse(
          "text/plain",
          "utf-8",
          403,
          "Blocked",
          emptyMap(),
          ByteArrayInputStream(ByteArray(0)),
        )
      }

      override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean = true

      override fun onPageFinished(view: WebView, url: String?) {
        if (loaded || over) return
        loaded = true
        settle()
      }
    }

    /**
     * Wait for a frame to have been drawn, or a moment, whichever comes
     * first; then do the work. A page whose scripts run is given longer, and
     * no early start, so a chart that draws itself or counts up has done so.
     */
    private fun settle() {
      val proceed = {
        if (!settled && !over) {
          settled = true
          ui.removeCallbacks(timeout)
          ui.postDelayed(workTimeout, WORK_MS)
          try {
            work(this)
          } catch (e: Exception) {
            end(null, "The page could not be turned into a file: ${e.message ?: e.javaClass.simpleName}")
          }
        }
      }
      if (scripts) {
        ui.postDelayed({ proceed() }, SCRIPTS_SETTLE_MS)
        return
      }
      try {
        webView.postVisualStateCallback(
          0L,
          object : WebView.VisualStateCallback() {
            override fun onComplete(requestId: Long) {
              proceed()
            }
          },
        )
      } catch (e: Exception) {
        // The 300 ms below carries on.
      }
      ui.postDelayed({ proceed() }, SETTLE_MS)
    }

    /** Measure and draw the page as a PNG, fitted as the shared Rust `fit` does. */
    fun drawing(width: Int, height: Int?, scale0: Int, maxSide: Int, maxPixels: Long, density: Float) {
      // Android cannot measure what overflows sideways without scripts: the
      // content is as wide as the view.
      val first = webView.contentHeight
      if (first > (height ?: DEFAULT_HEIGHT)) {
        drawn(width, height, first, scale0, maxSide, maxPixels, density)
        return
      }
      // The WebView's content is never shorter than the view itself, so a
      // short page laid out at the first height measures as that height and
      // comes out with blank space under it. Laid out a pixel tall, it says
      // how tall it really is (Chrome's measure asks the page itself).
      resize(widthPx, 1)
      ui.postDelayed({
        if (over) return@postDelayed
        drawn(width, height, webView.contentHeight, scale0, maxSide, maxPixels, density)
      }, MEASURE_MS)
    }

    private fun resize(widthPx: Int, tallPx: Int) {
      webView.layoutParams = FrameLayout.LayoutParams(widthPx, tallPx)
      webView.measure(
        View.MeasureSpec.makeMeasureSpec(widthPx, View.MeasureSpec.EXACTLY),
        View.MeasureSpec.makeMeasureSpec(tallPx, View.MeasureSpec.EXACTLY),
      )
      webView.layout(0, 0, widthPx, tallPx)
    }

    private fun drawn(
      width: Int,
      height: Int?,
      measured: Int,
      scale0: Int,
      maxSide: Int,
      maxPixels: Long,
      density: Float,
    ) {
      val contentHeight = max(1, measured)
      var scale = scale0
      var h = max(1, height ?: contentHeight)
      val fits = width.toLong() * scale <= maxSide && h.toLong() * scale <= maxSide &&
        (width.toLong() * scale) * (h.toLong() * scale) <= maxPixels
      if (!fits) {
        scale = 1
        h = max(1L, min(h.toLong(), min(maxPixels / width, maxSide.toLong()))).toInt()
      }
      resize(widthPx, max(1, (h * density).roundToInt()))
      // Let the page lay itself out at the new height before it is drawn.
      ui.postDelayed({
        if (over) return@postDelayed
        try {
          val bitmap = Bitmap.createBitmap(width * scale, h * scale, Bitmap.Config.ARGB_8888)
          try {
            val canvas = Canvas(bitmap)
            canvas.scale(scale / density, scale / density)
            webView.draw(canvas)
            val bytes = ByteArrayOutputStream()
            bitmap.compress(Bitmap.CompressFormat.PNG, 100, bytes)
            end(
              JSObject()
                .put("png", Base64.encodeToString(bytes.toByteArray(), Base64.NO_WRAP))
                .put("width", width * scale)
                .put("height", h * scale)
                .put("contentWidth", width)
                .put("contentHeight", contentHeight),
              null,
            )
          } finally {
            bitmap.recycle()
          }
        } catch (e: Exception) {
          end(null, "The page could not be drawn: ${e.message ?: e.javaClass.simpleName}")
        } catch (e: OutOfMemoryError) {
          end(null, "The page was too big to draw")
        }
      }, LAYOUT_MS)
    }

    /** Print the page as a PDF the size of the paper, through [PdfPrinter]. */
    fun printing(paperWidthMm: Double, paperHeightMm: Double, marginMm: Double) {
      val adapter = webView.createPrintDocumentAdapter("Jatayu")
      val margin = milsOf(marginMm)
      val attributes = PrintAttributes.Builder()
        .setMediaSize(PrintAttributes.MediaSize("jatayu", "Jatayu", milsOf(paperWidthMm), milsOf(paperHeightMm)))
        .setResolution(PrintAttributes.Resolution("pdf", "pdf", 300, 300))
        .setMinMargins(PrintAttributes.Margins(margin, margin, margin, margin))
        .setColorMode(PrintAttributes.COLOR_MODE_COLOR)
        .build()
      val file = File(activity.cacheDir, "print-${UUID.randomUUID()}.pdf")
      PdfPrinter(attributes).print(adapter, file) { ok, why ->
        try {
          if (ok) {
            end(JSObject().put("pdf", Base64.encodeToString(file.readBytes(), Base64.NO_WRAP)), null)
          } else {
            end(null, why ?: "The page could not be printed")
          }
        } catch (e: Exception) {
          end(null, "The PDF could not be read back: ${e.message ?: e.javaClass.simpleName}")
        } finally {
          file.delete()
        }
      }
    }

    /** Thousandths of an inch. */
    private fun milsOf(mm: Double): Int = (mm / 25.4 * 1000).roundToInt()
  }

  companion object {
    /** The view's height, in CSS pixels, until the content's is known. */
    private const val DEFAULT_HEIGHT = 600
    private const val TIMEOUT_MS = 30_000L
    private const val WORK_MS = 170_000L
    private const val SETTLE_MS = 300L
    private const val SCRIPTS_SETTLE_MS = 1_200L
    private const val LAYOUT_MS = 150L
    private const val MEASURE_MS = 300L
  }
}
