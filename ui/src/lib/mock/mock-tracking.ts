// Trackers, their readings and Karma. The records other parts of the mock
// read too are in `mock-db.ts`.

import type {
  Deed,
  KarmaReport,
  SiddhiEarned,
  Reading,
  ReadingQuery,
  Tracker,
  TrackerDay,
  TrackerKind,
} from '../types'
import { VaultError } from '../types'
import { addDays, isoDate } from '../time'
import {
  FINISHED_POINTS,
  JOURNAL_POINTS,
  RETURN_POINTS,
  habitPoints,
  scoreDay,
  standingFor,
  taskPoints,
} from '../trackers/karma'
import { mockMeasureDays } from './mock-plans'
import { mockMeasuredDays, mockMeasureUnit } from './mock-measures'
import { mockScreenMinutes } from './mock-screentime'
import { mockHealthDaily } from './mock-health'
import {
  str,
  iso,
  day,
  items,
  logs,
  trackers,
  journals,
  entries,
  projects,
  tasks,
  blocks,
  goals,
  purposeOfBlock,
  samePurpose,
  localDayOf,
  takeId,
} from './mock-db'
/**
 * A fortnight of readings, generated rather than typed out.
 *
 * Deterministic on purpose -- a mock that reshuffles itself every reload is
 * no use for judging a layout. The shape is meant to be *realistic* rather
 * than tidy: the walk is missed twice, the headaches cluster, and two of the
 * runs are on days with no journal entry at all, because a reading does not
 * require one.
 */
const readings: Reading[] = (() => {
  const out: Reading[] = []
  let n = 0
  const push = (
    trackerId: string,
    daysAgo: number,
    value: number,
    hour: number | null,
    note = '',
  ) => {
    const d = new Date()
    d.setDate(d.getDate() - daysAgo)
    const p = (x: number) => String(x).padStart(2, '0')
    const localDate = `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`
    let at: string | null = null
    if (hour !== null) {
      const t = new Date(d)
      t.setHours(hour, (n * 7) % 60, 0, 0)
      at = t.toISOString()
    }
    out.push({
      id: `r-${n++}`,
      journalId: 'j-daily',
      trackerId,
      entryId: null,
      localDate,
      at,
      tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
      value,
      note,
      createdAt: at ?? iso(daysAgo),
      updatedAt: at ?? iso(daysAgo),
    })
  }
  for (let d = 0; d < 15; d++) {
    if (d !== 4 && d !== 11) push('t-walk', d, 1, 8 + (d % 3))
    push('t-vitd', d, 1000, 8)
    if (d % 3 === 0) push('t-read', d, 15 + ((d * 7) % 30), null)
    if ([1, 3, 6, 8, 13].includes(d)) push('t-run', d, 25 + ((d * 5) % 20), 7)
    if ([2, 3, 9].includes(d)) push('t-head', d, 3 + (d % 4), 15, d === 3 ? 'after the flight' : '')
    if (d === 3) push('t-head', d, 6, 21)
    if ([2, 5, 6, 12].includes(d)) push('t-drink', d, 1, 20)
  }
  return out
})()

/**
 * The filter `list_readings` and `tracker_days` share, as the store does.
 *
 * `paginate` is the one thing they do not share: a cap belongs to a list,
 * and an aggregate that honoured it would return silently partial totals.
 * The real backend leaves `LIMIT` out of its `GROUP BY` for the same reason.
 */
function matchReadings(q: ReadingQuery, paginate = true): Reading[] {
  return readings
    .filter((r) => {
      if (q.journalId && r.journalId !== q.journalId) return false
      if (q.trackerIds?.length && !q.trackerIds.includes(r.trackerId)) return false
      if (q.entryId && r.entryId !== q.entryId) return false
      if (q.from && r.localDate < q.from) return false
      if (q.to && r.localDate > q.to) return false
      if (q.timedOnly && !r.at) return false
      return true
    })
    .sort(
      (a, b) =>
        a.localDate.localeCompare(b.localDate) ||
        (a.at ?? '').localeCompare(b.at ?? '') ||
        a.id.localeCompare(b.id),
    )
    .slice(0, (paginate ? q.limit : null) ?? undefined)
}

/** One row per tracker per day, recorded and derived -- `tracker_days`. */
export function trackerDaysOf(q: ReadingQuery): TrackerDay[] {
  const days = new Map<string, TrackerDay>()
  for (const r of matchReadings(q, false)) {
    const key = `${r.localDate}/${r.trackerId}`
    const d = days.get(key) ?? {
      trackerId: r.trackerId,
      date: r.localDate,
      count: 0,
      sum: 0,
      max: 0,
      firstAt: null,
      lastAt: null,
    }
    d.count += 1
    d.sum += r.value
    d.max = Math.max(d.max, r.value)
    if (r.at) {
      d.firstAt = d.firstAt && d.firstAt < r.at ? d.firstAt : r.at
      d.lastAt = d.lastAt && d.lastAt > r.at ? d.lastAt : r.at
    }
    days.set(key, d)
  }
  for (const d of derivedDays(q)) days.set(`${d.date}/${d.trackerId}`, d)
  return [...days.values()].sort(
    (a, b) => a.date.localeCompare(b.date) || a.trackerId.localeCompare(b.trackerId),
  )
}

