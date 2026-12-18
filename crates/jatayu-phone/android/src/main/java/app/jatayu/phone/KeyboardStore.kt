package app.jatayu.phone

import android.content.Context
import org.json.JSONObject
import java.io.File

/** The keyboard's connection: where the computer is, its certificate pin and
 *  the keyboard-only token. Kept in an app-private file so both the app
 *  process and the `:keyboard` IME process read the same copy. */
data class KeyboardConnection(
  val host: String,
  val fingerprint: String,
  val name: String,
  val user: String,
  val token: String,
  val deviceId: String,
  val connectionId: String = "",
)

object KeyboardStore {
  private const val FILE = "keyboard.json"

  private fun file(context: Context): File = File(context.filesDir, FILE)

  fun load(context: Context): KeyboardConnection? {
    val file = file(context)
    if (!file.isFile) return null
    return try {
      val json = JSONObject(file.readText())
      val host = json.optString("host", "")
      val token = json.optString("token", "")
      if (host.isBlank() || token.isBlank()) return null
      KeyboardConnection(
        host = host,
        fingerprint = json.optString("fingerprint", ""),
        name = json.optString("name", ""),
        user = json.optString("user", ""),
        token = token,
        deviceId = json.optString("deviceId", ""),
        connectionId = json.optString("connectionId", ""),
      )
    } catch (_: Exception) {
      null
    }
  }

  fun save(context: Context, config: KeyboardConnection) {
    val json = JSONObject()
      .put("host", config.host)
      .put("fingerprint", config.fingerprint)
      .put("name", config.name)
      .put("user", config.user)
      .put("token", config.token)
      .put("deviceId", config.deviceId)
      .put("connectionId", config.connectionId)
    val target = file(context)
    val temp = File(context.filesDir, "$FILE.tmp")
    temp.writeText(json.toString())
    temp.setReadable(false, false)
    temp.setWritable(false, false)
    temp.setExecutable(false, false)
    temp.setReadable(true, true)
    temp.setWritable(true, true)
    if (!temp.renameTo(target)) {
      target.writeText(json.toString())
      temp.delete()
    }
  }

  fun clear(context: Context) {
    file(context).delete()
  }
}
