// Workouts written to Apple Health, the only thing the app writes there: a
// session done step by step and a workout in Health's logger, recorded while
// they go on (iOS 26 and later) and saved whole when they end where they were
// not. The commands are `workoutStatus`, `workoutFollow` and `workoutEnd`
// (PhonePlugin.swift); the shapes are `jatayu-phone/src/workout.rs`'s.
//
// The shell knows a workout by a key, and says how things are to be, not what
// changed: "be recording this", "have this one, from then to then". It may say
// so again, after a crash or days late, and nothing is written twice, because
// what is written carries the key and is looked up by it first. It may also say
// another end than before, of a workout gone on with after it was saved: that
// one is saved in the place of the first.
//
// A watch may have recorded the same workout. Its record is the better one, so
// none is written beside it, and one written before the watch had synced is
// taken away again (`tidy`). What another app wrote is never touched.
//
// Reading workouts and saving them are asked for apart, and connecting Apple
// Health only asks to read. iOS then says saving is refused, though nobody was
// asked, so a refusal is one only when HealthKit has nothing left to ask
// (`allowed`).
//
// Health is sealed while the phone is locked: a workout can be finished then
// but not looked up, so the end of one is answered with `locked` and said
// again later.
//
// Everything is on the main actor, one command after another (`inTurn`): each
// waits on HealthKit, or on the person, several times over.

import Foundation
import HealthKit
import UIKit

/// `OWN_WORKOUT_KEY` in `jatayu_core::health::connect::phone`.
private let ownWorkoutKey = "JatayuWorkout"

/// The person was never asked, and can be only with the app in front.
struct WorkoutsNotAsked: LocalizedError {
  var errorDescription: String? { "Jatayu asks to save workouts when it is next open" }
}

// ---- what is kept --------------------------------------------------------------

/// What the shell is following.
private struct FollowedWorkout: Codable {
  let key: String
  /// A live session was started for it and has not been ended.
  var live = false
  /// When the live session did pause, while it is paused: what it collected
  /// ends there. The shell can say late that it was to.
  var heldAt: Date?
  /// When it was paused, while it is, and the pauses that are over.
  var pausedAt: Date?
  var pauses: [DateInterval] = []

  mutating func told(pausedAt: Date?) {
    // One pause can follow another with nothing said in between: the last set
    // done out of a pause, with nothing left to do after it.
    if let from = self.pausedAt, from != pausedAt {
      let to = pausedAt ?? Date()
      if from < to { pauses.append(DateInterval(start: from, end: to)) }
    }
    self.pausedAt = pausedAt
  }
}

/// What has to outlive the app, in its own defaults as Health's cursor is.
private enum WorkoutsKept {
  private static let followedKey = "app.jatayu.phone.workouts.followed"
  private static let savedKey = "app.jatayu.phone.workouts.saved"

  static var followed: FollowedWorkout? {
    get {
      UserDefaults.standard.data(forKey: followedKey).flatMap {
        try? JSONDecoder().decode(FollowedWorkout.self, from: $0)
      }
    }
    set {
      let data = newValue.flatMap { try? JSONEncoder().encode($0) }
      UserDefaults.standard.set(data, forKey: followedKey)
    }
  }

  /// The key of the one with a live session.
  static var live: String? {
    followed.flatMap { $0.live ? $0.key : nil }
  }

  /// The keys saved lately, which are not to be recorded live again, nor saved
  /// again as missed: one the person took out of Apple Health stays out.
  static var saved: [String] {
    UserDefaults.standard.stringArray(forKey: savedKey) ?? []
  }

  /// It is in Apple Health, by us or by another app. Its pauses are kept: it
  /// may be gone on with, and be saved again with a later end.
  static func done(_ key: String) {
    let keys = saved.filter { $0 != key } + [key]
    UserDefaults.standard.set(Array(keys.suffix(100)), forKey: savedKey)
  }

  static func forget(_ key: String) {
    if followed?.key == key { followed = nil }
  }
}

// ---- workouts in Health ----------------------------------------------------------

