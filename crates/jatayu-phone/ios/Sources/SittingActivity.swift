// What the Lock Screen and the Dynamic Island show while a session is done
// step by step (docs/plans/step-by-step-sessions.md): the cards the shell
// sent, the buttons pressed on them, and the alarm at the end of a rest.
//
// Like LiveVoice.swift this one file is compiled into three places -- the
// plugin, the widget extension `JatayuLive` and the app target -- so it
// depends on nothing of Tauri's.
//
// The page and the shell may both be asleep when a button is pressed, and
// there may be no signal. The shell therefore hands over the whole list of
// cards from the current step on, and a press is kept here until the shell
// has taken it, while the card moves on by itself and the app is kept awake
// long enough to send it (`SittingHold`). The plugin and the app
// target each have their own copy of these types in the one process, so what
// they share is in `UserDefaults`, under a lock on that object.

import ActivityKit
import AppIntents
import Foundation
import UserNotifications

// ---- what the shell sends ------------------------------------------------------

/// The words of the alarm at the end of a card's clock.
struct SittingWords: Codable, Hashable, Sendable {
  var title: String
  var body: String
}

/// One card of `jatayu_core::sitting::SittingCards`, as far as it is drawn.
/// Words that do not apply are empty.
struct SittingCard: Codable, Hashable, Sendable {
  /// The step's number in the sitting; a press names it.
  var step: Int
  /// `set`, `rest`, `do` or `ask`.
  var kind: String
  var title: String
  var place = ""
  /// The large figure on the right, and its unit.
  var big = ""
  var unit = ""
  /// "3 of 5", for the Dynamic Island.
  var chip = ""
  var reps: Int?
  /// How long the step is for.
  var seconds: Int?
  /// A rest: when its time is up the next card follows with nothing pressed.
  var movesOn = false
  /// What the main button says.
  var button = ""
  /// What is said when its clock runs out. None for a card with no clock.
  var alarm: SittingWords?

  /// The length of the clock that starts with the step. A set held for a time
  /// waits to be told, as getting into it takes a moment.
  var clockSeconds: Int? {
    kind == "rest" || kind == "do" ? seconds : nil
  }

  /// Every card has been pressed past. Only the app can finish a session.
  static let over = SittingCard(
    step: -1, kind: "over", title: "All steps done", place: "Open Jatayu to finish")
}

/// `jatayu_core::sitting::SittingCards`.
struct SittingCards: Codable, Sendable {
  var sitting: String
  var rev: Int
  var look: String
  var pausedAt: String?
  /// The end of the clock on the first card, when one is running.
  var endsAt: String?
  /// Whether the alarm is heard.
  var sound: Bool?
  /// From the current step on, as if Done were pressed each time.
  var cards: [SittingCard]
}

/// A button pressed, as the shell takes it.
struct SittingPress: Codable, Sendable {
  /// An id of its own, so that sending it twice does it once.
  var op: String
  var at: String
  var sitting: String
  /// `done` or `more`.
  var type: String
  var step: Int
  var reps: Int?
  var seconds: Int?
}

// ---- what is kept ----------------------------------------------------------------

/// What is on the Lock Screen now: the cards still to come and the clock on
/// the first of them.
struct SittingRecord: Codable, Sendable {
  var list: SittingCards
  /// When the clock started and when it ends.
  var from: Date?
  var endsAt: Date?
  var pausedAt: Date?
  /// The reps chosen with minus and plus on the first card.
  var reps: Int?

  init(_ list: SittingCards) {
    self.list = list
    endsAt = Self.date(list.endsAt)
    pausedAt = Self.date(list.pausedAt)
    from = endsAt.map { $0 - Double(list.cards.first?.seconds ?? 0) }
  }

  /// The shell's times are RFC 3339, with or without a fraction of a second.
  static func date(_ text: String?) -> Date? {
    guard let text else { return nil }
    let whole = text.replacingOccurrences(of: "\\.[0-9]+", with: "", options: .regularExpression)
    return ISO8601DateFormatter().date(from: whole)
  }

  /// On to the next card, its clock started at `at`.
  mutating func advance(at: Date) {
    if !list.cards.isEmpty {
      list.cards.removeFirst()
    }
    reps = nil
    pausedAt = nil
    if let seconds = list.cards.first?.clockSeconds {
      from = at
      endsAt = at + Double(seconds)
    } else {
      from = nil
      endsAt = nil
    }
  }

  /// Move on past a rest whose time is up.
  mutating func settle(now: Date) {
    while pausedAt == nil, list.cards.first?.movesOn == true, let end = endsAt, end <= now {
      advance(at: end)
    }
  }

  /// Any press but a change of reps carries a paused session on.
  mutating func resume(at: Date) {
    guard let paused = pausedAt else { return }
    let away = max(0, at.timeIntervalSince(paused))
    from = from.map { $0 + away }
    endsAt = endsAt.map { $0 + away }
    pausedAt = nil
  }
}

/// The record and the queue of presses, on disk so that both outlive the app.
enum SittingStore {
  private static let recordKey = "sitting.shown"
  private static let pressesKey = "sitting.presses"

