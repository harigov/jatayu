// Run by scripts/check-sealed.sh on a Mac: `Sealed.open` against RFC 8291's
// own worked example (Appendix A), and against a message that was changed.

import CryptoKit
import Foundation

@main
struct SealedCheck {
  static func main() throws {
    let data = { (text: String) in Sealed.fromBase64url(text)! }
    let keys = Sealed.Keys(
      key: try P256.KeyAgreement.PrivateKey(
        rawRepresentation: data("q1dXpw3UpT5VOmu_cf_v6ih07Aems3njxI-JWgLcM94")),
      secret: data("BTBZMqHH6r4Tts7J_aSIgg"))
    precondition(
      keys.p256dh
        == "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4"
    )
    let message = data(
      "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN"
    )
    let text = String(decoding: try Sealed.open(message, with: keys), as: UTF8.self)
    precondition(text == "When I grow up, I want to be a watermelon", text)

    for at in [0, 25, 90, message.count - 1] {
      var changed = message
      changed[at] ^= 1
      precondition((try? Sealed.open(changed, with: keys)) == nil, "byte \(at)")
    }
    for length in [0, 20, 86, 102] {
      precondition((try? Sealed.open(message.prefix(length), with: keys)) == nil)
    }
    print("Sealed.swift opens RFC 8291's example, and nothing that was changed")
  }
}
