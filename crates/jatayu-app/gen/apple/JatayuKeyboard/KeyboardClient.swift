// The keyboard's own client: pinned HTTPS commands and a dictation
// WebSocket, authenticated with the keyboard-only token kept in the App
// Group's keychain. It knows nothing of Tauri or the vault's other APIs.

import Foundation
import CryptoKit

struct KeyboardError: Error {
  let code: String
  let message: String
}

/// One JSON object from `/v1/call/{name}` or a dictation event.
typealias JSONMap = [String: Any]

final class KeyboardClient: NSObject, URLSessionDelegate, URLSessionTaskDelegate, URLSessionWebSocketDelegate {
  static let protocolVersion = "5"
  static let minProtocolVersion = "5"
  let config: KeyboardShared.Config
  let token: String
  let callbackQueue = DispatchQueue.main
  private var session: URLSession!

  init(config: KeyboardShared.Config, token: String) {
    self.config = config
    self.token = token
    super.init()
    let configuration = URLSessionConfiguration.ephemeral
    configuration.timeoutIntervalForRequest = 60
    configuration.timeoutIntervalForResource = 3600
    configuration.waitsForConnectivity = false
    self.session = URLSession(configuration: configuration, delegate: self, delegateQueue: nil)
  }

  private func isPinned(_ trust: SecTrust) -> Bool {
    let pin = config.fingerprint.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
    if pin.isEmpty { return true }
    guard let chain = SecTrustCopyCertificateChain(trust) as? [SecCertificate],
          let leaf = chain.first else { return false }
    let data = SecCertificateCopyData(leaf) as Data
    let digest = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    return digest == pin
  }

  private func answer(challenge: URLAuthenticationChallenge, completion: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
    guard challenge.protectionSpace.authenticationMethod == NSURLAuthenticationMethodServerTrust,
          let trust = challenge.protectionSpace.serverTrust else {
      completion(.performDefaultHandling, nil)
      return
    }
    if config.fingerprint.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
      completion(.performDefaultHandling, nil)
      return
    }
    if isPinned(trust) {
      completion(.useCredential, URLCredential(trust: trust))
    } else {
      completion(.cancelAuthenticationChallenge, nil)
    }
  }

  func urlSession(_ session: URLSession, didReceive challenge: URLAuthenticationChallenge,
                  completionHandler: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
    answer(challenge: challenge, completion: completionHandler)
  }

  func urlSession(_ session: URLSession, task: URLSessionTask, didReceive challenge: URLAuthenticationChallenge,
                  completionHandler: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
    answer(challenge: challenge, completion: completionHandler)
  }

  private func authorize(_ request: inout URLRequest) {
    request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
    request.setValue(KeyboardClient.protocolVersion, forHTTPHeaderField: "X-Jatayu-Protocol")
    request.setValue(KeyboardClient.minProtocolVersion, forHTTPHeaderField: "X-Jatayu-Min-Protocol")
    request.setValue(config.deviceId, forHTTPHeaderField: "X-Jatayu-Client")
  }

  private func parseError(_ data: Data, status: Int) -> KeyboardError {
    if let object = try? JSONSerialization.jsonObject(with: data) as? JSONMap {
      let code = (object["code"] as? String).flatMap { $0.isEmpty ? nil : $0 }
        ?? (status == 401 ? "unauthorized" : "http")
      let message = (object["message"] as? String).flatMap { $0.isEmpty ? nil : $0 }
        ?? "The computer answered \(status)"
      return KeyboardError(code: code, message: message)
    }
    return KeyboardError(code: status == 401 ? "unauthorized" : "http",
                         message: "The computer answered \(status)")
  }

  /// One command through `/v1/call/{name}`.
  func call(_ name: String, args: JSONMap, timeout: TimeInterval = 70) async throws -> JSONMap {
    guard let url = URL(string: "https://\(config.host)/v1/call/\(name)") else {
      throw KeyboardError(code: "network", message: "The keyboard's connection is not valid")
    }
    var request = URLRequest(url: url)
    request.httpMethod = "POST"
    request.timeoutInterval = timeout
    request.setValue("application/json; charset=utf-8", forHTTPHeaderField: "Content-Type")
    request.setValue(UUID().uuidString, forHTTPHeaderField: "X-Jatayu-Request")
    authorize(&request)
    request.httpBody = try JSONSerialization.data(withJSONObject: args)
    let configuration = URLSessionConfiguration.ephemeral
    configuration.timeoutIntervalForRequest = timeout
    configuration.timeoutIntervalForResource = timeout
    configuration.waitsForConnectivity = false
    let quick = URLSession(configuration: configuration, delegate: self, delegateQueue: nil)
    defer { quick.finishTasksAndInvalidate() }
    do {
      let (data, response) = try await quick.data(for: request)
      let status = (response as? HTTPURLResponse)?.statusCode ?? 0
      guard (200..<300).contains(status) else { throw parseError(data, status: status) }
      if data.isEmpty { return [:] }
      return (try JSONSerialization.jsonObject(with: data) as? JSONMap) ?? [:]
    } catch let error as KeyboardError {
      throw error
    } catch {
      throw KeyboardError(code: "network", message: error.localizedDescription)
    }
  }

  /// A quick authenticated check when the keyboard appears.
  func ping() async throws {
    _ = try await call("list_tools", args: [:], timeout: 5)
  }

  func openDictation(listener: KeyboardDictationListener) -> KeyboardDictation? {
    guard let url = URL(string: "wss://\(config.host)/v1/dictation") else { return nil }
    var request = URLRequest(url: url)
    authorize(&request)
    let task = session.webSocketTask(with: request)
    let dictation = KeyboardDictation(task: task, listener: listener)
    dictation.open()
    return dictation
  }

  func close() {
    session.invalidateAndCancel()
  }

  deinit {
    session.invalidateAndCancel()
  }
}

