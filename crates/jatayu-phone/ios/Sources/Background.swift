// Time when the app is not in front, on an iPhone: the `watchBackground`,
// `backgroundDone`, `backgroundSchedule`, `backgroundBusy` and
// `appForeground` commands (docs/plans/phone-own-vault.md).
//
// iOS decides when an app that is not in front runs; the app can only ask.
// Two kinds of asking are used here, and a third for a job already begun:
//
// - A short refresh (`BGAppRefreshTask`, about 30 seconds): sync, then look
//   at what is due. Asked for again each time, at the moment the shared code
//   says it next needs one (`backgroundSchedule`).
// - A long overnight run (`BGProcessingTask`, minutes, while on power and
//   online): the heavy work.
// - Time to finish what the person just started, when they leave the app
//   (`backgroundBusy`): a plain background task on every iOS, and from iOS 26
//   a continued processing task, which iOS shows as a progress card. iOS
//   takes that request only while the app is in front, so Rust says what is
//   running while it is, and the request is made as the app resigns.
//
// Everything that happens is told to Rust through the channel of
// `watchBackground`, as `{kind: "pass", id, seconds}` (time was given: answer
// with `backgroundDone`), `{kind: "expired", id}` (iOS wants it back now),
// `{kind: "foreground"}` and `{kind: "background"}`. A task that launches
// before Rust is listening waits in a queue.
//
// The identifiers must be in `BGTaskSchedulerPermittedIdentifiers`, and the
// two launch handlers registered before the app has finished launching:
// `BackgroundWork.register()` is called from the plugin's `init`.

import BackgroundTasks
import Foundation
import Tauri
import UIKit

// ---- arguments and messages --------------------------------------------------

struct BackgroundWatchArgs: Decodable {
  /// A Rust `Channel`: every message below is sent through it.
  let handler: Channel
}

struct BackgroundDoneArgs: Decodable {
  let id: String
  let ok: Bool
}

/// `jatayu_phone::Wake`.
struct BackgroundScheduleArgs: Decodable {
  /// Seconds since 1970; missing means "when it suits iOS".
  let at: Int64?
  let overnight: Bool
}

struct BackgroundBusyArgs: Decodable {
  /// What is being worked on; missing or null says the work is over.
  let label: String?
}

/// `jatayu_phone::BackgroundEvent`, as the channel carries it.
struct BackgroundOut: Encodable {
  let kind: String
  var id: String?
  var seconds: Int?
}

// ---- the work ----------------------------------------------------------------

final class BackgroundWork {
  static let shared = BackgroundWork()

  static let refreshId = "app.jatayu.Jatayu.refresh"
  static let overnightId = "app.jatayu.Jatayu.overnight"
  static let keepGoingPrefix = "app.jatayu.Jatayu.keepgoing."

  /// How long iOS gives each kind, as far as the shared code is told.
  static let refreshSeconds = 25
  static let overnightSeconds = 300

  /// Registering twice is a crash, so it is done through this and nothing
  /// else. The `Bool`s are what `register` answered.
  private static let registered: (refresh: Bool, overnight: Bool) = {
    let work = BackgroundWork.shared
    let refresh = BGTaskScheduler.shared.register(
      forTaskWithIdentifier: refreshId, using: nil
    ) { task in
      work.launched(task, seconds: refreshSeconds, refresh: true)
    }
    let overnight = BGTaskScheduler.shared.register(
      forTaskWithIdentifier: overnightId, using: nil
    ) { task in
      work.launched(task, seconds: overnightSeconds, refresh: false)
    }
    if !refresh { NSLog("Jatayu: the refresh task could not be registered") }
    if !overnight { NSLog("Jatayu: the overnight task could not be registered") }
    work.observeApp()
    return (refresh, overnight)
  }()

  /// Register the launch handlers (once) and start hearing the app move.
  static func register() {
    _ = registered
  }

  private enum Running {
    case bg(BGTask)
    case assertion(UIBackgroundTaskIdentifier)
  }

