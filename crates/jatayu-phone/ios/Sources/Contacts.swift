// The people in this iPhone's contacts, read through CNContactStore. Read only
// -- nothing here saves or removes anybody -- and nothing is decided here
// about what becomes of them: the shell reads them all and sends them on
// (jatayu-app/src/phone/contacts.rs). The shapes are
// `jatayu-phone/src/contacts.rs`'s and docs/plans/phone-contacts.md's.
//
// Commands:
//
// - `contacts` -> `{ access }`, "granted", "limited" (iOS 18, only some people
//   chosen), "ask" or "denied".
// - `contactsAllow` -> the same, after the system's question, which iOS shows
//   once. Info.plist must say what the contacts are for (jatayu-app's
//   Info.ios.plist), or iOS kills the app that asks.
// - `contactsRead` -> `{ contacts }`. Refused when they may not be read, or
//   could not be: an empty list means an empty address book.
//
// Notes are never read: they need an entitlement from Apple, and are private.

import Contacts
import Foundation
import Tauri

struct ContactsAccessOut: Encodable {
  let access: String
}

struct PhoneContactDateOut: Encodable {
  let label: String
  /// "1984-03-09", or "03-09" with no year.
  let date: String
}

struct PhoneContactOut: Encodable {
  let id: String
  let name: String
  let nicknames: [String]
  let emails: [String]
  let phones: [String]
  let company: String
  let address: String
  let url: String
  let birthday: String?
  let dates: [PhoneContactDateOut]

  enum CodingKeys: String, CodingKey {
    case id, name, nicknames, emails, phones, company, address, url, birthday, dates
  }

  /// Written out so that no birthday is `null` rather than a missing key.
  func encode(to encoder: Encoder) throws {
    var c = encoder.container(keyedBy: CodingKeys.self)
    try c.encode(id, forKey: .id)
    try c.encode(name, forKey: .name)
    try c.encode(nicknames, forKey: .nicknames)
    try c.encode(emails, forKey: .emails)
    try c.encode(phones, forKey: .phones)
    try c.encode(company, forKey: .company)
    try c.encode(address, forKey: .address)
    try c.encode(url, forKey: .url)
    try c.encode(birthday, forKey: .birthday)
    try c.encode(dates, forKey: .dates)
  }
}

struct PhoneContactsOut: Encodable {
  let contacts: [PhoneContactOut]
}

enum ContactReader {
  static let store = CNContactStore()

  /// Every read, one at a time and off the plugin's own queue: a long address
  /// book takes a moment.
  static let queue = DispatchQueue(label: "app.jatayu.contacts", qos: .utility)

  /// The most people answered, the longest any one text is, and the most of
  /// anything one person has.
  static let maxContacts = 20_000
  static let maxText = 500
  static let maxValues = 20

  static func access() -> String {
    let status = CNContactStore.authorizationStatus(for: .contacts)
    // The iOS 18 SDK is the first that knows the word.
    #if compiler(>=6.0)
      if #available(iOS 18.0, *), status == .limited { return "limited" }
    #endif
    switch status {
    case .authorized: return "granted"
    case .notDetermined: return "ask"
    default: return "denied"
    }
  }

  /// Every person, unified as the Contacts app shows them. Companies and
  /// entries with no personal name (a voicemail number) are left out.
  static func read() throws -> [PhoneContactOut] {
    let keys: [CNKeyDescriptor] = [
      CNContactFormatter.descriptorForRequiredKeys(for: .fullName),
      CNContactIdentifierKey as CNKeyDescriptor,
      CNContactTypeKey as CNKeyDescriptor,
      CNContactGivenNameKey as CNKeyDescriptor,
      CNContactMiddleNameKey as CNKeyDescriptor,
      CNContactFamilyNameKey as CNKeyDescriptor,
      CNContactNicknameKey as CNKeyDescriptor,
      CNContactOrganizationNameKey as CNKeyDescriptor,
      CNContactEmailAddressesKey as CNKeyDescriptor,
      CNContactPhoneNumbersKey as CNKeyDescriptor,
      CNContactPostalAddressesKey as CNKeyDescriptor,
      CNContactUrlAddressesKey as CNKeyDescriptor,
      CNContactBirthdayKey as CNKeyDescriptor,
      CNContactDatesKey as CNKeyDescriptor,
    ]
    let request = CNContactFetchRequest(keysToFetch: keys)
    request.unifyResults = true
    var people: [PhoneContactOut] = []
    try store.enumerateContacts(with: request) { contact, stop in
      if let person = out(contact) {
        people.append(person)
        if people.count >= maxContacts {
          stop.pointee = true
        }
      }
    }
    return people
  }

