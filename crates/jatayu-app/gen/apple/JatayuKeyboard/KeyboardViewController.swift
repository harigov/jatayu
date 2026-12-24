// Jatayu's iPhone keyboard: voice, rewriting and Ask over keys that look and
// behave as the phone's own do (KeyboardKeys.swift), and still type when the
// computer is out of reach. The microphone is a web page's
// (KeyboardMicrophone.swift): iOS gives a keyboard none.
//
// The bar over the keys is where iOS has its suggestions: Ask and Rewrite at
// one end and the microphone at the other. When there is something to say --
// why Jatayu cannot help here, what is being heard -- the words take the place
// of the buttons. A keyboard cannot open its app, so what needs doing there is
// said in full.
//
// What is dictated goes in the field while it is being said, marked as words
// not yet settled are (`InField`), and the written-up text takes its place at
// the end. A request to Ask is only heard: its words stay in the bar.
//
// In a field that is private (`isPrivate`, at the end) the keyboard only
// types: nothing is heard, read from it or sent.

import UIKit

/// The keys click as the system's do, where the person has clicks on. Said of
/// the system's class so that the view it made for the keyboard can stay: one
/// of our own in its place is given no height.
extension UIInputView: @retroactive UIInputViewAudioFeedback {
  public var enableInputClicksWhenVisible: Bool { true }
}

final class KeyboardViewController: UIInputViewController {
  private static let barHeight: CGFloat = KeyboardLook.flat ? 36 : 47

  private var keys: KeyboardKeys!
  private var microphone: KeyboardMicrophone!
  private let bar = UIStackView()
  private let message = UILabel()
  private let askButton = UIButton(type: .system)
  private let rewriteButton = UIButton(type: .system)
  private let undoButton = UIButton(type: .system)
  private let micButton = UIButton(type: .system)
  private let previewBox = UIView()
  private let previewLabel = UILabel()
  private let insertButton = UIButton(type: .system)
  private let cancelButton = UIButton(type: .system)
  private var height: NSLayoutConstraint!
  private var lookSize = CGSize.zero
  private var lookDark = false

  private var config: KeyboardShared.Config?
  private var token: String?
  private var client: KeyboardClient?
  private var ready = false
  /// The field is nobody's business but the person's.
  private var inPrivate = false
  /// What the bar says, or empty to show its buttons.
  private var statusLine = ""
  private var clearNotice: Timer?
  private var actionDocument: UUID?
  private var dictation: KeyboardDictation?
  private var dictationMode = ""
  private var dictationContext = ""

  /// Dictated words in the field, marked: still to be changed.
  private struct InField {
    var text = ""
    /// What they were before, for a field a moment behind.
    var last = ""
    /// A space, where they follow on from a word.
    let lead: String
    /// What was selected, which they took the place of.
    let replaced: String
    /// The field has been seen to say they are before the cursor. Not every
    /// one counts marked text there.
    var seen = false
  }
  private var inField: InField?

  private var pendingText = ""
  private var pendingKind = ""
  private var pendingOriginal = ""
  private var pendingSelection = false
  private var undoText = ""
  private var undoOriginal: String?
  private var undoDocument: UUID?
  private var lastSpaceAt: TimeInterval = 0
  private var openedType: UIKeyboardType?
  private var work: Task<Void, Never>?

  // ---- the view ------------------------------------------------------------------

