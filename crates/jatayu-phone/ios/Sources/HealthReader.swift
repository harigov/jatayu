// Health data on an iPhone: read from HealthKit a batch at a time, for the
// shell to send to the computer's Health app (docs/plans/phone.md, "Health";
// the batch is `jatayu_core::health::connect::phone::PhoneHealthBatch`).
//
// Each type is read with an `HKAnchoredObjectQuery`, whose anchor says how far
// reading has got: one anchor per type, so a type the person did not allow
// (which HealthKit answers as simply having nothing) holds up no other. The
// first read goes back 30 days and no further; the start is kept with the
// anchors, so every later read uses the same window and the anchors stay
// meaningful.
//
// A read answers the anchors it reached as an opaque cursor. They are kept
// -- in the app's own defaults, not the App Group: nothing else reads them --
// only when the shell commits the cursor, after the computer has taken the
// batch; a read never committed is read again. The vault takes a reading
// sent twice as one (it merges on metric, start and value), so reading again
// is always safe.
//
// What is sent is the samples as HealthKit has them, each in a unit the
// computer reads (`units::to_canonical`): the vault's source priority sorts
// out an iPhone and a Watch both counting the same steps. Deletions are not
// sent: the vault keeps no per-sample ids to delete by. Nor are the workouts
// this app wrote (WorkoutRecorder.swift), which came from the vault.
//
// HealthKit's store is encrypted while the phone is locked, and a query then
// fails with `errorDatabaseInaccessible`; the read fails with it, commits
// nothing, and the next sync with the phone unlocked carries on.

import CoreLocation
import Foundation
import HealthKit

/// One HealthKit type the plugin reads, and how a sample of it is sent.
struct HealthKind {
  enum Shape {
    /// A quantity, sent in `unit`, which the computer is told as `unitName`.
    case quantity(unit: HKUnit, unitName: String)
    /// A category, sent as its raw value (sleep stage, stood or idle), or
    /// 0 for a mindful session, whose duration is what counts.
    case category
    /// Workouts, sent as workouts.
    case workout
    /// Apple Health medication dose events (iOS 26), sent as doses.
    case medication
  }

  let type: HKSampleType
  let shape: Shape
}

