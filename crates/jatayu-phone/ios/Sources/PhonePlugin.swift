// The phone's own half of Jatayu, on an iPhone: the commands the app shell
// calls from Rust (`jatayu_phone::Phone`, crates/jatayu-phone/src/lib.rs),
// answered in the JSON shapes defined there. docs/plans/phone.md is the
// contract in prose.
//
// Eleven things only the iPhone can do:
//
// - App usage, from Screen Time's activity data -- iOS 26.4's
//   `DeviceActivityData.activityData(filteredBy:using:)`, for a person who
//   allowed Screen Time "with data access" (UsageReader.swift).
// - The focus guard, handed to Screen Time itself: FamilyControls for the
//   authorisation and Apple's app picker, DeviceActivity for the schedules,
//   ManagedSettings (from the monitor extension) for the shields
//   (GuardPlanner.swift, GuardShared.swift).
// - Health data, read from HealthKit with one anchored query per type
//   (HealthReader.swift).
// - The calendars already on the phone, read through EventKit
//   (Calendars.swift: `calendars`, `calendarsAllow`, `calendarEvents`).
// - The people in the phone's contacts, read through CNContactStore
//   (Contacts.swift: `contacts`, `contactsAllow`, `contactsRead`).
// - The app lock: who is holding the phone (Face ID, Touch ID or the
//   passcode, through LocalAuthentication), how long the app was away, and
//   a plain cover over the app switcher's picture (AppLock.swift).
// - The sign-in sheet: a provider's page in ASWebAuthenticationSession, which
//   keeps the app running while the person signs in (AuthSession.swift).
// - Notifications: showing them in front or behind, hearing a tap, and
//   registering with Apple for pushes (Notifications.swift).
// - The conversation shown live: a Live Activity in the Dynamic Island and
//   on the Lock Screen, state only and never a word, with Mute and End
//   buttons from iOS 17 (LiveVoice.swift, drawn by the JatayuLive widget
//   extension; the commands are at the end of this file).
// - A session done step by step: a Live Activity with the current step and
//   buttons that work with the app asleep, and an alarm at the end of a rest
//   (SittingActivity.swift, drawn by JatayuLive).
// - Workouts written to Apple Health: recorded as they go on from iOS 26, and
//   saved when they end before that (WorkoutRecorder.swift).
//
// The commands, by the name Rust calls them: `status`, `request`,
// `usageSince`, `setGuard`, `pickApps`, `healthRead`, `healthCommit`,
// `healthReset`, `setBadge`, the notification and app lock commands in their
// own files, and `liveVoice` (`{live: {phase, muted, sinceMs} | null}`, null
// takes the activity down; `unsupported` below iOS 16.2 or with Live
// Activities off) and `watchLive` (`{handler: Channel}`; each button pressed
// is sent as `{"action": "mute" | "end"}`).
//
// A session's are `showSitting` (`{cards}`, a `SittingCards`; `unsupported`
// as `liveVoice`, the alarm set all the same), `hideSitting`,
// `sittingPresses` (`{presses: [...]}`, the buttons pressed and not yet
// taken), `sittingPressesDone` (`{ops}`) and `watchSitting`
// (`{handler: Channel}`; `{}` is sent when a press is queued).
//
// A workout's are `workoutStatus` (`{access, live}`: whether the person lets
// workouts be saved, and the key of the one being recorded), `workoutFollow`
// (`{key, activity, name, startMs, pausedAtMs}`: be recording this one) and
// `workoutEnd` (`{key, activity, name, startMs, endMs, keep, missed}`: have it
// in Apple Health, or not; `locked` while the phone is), which answer
// `{state}`, and `workoutAsk`, which asks whether they may be saved and answers
// as `workoutStatus` does.
//
// The phone's own vault adds four more, each in a file of its own: pages
// drawn and printed under the same locks headless Chrome has -- no page
// scripts, no network -- (Pages.swift: `drawPage`, `printPage`), a site that
// refuses a plain request opened out of sight and read, through the app's own
// proxy (Reader.swift: `readPage`, iOS 17), the key to
// the vault in this phone's own keychain (VaultKey.swift: `vaultKeyStore`,
// `vaultKeyRecall`, `vaultKeyForget`), and time while the app is not in
// front (Background.swift: `watchBackground`, `backgroundDone`,
// `backgroundSchedule`, `backgroundBusy`, `appForeground`). The folder
// commands (`folderPick`, `folderPut`, `folderGet`, `folderList`,
// `folderDelete`) are Android's: here they answer `unsupported`.
//
// The phone's own audio player (AudioPlayer.swift; the shapes are
// `jatayu-phone/src/player.rs`'s): `watchPlayer`, `playerLoad`,
// `playerArtwork`, `playerPlay`, `playerPause`, `playerSeek`, `playerSpeed`,
// `playerVolume`, `playerHasNext`, `playerSkipLengths`, `playerHold`,
// `playerUnload` and `playerBytes`.
//
// Nothing here talks to the computer: the shell does, over its own
// connection, and asks this plugin only to read and to apply.
//
// Tauri calls each command on its own serial dispatch queue ("ipc"), shared
// with every other plugin; a command that waits on anything (the person, a
// query, the main thread) answers from a task of its own and returns at
// once, so that queue is never held.

import ActivityKit
import AVFoundation
import DeviceActivity
import FamilyControls
import Foundation
import HealthKit
import LocalAuthentication
import Network
import Tauri
import UIKit
import UserNotifications
import WebKit

// ---- arguments ---------------------------------------------------------------

struct RequestArgs: Decodable {
  /// A `jatayu_phone::Permission`, camelCase.
  let kind: String
}

struct UsageArgs: Decodable {
  let sinceMs: Int64
  /// Where Android reads from to see a run still open at its last read
  /// whole. Read and not used: an iPhone reads only hours that are over, so
  /// it never leaves a run open (UsageReader.swift).
  let fromMs: Int64?
}

