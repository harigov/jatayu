// The key that opens the phone's own vault, kept in the iPhone's keychain:
// the `vaultKeyStore`, `vaultKeyRecall` and `vaultKeyForget` commands
// (docs/plans/phone-own-vault.md).
//
// A generic password under this app's own service, readable once the phone
// has been unlocked since it started (so a sync in the background can open
// the vault) and never leaving this phone: not in a backup that is restored
// elsewhere, not through iCloud Keychain. It is deliberately NOT the shared
// keychain group the keyboard uses; the keyboard has no business with the
// vault's key.

import Foundation
import Security
import Tauri

struct VaultKeyArgs: Decodable {
  let name: String
}

struct VaultKeyStoreArgs: Decodable {
  let name: String
  /// The key, as the text Rust gave it.
  let key: String
}

/// `{key: string | null}`: null when none is kept under that name.
struct VaultKeyOut: Encodable {
  let key: String?

  func encode(to encoder: Encoder) throws {
    var c = encoder.container(keyedBy: CodingKeys.self)
    // An explicit null, not a missing field.
    try c.encode(key, forKey: .key)
  }

  enum CodingKeys: String, CodingKey {
    case key
  }
}

enum VaultKey {
  static let service = "app.jatayu.Jatayu.vault"

  struct Failure: LocalizedError {
    let message: String
    var errorDescription: String? { message }
  }

  private static func match(_ name: String) -> [String: Any] {
    [
      kSecClass as String: kSecClassGenericPassword,
      kSecAttrService as String: service,
      kSecAttrAccount as String: name,
      kSecAttrSynchronizable as String: false,
    ]
  }

  private static func failure(_ what: String, _ status: OSStatus) -> Failure {
    Failure(message: "The vault's key could not be \(what) (keychain status \(status))")
  }

  /// Replace whatever is kept under the name.
  static func store(name: String, key: String) throws {
    let removed = SecItemDelete(match(name) as CFDictionary)
    guard removed == errSecSuccess || removed == errSecItemNotFound else {
      throw failure("replaced", removed)
    }
    var item = match(name)
    item[kSecValueData as String] = Data(key.utf8)
    item[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
    let added = SecItemAdd(item as CFDictionary, nil)
    guard added == errSecSuccess else { throw failure("kept", added) }
  }

  /// The key kept under the name, or nil when there is none.
  static func recall(name: String) throws -> String? {
    var query = match(name)
    query[kSecReturnData as String] = true
    query[kSecMatchLimit as String] = kSecMatchLimitOne
    var found: CFTypeRef?
    let status = SecItemCopyMatching(query as CFDictionary, &found)
    if status == errSecItemNotFound { return nil }
    guard status == errSecSuccess else { throw failure("read", status) }
    guard let data = found as? Data, let key = String(data: data, encoding: .utf8) else {
      throw Failure(message: "The vault's key in the keychain is not readable")
    }
    return key
  }

  /// Forget the key; one that is not there is already forgotten.
  static func forget(name: String) throws {
    let status = SecItemDelete(match(name) as CFDictionary)
    guard status == errSecSuccess || status == errSecItemNotFound else {
      throw failure("forgotten", status)
    }
  }
}

extension PhonePlugin {
  @objc public func vaultKeyStore(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(VaultKeyStoreArgs.self)
    do {
      try VaultKey.store(name: args.name, key: args.key)
      invoke.resolve(Self.emptyAnswer)
    } catch {
      invoke.reject(error.localizedDescription)
    }
  }

  @objc public func vaultKeyRecall(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(VaultKeyArgs.self)
    do {
      invoke.resolve(VaultKeyOut(key: try VaultKey.recall(name: args.name)))
    } catch {
      invoke.reject(error.localizedDescription)
    }
  }

  @objc public func vaultKeyForget(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(VaultKeyArgs.self)
    do {
      try VaultKey.forget(name: args.name)
      invoke.resolve(Self.emptyAnswer)
    } catch {
      invoke.reject(error.localizedDescription)
    }
  }
}
