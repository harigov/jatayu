package app.jatayu.phone

import org.junit.Assert.assertEquals
import org.junit.Assert.fail
import org.junit.Test

/** `Sealed.open` against RFC 8291's own worked example (Appendix A), and against a message that was changed. */
class SealedTest {
  private val key = Sealed.privateKey(Sealed.fromBase64url("q1dXpw3UpT5VOmu_cf_v6ih07Aems3njxI-JWgLcM94"))
  private val own = Sealed.fromBase64url(
    "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
  )
  private val auth = Sealed.fromBase64url("BTBZMqHH6r4Tts7J_aSIgg")
  private val message = Sealed.fromBase64url(
    "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN",
  )

  private fun opens(bytes: ByteArray): Boolean = try {
    Sealed.open(bytes, key, own, auth)
    true
  } catch (e: Sealed.Malformed) {
    false
  }

  @Test
  fun opensTheRfcExample() {
    val text = String(Sealed.open(message, key, own, auth), Charsets.UTF_8)
    assertEquals("When I grow up, I want to be a watermelon", text)
  }

  @Test
  fun aPublicKeyIsSixtyFiveBytes() {
    val pair = java.security.KeyPairGenerator.getInstance("EC")
    pair.initialize(java.security.spec.ECGenParameterSpec("secp256r1"))
    val made = pair.generateKeyPair()
    assertEquals(65, Sealed.point(made.public as java.security.interfaces.ECPublicKey).size)
  }

  @Test
  fun refusesWhatWasChanged() {
    for (at in listOf(0, 25, 90, message.size - 1)) {
      val changed = message.copyOf()
      changed[at] = (changed[at].toInt() xor 1).toByte()
      if (opens(changed)) fail("byte $at")
    }
    for (length in listOf(0, 20, 86, 102)) {
      if (opens(message.copyOf(length))) fail("length $length")
    }
  }
}
