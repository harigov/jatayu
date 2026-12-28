// The phone's notifications on an iPhone: asking to show them, showing one,
// hearing that one was tapped, and registering with Apple for pushes
// (docs/plans/phone-notifications.md, section 3). It decides nothing: the
// shell (`jatayu-app/src/phone/notify.rs`) says what to post and whether to
// register.
//
// The plugin is the `UNUserNotificationCenter` delegate, so that a
// notification is shown while the app is in front too, and so that a tap on
// one of ours -- a push Apple delivered or one posted here -- is heard.
// `tauri-plugin-notification` is not used on the phone: its delegate shows
// nothing for a push and crashes on one it did not make.
//
// A tap may be what starts the app. iOS holds the response until a delegate
// exists, and this one is set when the plugin is made (`PhonePlugin.init`),
// which is as the app starts; the address is kept until the shell takes it.

import Foundation
import Tauri
import UIKit
import UserNotifications

// ---- arguments and answers ---------------------------------------------------

struct NotifyPostArgs: Decodable {
  let id: String
  let title: String
  let body: String?
  /// Where a tap goes in the app.
  let url: String?
  let quiet: Bool?
}

/// `jatayu_phone::Later`.
struct NotifyLaterArgs: Decodable {
  let id: String
  let title: String
  let body: String?
  let url: String?
  let quiet: Bool?
  let at: Double
  let isPrivate: Bool

  enum CodingKeys: String, CodingKey {
    case id, title, body, url, quiet, at
    case isPrivate = "private"
  }
}

struct NotifyScheduleArgs: Decodable {
  let items: [NotifyLaterArgs]
}

struct NotifyClearArgs: Decodable {
  let ids: [String]
}

struct NotifyWatchArgs: Decodable {
  /// A Rust `Channel`: every tap is sent through it.
  let handler: Channel
}

/// `jatayu_phone::NotifyStatus`.
struct NotifyStatusOut: Encodable {
  var permission: String
}

/// `jatayu_phone::PushToken`.
struct PushTokenOut: Encodable {
  var token: String
  var topic: String
  var sandbox: Bool
}

/// `jatayu_phone::Phone::show_words`.
struct ShowWordsArgs: Decodable {
  struct Words: Decodable {
    let title: String
    let body: String
  }

  let hidden: Words?
  let careful: Bool
}

/// `jatayu_phone::PushKeys`, or none.
struct PushKeysOut: Encodable {
  struct Keys: Encodable {
    var p256dh: String
    var auth: String
  }

  var keys: Keys?
}

/// `{ url }`, the key written even when there is none.
struct OpenedOut: Encodable {
  var url: String?

  enum CodingKeys: String, CodingKey {
    case url
  }

  func encode(to encoder: Encoder) throws {
    var c = encoder.container(keyedBy: CodingKeys.self)
    try c.encode(url, forKey: .url)
  }
}

// ---- the delegate and the registration ---------------------------------------

final class Notifications: NSObject, UNUserNotificationCenterDelegate {
  static let shared = Notifications()

  /// What the person is asked for, here and for the icon's number
  /// (`PhonePlugin.setBadge`): iOS asks once, so a question for less would
  /// leave the rest silenced with nothing left to ask.
  static let authorizationOptions: UNAuthorizationOptions = [.alert, .sound, .badge]

  /// A notification shown again with the same identifier inside this many
  /// seconds goes to the list only: a push and the app's own for the same
  /// thing are one banner, not two.
  static let repeatWindow: TimeInterval = 15

  /// How long Apple has to answer a registration.
  static let registerLimit: TimeInterval = 15

  private let lock = NSLock()
  /// When each identifier was last presented in front.
  private var presented: [String: Date] = [:]
  /// The address of the last tap, until the shell takes it.
  private var opened: String?
  /// Where taps are sent while the app runs.
  private var watcher: Channel?
  private var activeObserved = false
  /// The `registerPush` calls waiting for Apple, all answered together.
  private var waiting: [Invoke] = []
  private var observers: [NSObjectProtocol] = []
  private var limit: DispatchWorkItem?