extension HKWorkout {
  /// Written by this app, so the vault has it already.
  var isOurs: Bool {
    sourceRevision.source.bundleIdentifier == Bundle.main.bundleIdentifier
  }

  /// The shell's key of one of ours; nil for anybody else's.
  fileprivate var ownKey: String? {
    isOurs ? metadata?[ownWorkoutKey] as? String : nil
  }

  fileprivate func isFrom(_ start: Date, to end: Date) -> Bool {
    abs(startDate.timeIntervalSince(start)) <= 1 && abs(endDate.timeIntervalSince(end)) <= 1
  }

  /// It covers at least half of what was done from `start` to `end`. A short
  /// row inside a long session is not that session.
  fileprivate func covers(from start: Date, to end: Date) -> Bool {
    let shared = min(end, endDate).timeIntervalSince(max(start, startDate))
    return shared > 0 && shared * 2 >= end.timeIntervalSince(start)
  }

  /// Another app's record of what was done from `start` to `end`.
  fileprivate func isAnothers(from start: Date, to end: Date) -> Bool {
    !isOurs && covers(from: start, to: end)
  }

  /// Which of two of the same workout to keep: the one with more collected,
  /// then either, but the same one on every phone that shares this Health.
  fileprivate func isBetter(than other: HKWorkout) -> Bool {
    (allStatistics.count, uuid.uuidString) > (other.allStatistics.count, other.uuid.uuidString)
  }
}

extension HKHealthStore {
  /// Every workout matching `predicate`, whoever wrote it.
  fileprivate func workouts(_ predicate: NSPredicate) async throws -> [HKWorkout] {
    try await withCheckedThrowingContinuation { continuation in
      let query = HKSampleQuery(
        sampleType: HKObjectType.workoutType(), predicate: predicate,
        limit: HKObjectQueryNoLimit, sortDescriptors: nil
      ) { _, results, error in
        if let error {
          continuation.resume(throwing: error)
        } else {
          continuation.resume(returning: (results ?? []).compactMap { $0 as? HKWorkout })
        }
      }
      execute(query)
    }
  }

  fileprivate func remove(_ workouts: [HKWorkout]) async throws {
    if !workouts.isEmpty { try await delete(workouts) }
  }
}

extension Date {
  fileprivate init(ms: Int64) {
    self.init(timeIntervalSince1970: TimeInterval(ms) / 1000)
  }
}

extension WorkoutFollowArgs {
  fileprivate var start: Date { Date(ms: startMs) }
}

extension WorkoutEndArgs {
  fileprivate var start: Date { Date(ms: startMs) }
  fileprivate var end: Date { Date(ms: endMs) }
  fileprivate var metadata: [String: Any] {
    [ownWorkoutKey: key, HKMetadataKeyWorkoutBrandName: name]
  }
}

// ---- the recorder ----------------------------------------------------------------

@MainActor
final class WorkoutRecorder {
  /// How long after its end a live one may have gone on collecting and still be
  /// finished as it is. By Apple's headers a workout is made of every sample its
  /// builder was given, and an end in the past is not said to leave the later
  /// ones out. So the shell has a session paused as soon as nothing is left to
  /// do, and one that was is finished however late that is asked for. (That a
  /// paused session collects nothing is not said either, only that its time does
  /// not count. Not tried on a phone.) Health's logger does not say when
  /// nothing is left, so there is time to rack the weights first: a few minutes
  /// of standing about add next to nothing, and losing the hour's heart rate
  /// would cost more.
  private static let finishWithin: TimeInterval = 10 * 60
  private static let tidyEvery: TimeInterval = 10 * 60
  /// As far back as the shell looks for what was missed (`KEPT`).
  private static let tidyBack: TimeInterval = 10 * 24 * 60 * 60

  private let store: HKHealthStore
  /// The work of the last command. The next begins when it is done.
  private var last: Task<Void, Never>?
  /// HealthKit was asked for a session left over from a run that died.
  private var recovered = false
  /// The person was asked in this run without having pressed anything for it.
  private var asked = false
  private var tidied = Date.distantPast
  /// The `LiveWorkout`, a type only iOS 26 can name.
  private var held: AnyObject?

