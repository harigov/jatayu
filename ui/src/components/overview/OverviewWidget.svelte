<script lang="ts">
  // What each widget actually draws.
  //
  // One component with a branch per type rather than twenty files. Every one
  // of these is between five and twenty lines of markup over data the store
  // has already fetched, and splitting them would mean twenty imports, twenty
  // prop contracts, and a shape somebody has to learn before adding the
  // twenty-first. The frame, the handles and the menu are `WidgetCard`; this
  // is only the contents.
  //
  // The editorial rule the four fixed panes were built under still holds and
  // is the reason the catalogue is a closed set: nothing is drawn that does
  // not change what somebody does next. Where a widget can be acted on it is
  // -- the habit chips log a reading, the goal meters open the goal in the
  // todo app, the timer stops -- because a number you cannot act on is a
  // number people stop reading.

  import { formatClock, formatMinutes, friendlyDate, plural, relativeTime } from '../../lib/format'
  import { calendar } from '../../lib/calendar/calendar.svelte'
  import { api } from '../../lib/api'
  import { overview } from '../../lib/overview/overview.svelte'
  import { ask, quick } from '../../lib/assistant/quick.svelte'
  import { purpose } from '../../lib/goals/purpose.svelte'
  import { proposals } from '../../lib/assistant/proposals.svelte'
  import { app } from '../../lib/state.svelte'
  import { todo } from '../../lib/todo/todo.svelte'
  import { notify } from '../../lib/ui/notify.svelte'
  import { tracking } from '../../lib/trackers/tracking.svelte'
  import { notes as noteStore } from '../../lib/notes/notes.svelte'
  import { byArea } from '../../lib/overview/balance'
  import type { AreaTotals } from '../../lib/overview/balance'
  import { boundsFor, describeStreak, MAX_SHIELDS, streakTarget } from '../../lib/trackers/habits'
  import { isMeasured, isUnknownSource, UNKNOWN_SOURCE_WORDS } from '../../lib/trackers/measures'
  import { addDays, localeWeekStart, startOfWeek } from '../../lib/time'
  import { currentDay } from '../../lib/today.svelte'
  import { formatValue } from '../../lib/trackers/tracker'
  import { formatMoney } from '../../lib/money/money'
  import { rowLine, sessionLine } from '../../lib/practice/practice'
  import { practice } from '../../lib/practice/practice.svelte'
  import { durationText } from '../../lib/health/health'
  import { formatDuration, itemName } from '../../lib/screentime/screentime'
  import { nowShelf, tasksForToday } from '../../lib/boards/dashboard'
  import type { Widget } from '../../lib/boards/dashboard'
  import type { Item, ScreenItem, Tracker } from '../../lib/types'
  import BalanceBars from '../overview/BalanceBars.svelte'
  import ColumnChart from '../ui/ColumnChart.svelte'
  import Cover from '../library/Cover.svelte'
  import HabitHeatmap from '../trackers/HabitHeatmap.svelte'
  import SpeakingCard from '../meetings/SpeakingCard.svelte'
  import Meter from '../ui/Meter.svelte'
  import ShareBar from '../ui/ShareBar.svelte'
  import StatTile from '../ui/StatTile.svelte'
  import TrackerIcon from '../trackers/TrackerIcon.svelte'
  import Icon from '../ui/Icon.svelte'
  import Loading from '../ui/Loading.svelte'
  import { rowsInList } from '../../lib/cards/rows'
  import { openGoal, openItem } from '../../lib/cards/open'
  import { proposedTomorrow } from '../../lib/cards/tomorrow'
  import { OVERVIEW_CARDS } from '../cards/registry'
  import type { Component } from 'svelte'

  const { widget }: { widget: Widget } = $props()

  // A card that declares no props is handed the widget all the same.
  const Card = $derived(OVERVIEW_CARDS[widget.type] as Component<{ widget: Widget }> | undefined)

  // Followed across midnight: an Overview left open overnight counts the
  // week and the streak up to the day it is, not the day it was opened.
  const today = $derived(currentDay())

  const weekStart = localeWeekStart()

  /**
   * The tracker a habit widget is about.
   *
   * Falls through to the first live tracker when nothing has been chosen, so
   * a widget added from the catalogue draws something immediately rather than
   * asking a question before it has said what it is.
   */
  const subject = $derived(
    (widget.subject ? tracking.tracker(widget.subject) : null) ?? tracking.live[0] ?? null,
  )

  /** Areas as slices, meetings counted beside your own record. */
  const areaSlices = $derived(
    overview.areas.map((r) => ({
      id: r.areaId ?? 'none',
      name: r.name,
      color: r.color,
      icon: r.icon,
      value: r.actualMinutes + r.eventMinutes,
      label: formatMinutes(r.actualMinutes + r.eventMinutes),
    })),
  )

  // ── the week, in words ───────────────────────────────────────────────
  //
  // The totals are rendered here and sent as prose rather than re-derived in
  // Rust, so the sentence and the bars above it cannot disagree about what
  // the week contained.
  //
  // Cached in `localStorage` against the ISO week, beside the layout, for the
  // reason the layout is there: it decides what is drawn, not what is true.
  // The cache is the load-bearing part -- without it this card bills somebody
  // every time they reopen the window.

  const weekKey = $derived(`jatayu:week-words:${overview.weekStart}`)

  let composing = $state(false)

  // Writable-derived: it re-reads when the week changes, and `writeTheWeek`
  // assigns straight into it after a run. A `$state` plus an `$effect` would
  // be the same thing with a frame of the previous week's sentence in it.
  let weekWords = $derived(localStorage.getItem(weekKey) ?? '')

  /** One line per area, as a model can read it. */
  function render(rows: AreaTotals[]): string {
    const lines = rows
      .filter((r) => r.actualMinutes + r.eventMinutes > 0)
      .map((r) => `${r.name}: ${formatMinutes(r.actualMinutes + r.eventMinutes)} recorded`)
    return lines.join('\n') || 'Nothing recorded.'
  }

  async function writeTheWeek() {
    composing = true

    // The week before, fetched here rather than left empty. The job's
    // instruction asks for "the one thing that changed most against the week
    // before" and forbids conclusions the numbers do not support -- so
    // sending nothing to compare against was asking for either an invented
    // comparison or a refusal, and this card's whole claim is the comparison.
    //
    // One extra query, on a button, once a week. `overview` holds only the
    // week on screen, and widening its load for a card that is off by default
    // would make every other card pay for this one.
    const priorStart = addDays(overview.weekStart, -7)
    const prior = await api
      .balance(priorStart, addDays(priorStart, 6))
      .then((report) => byArea(report, purpose.areas, purpose.goals))
      .catch(() => null)

    const text = await ask('overview.week', () =>
      api.quickWeekNote({
        thisWeek: render(overview.areas),
        // Empty rather than "Nothing recorded" when the query failed: the
        // instruction treats an absent field as nothing to compare with,
        // where a sentence saying nothing was recorded is a claim about a
        // week we did not actually read.
        lastWeek: prior ? render(prior) : '',
      }),
    )
    composing = false
    if (!text) return
    weekWords = text
    localStorage.setItem(weekKey, text)
  }

  /** Open goals, freshest first, with how far through their tasks they are. */
  const goalRows = $derived(
    purpose.goals
      .filter((g) => g.status === 'active' || g.status === 'paused')
      .map((goal) => {
        const a = purpose.activity.get(goal.id)
        const total = (a?.openTasks ?? 0) + (a?.doneTasks ?? 0)
        return {
          goal,
          area: purpose.area(goal.areaId),
          done: a?.doneTasks ?? 0,
          total,
          value: total === 0 ? 0 : (a?.doneTasks ?? 0) / total,
          minutes: a?.actualMinutes ?? 0,
        }
      })
      .sort((a, b) => b.total - a.total || a.goal.title.localeCompare(b.goal.title))
      .slice(0, 8),
  )

  /** The chosen tracker's window, a point a day, oldest first. */
  const series = $derived.by(() => {
    if (!subject) return []
    const days = widget.days ?? 30
    const byDate = new Map(
      overview.habitDays.filter((d) => d.trackerId === subject.id).map((d) => [d.date, d]),
    )
    return Array.from({ length: days }, (_, i) => {
      const date = addDays(today, -(days - 1 - i))
      const day = byDate.get(date)
      // The same rule the heatmap uses, and for the same reason: what a day
      // is *worth* depends on what the tracker is. A scale is the day's mean
      // -- three readings of "4" is a 4 kind of day, not a 12 kind of day.
      const value = !day
        ? 0
        : subject.kind === 'check'
          ? day.count
          : subject.kind === 'scale'
            ? day.count === 0
              ? 0
              : day.sum / day.count
            : day.sum
      return { date, value, label: formatValue(subject, value) }
    })
  })

  /**
   * Trackers, longest chain first. One that follows a measure has a chain only
   * once a goal asks something of it: that there were meetings is no habit.
   */
  const streaks = $derived(
    tracking.live
      .filter((tracker) => !isMeasured(tracker) || boundsOf(tracker).length > 0)
      .map((tracker) => ({ tracker, summary: overview.habit(tracker.id) }))
      .sort((a, b) => b.summary.streak - a.summary.streak),
  )

  /** The week's tasks, and what was finished on each of its days. */
  const weekTasks = $derived.by(() => {
    const rows = overview.weekTasks
    const done = rows.filter((t) => t.status === 'done')
    const perDay = overview.weekDays.map((date) => ({
      date,
      value: done.filter((t) => (t.completedAt ?? '').slice(0, 10) === date).length,
      label: '',
    }))
    for (const point of perDay) point.label = plural(point.value, 'task')
    return { scheduled: rows.length, done: done.length, perDay }
  })

  /**
   * Entries per week over the window, oldest first.
   *
   * Bucketed by week rather than by day, because writing is a weekly habit
   * for almost everybody who keeps a journal and a daily column chart of it
   * is a comb: two hundred slots, a dozen of them one high.
   */
  const writing = $derived.by(() => {
    const days = widget.days ?? 90
    const buckets = new Map<string, number>()
    for (let at = startOfWeek(addDays(today, -days), weekStart); at <= today;) {
      buckets.set(at, 0)
      at = addDays(at, 7)
    }
    // Counted from the buckets, not from `overview.entries`. The store
    // fetches the *longest* window any writing card asks for, so two cards
    // set to thirty days and a year read the same array -- and the shorter
    // one would have reported the longer one's totals under the words
    // "in this window", contradicting the chart drawn directly beneath it.
    let entries = 0
    let words = 0
    for (const entry of overview.entries) {
      const bucket = startOfWeek(entry.localDate, weekStart)
      if (!buckets.has(bucket)) continue
      buckets.set(bucket, (buckets.get(bucket) ?? 0) + 1)
      entries += 1
      words += entry.wordCount
    }
    return {
      entries,
      words,
      points: [...buckets].map(([date, value]) => ({
        date,
        value,
        label: plural(value, 'entry', 'entries'),
      })),
    }
  })

  function openNote(id: string) {
    // Not in a window of the Overview alone, which hands Notes to the main
    // window: the note would be opened in a store nothing here draws.
    void app.goTo('notes').then((went) => {
      if (went) void noteStore.openNote(id)
    })
  }

  /** The same Start as the Practice page's own, on the page it starts. */
  async function startPractice() {
    if (await app.goTo('practice')) await practice.startSession(null)
  }

  /**
   * A tap on a habit's chip. An unlit one logs; a lit one is not a second log
   * by accident -- see `tracking.tapLit` -- and either way the toast says what
   * happened and offers to put it back.
   */
  async function tapHabit(tracker: Tracker, done: boolean) {
    if (!done) {
      await tracking.log(tracker, tracker.defaultValue)
      return
    }
    const result = await tracking.tapLit(tracker, today)
    if (!result) return
    notify.info(result.message, {
      key: `habit:${tracker.id}`,
      action: { label: 'Undo', run: () => void result.undo() },
    })
  }

  /**
   * The tiny version of a habit, logged: what keeps the day on a hard one.
   * A check has no amount, so its tiny is a plain tick -- and a habit already
   * lit is left alone rather than logged twice.
   */
  async function tapTiny(tracker: Tracker, tiny: number) {
    await tracking.log(tracker, tracker.kind === 'check' ? 1 : tiny)
  }

  /** What every goal asks of one tracker: targets live on goals. */
  const boundsOf = (tracker: Tracker) =>
    boundsFor(
      purpose.goals.flatMap((g) => g.targets ?? []),
      tracker.id,
    )

  /** Why a tracker has no chain to show, where it can have none. */
  function noStreakWords(tracker: Tracker): string | null {
    return isUnknownSource(tracker) ? UNKNOWN_SOURCE_WORDS : null
  }

  /** The tiny amount of the tracker's habit target, when it has one. */
  function tinyOf(tracker: Tracker): number | null {
    const bounds = boundsOf(tracker)
    const tiny = streakTarget(bounds).tiny
    // The streak target is a days target; the amount's own target (the ring)
    // can be the one with the tiny, so look at every target with a minimum.
    const own = bounds.find((t) => t.tiny != null && t.min != null)
    return tiny ?? own?.tiny ?? null
  }

  /** "12 of last 14 days" -- how a habit has gone, before any streak. */
  function keptLine(trackerId: string): string | null {
    const c = overview.consistency(trackerId)
    if (!c || c.of === 0) return null
    return `${c.kept} of last ${c.of} ${c.unit}`
  }

  /** The Todo app's goals page, for a card that has none to show. */
  async function openGoals() {
    if (!(await app.goTo('todo'))) return
    await todo.setScope({ kind: 'goals' })
  }

  const tomorrowProposals = $derived(proposedTomorrow())

  /** Rows a list card draws: a few when narrow, a page's worth across. */
  const listRows = $derived(rowsInList(widget.size))

  /** "Tasks for today", what slipped first. Ticked rows stay until the next load. */
  const todayRows = $derived(tasksForToday(overview.todayTasks, today))

  async function openTask(id: string) {
    // Today's scope, which is where every one of these is listed: due today
    // or before, and open when the card was drawn.
    if (!(await app.goTo('todo'))) return
    await todo.setScope({ kind: 'today' })
    await todo.open(id)
  }

  // The three shelf cards share one branch: which shelf is the only thing
  // that differs, and `nowShelf` answers it by slug.
  const shelfSlug = $derived(nowShelf(widget.type))

  const shelf = $derived(
    shelfSlug ? (overview.goingShelves.find((k) => k.slug === shelfSlug) ?? null) : null,
  )

  const shelfItems = $derived(shelf ? overview.goingItems.filter((i) => i.kindId === shelf.id) : [])

  /**
   * What a shelf card says with nothing on it, naming the shelf -- by its
   * own name when it exists, and by the name the app gives it when it does
   * not, so "Watching now" on a vault with no TV shelf says which shelf it
   * was looking for rather than that nothing is happening.
   */
  const shelfEmpty = $derived.by(() => {
    if (!app.supportsLibrary) return 'The Library isn’t available on this device.'
    if (overview.loading && overview.goingShelves.length === 0) return 'Looking at the shelves…'
    const fallback: Record<string, [string, string]> = {
      book: ['Books', 'Reading'],
      series: ['TV Shows', 'Watching'],
      game: ['Games', 'Playing'],
    }
    const [name, verb]: [string, string] = shelf
      ? [shelf.name, shelf.verbs.active || 'Started']
      : (fallback[shelfSlug ?? ''] ?? ['this shelf', 'Started'])
    if (!shelf && overview.goingShelves.length > 0) {
      return `There is no ${name} shelf in the Library.`
    }
    return `Nothing on ${name} is under way. Mark one “${verb}” and it shows here.`
  })

  /** How far through, as words: "120 of 300 pages", "4 episodes". Null with nothing to say. */
  function progressLine(item: Item): string | null {
    const p = item.progress
    if (!p || p.position <= 0) return null
    if (p.total) {
      return p.unit
        ? `${p.position.toLocaleString()} of ${plural(p.total, p.unit)}`
        : `${p.position.toLocaleString()} of ${p.total.toLocaleString()}`
    }
    return p.unit ? plural(p.position, p.unit) : null
  }

  /** The share done, 0 to 1, where there is a finish line to measure against. */
  function progressShare(item: Item): number | null {
    const p = item.progress
    return p && p.total ? Math.min(Math.max(p.position / p.total, 0), 1) : null
  }

  /** What took the most of the day, whatever order the report listed it in. */
  function mostUsed(items: ScreenItem[]): ScreenItem | null {
    let best: ScreenItem | null = null
    for (const item of items) if (!best || item.secs > best.secs) best = item
    return best
  }

  $effect(() => {
    if (tomorrowProposals.length > 0) void proposals.markSeen(tomorrowProposals)
  })
