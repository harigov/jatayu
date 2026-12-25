// The calendars already on this iPhone, read through EventKit: iCloud,
// Google, Exchange, whatever the person set up in the phone's settings. Read
// only -- nothing here saves or removes an event -- and nothing is decided
// here about which are read: the shell asks for one calendar at a time and
// sends what it gets (jatayu-app/src/phone/calendars.rs). The shapes are
// `jatayu-phone/src/calendars.rs`'s, and an event's is
// `jatayu_service::phonecal::PhoneEvent`.
//
// Commands:
//
// - `calendars` -> `{ access, calendars: [{ id, name, color, account, kind }] }`.
//   `access` is "granted", "ask" or "denied"; with anything but "granted" the
//   list is empty.
// - `calendarsAllow` -> the same, after the system's question, which iOS shows
//   once. Info.plist must say what the calendars are for (jatayu-app's
//   Info.ios.plist), or iOS kills the app that asks.
// - `calendarEvents { id, fromMs, toMs }` -> `{ events }`, every occurrence
//   between the two, earliest first. EventKit works out the repeats, and looks
//   at no more than four years at once. Refused when the calendars may not be
//   read, or this one is not here: an empty list means an empty calendar, and
//   the shell would empty its copy.

import EventKit
import Foundation
import Tauri
import UIKit

struct CalendarEventsArgs: Decodable {
  let id: String
  let fromMs: Int64
  let toMs: Int64
}

struct DeviceCalendarOut: Encodable {
  let id: String
  let name: String
  let color: String
  let account: String
  /// "own", "subscribed" or "birthdays".
  let kind: String
}

struct DeviceCalendarsOut: Encodable {
  let access: String
  let calendars: [DeviceCalendarOut]
}

struct DeviceGuestOut: Encodable {
  let name: String
  let email: String
  /// Left out when the phone does not know.
  let response: String?
}

struct DeviceEventOut: Encodable {
  let uid: String
  let title: String
  let notes: String
  let location: String
  let url: String
  /// RFC 3339.
  let start: String
  let end: String
  let tz: String
  /// The first and last day (`YYYY-MM-DD`) of an all-day event; left out for
  /// one with a time.
  let allDay: [String]?
  let status: String
  let busy: Bool
  let organizer: String
  let guests: [DeviceGuestOut]
  /// Seconds from the start; negative is before.
  let alerts: [Int64]
}

struct DeviceEventsOut: Encodable {
  let events: [DeviceEventOut]
}

enum CalendarReader {
  /// One store for the life of the app, as Apple asks: making one is slow,
  /// and its objects live only as long as it does.
  static let store = EKEventStore()

  /// Every read, one at a time and off the plugin's own queue: a wide window
  /// takes a moment.
  static let queue = DispatchQueue(label: "app.jatayu.calendars", qos: .utility)

  /// The most events answered for one calendar, which is what the vault
  /// takes, and the longest any one text of an event is.
  static let maxEvents = 20_000
  static let maxText = 8_000