  override func viewDidLoad() {
    super.viewDidLoad()
    // The bar has a microphone: without this iOS shows its own under the keys.
    hasDictationKey = true
    keys = KeyboardKeys(look: KeyboardLook(dark: false, size: UIScreen.main.bounds.size, pad: isPad))
    keys.delegate = self
    microphone = KeyboardMicrophone(host: view)
    microphone.delegate = self
    makeBar()
    makePreview()
    for part in [previewBox, bar, keys!] {
      part.translatesAutoresizingMaskIntoConstraints = false
      view.addSubview(part)
    }
    height = view.heightAnchor.constraint(equalToConstant: Self.barHeight + keys.wantedHeight)
    // The system has a height of its own for a moment while it puts the
    // keyboard up, and must be let have it.
    height.priority = .init(999)
    let keysHeight = keys.heightAnchor.constraint(equalToConstant: keys.wantedHeight)
    keysHeight.identifier = "keys"
    NSLayoutConstraint.activate([
      height, keysHeight,
      keys.leadingAnchor.constraint(equalTo: view.leadingAnchor),
      keys.trailingAnchor.constraint(equalTo: view.trailingAnchor),
      keys.bottomAnchor.constraint(equalTo: view.bottomAnchor),
      bar.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor, constant: KeyboardLook.flat ? 6.5 : 4),
      // The microphone's circle is narrower than what takes its touches.
      bar.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor, constant: -0.5),
      bar.bottomAnchor.constraint(equalTo: keys.topAnchor),
      bar.heightAnchor.constraint(equalToConstant: Self.barHeight),
      previewBox.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor, constant: 6),
      previewBox.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor, constant: -6),
      previewBox.bottomAnchor.constraint(equalTo: bar.topAnchor),
    ])
    updateBar()
  }

  private var isPad: Bool { traitCollection.userInterfaceIdiom == .pad }

  override func viewWillLayoutSubviews() {
    super.viewWillLayoutSubviews()
    keys.setGlobe(needsInputModeSwitchKey)
    applyLook()
    fitHeight()
  }

  override func traitCollectionDidChange(_ previous: UITraitCollection?) {
    super.traitCollectionDidChange(previous)
    if isViewLoaded { applyLook() }
  }

  private func applyLook() {
    let screen = view.window?.windowScene?.screen.bounds.size ?? UIScreen.main.bounds.size
    // A field may ask for a dark keyboard in a light app.
    let dark = textDocumentProxy.keyboardAppearance == .dark || traitCollection.userInterfaceStyle == .dark
    guard screen != lookSize || dark != lookDark else { return }
    lookSize = screen
    lookDark = dark
    keys.use(KeyboardLook(dark: dark, size: screen, pad: isPad))
    let look = keys.look
    previewBox.backgroundColor = dark ? UIColor(white: 0.25, alpha: 1) : .white
    previewLabel.textColor = look.ink
    updateBar()
  }

  private func fitHeight() {
    let wanted = keys.wantedHeight
    keys.constraints.first { $0.identifier == "keys" }?.constant = wanted
    var all = wanted + Self.barHeight
    if !previewBox.isHidden, view.bounds.width > 0 {
      let width = view.bounds.width - view.safeAreaInsets.left - view.safeAreaInsets.right - 12
      all += 6 + previewBox.systemLayoutSizeFitting(
        CGSize(width: width, height: 0), withHorizontalFittingPriority: .required,
        verticalFittingPriority: .fittingSizeLevel).height
    }
    if height.constant != all { height.constant = all }
  }

  private func makeBar() {
    message.numberOfLines = 2
    message.adjustsFontSizeToFitWidth = true
    message.minimumScaleFactor = 0.8
    message.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
    message.setContentHuggingPriority(.defaultLow, for: .horizontal)
    askButton.addAction(UIAction { [weak self] _ in self?.toggleDictation(ask: true) }, for: .touchUpInside)
    rewriteButton.addAction(UIAction { [weak self] _ in self?.rewrite() }, for: .touchUpInside)
    undoButton.addAction(UIAction { [weak self] _ in self?.undo() }, for: .touchUpInside)
    micButton.addAction(UIAction { [weak self] _ in self?.toggleDictation(ask: false) }, for: .touchUpInside)
    let gap = UIView()
    gap.setContentHuggingPriority(.init(1), for: .horizontal)
    gap.setContentCompressionResistancePriority(.init(1), for: .horizontal)
    for part in [askButton, rewriteButton, undoButton, message, gap, micButton] { bar.addArrangedSubview(part) }
    bar.alignment = .center
    bar.spacing = 8
    for button in [askButton, rewriteButton, undoButton, micButton] {
      button.configurationUpdateHandler = { button in
        UIView.animate(withDuration: 0.15, delay: 0, options: .allowUserInteraction) {
          button.transform = button.isHighlighted ? CGAffineTransform(scaleX: 0.94, y: 0.94) : .identity
        }
      }
      let tall: CGFloat = button === micButton ? 36 : 32
      button.heightAnchor.constraint(equalToConstant: tall).isActive = true
    }
    micButton.widthAnchor.constraint(equalToConstant: 44).isActive = true
    undoButton.widthAnchor.constraint(equalToConstant: 32).isActive = true
  }

  private func makePreview() {
    // From iOS 26 the keyboard's own corners are round, and this sits in them.
    previewBox.layer.cornerRadius = KeyboardLook.flat ? 26 : 12
    previewBox.layer.cornerCurve = .continuous
    previewBox.isHidden = true
    previewLabel.font = .systemFont(ofSize: 16)
    previewLabel.numberOfLines = 4
    var plain = UIButton.Configuration.plain()
    plain.title = "Cancel"
    cancelButton.configuration = plain
    cancelButton.addAction(UIAction { [weak self] _ in self?.clearPreview() }, for: .touchUpInside)
    var filled = UIButton.Configuration.filled()
    filled.cornerStyle = .capsule
    insertButton.configuration = filled
    insertButton.addAction(UIAction { [weak self] _ in self?.insertPending() }, for: .touchUpInside)
    let actions = UIStackView(arrangedSubviews: [UIView(), cancelButton, insertButton])
    actions.spacing = 4
    let all = UIStackView(arrangedSubviews: [previewLabel, actions])
    all.axis = .vertical
    all.spacing = 6
    all.translatesAutoresizingMaskIntoConstraints = false
    previewBox.addSubview(all)
    NSLayoutConstraint.activate([
      all.leadingAnchor.constraint(equalTo: previewBox.leadingAnchor, constant: KeyboardLook.flat ? 18 : 14),
      all.trailingAnchor.constraint(equalTo: previewBox.trailingAnchor, constant: KeyboardLook.flat ? -10 : -8),
      all.topAnchor.constraint(equalTo: previewBox.topAnchor, constant: KeyboardLook.flat ? 16 : 12),
      all.bottomAnchor.constraint(equalTo: previewBox.bottomAnchor, constant: KeyboardLook.flat ? -10 : -8),
    ])
  }

  private func chip(_ title: String, _ image: UIImage?) -> UIButton.Configuration {
    var look = UIButton.Configuration.plain()
    look.image = image
    look.imagePadding = 5
    look.baseForegroundColor = keys.look.ink
    look.background.backgroundColor = keys.look.chip
    look.cornerStyle = .capsule
    look.contentInsets = NSDirectionalEdgeInsets(top: 0, leading: 11, bottom: 0, trailing: 13)
    look.titleLineBreakMode = .byClipping
    look.attributedTitle = AttributedString(
      title, attributes: AttributeContainer([.font: UIFont.systemFont(ofSize: 15, weight: .medium)]))
    return look
  }

  /// The bar's words, clear of the keyboard's corner, with a lock before them
  /// where the field is private.
  private func said(_ text: String, listening: Bool) -> NSAttributedString {
    let line = NSMutableParagraphStyle()
    line.firstLineHeadIndent = 6
    line.headIndent = 6
    // What is being heard is read at its end, where the new words are.
    line.lineBreakMode = listening ? .byTruncatingHead : .byTruncatingTail
    let all = NSMutableAttributedString()
    let style = UIImage.SymbolConfiguration(pointSize: 12, weight: .semibold)
    if inPrivate, let lock = UIImage(systemName: "lock.fill", withConfiguration: style) {
      all.append(NSAttributedString(attachment: NSTextAttachment(image: lock.withRenderingMode(.alwaysTemplate))))
      all.append(NSAttributedString(string: "  "))
    }
    all.append(NSAttributedString(string: text))
    all.addAttributes(
      [.font: UIFont.systemFont(ofSize: 14), .foregroundColor: keys.look.quiet, .paragraphStyle: line],
      range: NSRange(location: 0, length: all.length))
    return all
  }

  /// Show the bar's buttons, or what it has to say in their place.
  private func updateBar() {
    let listening = dictation != nil
    let buttons = ready && !listening && statusLine.isEmpty
    askButton.configuration = chip("Ask", KeyboardGlint.symbol("sparkles", size: 14))
    rewriteButton.configuration = chip("Rewrite", KeyboardGlint.symbol("pencil.line", size: 14))
    // Only its icon: beside the other two its name would not fit a narrow phone.
    var undo = chip("", KeyboardGlint.symbol("arrow.uturn.backward", size: 13))
    undo.attributedTitle = nil
    undo.contentInsets = .zero
    undoButton.configuration = undo
    undoButton.accessibilityLabel = "Undo"
    askButton.isHidden = !buttons
    rewriteButton.isHidden = !buttons
    undoButton.isHidden = !(buttons && !undoText.isEmpty)
    message.isHidden = statusLine.isEmpty
    message.attributedText = said(statusLine, listening: listening)
    var mic = UIButton.Configuration.plain()
    mic.image = KeyboardGlint.microphone(listening: listening, chip: keys.look.chip)
    mic.contentInsets = .zero
    micButton.configuration = mic
    micButton.accessibilityLabel = listening ? "Stop" : "Dictate"
    micButton.isHidden = !ready
  }

  /// Say `text` in the bar until something else is said.
  private func setStatus(_ text: String) {
    clearNotice?.invalidate()
    clearNotice = nil
    statusLine = text
    updateBar()
  }

  /// Say `text` for a moment, then give the buttons back.
  private func notice(_ text: String) {
    setStatus(text)
    UIAccessibility.post(notification: .announcement, argument: text)
    clearNotice = .scheduledTimer(withTimeInterval: 4, repeats: false) { [weak self] _ in self?.setStatus("") }
  }

  // ---- coming and going ----------------------------------------------------------

  override func viewWillAppear(_ animated: Bool) {
    super.viewWillAppear(animated)
    openField()
    refreshStatus()
  }

  override func viewDidAppear(_ animated: Bool) {
    super.viewDidAppear(animated)
    // The window waits to see whether a touch near an edge is the system's
    // gesture, which makes q, a and p slow to answer.
    view.window?.gestureRecognizers?.forEach { $0.delaysTouchesBegan = false }
    if ready { microphone.warm() }
  }

  override func viewDidDisappear(_ animated: Bool) {
    super.viewDidDisappear(animated)
    work?.cancel()
    work = nil
    settleInField()
    endDictation(cancel: true)
    clearPreview()
    clearUndo()
    setStatus("")
    microphone.close()
    client?.close()
    client = nil
    openedType = nil
  }

  deinit {
    clearNotice?.invalidate()
    work?.cancel()
    dictation?.cancel()
  }

  /// Turn to the face a new field opens with.
  private func openField() {
    let type = textDocumentProxy.keyboardType ?? .default
    if type != openedType {
      openedType = type
      keys.open(type: type)
      view.setNeedsLayout()
    }
    followField()
  }

  /// What the field wants at the cursor: a capital, a name for Return.
  private func followField() {
    let proxy = textDocumentProxy
    let empty = proxy.enablesReturnKeyAutomatically == true && !proxy.hasText
    keys.setReturn(proxy.returnKeyType ?? .default, enabled: !empty)
    keys.autoShift(wantsCapital())
  }

  private func wantsCapital() -> Bool {
    let proxy = textDocumentProxy
    let before = proxy.documentContextBeforeInput ?? ""
    switch proxy.autocapitalizationType ?? .sentences {
    case .none: return false
    case .allCharacters: return true
    case .words: return before.last.map { $0.isWhitespace } ?? true
    default:
      guard let last = before.last else { return true }
      if last.isNewline { return true }
      guard last.isWhitespace else { return false }
      let said = before.reversed().first { !$0.isWhitespace && !"\"'”’)]".contains($0) }
      return said.map { ".!?…".contains($0) } ?? true
    }
  }

  override func textDidChange(_ textInput: UITextInput?) {
    super.textDidChange(textInput)
    guard isViewLoaded else { return }
    applyLook()
    followPrivacy()
    openField()
  }

  override func selectionDidChange(_ textInput: UITextInput?) {
    super.selectionDidChange(textInput)
    guard isViewLoaded else { return }
    followPrivacy()
    followField()
  }

  // ---- connection and context ------------------------------------------------------

  /// The cursor may have gone to another field with the keyboard still up.
  private func followPrivacy() {
    guard textDocumentProxy.isPrivate != inPrivate else { return }
    refreshStatus()
    if ready, view.window != nil { microphone.warm() }
  }

  private func refreshStatus() {
    ready = false
    inPrivate = textDocumentProxy.isPrivate
    client?.close()
    client = nil
    config = nil
    token = nil
    if inPrivate {
      work?.cancel()
      endDictation(cancel: true)
      clearPreview()
      clearUndo()
      microphone.close()
      setStatus("Voice and Ask are off in private fields")
      return
    }
    guard hasFullAccess else {
      setStatus("To dictate, allow Full Access: Settings → Jatayu → Keyboards")
      return
    }
    switch KeyboardShared.readToken() {
    case .locked:
      setStatus("Unlock this iPhone to use Jatayu")
      return
    case .missing:
      setStatus("Open Jatayu once to connect this keyboard")
      return
    case .found(let found):
      token = found
    }
    guard let saved = KeyboardShared.loadConfig(), let token else {
      setStatus("Open Jatayu once to connect this keyboard")
      return
    }
    config = saved
    let current = KeyboardClient(config: saved, token: token)
    client = current
    ready = true
    setStatus("")
    // Ask the computer whether it is there, and say so only if it is not.
    Task { [weak self] in
      do { try await current.ping() } catch {
        await MainActor.run {
          guard let self, self.client === current, self.dictation == nil, self.statusLine.isEmpty else { return }
          self.problem(error)
        }
      }
    }
  }

  /// Say what the computer said no with. A token it no longer knows is
  /// forgotten, so that the app makes a new one the next time it opens.
  private func problem(_ error: Error) {
    let error = error as? KeyboardError
    switch error?.code {
    case "unauthorized":
      if KeyboardShared.loadToken() == token { KeyboardShared.clear() }
      ready = false
      setStatus("Open Jatayu once to reconnect this keyboard")
    case "locked": notice("Unlock the vault on your computer")
    case "network", "http", nil: notice("Can’t reach your computer")
    default: notice(error?.message ?? "")
    }
  }

  private func contextText() -> String {
    let proxy = textDocumentProxy
    let before = String((proxy.documentContextBeforeInput ?? "").suffix(1000))
    let selected = String((proxy.selectedText ?? "").prefix(2000))
    let after = String((proxy.documentContextAfterInput ?? "").prefix(1000))
    return before + selected + after
  }

  /// Which field this is. Read by hand: the property says it is always there,
  /// and is nil in some apps, which stops the keyboard dead.
  private func fieldID() -> UUID? {
    let name = NSSelectorFromString("documentIdentifier")
    guard let proxy = textDocumentProxy as? NSObject, proxy.responds(to: name) else { return nil }
    return proxy.perform(name)?.takeUnretainedValue() as? UUID
  }

  private var fieldStillActive: Bool {
    viewIfLoaded?.window != nil && fieldID() == actionDocument && !textDocumentProxy.isPrivate
  }

  /// Asked again when a button is pressed: the field can have changed since
  /// the bar was drawn.
  private var mayRead: Bool {
    followPrivacy()
    return ready && !inPrivate
  }

  // ---- dictating and asking ----------------------------------------------------------

  private func toggleDictation(ask: Bool) {
    // In a private field this ends one under way, unsent.
    followPrivacy()
    if let dictation {
      dictation.stop()
      microphone.stop()
      setStatus("Finishing…")
      return
    }
    guard mayRead, let client else { return }
    dictationMode = ask ? "ask" : "dictate"
    dictationContext = contextText()
    actionDocument = fieldID()
    work?.cancel()
    settleInField()
    clearUndo()
    clearPreview()
    guard let session = client.openDictation(listener: self) else {
      notice("Your computer’s address is not valid")
      return
    }
    dictation = session
    setStatus(ask ? "Listening for your request…" : "Listening…")
    microphone.start()
  }

  private func endDictation(cancel: Bool) {
    if cancel { dictation?.cancel() }
    dictation = nil
    microphone.stop()
  }

  /// Show the words heard so far in the field, in place of those shown before.
  /// False when this is not the field they are for.
  private func showInField(_ heard: String) -> Bool {
    guard fieldStillActive else { return false }
    if cursorMoved {
      settleInField()
      endDictation(cancel: true)
      notice("Stopped: the cursor moved")
      return true
    }
    let proxy = textDocumentProxy
    if inField == nil {
      let before = proxy.documentContextBeforeInput?.last
      let follows = before.map { !$0.isWhitespace && !"([{\"'“‘".contains($0) } ?? false
      inField = InField(lead: follows ? " " : "", replaced: proxy.selectedText ?? "")
    }
    mark(heard)
    return true
  }

  private func mark(_ text: String) {
    guard var shown = inField else { return }
    let words = text.isEmpty ? "" : shown.lead + text
    guard words != shown.text else { return }
    let end = NSRange(location: (words as NSString).length, length: 0)
    textDocumentProxy.setMarkedText(words, selectedRange: end)
    shown.last = shown.text
    shown.text = words
    inField = shown
  }

  /// Somebody touched the field somewhere else, which settles the words there
  /// as they are: marking them again would write them twice.
  private var cursorMoved: Bool {
    guard let shown = inField, !shown.text.isEmpty else { return false }
    let before = textDocumentProxy.documentContextBeforeInput ?? ""
    if [shown.text, shown.last].contains(where: { !$0.isEmpty && before.hasSuffix($0.suffix(20)) }) {
      inField?.seen = true
      return false
    }
    return shown.seen
  }

  /// Leave the words in the field as they are. Undo takes them out, and puts
  /// back what they took the place of.
  private func settleInField() {
    guard let shown = inField else { return }
    inField = nil
    textDocumentProxy.unmarkText()
    guard !shown.text.isEmpty else { return }
    undoText = shown.text
    undoOriginal = shown.replaced.isEmpty ? nil : shown.replaced
    undoDocument = actionDocument
    updateBar()
  }

  /// Put `text` in the field in place of the words shown there. When it is
  /// empty, what they took the place of is put back.
  private func finishInField(_ text: String) {
    guard fieldStillActive, !cursorMoved, let shown = inField else {
      settleInField()
      setStatus("")
      return
    }
    if text.isEmpty {
      let end = NSRange(location: (shown.replaced as NSString).length, length: 0)
      textDocumentProxy.setMarkedText(shown.replaced, selectedRange: end)
      textDocumentProxy.unmarkText()
      inField = nil
    } else {
      mark(text)
      settleInField()
    }
    setStatus("")
  }

  /// A key was pressed: the words shown are kept as they are, and what was
  /// still to come of them is not waited for.
  private func typing() {
    guard inField != nil else {
      clearUndo()
      return
    }
    settleInField()
    clearUndo()
    work?.cancel()
    endDictation(cancel: true)
    setStatus("")
  }

  private func write(_ heard: String) {
    guard mayRead, let client else {
      settleInField()
      return
    }
    let mode = dictationMode
    setStatus(mode == "ask" ? "Thinking…" : "Writing it up…")
    var args: JSONMap = ["text": heard, "context": dictationContext]
    if mode == "dictate" { args["clean"] = true }
    ask(client, mode == "ask" ? "ask_assistant" : "dictate", args) { [weak self] answer in
      switch answer {
      case .success(let text) where mode == "dictate" && self?.inField != nil:
        self?.finishInField(text.isEmpty ? heard : text)
      case .failure where mode == "dictate" && self?.inField != nil: self?.finishInField(heard)
      case .success(let text) where !text.isEmpty: self?.showPreview(text, kind: mode)
      // Keep what was heard rather than losing it when the computer refuses.
      case _ where mode == "dictate": self?.showPreview(heard, kind: mode)
      case .success: self?.notice("No answer came back")
      case .failure(let error): self?.problem(error)
      }
    }
  }

  private func rewrite() {
    guard mayRead, let client else { return }
    let selected = textDocumentProxy.selectedText ?? ""
    let target = selected.isEmpty ? String((textDocumentProxy.documentContextBeforeInput ?? "").suffix(500)) : selected
    if target.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
      notice("Select some text, or put the cursor after it")
      return
    }
    actionDocument = fieldID()
    clearUndo()
    clearPreview()
    setStatus("Rewriting…")
    let args: JSONMap = ["text": target, "action": "improve", "context": contextText()]
    ask(client, "rewrite_selection", args) { [weak self] answer in
      switch answer {
      case .success(let text) where !text.isEmpty:
        self?.showPreview(text, kind: "rewrite", original: target, selection: !selected.isEmpty)
      case .success: self?.notice("Nothing came back to insert")
      case .failure(let error): self?.problem(error)
      }
    }
  }

  /// One command to the computer, answered here unless something else was
  /// asked since.
  private func ask(
    _ client: KeyboardClient, _ name: String, _ args: JSONMap,
    then: @escaping (Result<String, Error>) -> Void
  ) {
    work?.cancel()
    work = Task {
      let answer: Result<String, Error>
      do {
        let result = try await client.call(name, args: args)
        answer = .success((result["result"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines))
      } catch {
        answer = .failure(error)
      }
      await MainActor.run {
        if !Task.isCancelled { then(answer) }
      }
    }
  }

  // ---- what came back ----------------------------------------------------------------

  private func showPreview(_ text: String, kind: String, original: String = "", selection: Bool = false) {
    guard fieldStillActive else {
      notice("The field changed. Try again.")
      return
    }
    pendingText = text
    pendingKind = kind
    pendingOriginal = original
    pendingSelection = selection
    previewLabel.text = text
    insertButton.configuration?.title = kind == "rewrite" ? "Replace" : "Insert"
    previewBox.isHidden = false
    setStatus("")
    fitHeight()
  }

  private func clearPreview() {
    pendingText = ""
    pendingKind = ""
    pendingOriginal = ""
    pendingSelection = false
    previewLabel.text = ""
    if !previewBox.isHidden {
      previewBox.isHidden = true
      fitHeight()
    }
  }

  private func insertPending() {
    let proxy = textDocumentProxy
    let text = pendingText
    if text.isEmpty { return }
    let (kind, original, selection) = (pendingKind, pendingOriginal, pendingSelection)
    clearPreview()
    guard fieldStillActive else {
      notice("The field changed. Try again.")
      return
    }
    if kind == "rewrite", selection {
      guard (proxy.selectedText ?? "") == original else {
        notice("The selection changed. Try Rewrite again.")
        return
      }
    } else if kind == "rewrite" {
      guard (proxy.documentContextBeforeInput ?? "").hasSuffix(original) else {
        notice("The text changed. Try Rewrite again.")
        return
      }
      for _ in 0..<original.count { proxy.deleteBackward() }
    }
    proxy.insertText(text)
    undoOriginal = kind == "rewrite" ? original : nil
    undoText = text
    undoDocument = actionDocument
    updateBar()
  }

  private func undo() {
    let (text, original) = (undoText, undoOriginal)
    let same = !text.isEmpty && fieldID() == undoDocument
    clearUndo()
    let proxy = textDocumentProxy
    guard same, (proxy.documentContextBeforeInput ?? "").hasSuffix(text) else { return }
    for _ in 0..<text.count { proxy.deleteBackward() }
    if let original, !original.isEmpty { proxy.insertText(original) }
  }

  private func clearUndo() {
    guard !undoText.isEmpty else { return }
    undoText = ""
    undoOriginal = nil
    undoDocument = nil
    updateBar()
  }
}

