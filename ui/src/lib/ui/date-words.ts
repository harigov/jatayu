// Dates and times as people write them, for the fields that take one:
// "tomorrow", "fri", "next tue", "dec 4", "in 3 days"; "9", "9:30", "930", "9pm".
//
// The quick-add line has a stricter grammar of its own (`lib/todo/quickadd.ts`),
// because there a word it wrongly takes for a date disappears from the title.
// Here the whole line is meant as a date, so more spellings are safe to accept.
// Nothing is guessed: what is not understood is `null`, and the field says so.

import { dateFormat } from '../format'
import {
  addDays,
  addMonths,
  isoDate,
  locale,
  nextWeekday,
  pad2,
  startOfDay,
  todayIso,
} from '../time'
import { parseDueDate } from '../todo/quickadd'

const MONTHS = ['jan', 'feb', 'mar', 'apr', 'may', 'jun', 'jul', 'aug', 'sep', 'oct', 'nov', 'dec']

/** A real calendar day, or null: the 31st of February is not the 3rd of March. */
function day(year: number, month: number, date: number): string | null {
  const probe = new Date(year, month - 1, date)
  probe.setFullYear(year)
  return probe.getMonth() === month - 1 && probe.getDate() === date ? isoDate(probe) : null
}

/** Without its accents, as a word is compared. */
const bare = (word: string) => word.normalize('NFD').replace(/\p{M}/gu, '')

/** The month a word begins, 1 to 12: this place's own first ("Dez", "août",
 *  none where it could be two, as "jui"), then "dec", "December", "sept". */
function monthOf(word: string): number {
  if (word.length < 3) return 0
  const said = bare(word)
  const begun = MONTHS.flatMap((_, i) => {
    const at = new Date(2001, i, 1)
    const names = [
      dateFormat({ month: 'long' }).format(at),
      // As it stands in a date, where some languages turn the ending.
      ...dateFormat({ day: 'numeric', month: 'long' }).format(at).split(' '),
      ...dateFormat({ day: 'numeric', month: 'short' }).format(at).split(' '),
    ]
    return names.some((n) => bare(n.toLowerCase().replace(/\./g, '')).startsWith(said))
      ? [i + 1]
      : []
  })
  return begun.length === 1 ? begun[0]! : MONTHS.indexOf(word.slice(0, 3)) + 1
}

/** With no year said, the next time that day comes round. */
function upcoming(month: number, date: number, today: string): string | null {
  const year = Number(today.slice(0, 4))
  const here = day(year, month, date)
  if (here && here >= today) return here
  return day(year + 1, month, date) ?? here
}

/** Whether this place writes the day before the month: 4/12 for December 4. */
function dayFirst(): boolean {
  const parts = new Intl.DateTimeFormat(locale()).formatToParts(new Date(2000, 0, 2))
  return parts.findIndex((p) => p.type === 'day') < parts.findIndex((p) => p.type === 'month')
}

/**
 * The day `text` says. Where nothing later than `latest` may be meant -- a
 * birthday, a diagnosis -- a day said without its year, or a weekday, is the
 * last one gone by and not the next to come.
 */
export function dateFromWords(
  text: string,
  today = todayIso(),
  latest?: string | null,
): string | null {
  const said = plain(text)
  const iso = coming(said, today)
  if (!iso || !latest || iso <= latest) return iso
  if (/^(?:this )?(?:sun|mon|tue|wed|thu|fri|sat)[a-z]*$/.test(said)) {
    const before = addDays(iso, -7)
    return before <= latest ? before : iso
  }
  const [year, month, date] = iso.split('-').map(Number)
  // A year in two figures is this century's until that has yet to come.
  if (/^\d{1,2}[/ -]\d{1,2}[/ -]\d{2}$/.test(said)) return day(year! - 100, month!, date!) ?? iso
  if (!/^(?:\p{L}+ \d{1,2}|\d{1,2} \p{L}+|\d{1,2}[/ -]\d{1,2})$/u.test(said)) return iso
  const last = Number(latest.slice(0, 4))
  const here = day(last, month!, date!)
  return (here && here <= latest ? here : day(last - 1, month!, date!)) ?? iso
}

