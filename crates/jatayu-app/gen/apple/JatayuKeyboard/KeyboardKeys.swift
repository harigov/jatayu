// The keys. The view takes every touch itself and gives it to the nearest key,
// so the gaps between keys type and two thumbs can overlap; a view for each key
// draws it, and is what VoiceOver finds and presses.

import UIKit

/// What pressing the keys asks for.
protocol KeyboardKeysDelegate: AnyObject {
  func keysTyped(_ text: String)
  func keysSpaced()
  /// `word` once Delete has been held long enough to take whole words.
  func keysDeleted(word: Bool)
  func keysEntered()
  /// The cursor, dragged along the space bar.
  func keysMovedCursor(by: Int)
  /// Every touch on the globe: a tap goes to the next keyboard and holding
  /// it lists them all, both of which are the system's to do.
  func keysGlobe(from view: UIView, with event: UIEvent)
  func keysNextKeyboard()
}

final class KeyboardKeys: UIView {
  enum Shift { case off, once, locked }

  weak var delegate: KeyboardKeysDelegate?

  private(set) var look: KeyboardLook
  private var faces: KeyFaces = .letters
  private var type: UIKeyboardType = .default
  private var returnKey: UIReturnKeyType = .default
  private var returnEnabled = true
  private var globe = false
  private var rows: [[KeyView]] = []
  private var shift: Shift = .off
  private var shiftAt: TimeInterval = 0
  /// Shift pressed for the next letter: the field's own wish waits for it.
  private var shiftByHand = false
  private let bubble = BubbleView()

  /// One finger: the key it is on, and what it has already done.
  private final class Press {
    var key: KeyView
    var x: CGFloat
    var spent = false
    var dragging = false
    var timer: Timer?

    var types: Bool {
      if dragging { return false }
      switch key.spec.kind {
      case .text, .space, .enter: return true
      default: return false
      }
    }

    init(key: KeyView, x: CGFloat) {
      self.key = key
      self.x = x
    }
  }

  private var presses: [(touch: UITouch, press: Press)] = []

  init(look: KeyboardLook) {
    self.look = look
    super.init(frame: .zero)
    isMultipleTouchEnabled = true
    // Not quite clear: iOS gives a keyboard no touches where it draws
    // nothing, and the gaps between keys must type.
    backgroundColor = UIColor(white: 0.5, alpha: 0.005)
    addSubview(bubble)
    build()
  }

  required init?(coder: NSCoder) { nil }

  var wantedHeight: CGFloat { CGFloat(rows.count) * look.height }

  // ---- what the field wants ----------------------------------------------------

  func use(_ look: KeyboardLook) {
    let turned = look.wide != self.look.wide
    self.look = look
    if turned { build() }
    refresh()
    setNeedsLayout()
  }

  /// Get ready for a field: the face it opens with.
  func open(type: UIKeyboardType) {
    self.type = type
    faces = KeyboardLayout.first(type)
    shift = .off
    shiftByHand = false
    build()
  }

  func setGlobe(_ on: Bool) {
    guard on != globe else { return }
    globe = on
    build()
  }

  func setReturn(_ key: UIReturnKeyType, enabled: Bool) {
    guard key != returnKey || enabled != returnEnabled else { return }
    returnKey = key
    returnEnabled = enabled
    refresh()
  }

  /// Capitals for the next letter, or not, as the field asks at the cursor.
  /// Leaves caps lock alone.
  func autoShift(_ on: Bool) {
    guard shift != .locked, !shiftByHand, (shift == .once) != on else { return }
    shift = on ? .once : .off
    refresh()
  }

