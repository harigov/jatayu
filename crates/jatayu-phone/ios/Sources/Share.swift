// Files given out: what the app wrote into `share/` in its caches folder, put
// up in the system's share sheet, which has Save to Files, AirDrop, Mail and
// the apps that open them. The files are removed once the sheet is done with
// them.
//
// Command: `shareFiles { paths, open }` -> `{}`, once the sheet is up. `open`
// is Android's: here the sheet itself decides what it offers.

import Foundation
import Tauri
import UIKit

struct ShareFilesArgs: Decodable {
  let paths: [String]
}

extension PhonePlugin {
  @objc public func shareFiles(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(ShareFilesArgs.self)
    guard let urls = Self.sharable(args.paths) else {
      invoke.reject("Those files can’t be shared.")
      return
    }
    Task { @MainActor in self.presentShare(urls, invoke) }
  }

  /// The files at `paths`, if every one is a file in a folder of
  /// `…/Library/Caches/…/share/`; else nil.
  static func sharable(_ paths: [String]) -> [URL]? {
    let files = FileManager.default
    guard let caches = files.urls(for: .cachesDirectory, in: .userDomainMask).first else {
      return nil
    }
    let root = caches.resolvingSymlinksInPath().path + "/"
    let urls = paths.map { URL(fileURLWithPath: $0).resolvingSymlinksInPath() }
    let ours = urls.allSatisfy {
      $0.path.hasPrefix(root)
        && $0.deletingLastPathComponent().deletingLastPathComponent().lastPathComponent == "share"
        && files.fileExists(atPath: $0.path)
    }
    return urls.isEmpty || !ours ? nil : urls
  }

  @MainActor
  private func presentShare(_ urls: [URL], _ invoke: Invoke) {
    var top = manager.viewController
    while let shown = top?.presentedViewController, !shown.isBeingDismissed {
      top = shown
    }
    guard let presenter = top else {
      invoke.reject("The share sheet couldn’t be shown.")
      return
    }
    let sheet = UIActivityViewController(activityItems: urls, applicationActivities: nil)
    sheet.completionWithItemsHandler = { activity, completed, _, _ in
      // An action backed out of leaves the sheet up, with the files still in
      // use: only one finished, or the sheet itself closed, is the end.
      guard completed || activity == nil else { return }
      for url in urls {
        try? FileManager.default.removeItem(at: url)
      }
    }
    // An iPad shows the sheet as a popover and crashes without somewhere to
    // point it from.
    if let popover = sheet.popoverPresentationController {
      popover.sourceView = presenter.view
      popover.sourceRect = CGRect(
        x: presenter.view.bounds.midX, y: presenter.view.bounds.midY, width: 0, height: 0)
      popover.permittedArrowDirections = []
    }
    presenter.present(sheet, animated: true) {
      invoke.resolve(Self.emptyAnswer)
    }
  }
}
