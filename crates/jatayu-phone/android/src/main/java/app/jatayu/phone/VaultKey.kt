package app.jatayu.phone

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.io.File
import java.security.KeyStore
import java.security.MessageDigest
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Keeps the vault's key on the phone, where background work can read it with
 * the screen locked (docs/plans/phone-own-vault.md). The key is encrypted
 * with an AES key that never leaves the Android Keystore, and the result is
 * written under the app's no-backup directory, so it is never part of
 * Android's own backups or a device-to-device transfer.
 */
object VaultKey {
  private const val KEYSTORE = "AndroidKeyStore"
  private const val ALIAS = "jatayu.vault.wrap"
  private const val TRANSFORM = "AES/GCM/NoPadding"
  private const val TAG_BITS = 128
  private const val DIR = "vault-keys"

  /** Keep `key` under `name`, replacing any earlier one. */
  @Synchronized
  fun store(context: Context, name: String, key: String) {
    val cipher = Cipher.getInstance(TRANSFORM)
    cipher.init(Cipher.ENCRYPT_MODE, wrappingKey())
    val sealed = cipher.doFinal(key.toByteArray(Charsets.UTF_8))
    val text = Base64.encodeToString(cipher.iv, Base64.NO_WRAP) + ":" +
      Base64.encodeToString(sealed, Base64.NO_WRAP)
    val file = fileFor(context, name)
    file.parentFile?.mkdirs()
    val partial = File(file.parentFile, file.name + ".tmp")
    partial.writeText(text, Charsets.UTF_8)
    if (!partial.renameTo(file)) {
      file.delete()
      if (!partial.renameTo(file)) {
        partial.delete()
        throw java.io.IOException("The vault key could not be saved")
      }
    }
  }

  /**
   * The key kept under `name`; null when there is none, or when it can no
   * longer be read (the Keystore key is gone, as after a restore onto
   * another phone), in which case the unreadable file is removed.
   */
  @Synchronized
  fun recall(context: Context, name: String): String? {
    val file = fileFor(context, name)
    if (!file.isFile) return null
    return try {
      val parts = file.readText(Charsets.UTF_8).trim().split(":")
      if (parts.size != 2) throw IllegalStateException("not a kept key")
      val iv = Base64.decode(parts[0], Base64.NO_WRAP)
      val sealed = Base64.decode(parts[1], Base64.NO_WRAP)
      val cipher = Cipher.getInstance(TRANSFORM)
      cipher.init(Cipher.DECRYPT_MODE, wrappingKey(), GCMParameterSpec(TAG_BITS, iv))
      String(cipher.doFinal(sealed), Charsets.UTF_8)
    } catch (e: Exception) {
      file.delete()
      null
    }
  }

  /** Forget the key kept under `name`. */
  @Synchronized
  fun forget(context: Context, name: String) {
    fileFor(context, name).delete()
  }

  private fun fileFor(context: Context, name: String): File =
    File(File(context.noBackupFilesDir, DIR), sha256Hex(name))

  private fun sha256Hex(text: String): String =
    MessageDigest.getInstance("SHA-256").digest(text.toByteArray(Charsets.UTF_8))
      .joinToString("") { "%02x".format(it) }

  /** The Keystore's wrapping key, made on first use. */
  private fun wrappingKey(): SecretKey {
    val store = KeyStore.getInstance(KEYSTORE).apply { load(null) }
    (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
    val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
    generator.init(
      KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
        .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
        .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
        .setKeySize(256)
        // Background work reads the key with the phone locked.
        .setUserAuthenticationRequired(false)
        .build(),
    )
    return generator.generateKey()
  }
}
