// Jatayu's iPhone keyboard, a voice- and context-first keyboard that still
// types when the computer is away. The keys and preview are native UIKit; a
// hidden WKWebView only captures the microphone (the iOS 26+ getUserMedia
// shim) and hands 16 kHz PCM to the dictation socket.

import AVFoundation
import UIKit
import WebKit

final class KeyboardViewController: UIInputViewController, WKUIDelegate, WKScriptMessageHandler {
  private let statusLabel = UILabel()
  private let dictateButton = UIButton(type: .system)
  private let askButton = UIButton(type: .system)
  private let rewriteButton = UIButton(type: .system)
  private let undoButton = UIButton(type: .system)
  private let previewBox = UIStackView()
  private let previewLabel = UILabel()
  private let insertButton = UIButton(type: .system)
  private let cancelButton = UIButton(type: .system)
  private let keysStack = UIStackView()
  private var letterButtons: [(UIButton, String)] = []
  private var shift = false
  private var webView: WKWebView!
  private let micHandler = WeakMicHandler()

  private var config: KeyboardShared.Config?
  private var token: String?
  private var client: KeyboardClient?
  private var clientConfig: KeyboardShared.Config?
  private var clientToken: String?
  private var actionDocument: UUID?
  private var lockedOrSensitive = false
  private var dictation: KeyboardDictation?
  private var dictationMode = ""
  private var dictationContext = ""