// ---- what the keys do ----------------------------------------------------------------

extension KeyboardViewController: KeyboardKeysDelegate {
  func keysTyped(_ text: String) {
    typing()
    textDocumentProxy.insertText(text)
    followField()
  }

  func keysSpaced() {
    typing()
    let proxy = textDocumentProxy
    // Two spaces quickly after a word are a full stop, as on the phone's own.
    let now = ProcessInfo.processInfo.systemUptime
    let quick = now - lastSpaceAt < 1.1
    lastSpaceAt = now
    if quick, let before = proxy.documentContextBeforeInput?.suffix(2), before.count == 2, before.last == " ",
       let word = before.first, word.isLetter || word.isNumber || ")]\"'”’".contains(word) {
      lastSpaceAt = 0
      proxy.deleteBackward()
      proxy.insertText(". ")
    } else {
      proxy.insertText(" ")
    }
    followField()
  }

  func keysDeleted(word: Bool) {
    typing()
    let proxy = textDocumentProxy
    var count = 1
    if word, proxy.selectedText == nil, let before = proxy.documentContextBeforeInput {
      let spaces = before.reversed().prefix { $0.isWhitespace }.count
      count = max(1, spaces + before.dropLast(spaces).reversed().prefix { !$0.isWhitespace }.count)
    }
    for _ in 0..<count { proxy.deleteBackward() }
    followField()
  }