  private let lock = NSLock()
  private var channel: Channel?
  /// Told before Rust was listening: handed over when it is.
  private var queued: [BackgroundOut] = []
  /// The tasks iOS has launched (or background assertions started for
  /// HealthKit deliveries) and not yet been told are done, by id.
  private var tasks: [String: Running] = [:]
  /// HealthKit observer completions waiting for the running pass to end.
  private var waitingCompletions: [() -> Void] = []

  // Main thread only, from here to the end of the list.
  /// What is running that would need to keep going were the app to leave
  /// the front now, as Rust last said; nil when nothing is.
  private var pending: String?
  private var busyTask: UIBackgroundTaskIdentifier = .invalid
  private var keepGoingCount = 0
  /// The identifier of the continued task asked for, while one is wanted.
  private var keepGoingId: String?
  /// The continued task iOS has launched, as a `BGContinuedProcessingTask`.
  private var keepGoingTask: BGTask?

  // ---- the channel -----------------------------------------------------------------

  func watch(_ channel: Channel) {
    lock.lock()
    self.channel = channel
    let waiting = queued
    queued = []
    lock.unlock()
    for message in waiting {
      _ = try? channel.send(message)
    }
  }

  /// Send now, or -- for what Rust must hear whenever it starts listening --
  /// keep until it does.
  private func send(_ message: BackgroundOut, keep: Bool) {
    lock.lock()
    let channel = self.channel
    if channel == nil && keep { queued.append(message) }
    lock.unlock()
    _ = try? channel?.send(message)
  }

  private func observeApp() {
    let center = NotificationCenter.default
    center.addObserver(
      forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main
    ) { [weak self] _ in
      // Nothing needs keeping going while the person is looking.
      self?.hold(label: nil)
      self?.send(BackgroundOut(kind: "foreground"), keep: false)
    }
    // The last moment the app still counts as in front, which is when iOS
    // takes a continued processing request: what is running is asked for
    // here, from what Rust said while in front (`pending`), not after a
    // round trip to Rust once the app is already behind. A glance at the
    // Control Center resigns too; coming back lets it go again.
    center.addObserver(
      forName: UIApplication.willResignActiveNotification, object: nil, queue: .main
    ) { [weak self] _ in
      guard let self, let label = self.pending else { return }
      self.hold(label: label)
    }
    center.addObserver(
      forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: nil
    ) { [weak self] _ in
      self?.send(BackgroundOut(kind: "background"), keep: false)
    }
  }

  // ---- a launched task ------------------------------------------------------------------

  private func launched(_ task: BGTask, seconds: Int, refresh: Bool) {
    // The next refresh is asked for first, so that one is on the way even if
    // this run never gets to say when. Rust's own `backgroundSchedule`
    // replaces it with the right time.
    if refresh { Self.submitRefresh(at: Date().addingTimeInterval(30 * 60)) }
    let id = UUID().uuidString
    lock.lock()
    tasks[id] = .bg(task)
    lock.unlock()
    task.expirationHandler = { [weak self] in
      self?.send(BackgroundOut(kind: "expired", id: id), keep: true)
      self?.complete(id, ok: false)
    }
    send(BackgroundOut(kind: "pass", id: id, seconds: seconds), keep: true)
    // Rust should answer long before; if it never does, the task is not left
    // open for iOS to count against the app.
    DispatchQueue.global().asyncAfter(deadline: .now() + .seconds(seconds + 5)) { [weak self] in
      self?.complete(id, ok: false)
    }
  }

