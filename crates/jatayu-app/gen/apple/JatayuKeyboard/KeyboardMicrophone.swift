// The keyboard's ears. iOS gives a keyboard extension no microphone of its own
// (an AVAudioSession there will not start), but a web page inside one may ask
// for it, under the containing app's permission. So a web view too small to
// see holds the microphone and hands over 16 kHz samples.
//
// Apple promises none of this. It is started again once, with a fresh web
// view, when no sound comes; and the page lets go of the microphone by itself
// when the keyboard stops telling it that it is still there, so that a
// keyboard iOS has frozen is not left listening.

import UIKit
import WebKit

protocol KeyboardMicrophoneDelegate: AnyObject {
  func microphoneHeard(_ samples: [Int16])
  func microphoneFailed(_ message: String)
}

final class KeyboardMicrophone: NSObject {
  weak var delegate: KeyboardMicrophoneDelegate?
  private weak var host: UIView?
  private var webView: WKWebView?
  private var loaded = false
  private var wanted = false
  private var heard = false
  private var retried = false
  /// Which start a message belongs to: one from before is not listened to.
  private var run = 0
  private var beat: Timer?
  private var watchdog: Timer?

  private static let sound = "sound"
  /// A secure origin of nobody's, which the page must have to be given a
  /// microphone. Nothing is fetched from it.
  private static let origin = URL(string: "https://keyboard.jatayu.invalid/")

  init(host: UIView) {
    self.host = host
  }

  /// Load the page before it is needed, so that the first word is not lost.
  func warm() {
    guard webView == nil, let host else { return }
    loaded = false
    let config = WKWebViewConfiguration()
    config.websiteDataStore = .nonPersistent()
    config.allowsInlineMediaPlayback = true
    config.mediaTypesRequiringUserActionForPlayback = []
    config.userContentController.add(Weakly(self), name: Self.sound)
    let web = WKWebView(frame: CGRect(x: 0, y: 0, width: 2, height: 2), configuration: config)
    web.uiDelegate = self
    web.navigationDelegate = self
    web.isUserInteractionEnabled = false
    web.isAccessibilityElement = false
    web.accessibilityElementsHidden = true
    // Drawn, if barely: a hidden page is put to sleep.
    web.alpha = 0.02
    host.addSubview(web)
    webView = web
    web.loadHTMLString(Self.page, baseURL: Self.origin)
  }

  func start() {
    stop()
    wanted = true
    heard = false
    retried = false
    begin()
  }

  func stop() {
    wanted = false
    run += 1
    beat?.invalidate()
    beat = nil
    watchdog?.invalidate()
    watchdog = nil
    if loaded { tell("stop()") }
  }

  /// Give the web view back: the keyboard has gone.
  func close() {
    stop()
    discard()
  }

  private func begin() {
    run += 1
    warm()
    if loaded { listen() }
    let current = run
    watchdog?.invalidate()
    watchdog = .scheduledTimer(withTimeInterval: 2.5, repeats: false) { [weak self] _ in
      guard let self, self.wanted, !self.heard, self.run == current else { return }
      self.again("The microphone gave no sound")
    }
  }

