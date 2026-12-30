package app.jatayu.phone

import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okio.ByteString.Companion.toByteString
import org.json.JSONObject
import java.security.MessageDigest
import java.security.SecureRandom
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.util.UUID
import java.util.concurrent.TimeUnit
import javax.net.ssl.SSLContext
import javax.net.ssl.TrustManagerFactory
import javax.net.ssl.X509TrustManager

/** What the server said no to, with its code kept for telling a revoked
 *  token from a locked or unreachable vault. */
class KeyboardError(val code: String, message: String) : Exception(message)

/** The keyboard's own client: pinned HTTPS calls to the vault and a
 *  WebSocket for dictation, authenticated with the keyboard-only token. */
class KeyboardClient(private val config: KeyboardConnection) {
  private val pin = config.fingerprint.trim().lowercase()
  private val jsonType = "application/json; charset=utf-8".toMediaType()
  private val http: OkHttpClient = buildClient()

  private fun buildClient(): OkHttpClient {
    val builder = OkHttpClient.Builder()
      .connectTimeout(5, TimeUnit.SECONDS)
      .readTimeout(70, TimeUnit.SECONDS)
      .writeTimeout(30, TimeUnit.SECONDS)
      .pingInterval(15, TimeUnit.SECONDS)
    if (pin.isEmpty()) return builder.build()
    val trust = object : X509TrustManager {
      override fun checkClientTrusted(chain: Array<X509Certificate>?, authType: String?) {}
      override fun checkServerTrusted(chain: Array<X509Certificate>?, authType: String?) {
        val leaf = chain?.firstOrNull()
          ?: throw CertificateException("The computer showed no certificate")
        val seen = MessageDigest.getInstance("SHA-256")
          .digest(leaf.encoded)
          .hex()
        if (seen != pin) {
          throw CertificateException("The computer's certificate does not match the paired one")
        }
      }
      override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
    }
    val context = SSLContext.getInstance("TLS")
    context.init(null, arrayOf(trust), SecureRandom())
    return builder
      .sslSocketFactory(context.socketFactory, trust)
      // The pin is the identity; the host may be a LAN address or tailnet name.
      .hostnameVerifier { _, _ -> true }
      .build()
  }

  private fun ByteArray.hex(): String = joinToString("") { "%02x".format(it) }

  private fun bearer(request: Request.Builder): Request.Builder = request
    .header("Authorization", "Bearer ${config.token}")
    .header("X-Jatayu-Protocol", PROTOCOL)
    .header("X-Jatayu-Min-Protocol", MIN_PROTOCOL)
    .header("X-Jatayu-Client", config.deviceId)

  private fun errorFrom(response: Response): KeyboardError {
    val text = response.body?.string().orEmpty()
    val code = try { JSONObject(text).optString("code", "") } catch (_: Exception) { "" }
    val message = try { JSONObject(text).optString("message", "") } catch (_: Exception) { "" }
    return KeyboardError(
      code.ifBlank { if (response.code == 401) "unauthorized" else "http" },
      message.ifBlank { "The computer answered ${response.code}" },
    )
  }

  /** One command on the vault: `call` on `/v1/call/{name}`. */
  fun call(name: String, args: JSONObject, timeoutSeconds: Long = 70): JSONObject {
    val request = bearer(
      Request.Builder()
        .url("https://${config.host}/v1/call/$name")
        .header("X-Jatayu-Request", UUID.randomUUID().toString())
        .post(args.toString().toRequestBody(jsonType)),
    ).build()
    val client = if (timeoutSeconds < 60) {
      http.newBuilder().readTimeout(timeoutSeconds, TimeUnit.SECONDS)
        .callTimeout(timeoutSeconds, TimeUnit.SECONDS).build()
    } else http
    try {
      client.newCall(request).execute().use { response ->
        if (!response.isSuccessful) throw errorFrom(response)
        val body = response.body?.string().orEmpty()
        return if (body.isBlank()) JSONObject() else JSONObject(body)
      }
    } catch (e: KeyboardError) {
      throw e
    } catch (e: Exception) {
      throw KeyboardError("network", e.message ?: "The computer could not be reached")
    }
  }

  /** A quick authenticated check on opening the keyboard. */
  fun ping() {
    call("list_tools", JSONObject(), timeoutSeconds = 5)
  }

  /** Start a dictation session; audio is sent as 16 kHz mono i16 frames. */
  fun dictate(listener: KeyboardDictationListener): KeyboardDictation {
    val request = bearer(Request.Builder().url("wss://${config.host}/v1/dictation")).build()
    val session = KeyboardDictation(http, request, listener)
    session.open()
    return session
  }

  companion object {
    const val PROTOCOL = "9"
    const val MIN_PROTOCOL = "5"
  }
}

interface KeyboardDictationListener {
  fun onHeard(text: String)
  fun onEnded(text: String, reason: String)
  fun onError(message: String, code: String)
}

/** One open `/v1/dictation` socket: open, audio in, stop/cancel. */
class KeyboardDictation(
  private val client: OkHttpClient,
  private val request: Request,
  private val listener: KeyboardDictationListener,
) {
  @Volatile private var socket: WebSocket? = null
  @Volatile private var closed = false
  @Volatile private var opened = false

  fun open() {
    val ws = client.newWebSocket(request, object : WebSocketListener() {
      override fun onOpen(webSocket: WebSocket, response: Response) {}

      override fun onMessage(webSocket: WebSocket, text: String) {
        try {
          val message = JSONObject(text)
          when (message.optString("type")) {
            "opened" -> opened = true
            "failed" -> {
              closed = true
              listener.onError(
                message.optString("message", "Dictation could not start"),
                message.optString("code", "failed"),
              )
            }
            "event" -> {
              val event = message.optJSONObject("event") ?: return
              when (event.optString("type")) {
                "heard" -> listener.onHeard(event.optString("text", ""))
                "trouble" -> {}
                "ended" -> {
                  closed = true
                  listener.onEnded(
                    event.optString("text", ""),
                    event.optString("reason", "stopped"),
                  )
                }
              }
            }
          }
        } catch (_: Exception) {}
      }

      override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
        if (closed) return
        closed = true
        listener.onError(t.message ?: "The connection to the computer was lost", "network")
      }

      override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
        if (closed) return
        closed = true
        listener.onError("The connection to the computer was closed", "network")
      }
    })
    socket = ws
    ws.send("""{"type":"open"}""")
  }

  /** 16 kHz mono little-endian samples, tagged 0 for microphone audio. */
  fun sendAudio(samples: ShortArray) {
    if (closed) return
    val bytes = ByteArray(1 + samples.size * 2)
    // Audio heard before the session opened is backlog (tag 1): the server
    // listens to it without letting it make the silence timer end the session.
    bytes[0] = if (opened) 0 else 1
    var at = 1
    for (sample in samples) {
      bytes[at++] = (sample.toInt() and 0xff).toByte()
      bytes[at++] = ((sample.toInt() shr 8) and 0xff).toByte()
    }
    socket?.send(bytes.toByteString())
  }

  fun stop() {
    if (closed) return
    socket?.send("""{"type":"stop"}""")
  }

  fun cancel() {
    if (closed) return
    closed = true
    socket?.send("""{"type":"cancel"}""")
    socket?.close(1000, "cancelled")
  }
}