  // ---- the delegate ------------------------------------------------------------

  /// Make this the center's delegate, as often as asked: another library may
  /// set its own when it loads, and the last to set it is the one that is
  /// heard. Set when the plugin is made, when registering, and each time the
  /// app becomes active.
  func install() {
    let center = UNUserNotificationCenter.current()
    if center.delegate !== self {
      center.delegate = self
    }
    lock.lock()
    let observe = !activeObserved
    activeObserved = true
    lock.unlock()
    if observe {
      NotificationCenter.default.addObserver(
        self, selector: #selector(becameActive),
        name: UIApplication.didBecomeActiveNotification, object: nil)
    }
  }

  @objc private func becameActive(_ note: Notification) {
    install()
  }

  func userNotificationCenter(
    _ center: UNUserNotificationCenter,
    willPresent notification: UNNotification,
    withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
  ) {
    let id = notification.request.identifier
    // A rest is over, and the app on screen says so itself.
    if id.hasPrefix(SittingAlarm.prefix) {
      completionHandler([])
      return
    }
    let now = Date()
    lock.lock()
    let again = presented[id].map { now.timeIntervalSince($0) < Self.repeatWindow } ?? false
    presented[id] = now
    presented = presented.filter { now.timeIntervalSince($0.value) < Self.repeatWindow }
    lock.unlock()
    completionHandler(again ? [.list] : [.banner, .list, .sound, .badge])
  }

  func userNotificationCenter(
    _ center: UNUserNotificationCenter,
    didReceive response: UNNotificationResponse,
    withCompletionHandler completionHandler: @escaping () -> Void
  ) {
    defer { completionHandler() }
    guard response.actionIdentifier == UNNotificationDefaultActionIdentifier else { return }
    guard let url = Self.tapAddress(response.notification.request) else { return }
    open(url)
  }

  /// Keep where the app is to go until the shell takes it, and tell the watcher.
  func open(_ url: String) {
    lock.lock()
    opened = url
    let channel = watcher
    lock.unlock()
    if let channel {
      _ = try? channel.send(OpenedOut(url: url))
    }
  }

  /// `userInfo["jatayu"]["url"]`, in a push's payload and in what `post`
  /// makes alike.
  static func address(in userInfo: [AnyHashable: Any]) -> String? {
    guard let ours = userInfo["jatayu"] as? [String: Any] else { return nil }
    return ours["url"] as? String
  }

  /// The list of recent notifications, `jatayu_core::notice::address::RECENT`.
  static let recent = "/?settings=activity&part=recent"

  /// Where a tap goes. Never nowhere for one of ours: a push that could not be
  /// opened when it arrived (the phone not unlocked since a restart) is opened
  /// now, and one with no address at all shows the recent notifications.
  static func tapAddress(_ request: UNNotificationRequest) -> String? {
    // A tap on the end of a rest only opens the app, where the session is.
    if request.identifier.hasPrefix(SittingAlarm.prefix) { return nil }
    let userInfo = request.content.userInfo
    if let url = address(in: userInfo), !url.isEmpty { return url }
    if let url = sealedAddress(in: userInfo), !url.isEmpty { return url }
    // Anything that is not a push was posted by this app.
    let ours = userInfo["jatayu"] != nil || !(request.trigger is UNPushNotificationTrigger)
    return ours ? recent : nil
  }

  /// The address inside a push that is still sealed.
  private static func sealedAddress(in userInfo: [AnyHashable: Any]) -> String? {
    guard let ours = userInfo["jatayu"] as? [String: Any],
      let sealed = ours["sealed"] as? String,
      let keys = try? Sealed.load()
    else { return nil }
    return (try? Sealed.words(in: sealed, with: keys))?.url
  }

