package app.jatayu.phone

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.util.Log

/**
 * The phone's half of an OAuth sign-in on Android: the provider's page in a
 * Custom Tab, and [SignInService] keeping the app's process alive while the
 * browser is in front.
 *
 * The code does not come back through here. The browser follows the
 * provider's redirect to the loopback the app shell listens on
 * (`jatayu-app/src/oauth_catch.rs`); the shell then calls [close], which
 * stops the service and brings the app's activity back over the browser.
 *
 * `androidx.browser` is not a dependency of this library, so the Custom Tab
 * is asked for the way its library does underneath: a view intent carrying
 * an empty `android.support.customtabs.extra.SESSION`. A browser that does
 * not know Custom Tabs ignores the extra and opens as an ordinary page.
 */
class AuthSession(private val activity: Activity) {
  private val context: Context = activity.applicationContext

  /** Show [url], and keep the app running. False when no browser took it. */
  fun open(url: String): Boolean {
    val uri = Uri.parse(url)
    if (uri.scheme != "https") return false
    // Before the browser takes the screen: a service may only start
    // from the foreground, and this is the moment the app is there.
    SignInService.start(context)
    val extras = Bundle().apply { putBinder(SESSION, null) }
    val intent = Intent(Intent.ACTION_VIEW, uri)
      .addCategory(Intent.CATEGORY_BROWSABLE)
      .putExtras(extras)
      .putExtra(SHOW_TITLE, 1)
    return try {
      activity.startActivity(intent)
      true
    } catch (e: ActivityNotFoundException) {
      Log.w(TAG, "sign-in: no browser to open the page", e)
      SignInService.stop(context)
      false
    }
  }

  /** Stop keeping the app running and bring it back to the front. */
  fun close() {
    SignInService.stop(context)
    try {
      // The Custom Tab sits in this app's own task, so its activity may be
      // reordered to the front without starting anything new.
      val intent = Intent(context, activity.javaClass)
        .addFlags(Intent.FLAG_ACTIVITY_REORDER_TO_FRONT or Intent.FLAG_ACTIVITY_SINGLE_TOP)
      activity.startActivity(intent)
    } catch (e: RuntimeException) {
      // Android may refuse a start from the background; the notification
      // is gone, and the person returns to the app by hand.
      Log.w(TAG, "sign-in: could not bring the app back", e)
    }
  }

  private companion object {
    const val TAG = "Jatayu"
    const val SESSION = "android.support.customtabs.extra.SESSION"
    const val SHOW_TITLE = "android.support.customtabs.extra.TITLE_VISIBILITY"
  }
}