  /// `nonisolated`, as the app lock's is: `PhonePlugin` holds one.
  nonisolated init(store: HKHealthStore) {
    self.store = store
  }

  func inTurn(_ work: @escaping @MainActor () async -> Void) {
    let before = last
    last = Task { @MainActor in
      _ = await before?.value
      await work()
    }
  }

  // ---- the commands ------------------------------------------------------------

  /// Not in turn: a command may be waiting on the person.
  func status() async -> WorkoutStatusOut {
    guard HKHealthStore.isHealthDataAvailable() else {
      return WorkoutStatusOut(access: "unavailable")
    }
    switch await allowed() {
    case .sharingAuthorized:
      return WorkoutStatusOut(access: "allowed", live: WorkoutsKept.live)
    case .sharingDenied:
      return WorkoutStatusOut(access: "denied", live: WorkoutsKept.live)
    default:
      return WorkoutStatusOut(access: "ask")
    }
  }

  /// Ask whether workouts may be saved, for somebody who pressed for it. iOS
  /// shows nothing when it has asked before.
  func ask() async {
    guard HKHealthStore.isHealthDataAvailable(), access != .sharingAuthorized else { return }
    await request()
  }

  /// Be recording this one, paused or going on as it says.
  func follow(_ workout: WorkoutFollowArgs) async -> String {
    guard HKHealthStore.isHealthDataAvailable() else { return "unavailable" }
    switch await permission() {
    case .sharingAuthorized: break
    case .sharingDenied: return "denied"
    default: return "later"
    }
    await recover()
    // One gone on with after it was saved is saved again when it ends, and does
    // not take the place of one that is live.
    let again = WorkoutsKept.saved.contains(workout.key)
    if again, WorkoutsKept.live != nil { return "later" }

    var followed = FollowedWorkout(key: workout.key)
    if let kept = WorkoutsKept.followed {
      if kept.key == workout.key {
        followed = kept
      } else {
        // HealthKit records one at a time. That one is saved when it ends.
        await endLive(kept.key)
      }
    }
    followed.told(pausedAt: workout.pausedAtMs.map { Date(ms: $0) })
    WorkoutsKept.followed = followed
    if again { return "later" }

    #if compiler(>=6.2)
      if #available(iOS 26.0, *) {
        return await record(workout) ? "live" : "later"
      }
    #endif
    return "later"
  }

  /// Have Apple Health hold exactly this one workout of its key, or none.
  func end(_ workout: WorkoutEndArgs) async throws -> String {
    guard HKHealthStore.isHealthDataAvailable() else { return "unavailable" }
    await recover()
    let (key, start, end) = (workout.key, workout.start, workout.end)

    guard workout.keep, end.timeIntervalSince(start) >= 1 else {
      await endLive(key)
      // Never asked, nothing was ever written, and HealthKit will not look.
      if access != .notDetermined {
        try await store.remove(ours(key))
      }
      WorkoutsKept.forget(key)
      return "gone"
    }

    if workout.missed == true, WorkoutsKept.saved.contains(key) { return "saved" }

    switch await permission() {
    case .sharingAuthorized: break
    case .sharingDenied:
      await endLive(key)
      return "denied"
    default: throw WorkoutsNotAsked()
    }

    if WorkoutsKept.live == key {
      // Before anything that a locked phone refuses: a live one can be finished
      // behind the lock, and a watch's workout not seen now is seen by `tidy`.
      let elsewhere = try? await isElsewhere(from: start, to: end)
      let usable = elsewhere != true && collectedNothing(after: end)
      await endLive(key, saving: usable ? workout : nil)
    }

    let written = try await ours(key)
    if try await isElsewhere(from: start, to: end) {
      try await store.remove(written)
      WorkoutsKept.done(key)
      return "gone"
    }
    if written.isEmpty, try await isUnderAnotherKey(workout) {
      WorkoutsKept.done(key)
      return "saved"
    }
    let right = written.filter { $0.isFrom(start, to: end) }.max { $1.isBetter(than: $0) }
    if right == nil {
      // A live one is not always there: from iOS 26.4 finishing it behind a
      // locked phone can come to nothing, with no error.
      try await save(workout)
    }
    try await store.remove(written.filter { $0 !== right })
    WorkoutsKept.done(key)
    return "saved"
  }

  /// Take away those of ours that another app has turned out to have too, as a
  /// watch may sync hours later, and all but one of any written twice, as when
  /// HealthKit saved after all what it was given behind a locked phone, or an
  /// iPad with the same Health saved it as well.
  func tidy() async {
    guard HKHealthStore.isHealthDataAvailable(), access == .sharingAuthorized else { return }
    await recover()
    guard Date().timeIntervalSince(tidied) > Self.tidyEvery else { return }
    let since = Date().addingTimeInterval(-Self.tidyBack)
    let recent = HKQuery.predicateForSamples(withStart: since, end: nil, options: [])
    guard let all = try? await store.workouts(recent) else { return }
    tidied = Date()
    let extra = all.filter { mine in
      guard let key = mine.ownKey else { return false }
      return all.contains { other in
        if other.isAnothers(from: mine.startDate, to: mine.endDate) { return true }
        guard let another = other.ownKey else { return false }
        let same = another == key || other.isFrom(mine.startDate, to: mine.endDate)
        return same && other.isBetter(than: mine)
      }
    }
    try? await store.remove(extra)
  }

  // ---- permission --------------------------------------------------------------

  /// What iOS says of saving. It can say `sharingDenied` to an app that has
  /// only ever asked to read: see `allowed`.
  private var access: HKAuthorizationStatus {
    store.authorizationStatus(for: HKObjectType.workoutType())
  }

  /// Whether workouts may be saved: refused only when the person was asked.
  /// Where HealthKit cannot say, they are taken not to have been, as asking
  /// once too often shows nothing and a false refusal loses the workout.
  private func allowed() async -> HKAuthorizationStatus {
    guard access == .sharingDenied else { return access }
    let left = try? await store.statusForAuthorizationRequest(
      toShare: [HKObjectType.workoutType()], read: [])
    // Read again: the person may have answered meanwhile.
    return access == .sharingDenied && left != .unnecessary ? .notDetermined : access
  }

  /// Whether workouts may be saved, once the person has been asked if they
  /// never were: once a run, as each press in a session comes by here and a
  /// sheet that was swiped away is not to come back with every set. A question
  /// that could not be put leaves it not determined.
  private func permission() async -> HKAuthorizationStatus {
    if access != .sharingAuthorized, !asked,
      UIApplication.shared.applicationState == .active
    {
      await request()
    }
    return await allowed()
  }

  /// Reading them is asked for too: without it only our own are seen, and a
  /// watch's record of the same workout would stay beside ours. What is read
  /// here is compared and goes nowhere.
  private func request() async {
    let workouts = HKObjectType.workoutType()
    do {
      try await store.requestAuthorization(toShare: [workouts], read: [workouts])
      asked = true
    } catch {
      // The app was left as the sheet came up: asked again the next time.
      NSLog("Jatayu: could not ask to save workouts: %@", error.localizedDescription)
    }
  }

  // ---- looking and saving ------------------------------------------------------

  private func ours(_ key: String) async throws -> [HKWorkout] {
    let same = HKQuery.predicateForObjects(
      withMetadataKey: ownWorkoutKey, operatorType: .equalTo, value: key)
    return try await store.workouts(same).filter { $0.ownKey == key }
  }

  private func isElsewhere(from start: Date, to end: Date) async throws -> Bool {
    let during = HKQuery.predicateForSamples(withStart: start, end: end, options: [])
    return try await store.workouts(during).contains { $0.isAnothers(from: start, to: end) }
  }

  /// Whether this one is there as something else: a session is saved under its
  /// own key and logged as a workout, which has another. One that was missed may
  /// have had its times changed since.
  private func isUnderAnotherKey(_ workout: WorkoutEndArgs) async throws -> Bool {
    let (start, end) = (workout.start, workout.end)
    let during = HKQuery.predicateForSamples(withStart: start, end: end, options: [])
    return try await store.workouts(during).contains { have in
      guard let key = have.ownKey, key != workout.key else { return false }
      return have.isFrom(start, to: end)
        || (workout.missed == true && have.covers(from: start, to: end))
    }
  }

  /// Save one that is over, from its start to its end.
  private func save(_ workout: WorkoutEndArgs) async throws {
    let builder = HKWorkoutBuilder(
      healthStore: store, configuration: Self.configuration(workout.activity),
      device: HKDevice.local())
    do {
      try await builder.beginCollection(at: workout.start)
      try await builder.addMetadata(workout.metadata)
      let pauses = Self.pauses(of: workout)
      if !pauses.isEmpty { try await builder.addWorkoutEvents(pauses) }
      try await builder.endCollection(at: workout.end)
      // Locked since it was looked up: nothing comes of it, and no error.
      guard try await builder.finishWorkout() != nil else {
        throw HKError(.errorDatabaseInaccessible)
      }
    } catch {
      builder.discardWorkout()
      throw error
    }
  }

  /// The pauses the shell told of, both ends of them. One it was finished in
  /// lasted until the end.
  private static func pauses(of workout: WorkoutEndArgs) -> [HKWorkoutEvent] {
    guard let followed = WorkoutsKept.followed, followed.key == workout.key else { return [] }
    func event(_ type: HKWorkoutEventType, _ at: Date) -> HKWorkoutEvent {
      HKWorkoutEvent(type: type, dateInterval: DateInterval(start: at, duration: 0), metadata: nil)
    }
    var pauses = followed.pauses
    if let from = followed.pausedAt, from < workout.end {
      pauses.append(DateInterval(start: from, end: workout.end))
    }
    return pauses
      .filter { $0.start >= workout.start && $0.end <= workout.end }
      .flatMap { [event(.pause, $0.start), event(.resume, $0.end)] }
  }

  private static func configuration(_ activity: UInt) -> HKWorkoutConfiguration {
    let indoors: [HKWorkoutActivityType] = [
      .traditionalStrengthTraining, .functionalStrengthTraining, .coreTraining, .flexibility,
      .yoga, .pilates, .highIntensityIntervalTraining,
    ]
    let configuration = HKWorkoutConfiguration()
    configuration.activityType = HKWorkoutActivityType(rawValue: activity) ?? .other
    configuration.locationType = indoors.contains(configuration.activityType) ? .indoor : .unknown
    return configuration
  }

  // ---- the live session --------------------------------------------------------

  /// Whether the live one has next to nothing in it from after `end`.
  private func collectedNothing(after end: Date) -> Bool {
    let last = WorkoutsKept.followed?.heldAt ?? Date()
    return last.timeIntervalSince(end) <= Self.finishWithin
      && end.timeIntervalSinceNow <= Self.finishWithin
  }

  /// Take up the session HealthKit kept if the app died during a workout, once
  /// a run. One that belongs to nothing being followed is thrown away.
  private func recover() async {
    #if compiler(>=6.2)
      guard #available(iOS 26.0, *), !recovered else { return }
      recovered = true
      guard let session = try? await store.recoverActiveWorkoutSession() else {
        WorkoutsKept.followed?.live = false
        return
      }
      let key = WorkoutsKept.live
      let found = LiveWorkout(session, key: key ?? "", store: store)
      if key == nil {
        found.discard()
      } else {
        live = found
      }
    #endif
  }

  /// End the live session of `key`, if that is the one there is. It is saved as
  /// `workout` where it can be, and thrown away when there is none.
  private func endLive(_ key: String, saving workout: WorkoutEndArgs? = nil) async {
    #if compiler(>=6.2)
      if #available(iOS 26.0, *), let live = self.live, live.key == key {
        self.live = nil
        if let workout {
          await live.finish(workout)
        } else {
          live.discard()
        }
      }
    #endif
    if WorkoutsKept.live == key {
      WorkoutsKept.followed?.live = false
    }
  }

  #if compiler(>=6.2)
    @available(iOS 26.0, *)
    private var live: LiveWorkout? {
      get { held as? LiveWorkout }
      set { held = newValue }
    }

    /// Whether this one is being recorded, started if it was not.
    @available(iOS 26.0, *)
    private func record(_ workout: WorkoutFollowArgs) async -> Bool {
      if live == nil {
        await begin(workout)
      }
      // One that ended by itself gave way to a workout begun in another app,
      // which is not to be ended in turn.
      guard let live = self.live, live.session.state != .ended else { return false }
      await live.pause(workout.pausedAtMs != nil)
      if live.session.state != .paused {
        WorkoutsKept.followed?.heldAt = nil
      } else if WorkoutsKept.followed?.heldAt == nil {
        WorkoutsKept.followed?.heldAt = Date()
      }
      return true
    }

    /// iOS starts none for an app that is behind. The computer's clock may be a
    /// little ahead of this one, and a workout does not start in the future.
    @available(iOS 26.0, *)
    private func begin(_ workout: WorkoutFollowArgs) async {
      let ahead = workout.start.timeIntervalSinceNow
      guard ahead < 5, UIApplication.shared.applicationState != .background else { return }
      if ahead > 0 {
        try? await Task.sleep(nanoseconds: UInt64(ahead * 1_000_000_000))
      }
      // Kept first, so that a session left over always has a key.
      WorkoutsKept.followed?.live = true
      do {
        let session = try HKWorkoutSession(
          healthStore: store, configuration: Self.configuration(workout.activity))
        let live = LiveWorkout(session, key: workout.key, store: store)
        self.live = live
        session.prepare()
        session.startActivity(with: workout.start)
        try await live.builder.beginCollection(at: workout.start)
        await live.reach(.running)
        if session.state != .ended { return }
      } catch {
        NSLog("Jatayu: a workout could not be recorded live: %@", error.localizedDescription)
      }
      await endLive(workout.key)
    }
  #endif
}

