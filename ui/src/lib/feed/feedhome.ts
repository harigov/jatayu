// The Feed's home: the figures its cards draw, worked out from what the Feed
// already keeps -- the sources with their unread counts, and the record of
// what was read, heard and watched. Pure, so the rules that go quietly wrong
// (a day on the wrong side of midnight, a show counted twice because its name
// differs in case) are tested. The state is `feedhome.svelte.ts`; the cards
// are `FeedPanel.svelte`.

/** How many days the activity chart covers. */
export const ACTIVITY_DAYS = 14

/** How far back "what you read most" looks. */
export const TOP_DAYS = 30

/** How many sources the two ranked cards list. */
export const RANKED = 5

/** What the cards need of a followed source. */
export interface HomeSource {
  id: string
  /** The name drawn for it, as the sidebar draws it. */
  title: string
  unread: number
}

/** What the cards need of one record of reading, hearing or watching. */
export interface HomeRecord {
  /** The show, the feed, or the shelf it came from, by name. */
  source: string
  mode: 'read' | 'listen' | 'watch'
  lastAt: string
}

export interface ActivityDay {
  /** `YYYY-MM-DD`, local. */
  date: string
  read: number
  heard: number
}

export interface TopSource {
  /** The followed source it matched; absent for a shelf, a folder in Files. */
  id: string | null
  title: string
  read: number
  heard: number
}

export interface BacklogRow {
  id: string
  title: string
  unread: number
  /** When the oldest unread story was published; absent until it is known. */
  oldestAt: string | null
  /** The oldest known is only the oldest of the newest few hundred. */
  more: boolean
}

/** Everything the Feed's cards draw. */
export interface FeedHomeData {
  unread: number
  upNext: number
  inProgress: number
  readThisWeek: number
  readLastWeek: number
  days: ActivityDay[]
  top: TopSource[]
  backlog: BacklogRow[]
}

const DAY_MS = 86_400_000

/** `YYYY-MM-DD` in local time. */
export function dayKey(at: Date): string {
  const m = String(at.getMonth() + 1).padStart(2, '0')
  const d = String(at.getDate()).padStart(2, '0')
  return `${at.getFullYear()}-${m}-${d}`
}

/** The local midnight `days` days before the one `now` is in. */
export function daysAgo(now: Date, days: number): Date {
  const at = new Date(now.getFullYear(), now.getMonth(), now.getDate())
  at.setDate(at.getDate() - days)
  return at
}

function isHeard(mode: HomeRecord['mode']): boolean {
  return mode !== 'read'
}

/** The last `n` days ending today, oldest first, each with what was read and heard. */
export function activityDays(
  records: readonly HomeRecord[],
  now: Date,
  n = ACTIVITY_DAYS,
): ActivityDay[] {
  const days: ActivityDay[] = []
  const at = new Map<string, ActivityDay>()
  for (let back = n - 1; back >= 0; back--) {
    const day = { date: dayKey(daysAgo(now, back)), read: 0, heard: 0 }
    days.push(day)
    at.set(day.date, day)
  }
  for (const r of records) {
    const when = new Date(r.lastAt)
    if (Number.isNaN(when.getTime())) continue
    const day = at.get(dayKey(when))
    if (!day) continue
    if (isHeard(r.mode)) day.heard += 1
    else day.read += 1
  }
  return days
}

/** How many records fall in the `days` days up to the end of today, `skip` days back. */
export function countBetween(
  records: readonly HomeRecord[],
  now: Date,
  days: number,
  skip = 0,
): number {
  const from = daysAgo(now, skip + days - 1).getTime()
  const to = daysAgo(now, skip - 1).getTime()
  let n = 0
  for (const r of records) {
    const t = new Date(r.lastAt).getTime()
    if (t >= from && t < to) n += 1
  }
  return n
}

function norm(name: string): string {
  return name.trim().toLowerCase()
}

/** The sources read and heard most in the last `days`, most first. */
export function topSources(
  records: readonly HomeRecord[],
  sources: readonly HomeSource[],
  now: Date,
  days = TOP_DAYS,
  limit = RANKED,
): TopSource[] {
  const from = daysAgo(now, days - 1).getTime()
  const byName = new Map<string, HomeSource>()
  for (const s of sources) if (!byName.has(norm(s.title))) byName.set(norm(s.title), s)
  const tally = new Map<string, TopSource>()
  for (const r of records) {
    const t = new Date(r.lastAt).getTime()
    if (!(t >= from) || !r.source.trim()) continue
    const key = norm(r.source)
    let row = tally.get(key)
    if (!row) {
      const known = byName.get(key)
      row = { id: known?.id ?? null, title: known?.title ?? r.source.trim(), read: 0, heard: 0 }
      tally.set(key, row)
    }
    if (isHeard(r.mode)) row.heard += 1
    else row.read += 1
  }
  return [...tally.values()]
    .sort((a, b) => b.read + b.heard - (a.read + a.heard) || a.title.localeCompare(b.title))
    .slice(0, limit)
}

/** The sources with the most unread, most first; none with nothing unread. */
export function backlogSources(sources: readonly HomeSource[], limit = RANKED): HomeSource[] {
  return sources
    .filter((s) => s.unread > 0)
    .sort((a, b) => b.unread - a.unread || a.title.localeCompare(b.title))
    .slice(0, limit)
}

/** How long ago `iso` was, in a few plain words: "today", "3 days", "2 weeks". */
export function ageWords(iso: string, now: Date): string {
  const then = new Date(iso).getTime()
  if (Number.isNaN(then)) return ''
  const days = Math.floor((now.getTime() - then) / DAY_MS)
  if (days < 1) return 'today'
  if (days < 14) return days === 1 ? '1 day' : `${days} days`
  if (days < 60) return `${Math.floor(days / 7)} weeks`
  if (days < 730) return `${Math.floor(days / 30)} months`
  return `${Math.floor(days / 365)} years`
}

/** The line under a backlog row: how many, and how old the oldest is. */
export function backlogNote(row: BacklogRow, now: Date): string {
  if (!row.oldestAt) return ''
  const age = ageWords(row.oldestAt, now)
  if (!age) return ''
  if (age === 'today') return 'Oldest is from today'
  return `Oldest is ${row.more ? 'at least ' : ''}${age} old`
}

/** One sentence under the chart: the fortnight in total, or that it was quiet. */
export function activitySentence(days: readonly ActivityDay[]): string {
  let read = 0
  let heard = 0
  for (const d of days) {
    read += d.read
    heard += d.heard
  }
  if (read + heard === 0) return 'Nothing read or played in this time.'
  const parts: string[] = []
  if (read > 0) parts.push(`${read.toLocaleString()} ${read === 1 ? 'story' : 'stories'} read`)
  if (heard > 0)
    parts.push(`${heard.toLocaleString()} ${heard === 1 ? 'episode' : 'episodes'} heard`)
  return `${parts.join(' and ')} in ${days.length} days.`
}

/** The note under "Read this week": how it compares with the week before. */
export function weekNote(thisWeek: number, lastWeek: number): string {
  if (lastWeek === 0) return thisWeek === 0 ? '' : 'Nothing the week before'
  if (thisWeek === lastWeek) return 'The same as last week'
  const by = Math.abs(thisWeek - lastWeek)
  return `${by.toLocaleString()} ${thisWeek > lastWeek ? 'more' : 'fewer'} than last week`
}