/// `jatayu_phone::GuardConfig`. Each limit is a `SiteLimit` passed through
/// untouched; one that does not read as a limit at all (no id) is skipped
/// rather than failing the whole hand-over.
struct GuardArgs: Decodable {
  let enabled: Bool
  let limits: [GuardLimit]

  enum CodingKeys: String, CodingKey {
    case enabled, limits
  }

  /// Decodes anything, so that a bad element can be stepped over.
  private struct Skip: Decodable {
    init(from decoder: Decoder) throws {}
  }

  init(from decoder: Decoder) throws {
    let c = try decoder.container(keyedBy: CodingKeys.self)
    enabled = try c.decodeIfPresent(Bool.self, forKey: .enabled) ?? false
    var limits: [GuardLimit] = []
    if c.contains(.limits), try !c.decodeNil(forKey: .limits) {
      var list = try c.nestedUnkeyedContainer(forKey: .limits)
      while !list.isAtEnd {
        if let limit = try? list.decode(GuardLimit.self) {
          limits.append(limit)
        } else {
          // A failed decode leaves the container where it was.
          _ = try list.decode(Skip.self)
        }
      }
    }
    self.limits = limits
  }
}

struct PickArgs: Decodable {
  let limitId: String
  let name: String

  enum CodingKeys: String, CodingKey {
    case limitId, name
  }

  init(from decoder: Decoder) throws {
    let c = try decoder.container(keyedBy: CodingKeys.self)
    limitId = try c.decode(String.self, forKey: .limitId)
    name = try c.decodeIfPresent(String.self, forKey: .name) ?? ""
  }
}

struct BadgeArgs: Decodable {
  let count: Int
}

struct HealthReadArgs: Decodable {
  let limit: Int?
  let includeRoutes: Bool?
}

struct HealthEnabledArgs: Decodable {
  let enabled: Bool
}

struct HealthKindArgs: Decodable {
  let kind: String
}

struct CommitArgs: Decodable {
  let cursor: String
}

/// `jatayu_phone::LiveVoice` inside `{live: ...}`; `live` is null (or
/// missing) to take the activity down.
struct LiveArgs: Decodable {
  struct State: Decodable {
    let phase: String
    let muted: Bool
    let sinceMs: Int64
  }
  let live: State?
}

struct CallWatchArgs: Decodable {
  /// A Rust `Channel`: every answer or end of a call is sent through it.
  let handler: Channel
}

struct CallEndArgs: Decodable {
  let call: String
}

struct LiveWatchArgs: Decodable {
  /// A Rust `Channel`: every button pressed is sent through it.
  let handler: Channel
}

struct ShowSittingArgs: Decodable {
  let cards: SittingCards
}

struct SittingPressesDoneArgs: Decodable {
  let ops: [String]
}

struct SittingWatchArgs: Decodable {
  /// A Rust `Channel`: told whenever a press is queued.
  let handler: Channel
}

struct SittingPressesOut: Encodable {
  let presses: [SittingPress]
}

/// `jatayu_phone::FollowWorkout`.
struct WorkoutFollowArgs: Decodable {
  let key: String
  /// `HKWorkoutActivityType`'s number.
  let activity: UInt
  let name: String
  let startMs: Int64
  let pausedAtMs: Int64?
}

/// `jatayu_phone::EndWorkout`.
struct WorkoutEndArgs: Decodable {
  let key: String
  let activity: UInt
  let name: String
  let startMs: Int64
  let endMs: Int64
  let keep: Bool
  /// Found in the vault afterwards, not followed as it was done.
  let missed: Bool?
}

struct PlayerWatchArgs: Decodable {
  /// A Rust `Channel`: everything the player says is sent through it.
  let handler: Channel
}

/// `jatayu_phone::PlayerLoad`.
struct PlayerLoadArgs: Decodable {
  let key: String
  let file: String
  let title: String
  let source: String
  let durationMs: Int64?
  let startMs: Int64
  let play: Bool
  let speed: Double
  let volume: Double
  /// These two change with the setting (`playerSkipLengths`).
  var skipBackMs: Int64
  var skipForwardMs: Int64
  let hasNext: Bool
}

struct PlayerArtworkArgs: Decodable {
  let key: String
  let data: String
}

struct PlayerSeekArgs: Decodable {
  let ms: Int64
}

struct PlayerSpeedArgs: Decodable {
  let speed: Double
}

struct PlayerVolumeArgs: Decodable {
  let volume: Double
}

struct PlayerHasNextArgs: Decodable {
  let hasNext: Bool
}

struct PlayerSkipLengthsArgs: Decodable {
  let backMs: Int64
  let forwardMs: Int64
}

struct PlayerUnloadArgs: Decodable {
  let keepSession: Bool
}

struct PlayerHoldArgs: Decodable {
  let held: Bool
}

/// `jatayu_phone::PlayerBytes`.
struct PlayerBytesArgs: Decodable {
  let request: UInt64
  let total: Int64
  let mime: String
  let data: String
  let error: String?
}

/// `jatayu_phone::KeyboardConfig` inside `{config: ...}`: where the keyboard
/// connects, how the computer's certificate is pinned, and its own token.
struct KeyboardStoreArgs: Decodable {
  struct Config: Decodable {
    let host: String
    let fingerprint: String
    let name: String
    let user: String
    let token: String
    let deviceId: String
    let connectionId: String?
  }
  let config: Config
}

/// `jatayu_phone::KeyboardState`.
struct KeyboardStateOut: Encodable {
  let connectionId: String
  let enabled: Bool
  let microphone: String
}

/// What goes through that channel: `{"action": "mute"}` or `{"action": "end"}`.
struct LivePressOut: Encodable {
  let action: String
}

// ---- answers -----------------------------------------------------------------