  static func access() -> String {
    let status = EKEventStore.authorizationStatus(for: .event)
    if #available(iOS 17.0, *) {
      switch status {
      case .fullAccess: return "granted"
      // Adding events was allowed some other way: reading is still to ask.
      case .notDetermined, .writeOnly: return "ask"
      default: return "denied"
      }
    }
    switch status {
    case .authorized: return "granted"
    case .notDetermined: return "ask"
    default: return "denied"
    }
  }

  static func ask() async throws {
    if #available(iOS 17.0, *) {
      _ = try await store.requestFullAccessToEvents()
    } else {
      _ = try await store.requestAccess(to: .event)
    }
    // A store made before the answer keeps showing nothing until told.
    store.reset()
  }

  static func list() -> DeviceCalendarsOut {
    let access = Self.access()
    guard access == "granted" else { return DeviceCalendarsOut(access: access, calendars: []) }
    let calendars = store.calendars(for: .event).map { calendar in
      DeviceCalendarOut(
        id: calendar.calendarIdentifier,
        name: calendar.title,
        color: hex(calendar.cgColor),
        account: account(calendar),
        kind: kind(calendar))
    }
    return DeviceCalendarsOut(access: access, calendars: calendars)
  }

  static func kind(_ calendar: EKCalendar) -> String {
    switch calendar.type {
    case .birthday: return "birthdays"
    case .subscription: return "subscribed"
    default: return "own"
    }
  }

  /// Where the phone has it from, as its own Calendar app heads the list.
  static func account(_ calendar: EKCalendar) -> String {
    guard let source = calendar.source else { return "" }
    return source.sourceType == .local ? "On My iPhone" : source.title
  }

  static func hex(_ color: CGColor?) -> String {
    guard let color, let srgb = CGColorSpace(name: CGColorSpace.sRGB),
      let parts = color.converted(to: srgb, intent: .defaultIntent, options: nil)?.components,
      parts.count >= 3
    else { return "" }
    let byte = { (part: CGFloat) in Int((min(max(part, 0), 1) * 255).rounded()) }
    return String(format: "#%02x%02x%02x", byte(parts[0]), byte(parts[1]), byte(parts[2]))
  }

  /// What is on `id` between the two moments; nil when it is not here.
  static func events(in id: String, from: Date, to: Date) -> [DeviceEventOut]? {
    guard let calendar = store.calendar(withIdentifier: id) else { return nil }
    let stamp = ISO8601DateFormatter()
    stamp.formatOptions = [.withInternetDateTime]
    // All-day events float: EventKit gives their midnights where the phone is.
    var days = Calendar(identifier: .gregorian)
    days.timeZone = TimeZone.current
    let predicate = store.predicateForEvents(withStart: from, end: to, calendars: [calendar])
    return store.events(matching: predicate)
      .sorted { $0.compareStartDate(with: $1) == .orderedAscending }
      .prefix(maxEvents)
      .compactMap { out($0, stamp: stamp, days: days) }
  }

  static func out(_ event: EKEvent, stamp: ISO8601DateFormatter, days: Calendar) -> DeviceEventOut?
  {
    guard let start = event.startDate, let end = event.endDate else { return nil }
    let people = (event.attendees ?? []).filter {
      $0.participantType != .room && $0.participantType != .resource
    }
    // Declined by the person: it takes none of their time.
    let declined = people.contains { $0.isCurrentUser && $0.participantStatus == .declined }
    var allDay: [String]?
    if event.isAllDay {
      // The end is the last second of the last day, or the midnight after it.
      let last = max(start, end.addingTimeInterval(-1))
      allDay = [day(start, days), day(last, days)]
    }
    return DeviceEventOut(
      uid: event.calendarItemExternalIdentifier ?? event.eventIdentifier ?? "",
      title: clip(event.title),
      notes: clip(event.hasNotes ? event.notes : nil),
      location: clip(event.location),
      url: clip(event.url?.absoluteString),
      start: stamp.string(from: start),
      end: stamp.string(from: end),
      tz: event.timeZone?.identifier ?? "",
      allDay: allDay,
      status: status(event.status),
      busy: event.availability != .free && event.status != .canceled && !declined,
      organizer: clip(event.organizer.map { $0.name ?? email($0) }),
      guests: people.map {
        DeviceGuestOut(name: $0.name ?? "", email: email($0), response: response($0))
      },
      alerts: (event.alarms ?? []).compactMap { seconds($0, start: start) })
  }

  static func day(_ date: Date, _ days: Calendar) -> String {
    let parts = days.dateComponents([.year, .month, .day], from: date)
    return String(format: "%04d-%02d-%02d", parts.year ?? 1970, parts.month ?? 1, parts.day ?? 1)
  }

  static func status(_ status: EKEventStatus) -> String {
    switch status {
    case .tentative: return "tentative"
    case .canceled: return "cancelled"
    default: return "confirmed"
    }
  }

  static func response(_ person: EKParticipant) -> String? {
    switch person.participantStatus {
    case .accepted, .completed, .inProcess: return "accepted"
    case .declined: return "declined"
    case .tentative: return "tentative"
    case .pending: return "needsAction"
    default: return nil
    }
  }

  /// A person's address, out of the `mailto:` link that is all EventKit has.
  static func email(_ person: EKParticipant) -> String {
    let link = person.url.absoluteString
    guard link.lowercased().hasPrefix("mailto:") else { return "" }
    let address = String(link.dropFirst("mailto:".count))
    return address.removingPercentEncoding ?? address
  }

  /// When an alarm goes off, from the start; nil for one at a place.
  static func seconds(_ alarm: EKAlarm, start: Date) -> Int64? {
    if alarm.structuredLocation != nil { return nil }
    let offset = alarm.absoluteDate?.timeIntervalSince(start) ?? alarm.relativeOffset
    // An alarm somebody set to "none" can sit thousands of years away.
    guard offset.isFinite, abs(offset) < 366 * 86_400 else { return nil }
    return Int64(offset.rounded())
  }

  static func clip(_ text: String?) -> String {
    String((text ?? "").prefix(maxText))
  }
}

extension PhonePlugin {
  @objc public func calendars(_ invoke: Invoke) throws {
    CalendarReader.queue.async { invoke.resolve(CalendarReader.list()) }
  }

  /// Answers once the person has. A refusal is not a failure: `access` says it.
  @objc public func calendarsAllow(_ invoke: Invoke) throws {
    Task {
      if CalendarReader.access() == "ask" {
        do {
          try await CalendarReader.ask()
        } catch {
          invoke.reject("The iPhone couldn’t ask about calendars: \(error.localizedDescription)")
          return
        }
      }
      CalendarReader.queue.async { invoke.resolve(CalendarReader.list()) }
    }
  }

  @objc public func calendarEvents(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(CalendarEventsArgs.self)
    CalendarReader.queue.async {
      guard CalendarReader.access() == "granted" else {
        invoke.reject("Jatayu isn’t allowed to read this iPhone’s calendars")
        return
      }
      let from = Date(timeIntervalSince1970: TimeInterval(args.fromMs) / 1000)
      let to = Date(timeIntervalSince1970: TimeInterval(args.toMs) / 1000)
      guard let events = CalendarReader.events(in: args.id, from: from, to: to) else {
        invoke.reject("That calendar isn’t on this iPhone")
        return
      }
      invoke.resolve(DeviceEventsOut(events: events))
    }
  }
}