#if compiler(>=6.2)
  /// A workout being recorded: HealthKit's session, and what it has collected.
  @available(iOS 26.0, *)
  @MainActor
  private final class LiveWorkout {
    let key: String
    let session: HKWorkoutSession
    let builder: HKLiveWorkoutBuilder

    /// A session just made, or one recovered, which wants a data source again.
    init(_ session: HKWorkoutSession, key: String, store: HKHealthStore) {
      self.key = key
      self.session = session
      builder = session.associatedWorkoutBuilder()
      builder.dataSource = HKLiveWorkoutDataSource(
        healthStore: store, workoutConfiguration: session.workoutConfiguration)
    }

    /// Wait up to five seconds for the session to be in `state`, which it is a
    /// moment after being told to, or to have ended.
    func reach(_ state: HKWorkoutSessionState) async {
      for _ in 0..<50 where session.state != state && session.state != .ended {
        try? await Task.sleep(nanoseconds: 100_000_000)
      }
    }

    func pause(_ paused: Bool) async {
      if paused, session.state == .running {
        session.pause()
        await reach(.paused)
      } else if !paused, session.state == .paused {
        session.resume()
        await reach(.running)
      }
    }

    /// Save it as `workout`, or nothing when it cannot be: the recorder looks
    /// for it afterwards. A start cannot be changed once collecting has begun.
    func finish(_ workout: WorkoutEndArgs) async {
      guard let began = builder.startDate, abs(began.timeIntervalSince(workout.start)) <= 1 else {
        discard()
        return
      }
      session.stopActivity(with: workout.end)
      await reach(.stopped)
      do {
        try await builder.addMetadata(workout.metadata)
        try await builder.endCollection(at: workout.end)
        _ = try await builder.finishWorkout()
        session.end()
      } catch {
        NSLog("Jatayu: a live workout could not be finished: %@", error.localizedDescription)
        discard()
      }
    }

    func discard() {
      session.end()
      builder.discardWorkout()
    }
  }
#endif
