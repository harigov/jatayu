package app.jatayu.phone

import android.content.Context
import android.util.Log
import com.google.firebase.FirebaseApp
import com.google.firebase.messaging.FirebaseMessaging
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.PrivateKey
import java.security.SecureRandom
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import java.security.spec.PKCS8EncodedKeySpec

/**
 * Push on Android: Firebase Cloud Messaging carries what the computer seals
 * for this phone (through the push relay, docs/relay.md), and this is the
 * phone's half of it -- the token Firebase gives, and the key the sealed
 * message is opened with ([Sealed]).
 *
 * Firebase is set up from build-time values, not a google-services.json
 * (`gen/android/app/build.gradle.kts`). A build without them has no
 * Firebase app, and [configured] says so: the app runs with no push.
 *
 * The key is made once and kept in a private preferences file; the private
 * half never leaves the phone.
 */
object Push {
  private const val TAG = "JatayuPush"
  private const val FILE = "jatayu.push"
  private const val PRIVATE = "private"
  private const val PUBLIC = "public"
  private const val AUTH = "auth"
  private const val SECRET_LENGTH = 16

  /** The private key, its public half (65 bytes) and the 16-byte secret that goes with them. */
  class Keys(val key: PrivateKey, val public: ByteArray, val auth: ByteArray) {
    /** What the computer is given: the public key and the secret, base64url without padding. */
    val p256dh: String get() = Sealed.base64url(public)
    val authText: String get() = Sealed.base64url(auth)
  }

  /** Whether this build was given a Firebase project. */
  fun configured(context: Context): Boolean = FirebaseApp.getApps(context).isNotEmpty()

  /** Ask Firebase for this phone's token: `done(token, null)`, or `done(null, why)`. */
  fun token(done: (String?, Throwable?) -> Unit) {
    try {
      FirebaseMessaging.getInstance().token.addOnCompleteListener { task ->
        if (task.isSuccessful) done(task.result, null) else done(null, task.exception ?: IllegalStateException("no token"))
      }
    } catch (e: Exception) {
      done(null, e)
    }
  }

  /** Delete the token, so that nothing is sent to this phone until one is asked for again. */
  fun deleteToken(done: (Throwable?) -> Unit) {
    try {
      FirebaseMessaging.getInstance().deleteToken().addOnCompleteListener { task ->
        done(if (task.isSuccessful) null else task.exception ?: IllegalStateException("not deleted"))
      }
    } catch (e: Exception) {
      done(e)
    }
  }

  /** The keys, made now when there are none. */
  @Synchronized
  fun keys(context: Context): Keys {
    val prefs = context.applicationContext.getSharedPreferences(FILE, Context.MODE_PRIVATE)
    val kept = load(prefs)
    if (kept != null) return kept

    val pair = KeyPairGenerator.getInstance("EC").run {
      initialize(ECGenParameterSpec("secp256r1"))
      generateKeyPair()
    }
    val public = Sealed.point(pair.public as ECPublicKey)
    val auth = ByteArray(SECRET_LENGTH).also { SecureRandom().nextBytes(it) }
    // Written together, once: half a set of keys is of no use.
    prefs.edit()
      .putString(PRIVATE, Sealed.base64url(pair.private.encoded))
      .putString(PUBLIC, Sealed.base64url(public))
      .putString(AUTH, Sealed.base64url(auth))
      .apply()
    return Keys(pair.private, public, auth)
  }

  private fun load(prefs: android.content.SharedPreferences): Keys? {
    val private = prefs.getString(PRIVATE, null) ?: return null
    val public = prefs.getString(PUBLIC, null) ?: return null
    val auth = prefs.getString(AUTH, null) ?: return null
    return try {
      val key = KeyFactory.getInstance("EC").generatePrivate(PKCS8EncodedKeySpec(Sealed.fromBase64url(private)))
      Keys(key, Sealed.fromBase64url(public), Sealed.fromBase64url(auth))
    } catch (e: Exception) {
      Log.w(TAG, "The kept push keys could not be read; making new ones", e)
      null
    }
  }
}
