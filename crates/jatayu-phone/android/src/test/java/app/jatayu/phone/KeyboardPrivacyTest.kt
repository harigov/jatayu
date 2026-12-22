package app.jatayu.phone

import android.text.InputType
import android.view.inputmethod.EditorInfo
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class KeyboardPrivacyTest {
  private val text = InputType.TYPE_CLASS_TEXT

  private fun isPrivate(type: Int = text, ime: Int = 0, options: String? = null, name: String? = null) =
    KeyboardPrivacy.isPrivate(type, ime, options, name)

  @Test
  fun a_password_is_private_shown_or_not() {
    for (variation in listOf(
      InputType.TYPE_TEXT_VARIATION_PASSWORD,
      InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD,
      InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD,
    )) {
      assertTrue(KeyboardPrivacy.isPassword(text or variation))
      assertTrue(isPrivate(text or variation))
    }
    assertTrue(KeyboardPrivacy.isPassword(InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_VARIATION_PASSWORD))
  }

  @Test
  fun a_field_of_digits_is_private_whatever_it_is_called() {
    assertTrue(isPrivate(InputType.TYPE_CLASS_NUMBER))
    assertTrue(isPrivate(InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_DECIMAL))
    assertTrue(isPrivate(InputType.TYPE_CLASS_PHONE))
    assertTrue(isPrivate(InputType.TYPE_CLASS_DATETIME))
  }

  @Test
  fun an_app_can_ask_to_be_left_alone() {
    assertTrue(isPrivate(ime = EditorInfo.IME_ACTION_SEND or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING))
    assertTrue(isPrivate(options = "nm"))
    assertTrue(isPrivate(options = "a=b, com.google.android.inputmethod.latin.noMicrophoneKey"))
    assertFalse(isPrivate(options = "com.example.enm"))
  }

  @Test
  fun a_field_of_letters_is_private_by_what_it_is_called() {
    for (name in listOf(
      "Password", "Enter your passcode", "PIN", "One-time code", "6-digit code", "Verification code", "CVV", "CVC2",
      "Card number", "Card no", "Credit card", "Account number", "IBAN", "SSN", "Social Security Number",
      "Recovery phrase", "API key", "card_number", "cardNumber", "edit_text_otp",
      "Sign in code", "Login code", "verificationCode", "otpCode", "securityCode", "oneTimeCode", "cvvInput", "apiKey",
      "txtPin", "userPassword", "PINCode", "OTPCode", "2FACode", "SSNField", "APIKey", "apikey", "otp1", "pin1",
      "Enter PIN", "PIN code", "Code", "Enter code", "Enter the code", "Auth code", "Account no.", "One-time password",
      "Expiry date", "MM/YY", "MM / YY", "Name on card", "Cardholder name",
    )) assertTrue(name, isPrivate(name = name))
  }

  @Test
  fun an_ordinary_field_is_not() {
    for (name in listOf(
      null, "", "Message", "Search", "Subject", "Add a comment", "Describe the code you want", "Spinning class",
      "What's happening?", "Shopping list", "Card title", "Account name", "Notes for the pass", "Postcode",
      "postalCode", "messageInput", "shippingAddress", "pinnedNote",
      "Pin a message", "Tell everyone what your Pin is about", "Add a pin", "One time I went to the shop",
      "Account no longer in use", "Zip code", "Paste your code here to have it explained", "Item 1",
    )) assertFalse("$name", isPrivate(name = name))
    assertFalse(isPrivate(text or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS, EditorInfo.IME_ACTION_NEXT))
    assertFalse(isPrivate(0))
  }
}
