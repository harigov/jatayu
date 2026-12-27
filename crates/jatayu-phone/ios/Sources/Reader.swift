// Reading somebody else's page on an iPhone: the `readPage` command
// (docs/plans/phone-own-vault.md, "Pages, natively").
//
// Some sites refuse a plain request, so the page is opened in a web view
// nobody sees, signed in to nothing, and asked what it shows. Unlike
// Pages.swift's, this page is a stranger's and runs its own scripts, so what
// is held back is everything it could do to the phone or the network:
//
// - One way out: the app's own HTTP CONNECT proxy on 127.0.0.1, which refuses
//   private addresses. A content rule list blocks local and private hosts
//   besides, in case the system goes to them without asking a proxy. WebRTC
//   and WebTransport open sockets of their own, so the page is left without
//   them. Proxies for a web view are iOS 17; before it this is `unsupported`.
// - Nothing kept: a non-persistent data store and a fresh web view each time.
// - Nothing opened or granted: no windows, no downloads, no other apps, no
//   camera, microphone, location or motion, and dialogs go unanswered.
//
// The web view says what it is. No user agent is set.

import Foundation
import Network
import Tauri
import UIKit
import WebKit

/// `jatayu_phone::ReadPage`.
struct ReadPageArgs: Decodable {
  let url: String
  let proxyPort: Int
  let ready: String
  let last: String
  let withinMs: Int
}

/// `jatayu_phone::ReadAnswer`.
struct ReadPageOut: Encodable {
  let url: String
  let answer: String
  /// What the site answered with. A page in WebKit cannot say it of itself.
  let status: Int?
}

/// Reads pages, one at a time. Main thread only.
@MainActor
final class SiteReader {
  static let shared = SiteReader()

  /// How often the page is asked whether it is worth reading yet.
  static let askEvery: UInt64 = 500_000_000

  /// The longest one question may take: a page stuck in its own script never
  /// answers.
  static let answerSeconds = 5.0

  /// Run in every frame before the page's own scripts: takes away what would
  /// reach the network round the proxy, and the phone's location. `Pages.swift`
  /// uses it too, and the same names are kept in `Reader.kt` and in the app's
  /// own windows (`jatayu-app/src/webview_locks.rs`). Change them together.
  static let locks = """
    (() => {
      for (const name of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'RTCDataChannel', 'WebTransport']) {
        try { Object.defineProperty(window, name, { value: undefined, writable: false, configurable: false }) } catch (e) {}
      }
      try { Object.defineProperty(Navigator.prototype, 'geolocation', { get: () => undefined, configurable: false }) } catch (e) {}
    })();
    """

  /// Hosts on this phone or its own network. WebKit's `url-filter` has no
  /// alternation, so one rule for each.
  static let blockedHosts = [
    #"([^/@]*\.)?localhost\.?[:/]"#,
    #"([^/@]*\.)?local\.?[:/]"#,
    // A name with no dot in it is a machine on the local network.
    #"[^/.:@\[]+[:/]"#,
    #"0\.[0-9]+\.[0-9]+\.[0-9]+[:/]"#,
    #"10\.[0-9]+\.[0-9]+\.[0-9]+[:/]"#,
    #"127\.[0-9]+\.[0-9]+\.[0-9]+[:/]"#,
    #"169\.254\.[0-9]+\.[0-9]+[:/]"#,
    #"172\.1[6-9]\.[0-9]+\.[0-9]+[:/]"#,
    #"172\.2[0-9]\.[0-9]+\.[0-9]+[:/]"#,
    #"172\.3[01]\.[0-9]+\.[0-9]+[:/]"#,
    #"192\.168\.[0-9]+\.[0-9]+[:/]"#,
    #"\[::"#,
    #"\[f[cd]"#,
    #"\[fe[89ab]"#,
  ]

  private var rules: WKContentRuleList?
  private var busy = false
  private var waiting: [CheckedContinuation<Void, Never>] = []

  private func acquire() async {
    if busy {
      await withCheckedContinuation { waiting.append($0) }
    } else {
      busy = true
    }
  }

  private func release() {
    if waiting.isEmpty {
      busy = false
    } else {
      // The next page takes the turn over: `busy` stays true.
      waiting.removeFirst().resume()
    }
  }

