// What somebody agrees to before their mail is read: the endpoints their models
// run on, as the backend spells them (`jatayu_core::llm`), joined with ", ".
// One served by a shared server starts with "server:".

import { providerLabel, providersLabel, staysHere } from '../accounts/accounts'
import { isLoopback, listedNames } from '../assistant/agent'
import type { ModelSettings } from '../types'

const SERVER = 'server:'

/** Whether `agreed` names every endpoint `asked` does -- the mail gate's own
 *  rule, `acknowledgement_covers`. */
export function consentCovers(
  agreed: string | null | undefined,
  asked: string | null | undefined,
): boolean {
  if (!agreed || !asked) return false
  const given = agreed.split(', ')
  return asked.split(', ').every((endpoint) => given.includes(endpoint))
}

/** The server's endpoints `ack` names, unmarked. */
function ofTheServer(ack: string | null | undefined): string[] {
  return (ack ?? '')
    .split(', ')
    .filter((named) => named.startsWith(SERVER))
    .map((named) => named.slice(SERVER.length))
}

function hostOf(endpoint: string): string {
  try {
    return new URL(endpoint).hostname
  } catch {
    return endpoint
  }
}

/** Who mail is sent to, in a sentence. With none of a server's models in
 *  `ack`, the person's own providers by name; otherwise theirs, then the
 *  server's by the addresses it sends to. */
export function consentSentTo(
  ack: string | null | undefined,
  settings: ModelSettings | null | undefined,
): string {
  const server = ofTheServer(ack)
  if (server.length === 0) return providersLabel(settings)
  const own = (ack ?? '')
    .split(', ')
    .filter((named) => !named.startsWith(SERVER))
    .map((endpoint) => providerLabel(endpoint))
  const away = server.filter((endpoint) => !isLoopback(endpoint)).map(hostOf)
  const theirs = away.length
    ? `your server’s AI, at ${listedNames([...new Set(away)])}`
    : 'your server’s AI, on the server itself'
  return listedNames([...new Set(own), theirs])
}

/** Whether mail is read where it is kept and sent nowhere. A server's models
 *  are never on the computer somebody is reading this on. */
export function consentStaysHere(
  ack: string | null | undefined,
  settings: ModelSettings | null | undefined,
): boolean {
  return ofTheServer(ack).length === 0 && staysHere(settings)
}
