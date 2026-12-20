package app.jatayu.phone

import java.math.BigInteger
import java.security.AlgorithmParameters
import java.security.GeneralSecurityException
import java.security.KeyFactory
import java.security.PrivateKey
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import java.security.spec.ECParameterSpec
import java.security.spec.ECPoint
import java.security.spec.ECPrivateKeySpec
import java.security.spec.ECPublicKeySpec
import java.util.Base64
import javax.crypto.Cipher
import javax.crypto.KeyAgreement
import javax.crypto.Mac
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

/**
 * Opening what the computer sealed for this phone: the same RFC 8291
 * (`aes128gcm`, Web Push) message the iPhone opens in `Sealed.swift`, so that
 * neither the relay nor Google can read a push. The app makes the key (see
 * [Push]) and gives the computer its public half.
 *
 * Only the JDK is used, so this runs in a plain JVM test against RFC 8291's
 * own worked example.
 */
object Sealed {
  /** Salt (16), record size (4), the length of the sender's key (1). */
  private const val FIXED_HEADER = 16 + 4 + 1
  private const val POINT = 65
  private const val TAG = 16

  /** The curve every push key is on. */
  private val curve: ECParameterSpec by lazy {
    val parameters = AlgorithmParameters.getInstance("EC")
    parameters.init(ECGenParameterSpec("secp256r1"))
    parameters.getParameterSpec(ECParameterSpec::class.java)
  }

  /** What a message could not be opened as. */
  class Malformed(message: String) : Exception(message)

  /** A private key from its 32 raw bytes. */
  fun privateKey(raw: ByteArray): PrivateKey =
    KeyFactory.getInstance("EC").generatePrivate(ECPrivateKeySpec(BigInteger(1, raw), curve))

  /** A public key's uncompressed form: 0x04, then x and y, 32 bytes each. */
  fun point(key: ECPublicKey): ByteArray {
    val out = ByteArray(POINT)
    out[0] = 4
    fixed(key.w.affineX).copyInto(out, 1)
    fixed(key.w.affineY).copyInto(out, 33)
    return out
  }

  private fun fixed(value: BigInteger): ByteArray {
    val bytes = value.toByteArray()
    val out = ByteArray(32)
    // A leading zero byte makes the number signed; too long otherwise cannot be.
    val from = maxOf(0, bytes.size - 32)
    bytes.copyInto(out, 32 - (bytes.size - from), from, bytes.size)
    return out
  }

  /**
   * Open one message: RFC 8291 section 3.4 and RFC 8188, with the single
   * record every push is. `own` is this phone's public key (65 bytes) and
   * `auth` its 16-byte secret.
   */
  fun open(message: ByteArray, key: PrivateKey, own: ByteArray, auth: ByteArray): ByteArray {
    val header = FIXED_HEADER + POINT
    if (message.size <= header + TAG || message[20].toInt() != POINT) throw Malformed("not a sealed message")
    return try {
      decrypt(message, key, own, auth)
    } catch (e: GeneralSecurityException) {
      throw Malformed("the message does not open")
    } catch (e: IllegalArgumentException) {
      throw Malformed("the message does not open")
    }
  }

  private fun decrypt(message: ByteArray, key: PrivateKey, own: ByteArray, auth: ByteArray): ByteArray {
    val header = FIXED_HEADER + POINT
    val salt = message.copyOfRange(0, 16)
    val sender = message.copyOfRange(FIXED_HEADER, header)
    if (sender[0].toInt() != 4) throw Malformed("not an uncompressed key")

    val senderKey = KeyFactory.getInstance("EC").generatePublic(
      ECPublicKeySpec(
        ECPoint(BigInteger(1, sender.copyOfRange(1, 33)), BigInteger(1, sender.copyOfRange(33, 65))),
        curve,
      ),
    )
    val agreement = KeyAgreement.getInstance("ECDH")
    agreement.init(key)
    agreement.doPhase(senderKey, true)
    val agreed = agreement.generateSecret()

    val prkKey = hmac(auth, agreed)
    val info = "WebPush: info\u0000".toByteArray(Charsets.US_ASCII) + own + sender
    val ikm = hmac(prkKey, info + byteArrayOf(1))
    val prk = hmac(salt, ikm)
    fun derive(name: String, length: Int): ByteArray =
      hmac(prk, "Content-Encoding: $name\u0000".toByteArray(Charsets.US_ASCII) + byteArrayOf(1)).copyOf(length)
    val cek = derive("aes128gcm", 16)
    val nonce = derive("nonce", 12)

    val cipher = Cipher.getInstance("AES/GCM/NoPadding")
    cipher.init(Cipher.DECRYPT_MODE, SecretKeySpec(cek, "AES"), GCMParameterSpec(TAG * 8, nonce))
    val padded = cipher.doFinal(message, header, message.size - header)
    // The text, then 2 for the last record, then zeros.
    var end = padded.size - 1
    while (end >= 0 && padded[end].toInt() == 0) end--
    if (end < 0 || padded[end].toInt() != 2) throw Malformed("no end of record")
    return padded.copyOfRange(0, end)
  }

  private fun hmac(key: ByteArray, data: ByteArray): ByteArray {
    val mac = Mac.getInstance("HmacSHA256")
    // An empty key is not allowed by SecretKeySpec; HMAC treats it as zeros.
    mac.init(SecretKeySpec(if (key.isEmpty()) ByteArray(32) else key, "HmacSHA256"))
    return mac.doFinal(data)
  }

  fun base64url(data: ByteArray): String = Base64.getUrlEncoder().withoutPadding().encodeToString(data)

  fun fromBase64url(text: String): ByteArray = Base64.getUrlDecoder().decode(text)
}