  /// A HealthKit observer saw new data while the app is behind: start a
  /// short background assertion and the same pass flow. When the app has a
  /// pass already running, hold the HealthKit completion until it ends.
  func requestHealthPass(completion: @escaping () -> Void) {
    DispatchQueue.main.async {
      guard UIApplication.shared.applicationState == .background,
        HealthBackground.isEnabled
      else {
        completion()
        return
      }
      self.lock.lock()
      let busy = !self.tasks.isEmpty
      if busy { self.waitingCompletions.append(completion) }
      self.lock.unlock()
      if busy { return }

      let remaining = UIApplication.shared.backgroundTimeRemaining
      // Never convert a huge/infinite value to Int (it traps); and only run
      // a short pass even if iOS reports more.
      let usable = remaining.isFinite ? min(max(remaining - 2, 5), 25) : 20
      let seconds = Int(usable)
      let id = UUID().uuidString
      let assertion = UIApplication.shared.beginBackgroundTask(withName: "jatayu.health") {
        [weak self] in
        self?.send(BackgroundOut(kind: "expired", id: id), keep: true)
        self?.complete(id, ok: false)
      }
      guard assertion != .invalid else {
        completion()
        return
      }
      self.lock.lock()
      self.tasks[id] = .assertion(assertion)
      self.waitingCompletions.append(completion)
      self.lock.unlock()
      self.send(BackgroundOut(kind: "pass", id: id, seconds: seconds), keep: true)
      DispatchQueue.global().asyncAfter(deadline: .now() + .seconds(seconds + 5)) { [weak self] in
        self?.complete(id, ok: false)
      }
    }
  }

  /// Tell iOS the task is done, once; a second call finds nothing to do.
  func complete(_ id: String, ok: Bool) {
    lock.lock()
    let task = tasks.removeValue(forKey: id)
    let empty = tasks.isEmpty
    let waiting = empty ? waitingCompletions : []
    if empty { waitingCompletions = [] }
    lock.unlock()
    switch task {
    case .bg(let bg):
      bg.setTaskCompleted(success: ok)
    case .assertion(let assertion):
      let end = { UIApplication.shared.endBackgroundTask(assertion) }
      if Thread.isMainThread { end() } else { DispatchQueue.main.async(execute: end) }
    case nil:
      break
    }
    if !waiting.isEmpty {
      let deliver = { for completion in waiting { completion() } }
      if Thread.isMainThread { deliver() } else { DispatchQueue.main.async(execute: deliver) }
    }
  }

  // ---- asking for time -----------------------------------------------------------------------

  private static func submitRefresh(at date: Date) {
    let request = BGAppRefreshTaskRequest(identifier: refreshId)
    request.earliestBeginDate = date
    do {
      try BGTaskScheduler.shared.submit(request)
    } catch {
      // The simulator refuses, and so does a phone with Background App
      // Refresh off. Not a failure of the app.
      NSLog("Jatayu: a refresh could not be asked for: \(error.localizedDescription)")
    }
  }

