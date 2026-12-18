// The keyboard's connection details, in the one place both the app and the
// JatayuKeyboard extension can read them: the App Group for where the vault
// is and how its certificate is pinned, the shared keychain for the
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

  /// The shared keychain access group, written in Info.plist by Xcode from
  /// `$(AppIdentifierPrefix)` so a build signed for another team still works
  /// without a string to change in Swift. The app's own default group stays
  /// first in its entitlements; this one is explicit here so a full vault
  /// token can never land in the group the keyboard can read.
  static var keychainAccessGroup: String? {
    guard let group = Bundle.main.object(forInfoDictionaryKey: "JatayuKeychainAccessGroup") as? String,
          !group.isEmpty else { return nil }
    return group
  }

  static func loadConfig() -> Config? {
    guard let data = defaults?.data(forKey: configKey) else { return nil }
    return try? JSONDecoder().decode(Config.self, from: data)
  }

  static func saveConfig(_ config: Config) throws {
    let data = try JSONEncoder().encode(config)
    guard let defaults else {
      throw NSError(domain: "KeyboardShared", code: 1, userInfo: [
        NSLocalizedDescriptionKey: "This build has no App Group to share the keyboard's connection."
      ])
    }
    defaults.set(data, forKey: configKey)
  }

  private static func tokenQuery() -> [String: Any] {
    var query: [String: Any] = [
      kSecClass as String: kSecClassGenericPassword,
      kSecAttrService as String: keychainService,
      kSecAttrAccount as String: keychainAccount,
    ]
    if let group = keychainAccessGroup {
      query[kSecAttrAccessGroup as String] = group
    }
    return query
  }

  /// The token, or nil when there is none or the phone is locked: it is
  /// stored `WhenUnlockedThisDeviceOnly`, so a keyboard over the lock screen
  /// cannot use it.
  static func loadToken() -> String? {
    var query = tokenQuery()
    query[kSecReturnData as String] = true
    query[kSecMatchLimit as String] = kSecMatchLimitOne
    var found: CFTypeRef?
    let status = SecItemCopyMatching(query as CFDictionary, &found)
    guard status == errSecSuccess, let data = found as? Data else { return nil }
    return String(data: data, encoding: .utf8)
  }

  static func saveToken(_ token: String) throws {
    guard keychainAccessGroup != nil else {
      throw NSError(domain: "KeyboardShared", code: 2, userInfo: [
        NSLocalizedDescriptionKey: "This build has no shared keychain group for the keyboard."
      ])
    }
    let data = Data(token.utf8)
    var query = tokenQuery()
    SecItemDelete(query as CFDictionary)
    query[kSecValueData as String] = data
    query[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
    let status = SecItemAdd(query as CFDictionary, nil)
    guard status == errSecSuccess else {
      throw NSError(domain: NSOSStatusErrorDomain, code: Int(status), userInfo: [
        NSLocalizedDescriptionKey: "The keyboard token could not be put in the shared keychain."
      ])
    }
  }

  static func clear() {
    defaults?.removeObject(forKey: configKey)
    SecItemDelete(tokenQuery() as CFDictionary)
  }
}