  func takeOpened() -> String? {
    lock.lock()
    defer { lock.unlock() }
    let url = opened
    opened = nil
    return url
  }

  func watch(_ channel: Channel) {
    lock.lock()
    watcher = channel
    lock.unlock()
  }

  // ---- permission ----------------------------------------------------------------

  static func permission() async -> String {
    let settings = await UNUserNotificationCenter.current().notificationSettings()
    switch settings.authorizationStatus {
    case .authorized, .provisional, .ephemeral:
      return "granted"
    case .notDetermined:
      return "ask"
    default:
      return "denied"
    }
  }

  static func ask() async -> String {
    let center = UNUserNotificationCenter.current()
    if await center.notificationSettings().authorizationStatus == .notDetermined {
      _ = try? await center.requestAuthorization(options: authorizationOptions)
    }
    return await permission()
  }

  // ---- posting -------------------------------------------------------------------

  static func post(_ args: NotifyPostArgs) async throws {
    let content = UNMutableNotificationContent()
    content.title = args.title
    if let body = args.body {
      content.body = body
    }
    if args.quiet == true {
      content.interruptionLevel = .passive
    } else {
      content.sound = .default
    }
    if let url = args.url {
      content.userInfo = ["jatayu": ["url": url]]
    }
    let request = UNNotificationRequest(identifier: args.id, content: content, trigger: nil)
    try await UNUserNotificationCenter.current().add(request)
  }

  // ---- for later ---------------------------------------------------------------

  private static let scheduledPrefix = "later-"

  /// Schedule these in place of every one scheduled before.
  static func schedule(_ items: [NotifyLaterArgs]) async throws {
    let center = UNUserNotificationCenter.current()
    let wanted = Set(items.map { scheduledPrefix + $0.id })
    let stale = await center.pendingNotificationRequests().map(\.identifier)
      .filter { $0.hasPrefix(scheduledPrefix) && !wanted.contains($0) }
    center.removePendingNotificationRequests(withIdentifiers: stale)
    for item in items {
      let wait = item.at - Date().timeIntervalSince1970
      guard wait > 0 else { continue }
      let content = UNMutableNotificationContent()
      content.title = item.title
      content.body = Sealed.shownBody(item.body)
      if item.quiet == true {
        content.interruptionLevel = .passive
      } else {
        content.sound = .default
      }
      // `at` and `private` are for `reword`.
      var ours: [String: Any] = ["at": item.at, "private": item.isPrivate]
      ours["url"] = item.url
      content.userInfo = ["jatayu": ours]
      let trigger = UNTimeIntervalNotificationTrigger(timeInterval: wait, repeats: false)
      try await center.add(
        UNNotificationRequest(
          identifier: scheduledPrefix + item.id, content: content, trigger: trigger))
    }
  }

  /// Take the words out of what is scheduled, as the person just chose, with no
  /// computer to ask. A request's own trigger counts from when it is added, so
  /// each is given a new one.
  static func reword(_ args: ShowWordsArgs) async throws {
    let center = UNUserNotificationCenter.current()
    for request in await center.pendingNotificationRequests()
    where request.identifier.hasPrefix(scheduledPrefix) {
      guard let ours = request.content.userInfo["jatayu"] as? [String: Any],
        let at = ours["at"] as? Double,
        let content = request.content.mutableCopy() as? UNMutableNotificationContent
      else { continue }
      if let hidden = args.hidden {
        content.title = hidden.title
        content.body = Sealed.hiddenWords
      } else if args.careful, ours["private"] as? Bool == true {
        content.body = Sealed.openWords
      } else {
        continue
      }
      let wait = at - Date().timeIntervalSince1970
      guard wait > 0 else { continue }
      let trigger = UNTimeIntervalNotificationTrigger(timeInterval: wait, repeats: false)
      try await center.add(
        UNNotificationRequest(identifier: request.identifier, content: content, trigger: trigger))
    }
  }