  func schedule(at: Int64?, overnight: Bool) {
    BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: Self.refreshId)
    let soonest = Date().addingTimeInterval(60)
    let date: Date
    if let at {
      date = max(Date(timeIntervalSince1970: TimeInterval(at)), soonest)
    } else {
      date = Date().addingTimeInterval(30 * 60)
    }
    Self.submitRefresh(at: date)
    BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: Self.overnightId)
    if overnight {
      let request = BGProcessingTaskRequest(identifier: Self.overnightId)
      request.requiresExternalPower = true
      request.requiresNetworkConnectivity = true
      do {
        try BGTaskScheduler.shared.submit(request)
      } catch {
        NSLog("Jatayu: an overnight run could not be asked for: \(error.localizedDescription)")
      }
    }
  }

  /// Stop asking iOS for refresh/overnight passes.
  func cancel() {
    BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: Self.refreshId)
    BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: Self.overnightId)
  }

  // ---- a job begun in front --------------------------------------------------------------------

  /// What is running (`label`), or that nothing is. In front, it is only
  /// remembered, for the moment the app resigns; behind, time is asked for
  /// at once or given back. Main thread only.
  func busy(label: String?) {
    pending = label
    if UIApplication.shared.applicationState != .active { hold(label: label) }
  }

  /// With a label, ask iOS for time to finish what the person began; without
  /// one, give it back. Main thread only.
  private func hold(label: String?) {
    // Whatever was held before is let go first: a new label replaces it.
    if busyTask != .invalid {
      UIApplication.shared.endBackgroundTask(busyTask)
      busyTask = .invalid
    }
    guard let label else {
      endKeepGoing()
      return
    }
    busyTask = UIApplication.shared.beginBackgroundTask(withName: "jatayu.busy") { [weak self] in
      guard let self, self.busyTask != .invalid else { return }
      UIApplication.shared.endBackgroundTask(self.busyTask)
      self.busyTask = .invalid
    }
    beginKeepGoing(label: label)
  }

  #if compiler(>=6.2)
    private func beginKeepGoing(label: String) {
      guard #available(iOS 26.0, *) else { return }
      if keepGoingId != nil {
        // One is already asked for, or running: say what it is for now.
        (keepGoingTask as? BGContinuedProcessingTask)?.updateTitle("Jatayu", subtitle: label)
        return
      }
      keepGoingCount += 1
      let id = Self.keepGoingPrefix + String(keepGoingCount)
      keepGoingId = id
      let registered = BGTaskScheduler.shared.register(forTaskWithIdentifier: id, using: nil) {
        [weak self] task in
        guard let self, let task = task as? BGContinuedProcessingTask else { return }
        DispatchQueue.main.async {
          guard self.keepGoingId == id else {
            // The job ended before iOS got to it.
            task.setTaskCompleted(success: true)
            return
          }
          self.keepGoingTask = task
          task.progress.totalUnitCount = 100
          task.progress.completedUnitCount = 0
          task.expirationHandler = { [weak self] in
            DispatchQueue.main.async {
              task.setTaskCompleted(success: false)
              if self?.keepGoingId == id {
                self?.keepGoingId = nil
                self?.keepGoingTask = nil
              }
            }
          }
        }
      }
      guard registered else {
        NSLog("Jatayu: the continued task could not be registered")
        keepGoingId = nil
        return
      }
      let request = BGContinuedProcessingTaskRequest(
        identifier: id, title: "Jatayu", subtitle: label)
      request.strategy = .queue
      do {
        try BGTaskScheduler.shared.submit(request)
      } catch {
        NSLog("Jatayu: continued processing could not be asked for: \(error.localizedDescription)")
        keepGoingId = nil
      }
    }

    private func endKeepGoing() {
      guard #available(iOS 26.0, *) else { return }
      if let task = keepGoingTask as? BGContinuedProcessingTask {
        task.setTaskCompleted(success: true)
      } else if let id = keepGoingId {
        BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: id)
      }
      keepGoingTask = nil
      keepGoingId = nil
    }
  #else
    private func beginKeepGoing(label: String) {}
    private func endKeepGoing() {}
  #endif
}

// ---- the commands ----------------------------------------------------------------------------

extension PhonePlugin {
  @objc public func watchBackground(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(BackgroundWatchArgs.self)
    BackgroundWork.shared.watch(args.handler)
    invoke.resolve(Self.emptyAnswer)
  }

  @objc public func backgroundDone(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(BackgroundDoneArgs.self)
    BackgroundWork.shared.complete(args.id, ok: args.ok)
    invoke.resolve(Self.emptyAnswer)
  }

  @objc public func backgroundSchedule(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(BackgroundScheduleArgs.self)
    BackgroundWork.shared.schedule(at: args.at, overnight: args.overnight)
    invoke.resolve(Self.emptyAnswer)
  }

  @objc public func backgroundBusy(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(BackgroundBusyArgs.self)
    DispatchQueue.main.async {
      BackgroundWork.shared.busy(label: args.label)
      invoke.resolve(Self.emptyAnswer)
    }
  }

  @objc public func backgroundCancel(_ invoke: Invoke) throws {
    BackgroundWork.shared.cancel()
    invoke.resolve(Self.emptyAnswer)
  }

  @objc public func appForeground(_ invoke: Invoke) throws {
    DispatchQueue.main.async {
      let foreground = UIApplication.shared.applicationState == .active
      invoke.resolve([
        "foreground": foreground,
        "protectedDataAvailable": UIApplication.shared.isProtectedDataAvailable,
      ])
    }
  }
}