  private func build() {
    cancelPresses()
    rows.joined().forEach { $0.removeFromSuperview() }
    rows = KeyboardLayout.rows(faces, type: type, globe: globe, wide: look.wide).map { row in
      row.map { spec in
        let key = KeyView(spec: spec)
        key.pressed = { [weak self, weak key] in
          guard let self, let key else { return }
          self.act(key)
        }
        if spec.kind == .globe {
          key.addTarget(self, action: #selector(globeTouched(_:event:)), for: .allTouchEvents)
        }
        insertSubview(key, belowSubview: bubble)
        return key
      }
    }
    refresh()
    // At once, and not at the next pass: a finger may be coming down now.
    setNeedsLayout()
    layoutIfNeeded()
  }

  private func refresh() {
    for key in rows.joined() { show(key) }
  }

  private func label(_ spec: KeySpec) -> String {
    guard case .text(let text) = spec.kind else { return "" }
    // An address ending is typed as it is.
    return faces == .letters && shift != .off && text.count == 1 ? text.uppercased() : text
  }

  // ---- drawing -----------------------------------------------------------------

  /// The letters under the digit pad's digits. Empty where there are none.
  private static let under = [
    "1": "", "2": "ABC", "3": "DEF", "4": "GHI", "5": "JKL", "6": "MNO", "7": "PQRS", "8": "TUV",
    "9": "WXYZ", "0": "",
  ]

  private func show(_ key: KeyView) {
    var ink = look.ink
    var fill = key.isDown ? look.specialPressed : look.special
    var text: String?
    var symbol: String?
    var under: String?
    var spoken = ""
    var size: CGFloat = KeyboardLook.flat ? 18 : 16
    var weight = UIFont.Weight.regular
    var symbolSize: CGFloat = 18
    let short = look.height < 45
    switch key.spec.kind {
    case .text:
      let shown = label(key.spec)
      text = shown
      spoken = shown
      let capital = shown != shown.lowercased()
      let letter = shown.first?.isLetter == true
      if shown.count > 1 {
        size = KeyboardLook.flat ? 19 : 16
      } else if faces == .digits {
        size = KeyboardLook.flat ? 22 : 28
        if KeyboardLook.flat { weight = .medium }
      } else if faces == .letters, !letter {
        // An address field's punctuation, beside the space bar.
        size = 21
      } else {
        size = (capital ? 23 : 25) - (short ? 2 : 0)
        if letter, !capital { weight = .light }
      }
      fill = key.isDown ? look.pressed : look.key
      // The digit pad's point has no key drawn under it, as its Delete.
      if faces == .digits {
        if Self.under[shown] == nil { fill = .clear } else { under = Self.under[shown] }
      }
    case .space:
      text = KeyboardLook.flat ? nil : "space"
      spoken = "space"
      fill = key.isDown ? look.pressed : look.key
    case .shift:
      symbol = shift == .off ? "shift" : shift == .once ? "shift.fill" : "capslock.fill"
      spoken = "shift"
      key.accessibilityValue = shift == .off ? nil : shift == .once ? "on" : "caps lock"
      if shift != .off, !KeyboardLook.flat {
        fill = look.shifted
        ink = .black
      }
    case .delete:
      symbol = key.isDown ? "delete.left.fill" : "delete.left"
      spoken = "delete"
      if faces == .digits {
        fill = .clear
        symbolSize = KeyboardLook.flat ? 23 : 21
      }
    case .globe:
      symbol = "globe"
      spoken = "Next keyboard"
    case .turn(let to, let title):
      text = title
      spoken = to == .letters ? "letters" : to == .numbers ? "numbers" : "symbols"
    case .enter:
      if KeyboardLook.flat { symbol = returnKey.symbol }
      if symbol == nil { text = returnKey.title }
      spoken = returnKey.title
      if returnKey.finishes, returnEnabled {
        fill = key.isDown ? look.specialPressed : look.finish
        ink = key.isDown ? look.ink : .white
      } else if !returnEnabled {
        ink = look.quiet
      }
    case .blank:
      fill = .clear
    }
    key.show(
      text: text, under: under, symbol: symbol, symbolSize: symbolSize,
      font: .systemFont(ofSize: size, weight: weight), ink: ink, fill: fill,
      shadow: KeyboardLook.flat || fill == .clear ? nil : look.shadow)
    key.isAccessibilityElement = key.spec.kind != .blank
    key.accessibilityLabel = spoken
    key.accessibilityTraits = .keyboardKey
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    let inset = safeAreaInsets
    let left = inset.left + look.side
    let unit = (bounds.width - left - inset.right - look.side) / KeyboardLayout.row
    guard unit > 0 else { return }
    let gapY = faces == .digits ? look.digitsGapY : look.gapY
    for (y, row) in rows.enumerated() {
      var x = left + (KeyboardLayout.row - row.reduce(0) { $0 + $1.spec.width }) * unit / 2
      for key in row {
        let width = key.spec.width * unit
        key.frame = CGRect(
          x: x + look.gapX / 2 + key.spec.blankBefore * unit,
          y: CGFloat(y) * look.height + gapY / 2,
          width: width - look.gapX - (key.spec.blankBefore + key.spec.blankAfter) * unit,
          height: look.height - gapY)
        key.radius = look.radius(unit)
        x += width
      }
    }
  }

  /// The key under a touch: its row, then the nearest in it, so that a touch
  /// in a gap or past the end of a short row still types.
  private func key(at point: CGPoint) -> KeyView? {
    guard !rows.isEmpty else { return nil }
    let y = min(max(Int(point.y / look.height), 0), rows.count - 1)
    let key = rows[y].min { distance($0, point.x) < distance($1, point.x) }
    return key?.spec.kind == .blank ? nil : key
  }

  private func distance(_ key: KeyView, _ x: CGFloat) -> CGFloat {
    max(max(key.frame.minX - x, x - key.frame.maxX), 0)
  }

  // ---- touch -------------------------------------------------------------------

  override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
    guard super.hitTest(point, with: event) != nil else { return nil }
    // The system looks for its touches on the control it is told of.
    if let key = key(at: point), key.spec.kind == .globe { return key }
    return self
  }