  static func out(_ contact: CNContact) -> PhoneContactOut? {
    guard contact.contactType != .organization else { return nil }
    let nickname = clip(contact.nickname)
    let parts = [contact.givenName, contact.middleName, contact.familyName].map { clip($0) }
    let named = parts.contains { !$0.isEmpty }
    guard named || !nickname.isEmpty else { return nil }
    // With only a nickname the formatter would answer the company instead.
    var name = named ? clip(CNContactFormatter.string(from: contact, style: .fullName)) : nickname
    if name.isEmpty {
      name = clip(parts.filter { !$0.isEmpty }.joined(separator: " "))
    }
    if name.isEmpty { return nil }

    let address = contact.postalAddresses.lazy
      .map { Self.clip(CNPostalAddressFormatter.string(from: $0.value, style: .mailingAddress)) }
      .first { !$0.isEmpty }
    let url = contact.urlAddresses.lazy
      .map { Self.clip($0.value as String) }
      .first { !$0.isEmpty }
    let dates = contact.dates.compactMap { labeled -> PhoneContactDateOut? in
      guard let date = day(labeled.value as DateComponents) else { return nil }
      return PhoneContactDateOut(label: label(labeled.label), date: date)
    }
    return PhoneContactOut(
      id: contact.identifier,
      name: name,
      nicknames: nickname.isEmpty ? [] : [nickname],
      emails: values(contact.emailAddresses.map { $0.value as String }),
      phones: values(contact.phoneNumbers.map { $0.value.stringValue }),
      company: clip(contact.organizationName),
      address: address ?? "",
      url: url ?? "",
      birthday: contact.birthday.flatMap { day($0) },
      dates: Array(dates.prefix(maxValues)))
  }

  /// "1984-03-09", or "03-09" with no year. 1604 is how some sources say
  /// there is none.
  static func day(_ parts: DateComponents) -> String? {
    guard let month = parts.month, let day = parts.day,
      (1...12).contains(month), (1...31).contains(day)
    else { return nil }
    if let year = parts.year, year != 1604, (1...9999).contains(year) {
      return String(format: "%04d-%02d-%02d", year, month, day)
    }
    return String(format: "%02d-%02d", month, day)
  }

  /// What the phone calls a date ("Anniversary"), in its own language.
  static func label(_ raw: String?) -> String {
    let word = clip(raw.map { CNLabeledValue<NSDateComponents>.localizedString(forLabel: $0) })
    guard let first = word.first else { return "Other" }
    return clip(first.uppercased() + word.dropFirst())
  }

  /// Trimmed, the empty and the repeated ones gone (linked cards often hold
  /// the same number), and no more than the vault takes.
  static func values(_ raw: [String]) -> [String] {
    var seen = Set<String>()
    let kept = raw.map { clip($0) }.filter { !$0.isEmpty && seen.insert($0).inserted }
    return Array(kept.prefix(maxValues))
  }

  /// Cut by code points, which is how the computer counts.
  static func clip(_ text: String?) -> String {
    let trimmed = (text ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
    return String(String.UnicodeScalarView(trimmed.unicodeScalars.prefix(maxText)))
  }
}

extension PhonePlugin {
  @objc public func contacts(_ invoke: Invoke) throws {
    ContactReader.queue.async {
      invoke.resolve(ContactsAccessOut(access: ContactReader.access()))
    }
  }

  /// Answers once the person has. A refusal is not a failure: `access` says it.
  @objc public func contactsAllow(_ invoke: Invoke) throws {
    Task {
      if ContactReader.access() == "ask" {
        do {
          _ = try await ContactReader.store.requestAccess(for: .contacts)
        } catch {
          // Contacts throws for a refusal too, which the status then shows.
          if ContactReader.access() == "ask" {
            invoke.reject("The iPhone couldn’t ask about contacts: \(error.localizedDescription)")
            return
          }
        }
      }
      invoke.resolve(ContactsAccessOut(access: ContactReader.access()))
    }
  }

  @objc public func contactsRead(_ invoke: Invoke) throws {
    ContactReader.queue.async {
      let access = ContactReader.access()
      guard access == "granted" || access == "limited" else {
        invoke.reject("Jatayu isn’t allowed to read this iPhone’s contacts")
        return
      }
      do {
        invoke.resolve(PhoneContactsOut(contacts: try ContactReader.read()))
      } catch {
        invoke.reject("The iPhone’s contacts couldn’t be read: \(error.localizedDescription)")
      }
    }
  }
}
