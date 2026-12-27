// Where a model's address is: on this computer, on the home network, or
// elsewhere. The same rules as `is_loopback` and `is_home_network_http` in
// `jatayu_core::llm`, which decide for real.

import { isLoopback } from '../assistant/agent'

/** What is said beside a model reached over plain http on the home network. */
export const HOME_NETWORK_NOTE = 'Sent without encryption on your home network.'

const HOME_NAMES = ['.local', '.lan', '.home.arpa', '.internal']

/** 10/8, 172.16/12, 192.168/16 and 100.64/10, by an address's first two
 *  numbers. */
function isHomeIpv4(first: number, second: number): boolean {
  return (
    first === 10 ||
    (first === 172 && second >= 16 && second < 32) ||
    (first === 192 && second === 168) ||
    (first === 100 && second >= 64 && second < 128)
  )
}

/** fc00::/7, fe80::/10, and a home IPv4 address written as IPv6. */
function isHomeIpv6(host: string): boolean {
  const mapped = /^::ffff:([0-9a-f]{1,4}):[0-9a-f]{1,4}$/.exec(host)?.[1]
  if (mapped) {
    const high = parseInt(mapped, 16)
    return isHomeIpv4(high >> 8, high & 0xff)
  }
  const first = parseInt(host.split(':')[0] || '0', 16)
  return (first & 0xfe00) === 0xfc00 || (first & 0xffc0) === 0xfe80
}

/** Whether `baseUrl` is plain http to another computer on the home network: a
 *  private or link-local address, or a name only that network answers. */
export function isHomeHttp(baseUrl: string | null | undefined): boolean {
  const url = baseUrl?.trim()
  if (!url || !url.startsWith('http://') || isLoopback(url)) return false
  let host: string
  try {
    host = new URL(url).hostname.toLowerCase()
  } catch {
    return false
  }
  if (host.startsWith('[')) return isHomeIpv6(host.slice(1, -1))
  const ipv4 = /^(\d+)\.(\d+)\.\d+\.\d+$/.exec(host)
  if (ipv4) return isHomeIpv4(Number(ipv4[1]), Number(ipv4[2]))
  return !host.includes('.') || HOME_NAMES.some((ending) => host.endsWith(ending))
}

/** Whether a model at `baseUrl` is asked with no key unless one is set. */
export function needsNoKey(baseUrl: string | null | undefined): boolean {
  return isLoopback(baseUrl ?? null) || isHomeHttp(baseUrl)
}
