// How a person on a contact shelf can be reached, from what is written on
// their card. A field holds whatever was typed in it, so only what has the
// shape of an address or a number gets a button.

/** The first of each, or `null` where there is none to press. */
export function contactWays(facts: Record<string, string>): {
  email: string | null
  phone: string | null
} {
  const first = (list: string | undefined) => (list ?? '').split(/[,;\n]/)[0]?.trim() ?? ''
  const email = first(facts.email)
  const phone = first(facts.phone)
  return {
    email: /^[^\s@<>?&#]+@[^\s@<>?&#]+\.[^\s@<>?&#]+$/.test(email) ? email : null,
    phone: /^\+?[\d\s().-]+$/.test(phone) && phone.replace(/\D/g, '').length >= 3 ? phone : null,
  }
}

/** The address that calls or messages `number`: its `+` and its digits. */
export function dialAddress(scheme: 'tel' | 'sms', number: string): string {
  const plus = number.trim().startsWith('+') ? '+' : ''
  return `${scheme}:${plus}${number.replace(/\D/g, '')}`
}
