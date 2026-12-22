// Where every key is and what it looks like. The arrangement, the sizes and
// the colours are the iPhone's own keyboard's, key for key, so hands that know
// that one already know this one; a change here should be checked against it.

import UIKit

/// The faces of the keyboard.
enum KeyFaces {
  case letters, numbers, symbols, digits
}

/// What a key does.
enum KeyKind: Equatable {
  case text(String)
  case shift, delete, space, enter, globe
  case turn(KeyFaces, String)
  /// Nothing: the empty corner of the digit pad.
  case blank
}

/// One key: what it does, how many of the row's ten parts it takes, and how
/// much of that is left empty beside it, as next to Shift and Delete.
struct KeySpec {
  let kind: KeyKind
  var width: CGFloat = 1
  var blankBefore: CGFloat = 0
  var blankAfter: CGFloat = 0
}

enum KeyboardLayout {
  /// What every full row adds up to.
  static let row: CGFloat = 10

  /// The face a field opens with.
  static func first(_ type: UIKeyboardType) -> KeyFaces {
    switch type {
    case .numberPad, .decimalPad, .asciiCapableNumberPad, .phonePad: return .digits
    case .numbersAndPunctuation: return .numbers
    default: return .letters
    }
  }

  /// `wide` is a phone on its side, which gives the space bar more of its row.
  static func rows(_ faces: KeyFaces, type: UIKeyboardType, globe: Bool, wide: Bool) -> [[KeySpec]] {
    switch faces {
    case .letters:
      return [
        texts("qwertyuiop"), texts("asdfghjkl"),
        [shiftSide(.shift)] + texts("zxcvbnm") + [delete],
        bottom(.turn(.numbers, "123"), type: type, globe: globe, wide: wide),
      ]
    case .numbers:
      return [
        texts("1234567890"), texts("-/:;()$&@\""),
        [shiftSide(.turn(.symbols, "#+="))] + texts(".,?!'", width: 1.4) + [delete],
        bottom(.turn(.letters, "ABC"), type: type, globe: globe, wide: wide),
      ]
    case .symbols:
      return [
        texts("[]{}#%^*+="), texts("_\\|~<>€£¥•"),
        [shiftSide(.turn(.numbers, "123"))] + texts(".,?!'", width: 1.4) + [delete],
        bottom(.turn(.letters, "ABC"), type: type, globe: globe, wide: wide),
      ]
    case .digits:
      let third = row / 3
      let point = Locale.current.decimalSeparator ?? "."
      let corner: [KeySpec]
      switch (type == .decimalPad, globe) {
      case (true, true):
        corner = [KeySpec(kind: .globe, width: third / 2), KeySpec(kind: .text(point), width: third / 2)]
      case (true, false): corner = [KeySpec(kind: .text(point), width: third)]
      case (false, true): corner = [KeySpec(kind: .globe, width: third)]
      case (false, false): corner = [KeySpec(kind: .blank, width: third)]
      }
      return [
        texts("123", width: third), texts("456", width: third), texts("789", width: third),
        corner + [
          KeySpec(kind: .text("0"), width: third),
          KeySpec(kind: .delete, width: third),
        ],
      ]
    }
  }

  private static func texts(_ row: String, width: CGFloat = 1) -> [KeySpec] {
    row.map { KeySpec(kind: .text(String($0)), width: width) }
  }

  private static func shiftSide(_ kind: KeyKind) -> KeySpec {
    KeySpec(kind: kind, width: 1.5, blankAfter: 0.2)
  }

  private static let delete = KeySpec(kind: .delete, width: 1.5, blankBefore: 0.2)