  @objc private func globeTouched(_ key: UIControl, event: UIEvent) {
    delegate?.keysGlobe(from: key, with: event)
  }

  override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
    for touch in touches.sorted(by: { $0.timestamp < $1.timestamp }) {
      // A second finger finishes what the first was on: fast typing
      // overlaps, and what is typed must come out in the order pressed.
      for held in presses where held.press.types { finish(held.press) }
      let point = touch.location(in: self)
      guard let key = key(at: point) else { continue }
      let press = Press(key: key, x: point.x)
      presses.append((touch, press))
      down(press)
    }
  }

  override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
    for held in presses where touches.contains(held.touch) {
      move(held.press, to: held.touch.location(in: self))
    }
  }

  override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
    lift(touches) { finish($0) }
  }

  override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
    lift(touches) { release($0) }
  }

  private func lift(_ touches: Set<UITouch>, _ end: (Press) -> Void) {
    let lifted = presses.filter { touches.contains($0.touch) }
    presses.removeAll { touches.contains($0.touch) }
    for held in lifted { end(held.press) }
  }

  private func down(_ press: Press) {
    let key = press.key
    key.isDown = true
    UIDevice.current.playInputClick()
    switch key.spec.kind {
    case .text:
      showBubble(key)
    case .delete:
      press.spent = true
      delegate?.keysDeleted(word: false)
      repeatDelete(press, after: 0.5, times: 0)
    case .shift:
      press.spent = true
      pressShift()
    case .turn(let to, _):
      // As it is touched, not let go: the phone's own does, and a quick
      // thumb relies on it. Its key is gone after.
      turn(to: to)
      return
    case .space:
      later(press, 0.4) { [weak self, weak press] in
        guard let self, let press else { return }
        press.dragging = true
        self.dim(true)
      }
    case .enter, .globe, .blank:
      break
    }
    show(key)
  }

  /// Held, Delete takes letters and then, as the phone's own does, words.
  private func repeatDelete(_ press: Press, after wait: TimeInterval, times: Int) {
    later(press, wait) { [weak self, weak press] in
      guard let self, let press else { return }
      let word = times > 20
      self.delegate?.keysDeleted(word: word)
      self.repeatDelete(press, after: word ? 0.25 : 0.09, times: times + 1)
    }
  }

  private func later(_ press: Press, _ wait: TimeInterval, _ run: @escaping () -> Void) {
    press.timer?.invalidate()
    let due = ProcessInfo.processInfo.systemUptime + wait
    press.timer = Timer.scheduledTimer(withTimeInterval: wait, repeats: false) { [weak self, weak press] _ in
      // Late means the phone was busy, and the finger's lifting may be waiting
      // behind this: let it come first, or a tap on Delete takes two letters.
      if let self, let press, ProcessInfo.processInfo.systemUptime - due > 0.1 {
        self.later(press, 0.05, run)
      } else {
        run()
      }
    }
  }

  private func move(_ press: Press, to point: CGPoint) {
    switch press.key.spec.kind {
    case .space where press.dragging:
      let step: CGFloat = 9
      let by = Int((point.x - press.x) / step)
      if by != 0 {
        press.x += CGFloat(by) * step
        delegate?.keysMovedCursor(by: by)
      }
    case .text where !press.spent:
      // A finger that slides on to another letter means that letter.
      guard let next = key(at: point), next !== press.key, case .text = next.spec.kind else { return }
      let last = press.key
      last.isDown = false
      show(last)
      press.key = next
      next.isDown = true
      show(next)
      showBubble(next)
    default:
      break
    }
  }

  private func finish(_ press: Press) {
    let act = !press.spent && !press.dragging
    press.spent = true
    release(press)
    if act { self.act(press.key) }
  }

  private func release(_ press: Press) {
    press.timer?.invalidate()
    press.timer = nil
    if press.dragging {
      press.dragging = false
      dim(false)
    }
    press.key.isDown = false
    show(press.key)
    if bubble.key === press.key { bubble.hide() }
  }

  private func cancelPresses() {
    let held = presses
    presses = []
    for one in held {
      one.press.spent = true
      release(one.press)
    }
  }

  override func didMoveToWindow() {
    super.didMoveToWindow()
    if window == nil { cancelPresses() }
  }

  /// The letters fade while the space bar moves the cursor.
  private func dim(_ on: Bool) {
    UIView.animate(withDuration: 0.15) {
      for key in self.rows.joined() { key.faded = on }
    }
  }

  // ---- what a key does -----------------------------------------------------------

  private func act(_ key: KeyView) {
    switch key.spec.kind {
    case .text(let plain):
      delegate?.keysTyped(label(key.spec))
      shiftByHand = false
      if shift == .once {
        shift = .off
        refresh()
      }
      // As the phone's own does: an apostrophe is the middle of a word.
      if plain == "'", faces == .numbers || faces == .symbols { turn(to: .letters) }
    case .space:
      delegate?.keysSpaced()
      if faces == .numbers || faces == .symbols, type != .numbersAndPunctuation { turn(to: .letters) }
    case .turn(let to, _): turn(to: to)
    case .enter: if returnEnabled { delegate?.keysEntered() }
    case .shift: pressShift()
    case .delete: delegate?.keysDeleted(word: false)
    // Only VoiceOver comes here: a finger's touches went to the system.
    case .globe: delegate?.keysNextKeyboard()
    case .blank: break
    }
  }

  private func turn(to next: KeyFaces) {
    faces = next
    build()
  }

  /// Once for the next letter, twice quickly for all of them, again for none.
  private func pressShift() {
    let now = ProcessInfo.processInfo.systemUptime
    if shift == .locked {
      shift = .off
    } else if now - shiftAt < 0.35 {
      shift = .locked
    } else {
      shift = shift == .once ? .off : .once
    }
    shiftAt = now
    shiftByHand = shift == .once
    refresh()
  }

  private func showBubble(_ key: KeyView) {
    // An iPad's own keyboard has none.
    guard traitCollection.userInterfaceIdiom == .phone, faces != .digits else { return }
    bubble.show(over: key, text: label(key.spec), look: look, in: bounds)
  }
}

