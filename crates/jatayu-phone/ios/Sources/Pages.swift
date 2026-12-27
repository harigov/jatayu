// Drawing and printing a page of HTML on an iPhone: the `drawPage` and
// `printPage` commands (docs/plans/phone-own-vault.md, "The native plugin").
//
// The shared Rust code writes a complete page, with its own content policy
// at the top, and asks the phone for a picture of it (a PNG) or a print of
// it (a PDF). The phone holds the same locks headless Chrome does on a
// computer: the page runs no scripts of its own, and it can load nothing
// from anywhere, because a page made from the person's notes and mail must
// not be able to send any of it out.
//
// - No page scripts: `allowsContentJavaScript = false`. The app's own
//   measuring script still runs, in the client world, which that switch does
//   not turn off. The one exception is an interactive infographic's still
//   picture (`scripts`): its own inline scripts run, under its policy that
//   still forbids every fetch, behind the same rules, and are given a
//   moment before the page is measured.
// - No network: a content rule list blocks every `http`, `https`, `ws`,
//   `wss`, `ftp`, `file` and `blob` load (`data:` stays, a picture the page
//   carries inside itself is fine), the page is loaded with no base URL, and
//   the web view allows only its own first navigation: a link, a redirect or
//   a form can take it nowhere.
// - Nothing kept: a non-persistent data store, and a fresh web view for every
//   page, taken out of the window again whatever happens.

import Foundation
import Tauri
import UIKit
import WebKit

// ---- arguments and answers ---------------------------------------------------

/// `jatayu_phone::DrawPage`.
struct DrawPageArgs: Decodable {
  let html: String
  let width: Int
  let height: Int?
  let scale: Int
  let maxSide: Int
  let maxPixels: Int64
  /// Let the page's own scripts run; missing is no.
  let scripts: Bool?
}

/// `jatayu_phone::PrintPage`.
struct PrintPageArgs: Decodable {
  let html: String
  let paperWidthMm: Double
  let paperHeightMm: Double
  let marginMm: Double
}

/// `jatayu_phone::DrawnPage`. `png` is standard base64.
struct DrawnPageOut: Encodable {
  let png: String
  let width: Int
  let height: Int
  let contentWidth: Int
  let contentHeight: Int
}

struct PrintedPageOut: Encodable {
  let pdf: String
}

/// A page that could not be drawn or printed, said in a sentence.
struct PageError: LocalizedError {
  let message: String
  var errorDescription: String? { message }
}

// ---- the drawer --------------------------------------------------------------

/// Draws and prints pages, one at a time: a second page waits for the first,
/// so there is only ever one web view in the window. Main thread only.
@MainActor
final class PageDrawer {
  static let shared = PageDrawer()

  /// How long a page may take to load before it is given up on.
  static let loadSeconds = 30.0

  /// Frame height while measuring a page to be drawn without a height of its
  /// own, in points.
  static let measuringHeight = 600

  /// The app's own script: wait (at most three seconds) for fonts and
  /// pictures, then answer `[width, height]` of the whole page.
  static let measure = """
    for (const i of document.images) i.loading = 'eager';
    const settled = (i) => i.complete ? null : new Promise((done) => { i.onload = i.onerror = done });
    await Promise.race([
      Promise.all([document.fonts.ready, ...[...document.images].map(settled)]),
      new Promise((done) => setTimeout(done, 3000)),
    ]);
    const root = document.documentElement;
    const tall = Math.max(root.getBoundingClientRect().height, root.scrollHeight > innerHeight ? root.scrollHeight : 0);
    return [Math.ceil(root.scrollWidth), Math.ceil(tall)];
    """

  /// Every load that is not the page itself, blocked. WebKit's `url-filter`
  /// has no alternation, so one rule per scheme.
  static let blockRules = """
    [{"trigger":{"url-filter":"^https?:"},"action":{"type":"block"}},
     {"trigger":{"url-filter":"^wss?:"},"action":{"type":"block"}},
     {"trigger":{"url-filter":"^ftp:"},"action":{"type":"block"}},
     {"trigger":{"url-filter":"^file:"},"action":{"type":"block"}},
     {"trigger":{"url-filter":"^blob:"},"action":{"type":"block"}}]
    """

  /// Compiled on first use and kept: compiling is slow, and the rules never
  /// change.
  private var rules: WKContentRuleList?

  private var busy = false
  private var waiting: [CheckedContinuation<Void, Never>] = []

  /// The loader of the page being drawn: a web view holds its navigation
  /// delegate weakly, so it is kept here.
  private var loader: PageLoader?