protocol KeyboardDictationListener: AnyObject {
  func dictationHeard(_ text: String)
  func dictationEnded(text: String, reason: String)
  func dictationFailed(message: String, code: String)
}

/// One `/v1/dictation` session: open, 16 kHz mono i16 frames in, JSON events back.
final class KeyboardDictation {
  private let task: URLSessionWebSocketTask
  private weak var listener: KeyboardDictationListener?
  private var closed = false
  private var opened = false

  init(task: URLSessionWebSocketTask, listener: KeyboardDictationListener) {
    self.task = task
    self.listener = listener
  }

  func open() {
    task.resume()
    task.send(.string("{\"type\":\"open\"}")) { [weak self] error in
      if let error { self?.fail("The connection could not be opened: \(error.localizedDescription)", code: "network") }
    }
    receive()
  }

  private func receive() {
    task.receive { [weak self] result in
      guard let self else { return }
      switch result {
      case .failure(let error):
        if !self.closed {
          self.fail(error.localizedDescription, code: "network")
        }
      case .success(let message):
        switch message {
        case .string(let text):
          self.handle(text)
        case .data(let data):
          if let text = String(data: data, encoding: .utf8) { self.handle(text) }
        @unknown default:
          break
        }
        if !self.closed { self.receive() }
      }
    }
  }

  private func fail(_ message: String, code: String) {
    if closed { return }
    closed = true
    DispatchQueue.main.async { [weak self] in
      self?.listener?.dictationFailed(message: message, code: code)
    }
  }

  private func handle(_ text: String) {
    guard let data = text.data(using: .utf8),
          let message = try? JSONSerialization.jsonObject(with: data) as? JSONMap else { return }
    let type = message["type"] as? String ?? ""
    switch type {
    case "opened":
      opened = true
    case "failed":
      fail(message["message"] as? String ?? "Dictation could not start",
           code: message["code"] as? String ?? "failed")
    case "event":
      guard let event = message["event"] as? JSONMap else { return }
      switch event["type"] as? String ?? "" {
      case "heard":
        let heard = event["text"] as? String ?? ""
        DispatchQueue.main.async { [weak self] in self?.listener?.dictationHeard(heard) }
      case "ended":
        closed = true
        let heard = event["text"] as? String ?? ""
        let reason = event["reason"] as? String ?? "stopped"
        DispatchQueue.main.async { [weak self] in
          self?.listener?.dictationEnded(text: heard, reason: reason)
        }
      default:
        break
      }
    default:
      break
    }
  }

  /// 16 kHz mono samples, tag byte 0, little-endian i16.
  func send(samples: [Int16]) {
    if closed || samples.isEmpty { return }
    var bytes = Data(capacity: 1 + samples.count * 2)
    // Audio heard before the session opened is backlog (tag 1): the server
    // listens to it without letting it make the silence timer end the session.
    bytes.append(opened ? 0 : 1)
    for sample in samples {
      let value = UInt16(bitPattern: sample)
      bytes.append(UInt8(value & 0xff))
      bytes.append(UInt8((value >> 8) & 0xff))
    }
    task.send(.data(bytes)) { _ in }
  }

  func stop() {
    if closed { return }
    task.send(.string("{\"type\":\"stop\"}")) { _ in }
  }

  func cancel() {
    if closed { return }
    closed = true
    task.send(.string("{\"type\":\"cancel\"}")) { _ in }
    task.cancel(with: .normalClosure, reason: nil)
  }
}