  /// Take down what is up under these ids, and the scheduled ones that have
  /// been shown: the next reminder of the same event stays.
  static func clear(_ ids: [String]) async {
    let center = UNUserNotificationCenter.current()
    let scheduled = ids.map { scheduledPrefix + $0 + "-" }
    let shown = await center.deliveredNotifications().map(\.request.identifier)
      .filter { id in scheduled.contains { id.hasPrefix($0) } }
    center.removeDeliveredNotifications(withIdentifiers: ids + shown)
    center.removePendingNotificationRequests(withIdentifiers: ids)
  }

  // ---- registering with Apple -----------------------------------------------------

  /// Ask Apple for a device token. Calls that arrive while one is out wait
  /// for the same answer; none waits longer than `registerLimit`.
  func register(_ invoke: Invoke) {
    install()
    lock.lock()
    waiting.append(invoke)
    let first = waiting.count == 1
    if first {
      let center = NotificationCenter.default
      observers = [
        center.addObserver(
          forName: Notification.Name("JatayuDidRegisterForRemoteNotifications"), object: nil,
          queue: nil
        ) { [weak self] note in
          self?.registered(note.object)
        },
        center.addObserver(
          forName: Notification.Name("JatayuDidFailToRegisterForRemoteNotifications"),
          object: nil, queue: nil
        ) { [weak self] note in
          self?.failed(note.object)
        },
      ]
      let item = DispatchWorkItem { [weak self] in
        self?.finish(nil, "Apple did not answer in time")
      }
      limit = item
      DispatchQueue.main.asyncAfter(deadline: .now() + Self.registerLimit, execute: item)
    }
    lock.unlock()
    guard first else { return }
    DispatchQueue.main.async {
      UIApplication.shared.registerForRemoteNotifications()
    }
  }

  private func registered(_ object: Any?) {
    guard let data = object as? Data, !data.isEmpty else {
      finish(nil, "Apple did not give this iPhone a token")
      return
    }
    let token = data.map { String(format: "%02x", $0) }.joined()
    finish(
      PushTokenOut(
        token: token, topic: Bundle.main.bundleIdentifier ?? "", sandbox: Self.isSandbox), nil)
  }

  private func failed(_ object: Any?) {
    let why = (object as? NSError)?.localizedDescription ?? "no reason given"
    NSLog("Jatayu: Apple would not register for pushes: %@", why)
    finish(nil, "This build can't get notifications from Apple")
  }

  /// Answer every waiting call, once.
  private func finish(_ token: PushTokenOut?, _ problem: String?) {
    lock.lock()
    let calls = waiting
    waiting = []
    limit?.cancel()
    limit = nil
    let watching = observers
    observers = []
    lock.unlock()
    for observer in watching {
      NotificationCenter.default.removeObserver(observer)
    }
    for call in calls {
      if let token {
        call.resolve(token)
      } else {
        call.reject(problem ?? "Apple did not answer")
      }
    }
  }

  /// Which of Apple's two push services this build is for. A build signed
  /// for development carries its provisioning profile, which says so in its
  /// entitlements; a store or TestFlight build has no profile and is for the
  /// real one; the Simulator has no real one at all. A profile that cannot
  /// be read is taken for the real one.
  static var isSandbox: Bool {
    #if targetEnvironment(simulator)
      return true
    #else
      guard let url = Bundle.main.url(forResource: "embedded", withExtension: "mobileprovision"),
        let data = try? Data(contentsOf: url)
      else { return false }
      // A signed envelope with the profile's property list inside it, as text.
      guard let start = data.range(of: Data("<?xml".utf8)),
        let end = data.range(
          of: Data("</plist>".utf8), options: [], in: start.lowerBound..<data.endIndex)
      else { return false }
      let xml = Data(data[start.lowerBound..<end.upperBound])
      guard
        let plist = try? PropertyListSerialization.propertyList(
          from: xml, options: [], format: nil) as? [String: Any],
        let entitlements = plist["Entitlements"] as? [String: Any],
        let environment = entitlements["aps-environment"] as? String
      else { return false }
      return environment == "development"
    #endif
  }
}

