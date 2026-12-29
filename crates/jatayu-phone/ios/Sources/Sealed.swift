// What the computer seals for this iPhone, and the key it is sealed with.
//
// A push through the relay (docs/relay.md) is sealed as a browser's is --
// RFC 8291's `aes128gcm` -- so that neither the relay nor Apple can read it.
// The app makes the key and gives the computer its public half; the
// `NotificationService` extension opens each push before iOS shows it. This
// file is compiled into both (gen/apple/project.yml), so it uses nothing of
// the plugin's.
//
// The key is kept in the keychain, in the App Group both belong to, readable
// once the phone has been unlocked after a restart: a notification must open
// while the phone is locked.

import CryptoKit
import Foundation
import Security

enum Sealed {
  /// The App Group of the app and its extensions.
  static let appGroup = "group.app.jatayu.Jatayu"

  private static let service = "app.jatayu.push"
  private static let account = "sealed"
  private static let hideKey = "hideNotificationWords"
  private static let secretLength = 16

  /// The private key, and the secret that goes with it.
  struct Keys {
    let key: P256.KeyAgreement.PrivateKey
    let secret: Data

    var p256dh: String { Sealed.base64url(key.publicKey.x963Representation) }
    var auth: String { Sealed.base64url(secret) }
  }

  /// What a push says once it is open.
  struct Words: Decodable {
    let title: String
    let body: String?
    let thread: String?
    let url: String?
  }

  enum Failure: Error {
    case malformed
    case keychain(OSStatus)
  }

  // ---- what is said in place of words ---------------------------------------------

  // No notification is left with an empty body, which iOS may answer by showing
  // the relay's own sentence. Each of these has one cause, so that a vague
  // notification says which it was (docs/relay.md).

  /// The title where the words are not shown.
  static let plainTitle = "Jatayu"
  /// The phone is set to hide the words.
  static let hiddenWords = "Something new in Jatayu."
  /// The words are private, or there were none.
  static let openWords = "Open Jatayu to read this."
  /// What was sealed could not be opened, or nothing was.
  static let unreadableWords = "Open Jatayu to see what this is."

  /// `body` as it is shown: itself, or where to read it when it is blank.
  static func shownBody(_ body: String?) -> String {
    guard let body, !body.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
      return openWords
    }
    return body
  }

  // ---- what the person chose ------------------------------------------------------

  /// Show only that there is something. The computer leaves the words out too
  /// once it has been told; this holds from the moment it is chosen.
  static var hidesWords: Bool {
    get { UserDefaults(suiteName: appGroup)?.bool(forKey: hideKey) ?? false }
    set { UserDefaults(suiteName: appGroup)?.set(newValue, forKey: hideKey) }
  }

  // ---- the key ---------------------------------------------------------------------

  private static var item: [String: Any] {
    [
      kSecClass as String: kSecClassGenericPassword,
      kSecAttrService as String: service,
      kSecAttrAccount as String: account,
      kSecAttrAccessGroup as String: appGroup,
      kSecUseDataProtectionKeychain as String: true,
    ]
  }

  /// The keys, or nil when there are none yet. Throws when there may be some
  /// that cannot be read now, so that nobody makes new ones over them.
  static func load() throws -> Keys? {
    var query = item
    query[kSecReturnData as String] = true
    var found: CFTypeRef?
    let status = SecItemCopyMatching(query as CFDictionary, &found)
    if status == errSecItemNotFound { return nil }
    guard status == errSecSuccess, let data = found as? Data else {
      throw Failure.keychain(status)
    }
    guard data.count == 32 + secretLength,
      let key = try? P256.KeyAgreement.PrivateKey(rawRepresentation: data.prefix(32))
    else { throw Failure.malformed }
    return Keys(key: key, secret: Data(data.suffix(secretLength)))
  }

  /// The keys, made now if there are none.
  static func loadOrMake() throws -> Keys {
    if let keys = try load() { return keys }
    let key = P256.KeyAgreement.PrivateKey()
    let secret = SymmetricKey(size: .bits128).withUnsafeBytes { Data($0) }
    var new = item
    new[kSecValueData as String] = key.rawRepresentation + secret
    new[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
    let status = SecItemAdd(new as CFDictionary, nil)
    if status == errSecDuplicateItem, let keys = try load() { return keys }
    guard status == errSecSuccess else { throw Failure.keychain(status) }
    return Keys(key: key, secret: secret)
  }

  // ---- opening ----------------------------------------------------------------------

  /// Open one message: RFC 8291, section 3.4, and RFC 8188, with the single
  /// record every push is.
  static func open(_ message: Data, with keys: Keys) throws -> Data {
    let message = Data(message)
    // Salt (16), record size (4), the length of the sender's key (1) and the key.
    let header = 16 + 4 + 1 + 65
    guard message.count > header + 16, message[20] == 65 else { throw Failure.malformed }
    let salt = message[0..<16]
    let senderBytes = message[21..<header]
    let sender = try P256.KeyAgreement.PublicKey(x963Representation: senderBytes)
    let agreed = try keys.key.sharedSecretFromKeyAgreement(with: sender)

    let info =
      Data("WebPush: info\0".utf8) + keys.key.publicKey.x963Representation + senderBytes
    let ikm = agreed.hkdfDerivedSymmetricKey(
      using: SHA256.self, salt: keys.secret, sharedInfo: info, outputByteCount: 32)
    func derive(_ name: String, _ length: Int) -> SymmetricKey {
      HKDF<SHA256>.deriveKey(
        inputKeyMaterial: ikm, salt: salt, info: Data("Content-Encoding: \(name)\0".utf8),
        outputByteCount: length)
    }
    let nonce = derive("nonce", 12).withUnsafeBytes { Data($0) }
    let record = message[header...]
    let box = try AES.GCM.SealedBox(
      nonce: AES.GCM.Nonce(data: nonce), ciphertext: record.dropLast(16), tag: record.suffix(16))
    let padded = try AES.GCM.open(box, using: derive("aes128gcm", 16))
    // The text, then 2 for the last record, then zeros.
    guard let end = padded.lastIndex(where: { $0 != 0 }), padded[end] == 2 else {
      throw Failure.malformed
    }
    return Data(padded[padded.startIndex..<end])
  }

  /// The words in a push's `sealed`.
  static func words(in sealed: String, with keys: Keys) throws -> Words {
    guard let message = fromBase64url(sealed) else { throw Failure.malformed }
    return try JSONDecoder().decode(Words.self, from: open(message, with: keys))
  }

  static func base64url(_ data: Data) -> String {
    data.base64EncodedString()
      .replacingOccurrences(of: "+", with: "-")
      .replacingOccurrences(of: "/", with: "_")
      .replacingOccurrences(of: "=", with: "")
  }

  static func fromBase64url(_ text: String) -> Data? {
    var base64 = text.replacingOccurrences(of: "-", with: "+")
      .replacingOccurrences(of: "_", with: "/")
    base64 += String(repeating: "=", count: (4 - base64.count % 4) % 4)
    return Data(base64Encoded: base64)
  }
}