  // ---- one at a time -------------------------------------------------------------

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

  // ---- the web view ---------------------------------------------------------------

  private func contentRules() async throws -> WKContentRuleList {
    if let rules { return rules }
    let compiled: WKContentRuleList?
    do {
      compiled = try await WKContentRuleListStore.default().compileContentRuleList(
        forIdentifier: "app.jatayu.page-locks", encodedContentRuleList: Self.blockRules)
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

  /// A fresh, locked web view in the window, off to the left where nobody
  /// sees it, with the page loaded. The caller takes it out of the window.
  private func loaded(
    html: String, width: CGFloat, height: CGFloat, scripts: Bool = false
  ) async throws -> WKWebView {
    let rules = try await contentRules()
    guard let window = keyWindow() else {
      throw PageError(message: "There is no window to draw the page in")
    }
    let config = WKWebViewConfiguration()
    config.defaultWebpagePreferences.allowsContentJavaScript = scripts
    config.websiteDataStore = .nonPersistent()
    config.userContentController.add(rules)
    // Every frame starts without what a script could reach the network with.
    config.userContentController.addUserScript(
      WKUserScript(source: SiteReader.locks, injectionTime: .atDocumentStart, forMainFrameOnly: false))
    let webView = WKWebView(
      frame: CGRect(x: -20000, y: 0, width: width, height: height), configuration: config)
    webView.isUserInteractionEnabled = false
    window.addSubview(webView)
    let loader = PageLoader()
    self.loader = loader
    do {
      try await loader.load(html, in: webView, seconds: Self.loadSeconds)
    } catch {
      webView.removeFromSuperview()
      self.loader = nil
      throw error
    }
    return webView
  }

  private func finished(_ webView: WKWebView) {
    webView.navigationDelegate = nil
    webView.removeFromSuperview()
    loader = nil
  }

  /// Wait for fonts and pictures, and answer the page's own width and height.
  private func measured(_ webView: WKWebView) async throws -> (width: Int, height: Int) {
    let result: Any?
    do {
      result = try await webView.callAsyncJavaScript(
        Self.measure, arguments: [:], in: nil, contentWorld: .defaultClient)
    } catch {
      throw PageError(message: "The page could not be measured: \(error.localizedDescription)")
    }
    guard let sizes = result as? [Any], sizes.count == 2,
      let w = (sizes[0] as? NSNumber)?.intValue, let h = (sizes[1] as? NSNumber)?.intValue
    else {
      throw PageError(message: "The page could not be measured")
    }
    return (max(w, 1), max(h, 1))
  }

  /// Let the web view lay itself out again after its frame changed.
  private func settle() async {
    await withCheckedContinuation { done in
      DispatchQueue.main.async { done.resume() }
    }
  }

  // ---- drawing ----------------------------------------------------------------------

  func draw(_ args: DrawPageArgs) async throws -> DrawnPageOut {
    await acquire()
    defer { release() }
    let w = max(args.width, 1)
    let scripts = args.scripts ?? false
    let webView = try await loaded(
      html: args.html, width: CGFloat(w), height: CGFloat(args.height ?? Self.measuringHeight),
      scripts: scripts)
    defer { finished(webView) }
    if scripts {
      // A chart that draws itself or counts up is given time to have done so.
      try? await Task.sleep(nanoseconds: 1_200_000_000)
    }

    let content = try await measured(webView)

    // The same fit as the shared Rust code: the asked-for scale when it is
    // within the limits, otherwise scale 1 with the height cut to fit.
    var h = max(args.height ?? content.height, 1)
    var scale = max(args.scale, 1)
    let fits =
      w * scale <= args.maxSide && h * scale <= args.maxSide
      && Int64(w * scale) * Int64(h * scale) <= args.maxPixels
    if !fits {
      scale = 1
      let cap = min(args.maxPixels / Int64(w), Int64(args.maxSide))
      h = max(Int(min(Int64(h), cap)), 1)
    }

    webView.frame = CGRect(x: -20000, y: 0, width: CGFloat(w), height: CGFloat(h))
    await settle()

    let snapshot = WKSnapshotConfiguration()
    snapshot.rect = CGRect(x: 0, y: 0, width: CGFloat(w), height: CGFloat(h))
    snapshot.snapshotWidth = NSNumber(value: w)
    let image: UIImage
    do {
      image = try await webView.takeSnapshot(configuration: snapshot)
    } catch {
      throw PageError(message: "The page could not be drawn: \(error.localizedDescription)")
    }

    // Redrawn at scale 1 so the PNG has exactly the pixels that are
    // answered, whatever the screen's own scale is.
    let pixels = CGSize(width: w * scale, height: h * scale)
    let format = UIGraphicsImageRendererFormat()
    format.scale = 1
    format.opaque = false
    let renderer = UIGraphicsImageRenderer(size: pixels, format: format)
    let png = renderer.pngData { _ in
      image.draw(in: CGRect(origin: .zero, size: pixels))
    }
    return DrawnPageOut(
      png: png.base64EncodedString(), width: w * scale, height: h * scale,
      contentWidth: content.width, contentHeight: content.height)
  }

  // ---- printing -------------------------------------------------------------------------

  func print(_ args: PrintPageArgs) async throws -> PrintedPageOut {
    await acquire()
    defer { release() }
    let points = 72.0 / 25.4
    let paper = CGRect(
      x: 0, y: 0, width: args.paperWidthMm * points, height: args.paperHeightMm * points)
    let margin = args.marginMm * points
    let printable = paper.insetBy(dx: margin, dy: margin)
    let webView = try await loaded(
      html: args.html, width: CGFloat(paper.width), height: CGFloat(Self.measuringHeight))
    defer { finished(webView) }

    // Measured only to wait for fonts and pictures to be there.
    _ = try await measured(webView)
    await settle()

    let renderer = UIPrintPageRenderer()
    renderer.addPrintFormatter(webView.viewPrintFormatter(), startingAtPageAt: 0)
    renderer.setValue(NSValue(cgRect: paper), forKey: "paperRect")
    renderer.setValue(NSValue(cgRect: printable), forKey: "printableRect")

    let pages = renderer.numberOfPages
    let pdf = UIGraphicsPDFRenderer(bounds: paper).pdfData { context in
      renderer.prepare(forDrawingPages: NSRange(location: 0, length: pages))
      for index in 0..<pages {
        context.beginPage()
        renderer.drawPage(at: index, in: paper)
      }
    }
    return PrintedPageOut(pdf: pdf.base64EncodedString())
  }
}

// ---- loading, with the door shut behind the first load -------------------------------

/// Waits for a page to finish loading, and lets nothing but that first load
/// happen: every later navigation (a link, a redirect, a form, a frame) is
/// cancelled. Main thread only: WebKit calls it there.
final class PageLoader: NSObject, WKNavigationDelegate {
  private var allowedFirst = false
  private var waiting: CheckedContinuation<Void, Error>?
  private var timeout: DispatchWorkItem?

  func load(_ html: String, in webView: WKWebView, seconds: Double) async throws {
    try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
      waiting = continuation
      webView.navigationDelegate = self
      let limit = DispatchWorkItem { [weak self] in
        self?.end(.failure(PageError(message: "The page took too long to load")))
      }
      timeout = limit
      DispatchQueue.main.asyncAfter(deadline: .now() + seconds, execute: limit)
      webView.loadHTMLString(html, baseURL: nil)
    }
  }

  /// Answer once; whatever comes after is ignored.
  private func end(_ result: Result<Void, Error>) {
    timeout?.cancel()
    timeout = nil
    guard let continuation = waiting else { return }
    waiting = nil
    continuation.resume(with: result)
  }

  func webView(
    _ webView: WKWebView, decidePolicyFor navigationAction: WKNavigationAction,
    decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
  ) {
    if allowedFirst {
      decisionHandler(.cancel)
    } else {
      allowedFirst = true
      decisionHandler(.allow)
    }
  }

  func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
    end(.success(()))
  }

  func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
    end(.failure(PageError(message: "The page could not be loaded: \(error.localizedDescription)")))
  }

  func webView(
    _ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!,
    withError error: Error
  ) {
    end(.failure(PageError(message: "The page could not be loaded: \(error.localizedDescription)")))
  }
}

// ---- the commands -------------------------------------------------------------------------

extension PhonePlugin {
  /// A picture of the page: `{png, width, height, contentWidth, contentHeight}`.
  @objc public func drawPage(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(DrawPageArgs.self)
    Task { @MainActor in
      do {
        invoke.resolve(try await PageDrawer.shared.draw(args))
      } catch {
        invoke.reject(error.localizedDescription)
      }
    }
  }

  /// A print of the page, as a PDF with no page numbers (the shared code
  /// stamps those): `{pdf}`.
  @objc public func printPage(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PrintPageArgs.self)
    Task { @MainActor in
      do {
        invoke.resolve(try await PageDrawer.shared.print(args))
      } catch {
        invoke.reject(error.localizedDescription)
      }
    }
  }
}