enum HealthTypes {
  /// Every type read, in the order a read takes them. A read stops at
  /// about 5,000 samples and the next carries on where it stopped, so the
  /// few and precious come first -- workouts, sleep, measurements -- and
  /// the many last: a Watch writes thousands of heart rate and energy
  /// samples a day, and a first read of 30 days of them takes several
  /// rounds, which should not hold up last night's sleep.
  ///
  /// The quantity types are those `jatayu_core::health::metric` lists
  /// HealthKit names for, plus insulin delivery; the categories are sleep,
  /// stand hours and mindful sessions.
  static let all: [HealthKind] = {
    let bpm = HKUnit.count().unitDivided(by: HKUnit.minute())
    let kilogram = HKUnit.gramUnit(with: .kilo)
    let milligram = HKUnit.gramUnit(with: .milli)
    let millilitre = HKUnit.literUnit(with: .milli)
    let mgPerDl = HKUnit.gramUnit(with: .milli).unitDivided(by: HKUnit.literUnit(with: .deci))
    let vo2 = HKUnit.literUnit(with: .milli)
      .unitDivided(by: HKUnit.gramUnit(with: .kilo).unitMultiplied(by: HKUnit.minute()))

    func quantity(_ id: HKQuantityTypeIdentifier, _ unit: HKUnit, _ name: String) -> HealthKind {
      HealthKind(type: HKQuantityType(id), shape: .quantity(unit: unit, unitName: name))
    }
    func category(_ id: HKCategoryTypeIdentifier) -> HealthKind {
      HealthKind(type: HKCategoryType(id), shape: .category)
    }

    var kinds: [HealthKind] = [
      HealthKind(type: HKObjectType.workoutType(), shape: .workout),
      category(.sleepAnalysis),
      category(.mindfulSession),
    ]
    #if compiler(>=6.2)
      if #available(iOS 26.0, *) {
        kinds.append(HealthKind(type: HKObjectType.medicationDoseEventType(), shape: .medication))
      }
    #endif
    kinds += [
      quantity(.bodyMass, kilogram, "kg"),
      quantity(.bodyFatPercentage, HKUnit.percent(), "%"),
      quantity(.leanBodyMass, kilogram, "kg"),
      quantity(.bodyMassIndex, HKUnit.count(), "count"),
      quantity(.height, HKUnit.meter(), "m"),
      quantity(.waistCircumference, HKUnit.meter(), "m"),
      quantity(.bloodPressureSystolic, HKUnit.millimeterOfMercury(), "mmHg"),
      quantity(.bloodPressureDiastolic, HKUnit.millimeterOfMercury(), "mmHg"),
      quantity(.bloodGlucose, mgPerDl, "mg/dL"),
      quantity(.insulinDelivery, HKUnit.internationalUnit(), "IU"),
      quantity(.bodyTemperature, HKUnit.degreeCelsius(), "degC"),
      quantity(.appleSleepingWristTemperature, HKUnit.degreeCelsius(), "degC"),
      quantity(.restingHeartRate, bpm, "count/min"),
      quantity(.walkingHeartRateAverage, bpm, "count/min"),
      quantity(.heartRateVariabilitySDNN, HKUnit.secondUnit(with: .milli), "ms"),
      quantity(.heartRateRecoveryOneMinute, bpm, "count/min"),
      quantity(.vo2Max, vo2, "mL/(kg·min)"),
      quantity(.respiratoryRate, bpm, "count/min"),
      // A fraction (0.97) under `%`; the computer reads a `%` of 1 or less
      // as one, as HealthKit's own export writes it.
      quantity(.oxygenSaturation, HKUnit.percent(), "%"),
      quantity(.dietaryEnergyConsumed, HKUnit.kilocalorie(), "kcal"),
      quantity(.dietaryCarbohydrates, HKUnit.gram(), "g"),
      quantity(.dietaryProtein, HKUnit.gram(), "g"),
      quantity(.dietaryFatTotal, HKUnit.gram(), "g"),
      quantity(.dietaryFiber, HKUnit.gram(), "g"),
      quantity(.dietarySugar, HKUnit.gram(), "g"),
      quantity(.dietarySodium, milligram, "mg"),
      quantity(.dietaryCaffeine, milligram, "mg"),
      quantity(.dietaryWater, millilitre, "mL"),
      category(.appleStandHour),
      quantity(.appleExerciseTime, HKUnit.minute(), "min"),
      quantity(.appleStandTime, HKUnit.minute(), "min"),
    ]
    if #available(iOS 17.0, *) {
      kinds.append(quantity(.timeInDaylight, HKUnit.minute(), "min"))
    }
    kinds += [
      quantity(.flightsClimbed, HKUnit.count(), "count"),
      quantity(.distanceCycling, HKUnit.meter(), "m"),
      quantity(.distanceSwimming, HKUnit.meter(), "m"),
      quantity(.stepCount, HKUnit.count(), "count"),
      quantity(.distanceWalkingRunning, HKUnit.meter(), "m"),
      quantity(.basalEnergyBurned, HKUnit.kilocalorie(), "kcal"),
      quantity(.activeEnergyBurned, HKUnit.kilocalorie(), "kcal"),
      quantity(.heartRate, bpm, "count/min"),
    ]
    return kinds
  }()

  /// What is asked to be read through the standard Health authorization
  /// sheet. Blood pressure is asked for as its two quantity types: asking for
  /// the correlation type fails. Medication types are deliberately left out:
  /// they use per-object authorization separately, and putting them in this
  /// set would fail the whole request. Workout routes are included so people
  /// upgrading are prompted for the new kind. So are birth date and sex, which
  /// fill in the profile the person would otherwise type (`readProfile`).
  static let readSet: Set<HKObjectType> = {
    var set = Set<HKObjectType>()
    for kind in all {
      if case .medication = kind.shape { continue }
      set.insert(kind.type as HKObjectType)
    }
    set.insert(HKSeriesType.workoutRoute())
    set.insert(HKCharacteristicType(.dateOfBirth))
    set.insert(HKCharacteristicType(.biologicalSex))
    return set
  }()
}

/// `jatayu_phone::HealthRead`'s cursor, decoded: where the first read
/// started, and each type's anchor, archived and in base64.
struct HealthCursor: Codable {
  var firstMs: Int64
  var anchors: [String: String]
  /// Routes are read with their own anchored query and window, because they
  /// can arrive after the workout that owns them.
  var routeFirstMs: Int64? = nil
  var routeAnchor: String? = nil
  /// Who the person is has been sent: it is sent once, with the first read
  /// that finds any of it, and again after the person was asked what the app
  /// may read.
  var profileSent: Bool? = nil

  /// How far back the first read goes, as Health Connect does on Android.
  static let firstWindow: TimeInterval = 30 * 24 * 60 * 60

  private static let defaultsKey = "app.jatayu.phone.health.cursor"

  /// The cursor last committed, or a new one starting 30 days ago.
  static func current() -> HealthCursor {
    if let data = UserDefaults.standard.data(forKey: defaultsKey),
      let cursor = try? JSONDecoder().decode(HealthCursor.self, from: data)
    {
      return cursor
    }
    let first = Date().addingTimeInterval(-firstWindow)
    return HealthCursor(
      firstMs: PhonePlugin.millis(first), anchors: [:], routeFirstMs: nil, routeAnchor: nil)
  }

  private static let pendingKey = "app.jatayu.phone.health.pendingClears"

  private static func pendingClears() -> Set<String> {
    Set(UserDefaults.standard.stringArray(forKey: pendingKey) ?? [])
  }

  private static func markPending(_ kind: String) {
    var pending = pendingClears()
    pending.insert(kind)
    UserDefaults.standard.set(Array(pending), forKey: pendingKey)
  }

