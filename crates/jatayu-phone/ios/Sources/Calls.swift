// Calls from the assistant: the phone rings, as for any call.
//
// The computer rings an iPhone with a PushKit VoIP push (through the relay,
// sealed, or straight to Apple with the person's own key, readable). iOS
// starts the app for it, and the app must report a call to CallKit at once:
// one that receives a VoIP push and does not is terminated, and iOS stops
// delivering the pushes after a few such. So every push reports a call, even
// one that cannot be read, which is then ended as failed in the same breath.
//
// CallKit draws the ringing screen, "Jatayu" as the caller, on the lock
// screen too. Answering or ending is sent through the channel of
// `watchCalls` as `{"action": "answer" | "end", "call": id}`; when nothing is
// watching (the app was started by the ring) the last one is kept for
// `takeCallAction`. The voice itself is not here: the shell starts voice mode
// when it hears `answer`, and that engine sets up the shared audio session
// itself, so nothing here touches it.

import AVFoundation
import CallKit
import Foundation
import PushKit
import Tauri

/// What goes through the channel and out of `takeCallAction`:
/// `{"action": "answer" | "end", "call": "<call id>"}`.
struct CallActionOut: Encodable {
  let action: String
  let call: String
}

final class Calls: NSObject, PKPushRegistryDelegate, CXProviderDelegate {
  static let shared = Calls()

  /// How long a call rings before it is ended as unanswered.
  static let ringSeconds: TimeInterval = 45

  private let lock = NSLock()
  private var registry: PKPushRegistry?
  private var provider: CXProvider?
  private let controller = CXCallController()

  private var voipToken: String?
  private var channel: Channel?
  private var pending: CallActionOut?

  /// Each ringing or answered call: the computer's id and CallKit's UUID.
  private var uuidOfCall: [String: UUID] = [:]
  private var callOfUUID: [UUID: String] = [:]
  /// Calls that were answered, whose ring is therefore not to time out.
  private var answered: Set<UUID> = []
  /// Calls the app itself ended, whose end is not to be reported back.
  private var endedByApp: Set<UUID> = []

  // ---- starting ---------------------------------------------------------------

  /// Register for VoIP pushes and set CallKit up. Once is enough, and it must
  /// be early: iOS delivers a push that started the app as soon as there is a
  /// registry with its delegate.
  func start() {
    lock.lock()
    if registry != nil {
      lock.unlock()
      return
    }
    let configuration = CXProviderConfiguration()
    configuration.supportsVideo = false
    configuration.maximumCallGroups = 1
    configuration.maximumCallsPerCallGroup = 1
    configuration.supportedHandleTypes = [.generic]
    configuration.includesCallsInRecents = true
    let provider = CXProvider(configuration: configuration)
    provider.setDelegate(self, queue: .main)
    self.provider = provider
    let registry = PKPushRegistry(queue: .main)
    registry.delegate = self
    self.registry = registry
    lock.unlock()
    registry.desiredPushTypes = [.voIP]
  }

  // ---- the token -----------------------------------------------------------------

  /// The VoIP token, waiting up to `seconds` for PushKit to give one.
  func token(waiting seconds: Double) async -> String? {
    start()
    let deadline = Date().addingTimeInterval(seconds)
    while true {
      lock.lock()
      let token = voipToken
      lock.unlock()
      if let token { return token }
      if Date() >= deadline { return nil }
      try? await Task.sleep(nanoseconds: 250_000_000)
    }
  }

  func pushRegistry(
    _ registry: PKPushRegistry, didUpdate pushCredentials: PKPushCredentials,
    for type: PKPushType
  ) {
    guard type == .voIP else { return }
    let hex = pushCredentials.token.map { String(format: "%02x", $0) }.joined()
    lock.lock()
    voipToken = hex
    lock.unlock()
  }

  func pushRegistry(
    _ registry: PKPushRegistry, didInvalidatePushTokenFor type: PKPushType
  ) {
    guard type == .voIP else { return }
    lock.lock()
    voipToken = nil
    lock.unlock()
  }

  // ---- a push arrives --------------------------------------------------------------