function plain(text: string): string {
  return text
    .trim()
    .toLowerCase()
    .replace(/[,.]/g, ' ')
    .replace(/\b(\d{1,2})(st|nd|rd|th)\b/g, '$1')
    .replace(/\s+/g, ' ')
    .trim()
}

function coming(said: string, today: string): string | null {
  if (!said) return null
  if (said === 'yesterday') return addDays(today, -1)
  if (said === 'next week') return nextWeekday(today, 1)
  if (said === 'next month') return addMonths(today, 1)
  if (said === 'weekend' || said === 'this weekend') return nextWeekday(today, 6)

  const simple = parseDueDate(said, today)
  if (simple && !/^\d{1,3}$/.test(said)) return simple

  // "in 3 days", "3 weeks", "2 months"
  const later = /^(?:in )?(\d{1,3}) ?(day|week|month)s?$/.exec(said)
  if (later) {
    const n = Number(later[1])
    if (later[2] === 'month') return addMonths(today, n)
    return addDays(today, later[2] === 'week' ? n * 7 : n)
  }

  // "next tue": the one in the week after this one's.
  const next = /^(next|this) ([a-z]+)$/.exec(said)
  if (next) {
    const soon = parseDueDate(next[2]!, today)
    if (!soon) return null
    if (next[1] === 'this') return soon
    const monday = nextWeekday(today, 1)
    return soon < monday ? addDays(soon, 7) : soon
  }

  // "dec 4", "4 dec", either with a year
  const words = /^(?:(\p{L}+) (\d{1,2})|(\d{1,2}) (?:de )?(\p{L}+))(?: (?:de )?(\d{4}))?$/u.exec(
    said,
  )
  if (words) {
    const month = monthOf(words[1] ?? words[4]!)
    const date = Number(words[2] ?? words[3])
    if (!month) return null
    return words[5] ? day(Number(words[5]), month, date) : upcoming(month, date, today)
  }

  // "12/4", "4.12.2026", in this place's own order
  const figures = /^(\d{1,2})[/ -](\d{1,2})(?:[/ -](\d{2}|\d{4}))?$/.exec(said)
  if (figures) {
    const [a, b] = [Number(figures[1]), Number(figures[2])]
    const [month, date] = dayFirst() ? [b, a] : [a, b]
    if (!figures[3]) return month >= 1 && month <= 12 ? upcoming(month, date, today) : null
    const year = Number(figures[3])
    return day(year < 100 ? 2000 + year : year, month, date)
  }
  return null
}

/** "9", "9:30", "930", "9pm", "noon" as `HH:MM`. A bare hour from 1 to 6 is the
 *  afternoon: nobody sets a meeting for four in the morning by typing "4". */
export function timeFromWords(text: string): string | null {
  const said = text.trim().toLowerCase().replace(/\s+/g, '').replace(/\./g, '')
  if (said === 'noon') return '12:00'
  if (said === 'midnight') return '00:00'
  const m = /^(\d{1,2})(?::?(\d{2}))?(a|p|am|pm)?$/.exec(said)
  if (!m) return null
  let hour = Number(m[1])
  const minute = Number(m[2] ?? 0)
  const half = m[3]?.[0]
  if (half) {
    if (hour < 1 || hour > 12) return null
    hour = (hour % 12) + (half === 'p' ? 12 : 0)
  } else if (!m[2] && hour >= 1 && hour <= 6) hour += 12
  return hour < 24 && minute < 60 ? `${pad2(hour)}:${pad2(minute)}` : null
}

/** A day as a field says it: "Today", "Tomorrow", "Fri, Dec 4", with the year
 *  where it is not this one. */
export function dayInWords(iso: string, today = todayIso()): string {
  if (iso === today) return 'Today'
  if (iso === addDays(today, 1)) return 'Tomorrow'
  if (iso === addDays(today, -1)) return 'Yesterday'
  const year = iso.slice(0, 4) === today.slice(0, 4) ? undefined : 'numeric'
  return dateFormat({ weekday: 'short', month: 'short', day: 'numeric', year }).format(
    startOfDay(iso),
  )
}