// ---- one key ---------------------------------------------------------------------

private final class KeyView: UIControl {
  let spec: KeySpec
  var isDown = false
  var pressed: (() -> Void)?
  private let words = UILabel()
  private let small = UILabel()
  private let image = UIImageView()

  var radius: CGFloat = 5 {
    didSet {
      layer.cornerRadius = radius
      setNeedsLayout()
    }
  }

  var faded = false {
    didSet {
      words.alpha = faded ? 0 : 1
      small.alpha = faded ? 0 : 1
      image.alpha = faded ? 0 : 1
    }
  }

  init(spec: KeySpec) {
    self.spec = spec
    super.init(frame: .zero)
    layer.cornerCurve = .continuous
    layer.shadowOffset = CGSize(width: 0, height: 1)
    layer.shadowRadius = 0
    words.textAlignment = .center
    words.adjustsFontSizeToFitWidth = true
    words.minimumScaleFactor = 0.6
    small.textAlignment = .center
    image.contentMode = .center
    addSubview(words)
    addSubview(small)
    addSubview(image)
  }

  required init?(coder: NSCoder) { nil }

  func show(
    text: String?, under: String?, symbol: String?, symbolSize: CGFloat, font: UIFont, ink: UIColor, fill: UIColor,
    shadow: UIColor?
  ) {
    words.text = text
    small.isHidden = under == nil
    let bold = UIFont.systemFont(ofSize: 10, weight: KeyboardLook.flat ? .semibold : .bold)
    small.attributedText = under.map {
      NSAttributedString(string: $0, attributes: [.font: bold, .kern: 2, .foregroundColor: ink])
    }
    setNeedsLayout()
    words.font = font
    words.textColor = ink
    image.image = symbol.flatMap {
      UIImage(systemName: $0, withConfiguration: UIImage.SymbolConfiguration(pointSize: symbolSize, weight: .regular))
        ?? UIImage(systemName: "return")
    }
    image.tintColor = ink
    backgroundColor = fill
    layer.shadowColor = shadow?.cgColor
    layer.shadowOpacity = shadow == nil ? 0 : 1
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    words.frame = bounds.insetBy(dx: 2, dy: 0)
    if !small.isHidden {
      let (digit, letters): (CGFloat, CGFloat) = KeyboardLook.flat ? (0.8, 0.68) : (0.72, 0.64)
      words.frame.size.height = bounds.height * digit
      small.frame = CGRect(
        x: 0, y: bounds.height * letters, width: bounds.width, height: bounds.height * 0.26)
    }
    image.frame = bounds
    layer.shadowPath = UIBezierPath(roundedRect: bounds, cornerRadius: radius).cgPath
  }