</script>

{#if Card}
  <Card {widget} />
  <!-- ── On now ────────────────────────────────────────────────────── -->
{:else if widget.type === 'onNow'}
  {#if calendar.timer}
    <StatTile
      label={calendar.timer.title || 'Tracking'}
      value={formatMinutes(calendar.runningMinutes)}
      note="Running since {new Date(calendar.timer.since).toLocaleTimeString(undefined, {
        hour: '2-digit',
        minute: '2-digit',
      })}"
    >
      <button class="btn btn-outline" onclick={() => calendar.stopTimer()}>Stop</button>
    </StatTile>
  {:else}
    <StatTile value="Nothing" note="No timer is running.">
      <button class="btn btn-outline" onclick={() => calendar.startTimer({ type: 'adhoc' })}>
        Start one
      </button>
    </StatTile>
  {/if}
  <!-- ── Due today ─────────────────────────────────────────────────── -->
{:else if widget.type === 'dueToday'}
  <StatTile
    value={plural(overview.taskStats?.dueToday ?? 0, 'task')}
    note={(overview.taskStats?.overdue ?? 0) > 0
      ? `${plural(overview.taskStats?.overdue ?? 0, 'is', 'are')} already overdue`
      : 'Nothing has slipped.'}
    warn={(overview.taskStats?.overdue ?? 0) > 0}
  />
  <!-- ── Recorded today ────────────────────────────────────────────── -->
{:else if widget.type === 'recordedToday'}
  <StatTile
    value={formatMinutes(overview.recordedToday.logged)}
    note="{formatMinutes(overview.recordedToday.planned)} planned"
  />
  <!-- ── Today's habits ────────────────────────────────────────────── -->
{:else if widget.type === 'habitsToday'}
  {#if tracking.loggable.length === 0}
    <p class="dim">
      Nothing is tracked yet. “Log a habit” at the top of this page makes one out of what you type.
    </p>
  {:else}
    <div class="chips">
      {#each tracking.loggable as tracker (tracker.id)}
        {@const summary = overview.habit(tracker.id)}
        {@const done = summary.days.includes(today)}
        {@const tiny = tinyOf(tracker)}
        {@const kept = keptLine(tracker.id)}
        <span class="habit-wrap">
          <button
            class="habit-chip"
            class:on={done}
            style="--c: {tracker.color}"
            title={done
              ? tracker.kind === 'check'
                ? `${tracker.name} — done today. Tap to take it back`
                : `${tracker.name} — logged today. Tap to log another`
              : `Log ${tracker.name}`}
            aria-pressed={tracker.kind === 'check' ? done : undefined}
            onclick={() => void tapHabit(tracker, done)}
          >
            <TrackerIcon name={tracker.icon} color={tracker.color} size={22} solid={done} />
            <span class="cname">{tracker.name}</span>
            {#if summary.streak > 0}<span class="streak">{summary.streak}</span>{/if}
          </button>
          {#if tiny != null && !done}
            <button
              class="tiny-act"
              title="The tiny version, {formatValue(
                tracker,
                tiny,
              )}: it counts as kept on a hard day"
              aria-label="Log the tiny version of {tracker.name}"
              onclick={() => void tapTiny(tracker, tiny)}
            >
              tiny
            </button>
          {/if}
          {#if kept}<span class="kept-line">{kept}</span>{/if}
        </span>
      {/each}
    </div>
  {/if}
  <!-- ── Where the week went ───────────────────────────────────────── -->
{:else if widget.type === 'areaBalance'}
  <BalanceBars rows={overview.areas} />
  <p class="footnote">
    The bar is what you recorded; the hairline under it is what you planned. Meetings from
    subscribed calendars are the paler segment, counted beside your own record rather than added to
    it.
  </p>
  <!-- ── The week, in words ────────────────────────────────────────── -->
  <!-- Every other widget on this page is a number; none of them says "you
       logged eleven hours against Parent and two against Yourself, which is
       the reverse of the fortnight before". The catalogue's editorial rule is
       that a widget names something you would act on, and this one does.

       Behind a button and cached per week, not fired on mount. The Overview
       is the page the app opens on, and a card that made a request every time
       somebody reopened a window would bill them for reopening a window. -->
{:else if widget.type === 'weekInWords'}
  {#if weekWords}
    <p class="words">{weekWords}</p>
    <button class="footnote-btn" onclick={() => void writeTheWeek()} disabled={composing}>
      Write it again
    </button>
  {:else if composing}
    <Loading label="Reading the week…" />
  {:else if quick.enabled('overview.week')}
    <button class="btn btn-sm action" onclick={() => void writeTheWeek()}>
      <Icon name="sparkle" size={12} /> Write the week
    </button>
  {:else}
    <p class="footnote">Switch on “Write the week” under the quick model in Settings.</p>
  {/if}
  <!-- ── Share of your week ────────────────────────────────────────── -->
{:else if widget.type === 'areaShare'}
  <ShareBar slices={areaSlices} empty="No hours recorded in this week yet." />
  <!-- ── Gone quiet ────────────────────────────────────────────────── -->
{:else if widget.type === 'neglected'}
  {#if overview.neglectedAreas.length === 0}
    <p class="dim">Every area with a goal open has had something recorded against it.</p>
  {:else}
    <ul class="plain">
      {#each overview.neglectedAreas as row (row.area.id)}
        <li class="quiet-row">
          <span class="dot" style="background: {row.area.color}"></span>
          <span class="qname">{row.area.name}</span>
          <span class="dim">
            {row.days === null ? 'nothing ever recorded' : `${row.days} days`}
          </span>
        </li>
      {/each}
    </ul>
  {/if}
  <!-- ── Goals under way ───────────────────────────────────────────── -->
{:else if widget.type === 'goalProgress'}
  {#if goalRows.length === 0}
    <p class="dim">No goals are open. They live in the Todo app, under Goals.</p>
    <button class="btn btn-sm action" onclick={() => void openGoals()}>Open Goals</button>
  {:else}
    <div class="meters">
      {#each goalRows as row (row.goal.id)}
        <Meter
          label={row.goal.title}
          value={row.value}
          color={row.area?.color ?? 'var(--accent)'}
          note={row.total === 0
            ? row.minutes > 0
              ? `${formatMinutes(row.minutes)} recorded, no tasks yet`
              : 'Nothing points at this yet'
            : `${row.done} of ${plural(row.total, 'task')} done`}
          onpick={() => void openGoal(row.goal.id)}
        />
      {/each}
    </div>
  {/if}
  <!-- ── Goals, counted ────────────────────────────────────────────── -->
{:else if widget.type === 'goalTally'}
  {@const open = purpose.goals.filter((g) => g.status === 'active' || g.status === 'paused')}
  {@const done = purpose.goals.filter((g) => g.status === 'done')}
  <StatTile
    value={plural(open.length, 'goal')}
    note={done.length > 0 ? `${done.length} finished` : 'Nothing finished yet'}
  />
  <!-- ── Streaks ───────────────────────────────────────────────────── -->
{:else if widget.type === 'habitStreaks'}
  {#if streaks.length === 0}
    <p class="dim">Nothing is tracked yet.</p>
  {:else}
    <ul class="plain">
      {#each streaks as row (row.tracker.id)}
        {@const uncounted = noStreakWords(row.tracker)}
        {#if uncounted}
          <li class="streak-row">
            <TrackerIcon name={row.tracker.icon} color={row.tracker.color} size={18} />
            <span class="sname">{row.tracker.name}</span>
            <span class="dim">{uncounted}</span>
          </li>
        {:else}
          {@const c = overview.consistency(row.tracker.id)}
          <li class="streak-row">
            <TrackerIcon name={row.tracker.icon} color={row.tracker.color} size={18} />
            <span class="sname">{row.tracker.name}</span>
            <!-- Together, so that on a narrow card they wrap under one another
                 beside their own name. -->
            <span class="figures">
              {#if c && c.of > 0}
                <span class="kept-line">{c.kept} of last {c.of} {c.unit}</span>
              {:else if row.summary.rate !== null}
                <span class="dim">{Math.round(row.summary.rate * 100)}% kept</span>
              {/if}
              <span class="chain">
                {describeStreak(
                  c?.streak ?? row.summary.streak,
                  streakTarget(boundsOf(row.tracker)).per,
                )}
              </span>
              {#if c && c.shields > 0}
                <span
                  class="shields"
                  title="{c.shields} of {MAX_SHIELDS} shields: a missed {c.unit === 'days'
                    ? 'day'
                    : 'week'} is covered"
                  role="img"
                  aria-label="{c.shields} shield{c.shields === 1 ? '' : 's'} held"
                >
                  {#each { length: c.shields } as _, i (i)}
                    <svg viewBox="0 0 24 24" width="13" height="13" aria-hidden="true">
                      <path d="M12 3 5 6v5c0 4.5 3 8 7 10 4-2 7-5.5 7-10V6Z" />
                    </svg>
                  {/each}
                </span>
              {/if}
              {#if c && c.best > 0}<span class="dim">best {c.best}</span>{/if}
              {#if c && c.returns > 0}<span class="dim">came back {c.returns}×</span>{/if}
            </span>
          </li>
        {/if}
      {/each}
    </ul>
  {/if}
  <!-- ── A habit, day by day ───────────────────────────────────────── -->
{:else if widget.type === 'habitHeatmap'}
  {#if !subject}
    <p class="dim">Nothing is tracked yet.</p>
  {:else if isUnknownSource(subject)}
    <p class="dim">{subject.name}: {UNKNOWN_SOURCE_WORDS}.</p>
  {:else}
    <HabitHeatmap
      tracker={subject}
      days={overview.habitDays.filter((d) => d.trackerId === subject.id)}
      from={overview.habitFrom}
      to={today}
      {weekStart}
    />
  {/if}
  <!-- ── A number over time ────────────────────────────────────────── -->
{:else if widget.type === 'trackerChart'}
  {#if !subject}
    <p class="dim">Nothing is tracked yet.</p>
  {:else if isUnknownSource(subject)}
    <p class="dim">{subject.name}: {UNKNOWN_SOURCE_WORDS}.</p>
  {:else if isMeasured(subject)}
    <!-- Every meeting and the medians, not a column a day: a measure may be
         below nought, and changes of method have to show. -->
    <SpeakingCard days={widget.days ?? 30} tracker={subject} />
  {:else}
    <ColumnChart points={series} color={subject.color} unit={subject.unit} />
  {/if}
  <!-- ── Speaking ──────────────────────────────────────────────────── -->
{:else if widget.type === 'speaking'}
  <SpeakingCard days={widget.days ?? 30} id={widget.id} />
  <!-- ── This week, in tasks ───────────────────────────────────────── -->
{:else if widget.type === 'weekTasks'}
  <StatTile
    value="{weekTasks.done} of {weekTasks.scheduled}"
    note={weekTasks.scheduled === 0
      ? 'Nothing is dated to this week.'
      : 'dated to this week, and done'}
  />
  {#if weekTasks.scheduled > 0}
    <ColumnChart points={weekTasks.perDay} height={64} />
  {/if}
  <!-- ── Tasks, counted ────────────────────────────────────────────── -->
{:else if widget.type === 'taskTally'}
  <StatTile
    value={plural(overview.taskStats?.openTasks ?? 0, 'task')}
    note="{overview.taskStats?.doneTasks ?? 0} finished · {formatMinutes(
      overview.taskStats?.loggedMinutes ?? 0,
    )} logged"
  />
  <!-- ── On the shelves ────────────────────────────────────────────── -->
{:else if widget.type === 'shelves'}
  <StatTile
    value={plural(overview.libraryStats?.active ?? 0, 'thing')}
    note="under way · {overview.libraryStats?.finishedThisYear ?? 0} finished this year"
  />
  <!-- ── Tasks for today ───────────────────────────────────────────── -->
  <!-- The tick is the todo store's own (`overview.tickTask` hands it on),
       and a ticked row stays, struck through, until the next load -- so the
       same box takes a mistaken tick back. -->
{:else if widget.type === 'todayTasks'}
  {#if !app.supportsTasks}
    <p class="dim">Tasks aren’t available on this device.</p>
  {:else if todayRows.length === 0}
    <p class="dim">
      {overview.loading ? 'Reading the list…' : 'Nothing is due today, and nothing has slipped.'}
    </p>
  {:else}
    <ul class="plain">
      {#each todayRows.slice(0, listRows) as row (row.task.id)}
        {@const done = row.task.status === 'done'}
        {@const title = row.task.title.trim() || 'Untitled task'}
        <li class="task-row" class:done>
          <button
            class="tick"
            class:on={done}
            title={done ? 'Mark as not done' : 'Mark as done'}
            aria-label={done ? `Mark ${title} as not done` : `Mark ${title} as done`}
            onclick={() => void overview.tickTask(row.task)}
          >
            <Icon name={done ? 'check' : 'circle'} size={16} weight={1.6} />
          </button>
          <button class="notelink" onclick={() => void openTask(row.task.id)}>
            <span class="nname">{title}</span>
            {#if row.overdue && !done}
              <span class="late" title="Was due {friendlyDate(row.task.dueDate!)}">
                {widget.size === 'small'
                  ? 'Overdue'
                  : `Overdue · ${friendlyDate(row.task.dueDate!)}`}
              </span>
            {:else if row.task.dueTime}
              <span class="dim">{formatClock(row.task.dueTime)}</span>
            {/if}
          </button>
        </li>
      {/each}
    </ul>
    {#if todayRows.length > listRows}
      <p class="footnote">And {plural(todayRows.length - listRows, 'more task')}.</p>
    {/if}
  {/if}
  <!-- ── Reading, watching, playing now ────────────────────────────── -->
{:else if shelfSlug !== null}
  {#if shelfItems.length === 0}
    <p class="dim">{shelfEmpty}</p>
  {:else}
    <ul class="plain shelf-list">
      {#each shelfItems.slice(0, listRows) as item (item.id)}
        {@const line = progressLine(item)}
        {@const share = progressShare(item)}
        {@const tint = shelf?.color ?? 'var(--accent)'}
        <li>
          <button class="shelf-row" onclick={() => void openItem(item.id)}>
            <span class="shelf-cover">
              <Cover
                blob={item.cover}
                title={item.title}
                icon={shelf?.icon ?? ''}
                color={tint}
                drawn={52}
              />
            </span>
            <span class="shelf-text">
              <span class="nname">{item.title}</span>
              {#if item.creator}<span class="shelf-by">{item.creator}</span>{/if}
              {#if share !== null}
                <span class="shelf-bar" aria-hidden="true">
                  <span style="width: {share * 100}%; background: {tint}"></span>
                </span>
              {/if}
              {#if line && widget.size !== 'small'}<span class="shelf-by">{line}</span>{/if}
            </span>
          </button>
        </li>
      {/each}
    </ul>
    {#if shelfItems.length > listRows}
      <p class="footnote">
        And {(shelfItems.length - listRows).toLocaleString()} more on {shelf?.name}.
      </p>
    {/if}
  {/if}
  <!-- ── What you have written ─────────────────────────────────────── -->
{:else if widget.type === 'writing'}
  <StatTile
    value={plural(writing.entries, 'entry', 'entries')}
    note="{writing.words.toLocaleString()} words in this window"
  />
  <ColumnChart points={writing.points} height={64} />
  <!-- ── Notes you touched last ────────────────────────────────────── -->
  <!-- ── Money this month ──────────────────────────────────────────── -->
{:else if widget.type === 'moneyMonth'}
  {#if !app.supportsMoney}
    <p class="dim">Money isn’t available on this device.</p>
  {:else if !overview.moneyMonth}
    {#if overview.loading}
      <Loading label="Adding up the month…" />
    {:else}
      <p class="dim">Nothing to show for this month yet.</p>
    {/if}
  {:else}
    {@const m = overview.moneyMonth}
    <StatTile
      label="Left over"
      value={formatMoney(m.net, m.currency)}
      note={m.income === 0 && m.spending === 0
        ? 'Nothing recorded this month yet.'
        : `${formatMoney(m.income, m.currency)} in · ${formatMoney(m.spending, m.currency)} out`}
      warn={m.net < 0}
    >
      <button class="card-link foot" onclick={() => void app.goTo('money')}>Open Money</button>
    </StatTile>
  {/if}
  <!-- ── Practice ──────────────────────────────────────────────────── -->
{:else if widget.type === 'practice'}
  {#if !app.supportsPractice}
    <p class="dim">Practice isn’t available on this device.</p>
  {:else if !app.canShow('practice')}
    <p class="dim">Practice is turned off.</p>
  {:else if !overview.practiceHome}
    {#if overview.loading}
      <Loading label="Looking at what is due…" />
    {:else}
      <p class="dim">Nothing to show for today yet.</p>
    {/if}
  {:else}
    {@const home = overview.practiceHome}
    {@const cases = home.open.filter((row) => row.kind === 'case').slice(0, 2)}
    <p class="words">{sessionLine(home.session)}</p>
    {#if cases.length > 0}
      <ul class="plain cases">
        {#each cases as row (row.id)}
          <li>
            <button class="case" onclick={() => void practice.reveal(row.id)}>
              <span class="case-title">{row.title}</span>
              <span class="case-line">{rowLine(row)}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if home.session.cards > 0}
      <button class="btn btn-sm btn-primary action start" onclick={() => void startPractice()}>
        Start
      </button>
    {:else}
      <button class="card-link foot" onclick={() => void app.goTo('practice')}>Open Practice</button
      >
    {/if}
  {/if}
  <!-- ── Health today ──────────────────────────────────────────────── -->
{:else if widget.type === 'healthToday'}
  {#if !app.supportsHealth}
    <p class="dim">Health isn’t available on this device.</p>
  {:else if !overview.healthDay}
    {#if overview.loading}
      <Loading label="Reading today…" />
    {:else}
      <p class="dim">Nothing to show for today yet.</p>
    {/if}
  {:else}
    {@const day = overview.healthDay}
    {@const late = day.dosesDue.filter((d) => d.overdue).length}
    <dl class="facts">
      <div>
        <dt>Doses due</dt>
        <dd>
          {day.dosesDue.length === 0 ? 'None' : plural(day.dosesDue.length, 'dose')}
          {#if late > 0}<span class="late">· {late} overdue</span>{/if}
        </dd>
      </div>
      <div>
        <dt>Steps</dt>
        <dd>{day.activity.steps.toLocaleString()}</dd>
      </div>
      <div>
        <dt>Last night</dt>
        <dd>{day.sleep ? durationText(day.sleep.asleepMin) : 'Not recorded'}</dd>
      </div>
    </dl>
    <button class="card-link foot" onclick={() => void app.goTo('health')}>Open Health</button>
  {/if}
  <!-- ── Screen time today ─────────────────────────────────────────── -->
{:else if widget.type === 'screenToday'}
  {#if !app.supportsScreenTime}
    <p class="dim">Screen time isn’t available on this device.</p>
  {:else if !overview.screenToday}
    {#if overview.loading}
      <Loading label="Adding up today…" />
    {:else}
      <p class="dim">Nothing to show for today yet.</p>
    {/if}
  {:else}
    {@const r = overview.screenToday}
    {@const top = mostUsed(r.items)}
    <StatTile
      label="So far today"
      value={formatDuration(r.totalSecs)}
      note={top && r.totalSecs > 0
        ? `Most on ${itemName(top)}, ${formatDuration(top.secs)}`
        : 'Nothing recorded yet.'}
    >
      <button class="card-link foot" onclick={() => void app.goTo('screentime')}>
        Open Screen time
      </button>
    </StatTile>
  {/if}
  <!-- ── Notes you touched last ────────────────────────────────────── -->
{:else if widget.type === 'recentNotes'}
  {#if overview.notes.length === 0}
    <p class="dim">No notes yet.</p>
  {:else}
    <ul class="plain">
      {#each overview.notes as note (note.id)}
        <li>
          <button class="notelink" onclick={() => void openNote(note.id)}>
            <span class="nname">{note.title || 'Untitled note'}</span>
            <span class="dim">{relativeTime(note.updatedAt)}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  <!-- Nothing after this: a type with no card draws nothing rather
       than somebody else's notes. -->
{/if}

<style>
  .habit-wrap {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .tiny-act {
    padding: 0 var(--sp-2);
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius-pill);
    background: none;
    color: var(--fg-muted);
    font-size: var(--text-xs);
  }
  .tiny-act:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .kept-line {
    flex: none;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .shields {
    display: inline-flex;
    gap: 2px;
    color: var(--accent);
  }
  .shields svg {
    fill: color-mix(in oklab, currentColor 25%, transparent);
    stroke: currentColor;
    stroke-width: 2;
    stroke-linejoin: round;
  }

  .words {
    margin: 0;
    color: var(--fg);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .footnote-btn {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    margin-top: var(--sp-2);
    padding: 0;
    border: 0;
    background: none;
    color: var(--fg-subtle);
    font: inherit;
    font-size: var(--text-xs);
    cursor: pointer;
  }

  .footnote-btn:hover:not(:disabled) {
    color: var(--fg-muted);
  }

  /* The link under a card's figure: what it opens, in the accent. */
  .card-link.foot {
    align-self: flex-start;
    margin-top: var(--sp-2);
  }

  /* Health today: a label and its figure per line, the figures lined up. */
  .facts {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--sp-2) var(--sp-4);
    margin: 0;
  }
  .facts > div {
    display: contents;
  }
  .facts dt {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .facts dd {
    margin: 0;
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .facts + .card-link.foot {
    margin-top: var(--sp-3);
  }

  /* Practice: a case left open, its name over where it has got to. */
  .cases {
    margin-top: var(--sp-2);
  }
  .case {
    display: flex;
    flex-direction: column;
    width: 100%;
    padding: var(--sp-1) 0;
    text-align: left;
    overflow-wrap: anywhere;
  }
  .case-title {
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .case:hover .case-title {
    color: var(--accent);
  }
  .case-line {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .start {
    align-self: flex-start;
  }
  :global([data-phone]) .case {
    min-height: 44px;
    justify-content: center;
  }

  /* A card's one action, as a button: a faint footnote link is for the
     second thing on a card, not the only thing on it. */
  .action {
    margin-top: var(--sp-2);
  }

  .dim {
    margin: 0;
    color: var(--fg-faint);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .footnote {
    margin: var(--sp-3) 0 0;
    color: var(--fg-faint);
    font-size: var(--text-xs);
    line-height: var(--leading-normal);
  }

  .plain {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .meters {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }

  /* ── Today's habits ─────────────────────────────────────────────── */

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }

  .habit-chip {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    height: 38px;
    padding: 0 var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    background: var(--bg);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .habit-chip.on {
    border-color: color-mix(in oklab, var(--c) 55%, transparent);
    background: color-mix(in oklab, var(--c) 12%, transparent);
    color: var(--fg);
  }
  .habit-chip:hover {
    border-color: var(--border-strong);
  }
  .cname {
    max-width: 12rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .streak {
    padding: 0 6px;
    border-radius: var(--radius-pill);
    background: var(--bg-active);
    font-size: var(--text-xs);
    font-weight: 650;
    font-variant-numeric: tabular-nums;
  }

  /* ── Rows ───────────────────────────────────────────────────────── */

  .quiet-row,
  .streak-row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-base);
    color: var(--fg-muted);
  }

  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }

  .qname,
  .sname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg);
  }
  .streak-row .sname {
    flex: 1 1 8rem;
  }

  .figures {
    max-width: 62%;
    display: flex;
    flex: 0 1 auto;
    flex-wrap: wrap;
    justify-content: flex-end;
    align-items: center;
    gap: var(--sp-2);
    margin-left: auto;
    min-width: 0;
  }

  .chain {
    flex: none;
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--fg);
    font-variant-numeric: tabular-nums;
  }

  .notelink {
    display: flex;
    align-items: baseline;
    gap: var(--sp-3);
    width: 100%;
    padding: var(--sp-1) var(--sp-2);
    margin: 0 calc(var(--sp-2) * -1);
    border-radius: var(--radius-sm);
    text-align: left;
    color: var(--fg-muted);
    font-size: var(--text-base);
  }
  .notelink:hover {
    background: var(--bg-hover);
  }
  .nname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg);
  }

  /* Tasks for today: a circle to tick, and the row beside it to open.
     Two buttons rather than one, so a click meant for the title can never
     tick the task by landing a few pixels left. */
  .task-row {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .task-row .notelink {
    flex: 1;
    width: auto;
    min-width: 0;
    margin: 0;
  }
  /* The todo list's own tick (`TaskRow`), a size smaller for a card. */
  .tick {
    display: flex;
    flex: none;
    /* A 16 px circle is a hard target; the padding makes the button 28 px
       and the negative margin gives the row its height back. */
    padding: 6px;
    margin: -6px;
    color: var(--fg-faint);
    transition:
      color var(--fast) var(--ease),
      scale var(--fast) var(--ease);
  }
  .tick:hover {
    color: var(--accent);
    scale: 1.08;
  }
  .tick.on {
    color: var(--accent);
  }
  .task-row.done .nname {
    color: var(--fg-faint);
    text-decoration: line-through;
  }
  .late {
    flex: none;
    color: var(--danger);
    font-size: var(--text-sm);
  }

  /* The shelf cards: a small cover, the title and who made it, and how far
     in, as a hairline in the shelf's own colour. */
  .shelf-list {
    gap: var(--sp-2);
  }
  .shelf-row {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    width: 100%;
    padding: var(--sp-1) var(--sp-2);
    margin: 0 calc(var(--sp-2) * -1);
    border-radius: var(--radius-sm);
    text-align: left;
    color: var(--fg-muted);
    font-size: var(--text-base);
  }
  .shelf-row:hover {
    background: var(--bg-hover);
  }
  .shelf-cover {
    flex: none;
    width: 34px;
  }
  .shelf-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .shelf-text .nname {
    flex: none;
  }
  .shelf-by {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-faint);
    font-size: var(--text-xs);
  }
  .shelf-bar {
    display: block;
    height: 3px;
    margin-top: 2px;
    border-radius: var(--radius-pill);
    background: var(--bg-active);
    overflow: hidden;
  }
  .shelf-bar span {
    display: block;
    height: 100%;
  }

  /* ── A phone ────────────────────────────────────────────────────────
     The rows a card lists are things to press, and a pointer's row is not a
     fingertip's: each is at least 40 px tall, the tick's circle has a hit
     area well past its 16 px, and the names under "What's going on" are
     chips a thumb can land on. */
  :global([data-phone]) .notelink,
  :global([data-phone]) .shelf-row {
    min-height: 40px;
  }
  :global([data-phone]) .notelink:not(.mail-row),
  :global([data-phone]) .shelf-row {
    align-items: center;
  }
  :global([data-phone]) .tick {
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    margin: 0 -6px 0 -10px;
  }
  :global([data-phone]) .footnote-btn {
    min-height: 40px;
  }
  :global([data-phone]) .habit-chip {
    min-height: 44px;
  }
</style>