  private func contentRules() async throws -> WKContentRuleList {
    if let rules { return rules }
    let list: [[String: Any]] = Self.blockedHosts.map { host in
      [
        "trigger": ["url-filter": "^[a-z]+://([^/]*@)?" + host],
        "action": ["type": "block"],
      ]
    }
    let compiled: WKContentRuleList?
    do {
      let json = String(decoding: try JSONSerialization.data(withJSONObject: list), as: UTF8.self)
      compiled = try await WKContentRuleListStore.default().compileContentRuleList(
        forIdentifier: "app.jatayu.reading-locks", encodedContentRuleList: json)
    } catch {
      throw PageError(
        message: "The page's locks could not be set up: \(error.localizedDescription)")
    }
    guard let compiled else {
      throw PageError(message: "The page's locks could not be set up")
    }
    rules = compiled
    return compiled
  }

  private func keyWindow() -> UIWindow? {
    let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
    for scene in scenes {
      if let key = scene.windows.first(where: { $0.isKeyWindow }) { return key }
    }
    return scenes.first?.windows.first
  }

  @available(iOS 17.0, macOS 14.0, *)
  func read(_ args: ReadPageArgs) async throws -> ReadPageOut {
    await acquire()
    defer { release() }
    guard let url = URL(string: args.url), let scheme = url.scheme?.lowercased(),
      scheme == "http" || scheme == "https"
    else {
      throw PageError(message: "Only web pages can be read")
    }
    guard let number = UInt16(exactly: args.proxyPort), let port = NWEndpoint.Port(rawValue: number)
    else {
      throw PageError(message: "The page's way out was not set up")
    }
    let rules = try await contentRules()
    guard let window = keyWindow() else {
      throw PageError(message: "There is no window to open the page in")
    }

    let store = WKWebsiteDataStore.nonPersistent()
    // Failing over to a direct connection is off unless asked for.
    store.proxyConfigurations = [
      ProxyConfiguration(httpCONNECTProxy: .hostPort(host: "127.0.0.1", port: port))
    ]
    let config = WKWebViewConfiguration()
    config.websiteDataStore = store
    config.defaultWebpagePreferences.allowsContentJavaScript = true
    config.preferences.javaScriptCanOpenWindowsAutomatically = false
    config.mediaTypesRequiringUserActionForPlayback = .all
    config.allowsPictureInPictureMediaPlayback = false
    config.allowsAirPlayForMediaPlayback = false
    config.userContentController.add(rules)
    config.userContentController.addUserScript(
      WKUserScript(source: Self.locks, injectionTime: .atDocumentStart, forMainFrameOnly: false))

    let webView = WKWebView(
      frame: CGRect(x: -20000, y: 0, width: window.bounds.width, height: 800), configuration: config)
    webView.isUserInteractionEnabled = false
    webView.accessibilityElementsHidden = true
    // Held here: a web view holds its delegates weakly.
    let watcher = SiteWatcher()
    webView.navigationDelegate = watcher
    webView.uiDelegate = watcher
    window.addSubview(webView)
    defer {
      webView.stopLoading()
      webView.navigationDelegate = nil
      webView.uiDelegate = nil
      webView.removeFromSuperview()
    }

    let deadline = Date().addingTimeInterval(Double(args.withinMs) / 1000)
    webView.load(URLRequest(url: url))

    while true {
      if let failure = watcher.failure { throw PageError(message: failure) }
      let left = deadline.timeIntervalSinceNow
      if left <= 0 { break }
      if watcher.committed {
        let answer = await ask(webView, args.ready, seconds: min(left, Self.answerSeconds))
        if let answer, !answer.isEmpty { return out(webView, args, watcher, answer) }
      }
      try await Task.sleep(nanoseconds: Self.askEvery)
    }
    if watcher.committed {
      let answer = await ask(webView, args.last, seconds: Self.answerSeconds)
      if let answer, !answer.isEmpty { return out(webView, args, watcher, answer) }
    }
    throw PageError(message: "The page took too long to load")
  }

  private func out(
    _ webView: WKWebView, _ args: ReadPageArgs, _ watcher: SiteWatcher, _ answer: String
  ) -> ReadPageOut {
    ReadPageOut(
      url: webView.url?.absoluteString ?? args.url, answer: answer, status: watcher.status)
  }

  /// Ask the page in the app's own world, and give up after `seconds`.
  private func ask(_ webView: WKWebView, _ script: String, seconds: Double) async -> String? {
    await withCheckedContinuation { (continuation: CheckedContinuation<String?, Never>) in
      var answered = false
      let end: (String?) -> Void = { answer in
        if answered { return }
        answered = true
        continuation.resume(returning: answer)
      }
      webView.evaluateJavaScript(script, in: nil, in: .defaultClient) { result in
        end((try? result.get()) as? String)
      }
      DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { end(nil) }
    }
  }
}