  /// The bottom row. Address fields have their own punctuation in it.
  private static func bottom(_ turn: KeyKind, type: UIKeyboardType, globe: Bool, wide: Bool) -> [KeySpec] {
    let end: CGFloat = wide ? 2 : 2.5
    let left = globe
      ? [KeySpec(kind: turn, width: end / 2), KeySpec(kind: .globe, width: end / 2)]
      : [KeySpec(kind: turn, width: end)]
    var enter = end
    var middle: [KeySpec]
    switch type {
    case .emailAddress:
      middle = [
        KeySpec(kind: .space, width: 2.5), KeySpec(kind: .text("@"), width: 1.25),
        KeySpec(kind: .text("."), width: 1.25),
      ]
    case .URL:
      middle = [".", "/", ".com"].map { KeySpec(kind: .text($0), width: 5 / 3) }
    case .webSearch:
      middle = [KeySpec(kind: .space, width: 4.75), KeySpec(kind: .text("."), width: 1)]
      enter = 1.75
    case .twitter:
      middle = [
        KeySpec(kind: .space, width: 2.5), KeySpec(kind: .text("@"), width: 1.25),
        KeySpec(kind: .text("#"), width: 1.25),
      ]
    default:
      middle = [KeySpec(kind: .space, width: 5)]
    }
    let spare = (row - end - enter) / middle.reduce(0) { $0 + $1.width }
    for at in middle.indices { middle[at].width *= spare }
    return left + middle + [KeySpec(kind: .enter, width: enter)]
  }
}

/// The colours and measures. The system draws the keyboard's backdrop behind
/// this one as it does behind its own, so most keys are a tint over it.
struct KeyboardLook {
  let dark: Bool
  /// A phone on its side.
  let wide: Bool
  let height: CGFloat
  let gapX: CGFloat
  let gapY: CGFloat
  /// The digit pad's keys are taller in the same row.
  let digitsGapY: CGFloat
  let side: CGFloat

  /// From iOS 26 the keys are rounder, flat, and all of one colour.
  static var flat: Bool {
    if #available(iOS 26.0, *) { return true }
    return false
  }

  /// `size` is the screen's, in points.
  init(dark: Bool, size: CGSize, pad: Bool) {
    self.dark = dark
    let across = size.width > size.height
    wide = across && !pad
    if pad {
      height = across ? 76 : 64
      gapX = 12
      gapY = 12
      digitsGapY = 12
      side = 6
    } else if wide {
      height = Self.flat ? 106 / 3 : 40
      gapX = Self.flat ? 7 : 6
      gapY = Self.flat ? 8 : 7
      digitsGapY = gapY
      side = Self.flat ? 0.5 : 0
    } else {
      height = size.width > 410 ? 56 : 54
      gapX = 6
      gapY = 11
      digitsGapY = 6
      side = Self.flat ? 3.5 : size.width > 410 ? 1 : 0
    }
  }

  func radius(_ unit: CGFloat) -> CGFloat {
    Self.flat ? min(9, unit * 0.24) : 5
  }

  /// Before iOS 26 a dark key's own shadow shows through it, which these make
  /// up for.
  var key: UIColor { dark ? UIColor(white: 1, alpha: Self.flat ? 0.165 : 0.348) : .white }

  var special: UIColor {
    if Self.flat { return key }
    return dark ? UIColor(white: 1, alpha: 0.19) : UIColor(red: 0.675, green: 0.694, blue: 0.729, alpha: 1)
  }

  /// A letter pressed shows its bubble; the other keys trade colours.
  var pressed: UIColor {
    if Self.flat { return dark ? UIColor(white: 1, alpha: 0.35) : UIColor(white: 0.85, alpha: 1) }
    return special
  }

  var specialPressed: UIColor {
    if Self.flat { return pressed }
    return key
  }

  /// Shift while it is on, before iOS 26; since then only its arrow fills.
  var shifted: UIColor { dark ? UIColor(white: 1, alpha: 0.815) : .white }

  /// The bar's buttons: what the keys are made of, without their shadow.
  var chip: UIColor {
    if Self.flat { return key }
    return dark ? UIColor(white: 1, alpha: 0.16) : .white
  }

  /// Return, where it finishes something.
  var finish: UIColor { UIColor(red: dark ? 0.04 : 0, green: dark ? 0.52 : 0.478, blue: 1, alpha: 1) }

