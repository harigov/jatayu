// Opens what the computer sealed for this iPhone, before iOS shows it.
//
// iOS starts this for every push that says `mutable-content`, with the app
// closed and the phone locked too. It has some seconds, and no need of the
// network: the words are in the push (docs/relay.md). Where they cannot be
// opened -- the app was never opened since a restart, or the push was not
// sealed for this phone -- the words say to open the app, and what was sealed
// stays with the notification, so that a tap can open it then
// (`Notifications.tapAddress`).

import UserNotifications

final class NotificationService: UNNotificationServiceExtension {
  override func didReceive(
    _ request: UNNotificationRequest,
    withContentHandler contentHandler: @escaping (UNNotificationContent) -> Void
  ) {
    contentHandler(Self.opened(request.content))
  }

  static func opened(_ arrived: UNNotificationContent) -> UNNotificationContent {
    guard let ours = arrived.userInfo["jatayu"] as? [String: Any],
      let sealed = ours["sealed"] as? String,
      let content = arrived.mutableCopy() as? UNMutableNotificationContent
    else { return arrived }
    guard let keys = try? Sealed.load(),
      let words = try? Sealed.words(in: sealed, with: keys)
    else {
      content.title = "Jatayu"
      content.body = "Open Jatayu to see what this is."
      return content
    }
    // Where a tap goes, which `Notifications.address(in:)` reads.
    if let url = words.url {
      content.userInfo = ["jatayu": ["url": url]]
    }
    if let thread = words.thread {
      content.threadIdentifier = thread
    }
    if !Sealed.hidesWords {
      content.title = words.title
      content.body = words.body ?? ""
    }
    return content
  }
}
