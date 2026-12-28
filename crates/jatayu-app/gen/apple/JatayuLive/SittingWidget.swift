// The Live Activity of a session done step by step: the step, its place and
// the large figure or clock, with the buttons beneath (iOS 17 and later). The
// Lock Screen and the expanded Dynamic Island show the same card.
//
// `SittingAttributes` and the intent are in the plugin's SittingActivity.swift,
// compiled into this extension as well.

import ActivityKit
import AppIntents
import SwiftUI
import WidgetKit

struct SittingWidget: Widget {
  /// What a tap opens the app with (`SESSIONS_LINK` in `mobile.rs`).
  private static let sessions = URL(string: "jatayu://open?sessions=1")

  var body: some WidgetConfiguration {
    ActivityConfiguration(for: SittingAttributes.self) { context in
      SittingCardView(
        attributes: context.attributes,
        face: SittingFace(context.state, stale: context.isStale)
      )
      .padding(.horizontal, 16)
      .padding(.vertical, 14)
      .activityBackgroundTint(Color(white: 0.07))
      .activitySystemActionForegroundColor(.white)
      .widgetURL(SittingWidget.sessions)
    } dynamicIsland: { context in
      let look = SittingLook(context.attributes.look)
      let face = SittingFace(context.state, stale: context.isStale)
      return DynamicIsland {
        DynamicIslandExpandedRegion(.bottom) {
          SittingCardView(attributes: context.attributes, face: face)
            .padding(.horizontal, 4)
        }
      } compactLeading: {
        SittingMark(look: look, size: 15)
          .padding(.leading, 2)
      } compactTrailing: {
        if let clock = face.clock {
          SittingClock(clock: clock, size: 13)
            .frame(width: 48, alignment: .trailing)
        } else {
          Text(face.card.chip)
            .font(.system(size: 13, weight: .semibold))
            .monospacedDigit()
            .foregroundStyle(.white)
        }
      } minimal: {
        SittingMark(look: look, size: 14)
      }
      .keylineTint(look.colour)
      .widgetURL(SittingWidget.sessions)
    }
  }
}

// ---- what is drawn -------------------------------------------------------------

/// The card and clock to draw. Once a rest's time is up nothing has run to
/// change the state, so the activity is stale and the next card is drawn in
/// place of a rest that has finished.
struct SittingFace {
  enum Clock {
    case running(ClosedRange<Date>)
    case still(String)
  }

  let card: SittingCard
  let clock: Clock?

  init(_ state: SittingAttributes.ContentState, stale: Bool) {
    if stale, state.card.movesOn, let next = state.next {
      card = next
      // A timed step's clock began as the rest ended. A range from that moment
      // counts by itself, with nothing having run to say so.
      if let seconds = next.clockSeconds, let began = state.endsAt {
        clock = .running(began...(began + Double(max(0, seconds))))
      } else {
        clock = nil
      }
      return
    }
    card = state.card
    guard let from = state.from, let end = state.endsAt else {
      clock = nil
      return
    }
    if let paused = state.pausedAt {
      clock = .still(Self.words(Int(end.timeIntervalSince(paused))))
    } else if stale {
      // Cards made after the time was up say so in the title already.
      clock = card.title.hasPrefix("Time’s up") ? nil : .still("Time’s up")
    } else {
      clock = .running(min(from, end)...end)
    }
  }

  /// "2:14", "1:02:14".
  private static func words(_ seconds: Int) -> String {
    let left = max(0, seconds)
    let (hours, minutes, rest) = (left / 3600, left / 60 % 60, left % 60)
    return hours > 0
      ? String(format: "%d:%02d:%02d", hours, minutes, rest)
      : String(format: "%d:%02d", minutes, rest)
  }
}

/// The icon and colour of a `SessionLook`.
struct SittingLook {
  let symbol: String
  let colour: Color

  private static let rose = Color(red: 0xE5 / 255, green: 0x8A / 255, blue: 0x98 / 255)
  private static let violet = Color(red: 0xB7 / 255, green: 0x9A / 255, blue: 0xF0 / 255)

  init(_ look: String) {
    switch look {
    case "workout":
      (symbol, colour) = ("dumbbell.fill", Self.rose)
    case "stretch": (symbol, colour) = ("figure.flexibility", Self.rose)
    case "windDown": (symbol, colour) = ("moon", Self.violet)
    case "focus": (symbol, colour) = ("target", LiveVoiceColours.teal)
    case "review": (symbol, colour) = ("location.north.circle", LiveVoiceColours.amber)
    case "checklist": (symbol, colour) = ("checkmark", LiveVoiceColours.amber)
    case "clock": (symbol, colour) = ("clock", LiveVoiceColours.amber)
    default: (symbol, colour) = ("list.bullet", LiveVoiceColours.amber)
    }
  }
}

// ---- the pieces ------------------------------------------------------------------

struct SittingMark: View {
  let look: SittingLook
  let size: CGFloat

  var body: some View {
    Image(systemName: look.symbol)
      .font(.system(size: size, weight: .semibold))
      .foregroundStyle(look.colour)
  }
}

struct SittingClock: View {
  let clock: SittingFace.Clock
  let size: CGFloat

