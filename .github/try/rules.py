"""Scratch: whether the iPhone reader's rules compile and hold, on a Mac's WebKit. Removed before this branch is merged."""
import re, subprocess
src = open("crates/jatayu-phone/ios/Sources/Reader.swift").read()
hosts = re.search(r"static let blockedHosts = \[(.*?)\n  \]", src, re.S).group(1)
locks = re.search(r'static let locks = (""".*?""")', src, re.S).group(1)
swift = '''
import AppKit
import Network
import WebKit
let blockedHosts = [%s
]
let locks = %s
var seen: [String] = []
func listen(_ name: String) -> NWListener {
  let l = try! NWListener(using: .tcp, on: .any)
  l.newConnectionHandler = { c in
    c.start(queue: .main)
    c.receive(minimumIncompleteLength: 1, maximumLength: 4096) { d, _, _, _ in
      let line = String(decoding: d ?? Data(), as: UTF8.self).split(separator: "\\r\\n").first ?? "nothing"
      seen.append(name + ": " + line)
      let body = "<title>hello</title>from " + name
      let r = line.hasPrefix("CONNECT") ? "HTTP/1.1 403 Forbidden\\r\\ncontent-length: 0\\r\\n\\r\\n" : "HTTP/1.1 200 OK\\r\\ncontent-type: text/html\\r\\ncontent-length: \\(body.utf8.count)\\r\\n\\r\\n" + body
      c.send(content: Data(r.utf8), completion: .contentProcessed { _ in c.cancel() })
    }
  }
  l.start(queue: .main); return l
}
final class W: NSObject, WKNavigationDelegate {
  var said = ""
  func webView(_ w: WKWebView, didCommit n: WKNavigation!) { said = "committed" }
  func webView(_ w: WKWebView, didFailProvisionalNavigation n: WKNavigation!, withError e: Error) { said = "failed: " + e.localizedDescription }
}
@main struct Main {
  @MainActor static func main() async throws {
    NSApplication.shared.setActivationPolicy(.prohibited)
    let proxy = listen("proxy"), site = listen("site")
    try await Task.sleep(nanoseconds: 1_000_000_000)
    print("proxy", proxy.port!, "site", site.port!)
    let list = blockedHosts.map { ["trigger": ["url-filter": "^[a-z]+://([^/]*@)?" + $0], "action": ["type": "block"]] }
    let json = String(decoding: try JSONSerialization.data(withJSONObject: list), as: UTF8.self)
    var rules: WKContentRuleList? = nil
    do { rules = try await WKContentRuleListStore.default().compileContentRuleList(forIdentifier: "try", encodedContentRuleList: json); print("RULES COMPILE") } catch { print("RULES FAIL", error) }
    let p = site.port!.rawValue
    for with in [true, false] {
      for a in ["http://127.0.0.1:\\(p)/", "http://localhost:\\(p)/", "http://192.168.1.1/", "http://10.0.0.1/", "http://router/", "http://[::1]:\\(p)/", "http://172.20.1.1/", "https://example.com/", "http://example.com/", "http://localhost.example.com/", "https://1.1.1.1/"] {
        seen = []
        let store = WKWebsiteDataStore.nonPersistent()
        store.proxyConfigurations = [ProxyConfiguration(httpCONNECTProxy: .hostPort(host: "127.0.0.1", port: proxy.port!))]
        let config = WKWebViewConfiguration(); config.websiteDataStore = store
        if with, let rules { config.userContentController.add(rules) }
        config.userContentController.addUserScript(WKUserScript(source: locks, injectionTime: .atDocumentStart, forMainFrameOnly: false))
        let v = WKWebView(frame: CGRect(x: 0, y: 0, width: 400, height: 800), configuration: config)
        let w = W(); v.navigationDelegate = w
        v.load(URLRequest(url: URL(string: a)!))
        for _ in 0..<12 { if !w.said.isEmpty { break }; try await Task.sleep(nanoseconds: 250_000_000) }
        try await Task.sleep(nanoseconds: 200_000_000)
        print(with ? "rules  " : "norules", a, "|", w.said.isEmpty ? "nothing yet" : w.said, "|", seen)
      }
    }
    exit(0)
  }
}
''' % (hosts, locks)
open("/tmp/Rules.swift", "w").write(swift)
print(subprocess.run("swiftc -parse-as-library -o /tmp/rules /tmp/Rules.swift 2>&1 | grep -v warning | tail -20; /tmp/rules", shell=True, capture_output=True, text=True, timeout=400).stdout)