/// `jatayu_phone::NativeStatus`. Every field Rust requires is always
/// written; `note` and `healthNote` are left out when there is nothing to
/// say.
struct NativeStatusOut: Encodable {
  var platform = "ios"
  var usageAvailable = false
  var usagePermitted = false
  var guardAvailable = false
  var guardMissing: [String] = []
  var guardRunning = false
  var guardLimits = 0
  var picked: [String: String] = [:]
  var healthAvailable = false
  var healthPermitted = false
  var healthMedicationsAvailable = false
  var healthMedicationsPermitted = false
  /// What is wrong with app usage, the guard or Screen Time.
  var note: String?
  /// What is wrong with Health alone, shown with Health's settings rather
  /// than Screen time's.
  var healthNote: String?
}

/// `jatayu_phone::WorkoutStatus`.
struct WorkoutStatusOut: Encodable {
  /// `ask`, `allowed`, `denied` or `unavailable`.
  let access: String
  var live: String?
}

// ---- the plugin --------------------------------------------------------------

class PhonePlugin: Plugin {
  /// One store for the life of the app, as HealthKit asks.
  let healthStore = HKHealthStore()

  /// The app lock's prompt, cover and clock (AppLock.swift); its commands
  /// are in an extension there. Its `init` is `nonisolated`, as a stored
  /// property here is not on the main actor.
  let appLock = AppLock()

  /// The OAuth sign-in sheet (AuthSession.swift); its commands are in an
  /// extension there.
  let authSessions = AuthSessions()

  /// Workouts written to Apple Health (WorkoutRecorder.swift), with the store
  /// above.
  let workouts: WorkoutRecorder

  /// Where the guard's plan is read, changed and handed to DeviceActivity,
  /// one change at a time: `setGuard` from a sync and `pickApps` from the
  /// person may overlap, and each reads the plan the other writes.
  let guardQueue = DispatchQueue(label: "app.jatayu.phone.guard")

  /// Screen Time's authorisation given its moment to load, once a run (see
  /// `screenTimeStatus`); every caller in the meantime waits on the same
  /// task. Main actor only.
  var screenTimeSettling: Task<Void, Never>?

  /// Hear taps on notifications from the moment the app starts: one that
  /// launched it is held by iOS only until a delegate exists. The background
  /// tasks' launch handlers are registered here too, for the same reason:
  /// iOS wants them before the app has finished launching, and this is the
  /// first code of the plugin to run.
  override init() {
    workouts = WorkoutRecorder(store: healthStore)
    super.init()
    Notifications.shared.install()
    Calls.shared.start()
    BackgroundWork.register()
    HealthBackground.shared.start(healthStore: healthStore)
  }

  override func load(webview: WKWebView) {
    Notifications.shared.install()
    Calls.shared.start()
    endLeftoverLiveActivities()
  }

  static let usageUnavailable = "Reading app usage needs iOS 26.4 and Screen Time access with data"
  static let usageNotAllowed =
    "Screen Time has not let Jatayu read app usage: allow it, with access to the data, when Jatayu asks"
  static let noExtension = "Run xcodegen generate in gen/apple: this build has no Screen Time extension."

  // ---- status and permissions ---------------------------------------------

  @objc public func status(_ invoke: Invoke) throws {
    Task {
      let status = await self.currentStatus()
      invoke.resolve(status)
    }
  }

