// The widget extension that draws what is going on outside the app, in the
// Dynamic Island and on the Lock Screen: a conversation (docs/plans/phone.md,
// "A conversation shown live") and a session done step by step. It has no
// widget for the Home Screen, only the two Live Activities. The plugin starts
// and updates them; this only draws them.

import SwiftUI
import WidgetKit

@main
struct JatayuLiveBundle: WidgetBundle {
  var body: some Widget {
    LiveVoiceWidget()
    SittingWidget()
  }
}
