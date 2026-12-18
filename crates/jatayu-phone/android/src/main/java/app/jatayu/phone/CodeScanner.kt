package app.jatayu.phone

import android.app.Activity
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import com.google.mlkit.common.MlKitException
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import org.json.JSONObject

/**
 * Reading the QR code another computer shows, to connect to it.
 *
 * The scanner is Google Play services' own: its screen is theirs and the
 * app never touches the camera, so there is no permission to ask for. The
 * prompt the shell sends has nowhere to go and is not used here.
 */
class CodeScanner(private val activity: Activity) {
  /**
   * Answer [invoke] with `{text}`: the first code read, or null when the
   * person backed out. The scanner calls exactly one of its listeners.
   */
  fun scan(invoke: Invoke) {
    val options = GmsBarcodeScannerOptions.Builder()
      .setBarcodeFormats(Barcode.FORMAT_QR_CODE)
      .build()
    GmsBarcodeScanning.getClient(activity, options).startScan()
      .addOnSuccessListener { barcode ->
        val text = barcode.rawValue
        if (text == null) {
          invoke.reject("That code could not be read. Paste the link instead.")
        } else {
          invoke.resolve(JSObject().put("text", text))
        }
      }
      .addOnCanceledListener {
        // JSONObject.NULL, so that the key is written as null and not dropped.
        invoke.resolve(JSObject().put("text", JSONObject.NULL))
      }
      .addOnFailureListener { e ->
        // UNAVAILABLE is the scanner's module not installed yet: Play
        // services fetches it soon after the app is installed (the
        // manifest asks for it), so it is worth a second try.
        if (e is MlKitException && e.errorCode == MlKitException.UNAVAILABLE) {
          invoke.reject("The scanner is still being set up on this phone. Try again in a moment, or paste the link.")
        } else {
          invoke.reject(
            "This phone cannot scan codes (it needs Google Play services). Paste the link instead."
          )
        }
      }
  }
}
