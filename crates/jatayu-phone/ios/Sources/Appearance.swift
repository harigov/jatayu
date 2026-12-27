// Light or dark, for what iOS draws over and around the page: the status bar
// above all, which follows the window's interface style and not the page's
// `color-scheme`, so a theme chosen against the system's could not be read.
//
// Command: `setAppearance { scheme }` -> nothing. `scheme` is "light", "dark"
// or `null` for the system's own -- which must be handed back, as a forced
// style also fixes what the page's `prefers-color-scheme` answers.

import Foundation
import Tauri
import UIKit

private struct SetAppearanceArgs: Decodable {
  let scheme: String?
}

extension PhonePlugin {
  @objc public func setAppearance(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(SetAppearanceArgs.self)
    let style: UIUserInterfaceStyle
    switch args.scheme {
    case "light": style = .light
    case "dark": style = .dark
    default: style = .unspecified
    }
    DispatchQueue.main.async {
      for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
        for window in scene.windows {
          window.overrideUserInterfaceStyle = style
        }
      }
      invoke.resolve()
    }
  }
}
