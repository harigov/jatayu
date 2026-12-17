// The conversation's Live Activity: a dark capsule in the Dynamic Island, a
// dark card on the Lock Screen. Both show the same few things and nothing
// else -- the state's mark in its colour, the state in a word, a timer that
// counts up by itself, and (iOS 17 and later) Mute and End. Never a word of
// the conversation; the Lock Screen is seen by whoever holds the phone.
//
// `LiveVoiceAttributes` and the intents are in the plugin's LiveVoice.swift,
// compiled into this extension as well. The extension's floor is iOS 16.2,
// which ActivityKit's content API needs; buttons need 17, and are left out
// below it.

import ActivityKit
import AppIntents
import SwiftUI
import WidgetKit

typealias LiveState = LiveVoiceAttributes.ContentState

struct LiveVoiceWidget: Widget {
  var body: some WidgetConfiguration {
    ActivityConfiguration(for: LiveVoiceAttributes.self) { context in
      LiveVoiceLockScreen(state: context.state)
        .activityBackgroundTint(Color(white: 0.07))
        .activitySystemActionForegroundColor(.white)
    } dynamicIsland: { context in
      let state = context.state
      return DynamicIsland {
        DynamicIslandExpandedRegion(.leading) {
          LiveVoiceMark(state: state, size: 18)
            .padding(.leading, 6)
        }
        DynamicIslandExpandedRegion(.trailing) {
          LiveVoiceTimer(state: state, size: 18)
            .padding(.trailing, 6)
        }
        DynamicIslandExpandedRegion(.center) {
          LiveVoiceWord(state: state, size: 17)
        }
        DynamicIslandExpandedRegion(.bottom) {
          if #available(iOS 17.0, *) {
            LiveVoiceButtons(state: state)
              .padding(.top, 4)
          }
        }
      } compactLeading: {
        LiveVoiceMark(state: state, size: 15)
          .padding(.leading, 2)
      } compactTrailing: {
        // A timer's text takes all the width it is offered; the island has
        // room for about this much, up to ten minutes and then some.
        LiveVoiceTimer(state: state, size: 13)
          .frame(width: 44, alignment: .trailing)
          .padding(.trailing, 2)
      } minimal: {
        LiveVoiceMark(state: state, size: 14)
      }
      .keylineTint(state.colour)
    }
  }
}

// ---- the pieces ---------------------------------------------------------------

/// The state's SF Symbol in the state's colour. When the state changes the
/// symbol is replaced with the system's own effect (iOS 17), and a symbol
/// that stands for sound moves while the sound does.
struct LiveVoiceMark: View {
  let state: LiveState
  let size: CGFloat

  var body: some View {
    Image(systemName: state.symbolName)
      .font(.system(size: size, weight: state.symbolWeight))
      .foregroundStyle(state.colour)
      .modifier(LiveVoiceMarkEffects(live: state.isLive))
      .frame(minWidth: size * 1.2)
  }
}

/// Symbol effects are iOS 17: below it the mark just changes.
struct LiveVoiceMarkEffects: ViewModifier {
  let live: Bool

  func body(content: Content) -> some View {
    if #available(iOS 17.0, *) {
      content
        .contentTransition(.symbolEffect(.replace))
        .symbolEffect(.variableColor.iterative, isActive: live)
    } else {
      content
    }
  }
}

/// The time since the conversation began, counting up by itself.
struct LiveVoiceTimer: View {
  let state: LiveState
  let size: CGFloat

  var body: some View {
    Text(timerInterval: state.start...Date.distantFuture, countsDown: false)
      .font(.system(size: size, weight: .medium))
      .monospacedDigit()
      .foregroundStyle(.white.opacity(0.85))
      .multilineTextAlignment(.trailing)
      .lineLimit(1)
      .minimumScaleFactor(0.7)
  }
}

/// The state, as a word.
struct LiveVoiceWord: View {
  let state: LiveState
  let size: CGFloat

  var body: some View {
    Text(state.word)
      .font(.system(size: size, weight: .semibold))
      .foregroundStyle(.white)
      .lineLimit(1)
      .modifier(LiveVoiceWordTransition())
  }
}

/// The words slide into each other as the state changes (`numericText` is
/// iOS 16, and the activity animates the change itself).
struct LiveVoiceWordTransition: ViewModifier {
  func body(content: Content) -> some View {
    content.contentTransition(.numericText())
  }
}

/// Mute (or unmute) and End, as two round buttons. The mute button shows the
/// microphone as it will be after the press, so it reads as the action.
@available(iOS 17.0, *)
struct LiveVoiceButtons: View {
  let state: LiveState

  var body: some View {
    HStack(spacing: 10) {
      Button(intent: LiveVoiceMuteIntent()) {
        Label(state.muted ? "Unmute" : "Mute", systemImage: state.muted ? "mic.fill" : "mic.slash.fill")
          .font(.system(size: 14, weight: .semibold))
          .frame(maxWidth: .infinity)
          .padding(.vertical, 8)
          .background(Capsule().fill(Color.white.opacity(0.14)))
          .contentTransition(.symbolEffect(.replace))
      }
      .buttonStyle(.plain)
      Button(intent: LiveVoiceEndIntent()) {
        Label("End", systemImage: "phone.down.fill")
          .font(.system(size: 14, weight: .semibold))
          .frame(maxWidth: .infinity)
          .padding(.vertical, 8)
          .background(Capsule().fill(LiveVoiceColours.red.opacity(0.9)))
      }
      .buttonStyle(.plain)
    }
    .foregroundStyle(.white)
  }
}

/// The Lock Screen: the mark in a tinted disc, the word over the timer, and
/// the buttons beneath. The same few things as the island, with room.
struct LiveVoiceLockScreen: View {
  let state: LiveState

  var body: some View {
    VStack(spacing: 12) {
      HStack(spacing: 12) {
        LiveVoiceMark(state: state, size: 20)
          .frame(width: 40, height: 40)
          .background(Circle().fill(state.colour.opacity(0.18)))
        VStack(alignment: .leading, spacing: 2) {
          LiveVoiceWord(state: state, size: 17)
          Text("Jatayu")
            .font(.system(size: 12, weight: .regular))
            .foregroundStyle(.white.opacity(0.5))
        }
        Spacer(minLength: 8)
        LiveVoiceTimer(state: state, size: 20)
          .frame(width: 72, alignment: .trailing)
      }
      if #available(iOS 17.0, *) {
        LiveVoiceButtons(state: state)
      }
    }
    .padding(.horizontal, 16)
    .padding(.vertical, 14)
  }
}