  var bubble: UIColor { dark ? UIColor(white: 0.42, alpha: 1) : .white }
  var ink: UIColor { dark ? .white : .black }
  var quiet: UIColor { dark ? UIColor(white: 1, alpha: 0.6) : UIColor(white: 0, alpha: 0.55) }
  var shadow: UIColor { dark ? UIColor(white: 0, alpha: 0.35) : UIColor(red: 0.537, green: 0.541, blue: 0.553, alpha: 1) }
}

/// What marks Jatayu's own buttons off from the keys: one run of colour, from
/// blue through violet to pink, over a symbol or behind it.
enum KeyboardGlint {
  private static let colors = [
    UIColor(red: 0.16, green: 0.50, blue: 0.98, alpha: 1).cgColor,
    UIColor(red: 0.55, green: 0.36, blue: 0.96, alpha: 1).cgColor,
    UIColor(red: 0.93, green: 0.30, blue: 0.60, alpha: 1).cgColor,
  ]
  /// Drawn once each: the bar is brought up to date with every word heard.
  private static var drawn: [String: UIImage] = [:]

  private static func paint(_ context: CGContext, _ size: CGSize) {
    guard let run = CGGradient(
      colorsSpace: CGColorSpace(name: CGColorSpace.sRGB), colors: colors as CFArray, locations: [0, 0.5, 1])
    else { return }
    context.drawLinearGradient(run, start: .zero, end: CGPoint(x: size.width, y: size.height), options: [])
  }

  static func symbol(_ name: String, size: CGFloat) -> UIImage? {
    let id = "\(name) \(size)"
    if let made = drawn[id] { return made }
    let style = UIImage.SymbolConfiguration(pointSize: size, weight: .semibold)
    guard let shape = UIImage(systemName: name, withConfiguration: style) else { return nil }
    let made = UIGraphicsImageRenderer(size: shape.size).image { drawing in
      // The shape first, then the colours only where it is: a symbol draws
      // inside its own edges, and what is outside them would stay.
      shape.draw(at: .zero)
      drawing.cgContext.setBlendMode(.sourceIn)
      paint(drawing.cgContext, shape.size)
    }.withRenderingMode(.alwaysOriginal)
    drawn[id] = made
    return made
  }

  /// The microphone in its circle: the bar's own colour at rest, and all of
  /// the glint while it listens.
  static func microphone(listening: Bool, chip: UIColor) -> UIImage {
    let size = CGSize(width: 32, height: 32)
    return UIGraphicsImageRenderer(size: size).image { drawing in
      let circle = CGRect(origin: .zero, size: size)
      UIBezierPath(ovalIn: circle).addClip()
      let glyph: UIImage?
      if listening {
        paint(drawing.cgContext, size)
        let style = UIImage.SymbolConfiguration(pointSize: 12, weight: .bold)
        glyph = UIImage(systemName: "stop.fill", withConfiguration: style)?
          .withTintColor(.white, renderingMode: .alwaysOriginal)
      } else {
        chip.setFill()
        UIRectFill(circle)
        glyph = symbol("mic", size: 15)
      }
      guard let glyph else { return }
      glyph.draw(at: CGPoint(x: (size.width - glyph.size.width) / 2, y: (size.height - glyph.size.height) / 2))
    }.withRenderingMode(.alwaysOriginal)
  }
}

extension UIReturnKeyType {
  var title: String {
    switch self {
    case .go: return "go"
    case .google, .search, .yahoo: return "search"
    case .join: return "join"
    case .next: return "next"
    case .route: return "route"
    case .send: return "send"
    case .done: return "done"
    case .emergencyCall: return "SOS"
    case .continue: return "continue"
    default: return "return"
    }
  }

  /// What stands for the word from iOS 26.
  var symbol: String? {
    switch self {
    case .default: return "return.left"
    case .google, .search, .yahoo: return "magnifyingglass"
    case .go, .join: return "arrow.right"
    case .next, .continue: return "chevron.right"
    case .send: return "arrow.up"
    case .done: return "checkmark"
    default: return nil
    }
  }

  /// The ones iOS draws in blue: they finish something.
  var finishes: Bool {
    switch self {
    case .default, .next, .continue, .emergencyCall: return false
    default: return true
    }
  }
}
