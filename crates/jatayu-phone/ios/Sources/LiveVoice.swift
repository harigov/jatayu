// What the Dynamic Island and the Lock Screen show while the person talks to
// the assistant (docs/plans/phone.md, "A conversation shown live").
//
// This one file is compiled into three places, which must agree on every
// name in it, so it depends on nothing but Foundation, SwiftUI, ActivityKit
// and AppIntents (never Tauri):
//
// - the plugin (PhonePlugin.swift), which starts, updates and ends the
//   activity;
// - the widget extension `JatayuLive` (crates/jatayu-app/gen/apple), which
//   draws it;
// - the app target itself, because App Intents reads the intents' metadata
//   only from the app's own sources, not from the static library inside it.
//
// It shows the state and never a word of the conversation: the Lock Screen is
// seen by whoever holds the phone.
//
// Availability. ActivityKit's `ActivityContent` and the request, update and
// end calls that take it are iOS 16.2; the app itself runs on 16.0, so
// everything here is marked and the plugin checks before it touches it.
// Buttons on an activity are iOS 17 (`LiveActivityIntent`).

import ActivityKit
import AppIntents
import Foundation
import SwiftUI

/// Nothing is fixed for the life of an activity: it is one conversation,
/// and everything that can change is in `ContentState`.
@available(iOS 16.2, *)
struct LiveVoiceAttributes: ActivityAttributes {
  /// `jatayu_phone::LiveVoice`, as the shell sends it.
  struct ContentState: Codable, Hashable {
    /// `starting`, `listening`, `hearing`, `thinking`, `speaking`,
    /// `waiting` or `paused`. Anything else reads as `starting`.
    var phase: String
    /// Nothing the person says is heard.
    var muted: Bool
    /// When the conversation began, in milliseconds since the Unix epoch.
    /// The timer counts up from it by itself, so no tick is ever sent.
    var sinceMs: Int64
  }
}

@available(iOS 16.2, *)
extension LiveVoiceAttributes.ContentState {
  /// Where the timer counts from.
  var start: Date {
    Date(timeIntervalSince1970: Double(sinceMs) / 1000)
  }

  /// The word for the state; "Muted" over any of them.
  var word: String {
    if muted { return "Muted" }
    switch phase {
    case "listening": return "Listening"
    case "hearing": return "Hearing you"
    case "thinking": return "Thinking"
    case "speaking": return "Speaking"
    case "waiting": return "Waiting for you"
    case "paused": return "Paused"
    default: return "Starting"
    }
  }

  /// The SF Symbol for the state.
  var symbolName: String {
    if muted { return "mic.slash.fill" }
    switch phase {
    case "listening", "hearing": return "waveform"
    case "thinking": return "sparkles"
    case "speaking": return "speaker.wave.2.fill"
    case "waiting": return "hand.tap"
    case "paused": return "pause.circle.fill"
    default: return "ellipsis"
    }
  }

  /// "Hearing you" draws its waveform bolder than "Listening".
  var symbolWeight: Font.Weight {
    !muted && phase == "hearing" ? .heavy : .semibold
  }

  /// The state's colour: Jatayu's amber while listening, violet while
  /// thinking, teal while speaking, red when muted, the system's secondary
  /// where nothing is happening.
  var colour: Color {
    if muted { return LiveVoiceColours.red }
    switch phase {
    case "listening", "hearing": return LiveVoiceColours.amber
    case "thinking": return LiveVoiceColours.violet
    case "speaking": return LiveVoiceColours.teal
    default: return Color.secondary
    }
  }

  /// Sound is moving right now, in either direction.
  var isLive: Bool {
    !muted && (phase == "hearing" || phase == "speaking")
  }
}

/// The palette of docs/plans/phone.md; the same hexes as on Android.
enum LiveVoiceColours {
  static let amber = Color(red: 0xE8 / 255, green: 0x91 / 255, blue: 0x3A / 255)
  static let violet = Color(red: 0x9B / 255, green: 0x7B / 255, blue: 0xFF / 255)
  static let teal = Color(red: 0x3F / 255, green: 0xC1 / 255, blue: 0xB0 / 255)
  static let red = Color(red: 1.0, green: 0x45 / 255, blue: 0x3A / 255)
}

// ---- the buttons --------------------------------------------------------------

/// The name on `NotificationCenter` of a button pressed on the activity, and
/// the key in its `userInfo` that holds `"mute"` or `"end"`. The plugin
/// listens for it once `watchLive` was called and sends it to the shell.
enum LiveVoicePress {
  static let name = Notification.Name("app.jatayu.liveVoice.press")
  static let actionKey = "action"

  static func post(_ action: String) {
    NotificationCenter.default.post(name: name, object: nil, userInfo: [actionKey: action])
  }
}

/// Mute the microphone, or unmute it: the other of what the activity last
/// showed, which the shell decides. A `LiveActivityIntent` is run by the
/// system in the app's own process, not the extension's, so the app need not
/// be brought to the front -- it is kept running by its audio session.
@available(iOS 17.0, *)
struct LiveVoiceMuteIntent: LiveActivityIntent {
  static let title: LocalizedStringResource = "Mute or unmute"
  static let description = IntentDescription("Mutes the microphone in a conversation, or unmutes it.")

  init() {}

  func perform() async throws -> some IntentResult {
    LiveVoicePress.post("mute")
    return .result()
  }
}

/// End the conversation.
@available(iOS 17.0, *)
struct LiveVoiceEndIntent: LiveActivityIntent {
  static let title: LocalizedStringResource = "End the conversation"
  static let description = IntentDescription("Ends the conversation with the assistant.")

  init() {}

  func perform() async throws -> some IntentResult {
    LiveVoicePress.post("end")
    return .result()
  }
}
