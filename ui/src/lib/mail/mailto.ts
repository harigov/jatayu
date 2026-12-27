// What a `mailto:` address asks to have written. A stranger can have made the
// address, so only what the person can see on the compose sheet is taken: who
// it goes to, the copy line, the subject and the words. `bcc`, attachments and
// every other field are dropped.

import { escapeHtml } from '../editor/markdown'
import type { MailAddress } from '../types'
import type { MailContent } from './send-by-mail'

/** Percent escapes undone. Not a form's decoding: a `+` stays a `+`. */
function decode(text: string): string {
  try {
    return decodeURIComponent(text)
  } catch {
    return text
  }
}

function addresses(list: string): MailAddress[] {
  return list.split(',').flatMap((one) => {
    const named = /^\s*"?([^"<]*?)"?\s*<([^<>]*)>\s*$/.exec(one)
    const email = (named?.[2] ?? one).trim()
    return email.includes('@') ? [{ name: named?.[1]?.trim() ?? '', email }] : []
  })
}

/** The message `url` asks for, or `null` when it is not a `mailto:` address. */
export function mailtoContent(url: string): MailContent | null {
  const parts = /^mailto:([^?]*)(?:\?(.*))?$/is.exec(url.trim())
  if (!parts) return null
  const to = addresses(decode(parts[1] ?? ''))
  const cc: MailAddress[] = []
  const content: MailContent = {}
  for (const pair of (parts[2] ?? '').split('&')) {
    const at = pair.indexOf('=')
    if (at < 0) continue
    const name = decode(pair.slice(0, at)).toLowerCase()
    const value = decode(pair.slice(at + 1))
    if (name === 'to') to.push(...addresses(value))
    else if (name === 'cc') cc.push(...addresses(value))
    else if (name === 'subject') content.subject = value.replace(/[\r\n]+/g, ' ')
    else if (name === 'body' && value) {
      content.bodyHtml = value
        .split(/\r\n|\r|\n/)
        .map((line) => `<p>${escapeHtml(line)}</p>`)
        .join('')
    }
  }
  if (to.length > 0) content.to = to
  if (cc.length > 0) content.cc = cc
  return content
}
