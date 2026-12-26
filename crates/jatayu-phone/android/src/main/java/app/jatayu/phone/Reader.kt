package app.jatayu.phone

import android.app.Activity
import android.net.Uri
import android.net.http.SslError
import android.os.Handler
import android.os.Looper
import android.view.View
import android.view.ViewGroup
import android.webkit.GeolocationPermissions
import android.webkit.JsPromptResult
import android.webkit.JsResult
import android.webkit.PermissionRequest
import android.webkit.RenderProcessGoneDetail
import android.webkit.SslErrorHandler
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import androidx.webkit.ProfileStore
import androidx.webkit.ProxyConfig
import androidx.webkit.ProxyController
import androidx.webkit.WebStorageCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import app.tauri.plugin.JSObject
import org.json.JSONTokener
import java.util.UUID
import java.util.concurrent.Executor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/**
 * Somebody else's page, opened in a WebView nobody sees and read
 * (docs/plans/phone-own-vault.md, "Pages, natively"). Unlike [Pages]' views,
 * this one runs the page's own scripts, so what is held back is what it could
 * do to the phone or the network:
 *
 * - One way out: the app's HTTP CONNECT proxy on 127.0.0.1, loopback
 *   included, which refuses private addresses. WebRTC and WebTransport open
 *   sockets of their own, so the page is left without them. A WebView that
 *   cannot do both is `unsupported`.
 * - Nothing kept: a profile of its own, emptied after. A WebView without
 *   profiles would share the app's cookies and storage, so it is
 *   `unsupported` as well.
 * - Nothing opened or granted: no windows, downloads, files, other apps or
 *   permissions, and dialogs go unanswered.
 *
 * The WebView says what it is. No user agent is set.
 *
 * The proxy override is the whole app's, so it is on only while a page is
 * read, one page at a time. The app's own window is not touched by it: what
 * it loads (tauri.localhost, ipc.localhost, jatayu.localhost) is answered by
 * `shouldInterceptRequest` before any network. So there is no bypass rule,
 * which would be a way for the page read to reach this phone.
 */
class Reader(private val activity: Activity) {
  private val ui = Handler(Looper.getMainLooper())
  private val onUi = Executor { ui.post(it) }
  private val waiting = ArrayDeque<(() -> Unit) -> Unit>()
  private var running = false