/**
 * `karma`, from the mock's own records, by the rules `karma.ts` mirrors.
 *
 * Karma "started" a fortnight ago here rather than today, which is what a
 * real vault does on its first read: the mock's readings reach back fifteen
 * days, and a heatmap with one square on it shows nothing worth checking.
 * Time on goals is left out -- the mock's blocks are a week of fixtures, not
 * a history.
 */
export function mockKarma(from: string, to: string): KarmaReport {
  const since = day(14)
  const today = day(0)
  const byDay = new Map<string, Deed[]>()
  const add = (date: string, deed: Deed) => {
    if (date < since || date > today || deed.points === 0) return
    const list = byDay.get(date) ?? []
    list.push(deed)
    byDay.set(date, list)
  }
  for (const t of tasks) {
    if (t.status !== 'done' || !t.completedAt || t.assignee === 'assistant') continue
    const project = projects.find((p) => p.id === t.projectId)
    add(isoDate(new Date(t.completedAt)), {
      kind: 'task',
      label: t.title,
      points: taskPoints(!!t.purpose || !!project?.purpose),
    })
  }
  const days = trackerDaysOf({ from: since, to: today })
  const aimsOf = (trackerId: string) =>
    goals.flatMap((g) => g.targets ?? []).filter((t) => t.metric === trackerId)
  for (const tracker of trackers) {
    // A return: the first kept day after two or more missed in a row, once a
    // week per tracker, and only once there was something to come back to.
    const keptOn = new Set<string>()
    let lastReturn = ''
    let seen = false
    const mine = days
      .filter((d) => d.trackerId === tracker.id)
      .sort((a, b) => a.date.localeCompare(b.date))
    for (const d of mine) {
      const points = habitPoints(tracker, aimsOf(tracker.id), d)
      add(d.date, { kind: 'habit', label: tracker.name, points })
      if (points <= 0) continue
      const missed = !keptOn.has(addDays(d.date, -1)) && !keptOn.has(addDays(d.date, -2))
      if (seen && missed && (!lastReturn || d.date > addDays(lastReturn, 7))) {
        add(d.date, { kind: 'return', label: tracker.name, points: RETURN_POINTS })
        lastReturn = d.date
      }
      keptOn.add(d.date)
      seen = true
    }
  }
  const wrote = new Set(
    entries.filter((e) => e.journalId !== 'j-assistant').map((e) => e.localDate),
  )
  for (const date of wrote) {
    add(date, { kind: 'journal', label: 'Wrote in the journal', points: JOURNAL_POINTS })
  }
  for (const log of logs) {
    if (log.event !== 'finished' && log.event !== 'revisited') continue
    const item = items.find((i) => i.id === log.itemId)
    add(log.date, { kind: 'finished', label: item?.title ?? '', points: FINISHED_POINTS })
  }
  const scored = [...byDay].sort(([a], [b]) => a.localeCompare(b)).map(([d, l]) => scoreDay(d, l))
  const total = scored.reduce((sum, d) => sum + d.net, 0)
  const siddhis: SiddhiEarned[] = []
  const good = scored.find((d) => d.net >= 50)
  if (good) {
    siddhis.push({
      siddhi: 'firstGoodDay',
      on: good.date,
      evidence: `${good.net} Karma on one day.`,
    })
  }
  return {
    since,
    total,
    today: scored.find((d) => d.date === today)?.net ?? 0,
    days: scored.filter((d) => d.date >= from && d.date <= to),
    rules: 2,
    standing: standingFor(total),
    siddhis,
  }
}

/**
 * A derived tracker's days, worked out the way the vault's `derived_days`
 * does: actual minutes of blocks whose resolved purpose is the tracker's own
 * (an area counting its goals too), or library items finished or re-read,
 * per day. Nothing derived was ticked on a page, beside an entry, or at a
 * known minute, so a query asking for any of those gets none.
 */