/// Watches one page load, and says no to everything it asks for.
final class SiteWatcher: NSObject, WKNavigationDelegate, WKUIDelegate {
  /// There is a document to ask.
  private(set) var committed = false
  /// Why there will never be one, in a sentence.
  private(set) var failure: String?
  /// The status the page itself came with.
  private(set) var status: Int?

  /// A failure only counts before there is a document: after it, what has
  /// loaded is still there to read.
  private func fail(_ message: String) {
    if !committed && failure == nil { failure = message }
  }

  func webView(
    _ webView: WKWebView, decidePolicyFor navigationAction: WKNavigationAction,
    decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
  ) {
    let scheme = navigationAction.request.url?.scheme?.lowercased() ?? ""
    let frame = navigationAction.targetFrame
    // No target frame is a new window, and none is opened.
    guard let frame, !navigationAction.shouldPerformDownload else {
      decisionHandler(.cancel)
      return
    }
    if scheme == "http" || scheme == "https" || (scheme == "about" && !frame.isMainFrame) {
      decisionHandler(.allow)
    } else {
      if frame.isMainFrame { fail("The page tried to open another app") }
      decisionHandler(.cancel)
    }
  }

  func webView(
    _ webView: WKWebView, decidePolicyFor navigationResponse: WKNavigationResponse,
    decisionHandler: @escaping (WKNavigationResponsePolicy) -> Void
  ) {
    let answer = navigationResponse.response as? HTTPURLResponse
    if navigationResponse.isForMainFrame { status = answer?.statusCode }
    let disposition = answer?.value(forHTTPHeaderField: "Content-Disposition")?.lowercased() ?? ""
    if navigationResponse.canShowMIMEType && !disposition.hasPrefix("attachment") {
      decisionHandler(.allow)
    } else {
      if navigationResponse.isForMainFrame { fail("That address is a file, not a page") }
      decisionHandler(.cancel)
    }
  }

  func webView(_ webView: WKWebView, didCommit navigation: WKNavigation!) {
    committed = true
  }

  func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
    failed(error)
  }

  func webView(
    _ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!,
    withError error: Error
  ) {
    failed(error)
  }

  private func failed(_ error: Error) {
    // Cancelled is a page moving on to another address before the first
    // one arrived.
    let error = error as NSError
    if error.domain == NSURLErrorDomain && error.code == NSURLErrorCancelled { return }
    fail(error.localizedDescription)
  }

  func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
    if failure == nil { failure = "The page stopped while loading" }
  }

  // Certificates are left to the system, which refuses a bad one.

  func webView(
    _ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration,
    for navigationAction: WKNavigationAction, windowFeatures: WKWindowFeatures
  ) -> WKWebView? {
    nil
  }

  func webView(
    _ webView: WKWebView, runJavaScriptAlertPanelWithMessage message: String,
    initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping () -> Void
  ) {
    completionHandler()
  }

  func webView(
    _ webView: WKWebView, runJavaScriptConfirmPanelWithMessage message: String,
    initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping (Bool) -> Void
  ) {
    completionHandler(false)
  }

  func webView(
    _ webView: WKWebView, runJavaScriptTextInputPanelWithPrompt prompt: String,
    defaultText: String?, initiatedByFrame frame: WKFrameInfo,
    completionHandler: @escaping (String?) -> Void
  ) {
    completionHandler(nil)
  }

  func webView(
    _ webView: WKWebView, requestMediaCapturePermissionFor origin: WKSecurityOrigin,
    initiatedByFrame frame: WKFrameInfo, type: WKMediaCaptureType,
    decisionHandler: @escaping (WKPermissionDecision) -> Void
  ) {
    decisionHandler(.deny)
  }

  func webView(
    _ webView: WKWebView, requestDeviceOrientationAndMotionPermissionFor origin: WKSecurityOrigin,
    initiatedByFrame frame: WKFrameInfo,
    decisionHandler: @escaping (WKPermissionDecision) -> Void
  ) {
    decisionHandler(.deny)
  }
}

// ---- the command ----------------------------------------------------------------------------

extension PhonePlugin {
  /// The page, read: `{url, answer}`. `unsupported` before iOS 17, where a web
  /// view cannot be held to a proxy.
  @objc public func readPage(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(ReadPageArgs.self)
    guard #available(iOS 17.0, macOS 14.0, *) else {
      invoke.reject("Reading this page needs iOS 17", code: "unsupported")
      return
    }
    Task { @MainActor in
      do {
        invoke.resolve(try await SiteReader.shared.read(args))
      } catch {
        invoke.reject(error.localizedDescription)
      }
    }
  }
}