  private var pendingText = ""
  private var pendingKind = ""
  private var pendingOriginal = ""
  private var pendingSelection = false
  private var undoCount = 0
  private var undoText = ""
  private var undoOriginal: String?
  private var undoDocument: UUID?
  private var work: Task<Void, Never>?

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = UIColor(red: 0.106, green: 0.106, blue: 0.122, alpha: 1)
    installWebView()
    installKeyboard()
  }

  override func viewWillAppear(_ animated: Bool) {
    super.viewWillAppear(animated)
    clearUndo()
    refreshStatus()
  }

  override func viewWillDisappear(_ animated: Bool) {
    super.viewWillDisappear(animated)
    cancelWork()
  }

  override func viewDidDisappear(_ animated: Bool) {
    super.viewDidDisappear(animated)
    work?.cancel()
    work = nil
    cancelDictation()
    clearUndo()
    client?.close()
    client = nil
    clientConfig = nil
    clientToken = nil
  }

  deinit {
    webView?.configuration.userContentController.removeScriptMessageHandler(forName: "mic")
    work?.cancel()
    dictation?.cancel()
  }

  // ---- the hidden microphone WebView -----------------------------------------

  private static let micHTML = """
  <!doctype html><html><head><meta name="viewport" content="width=device-width"></head><body>
  <script>
  let stream = null, ctx = null, proc = null, micRun = 0;
  function b64(bytes) { let s = ''; for (let i = 0; i < bytes.length; i++) s += String.fromCharCode(bytes[i]); return btoa(s); }
  window.__stopMic = function() {
    micRun++;
    try { if (proc) proc.disconnect(); if (stream) stream.getTracks().forEach(t => t.stop()); if (ctx) ctx.close(); } catch (e) {}
    stream = null; ctx = null; proc = null;
  };
  window.__startMic = async function() {
    const run = ++micRun;
    try {
      try { if (proc) proc.disconnect(); if (stream) stream.getTracks().forEach(t => t.stop()); if (ctx) ctx.close(); } catch (e) {}
      stream = null; ctx = null; proc = null;
      const opening = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1, echoCancellation: false, noiseSuppression: false, autoGainControl: false } });
      if (run !== micRun) { opening.getTracks().forEach(t => t.stop()); return; }
      stream = opening;
      ctx = new (window.AudioContext || window.webkitAudioContext)();
      const source = ctx.createMediaStreamSource(stream);
      proc = ctx.createScriptProcessor(2048, 1, 1);
      const ratio = ctx.sampleRate / 16000;
      proc.onaudioprocess = function(e) {
        if (run !== micRun) return;
        const input = e.inputBuffer.getChannelData(0);
        const frames = Math.max(1, Math.floor(input.length / ratio));
        const pcm = new Int16Array(frames);
        for (let i = 0; i < frames; i++) {
          const at = Math.floor(i * ratio), until = Math.min(input.length, Math.floor((i + 1) * ratio));
          let sum = 0, n = 0;
          for (let j = at; j < until; j++) { sum += input[j]; n++; }
          const s = Math.max(-1, Math.min(1, n ? sum / n : 0));
          pcm[i] = s < 0 ? s * 0x8000 : s * 0x7fff;
        }
        window.webkit.messageHandlers.mic.postMessage({ type: "audio", data: b64(new Uint8Array(pcm.buffer)) });
      };
      source.connect(proc); proc.connect(ctx.destination);
      window.webkit.messageHandlers.mic.postMessage({ type: "started" });
    } catch (e) {
      if (run === micRun) window.webkit.messageHandlers.mic.postMessage({ type: "error", message: String(e) });
    }
  };
  </script></body></html>
  """

  private func installWebView() {
    let config = WKWebViewConfiguration()
    config.mediaTypesRequiringUserActionForPlayback = []
    config.allowsInlineMediaPlayback = true
    micHandler.target = self
    config.userContentController.add(micHandler, name: "mic")
    webView = WKWebView(frame: .zero, configuration: config)
    webView.uiDelegate = self
    webView.alpha = 0.01
    webView.isUserInteractionEnabled = false
    view.addSubview(webView)
    webView.translatesAutoresizingMaskIntoConstraints = false
    NSLayoutConstraint.activate([
      webView.leadingAnchor.constraint(equalTo: view.leadingAnchor),
      webView.trailingAnchor.constraint(equalTo: view.trailingAnchor),
      webView.topAnchor.constraint(equalTo: view.topAnchor),
      webView.bottomAnchor.constraint(equalTo: view.bottomAnchor),
    ])
    // A secure origin (not an opaque one) so getUserMedia is available.
    webView.loadHTMLString(Self.micHTML, baseURL: URL(string: "https://localhost/"))
  }

  @available(iOS 15.0, *)
  func webView(_ webView: WKWebView, requestMediaCapturePermissionFor origin: WKSecurityOrigin,
               initiatedByFrame frame: WKFrameInfo, type: WKMediaCaptureType,
               decisionHandler: @escaping (WKPermissionDecision) -> Void) {
    decisionHandler(.grant)
  }

  func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
    guard message.name == "mic", let body = message.body as? [String: Any],
          let type = body["type"] as? String else { return }
    switch type {
    case "started":
      guard dictation != nil else {
        stopWebViewMic()
        return
      }
      setStatus(dictationMode == "ask" ? "Listening for your request…" : "Listening…")
    case "error":
      let why = body["message"] as? String ?? "The microphone could not be opened"
      failDictation("Voice is unavailable: \(why)")
    case "audio":
      guard dictation != nil else {
        stopWebViewMic()
        return
      }
      guard let encoded = body["data"] as? String, let data = Data(base64Encoded: encoded) else { return }
      let count = data.count / 2
      var samples = [Int16](repeating: 0, count: count)
      data.withUnsafeBytes { raw in
        for i in 0..<count {
          let lo = UInt16(raw[i * 2])
          let hi = UInt16(raw[i * 2 + 1]) << 8
          samples[i] = Int16(bitPattern: lo | hi)
        }
      }
      dictation?.send(samples: samples)
    default:
      break
    }
  }

  // ---- keyboard UI -------------------------------------------------------------

  private func installKeyboard() {
    let root = UIStackView()
    root.axis = .vertical
    root.spacing = 4
    root.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(root)
    NSLayoutConstraint.activate([
      root.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 4),
      root.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -4),
      root.topAnchor.constraint(equalTo: view.topAnchor, constant: 4),
      root.bottomAnchor.constraint(equalTo: view.bottomAnchor, constant: -4),
    ])

    statusLabel.textColor = UIColor(white: 0.72, alpha: 1)
    statusLabel.font = .systemFont(ofSize: 12)
    statusLabel.textAlignment = .center
    statusLabel.numberOfLines = 2
    statusLabel.heightAnchor.constraint(equalToConstant: 24).isActive = true
    root.addArrangedSubview(statusLabel)

    let actions = UIStackView()
    actions.axis = .horizontal
    actions.spacing = 4
    actions.distribution = .fillEqually
    for (button, title, action) in [
      (dictateButton, "Dictate", #selector(dictateTapped)),
      (askButton, "Ask", #selector(askTapped)),
      (rewriteButton, "Rewrite", #selector(rewriteTapped)),
      (undoButton, "Undo", #selector(undoTapped)),
    ] {
      styleAction(button, title)
      button.addTarget(self, action: action, for: .touchUpInside)
      button.heightAnchor.constraint(equalToConstant: 34).isActive = true
      actions.addArrangedSubview(button)
    }
    root.addArrangedSubview(actions)

    previewBox.axis = .vertical
    previewBox.spacing = 2
    previewBox.isHidden = true
    previewBox.backgroundColor = UIColor(white: 0.17, alpha: 1)
    previewLabel.textColor = .white
    previewLabel.font = .systemFont(ofSize: 14)
    previewLabel.numberOfLines = 4
    previewBox.addArrangedSubview(previewLabel)
    let previewActions = UIStackView()
    previewActions.axis = .horizontal
    previewActions.spacing = 4
    previewActions.distribution = .fillEqually
    styleAction(insertButton, "Insert")
    styleAction(cancelButton, "Cancel")
    insertButton.addTarget(self, action: #selector(insertTapped), for: .touchUpInside)
    cancelButton.addTarget(self, action: #selector(cancelTapped), for: .touchUpInside)
    insertButton.heightAnchor.constraint(equalToConstant: 32).isActive = true
    cancelButton.heightAnchor.constraint(equalToConstant: 32).isActive = true
    previewActions.addArrangedSubview(insertButton)
    previewActions.addArrangedSubview(cancelButton)
    previewBox.addArrangedSubview(previewActions)
    root.addArrangedSubview(previewBox)

    keysStack.axis = .vertical
    keysStack.spacing = 4
    root.addArrangedSubview(keysStack)
    addKeyRow("qwertyuiop")
    addKeyRow("asdfghjkl")
    addShiftRow()
    addBottomRow()
  }

  private func styleAction(_ button: UIButton, _ title: String) {
    button.setTitle(title, for: .normal)
    button.setTitleColor(.white, for: .normal)
    button.setTitleColor(UIColor(white: 0.45, alpha: 1), for: .disabled)
    button.titleLabel?.font = .systemFont(ofSize: 13)
    button.backgroundColor = UIColor(white: 0.25, alpha: 1)
    button.layer.cornerRadius = 6
  }

  private func keyButton(_ label: String) -> UIButton {
    let button = UIButton(type: .system)
    button.setTitle(label, for: .normal)
    button.setTitleColor(.white, for: .normal)
    button.titleLabel?.font = .systemFont(ofSize: label.count > 1 ? 12 : 19)
    button.backgroundColor = UIColor(white: 0.20, alpha: 1)
    button.layer.cornerRadius = 5
    button.heightAnchor.constraint(equalToConstant: 40).isActive = true
    return button
  }

  private func addKeyRow(_ letters: String) {
    let row = UIStackView()
    row.axis = .horizontal
    row.spacing = 3
    row.distribution = .fillEqually
    for letter in letters {
      let button = keyButton(String(letter))
      let text = String(letter)
      button.addAction(UIAction { [weak self] _ in self?.commit(text) }, for: .touchUpInside)
      letterButtons.append((button, text))
      row.addArrangedSubview(button)
    }
    keysStack.addArrangedSubview(row)
  }

  // A width tied to another view is activated only once both keys are in the
  // row: activating a constraint between views with no common ancestor
  // throws, and the keyboard died in viewDidLoad before iOS could show it.

  private func addShiftRow() {
    let row = UIStackView()
    row.axis = .horizontal
    row.spacing = 3
    // Not .fillEqually, which would fight the wider Shift and Del.
    row.distribution = .fill
    let shiftKey = keyButton("Shift")
    shiftKey.addAction(UIAction { [weak self] _ in self?.toggleShift() }, for: .touchUpInside)
    row.addArrangedSubview(shiftKey)
    var letters: [UIButton] = []
    for letter in "zxcvbnm" {
      let button = keyButton(String(letter))
      let text = String(letter)
      button.addAction(UIAction { [weak self] _ in self?.commit(text) }, for: .touchUpInside)
      letterButtons.append((button, text))
      letters.append(button)
      row.addArrangedSubview(button)
    }
    let delete = keyButton("Del")
    delete.addAction(UIAction { [weak self] _ in
      self?.clearUndo()
      self?.textDocumentProxy.deleteBackward()
    }, for: .touchUpInside)
    row.addArrangedSubview(delete)
    keysStack.addArrangedSubview(row)
    guard let first = letters.first else { return }
    var widths = letters.dropFirst().map { $0.widthAnchor.constraint(equalTo: first.widthAnchor) }
    widths.append(shiftKey.widthAnchor.constraint(equalTo: first.widthAnchor, multiplier: 1.4))
    widths.append(delete.widthAnchor.constraint(equalTo: shiftKey.widthAnchor))
    NSLayoutConstraint.activate(widths)
  }

  private func addBottomRow() {
    let row = UIStackView()
    row.axis = .horizontal
    row.spacing = 3
    row.distribution = .fill
    let globe = keyButton("Globe")
    globe.addAction(UIAction { [weak self] _ in self?.advanceToNextInputMode() }, for: .touchUpInside)
    row.addArrangedSubview(globe)
    let space = keyButton("Space")
    space.addAction(UIAction { [weak self] _ in self?.commit(" ") }, for: .touchUpInside)
    row.addArrangedSubview(space)
    let enter = keyButton("Return")
    enter.addAction(UIAction { [weak self] _ in
      self?.clearUndo()
      self?.textDocumentProxy.insertText("\n")
    }, for: .touchUpInside)
    row.addArrangedSubview(enter)
    keysStack.addArrangedSubview(row)
    NSLayoutConstraint.activate([
      space.widthAnchor.constraint(equalTo: row.widthAnchor, multiplier: 0.5),
      globe.widthAnchor.constraint(equalTo: enter.widthAnchor),
    ])
  }

  private func toggleShift() {
    shift.toggle()
    for (button, letter) in letterButtons {
      button.setTitle(shift ? letter.uppercased() : letter, for: .normal)
    }
  }

  private func commit(_ text: String) {
    clearUndo()
    textDocumentProxy.insertText(text)
  }

  private func clearUndo() {
    undoCount = 0
    undoText = ""
    undoOriginal = nil
    undoDocument = nil
    updateActionButtons()
  }

  private var fieldStillActive: Bool {
    viewIfLoaded?.window != nil
      && textDocumentProxy.documentIdentifier == actionDocument
      && KeyboardShared.loadToken() != nil
  }

  // ---- connection and context --------------------------------------------------

  private func setStatus(_ text: String) {
    statusLabel.text = text
  }

  private func refreshStatus() {
    config = KeyboardShared.loadConfig()
    token = KeyboardShared.loadToken()
    if config != clientConfig || token != clientToken {
      clientConfig = config
      clientToken = token
      client = config.flatMap { cfg in token.map { KeyboardClient(config: cfg, token: $0) } }
    }
    lockedOrSensitive = token == nil
    updateActionButtons()
    if !hasFullAccess {
      lockedOrSensitive = true
      updateActionButtons()
      setStatus("Allow Full Access in Jatayu's keyboard settings to use Jatayu")
      return
    }
    if config == nil {
      setStatus("Set up the keyboard in Jatayu → Settings")
      return
    }
    if token == nil {
      setStatus("Unlock this phone to use Jatayu")
      return
    }
    setStatus("Connecting…")
    let current = client
    work = Task { [weak self] in
      do {
        try await current?.ping()
        await MainActor.run { self?.setStatus("Jatayu ready") }
      } catch let error as KeyboardError {
        await MainActor.run { self?.setStatus(Self.errorLine(error)) }
      } catch {
        await MainActor.run { self?.setStatus("Computer unreachable — typing still works") }
      }
    }
  }

  private static func errorLine(_ error: KeyboardError) -> String {
    switch error.code {
    case "unauthorized": return "Reconnect the keyboard in Jatayu"
    case "locked": return "Unlock the vault on your computer"
    default: return "Computer unreachable — typing still works"
    }
  }

  private func updateActionButtons() {
    let ready = !lockedOrSensitive && config != nil && token != nil
    dictateButton.isEnabled = ready
    askButton.isEnabled = ready
    rewriteButton.isEnabled = ready
    dictateButton.setTitle(dictation != nil && dictationMode == "dictate" ? "Stop" : "Dictate", for: .normal)
    askButton.setTitle(dictation != nil && dictationMode == "ask" ? "Stop" : "Ask", for: .normal)
    undoButton.isEnabled = undoCount > 0 && fieldStillActive
  }

  private func contextText() -> String {
    let proxy = textDocumentProxy
    let before = String((proxy.documentContextBeforeInput ?? "").suffix(1000))
    let selected = proxy.selectedText ?? ""
    let after = String((proxy.documentContextAfterInput ?? "").prefix(1000))
    return before + selected + after
  }

  private func cancelWork() {
    work?.cancel()
    work = nil
    cancelDictation()
    clearUndo()
  }

  // ---- actions -----------------------------------------------------------------

  @objc private func dictateTapped() { toggleDictation(ask: false) }
  @objc private func askTapped() { toggleDictation(ask: true) }

  private func toggleDictation(ask: Bool) {
    if dictation != nil {
      finishDictation()
      return
    }
    guard !lockedOrSensitive, let current = client else { return }
    dictationMode = ask ? "ask" : "dictate"
    dictationContext = contextText()
    actionDocument = textDocumentProxy.documentIdentifier
    clearUndo()
    clearPreview()
    // Best effort: a keyboard extension may refuse the audio session; the
    // WebKit microphone shim still has a chance to start.
    try? AVAudioSession.sharedInstance().setCategory(.playAndRecord, mode: .measurement, options: [.defaultToSpeaker])
    try? AVAudioSession.sharedInstance().setActive(true)
    setStatus(ask ? "Listening for your request…" : "Listening…")
    let active = current.openDictation(listener: self)
    guard let active else {
      setStatus("The computer's address is not valid")
      return
    }
    dictation = active
    updateActionButtons()
    webView.evaluateJavaScript("window.__startMic(); undefined") { [weak self] _, error in
      if let error { self?.failDictation("Voice is unavailable: \(error.localizedDescription)") }
    }
  }

  private func stopWebViewMic() {
    webView.evaluateJavaScript("window.__stopMic(); undefined", completionHandler: nil)
    try? AVAudioSession.sharedInstance().setActive(false)
  }

  /// The person pressed Stop: ask the server for the words heard so far.
  private func finishDictation() {
    guard dictation != nil else { return }
    dictation?.stop()
    stopWebViewMic()
    setStatus("Finishing…")
  }

  private func cancelDictation() {
    dictation?.cancel()
    dictation = nil
    stopWebViewMic()
    clearPreview()
    updateActionButtons()
  }

  private func failDictation(_ message: String) {
    dictation?.cancel()
    dictation = nil
    stopWebViewMic()
    clearPreview()
    setStatus(message)
    updateActionButtons()
  }

  @objc private func rewriteTapped() {
    guard !lockedOrSensitive, let current = client else { return }
    let proxy = textDocumentProxy
    let selected = proxy.selectedText ?? ""
    let before = proxy.documentContextBeforeInput ?? ""
    let target = selected.isEmpty ? String(before.suffix(500)) : selected
    if target.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
      setStatus("Select some text, or put the cursor after it")
      return
    }
    let context = contextText()
    actionDocument = textDocumentProxy.documentIdentifier
    clearUndo()
    clearPreview()
    setStatus("Rewriting…")
    work = Task { [weak self] in
      do {
        let result = try await current.call("rewrite_selection", args: [
          "text": target,
          "action": "improve",
          "context": context,
        ])
        let text = result["result"] as? String ?? ""
        await MainActor.run {
          guard let self, !Task.isCancelled, self.fieldStillActive else { return }
          if text.isEmpty { self.setStatus("Nothing came back to insert") }
          else { self.showPreview(text, kind: "rewrite", original: target, selection: !selected.isEmpty) }
        }
      } catch let error as KeyboardError {
        await MainActor.run {
          guard let self, !Task.isCancelled else { return }
          self.setStatus(Self.errorLine(error))
        }
      } catch {
        await MainActor.run {
          guard let self, !Task.isCancelled else { return }
          self.setStatus("The computer could not be reached")
        }
      }
    }
  }

  @objc private func insertTapped() {
    let proxy = textDocumentProxy
    let text = pendingText
    if text.isEmpty { return }
    if !fieldStillActive || KeyboardShared.loadToken() == nil {
      setStatus("The field changed — try again")
      clearPreview()
      return
    }
    if pendingKind == "rewrite" {
      if pendingSelection {
        guard (proxy.selectedText ?? "") == pendingOriginal else {
          setStatus("The selection changed — try Rewrite again")
          clearPreview()
          return
        }
        proxy.insertText(text)
      } else {
        let before = proxy.documentContextBeforeInput ?? ""
        guard before.hasSuffix(pendingOriginal) else {
          setStatus("The text changed — try Rewrite again")
          clearPreview()
          return
        }
        for _ in 0..<pendingOriginal.count { proxy.deleteBackward() }
        proxy.insertText(text)
      }
      undoOriginal = pendingOriginal
    } else {
      proxy.insertText(text)
      undoOriginal = nil
    }
    undoCount = text.count
    undoText = text
    undoDocument = actionDocument
    pendingText = ""
    pendingKind = ""
    pendingOriginal = ""
    pendingSelection = false
    previewLabel.text = ""
    previewBox.isHidden = true
    updateActionButtons()
  }

  @objc private func cancelTapped() {
    if dictation != nil {
      finishDictation()
    } else {
      clearPreview()
    }
  }

  @objc private func undoTapped() {
    guard undoCount > 0, fieldStillActive, textDocumentProxy.documentIdentifier == undoDocument else {
      clearUndo()
      return
    }
    let before = textDocumentProxy.documentContextBeforeInput ?? ""
    guard before.hasSuffix(undoText) else {
      clearUndo()
      return
    }
    let count = undoCount
    let original = undoOriginal
    clearUndo()
    for _ in 0..<count { textDocumentProxy.deleteBackward() }
    if let original, !original.isEmpty { textDocumentProxy.insertText(original) }
    updateActionButtons()
  }

  private func showPreview(_ text: String, kind: String, original: String, selection: Bool) {
    guard fieldStillActive else { return }
    pendingText = text
    pendingKind = kind
    pendingOriginal = original
    pendingSelection = selection
    previewLabel.text = text
    insertButton.isHidden = false
    insertButton.setTitle(kind == "rewrite" ? "Replace" : "Insert", for: .normal)
    cancelButton.setTitle("Cancel", for: .normal)
    previewBox.isHidden = false
    setStatus("")
  }

  private func clearPreview() {
    pendingText = ""
    pendingKind = ""
    pendingOriginal = ""
    pendingSelection = false
    previewLabel.text = ""
    previewBox.isHidden = true
    insertButton.isHidden = false
  }
}

extension KeyboardViewController: KeyboardDictationListener {
  func dictationHeard(_ text: String) {
    if dictationMode == "ask" {
      setStatus("Listening: \(String(text.suffix(80)))")
    } else {
      previewLabel.text = text
      previewBox.isHidden = false
      insertButton.isHidden = true
      cancelButton.setTitle("Stop", for: .normal)
    }
  }

  func dictationEnded(text: String, reason: String) {
    dictation = nil
    stopWebViewMic()
    updateActionButtons()
    if reason == "cancelled" || reason == "failed" {
      clearPreview()
      setStatus(reason == "failed" ? "Dictation failed" : "Cancelled")
      return
    }
    if text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
      clearPreview()
      setStatus("Nothing heard")
      return
    }
    guard fieldStillActive else {
      clearPreview()
      setStatus("The field changed — try again")
      return
    }
    let mode = dictationMode
    let context = dictationContext
    let document = actionDocument
    guard let current = client else { return }
    setStatus(mode == "ask" ? "Thinking…" : "Writing it up…")
    work = Task { [weak self] in
      do {
        let args: JSONMap
        if mode == "ask" {
          args = ["text": text, "context": context]
        } else {
          args = ["text": text, "context": context, "clean": true]
        }
        let name = mode == "ask" ? "ask_assistant" : "dictate"
        let result = try await current.call(name, args: args)
        let output = result["result"] as? String ?? (mode == "ask" ? "" : text)
        await MainActor.run {
          guard let self, !Task.isCancelled,
                self.fieldStillActive, self.actionDocument == document else { return }
          if output.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            self.setStatus("No answer came back")
          } else {
            self.showPreview(output, kind: mode, original: "", selection: false)
          }
        }
      } catch let error as KeyboardError {
        await MainActor.run {
          guard let self, !Task.isCancelled else { return }
          if mode == "dictate" && self.fieldStillActive {
            self.showPreview(text, kind: mode, original: "", selection: false)
          } else if mode == "ask" {
            self.setStatus(Self.errorLine(error))
          }
        }
      } catch {
        await MainActor.run {
          guard let self, !Task.isCancelled else { return }
          if mode == "dictate" && self.fieldStillActive {
            self.showPreview(text, kind: mode, original: "", selection: false)
          } else if mode == "ask" {
            self.setStatus("The computer could not be reached")
          }
        }
      }
    }
  }

  func dictationFailed(message: String, code: String) {
    failDictation(code == "unauthorized" ? "Reconnect the keyboard in Jatayu"
                   : code == "locked" ? "Unlock the vault on your computer" : message)
  }
}

private final class WeakMicHandler: NSObject, WKScriptMessageHandler {
  weak var target: KeyboardViewController?

  func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
    target?.userContentController(userContentController, didReceive: message)
  }
}
