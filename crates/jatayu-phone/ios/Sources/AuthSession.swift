// The phone's half of an OAuth sign-in on an iPhone: the provider's page in
// the system's sign-in sheet (`ASWebAuthenticationSession`).
//
// Why a sheet and not Safari: an app sent to Safari is suspended within
// seconds, and the code the provider sends back goes to a listener on the
// app's own 127.0.0.1 (the shell, `jatayu-app/src/oauth_catch.rs`). The
// sheet keeps the app running in front of it, and with
// `prefersEphemeralWebBrowserSession = false` it shares Safari's sign-ins,
// so a person already signed in to Google is not asked again.
//
// The code does not come back through this session. The sheet's browser
// follows the provider's redirect to the loopback, which answers it; the
// session's own completion handler is only told if the person closed the
// sheet, which the shell hears on `onClosed` so that it stops waiting. The
// callback scheme below is never expected to be used: the session needs one
// to exist.
//
// Commands: `authSessionOpen { url, onClosed: Channel }` -> `{ opened }`,
// `authSessionClose` -> `{}`.

import AuthenticationServices
import Foundation
import Tauri
import UIKit

struct AuthOpenArgs: Decodable {
  let url: String
  /// A Rust `Channel`: sent to once if the person closes the sheet.
  let onClosed: Channel
}

/// What `onClosed` carries. Only the message arriving matters.
struct AuthClosedOut: Encodable {
  var cancelled: Bool
}

struct AuthOpenOut: Encodable {
  var opened: Bool
}

/// The one sheet that may be up, and what presents it. Main actor only.
@MainActor
final class AuthSessions: NSObject, ASWebAuthenticationPresentationContextProviding {
  private var session: ASWebAuthenticationSession?
  /// Which sheet is up. It moves on when this app closes one, so that a late
  /// completion of an old sheet is not taken for the person closing it.
  private var sheet = 0

  /// `nonisolated`, as the lock's is: `PhonePlugin` makes this in a stored
  /// property, which is not on the main actor.
  nonisolated override init() { super.init() }

  func open(_ url: URL, onClosed: Channel) -> Bool {
    close()
    let number = sheet
    let session = ASWebAuthenticationSession(
      url: url, callbackURLScheme: "jatayu-oauth"
    ) { [weak self] _, error in
      let closedByPerson =
        (error as? ASWebAuthenticationSessionError)?.code == .canceledLogin
      Task { @MainActor in
        guard let self, self.sheet == number else { return }
        self.session = nil
        if closedByPerson { _ = try? onClosed.send(AuthClosedOut(cancelled: true)) }
      }
    }
    session.presentationContextProvider = self
    session.prefersEphemeralWebBrowserSession = false
    guard session.start() else { return false }
    self.session = session
    return true
  }

  func close() {
    sheet += 1
    session?.cancel()
    session = nil
  }

  nonisolated func presentationAnchor(for session: ASWebAuthenticationSession)
    -> ASPresentationAnchor
  {
    MainActor.assumeIsolated {
      let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
      let windows = scenes.flatMap { $0.windows }
      return windows.first(where: { $0.isKeyWindow }) ?? windows.first ?? ASPresentationAnchor()
    }
  }
}

extension PhonePlugin {
  @objc public func authSessionOpen(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(AuthOpenArgs.self)
    // Only a web page: the shell checks too, but this is the one that shows it.
    guard let url = URL(string: args.url), url.scheme == "https" else {
      invoke.resolve(AuthOpenOut(opened: false))
      return
    }
    Task { @MainActor in
      invoke.resolve(
        AuthOpenOut(opened: self.authSessions.open(url, onClosed: args.onClosed)))
    }
  }

  @objc public func authSessionClose(_ invoke: Invoke) throws {
    Task { @MainActor in
      self.authSessions.close()
      invoke.resolve(Self.emptyAnswer)
    }
  }
}