  /// Ask for a permission, and answer with the status once the person has
  /// answered. A refusal is not a failure: the status says what is allowed,
  /// and its note (Health's own note, for Health) why, when the system said.
  @objc public func request(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(RequestArgs.self)
    switch args.kind {
    case "familyControls":
      guard Self.screenTimeInBuild else {
        invoke.reject("This build of Jatayu has no Screen Time", code: "unsupported")
        return
      }
      Task { @MainActor in
        let note = await self.requestScreenTime()
        let status = await self.currentStatus(extra: note)
        invoke.resolve(status)
      }
    case "health":
      guard HKHealthStore.isHealthDataAvailable() else {
        invoke.reject("Health data is not available on this device", code: "unsupported")
        return
      }
      Task {
        var note: String?
        do {
          try await self.healthStore.requestAuthorization(toShare: [], read: HealthTypes.readSet)
          HealthAsked.remember()
          // Routes are a new kind readSet asks for: re-read them from the
          // route window because an old anchor may have skipped them.
          HealthCursor.clearRouteAnchor()
          HealthCursor.clearProfile()
        } catch {
          note = "Health could not ask for access: \(error.localizedDescription)."
        }
        let status = await self.currentStatus(healthExtra: note)
        invoke.resolve(status)
      }
    case "healthMedications":
      #if compiler(>=6.2)
        if #available(iOS 26.0, *) {
          Task {
            var note: String?
            do {
              try await self.healthStore.requestPerObjectReadAuthorization(
                for: HKObjectType.userAnnotatedMedicationType(), predicate: nil)
              HealthMedicationsAsked.remember()
              HealthCursor.clearAnchor(HKObjectType.medicationDoseEventType().identifier)
            } catch {
              note = "Health could not ask for medications: \(error.localizedDescription)."
            }
            let status = await self.currentStatus(healthExtra: note)
            invoke.resolve(status)
          }
        } else {
          invoke.reject("Apple Health medications need iOS 26", code: "unsupported")
        }
      #else
        invoke.reject("Apple Health medications need iOS 26", code: "unsupported")
      #endif
    default:
      invoke.reject("An iPhone has no \(args.kind) permission to ask for", code: "unsupported")
    }
  }

  /// FamilyControls' authorisation for the person holding the phone, which
  /// both the guard and usage need. Answers a sentence when the system
  /// refused for a reason worth saying; nil when it was allowed, or the
  /// person cancelled.
  @MainActor
  func requestScreenTime() async -> String? {
    do {
      try await AuthorizationCenter.shared.requestAuthorization(for: .individual)
      return nil
    } catch let error as FamilyControlsError {
      switch error {
      case .authorizationCanceled:
        return nil
      default:
        return "Screen Time did not allow it: \(error.localizedDescription)."
      }
    } catch {
      return "Screen Time did not allow it: \(error.localizedDescription)."
    }
  }

  /// Screen Time's authorisation as it stands. Just after the app starts,
  /// FamilyControls has been seen to say `.notDetermined` for a moment
  /// before it has loaded what the person allowed; the first time it is
  /// asked in a run, a "not determined" is given up to a second to change.
  @MainActor
  func screenTimeStatus() async -> AuthorizationStatus {
    if screenTimeSettling == nil {
      screenTimeSettling = Task { @MainActor in
        var tries = 0
        while AuthorizationCenter.shared.authorizationStatus == .notDetermined && tries < 10 {
          try? await Task.sleep(nanoseconds: 100_000_000)
          tries += 1
        }
      }
    }
    if let settling = screenTimeSettling {
      await settling.value
    }
    return AuthorizationCenter.shared.authorizationStatus
  }

  /// Allowed, with or without access to the data (iOS 26.4's
  /// `.approvedWithDataAccess` is an approval too, and code that checks
  /// only `.approved` takes it for a refusal).
  static func isAuthorised(_ status: AuthorizationStatus) -> Bool {
    if status == .approved { return true }
    #if compiler(>=6.3)
      if #available(iOS 26.4, *), status == .approvedWithDataAccess { return true }
    #endif
    return false
  }

  /// The monitor extension is in this build. Without it Screen Time has
  /// nothing to run when a limit's time is up, so the guard is not
  /// offered: it is added to the Xcode project by `xcodegen generate`.
  static var monitorEmbedded: Bool {
    guard let plugins = Bundle.main.builtInPlugInsURL else { return false }
    return FileManager.default.fileExists(
      atPath: plugins.appendingPathComponent("JatayuMonitor.appex").path)
  }

  /// Screen Time is in this build. Its entitlements (family controls, the
  /// App Group) and its extensions are added and left out together -- they
  /// are out until Apple grants Family Controls (Distribution), see
  /// gen/apple/project.yml -- and only the extensions can be seen from here.
  /// Without it, app usage and the guard are not offered, and Screen Time is
  /// never asked: it would only refuse.
  static var screenTimeInBuild: Bool { monitorEmbedded }

  /// What the phone can do and has been allowed to, now. `extra` leads the
  /// note, and `healthExtra` Health's: what the request just made came to.
  @MainActor
  func currentStatus(extra: String? = nil, healthExtra: String? = nil) async -> NativeStatusOut {
    var out = NativeStatusOut()
    var notes: [String] = []
    if let extra { notes.append(extra) }

    if Self.screenTimeInBuild {
      await screenTimePart(of: &out, notes: &notes)
    }

    var healthNotes: [String] = []
    if let healthExtra { healthNotes.append(healthExtra) }
    out.healthAvailable = HKHealthStore.isHealthDataAvailable()
    if out.healthAvailable {
      let access = await healthAccess()
      out.healthPermitted = access.permitted
      if let more = access.note { healthNotes.append(more) }
      #if compiler(>=6.2)
        if #available(iOS 26.0, *) {
          out.healthMedicationsAvailable = true
          out.healthMedicationsPermitted = HealthMedicationsAsked.known
        }
      #endif
    }

    let note = notes.filter { !$0.isEmpty }.joined(separator: " ")
    out.note = note.isEmpty ? nil : note
    let healthNote = healthNotes.joined(separator: " ")
    out.healthNote = healthNote.isEmpty ? nil : healthNote
    return out
  }

  /// App usage and the guard, into `out`, and what is wrong with them, into
  /// `notes`: from Screen Time's authorisation and the guard's plan.
  @MainActor
  func screenTimePart(of out: inout NativeStatusOut, notes: inout [String]) async {
    let screenTime = await screenTimeStatus()
    let authorised = Self.isAuthorised(screenTime)

    #if compiler(>=6.3)
      if #available(iOS 26.4, *) {
        out.usageAvailable = true
        out.usagePermitted = screenTime == .approvedWithDataAccess
        if authorised && !out.usagePermitted {
          notes.append(
            "Screen Time was allowed without access to its data, so app usage cannot be read.")
        }
      }
    #endif

    out.guardAvailable = Self.monitorEmbedded
    if !out.guardAvailable { notes.append(Self.noExtension) }
    if !authorised { out.guardMissing = ["familyControls"] }
    if PhoneGuard.planURL() == nil {
      notes.append(GuardPlanError.noAppGroup.errorDescription ?? "")
    }
    let plan = PhoneGuard.loadPlan() ?? GuardPlan()
    let monitored = DeviceActivityCenter().activities.filter { PhoneGuard.limitId(of: $0) != nil }
    out.guardRunning = plan.enabled && !monitored.isEmpty
    out.guardLimits = plan.enabled ? monitored.count : 0
    out.picked = Self.picked(in: plan)
    if plan.enabled { notes.append(contentsOf: plan.problems) }
  }

  /// For each limit with something chosen on this iPhone, what, in words:
  /// "3 apps, 1 category, 2 websites". The apps' names are Apple's to show,
  /// never the app's to read.
  static func picked(in plan: GuardPlan) -> [String: String] {
    var picked: [String: String] = [:]
    for id in plan.selections.keys {
      guard let selection = plan.selection(for: id) else { continue }
      var parts: [String] = []
      func count(_ n: Int, _ one: String, _ many: String) {
        if n > 0 { parts.append("\(n) \(n == 1 ? one : many)") }
      }
      count(selection.applicationTokens.count, "app", "apps")
      count(selection.categoryTokens.count, "category", "categories")
      count(selection.webDomainTokens.count, "website", "websites")
      picked[id] = parts.joined(separator: ", ")
    }
    return picked
  }

  // ---- app usage -------------------------------------------------------------

  @objc public func usageSince(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(UsageArgs.self)
    #if compiler(>=6.3)
      if #available(iOS 26.4, *) {
        Task {
          let status = await self.screenTimeStatus()
          guard status == .approvedWithDataAccess else {
            invoke.reject(Self.usageNotAllowed)
            return
          }
          do {
            let read = try await self.readUsage(sinceMs: args.sinceMs)
            invoke.resolve(read)
          } catch let error as DeviceActivityData.Error {
            switch error {
            case .unavailable:
              invoke.reject(
                "Screen Time shares app usage with apps only in some regions, and not here",
                code: "unsupported")
            case .unauthorized:
              invoke.reject(Self.usageNotAllowed)
            case .missingData:
              // Nothing recorded for those hours: nothing to send, and the
              // cursor on to the hour still going, as after any read.
              invoke.resolve(UsageReadOut(runs: [], nowMs: Self.millis(Self.hourStart(Date()))))
            @unknown default:
              invoke.reject("App usage could not be read: \(error.localizedDescription)")
            }
          } catch {
            invoke.reject("App usage could not be read: \(error.localizedDescription)")
          }
        }
        return
      }
    #endif
    invoke.reject(Self.usageUnavailable, code: "unsupported")
  }

  // ---- the guard ---------------------------------------------------------------

  /// Hand the guard Screen time's limits, or turn it off. Called on every
  /// sync with the same limits most of the time, so only what changed is
  /// handed to DeviceActivity again (see `GuardPlanner.replan`).
  @objc public func setGuard(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(GuardArgs.self)
    Task { @MainActor in
      let screenTime = await self.screenTimeStatus()
      let authorised = Self.isAuthorised(screenTime)
      let embedded = Self.monitorEmbedded
      await self.onGuardQueue {
        _ = GuardPlanner.replan(
          .limits(enabled: args.enabled, limits: args.limits),
          authorised: authorised, embedded: embedded)
      }
      let status = await self.currentStatus()
      invoke.resolve(status)
    }
  }

  /// Let the person choose, with Apple's picker, what limit `limitId`
  /// covers on this iPhone. Answers the status once the picker is closed,
  /// saved or not.
  @objc public func pickApps(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PickArgs.self)
    Task { @MainActor in
      let before = await self.screenTimeStatus()
      if !Self.isAuthorised(before) {
        let note = await self.requestScreenTime()
        let after = await self.screenTimeStatus()
        guard Self.isAuthorised(after) else {
          let status = await self.currentStatus(
            extra: note ?? "Screen Time access is needed before apps can be chosen.")
          invoke.resolve(status)
          return
        }
      }
      self.presentPicker(limitId: args.limitId, name: args.name, invoke: invoke)
    }
  }

  /// Run `work` on the guard's queue and wait for it.
  func onGuardQueue(_ work: @escaping () -> Void) async {
    await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
      guardQueue.async {
        work()
        continuation.resume()
      }
    }
  }

  // ---- health --------------------------------------------------------------------

  @objc public func healthRead(_ invoke: Invoke) throws {
    guard HKHealthStore.isHealthDataAvailable() else {
      invoke.reject("Health data is not available on this device", code: "unsupported")
      return
    }
    let args = try invoke.parseArgs(HealthReadArgs.self)
    let limit = args.limit ?? PhonePlugin.healthBudget
    let includeRoutes = args.includeRoutes ?? true
    Task {
      do {
        let read = try await self.readHealth(limit: limit, includeRoutes: includeRoutes)
        invoke.resolve(read)
      } catch HealthReadError.locked {
        invoke.reject("The iPhone is locked; Health is read when it is unlocked", code: "locked")
      } catch {
        invoke.reject(error.localizedDescription)
      }
    }
  }

  @objc public func healthCommit(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(CommitArgs.self)
    do {
      try HealthCursor.commit(args.cursor)
      invoke.resolve(Self.emptyAnswer)
    } catch {
      invoke.reject(error.localizedDescription)
    }
  }

  /// Start reading over, and forget that Health was asked: the status
  /// learns that again from HealthKit (`healthAccess`), and a phone that has
  /// new kinds of data to choose from by then is asked about them when
  /// Health is next turned on.
  @objc public func healthReset(_ invoke: Invoke) throws {
    HealthCursor.reset()
    HealthAsked.forget()
    HealthMedicationsAsked.forget()
    invoke.resolve(Self.emptyAnswer)
  }

  @objc public func healthResetKind(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(HealthKindArgs.self)
    HealthCursor.reset(kind: args.kind)
    invoke.resolve(Self.emptyAnswer)
  }

  @objc public func healthBackground(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(HealthEnabledArgs.self)
    HealthBackground.shared.setEnabled(args.enabled, healthStore: healthStore)
    invoke.resolve(Self.emptyAnswer)
  }

  // ---- the icon's badge -----------------------------------------------------------

  /// The number on the app's icon on the Home Screen, 0 for none: what the
  /// desktop puts on its Dock or launcher, counted the same way
  /// (`jatayu-app/src/badge.rs`). iOS shows it only for an app allowed to
  /// badge, which is notification permission's; the person is asked the
  /// first time there is a number to show -- they chose to count something,
  /// in Settings -- and never asked again once they have answered. Asked
  /// for alerts and sounds too, as `Notifications` does: iOS asks once, so a
  /// badge-only answer would leave the app's notifications silenced with
  /// nothing left to ask. A number it may not show is refused,
  /// so the shell tries again later -- the person may allow it in Settings.
  @objc public func setBadge(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(BadgeArgs.self)
    let count = max(0, args.count)
    Task {
      let center = UNUserNotificationCenter.current()
      var allowed = await Self.mayBadge(center)
      if !allowed && count > 0,
        await center.notificationSettings().authorizationStatus == .notDetermined
      {
        _ = try? await center.requestAuthorization(options: Notifications.authorizationOptions)
        allowed = await Self.mayBadge(center)
      }
      guard allowed || count == 0 else {
        invoke.reject("Jatayu may not put a number on its icon", code: "unsupported")
        return
      }
      do {
        try await center.setBadgeCount(count)
        invoke.resolve(Self.emptyAnswer)
      } catch {
        invoke.reject("The icon's number could not be set: \(error.localizedDescription)")
      }
    }
  }

  /// The app may put a number on its icon.
  static func mayBadge(_ center: UNUserNotificationCenter) async -> Bool {
    let settings = await center.notificationSettings()
    switch settings.authorizationStatus {
    case .authorized, .provisional, .ephemeral:
      return settings.badgeSetting == .enabled
    default:
      return false
    }
  }

  /// `{}`, for the commands that answer nothing but that they were done.
  static var emptyAnswer: JsonObject { [:] }

  // ---- the conversation shown live ----------------------------------------------

  /// Show the conversation on the Dynamic Island and the Lock Screen, change
  /// what they show, or -- `live: null` -- take it down. Starts an activity
  /// when there is none, and updates the one there is otherwise: each call
  /// replaces the last. `unsupported` where the phone cannot (iOS before
  /// 16.2, or Live Activities turned off for the app in Settings), which the
  /// shell lives with. ActivityKit's content API is iOS 16.2; 16.1's older
  /// calls are not used, so below 16.2 there is no activity.
  @objc public func liveVoice(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(LiveArgs.self)
    guard #available(iOS 16.2, *) else {
      invoke.reject("Live Activities need iOS 16.2", code: "unsupported")
      return
    }
    if let live = args.live {
      guard ActivityAuthorizationInfo().areActivitiesEnabled else {
        invoke.reject("Live Activities are turned off for Jatayu", code: "unsupported")
        return
      }
      let state = LiveVoiceAttributes.ContentState(
        phase: live.phase, muted: live.muted, sinceMs: live.sinceMs)
      Task {
        let content = ActivityContent(state: state, staleDate: nil)
        if let activity = Activity<LiveVoiceAttributes>.activities.first {
          await activity.update(content)
          invoke.resolve(Self.emptyAnswer)
        } else {
          do {
            _ = try Activity<LiveVoiceAttributes>.request(
              attributes: LiveVoiceAttributes(), content: content, pushType: nil)
            invoke.resolve(Self.emptyAnswer)
          } catch {
            invoke.reject("The conversation could not be shown live: \(error.localizedDescription)")
          }
        }
      }
    } else {
      Task {
        for activity in Activity<LiveVoiceAttributes>.activities {
          await activity.end(nil, dismissalPolicy: .immediate)
        }
        invoke.resolve(Self.emptyAnswer)
      }
    }
  }

  /// Hear the buttons on the activity from now on: each press is sent
  /// through the channel. The intents post on `NotificationCenter`
  /// (LiveVoice.swift) from the app's own process, wherever the person was
  /// when they pressed.
  @objc public func watchLive(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(LiveWatchArgs.self)
    LivePresses.shared.watch(args.handler)
    invoke.resolve(Self.emptyAnswer)
  }

  /// An activity left over from a run that was killed would show a
  /// conversation that is not going on, its timer still counting. The plugin
  /// loads once a run, before any conversation. A session's activity is left
  /// up: the session goes on without the app.
  func endLeftoverLiveActivities() {
    guard #available(iOS 16.2, *) else { return }
    Task {
      for activity in Activity<LiveVoiceAttributes>.activities {
        await activity.end(nil, dismissalPolicy: .immediate)
      }
    }
  }

  // ---- a session done step by step ----------------------------------------------

  /// Show these cards on the Lock Screen and the Dynamic Island, and set the
  /// alarm for the end of a rest. The alarm is set where there can be no
  /// activity too.
  @objc public func showSitting(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(ShowSittingArgs.self)
    SittingStore.show(args.cards, now: Date())
    Notifications.shared.install()
    Task {
      await SittingAlarm.refresh(seen: false)
      guard #available(iOS 16.2, *) else {
        invoke.reject("Live Activities need iOS 16.2", code: "unsupported")
        return
      }
      guard ActivityAuthorizationInfo().areActivitiesEnabled else {
        invoke.reject("Live Activities are turned off for Jatayu", code: "unsupported")
        return
      }
      do {
        try await SittingLive.refresh(start: true)
        invoke.resolve(Self.emptyAnswer)
      } catch {
        invoke.reject("The session could not be shown live: \(error.localizedDescription)")
      }
    }
  }

  @objc public func hideSitting(_ invoke: Invoke) throws {
    SittingStore.clear()
    Task {
      await SittingAlarm.refresh(seen: true)
      if #available(iOS 16.2, *) {
        // With nothing kept this only ends activities, which cannot fail.
        try? await SittingLive.refresh(start: false)
      }
      invoke.resolve(Self.emptyAnswer)
    }
  }

  @objc public func sittingPresses(_ invoke: Invoke) throws {
    invoke.resolve(SittingPressesOut(presses: SittingStore.presses()))
  }

  @objc public func sittingPressesDone(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(SittingPressesDoneArgs.self)
    SittingStore.forget(args.ops)
    invoke.resolve(Self.emptyAnswer)
  }

  @objc public func watchSitting(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(SittingWatchArgs.self)
    SittingWatch.shared.watch(args.handler)
    invoke.resolve(Self.emptyAnswer)
  }

  // ---- workouts into Apple Health ----------------------------------------------

  @objc public func workoutStatus(_ invoke: Invoke) throws {
    Task { @MainActor in
      invoke.resolve(await self.workouts.status())
      self.workouts.inTurn { await self.workouts.tidy() }
    }
  }

  @objc public func workoutAsk(_ invoke: Invoke) throws {
    Task { @MainActor in
      self.workouts.inTurn {
        await self.workouts.ask()
        invoke.resolve(await self.workouts.status())
      }
    }
  }

  @objc public func workoutFollow(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(WorkoutFollowArgs.self)
    Task { @MainActor in
      self.workouts.inTurn {
        let state = await self.workouts.follow(args)
        invoke.resolve(["state": state])
      }
    }
  }

  @objc public func workoutEnd(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(WorkoutEndArgs.self)
    Task { @MainActor in
      self.workouts.inTurn {
        do {
          let state = try await self.workouts.end(args)
          invoke.resolve(["state": state])
        } catch let error as HKError where error.code == .errorDatabaseInaccessible {
          invoke.reject(
            "The iPhone is locked; the workout is saved when it is unlocked", code: "locked")
        } catch let error as HKError where error.code == .errorAuthorizationDenied {
          invoke.resolve(["state": "denied"])
        } catch {
          invoke.reject(
            "The workout could not be saved to Apple Health: \(error.localizedDescription)")
        }
      }
    }
  }

  // ---- calls ------------------------------------------------------------------

  /// The PushKit VoIP token, `{token}`, waiting up to 10 s for Apple to give
  /// one. Answers from a task of its own so the command queue is not held.
  @objc public func registerVoip(_ invoke: Invoke) throws {
    Task {
      if let token = await Calls.shared.token(waiting: 10) {
        invoke.resolve(["token": token])
      } else {
        invoke.reject("Apple has not given this iPhone a VoIP token yet; try again in a moment")
      }
    }
  }

  /// Hear answers and ends of calls from now on: each is sent through the
  /// channel as `{"action": "answer" | "end", "call": id}`; one that came
  /// before anything watched is sent at once.
  @objc public func watchCalls(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(CallWatchArgs.self)
    Calls.shared.watch(args.handler)
    invoke.resolve(Self.emptyAnswer)
  }

  /// The answer or end that came while nothing watched, once; `null` when
  /// there is none.
  @objc public func takeCallAction(_ invoke: Invoke) throws {
    // An optional encodes as JSON `null` when there is nothing.
    let action: CallActionOut? = Calls.shared.takePending()
    invoke.resolve(action)
  }

  /// End the ring or call screen of one call. An unknown call is not an error.
  @objc public func endCall(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(CallEndArgs.self)
    Calls.shared.endCall(args.call)
    invoke.resolve(Self.emptyAnswer)
  }

  // ---- the audio player -------------------------------------------------------

  // The player lives on the main thread. Each command is handed to it and
  // answered there once done, in the order they came.

  @objc public func watchPlayer(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PlayerWatchArgs.self)
    PlayerEvents.shared.watch(args.handler)
    invoke.resolve(Self.emptyAnswer)
  }

  @objc public func playerLoad(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PlayerLoadArgs.self)
    DispatchQueue.main.async {
      AudioPlayer.shared.load(args)
      invoke.resolve(Self.emptyAnswer)
    }
  }

  @objc public func playerArtwork(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PlayerArtworkArgs.self)
    DispatchQueue.main.async {
      AudioPlayer.shared.setArtwork(key: args.key, data: args.data)
      invoke.resolve(Self.emptyAnswer)
    }
  }

  @objc public func playerPlay(_ invoke: Invoke) throws {
    DispatchQueue.main.async {
      AudioPlayer.shared.play()
      invoke.resolve(Self.emptyAnswer)
    }
  }

  @objc public func playerPause(_ invoke: Invoke) throws {
    DispatchQueue.main.async {
      AudioPlayer.shared.pause()
      invoke.resolve(Self.emptyAnswer)
    }
  }

  @objc public func playerSeek(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PlayerSeekArgs.self)
    DispatchQueue.main.async {
      AudioPlayer.shared.seek(to: args.ms)
      invoke.resolve(Self.emptyAnswer)
    }
  }

  @objc public func playerSpeed(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PlayerSpeedArgs.self)
    DispatchQueue.main.async {
      AudioPlayer.shared.setSpeed(args.speed)
      invoke.resolve(Self.emptyAnswer)
    }
  }

  @objc public func playerVolume(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PlayerVolumeArgs.self)
    DispatchQueue.main.async {
      AudioPlayer.shared.setVolume(args.volume)
      invoke.resolve(Self.emptyAnswer)
    }
  }

  @objc public func playerHasNext(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PlayerHasNextArgs.self)
    DispatchQueue.main.async {
      AudioPlayer.shared.setHasNext(args.hasNext)
      invoke.resolve(Self.emptyAnswer)
    }
  }

  @objc public func playerSkipLengths(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PlayerSkipLengthsArgs.self)
    DispatchQueue.main.async {
      AudioPlayer.shared.setSkipLengths(backMs: args.backMs, forwardMs: args.forwardMs)
      invoke.resolve(Self.emptyAnswer)
    }
  }

  @objc public func playerHold(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PlayerHoldArgs.self)
    DispatchQueue.main.async {
      AudioPlayer.shared.hold(args.held)
      invoke.resolve(Self.emptyAnswer)
    }
  }

  @objc public func playerUnload(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PlayerUnloadArgs.self)
    DispatchQueue.main.async {
      AudioPlayer.shared.unload(keepSession: args.keepSession)
      invoke.resolve(Self.emptyAnswer)
    }
  }

  /// A piece of the file the player asked for. It goes to the loader's own
  /// queue and never waits on the main thread.
  @objc public func playerBytes(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PlayerBytesArgs.self)
    PlayerLoader.shared.answer(
      request: args.request, total: args.total, mime: args.mime, data: args.data,
      error: args.error)
    invoke.resolve(Self.emptyAnswer)
  }

  // ---- the custom keyboard ----------------------------------------------------

  /// Save the keyboard's connection and its token in the App Group and its
  /// keychain. The token in this call is the keyboard-only child token,
  /// never the app's own.
  @objc public func keyboardStore(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(KeyboardStoreArgs.self)
    let config = KeyboardShared.Config(
      host: args.config.host, fingerprint: args.config.fingerprint, name: args.config.name,
      user: args.config.user, deviceId: args.config.deviceId,
      connectionId: args.config.connectionId ?? "")
    do {
      try KeyboardShared.save(config, token: args.config.token)
      invoke.resolve(Self.emptyAnswer)
    } catch {
      invoke.reject("The keyboard could not be set up: \(error.localizedDescription)")
    }
  }

  @objc public func keyboardClear(_ invoke: Invoke) throws {
    KeyboardShared.clear()
    invoke.resolve(Self.emptyAnswer)
  }

  @objc public func keyboardConnection(_ invoke: Invoke) throws {
    // A connection whose token is gone is no connection: the app makes
    // another. Behind a locked phone the token cannot be looked at, and is
    // taken to be there.
    let config = KeyboardShared.readToken() == .missing ? nil : KeyboardShared.loadConfig()
    invoke.resolve(KeyboardStateOut(
      connectionId: config?.connectionId ?? "", enabled: Self.keyboardEnabled(),
      microphone: Self.microphonePermission()))
  }

  /// Whether the person has turned the keyboard on. iOS has no call for it;
  /// the keyboards in use are in every app's own defaults, by bundle id.
  private static func keyboardEnabled() -> Bool {
    let ours = (Bundle.main.bundleIdentifier ?? "app.jatayu.Jatayu") + ".JatayuKeyboard"
    let all = UserDefaults.standard.object(forKey: "AppleKeyboards") as? [String] ?? []
    return all.contains { $0.hasPrefix(ours) }
  }

  private static func microphonePermission() -> String {
    switch AVAudioSession.sharedInstance().recordPermission {
    case .granted: return "granted"
    case .denied: return "denied"
    default: return "ask"
    }
  }

  /// The keyboard hears under this app's permission, and an extension cannot
  /// ask for it. Answers once the person has; at once if they did before.
  @objc public func keyboardMicrophone(_ invoke: Invoke) throws {
    AVAudioSession.sharedInstance().requestRecordPermission { _ in
      invoke.resolve(Self.emptyAnswer)
    }
  }

  /// Ask to use the microphone, if the person has not been asked yet, and
  /// say whether the page may record.
  @objc public func askMicrophone(_ invoke: Invoke) throws {
    AVAudioSession.sharedInstance().requestRecordPermission { granted in
      invoke.resolve(["granted": granted])
    }
  }

  /// Whether the network in use is one to spare: mobile data, a hotspot, or
  /// Low Data Mode.
  @objc public func networkMetered(_ invoke: Invoke) throws {
    let monitor = NWPathMonitor()
    let queue = DispatchQueue(label: "app.jatayu.network")
    var answered = false
    monitor.pathUpdateHandler = { path in
      // Told again on every change until it is cancelled; answer once.
      if answered { return }
      answered = true
      monitor.cancel()
      invoke.resolve(["metered": path.isExpensive || path.isConstrained])
    }
    monitor.start(queue: queue)
  }

  /// This app's page in Settings, where the keyboard and Full Access are
  /// enabled.
  @objc public func keyboardOpenSettings(_ invoke: Invoke) throws {
    try openAppSettings(invoke)
  }

  /// This app's page in Settings, where a permission that was refused is
  /// allowed.
  @objc public func openAppSettings(_ invoke: Invoke) throws {
    DispatchQueue.main.async {
      if let url = URL(string: UIApplication.openSettingsURLString) {
        UIApplication.shared.open(url)
      }
      invoke.resolve(Self.emptyAnswer)
    }
  }

  // ---- a folder to back up to (Android only) --------------------------------------

  static let noFolders = "Backing up to a folder on the phone is for Android."

  @objc public func folderPick(_ invoke: Invoke) throws {
    invoke.reject(Self.noFolders, code: "unsupported")
  }

  @objc public func folderPut(_ invoke: Invoke) throws {
    invoke.reject(Self.noFolders, code: "unsupported")
  }

  @objc public func folderGet(_ invoke: Invoke) throws {
    invoke.reject(Self.noFolders, code: "unsupported")
  }

  @objc public func folderList(_ invoke: Invoke) throws {
    invoke.reject(Self.noFolders, code: "unsupported")
  }

  @objc public func folderDelete(_ invoke: Invoke) throws {
    invoke.reject(Self.noFolders, code: "unsupported")
  }

  // ---- shared --------------------------------------------------------------------

  /// Milliseconds since the epoch, as Rust counts them.
  static func millis(_ date: Date) -> Int64 {
    Int64((date.timeIntervalSince1970 * 1000).rounded())
  }
}

