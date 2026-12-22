// The keyboard's connection details, in the one place both the app and the
// JatayuKeyboard extension can read them, their App Group: its defaults for
// where the vault is and how its certificate is pinned, its keychain for the
// keyboard-only token. It imports no Tauri, so the extension can compile it
// too.

import Foundation
import Security

enum KeyboardShared {
  static let appGroup = "group.app.jatayu.Jatayu"
  static let configKey = "keyboardConfig"
  static let keychainService = "app.jatayu.Jatayu.keyboard"
  static let keychainAccount = "keyboardToken"

  struct Config: Codable, Equatable {
    var host: String
    var fingerprint: String
    var name: String
    var user: String
    var deviceId: String
    var connectionId: String

    enum CodingKeys: String, CodingKey {
      case host, fingerprint, name, user
      case deviceId, connectionId
    }

    init(
      host: String, fingerprint: String, name: String, user: String, deviceId: String,
      connectionId: String
    ) {
      self.host = host
      self.fingerprint = fingerprint
      self.name = name
      self.user = user
      self.deviceId = deviceId
      self.connectionId = connectionId
    }

    init(from decoder: Decoder) throws {
      let c = try decoder.container(keyedBy: CodingKeys.self)
      host = try c.decodeIfPresent(String.self, forKey: .host) ?? ""
      fingerprint = try c.decodeIfPresent(String.self, forKey: .fingerprint) ?? ""
      name = try c.decodeIfPresent(String.self, forKey: .name) ?? ""
      user = try c.decodeIfPresent(String.self, forKey: .user) ?? ""
      deviceId = try c.decodeIfPresent(String.self, forKey: .deviceId) ?? ""
      connectionId = try c.decodeIfPresent(String.self, forKey: .connectionId) ?? ""
    }
  }

  static var defaults: UserDefaults? {
    UserDefaults(suiteName: appGroup)
  }

  static func loadConfig() -> Config? {
    guard let data = defaults?.data(forKey: configKey) else { return nil }
    return try? JSONDecoder().decode(Config.self, from: data)
  }

  private static func saveConfig(_ config: Config) throws {
    let data = try JSONEncoder().encode(config)
    guard let defaults else {
      throw NSError(domain: "KeyboardShared", code: 1, userInfo: [
        NSLocalizedDescriptionKey: "This build has no App Group to share the keyboard's connection."
      ])
    }
    defaults.set(data, forKey: configKey)
  }

  /// The App Group is the keychain group too, as it is for Sealed.swift: it
  /// is the same string whoever signs the build, where a keychain group of
  /// its own needs the team's prefix, which a build archived unsigned (as the
  /// release's is) does not know.
  private static func tokenQuery() -> [String: Any] {
    [
      kSecClass as String: kSecClassGenericPassword,
      kSecAttrService as String: keychainService,
      kSecAttrAccount as String: keychainAccount,
      kSecAttrAccessGroup as String: appGroup,
    ]
  }

  enum Token: Equatable {
    case found(String)
    case missing
    /// There may be one, but the phone is locked: it is stored
    /// `WhenUnlockedThisDeviceOnly`, so a keyboard over the lock screen
    /// cannot use it.
    case locked
  }

  static func readToken() -> Token {
    var query = tokenQuery()
    query[kSecReturnData as String] = true
    query[kSecMatchLimit as String] = kSecMatchLimitOne
    var found: CFTypeRef?
    let status = SecItemCopyMatching(query as CFDictionary, &found)
    if status == errSecInteractionNotAllowed { return .locked }
    guard status == errSecSuccess, let data = found as? Data,
          let token = String(data: data, encoding: .utf8), !token.isEmpty else { return .missing }
    return .found(token)
  }

  static func loadToken() -> String? {
    if case .found(let token) = readToken() { return token }
    return nil
  }

  /// Keep a connection and its token: the token first, so that a keyboard is
  /// never told of a connection it has nothing to open with.
  static func save(_ config: Config, token: String) throws {
    clear()
    try saveToken(token)
    try saveConfig(config)
  }

  private static func saveToken(_ token: String) throws {
    var item = tokenQuery()
    item[kSecValueData as String] = Data(token.utf8)
    item[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
    let status = SecItemAdd(item as CFDictionary, nil)
    guard status == errSecSuccess else {
      throw NSError(domain: NSOSStatusErrorDomain, code: Int(status), userInfo: [
        NSLocalizedDescriptionKey: "The keyboard's token could not be put in the keychain (\(status))."
      ])
    }
  }

  static func clear() {
    defaults?.removeObject(forKey: configKey)
    SecItemDelete(tokenQuery() as CFDictionary)
  }
}