function derivedDays(q: ReadingQuery): TrackerDay[] {
  if (q.recordedOnly || q.journalId || q.entryId || q.timedOnly) return []
  const within = (d: string) => (!q.from || d >= q.from) && (!q.to || d <= q.to)
  const out: TrackerDay[] = []
  for (const t of trackers) {
    if (!t.source || t.source.type === 'manual') continue
    if (q.trackerIds?.length && !q.trackerIds.includes(t.id)) continue
    const byDay = new Map<string, number>()
    if (t.source.type === 'time') {
      const mine = t.purpose
      if (!mine) continue
      for (const b of blocks) {
        if (b.kind !== 'actual' || !within(b.localDate)) continue
        const p = purposeOfBlock(b)
        const counts =
          samePurpose(p, mine) ||
          (mine.type === 'area' &&
            p?.type === 'goal' &&
            goals.find((g) => g.id === p.id)?.areaId === mine.id)
        if (!counts) continue
        const minutes = Math.max(
          0,
          Math.round((new Date(b.end).getTime() - new Date(b.start).getTime()) / 60_000),
        )
        byDay.set(b.localDate, (byDay.get(b.localDate) ?? 0) + minutes)
      }
    } else if (t.source.type === 'screenTime') {
      // Minutes of screen time a day, from `mock-screentime.ts`'s spans --
      // all of it, one category's, or one app's or site's by its key.
      const minutes = mockScreenMinutes(q.from, q.to, t.source.category, t.source.item)
      for (const [date, value] of minutes) byDay.set(date, Math.round(value))
    } else if (t.source.type === 'health') {
      // One value a day from `mock-health.ts`'s samples: a metric under its
      // stat, an in-range share as a percentage.
      for (const [date, value] of mockHealthDaily(t.source.metric, t.source.stat, q.from, q.to)) {
        byDay.set(date, value)
      }
    } else if (t.source.type === 'tasksDone' || t.source.type === 'workouts') {
      // Worked out from the mock's tasks and workouts: see `mock-plans.ts`.
      for (const [date, value] of mockMeasureDays(t)) if (within(date)) byDay.set(date, value)
    } else if (t.source.type === 'measure') {
      // A day's median of its meetings: see `mock-measures.ts`.
      const days = mockMeasuredDays(t, q.from ?? '0000-01-01', q.to ?? '9999-12-31')
      for (const [date, value] of days) byDay.set(date, value)
    } else if (t.source.type === 'finished') {
      const kindId = t.source.kindId ?? null
      for (const log of logs) {
        if (log.event !== 'finished' && log.event !== 'revisited') continue
        if (!within(log.date)) continue
        if (kindId && items.find((i) => i.id === log.itemId)?.kindId !== kindId) continue
        byDay.set(log.date, (byDay.get(log.date) ?? 0) + 1)
      }
    }
    for (const [date, value] of byDay) {
      // A loudness is below nought and is a value all the same.
      if (value <= 0 && t.source.type !== 'measure') continue
      out.push({
        trackerId: t.id,
        date,
        count: 1,
        sum: value,
        max: value,
        firstAt: null,
        lastAt: null,
      })
    }
  }
  return out
}

/** A derived day as the one reading it stands for. The id holds still. */
function derivedReading(d: TrackerDay): Reading {
  return {
    id: `derived-${d.trackerId}-${d.date}`,
    journalId: null,
    trackerId: d.trackerId,
    entryId: null,
    localDate: d.date,
    at: null,
    tz: 'UTC',
    value: d.sum,
    note: '',
    createdAt: iso(0),
    updatedAt: iso(0),
  }
}

/** The vault refuses to be told what it works out for itself. */
function refuseDerived(tracker: Tracker | undefined) {
  if (tracker?.source && tracker.source.type !== 'manual') {
    throw new VaultError(
      'invalid',
      `“${tracker.name}” is worked out from what the vault already records, and cannot be recorded by hand`,
    )
  }
}

/** What the real vault does on the way in: a value has to mean something. */
function clampReading(tracker: Tracker | undefined, value: number): number {
  if (!Number.isFinite(value)) return 0
  if (!tracker) return Math.max(0, value)
  if (tracker.kind === 'check') return value > 0 ? 1 : 0
  if (tracker.kind === 'scale') return Math.min(Math.max(value, 0), tracker.scaleMax)
  return Math.max(0, value)
}

export const MOCK_TRACKING_COMMANDS: ReadonlySet<string> = new Set([
  'new_tracker',
  'list_readings',
  'tracker_days',
  'karma',
  'log_reading',
  'save_reading',
  'delete_reading',
  'list_trackers',
  'save_tracker',
  'merge_trackers',
  'delete_tracker',
])