  override func accessibilityActivate() -> Bool {
    pressed?()
    return true
  }
}

/// The letter shown large over a pressed key, joined to it by its neck.
private final class BubbleView: UIView {
  private let shape = CAShapeLayer()
  private let words = UILabel()
  private(set) weak var key: KeyView?

  init() {
    super.init(frame: .zero)
    isUserInteractionEnabled = false
    isHidden = true
    layer.addSublayer(shape)
    shape.shadowOpacity = 0.3
    shape.shadowRadius = 3
    shape.shadowOffset = CGSize(width: 0, height: 1)
    words.textAlignment = .center
    addSubview(words)
  }

  required init?(coder: NSCoder) { nil }

  func hide() {
    key = nil
    isHidden = true
  }

  func show(over key: KeyView, text: String, look: KeyboardLook, in area: CGRect) {
    self.key = key
    let k = key.frame
    let headHeight: CGFloat = look.height < 45 ? 40 : 50
    let neck: CGFloat = look.height < 45 ? 8 : 12
    let headWidth = k.width + 26
    // Beside an edge the head leans in rather than off the screen.
    let x = min(max(k.midX - headWidth / 2, area.minX + 1), area.maxX - headWidth - 1)
    let head = CGRect(x: x, y: k.minY - neck - headHeight, width: headWidth, height: headHeight)
    let r: CGFloat = 11
    let foot = min(key.radius, k.width / 2)
    let path = UIBezierPath()
    path.move(to: CGPoint(x: head.minX + r, y: head.minY))
    path.addLine(to: CGPoint(x: head.maxX - r, y: head.minY))
    path.addQuadCurve(to: CGPoint(x: head.maxX, y: head.minY + r), controlPoint: CGPoint(x: head.maxX, y: head.minY))
    path.addLine(to: CGPoint(x: head.maxX, y: head.maxY - r))
    path.addCurve(
      to: CGPoint(x: k.maxX, y: k.minY + 4), controlPoint1: CGPoint(x: head.maxX, y: head.maxY + 2),
      controlPoint2: CGPoint(x: k.maxX, y: k.minY - neck / 2))
    path.addLine(to: CGPoint(x: k.maxX, y: k.maxY - foot))
    path.addQuadCurve(to: CGPoint(x: k.maxX - foot, y: k.maxY), controlPoint: CGPoint(x: k.maxX, y: k.maxY))
    path.addLine(to: CGPoint(x: k.minX + foot, y: k.maxY))
    path.addQuadCurve(to: CGPoint(x: k.minX, y: k.maxY - foot), controlPoint: CGPoint(x: k.minX, y: k.maxY))
    path.addLine(to: CGPoint(x: k.minX, y: k.minY + 4))
    path.addCurve(
      to: CGPoint(x: head.minX, y: head.maxY - r), controlPoint1: CGPoint(x: k.minX, y: k.minY - neck / 2),
      controlPoint2: CGPoint(x: head.minX, y: head.maxY + 2))
    path.addLine(to: CGPoint(x: head.minX, y: head.minY + r))
    path.addQuadCurve(to: CGPoint(x: head.minX + r, y: head.minY), controlPoint: CGPoint(x: head.minX, y: head.minY))
    path.close()
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    shape.path = path.cgPath
    shape.fillColor = look.bubble.cgColor
    CATransaction.commit()
    words.text = text
    words.textColor = look.ink
    words.font = .systemFont(ofSize: text.count > 1 ? 20 : look.height < 45 ? 30 : 36, weight: .light)
    words.frame = head
    isHidden = false
  }
}