  private func listen() {
    tell("start(\(run))")
    beat?.invalidate()
    beat = .scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in self?.tell("beat()") }
  }

  private func tell(_ script: String) {
    webView?.evaluateJavaScript("jatayu.\(script); undefined", completionHandler: nil)
  }

  /// Once more with a fresh page, and then say so.
  private func again(_ message: String) {
    guard wanted else { return }
    discard()
    if retried {
      stop()
      delegate?.microphoneFailed(message)
      return
    }
    retried = true
    begin()
  }

  private func discard() {
    loaded = false
    guard let web = webView else { return }
    webView = nil
    web.configuration.userContentController.removeScriptMessageHandler(forName: Self.sound)
    web.uiDelegate = nil
    web.navigationDelegate = nil
    web.stopLoading()
    web.removeFromSuperview()
  }

  fileprivate func received(_ message: WKScriptMessage) {
    guard message.webView === webView, wanted, let body = message.body as? [String: Any],
          body["run"] as? Int == run else { return }
    if let encoded = body["pcm"] as? String, let data = Data(base64Encoded: encoded) {
      heard = true
      delegate?.microphoneHeard(data.withUnsafeBytes { raw in
        (0..<raw.count / 2).map { Int16(bitPattern: UInt16(raw[$0 * 2]) | UInt16(raw[$0 * 2 + 1]) << 8) }
      })
      return
    }
    guard let error = body["error"] as? String else { return }
    if error == "NotAllowedError" {
      stop()
      delegate?.microphoneFailed("Open Jatayu and allow the microphone in its keyboard settings")
    } else {
      again("The microphone could not be opened (\(error))")
    }
  }

  private static let page = """
  <!doctype html><meta name="viewport" content="width=device-width"><body><script>
  const jatayu = (() => {
    let run = 0, stream = null, ctx = null, node = null, seen = 0
    const post = (m) => webkit.messageHandlers.sound.postMessage(m)
    const session = (type) => { try { navigator.audioSession.type = type } catch {} }
    function base64(bytes) {
      let s = ''
      for (const b of bytes) s += String.fromCharCode(b)
      return btoa(s)
    }
    function release() {
      if (node) { node.onaudioprocess = null; node.disconnect() }
      if (stream) for (const t of stream.getTracks()) t.stop()
      if (ctx) ctx.close().catch(() => {})
      node = stream = ctx = null
    }
    function stop() { run = 0; release(); session('auto') }
    function beat() { seen = Date.now() }
    async function start(id) {
      release()
      run = id
      beat()
      try {
        session('play-and-record')
        const opened = await navigator.mediaDevices.getUserMedia({
          audio: { channelCount: 1, echoCancellation: false, noiseSuppression: false, autoGainControl: true },
        })
        if (run !== id) { for (const t of opened.getTracks()) t.stop(); return }
        stream = opened
        ctx = new AudioContext()
        await ctx.resume()
        if (run !== id) return
        const step = ctx.sampleRate / 16000
        let at = 0, sum = 0, n = 0
        node = ctx.createScriptProcessor(2048, 1, 1)
        node.onaudioprocess = (e) => {
          if (run !== id) return
          if (Date.now() - seen > 3000) { stop(); return }
          const heard = e.inputBuffer.getChannelData(0), out = []
          for (const x of heard) {
            sum += x; n += 1; at += 1
            if (at >= step) { out.push(sum / n); sum = 0; n = 0; at -= step }
          }
          const pcm = new Int16Array(out.length)
          out.forEach((x, i) => { pcm[i] = Math.max(-1, Math.min(1, x)) * 32767 })
          post({ run: id, pcm: base64(new Uint8Array(pcm.buffer)) })
        }
        ctx.createMediaStreamSource(stream).connect(node)
        node.connect(ctx.destination)
      } catch (e) {
        if (run !== id) return
        stop()
        post({ run: id, error: (e && e.name) || 'Error' })
      }
    }
    return { start, stop, beat }
  })()
  </script></body>
  """
}

extension KeyboardMicrophone: WKUIDelegate, WKNavigationDelegate {
  func webView(
    _ webView: WKWebView, requestMediaCapturePermissionFor origin: WKSecurityOrigin,
    initiatedByFrame frame: WKFrameInfo, type: WKMediaCaptureType,
    decisionHandler: @escaping (WKPermissionDecision) -> Void
  ) {
    decisionHandler(type == .microphone && wanted ? .grant : .deny)
  }

  func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
    guard webView === self.webView else { return }
    loaded = true
    if wanted { listen() }
  }

  func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
    guard webView === self.webView else { return }
    if wanted { again("The microphone stopped") } else { discard() }
  }
}

/// A web view keeps what listens to it, which would keep the keyboard.
private final class Weakly: NSObject, WKScriptMessageHandler {
  private weak var target: KeyboardMicrophone?

  init(_ target: KeyboardMicrophone) {
    self.target = target
  }

  func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
    target?.received(message)
  }
}