  /// Posted on `NotificationCenter` when a press was queued, for the plugin.
  static let pressed = Notification.Name("app.jatayu.sitting.press")

  private static var defaults: UserDefaults { .standard }

  private static func locked<T>(_ body: () -> T) -> T {
    let shared = defaults
    objc_sync_enter(shared)
    defer { objc_sync_exit(shared) }
    return body()
  }

  private static func read<T: Decodable>(_ key: String) -> T? {
    defaults.data(forKey: key).flatMap { try? JSONDecoder().decode(T.self, from: $0) }
  }

  private static func write<T: Encodable>(_ value: T, _ key: String) {
    defaults.set(try? JSONEncoder().encode(value), forKey: key)
  }

  static func record() -> SittingRecord? {
    locked { read(recordKey) }
  }

  static func presses() -> [SittingPress] {
    locked { read(pressesKey) ?? [] }
  }

  /// The shell has these: forget them.
  static func forget(_ ops: [String]) {
    locked {
      let waiting: [SittingPress] = read(pressesKey) ?? []
      write(waiting.filter { !ops.contains($0.op) }, pressesKey)
    }
  }

  /// Take the record away. Presses not yet taken stay.
  static func clear() {
    locked { defaults.removeObject(forKey: recordKey) }
  }

  /// Keep the cards the shell sent, with whatever was pressed here and has
  /// not reached it applied again, so the card does not step back.
  static func show(_ list: SittingCards, now: Date) {
    locked {
      let old: SittingRecord? = read(recordKey)
      let same = old?.list.sitting == list.sitting
      if same, let old, list.rev < old.list.rev { return }
      var record = SittingRecord(list)
      // Only `done`: the shell's clock may already have the time a `more`
      // asked for, and it must not be added twice.
      let waiting: [SittingPress] = read(pressesKey) ?? []
      for press in waiting where press.sitting == list.sitting && press.type == "done" {
        if record.list.cards.first?.step == press.step {
          record.advance(at: SittingRecord.date(press.at) ?? now)
        }
      }
      record.settle(now: now)
      // The same step as before keeps the reps chosen on it, and the start
      // of its clock, which more time does not move.
      if same, let old, let before = old.list.cards.first, let first = record.list.cards.first,
        before.step == first.step
      {
        if before.reps == first.reps {
          record.reps = old.reps
        }
        if let started = old.from, let from = record.from {
          record.from = min(started, from)
        }
      }
      write(record, recordKey)
    }
  }

  /// What a button does: `reps` changes the number on a set by `amount`,
  /// `done` ends the step and `more` adds `amount` seconds to its clock. A
  /// button on a card that is no longer the current one does nothing. Whether
  /// a press was queued.
  static func press(sitting: String, step: Int, action: String, amount: Int, at: Date) -> Bool {
    locked {
      guard var record: SittingRecord = read(recordKey), record.list.sitting == sitting else {
        return false
      }
      record.settle(now: at)
      guard let card = record.list.cards.first, card.step == step else { return false }
      var press = SittingPress(
        op: UUID().uuidString.lowercased(), at: ISO8601DateFormatter().string(from: at),
        sitting: sitting, type: action, step: step)
      switch action {
      case "reps":
        record.reps = max(0, (record.reps ?? card.reps ?? 0) + amount)
        write(record, recordKey)
        return false
      case "more":
        record.resume(at: at)
        guard let end = record.endsAt else { return false }
        record.endsAt = max(end, at) + Double(amount)
        press.seconds = amount
      default:
        press.reps = record.reps ?? card.reps
        record.advance(at: at)
      }
      write(record, recordKey)
      let waiting: [SittingPress] = read(pressesKey) ?? []
      write(waiting + [press], pressesKey)
      return true
    }
  }
}

/// Keeps the app running after a press until the shell has sent it. Without
/// this iOS puts the app back to sleep as soon as the button's own work is
/// done, and the press waits for the app to be opened.
enum SittingHold {
  /// iOS gives about thirty seconds. This ends by itself before that.
  private static let seconds = 25.0

  /// Not `beginBackgroundTask`, which the widget extension may not name.
  static func untilSent() {
    let end = Date() + seconds
    let expired = DispatchSemaphore(value: 0)
    ProcessInfo.processInfo.performExpiringActivity(withReason: "Sending a session's step") {
      over in
      // Called again with `true` while the first is still waiting.
      guard !over else {
        expired.signal()
        return
      }
      while Date() < end, !SittingStore.presses().isEmpty {
        if expired.wait(timeout: .now() + 0.25) == .success { return }
      }
    }
  }
}

// ---- the alarm at the end of a clock ---------------------------------------------

/// A local notification when a rest or a timed step is over. Nothing wakes the
/// app at that moment, so it is scheduled ahead. The plugin does not show it
/// while the app is in front (Notifications.swift).
enum SittingAlarm {
  /// Not `later-`: scheduling reminders removes every one of those.
  static let prefix = "sitting-"
  private static let id = prefix + "rest"
  /// The end of the timed step a rest leads to: nothing runs as the rest ends
  /// to schedule it then.
  private static let afterId = prefix + "after"

