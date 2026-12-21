// HealthKit background delivery: a single observer query over a few
// low-volume types wakes the app when new health data arrives, and the same
// background pass syncs everything. Enabled only while the person has remote
// Health sync on; the flag is kept in defaults because Rust is not running
// when HealthKit launches the app in the background.

import Foundation
import HealthKit
import UIKit

final class HealthBackground {
  static let shared = HealthBackground()
  private static let defaultsKey = "app.jatayu.phone.health.background"

  private let lock = NSLock()
  private var queries: [HKObserverQuery] = []
  private var store: HKHealthStore?

  static var isEnabled: Bool {
    UserDefaults.standard.bool(forKey: defaultsKey)
  }

  private var enabled: Bool { Self.isEnabled }

  /// Start at launch: if observers were enabled last time, register them
  /// again (HealthKit launches the app for them before Rust runs).
  func start(healthStore: HKHealthStore) {
    store = healthStore
    if enabled { enable(healthStore) }
  }

  func setEnabled(_ on: Bool, healthStore: HKHealthStore) {
    store = healthStore
    UserDefaults.standard.set(on, forKey: Self.defaultsKey)
    if on {
      enable(healthStore)
    } else {
      disable()
    }
  }

  private func observedTypes() -> [HKSampleType] {
    var types: [HKSampleType] = [
      HKObjectType.workoutType(),
      HKCategoryType(.sleepAnalysis),
      HKQuantityType(.bodyMass),
    ]
    #if compiler(>=6.2)
      if #available(iOS 26.0, *) {
        types.append(HKObjectType.medicationDoseEventType())
      }
    #endif
    return types
  }

  private func enable(_ healthStore: HKHealthStore) {
    lock.lock()
    if !queries.isEmpty {
      lock.unlock()
      return
    }
    let types = observedTypes()
    let descriptors = types.map { HKQueryDescriptor(sampleType: $0, predicate: nil) }
    let query = HKObserverQuery(queryDescriptors: descriptors) {
      [weak self] _, _, completion, error in
      guard error == nil, self?.enabled == true else {
        completion()
        return
      }
      BackgroundWork.shared.requestHealthPass(completion: completion)
    }
    healthStore.execute(query)
    queries = [query]
    for type in types {
      healthStore.enableBackgroundDelivery(for: type, frequency: .hourly) { ok, error in
        if !ok || error != nil {
          NSLog(
            "Jatayu: Health background delivery for %@ could not be enabled: %@",
            type.identifier, String(describing: error))
        }
      }
    }
    lock.unlock()
  }

  private func disable() {
    lock.lock()
    let held = queries
    queries = []
    let healthStore = store
    lock.unlock()
    guard let healthStore else { return }
    for query in held { healthStore.stop(query) }
    healthStore.disableAllBackgroundDelivery { _, _ in }
  }
}