  func keysEntered() {
    typing()
    textDocumentProxy.insertText("\n")
    followField()
  }

  func keysMovedCursor(by: Int) {
    typing()
    textDocumentProxy.adjustTextPosition(byCharacterOffset: by)
  }

  func keysGlobe(from view: UIView, with event: UIEvent) {
    handleInputModeList(from: view, with: event)
  }

  func keysNextKeyboard() {
    advanceToNextInputMode()
  }
}

// ---- what is heard -------------------------------------------------------------------

extension KeyboardViewController: KeyboardMicrophoneDelegate {
  func microphoneHeard(_ samples: [Int16]) {
    dictation?.send(samples: samples)
  }

  func microphoneFailed(_ message: String) {
    guard dictation != nil else { return }
    settleInField()
    endDictation(cancel: true)
    notice(message)
  }
}

extension KeyboardViewController: KeyboardDictationListener {
  func dictationHeard(_ text: String) {
    // Nothing after all, of what seemed to be something, is shown as that.
    guard dictation != nil, !text.isEmpty || inField != nil else { return }
    if dictationMode == "dictate", showInField(text) { return }
    setStatus(text.isEmpty ? "Listening…" : text)
  }

  func dictationEnded(text: String, reason: String) {
    guard dictation != nil else { return }
    endDictation(cancel: false)
    if reason == "cancelled" || reason == "failed" {
      settleInField()
      notice(reason == "failed" ? "Dictation failed" : "Cancelled")
    } else if text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
      finishInField("")
      notice("Nothing heard")
    } else {
      write(text)
    }
  }

  func dictationFailed(message: String, code: String) {
    guard dictation != nil else { return }
    settleInField()
    endDictation(cancel: false)
    problem(KeyboardError(code: code, message: message))
  }
}