  private static func applyPending(_ cursor: inout HealthCursor) -> Bool {
    let pending = pendingClears()
    guard !pending.isEmpty else { return false }
    if pending.contains("medications") {
      #if compiler(>=6.2)
        if #available(iOS 26.0, *) {
          cursor.anchors.removeValue(forKey: HKObjectType.medicationDoseEventType().identifier)
        }
      #endif
    }
    if pending.contains("routes") {
      cursor.routeAnchor = nil
    }
    if pending.contains("profile") {
      cursor.profileSent = nil
    }
    UserDefaults.standard.removeObject(forKey: pendingKey)
    return true
  }

  /// Keep `text` (a cursor a read answered) as where the next read starts.
  /// A permission grant or reset that happened while this read was in flight
  /// still wins over the anchors in `text`.
  static func commit(_ text: String) throws {
    guard let data = text.data(using: .utf8),
      let decoded = try? JSONDecoder().decode(HealthCursor.self, from: data)
    else { throw HealthReadError.badCursor }
    var cursor = decoded
    if applyPending(&cursor) {
      save(cursor)
    } else {
      UserDefaults.standard.set(data, forKey: defaultsKey)
    }
  }

  /// Start over: the next read goes back 30 days again.
  static func reset() {
    UserDefaults.standard.removeObject(forKey: defaultsKey)
  }

  /// Save the cursor to defaults.
  private static func save(_ cursor: HealthCursor) {
    if let data = try? JSONEncoder().encode(cursor) {
      UserDefaults.standard.set(data, forKey: defaultsKey)
    }
  }

  /// Clear one kind's anchor so it is read again, keeping every other kind
  /// and window. Used after a permission grant, when samples that were not
  /// readable before sit behind a committed anchor.
  static func clearAnchor(_ id: String) {
    var cursor = current()
    if cursor.anchors.removeValue(forKey: id) != nil {
      save(cursor)
    }
    markPending("medications")
  }

  /// Clear the route anchor so routes are read again from the route window.
  static func clearRouteAnchor() {
    var cursor = current()
    cursor.routeAnchor = nil
    save(cursor)
    markPending("routes")
  }

  /// Send who the person is again: they were just asked what the app may
  /// read, and may have allowed it now.
  static func clearProfile() {
    var cursor = current()
    cursor.profileSent = nil
    save(cursor)
    markPending("profile")
  }

  /// Clear only "medications" or "routes" (the phone's "send again" actions).
  static func reset(kind: String) {
    var cursor = current()
    switch kind {
    case "medications":
      #if compiler(>=6.2)
        if #available(iOS 26.0, *) {
          cursor.anchors.removeValue(forKey: HKObjectType.medicationDoseEventType().identifier)
        }
      #endif
    case "routes":
      cursor.routeAnchor = nil
    default:
      return
    }
    save(cursor)
    markPending(kind)
  }

  /// The anchor kept for a type. One that does not read is taken as none,
  /// which reads the type again from the start of the window: the vault
  /// takes what it already has as the same readings.
  static func anchor(from text: String?) -> HKQueryAnchor? {
    guard let text, let data = Data(base64Encoded: text) else { return nil }
    return try? NSKeyedUnarchiver.unarchivedObject(ofClass: HKQueryAnchor.self, from: data)
  }

  static func encode(_ anchor: HKQueryAnchor) -> String? {
    guard
      let data = try? NSKeyedArchiver.archivedData(
        withRootObject: anchor, requiringSecureCoding: true)
    else { return nil }
    return data.base64EncodedString()
  }

  func text() throws -> String {
    let data = try JSONEncoder().encode(self)
    return String(decoding: data, as: UTF8.self)
  }
}

enum HealthReadError: LocalizedError {
  case locked
  case badCursor
  case failed(String)

  var errorDescription: String? {
    switch self {
    case .locked:
      return "The iPhone is locked; Health is read when it is unlocked"
    case .badCursor:
      return "That health cursor could not be read"
    case .failed(let why):
      return "Health could not be read: \(why)"
    }
  }
}

// ---- the batch --------------------------------------------------------------

/// `PhoneRecord`.
struct PhoneRecordOut: Encodable {
  let kind: String
  let start: String
  let end: String
  let value: Double
  let unit: String
  let source: String
  let offsetMin: Int
  let meta: Int64?
}

/// One medication coding on the wire (`Code` in core).
struct PhoneCodeOut: Encodable {
  let system: String
  let code: String
  let display: String
}

/// `PhoneDose`.
struct PhoneDoseOut: Encodable {
  let name: String
  let nickname: String
  let codes: [PhoneCodeOut]
  let at: String
  let offsetMin: Int
  let scheduledAt: String?
  let status: String
  let amount: Double?
  let unit: String
  let source: String
}

/// One GPS point of a workout route.
struct RoutePointOut: Encodable {
  let at: String
  let lat: Double
  let lon: Double
  let alt: Double?
}

/// `PhoneWorkout`.
struct PhoneWorkoutOut: Encodable {
  let activity: String
  let name: String
  let start: String
  let end: String
  let offsetMin: Int
  let activeEnergyKcal: Double?
  let totalEnergyKcal: Double?
  let distanceM: Double?
  let elevationUpM: Double?
  let route: [RoutePointOut]
  let avgHr: Double?
  let maxHr: Double?
  let indoor: Bool?
  let source: String
  let externalId: String
}