  func pushRegistry(
    _ registry: PKPushRegistry, didReceiveIncomingPushWith payload: PKPushPayload,
    for type: PKPushType, completion: @escaping () -> Void
  ) {
    guard type == .voIP else {
      completion()
      return
    }
    let words = Self.words(in: payload.dictionaryPayload)
    let call = words?["call"] as? String
    let title = (words?["title"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? "Jatayu"
    let uuid = UUID()
    let usable = call.map { !$0.isEmpty } ?? false

    let update = CXCallUpdate()
    update.remoteHandle = CXHandle(type: .generic, value: "Jatayu")
    update.localizedCallerName = title
    update.hasVideo = false
    update.supportsHolding = false
    update.supportsGrouping = false
    update.supportsUngrouping = false
    update.supportsDTMF = false

    if usable, let call {
      lock.lock()
      // A second ring for the same call replaces the first.
      let older = uuidOfCall[call]
      uuidOfCall[call] = uuid
      callOfUUID[uuid] = call
      lock.unlock()
      if let older { forget(older, ending: true) }
    }

    lock.lock()
    let provider = self.provider
    lock.unlock()
    guard let provider else {
      completion()
      return
    }
    provider.reportNewIncomingCall(with: uuid, update: update) { [weak self] error in
      guard let self else {
        completion()
        return
      }
      if error != nil || !usable {
        // CallKit declined it (do not disturb, a call already going) or there
        // is nothing to answer: it has been reported, so end it.
        self.forget(uuid, ending: false)
        provider.reportCall(with: uuid, endedAt: Date(), reason: .failed)
      } else {
        self.scheduleTimeout(uuid)
      }
      completion()
    }
  }

  /// The push's own words: opened when sealed, else the dictionary itself.
  private static func words(in dictionary: [AnyHashable: Any]) -> [String: Any]? {
    guard let inner = dictionary["jatayu"] as? [String: Any] else { return nil }
    guard let sealed = inner["sealed"] as? String else { return inner }
    guard let keys = try? Sealed.load(), let message = Sealed.fromBase64url(sealed),
      let data = try? Sealed.open(message, with: keys),
      let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
    else {
      NSLog("Jatayu: a call push could not be opened")
      return nil
    }
    return object
  }

  /// End the ring as unanswered when nobody has picked up by then.
  private func scheduleTimeout(_ uuid: UUID) {
    DispatchQueue.main.asyncAfter(deadline: .now() + Self.ringSeconds) { [weak self] in
      guard let self else { return }
      self.lock.lock()
      let ringing = self.callOfUUID[uuid] != nil && !self.answered.contains(uuid)
      self.lock.unlock()
      guard ringing else { return }
      self.forget(uuid, ending: false)
      self.provider?.reportCall(with: uuid, endedAt: Date(), reason: .unanswered)
    }
  }

  /// Drop what is kept of a call. `ending`: also tell CallKit, quietly.
  private func forget(_ uuid: UUID, ending: Bool) {
    lock.lock()
    if let call = callOfUUID.removeValue(forKey: uuid), uuidOfCall[call] == uuid {
      uuidOfCall.removeValue(forKey: call)
    }
    answered.remove(uuid)
    if ending { endedByApp.insert(uuid) }
    lock.unlock()
    if ending {
      controller.request(CXTransaction(action: CXEndCallAction(call: uuid))) { _ in }
    }
  }

  // ---- ending from the app -------------------------------------------------------------

  /// End the call's ringing or call screen. Unknown ids are ignored; the end
  /// is not reported back, as only the person's own ends are.
  func endCall(_ call: String) {
    lock.lock()
    let uuid = uuidOfCall[call]
    if let uuid { endedByApp.insert(uuid) }
    lock.unlock()
    guard let uuid else { return }
    controller.request(CXTransaction(action: CXEndCallAction(call: uuid))) { [weak self] error in
      guard let self, error != nil else { return }
      // CallKit no longer knew it: nothing more will come.
      self.lock.lock()
      self.endedByApp.remove(uuid)
      if let call = self.callOfUUID.removeValue(forKey: uuid) {
        self.uuidOfCall.removeValue(forKey: call)
      }
      self.answered.remove(uuid)
      self.lock.unlock()
    }
  }

  // ---- watching ---------------------------------------------------------------------------

  /// Send answers and ends through `channel` from now on, replacing any
  /// earlier one, and the one that waited at once.
  func watch(_ channel: Channel) {
    lock.lock()
    self.channel = channel
    let waiting = pending
    pending = nil
    lock.unlock()
    if let waiting { _ = try? channel.send(waiting) }
  }

  /// The action that came while nothing watched, once.
  func takePending() -> CallActionOut? {
    lock.lock()
    defer { lock.unlock() }
    let action = pending
    pending = nil
    return action
  }

  private func emit(_ action: CallActionOut) {
    lock.lock()
    let channel = self.channel
    if channel == nil { pending = action }
    lock.unlock()
    if let channel {
      do {
        try channel.send(action)
      } catch {
        lock.lock()
        pending = action
        lock.unlock()
      }
    }
  }

  // ---- CXProviderDelegate ---------------------------------------------------------------

  func providerDidReset(_ provider: CXProvider) {
    lock.lock()
    uuidOfCall = [:]
    callOfUUID = [:]
    answered = []
    endedByApp = []
    lock.unlock()
  }

  func provider(_ provider: CXProvider, perform action: CXAnswerCallAction) {
    lock.lock()
    let call = callOfUUID[action.callUUID]
    if call != nil { answered.insert(action.callUUID) }
    lock.unlock()
    action.fulfill()
    if let call { emit(CallActionOut(action: "answer", call: call)) }
  }

  func provider(_ provider: CXProvider, perform action: CXEndCallAction) {
    lock.lock()
    let byApp = endedByApp.remove(action.callUUID) != nil
    var call: String?
    if let found = callOfUUID.removeValue(forKey: action.callUUID) {
      call = found
      if uuidOfCall[found] == action.callUUID { uuidOfCall.removeValue(forKey: found) }
    }
    answered.remove(action.callUUID)
    lock.unlock()
    action.fulfill()
    if !byApp, let call { emit(CallActionOut(action: "end", call: call)) }
  }

  func provider(_ provider: CXProvider, didActivate audioSession: AVAudioSession) {
    // The voice engine configures and uses the audio session itself.
    NSLog("Jatayu: call audio session activated")
  }

  func provider(_ provider: CXProvider, didDeactivate audioSession: AVAudioSession) {
    NSLog("Jatayu: call audio session deactivated")
  }
}