  /// Schedule the alarms the record calls for, or none. `seen` also takes down
  /// those already shown: their clocks have been answered.
  static func refresh(seen: Bool) async {
    let center = UNUserNotificationCenter.current()
    center.removePendingNotificationRequests(withIdentifiers: [id, afterId])
    if seen {
      center.removeDeliveredNotifications(withIdentifiers: [id, afterId])
    }
    guard let record = SittingStore.record(), record.pausedAt == nil,
      let first = record.list.cards.first, let end = record.endsAt
    else { return }
    let sound = record.list.sound ?? true
    let wait = end.timeIntervalSinceNow
    if let words = first.alarm, wait > 0 {
      await add(id, words, wait: wait, sound: sound)
    }
    guard first.movesOn, record.list.cards.count > 1 else { return }
    let next = record.list.cards[1]
    guard next.kind == "do", let seconds = next.seconds, let words = next.alarm,
      wait + Double(seconds) > 0
    else { return }
    await add(afterId, words, wait: wait + Double(seconds), sound: sound)
  }

  private static func add(_ id: String, _ words: SittingWords, wait: TimeInterval, sound: Bool)
    async
  {
    let content = UNMutableNotificationContent()
    content.title = words.title
    content.body = words.body
    content.sound = sound ? .default : nil
    let trigger = UNTimeIntervalNotificationTrigger(timeInterval: wait, repeats: false)
    try? await UNUserNotificationCenter.current().add(
      UNNotificationRequest(identifier: id, content: content, trigger: trigger))
  }
}

// ---- the activity ---------------------------------------------------------------

/// One activity is one sitting.
@available(iOS 16.2, *)
struct SittingAttributes: ActivityAttributes {
  struct ContentState: Codable, Hashable, Sendable {
    var card: SittingCard
    /// What follows, shown once a rest's time is up and nothing has run.
    var next: SittingCard?
    var from: Date?
    var endsAt: Date?
    var pausedAt: Date?
  }

  var sitting: String
  /// A `SessionLook`: the icon and colour.
  var look: String
}

@available(iOS 16.2, *)
enum SittingLive {
  /// Make the activity show what is kept, and end any other. `start` asks
  /// for one when there is none, which only the app in front may do.
  static func refresh(start: Bool) async throws {
    let record = SittingStore.record()
    var shown = false
    for activity in Activity<SittingAttributes>.activities {
      let gone = activity.activityState == .ended || activity.activityState == .dismissed
      if let record, !gone, !shown, activity.attributes.sitting == record.list.sitting {
        await activity.update(content(record))
        shown = true
      } else {
        await activity.end(nil, dismissalPolicy: .immediate)
      }
    }
    guard start, !shown, let record else { return }
    _ = try Activity<SittingAttributes>.request(
      attributes: SittingAttributes(sitting: record.list.sitting, look: record.list.look),
      content: content(record), pushType: nil)
  }

  private static func content(
    _ record: SittingRecord
  ) -> ActivityContent<SittingAttributes.ContentState> {
    var card = record.list.cards.first ?? .over
    if let reps = record.reps {
      card.reps = reps
      // A set with no weight has its reps as the large figure.
      if card.unit == "rep" || card.unit == "reps" {
        card.big = String(reps)
        card.unit = reps == 1 ? "rep" : "reps"
      }
    }
    let state = SittingAttributes.ContentState(
      card: card, next: record.list.cards.dropFirst().first, from: record.from,
      endsAt: record.endsAt, pausedAt: record.pausedAt)
    // Stale when the time is up: the widget then draws what comes after.
    return ActivityContent(state: state, staleDate: record.pausedAt == nil ? record.endsAt : nil)
  }
}

// ---- the buttons -------------------------------------------------------------

/// Every button on the activity. A `LiveActivityIntent` runs in the app's own
/// process, started for it if need be, so the press is queued and the card
/// moved on before the shell has heard of it. The sending is not waited for
/// here: the buttons do nothing until this returns.
@available(iOS 17.0, *)
struct SittingPressIntent: LiveActivityIntent {
  static let title: LocalizedStringResource = "Press a session button"
  static let isDiscoverable = false

  @Parameter(title: "Session") var sitting: String
  @Parameter(title: "Step") var step: Int
  @Parameter(title: "Action") var action: String
  @Parameter(title: "Amount") var amount: Int

  init() {}

  init(sitting: String, step: Int, action: String, amount: Int = 0) {
    self.sitting = sitting
    self.step = step
    self.action = action
    self.amount = amount
  }

  func perform() async throws -> some IntentResult {
    if SittingStore.press(sitting: sitting, step: step, action: action, amount: amount, at: Date()) {
      SittingHold.untilSent()
      NotificationCenter.default.post(name: SittingStore.pressed, object: nil)
    }
    await SittingAlarm.refresh(seen: true)
    try await SittingLive.refresh(start: false)
    return .result()
  }
}