// ---- the commands ------------------------------------------------------------

struct NotifyOpenArgs: Decodable {
  let url: String
}

extension PhonePlugin {
  @objc public func notifyStatus(_ invoke: Invoke) throws {
    Task {
      invoke.resolve(NotifyStatusOut(permission: await Notifications.permission()))
    }
  }

  /// The system's question, answered once the person has. Shown only while
  /// the app is in front, which the shell's caller is a person tapping.
  @objc public func notifyAsk(_ invoke: Invoke) throws {
    Notifications.shared.install()
    Task {
      invoke.resolve(NotifyStatusOut(permission: await Notifications.ask()))
    }
  }

  @objc public func registerPush(_ invoke: Invoke) throws {
    Notifications.shared.register(invoke)
  }

  /// The extension that opens sealed pushes is in this build. Without it they
  /// would all say only that there is something, so the relay is not used.
  static var opensSealed: Bool {
    guard let plugins = Bundle.main.builtInPlugInsURL else { return false }
    return FileManager.default.fileExists(
      atPath: plugins.appendingPathComponent("NotificationService.appex").path)
  }

  @objc public func pushKeys(_ invoke: Invoke) throws {
    guard Self.opensSealed else {
      invoke.resolve(PushKeysOut(keys: nil))
      return
    }
    do {
      let keys = try Sealed.loadOrMake()
      invoke.resolve(PushKeysOut(keys: .init(p256dh: keys.p256dh, auth: keys.auth)))
    } catch {
      NSLog("Jatayu: no keys for sealed notifications: %@", String(describing: error))
      invoke.reject("This iPhone's notification keys could not be read")
    }
  }

  @objc public func showWords(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(ShowWordsArgs.self)
    Sealed.hidesWords = args.hidden != nil
    Task {
      do {
        try await Notifications.reword(args)
        invoke.resolve(Self.emptyAnswer)
      } catch {
        invoke.reject("Reminders could not be changed: \(error.localizedDescription)")
      }
    }
  }

  @objc public func unregisterPush(_ invoke: Invoke) throws {
    DispatchQueue.main.async {
      UIApplication.shared.unregisterForRemoteNotifications()
      invoke.resolve(Self.emptyAnswer)
    }
  }

  @objc public func postNotification(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(NotifyPostArgs.self)
    Notifications.shared.install()
    Task {
      do {
        try await Notifications.post(args)
        invoke.resolve(Self.emptyAnswer)
      } catch {
        invoke.reject("The notification could not be shown: \(error.localizedDescription)")
      }
    }
  }

  @objc public func scheduleNotifications(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(NotifyScheduleArgs.self)
    Notifications.shared.install()
    Task {
      do {
        try await Notifications.schedule(args.items)
        invoke.resolve(Self.emptyAnswer)
      } catch {
        invoke.reject("Reminders could not be scheduled: \(error.localizedDescription)")
      }
    }
  }

  @objc public func clearNotifications(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(NotifyClearArgs.self)
    Task {
      await Notifications.clear(args.ids)
      invoke.resolve(Self.emptyAnswer)
    }
  }

  @objc public func openAddress(_ invoke: Invoke) throws {
    Notifications.shared.open(try invoke.parseArgs(NotifyOpenArgs.self).url)
    invoke.resolve(Self.emptyAnswer)
  }

  @objc public func takeOpened(_ invoke: Invoke) throws {
    invoke.resolve(OpenedOut(url: Notifications.shared.takeOpened()))
  }

  @objc public func watchOpened(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(NotifyWatchArgs.self)
    Notifications.shared.watch(args.handler)
    invoke.resolve(Self.emptyAnswer)
  }
}