  var body: some View {
    text
      .font(.system(size: size, weight: .semibold))
      .monospacedDigit()
      .foregroundStyle(.white)
      .multilineTextAlignment(.trailing)
      .lineLimit(1)
      .minimumScaleFactor(0.6)
  }

  private var text: Text {
    switch clock {
    case .running(let range): return Text(timerInterval: range, countsDown: true)
    case .still(let words): return Text(words)
    }
  }
}

struct SittingCardView: View {
  let attributes: SittingAttributes
  let face: SittingFace

  private var look: SittingLook { SittingLook(attributes.look) }

  var body: some View {
    VStack(spacing: 12) {
      HStack(spacing: 12) {
        SittingMark(look: look, size: 19)
          .frame(width: 40, height: 40)
          .background(Circle().fill(look.colour.opacity(0.18)))
        VStack(alignment: .leading, spacing: 1) {
          Text(face.card.title)
            .font(.system(size: 17, weight: .semibold))
            .foregroundStyle(.white)
            .lineLimit(1)
          if !face.card.place.isEmpty {
            Text(face.card.place)
              .font(.system(size: 13))
              .foregroundStyle(.white.opacity(0.62))
              .lineLimit(1)
          }
        }
        Spacer(minLength: 8)
        figure
      }
      if case .running(let range)? = face.clock {
        ProgressView(timerInterval: range, countsDown: true) {
          EmptyView()
        } currentValueLabel: {
          EmptyView()
        }
        .progressViewStyle(.linear)
        .tint(look.colour)
      }
      if #available(iOS 17.0, *) {
        if !face.card.button.isEmpty {
          SittingButtons(sitting: attributes.sitting, card: face.card)
        }
      }
    }
  }

  /// The clock when there is one, else the step's large figure.
  @ViewBuilder private var figure: some View {
    if let clock = face.clock {
      SittingClock(clock: clock, size: 24)
        .frame(width: 92, alignment: .trailing)
    } else if !face.card.big.isEmpty {
      HStack(alignment: .firstTextBaseline, spacing: 3) {
        Text(face.card.big)
          .font(.system(size: 24, weight: .semibold))
          .monospacedDigit()
          .foregroundStyle(.white)
        if !face.card.unit.isEmpty {
          Text(face.card.unit)
            .font(.system(size: 14, weight: .medium))
            .foregroundStyle(.white.opacity(0.6))
        }
      }
      .lineLimit(1)
      .fixedSize()
    }
  }
}

/// A rest has +30 s and the button that ends it, a timed step +1 min, a set
/// with reps minus and plus. What a question has is no button: its answer is
/// written in the app, which a tap anywhere else on the activity opens.
@available(iOS 17.0, *)
struct SittingButtons: View {
  let sitting: String
  let card: SittingCard

  var body: some View {
    HStack(spacing: 10) {
      if card.kind == "rest" {
        more("+30 s", 30)
        main(go: false)
      } else if card.kind == "ask" {
        words(go: true, tick: false)
      } else if card.clockSeconds != nil {
        more("+1 min", 60)
        main(go: true)
      } else if let reps = card.reps {
        HStack(spacing: 0) {
          step("minus", -1, "One rep fewer")
          Text(reps == 1 ? "1 rep" : "\(reps) reps")
            .font(.system(size: 15, weight: .semibold))
            .monospacedDigit()
            .lineLimit(1)
            .frame(maxWidth: .infinity)
          step("plus", 1, "One rep more")
        }
        .frame(maxWidth: .infinity)
        main(go: true)
      } else {
        main(go: true)
      }
    }
    .foregroundStyle(.white)
  }

  private func intent(_ action: String, _ amount: Int = 0) -> SittingPressIntent {
    SittingPressIntent(sitting: sitting, step: card.step, action: action, amount: amount)
  }

  private func step(_ symbol: String, _ by: Int, _ label: String) -> some View {
    Button(intent: intent("reps", by)) {
      Image(systemName: symbol)
        .font(.system(size: 16, weight: .semibold))
        .frame(width: 44, height: 44)
        .background(Circle().fill(Color.white.opacity(0.15)))
    }
    .buttonStyle(.plain)
    .accessibilityLabel(label)
  }

  private func more(_ words: String, _ seconds: Int) -> some View {
    Button(intent: intent("more", seconds)) {
      Text(words)
        .font(.system(size: 16, weight: .semibold))
        .frame(maxWidth: .infinity)
        .frame(height: 44)
        .background(Capsule().fill(Color.white.opacity(0.15)))
    }
    .buttonStyle(.plain)
  }

  /// `go` is the amber button with the tick; skipping a rest is a plain one.
  private func main(go: Bool) -> some View {
    Button(intent: intent("done")) {
      words(go: go, tick: go)
    }
    .buttonStyle(.plain)
  }

  private func words(go: Bool, tick: Bool) -> some View {
    HStack(spacing: 7) {
      if tick {
        Image(systemName: "checkmark")
      }
      Text(card.button)
    }
    .font(.system(size: 16, weight: .semibold))
    .lineLimit(1)
    .foregroundStyle(go ? Color(red: 0x1C / 255, green: 0x12 / 255, blue: 0x06 / 255) : .white)
    .frame(maxWidth: .infinity)
    .frame(height: 44)
    .background(Capsule().fill(go ? LiveVoiceColours.amber : Color.white.opacity(0.15)))
  }
}