// ---- private fields ------------------------------------------------------------------

/// What a field says it holds, where that is nobody's business but the
/// person's: passwords, codes sent to sign in with, and all of a bank card.
private let privateContent: Set<UITextContentType> = {
  var all: Set<UITextContentType> = [.password, .newPassword, .oneTimeCode, .creditCardNumber]
  if #available(iOS 17.0, *) {
    all.formUnion([
      .creditCardExpiration, .creditCardExpirationMonth, .creditCardExpirationYear, .creditCardSecurityCode,
      .creditCardType, .creditCardName, .creditCardGivenName, .creditCardMiddleName, .creditCardFamilyName,
    ])
  }
  return all
}()

extension UITextDocumentProxy {
  /// Android's keyboard has the same rule (`KeyboardPrivacy.kt`). iOS puts its
  /// own keyboard over a field that hides what is typed, a telephone number and
  /// a card number; the rest is up to this one. A field that opens on digits
  /// counts whatever it says: a code and a PIN are often no more than a number
  /// field. Of a web page's field iOS says only which keys it wants.
  var isPrivate: Bool {
    if isSecureTextEntry == true { return true }
    if KeyboardLayout.first(keyboardType ?? .default) != .letters { return true }
    guard let content = textContentType ?? nil else { return false }
    return privateContent.contains(content)
  }
}
