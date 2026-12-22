package app.jatayu.phone

import android.text.InputType
import android.view.inputmethod.EditorInfo

/** Which fields are nobody's business but the person's. In them the keyboard
 *  only types: nothing is heard, read from the field or sent. The iPhone's has
 *  the same rule (`isPrivate` in `KeyboardViewController.swift`). Nothing here
 *  touches Android's views, so it is tested on the JVM. */
object KeyboardPrivacy {
  fun isPassword(inputType: Int): Boolean {
    val variation = inputType and InputType.TYPE_MASK_VARIATION
    return when (inputType and InputType.TYPE_MASK_CLASS) {
      InputType.TYPE_CLASS_TEXT -> variation == InputType.TYPE_TEXT_VARIATION_PASSWORD ||
        variation == InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD ||
        variation == InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD
      InputType.TYPE_CLASS_NUMBER -> variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD
      else -> false
    }
  }

  /** `names` is what the app calls the field: its hint, its label, its name.
   *  Android does not pass on that a field is for a code or a card, so those
   *  are known by their digits, and by these words where the keys are letters. */
  fun isPrivate(inputType: Int, imeOptions: Int, privateOptions: String?, vararg names: CharSequence?): Boolean =
    isPassword(inputType) ||
      // A code, a PIN and a card number are often no more than a number or a
      // telephone field, and nobody dictates into the others.
      KeyboardLayouts.first(inputType) == KeyLayer.DIGITS ||
      // Incognito tabs, and apps that ask not to be learned from.
      imeOptions and EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING != 0 ||
      noMicrophone(privateOptions) ||
      names.any { it != null && secret.containsMatchIn(words(it)) }

  /** `verificationCode` and `verification_code` as somebody would write it. */
  private fun words(name: CharSequence) = name.replace(joined, " ")

  private val joined = Regex("_|(?<=[a-z0-9])(?=[A-Z])")

  /** How an app asks a keyboard for no microphone: Gboard's name for it, and
   *  the older one it still answers to. */
  private fun noMicrophone(options: String?): Boolean =
    options.orEmpty().split(',').any { it.trim() == "nm" || it.trim().endsWith(".noMicrophoneKey") }

  private val secret = Regex(
    listOf(
      "pass[ -]?(word|code|phrase|key)", "\\bpin\\b", "\\b(otp|2fa|mfa|totp)\\b",
      "\\bone[ -]?time\\b", "\\b(\\d|six|four)[ -]?digit",
      "\\b(verification|security|confirmation|authentication|authenticator|log[ -]?in|sign[ -]?in|access|backup|recovery|sms)[ -]?code",
      "\\b(cvv|cvc|cvn|csc)2?\\b", "\\b(card|account|routing|passport|licen[cs]e|tax)[ -]?(number|no\\b|num\\b|#)",
      "\\b(credit|debit)[ -]?card", "\\biban\\b", "\\bssn\\b", "social[ -]security",
      "\\b(recovery|seed|secret)[ -](phrase|words)", "\\b(secret|private|api)[ -]key",
    ).joinToString("|"),
    RegexOption.IGNORE_CASE,
  )
}