  /**
   * Read the page in `args` (`{url, proxyPort, ready, last, withinMs}`) and
   * answer `{url, answer}`, or a sentence and whether this phone can never do
   * it.
   */
  fun read(args: JSObject, done: (JSObject?, String?, Boolean) -> Unit) {
    val url = args.optString("url", "")
    val port = args.optInt("proxyPort", 0)
    val ready = args.optString("ready", "")
    val last = args.optString("last", "")
    val within = max(0L, args.optLong("withinMs", 0L))
    if (!web(Uri.parse(url))) {
      done(null, "Only web pages can be read", false)
      return
    }
    if (port !in 1..65535) {
      done(null, "The page's way out was not set up", false)
      return
    }
    activity.runOnUiThread {
      val possible = try {
        WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE) &&
          WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT) &&
          WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)
      } catch (e: Exception) {
        false
      }
      if (!possible) {
        done(null, "Reading this page needs a newer Android System WebView", true)
        return@runOnUiThread
      }
      waiting.addLast { finished -> Session(url, port, ready, last, within, done, finished).start() }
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

  private fun web(address: Uri): Boolean {
    val scheme = address.scheme?.lowercase()
    return scheme == "http" || scheme == "https"
  }

  /** One page in one WebView, from setting the proxy to clearing it. */
  private inner class Session(
    private val url: String,
    private val port: Int,
    private val ready: String,
    private val last: String,
    private val within: Long,
    private val done: (JSObject?, String?, Boolean) -> Unit,
    private val finished: () -> Unit,
  ) {
    private var webView: WebView? = null
    private var over = false
    /** The page has begun to load: there is something to ask. */
    private var begun = false
    /** A document has arrived: a later failure leaves it there to read. */
    private var shown = false
    private var asking = false
    private var proxied = false

    private val poll = object : Runnable {
      override fun run() {
        if (over) return
        if (begun && !asking) {
          asking = true
          ask(ready) { answer ->
            asking = false
            if (answer.isNotEmpty()) succeed(answer)
          }
        }
        ui.postDelayed(this, ASK_MS)
      }
    }

    private val timeout = Runnable {
      ui.removeCallbacks(poll)
      if (!begun) {
        fail(TOO_LONG)
      } else {
        ask(last) { answer -> if (answer.isNotEmpty()) succeed(answer) else fail(TOO_LONG) }
        ui.postDelayed(unanswered, ANSWER_MS)
      }
    }

    // A page stuck in its own script never answers.
    private val unanswered = Runnable { fail(TOO_LONG) }

    fun start() {
      try {
        val view = WebView(activity)
        webView = view
        // Before anything else is done with the view, as the profile
        // must be.
        forgetOldProfiles()
        WebViewCompat.setProfile(view, PROFILE + UUID.randomUUID())
        lock(view)
        val density = activity.resources.displayMetrics.density
        val width = activity.resources.displayMetrics.widthPixels
        view.translationX = -(width * 3f)
        view.isFocusable = false
        view.isFocusableInTouchMode = false
        view.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        (activity.window.decorView as ViewGroup)
          .addView(view, FrameLayout.LayoutParams(width, (TALL * density).roundToInt()))
        ui.postDelayed(timeout, within)
        // No direct fallback, and no exception for this phone's own
        // addresses.
        val proxy = ProxyConfig.Builder()
          .addProxyRule("http://127.0.0.1:$port")
          .removeImplicitRules()
          .build()
        proxied = true
        ProxyController.getInstance().setProxyOverride(proxy, onUi, Runnable {
          if (!over) {
            try {
              view.loadUrl(url)
              ui.postDelayed(poll, ASK_MS)
            } catch (e: Exception) {
              fail("The page could not be opened: ${e.message ?: e.javaClass.simpleName}")
            }
          }
        })
      } catch (e: Exception) {
        fail("The page could not be opened: ${e.message ?: e.javaClass.simpleName}")
      }
    }

    private fun lock(view: WebView) {
      view.settings.apply {
        javaScriptEnabled = true
        javaScriptCanOpenWindowsAutomatically = false
        // So that a new window is asked for, and refused, rather than
        // taking this view's place.
        setSupportMultipleWindows(true)
        allowFileAccess = false
        allowContentAccess = false
        setGeolocationEnabled(false)
        mediaPlaybackRequiresUserGesture = true
        useWideViewPort = true
        domStorageEnabled = true
        cacheMode = WebSettings.LOAD_NO_CACHE
      }
      WebViewCompat.addDocumentStartJavaScript(view, LOCKS, setOf("*"))
      view.webViewClient = client()
      view.webChromeClient = chrome()
      view.setDownloadListener { _, _, _, _, _ -> failBeforeDocument("That address is a file, not a page") }
    }

    /**
     * A profile used by this run of the app cannot be deleted until the next
     * one, so what earlier runs left is deleted here.
     */
    private fun forgetOldProfiles() {
      try {
        val store = ProfileStore.getInstance()
        for (name in store.allProfileNames) {
          if (!name.startsWith(PROFILE)) continue
          try {
            store.deleteProfile(name)
          } catch (e: Exception) {
            // One of this run's: already emptied, deleted next time.
          }
        }
      } catch (e: Exception) {
        // Tried again with the next page.
      }
    }

    /**
     * Ask the page, once it is a page: the empty document a WebView starts
     * with answers nothing.
     */
    private fun ask(script: String, then: (String) -> Unit) {
      val view = webView ?: return
      view.evaluateJavascript("location.protocol === 'about:' ? '' : (\n$script\n)") { json ->
        if (over) return@evaluateJavascript
        val answer = try {
          JSONTokener(json ?: "null").nextValue() as? String
        } catch (e: Exception) {
          null
        }
        then(answer ?: "")
      }
    }

    private fun succeed(answer: String) {
      end(JSObject().put("url", webView?.url ?: url).put("answer", answer), null)
    }

    private fun fail(why: String) = end(null, why)

    private fun failBeforeDocument(why: String) {
      if (!shown) fail(why)
    }

    /** Answer once; always take the view down and give the proxy back. */
    private fun end(answer: JSObject?, error: String?) {
      if (over) return
      over = true
      ui.removeCallbacks(poll)
      ui.removeCallbacks(timeout)
      ui.removeCallbacks(unanswered)
      webView?.let { takeDown(it) }
      webView = null
      done(answer, error, false)
      if (!proxied) {
        finished()
        return
      }
      try {
        // The turn passes on only once the override is gone, so that
        // clearing it cannot undo the next page's.
        ProxyController.getInstance().clearProxyOverride(onUi, Runnable { finished() })
      } catch (e: Exception) {
        finished()
      }
    }

    private fun takeDown(view: WebView) {
      try {
        view.stopLoading()
        (view.parent as? ViewGroup)?.removeView(view)
        empty(view)
      } catch (e: Exception) {
        // Destroyed below all the same.
      }
      try {
        view.destroy()
      } catch (e: Exception) {
        // Already gone.
      }
    }

    /** Empty the page's own profile: cookies, storage and cache. */
    private fun empty(view: WebView) {
      val profile = WebViewCompat.getProfile(view)
      if (WebViewFeature.isFeatureSupported(WebViewFeature.DELETE_BROWSING_DATA)) {
        WebStorageCompat.deleteBrowsingData(profile.webStorage, Runnable {})
      } else {
        profile.cookieManager.removeAllCookies(null)
        profile.webStorage.deleteAllData()
        view.clearCache(true)
      }
    }

    private fun client() = object : WebViewClient() {
      override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
        if (web(request.url)) return false
        if (!request.isForMainFrame) return request.url.scheme?.lowercase() != "about"
        failBeforeDocument("The page tried to open another app")
        return true
      }

      override fun onPageStarted(view: WebView, url: String?, favicon: android.graphics.Bitmap?) {
        begun = true
      }

      override fun onPageCommitVisible(view: WebView, url: String?) {
        shown = true
      }

      override fun onPageFinished(view: WebView, url: String?) {
        shown = true
      }

      override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
        if (request.isForMainFrame) {
          failBeforeDocument("The page could not be loaded: ${error.description}")
        }
      }

      override fun onReceivedSslError(view: WebView, handler: SslErrorHandler, error: SslError) {
        handler.cancel()
        failBeforeDocument("The page's certificate could not be trusted")
      }

      // Unanswered, this would take the whole app down with the page.
      override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
        fail("The page stopped while loading")
        return true
      }
    }

    private fun chrome() = object : WebChromeClient() {
      override fun onPermissionRequest(request: PermissionRequest) = request.deny()

      override fun onGeolocationPermissionsShowPrompt(
        origin: String,
        callback: GeolocationPermissions.Callback,
      ) = callback.invoke(origin, false, false)

      override fun onCreateWindow(
        view: WebView,
        isDialog: Boolean,
        isUserGesture: Boolean,
        resultMsg: android.os.Message,
      ): Boolean = false

      override fun onJsAlert(view: WebView, url: String, message: String, result: JsResult): Boolean {
        result.cancel()
        return true
      }

      override fun onJsConfirm(view: WebView, url: String, message: String, result: JsResult): Boolean {
        result.cancel()
        return true
      }

      override fun onJsPrompt(
        view: WebView,
        url: String,
        message: String,
        defaultValue: String?,
        result: JsPromptResult,
      ): Boolean {
        result.cancel()
        return true
      }

      override fun onJsBeforeUnload(view: WebView, url: String, message: String, result: JsResult): Boolean {
        result.cancel()
        return true
      }

      override fun onShowFileChooser(
        webView: WebView,
        filePathCallback: ValueCallback<Array<Uri>>,
        fileChooserParams: FileChooserParams,
      ): Boolean {
        filePathCallback.onReceiveValue(null)
        return true
      }
    }
  }

  companion object {
    /** The view's height, in CSS pixels; its width is the screen's. */
    private const val TALL = 800
    private const val ASK_MS = 500L
    private const val ANSWER_MS = 5_000L
    private const val TOO_LONG = "The page took too long to load"
    private const val PROFILE = "jatayu-read-"

    /**
     * Run in every frame before the page's own scripts: takes away what
     * would reach the network round the proxy. [Pages] uses it too, and the
     * same names are kept in `Reader.swift` and in the app's own windows
     * (`jatayu-app/src/webview_locks.rs`). Change them together.
     */
    internal val LOCKS = """
      (() => {
        for (const name of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'RTCDataChannel', 'WebTransport']) {
          try { Object.defineProperty(window, name, { value: undefined, writable: false, configurable: false }) } catch (e) {}
        }
      })();
    """.trimIndent()
  }
}