/** Answers the commands above, as the service would. */
export function mockTracking(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'new_tracker': {
      const now = new Date().toISOString()
      return {
        id: `t-${takeId()}`,
        name: str(args.name),
        kind: args.kind as TrackerKind,
        icon: 'dot',
        color: '#e11d48',
        unit: '',
        defaultValue: 1,
        scaleMax: 10,
        onCalendar: false,
        archived: false,
        sortOrder: 0,
        createdAt: now,
        updatedAt: now,
      } satisfies Tracker
    }

    case 'list_readings': {
      const q = (args.query ?? {}) as ReadingQuery
      const derived = derivedDays(q).map(derivedReading)
      const all = [...matchReadings(q, false), ...derived].sort(
        (a, b) =>
          a.localDate.localeCompare(b.localDate) ||
          (a.at ?? '').localeCompare(b.at ?? '') ||
          a.id.localeCompare(b.id),
      )
      return all.slice(0, q.limit ?? undefined).map((r) => structuredClone(r))
    }

    case 'tracker_days': {
      return trackerDaysOf(args.query ?? {})
    }

    case 'karma': {
      return mockKarma(str(args.from), str(args.to))
    }

    case 'log_reading': {
      const date = str(args.date)
      const today = day(0)
      const at = (args.at as string | null) ?? (date === today ? new Date().toISOString() : null)
      const tracker = trackers.find((t) => t.id === args.trackerId)
      refuseDerived(tracker)
      const raw = Number(args.value)
      const value = clampReading(tracker, raw)
      const now = new Date().toISOString()
      const reading: Reading = {
        id: `r-${takeId()}`,
        // Both optional: a reading logged from the Overview or the tray was
        // ticked on no page at all.
        journalId: (args.journalId as string | null) ?? null,
        trackerId: str(args.trackerId),
        entryId: (args.entryId as string | null) ?? null,
        localDate: at ? localDayOf(at) : date,
        at,
        tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
        value,
        note: '',
        createdAt: now,
        updatedAt: now,
      }
      readings.push(reading)
      return structuredClone(reading)
    }

    case 'save_reading': {
      const r = structuredClone(args.reading as Reading)
      const tracker = trackers.find((t) => t.id === r.trackerId)
      refuseDerived(tracker)
      r.value = clampReading(tracker, r.value)
      r.updatedAt = new Date().toISOString()
      const i = readings.findIndex((x) => x.id === r.id)
      if (i >= 0) readings[i] = r
      else readings.push(r)
      return undefined
    }

    case 'delete_reading': {
      const i = readings.findIndex((r) => r.id === args.id)
      if (i >= 0) readings.splice(i, 1)
      return undefined
    }

    case 'list_trackers':
      return structuredClone(trackers)

    case 'save_tracker': {
      const t = structuredClone(args.tracker as Tracker)
      // `Tracker::normalize`, the parts a derived tracker depends on.
      if (t.source && t.source.type !== 'manual') {
        t.kind = 'amount'
        t.onCalendar = false
        // Screen time is counted in minutes too.
        t.unit = t.source.type === 'time' || t.source.type === 'screenTime' ? 'min' : ''
        if (t.source.type === 'measure') t.unit = mockMeasureUnit(t.source.measure)
      }
      const at = trackers.findIndex((x) => x.id === t.id)
      if (at >= 0) trackers[at] = t
      else trackers.push(t)
      return undefined
    }

    case 'merge_trackers': {
      const from = str(args.from)
      const into = str(args.into)
      let moved = 0
      for (const r of readings) {
        if (r.trackerId === from) {
          r.trackerId = into
          moved++
        }
      }
      const at = trackers.findIndex((t) => t.id === from)
      if (at >= 0) trackers.splice(at, 1)
      // Goal targets and experiment measures follow the readings.
      for (const g of goals) {
        for (const t of g.targets ?? []) if (t.metric === from) t.metric = into
        for (const e of g.experiments ?? []) {
          e.measures = [...new Set((e.measures ?? []).map((m) => (m === from ? into : m)))]
        }
      }
      // Every journal drawing the old chip draws the new one; left alone,
      // the strip would silently stop showing anything.
      for (const j of journals) {
        if (!j.shownTrackers.includes(from)) continue
        j.shownTrackers = j.shownTrackers.filter((id) => id !== from)
        if (!j.shownTrackers.includes(into)) j.shownTrackers.push(into)
      }
      return moved
    }

    case 'delete_tracker': {
      const id = str(args.id)
      const at = trackers.findIndex((t) => t.id === id)
      if (at >= 0) trackers.splice(at, 1)
      // Goal targets that measured it go with it, and so do experiment
      // measures that named it.
      for (const g of goals) {
        if (g.targets?.some((t) => t.metric === id))
          g.targets = g.targets.filter((t) => t.metric !== id)
        for (const e of g.experiments ?? []) e.measures = (e.measures ?? []).filter((m) => m !== id)
      }
      let gone = 0
      for (let i = readings.length - 1; i >= 0; i--) {
        if (readings[i]!.trackerId === id) {
          readings.splice(i, 1)
          gone++
        }
      }
      return gone
    }
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}