/// `PhoneProfile`: what is not set or not allowed is left out.
struct PhoneProfileOut: Encodable {
  var sex: String?
  var birthDate: String?
  var heightCm: Double?

  var isEmpty: Bool { sex == nil && birthDate == nil && heightCm == nil }
}

/// `PhoneHealthBatch`.
struct PhoneHealthBatchOut: Encodable {
  var platform = "ios"
  var records: [PhoneRecordOut] = []
  var workouts: [PhoneWorkoutOut] = []
  var doses: [PhoneDoseOut] = []
  var profile: PhoneProfileOut? = nil
}

/// `jatayu_phone::HealthRead`.
struct HealthReadOut: Encodable {
  let batch: PhoneHealthBatchOut
  let cursor: String
  let more: Bool
}

extension PhonePlugin {
  /// About the most a read sends, records and workouts together.
  static let healthBudget = 5000
  /// The most route points one workout is sent with.
  static let maxPhoneRoutePoints = 5000

  /// RFC 3339 in UTC, to the second. ISO8601DateFormatter is safe to share
  /// between threads.
  static let rfc3339: ISO8601DateFormatter = {
    let formatter = ISO8601DateFormatter()
    formatter.formatOptions = [.withInternetDateTime]
    return formatter
  }()

  private struct MedicationInfo {
    let name: String
    let nickname: String
    let codes: [PhoneCodeOut]
  }

  /// The next batch since the committed cursor, and the cursor to commit
  /// once the computer has taken it. `limit` bounds weighted entries read;
  /// `includeRoutes` is false in background passes.
  func readHealth(limit: Int, includeRoutes: Bool) async throws -> HealthReadOut {
    var cursor = HealthCursor.current()
    let first = Date(timeIntervalSince1970: TimeInterval(cursor.firstMs) / 1000)
    let predicate = HKQuery.predicateForSamples(withStart: first, end: nil, options: .strictStartDate)

    var batch = PhoneHealthBatchOut()
    var budget = max(limit, 1)
    var more = false
    var failures: [String] = []
    var answered = 0
    let medicationsAsked = HealthMedicationsAsked.known

    if cursor.profileSent != true, let profile = await readProfile() {
      batch.profile = profile
      cursor.profileSent = true
    }

    for kind in HealthTypes.all {
      if budget <= 0 {
        more = true
        break
      }
      if case .medication = kind.shape, !medicationsAsked { continue }
      let id = kind.type.identifier
      let readLimit = budget
      let found: (samples: [HKSample], anchor: HKQueryAnchor?)
      do {
        found = try await anchoredRead(
          kind.type, predicate: predicate, anchor: HealthCursor.anchor(from: cursor.anchors[id]),
          limit: readLimit)
      } catch {
        if let hk = error as? HKError, hk.code == .errorDatabaseInaccessible {
          throw HealthReadError.locked
        }
        // One type failing holds up no other; it is tried again next time
        // from where it was.
        failures.append(error.localizedDescription)
        continue
      }
      var failed = false
      switch kind.shape {
      case .quantity(let unit, let unitName):
        for sample in found.samples {
          if let record = Self.record(quantity: sample, id: id, unit: unit, unitName: unitName) {
            batch.records.append(record)
          }
        }
      case .category:
        for sample in found.samples {
          if let record = Self.record(category: sample, id: id) {
            batch.records.append(record)
          }
        }
      case .workout:
        for sample in found.samples {
          if let workout = sample as? HKWorkout, !workout.isOurs {
            batch.workouts.append(Self.workout(workout))
          }
        }
      case .medication:
        #if compiler(>=6.2)
          if #available(iOS 26.0, *) {
            do {
              batch.doses.append(contentsOf: try await self.medicationDoses(from: found.samples))
            } catch HealthReadError.locked {
              throw HealthReadError.locked
            } catch {
              if let hk = error as? HKError, hk.code == .errorDatabaseInaccessible {
                throw HealthReadError.locked
              }
              failures.append(error.localizedDescription)
              failed = true
            }
          }
        #else
          break
        #endif
      }
      if failed { continue }
      answered += 1
      budget -= found.samples.count
      if found.samples.count >= readLimit { more = true }
      if let anchor = found.anchor, let text = HealthCursor.encode(anchor) {
        cursor.anchors[id] = text
      }
    }

    if includeRoutes {
      do {
        try await readRoutes(
          cursor: &cursor, batch: &batch, budget: &budget, more: &more, limit: limit)
      } catch HealthReadError.locked {
        throw HealthReadError.locked
      } catch {
        if let hk = error as? HKError, hk.code == .errorDatabaseInaccessible {
          throw HealthReadError.locked
        }
        failures.append(error.localizedDescription)
      }
    }