/// Sends the buttons pressed on the live activity through the channel of
/// `watchLive`. One for the app; the observer is added with the first
/// channel and lives as long as the app does.
final class LivePresses {
  static let shared = LivePresses()

  private let lock = NSLock()
  private var channel: Channel?
  private var observing = false

  func watch(_ channel: Channel) {
    lock.lock()
    self.channel = channel
    let add = !observing
    observing = true
    lock.unlock()
    guard add else { return }
    NotificationCenter.default.addObserver(
      forName: LiveVoicePress.name, object: nil, queue: nil
    ) { [weak self] note in
      guard let self, let action = note.userInfo?[LiveVoicePress.actionKey] as? String else { return }
      self.lock.lock()
      let channel = self.channel
      self.lock.unlock()
      _ = try? channel?.send(LivePressOut(action: action))
    }
  }
}

/// Tells the channel of `watchSitting` that a press is waiting. The shell then
/// asks for the queue, so a press made before anything watched is not lost.
final class SittingWatch {
  static let shared = SittingWatch()

  private let lock = NSLock()
  private var channel: Channel?
  private var observing = false

  func watch(_ channel: Channel) {
    lock.lock()
    self.channel = channel
    let add = !observing
    observing = true
    lock.unlock()
    guard add else { return }
    NotificationCenter.default.addObserver(
      forName: SittingStore.pressed, object: nil, queue: nil
    ) { [weak self] _ in
      guard let self else { return }
      self.lock.lock()
      let channel = self.channel
      self.lock.unlock()
      let nothing: JsonObject = [:]
      channel?.send(nothing)
    }
  }
}

@_cdecl("init_plugin_jatayu_phone")
func initPlugin() -> Plugin {
  return PhonePlugin()
}
