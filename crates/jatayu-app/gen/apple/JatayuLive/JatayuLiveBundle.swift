// The widget extension that draws the conversation outside the app: the
// Dynamic Island and the Lock Screen (docs/plans/phone.md, "A conversation
// shown live"). It has no widget for the Home Screen, only the one Live
// Activity. The plugin starts and updates the activity; this only draws it.

import SwiftUI
import WidgetKit

@main
struct JatayuLiveBundle: WidgetBundle {
  var body: some Widget {
    LiveVoiceWidget()
  }
}