    if answered == 0, let why = failures.first {
      throw HealthReadError.failed(why)
    }
    let text = try cursor.text()
    return HealthReadOut(batch: batch, cursor: text, more: more)
  }

  /// Routes, read with their own anchored query so one arriving after its
  /// workout is still picked up. The workout is re-sent by its external id
  /// and the vault fills its missing route.
  private func readRoutes(
    cursor: inout HealthCursor, batch: inout PhoneHealthBatchOut, budget: inout Int,
    more: inout Bool, limit: Int
  ) async throws {
    if budget <= 0 {
      more = true
      return
    }
    let routeFirst = cursor.routeFirstMs.map {
      Date(timeIntervalSince1970: TimeInterval($0) / 1000)
    } ?? Date().addingTimeInterval(-HealthCursor.firstWindow)
    cursor.routeFirstMs = PhonePlugin.millis(routeFirst)
    let predicate = HKQuery.predicateForSamples(
      withStart: routeFirst, end: nil, options: .strictStartDate)
    let routeLimit = min(max(budget, 1), 100)
    let found = try await anchoredRead(
      HKSeriesType.workoutRoute(), predicate: predicate,
      anchor: HealthCursor.anchor(from: cursor.routeAnchor), limit: routeLimit)
    if found.samples.count >= routeLimit { more = true }
    var allProcessed = true
    for sample in found.samples {
      guard let route = sample as? HKWorkoutRoute else { continue }
      guard let workout = try await owningWorkout(of: route), !workout.isOurs else { continue }
      let rawPoints = try await routePoints(route)
      let points = Self.thin(rawPoints)
      guard !points.isEmpty else { continue }
      let w = Self.workout(workout, route: points)
      if let index = batch.workouts.firstIndex(where: {
        $0.externalId == w.externalId && $0.start == w.start && $0.end == w.end
      }) {
        batch.workouts[index] = w
      } else {
        batch.workouts.append(w)
      }
      budget -= max(1, points.count)
      if budget <= 0 {
        more = true
        allProcessed = false
        break
      }
    }
    if allProcessed, let anchor = found.anchor, let text = HealthCursor.encode(anchor) {
      cursor.routeAnchor = text
    }
  }

  /// Birth date, sex and height as Apple Health has them; nil when it has
  /// none of the three, or the person did not allow them, which HealthKit
  /// answers alike.
  private func readProfile() async -> PhoneProfileOut? {
    var out = PhoneProfileOut()
    if let held = try? healthStore.biologicalSex() {
      switch held.biologicalSex {
      case .female: out.sex = "female"
      case .male: out.sex = "male"
      default: break
      }
    }
    if let born = try? healthStore.dateOfBirthComponents(),
      let year = born.year, let month = born.month, let day = born.day
    {
      out.birthDate = String(format: "%04d-%02d-%02d", year, month, day)
    }
    if let metres = await latestHeight() {
      out.heightCm = metres * 100
    }
    return out.isEmpty ? nil : out
  }

  /// The newest height in Apple Health, in metres, however old.
  private func latestHeight() async -> Double? {
    await withCheckedContinuation { continuation in
      let newest = NSSortDescriptor(key: HKSampleSortIdentifierEndDate, ascending: false)
      let query = HKSampleQuery(
        sampleType: HKQuantityType(.height), predicate: nil, limit: 1, sortDescriptors: [newest]
      ) { _, results, _ in
        let sample = results?.first as? HKQuantitySample
        continuation.resume(returning: sample?.quantity.doubleValue(for: HKUnit.meter()))
      }
      healthStore.execute(query)
    }
  }

  /// The workout a route belongs to: a candidate overlapping its time and
  /// from the same source, confirmed by `predicateForObjects(from:)`.
  private func owningWorkout(of route: HKWorkoutRoute) async throws -> HKWorkout? {
    let predicate = HKQuery.predicateForSamples(
      withStart: route.startDate.addingTimeInterval(-300),
      end: route.endDate.addingTimeInterval(300), options: [])
    let candidates = try await samples(
      of: HKObjectType.workoutType(), predicate: predicate, limit: 10)
    let source = route.sourceRevision.source.name
    for case let workout as HKWorkout in candidates {
      guard workout.sourceRevision.source.name == source else { continue }
      let owned = try await samples(
        of: HKSeriesType.workoutRoute(),
        predicate: HKQuery.predicateForObjects(from: workout), limit: HKObjectQueryNoLimit)
      if owned.contains(where: { $0.uuid == route.uuid }) {
        return workout
      }
    }
    return nil
  }

  /// One sample query, for matching a route to its workout.
  private func samples(
    of type: HKSampleType, predicate: NSPredicate, limit: Int
  ) async throws -> [HKSample] {
    try await withCheckedThrowingContinuation { continuation in
      let query = HKSampleQuery(
        sampleType: type, predicate: predicate, limit: limit, sortDescriptors: nil
      ) { _, results, error in
        if let error {
          continuation.resume(throwing: error)
        } else {
          continuation.resume(returning: results ?? [])
        }
      }
      healthStore.execute(query)
    }
  }

  /// Accumulates a route's points across HealthKit's batches without
  /// mutating captured state in a `@Sendable` handler.
  private final class RouteCollector: @unchecked Sendable {
    private let lock = NSLock()
    private var points: [RoutePointOut] = []
    private var finished = false

    func append(_ locations: [CLLocation]?) {
      lock.lock()
      defer { lock.unlock() }
      guard !finished else { return }
      for location in locations ?? [] {
        let lat = location.coordinate.latitude
        let lon = location.coordinate.longitude
        guard lat.isFinite, lon.isFinite else { continue }
        let alt = location.altitude.isFinite ? location.altitude : nil
        points.append(
          RoutePointOut(
            at: PhonePlugin.rfc3339.string(from: location.timestamp),
            lat: lat, lon: lon, alt: alt))
      }
    }

    func finish() -> [RoutePointOut]? {
      lock.lock()
      defer { lock.unlock() }
      guard !finished else { return nil }
      finished = true
      return points
    }

    func fail() -> Bool {
      lock.lock()
      defer { lock.unlock() }
      guard !finished else { return false }
      finished = true
      return true
    }
  }

  /// Every location of a route, in batches until HealthKit says done.
  private func routePoints(_ route: HKWorkoutRoute) async throws -> [RoutePointOut] {
    try await withCheckedThrowingContinuation { continuation in
      let collector = RouteCollector()
      let query = HKWorkoutRouteQuery(route: route) { _, locations, done, error in
        if let error {
          if collector.fail() {
            continuation.resume(throwing: error)
          }
          return
        }
        collector.append(locations)
        if done, let points = collector.finish() {
          continuation.resume(returning: points)
        }
      }
      healthStore.execute(query)
    }
  }

  /// Thin points evenly, keeping both ends.
  private static func thin(_ route: [RoutePointOut]) -> [RoutePointOut] {
    if route.count <= maxPhoneRoutePoints { return route }
    let last = route.count - 1
    return (0..<maxPhoneRoutePoints).map { route[$0 * last / (maxPhoneRoutePoints - 1)] }
  }

  #if compiler(>=6.2)
    @available(iOS 26.0, *)
    private func medicationDoses(from samples: [HKSample]) async throws -> [PhoneDoseOut] {
      var lookup = try await medicationLookup()
      var doses: [PhoneDoseOut] = []
      var unresolved: [(HKMedicationDoseEvent, String)] = []
      for sample in samples {
        guard let event = sample as? HKMedicationDoseEvent,
          let status = Self.doseStatus(event)
        else { continue }
        if let info = lookup[event.medicationConceptIdentifier] {
          doses.append(Self.dose(event, info: info, status: status))
        } else {
          unresolved.append((event, status))
        }
      }
      if !unresolved.isEmpty {
        // A dose can name a medication added since the lookup: look once more.
        lookup = try await medicationLookup()
        for (event, status) in unresolved {
          guard let info = lookup[event.medicationConceptIdentifier] else {
            // Leave the anchor unadvanced rather than lose the event.
            throw HealthReadError.failed("a medication dose named a medication not in Health")
          }
          doses.append(Self.dose(event, info: info, status: status))
        }
      }
      return doses
    }

    @available(iOS 26.0, *)
    private func medicationLookup() async throws -> [HKHealthConceptIdentifier: MedicationInfo] {
      do {
        let medications = try await HKUserAnnotatedMedicationQueryDescriptor().result(
          for: healthStore)
        var lookup: [HKHealthConceptIdentifier: MedicationInfo] = [:]
        for annotated in medications {
          let concept = annotated.medication
          let name = concept.displayText
          let codes = concept.relatedCodings.map {
            PhoneCodeOut(system: $0.system, code: $0.code, display: name)
          }
          lookup[concept.identifier] = MedicationInfo(
            name: name, nickname: annotated.nickname ?? "", codes: Array(codes))
        }
        return lookup
      } catch {
        if let hk = error as? HKError, hk.code == .errorDatabaseInaccessible {
          throw HealthReadError.locked
        }
        throw error
      }
    }

    @available(iOS 26.0, *)
    private static func doseStatus(_ event: HKMedicationDoseEvent) -> String? {
      switch event.logStatus {
      case .taken:
        return "taken"
      case .skipped:
        return "skipped"
      default:
        return nil
      }
    }

    @available(iOS 26.0, *)
    private static func dose(
      _ event: HKMedicationDoseEvent, info: MedicationInfo, status: String
    ) -> PhoneDoseOut {
      PhoneDoseOut(
        name: info.name,
        nickname: info.nickname,
        codes: info.codes,
        at: rfc3339.string(from: event.startDate),
        offsetMin: offsetMinutes(event),
        scheduledAt: event.scheduledDate.map { rfc3339.string(from: $0) },
        status: status,
        amount: event.doseQuantity,
        unit: event.unit.unitString,
        source: event.sourceRevision.source.name)
    }
  #endif

  /// One anchored query: up to `limit` samples of `type` added since
  /// `anchor`, and the anchor after them.
  private func anchoredRead(
    _ type: HKSampleType, predicate: NSPredicate, anchor: HKQueryAnchor?, limit: Int
  ) async throws -> (samples: [HKSample], anchor: HKQueryAnchor?) {
    try await withCheckedThrowingContinuation { continuation in
      let query = HKAnchoredObjectQuery(
        type: type, predicate: predicate, anchor: anchor, limit: limit
      ) { _, samples, _, newAnchor, error in
        if let error {
          continuation.resume(throwing: error)
        } else {
          continuation.resume(returning: (samples: samples ?? [], anchor: newAnchor))
        }
      }
      healthStore.execute(query)
    }
  }

  // ---- one sample ------------------------------------------------------------

  private static func record(quantity sample: HKSample, id: String, unit: HKUnit, unitName: String)
    -> PhoneRecordOut?
  {
    // A unit that does not fit the type would raise, not return: checked.
    guard let sample = sample as? HKQuantitySample,
      sample.quantity.`is`(compatibleWith: unit)
    else { return nil }
    let value = sample.quantity.doubleValue(for: unit)
    guard value.isFinite else { return nil }
    var meta: Int64?
    if id == HKQuantityTypeIdentifier.insulinDelivery.rawValue,
      let reason = sample.metadata?[HKMetadataKeyInsulinDeliveryReason] as? NSNumber
    {
      // HKInsulinDeliveryReason: 1 basal, 2 bolus.
      meta = reason.int64Value
    }
    return PhoneRecordOut(
      kind: id, start: rfc3339.string(from: sample.startDate),
      end: rfc3339.string(from: sample.endDate), value: value, unit: unitName,
      source: sample.sourceRevision.source.name, offsetMin: offsetMinutes(sample), meta: meta)
  }

  private static func record(category sample: HKSample, id: String) -> PhoneRecordOut? {
    guard let sample = sample as? HKCategorySample else { return nil }
    let value = id == HKCategoryTypeIdentifier.mindfulSession.rawValue ? 0 : Double(sample.value)
    return PhoneRecordOut(
      kind: id, start: rfc3339.string(from: sample.startDate),
      end: rfc3339.string(from: sample.endDate), value: value, unit: "",
      source: sample.sourceRevision.source.name, offsetMin: offsetMinutes(sample), meta: nil)
  }

  private static func workout(_ workout: HKWorkout, route: [RoutePointOut] = [])
    -> PhoneWorkoutOut
  {
    let kilocalorie = HKUnit.kilocalorie()
    let active = sum(workout, .activeEnergyBurned, kilocalorie)
    let basal = sum(workout, .basalEnergyBurned, kilocalorie)
    var total: Double?
    if let active, let basal { total = active + basal }
    // The distance is under the type the activity counts in.
    let distanceTypes: [HKQuantityTypeIdentifier] = [
      .distanceWalkingRunning, .distanceCycling, .distanceSwimming, .distanceWheelchair,
      .distanceDownhillSnowSports,
    ]
    var distance: Double?
    for distanceType in distanceTypes {
      if let metres = sum(workout, distanceType, HKUnit.meter()) {
        distance = metres
        break
      }
    }
    let bpm = HKUnit.count().unitDivided(by: HKUnit.minute())
    let heart = workout.statistics(for: HKQuantityType(.heartRate))
    let raw = workout.workoutActivityType.rawValue
    let elevation = (workout.metadata?[HKMetadataKeyElevationAscended] as? HKQuantity)
      .flatMap { value($0, HKUnit.meter()) }
    return PhoneWorkoutOut(
      activity: String(raw),
      name: workoutNames[raw] ?? "",
      start: rfc3339.string(from: workout.startDate),
      end: rfc3339.string(from: workout.endDate),
      offsetMin: offsetMinutes(workout),
      activeEnergyKcal: active,
      totalEnergyKcal: total,
      distanceM: distance,
      elevationUpM: elevation,
      route: route,
      avgHr: value(heart?.averageQuantity(), bpm),
      maxHr: value(heart?.maximumQuantity(), bpm),
      indoor: (workout.metadata?[HKMetadataKeyIndoorWorkout] as? NSNumber)?.boolValue,
      source: workout.sourceRevision.source.name,
      externalId: workout.uuid.uuidString)
  }

  /// A workout's total of one quantity, or nil when it has none.
  private static func sum(_ workout: HKWorkout, _ id: HKQuantityTypeIdentifier, _ unit: HKUnit)
    -> Double?
  {
    value(workout.statistics(for: HKQuantityType(id))?.sumQuantity(), unit)
  }

  private static func value(_ quantity: HKQuantity?, _ unit: HKUnit) -> Double? {
    guard let quantity, quantity.`is`(compatibleWith: unit) else { return nil }
    let value = quantity.doubleValue(for: unit)
    return value.isFinite ? value : nil
  }

  /// The UTC offset where the sample was taken, in minutes: from the time
  /// zone the writer recorded with it when it did, else the phone's own.
  private static func offsetMinutes(_ sample: HKSample) -> Int {
    let recorded = (sample.metadata?[HKMetadataKeyTimeZone] as? String).flatMap {
      TimeZone(identifier: $0)
    }
    return (recorded ?? TimeZone.current).secondsFromGMT(for: sample.startDate) / 60
  }

  /// HKWorkoutActivityType's raw values, in words, for the workouts the
  /// computer has no activity of its own for (it files those as Other,
  /// named). Raw values rather than the enum's cases, so that a type an
  /// older SDK does not know is still named.
  static let workoutNames: [UInt: String] = [
    1: "American football", 2: "Archery", 3: "Australian football", 4: "Badminton",
    5: "Baseball", 6: "Basketball", 7: "Bowling", 8: "Boxing", 9: "Climbing", 10: "Cricket",
    11: "Cross training", 12: "Curling", 13: "Cycling", 14: "Dance",
    15: "Dance-inspired training", 16: "Elliptical", 17: "Equestrian sports", 18: "Fencing",
    19: "Fishing", 20: "Functional strength training", 21: "Golf", 22: "Gymnastics",
    23: "Handball", 24: "Hiking", 25: "Hockey", 26: "Hunting", 27: "Lacrosse",
    28: "Martial arts", 29: "Mind and body", 30: "Mixed metabolic cardio training",
    31: "Paddle sports", 32: "Play", 33: "Preparation and recovery", 34: "Racquetball",
    35: "Rowing", 36: "Rugby", 37: "Running", 38: "Sailing", 39: "Skating", 40: "Snow sports",
    41: "Football", 42: "Softball", 43: "Squash", 44: "Stair climbing", 45: "Surfing",
    46: "Swimming", 47: "Table tennis", 48: "Tennis", 49: "Track and field",
    50: "Strength training", 51: "Volleyball", 52: "Walking", 53: "Water fitness",
    54: "Water polo", 55: "Water sports", 56: "Wrestling", 57: "Yoga", 58: "Barre",
    59: "Core training", 60: "Cross-country skiing", 61: "Downhill skiing", 62: "Flexibility",
    63: "High-intensity interval training", 64: "Jump rope", 65: "Kickboxing", 66: "Pilates",
    67: "Snowboarding", 68: "Stairs", 69: "Step training", 70: "Wheelchair walk pace",
    71: "Wheelchair run pace", 72: "Tai chi", 73: "Mixed cardio", 74: "Hand cycling",
    75: "Disc sports", 76: "Fitness gaming", 77: "Cardio dance", 78: "Social dance",
    79: "Pickleball", 80: "Cooldown", 82: "Swim, bike, run", 83: "Transition",
    84: "Underwater diving", 3000: "Workout",
  ]

  // ---- permission --------------------------------------------------------------

  static let healthMoreToChoose =
    "Apple Health has new kinds of data Jatayu can read: choose what it may read."

  /// May Health be read, as far as anyone can tell, and a sentence when the
  /// person has something new to choose. HealthKit never says what may be
  /// read -- a refusal looks like no data -- only whether asking again
  /// would show the person anything. So it may be read once the person has
  /// been asked at all: a type added since (iOS 17's time in daylight, or
  /// one a later version of the app reads) makes asking again worth it, but
  /// stops none of what was allowed, which goes on being read meanwhile.
  func healthAccess() async -> (permitted: Bool, note: String?) {
    let status = await healthRequestStatus()
    if status == .unnecessary {
      // Every type has been asked about, so Health has been asked: learnt
      // again here after `healthReset` forgot it.
      HealthAsked.remember()
      return (true, nil)
    }
    guard HealthAsked.known else { return (false, nil) }
    return (true, status == .shouldRequest ? Self.healthMoreToChoose : nil)
  }

  /// Whether asking for every type read would show the person anything;
  /// nil when HealthKit could not say.
  private func healthRequestStatus() async -> HKAuthorizationRequestStatus? {
    await withCheckedContinuation {
      (continuation: CheckedContinuation<HKAuthorizationRequestStatus?, Never>) in
      healthStore.getRequestStatusForAuthorization(toShare: [], read: HealthTypes.readSet) {
        status, error in
        continuation.resume(returning: error == nil ? status : nil)
      }
    }
  }
}

/// Whether Health has been asked on this phone, once at least: kept in the
/// app's own defaults, as the cursor is. HealthKit remembers the person's
/// answers for as long as the app is installed, and so do these defaults.
enum HealthAsked {
  private static let defaultsKey = "app.jatayu.phone.health.asked"

  static var known: Bool { UserDefaults.standard.bool(forKey: defaultsKey) }

  static func remember() {
    UserDefaults.standard.set(true, forKey: defaultsKey)
  }

  static func forget() {
    UserDefaults.standard.removeObject(forKey: defaultsKey)
  }
}

/// Whether medications have been asked for on this phone (per-object
/// authorization; HealthKit does not say what was chosen).
enum HealthMedicationsAsked {
  private static let defaultsKey = "app.jatayu.phone.health.medicationsAsked"

  static var known: Bool { UserDefaults.standard.bool(forKey: defaultsKey) }

  static func remember() {
    UserDefaults.standard.set(true, forKey: defaultsKey)
  }

  static func forget() {
    UserDefaults.standard.removeObject(forKey: defaultsKey)
  }
}
