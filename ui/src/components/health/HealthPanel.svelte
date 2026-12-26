<script lang="ts">
  // One of Health's own cards, drawn from Health's store wherever it is placed:
  // on Health's own page (`healthBoard`) or on the Overview. Which card is
  // `widget.type` -- one of the `WIDGETS` entries whose `panelHost` is
  // 'health'. `board.section` is null on the Overview.
  //
  // This is the body only: `WidgetCard` draws the frame and the heading. What
  // is left of each block's old frame is its link ("All medications"), as a
  // small row at the foot of the body.
  //
  // Forms follow the question each answers, and each card has one thing to
  // look at first: a gauge for one score (readiness, calories), rings for
  // goals met together, a hypnogram for a night, a figure with its parts for a
  // day of glucose. A single ratio beside them is still a meter. Nothing here
  // judges a number. A trend arrow says which way a reading went, never
  // whether that is good; timing notes are notices after the fact, and the
  // assistant is never the one to change a dose.
  //
  // The dashboard hides a card with nothing in it (`healthPanelHasContent`,
  // in `HealthToday`); on the Overview, where a card is placed on purpose, it
  // stays and says so.

  import { onMount } from 'svelte'
  import type { Board } from '../../lib/boards/board.svelte'
  import { specOf, type Widget } from '../../lib/boards/dashboard'
  import { health, type HealthView } from '../../lib/health/health.svelte'
  import { app } from '../../lib/state.svelte'
  import {
    activityName,
    durationText,
    GLUCOSE_BANDS,
    GLUCOSE_COLORS,
    glucoseBandName,
    moodWord,
    SLEEP_STAGE_COLORS,
    stageName,
    sumNutrients,
    type GlucoseBand,
  } from '../../lib/health/health'
  import {
    ateAnything,
    hasActivity,
    MOST_READINGS,
    otherDay,
    ratio,
    readingLatest,
    sleepStrip,
    stageTotals,
    uncounted,
    uncountedLine,
  } from '../../lib/health/healthpanels'
  import { logMeal } from '../../lib/health/log-meal'
  import {
    dateFormat,
    formatInstantTime,
    friendlyDate,
    longDate,
    plural,
    relativeTime,
  } from '../../lib/format'
  import { changeNote, figureRuns } from '../../lib/ui/figure'
  import { isoDate, locale, minutesBetween, todayIso } from '../../lib/time'
  import type { DoseStatus, DueDose, Latest, Metric } from '../../lib/types'
  import Gauge from '../ui/charts/Gauge.svelte'
  import Rings from '../ui/charts/Rings.svelte'
  import Sparkline from '../ui/charts/Sparkline.svelte'
  import Figure from '../ui/Figure.svelte'
  import HealthBody from './HealthBody.svelte'
  import HealthHypnogram from './HealthHypnogram.svelte'
  import HealthTrends from './HealthTrends.svelte'
  import Icon from '../ui/Icon.svelte'
  import Loading from '../ui/Loading.svelte'
  import Meter from '../ui/Meter.svelte'
  import ShareBar from '../ui/ShareBar.svelte'
  import StatTile from '../ui/StatTile.svelte'

  const { widget, board }: { widget: Widget; board: Board } = $props()

  // Placed on the Overview, nothing has opened Health: read it when the card
  // appears -- the Dashboard's day too, whichever pane Health was left on.
  // Every card shares the one load, cheap when it was read in the last
  // minute, and a no-op where this vault keeps no health data.
  onMount(() => {
    void health.ensureDashboard()
  })

  // The links and tiles change what Health shows, which is only seen on
  // Health's page: from the Overview, go there first, and stop if the app
  // refuses (a vault that cannot show Health, a window of another app).
  async function inHealth(act: () => void) {
    if (board.section !== 'health' && !(await app.goTo('health'))) return
    act()
  }

  // Each measure's own colour, drawn at the theme's lightness and chroma so
  // none is louder than another and all of them sit on every theme.
  const MOVE = 'oklch(var(--app-lightness) var(--app-chroma) 25)'
  const EXERCISE = 'oklch(var(--app-lightness) var(--app-chroma) 148)'
  const STAND = 'oklch(var(--app-lightness) var(--app-chroma) 232)'
  const FOOD = 'oklch(var(--app-lightness) var(--app-chroma) 62)'
  const STEPS = 'oklch(var(--app-lightness) var(--app-chroma) 305)'

  const type = $derived(widget.type)
  const label = $derived(specOf(widget.type).label)
  const day = $derived(health.today)
  const dashboard = $derived(health.dashboard)
  const act = $derived(day?.activity ?? null)
  const goals = $derived(day?.goals ?? health.settings?.goals ?? null)
  const targets = $derived(health.settings?.nutrition ?? null)

  /** Which day this shows, said only where nobody chose it: on the Overview,
   *  when Health was left on a day that is not today. */
  const elsewhere = $derived(board.section === null && day ? otherDay(day.date, todayIso()) : null)

  const eaten = $derived(day ? sumNutrients([day.nutrition.logged, day.nutrition.imported]) : null)
  const showFood = $derived(ateAnything(day, eaten?.kcal ?? 0))
  /** Meals with no foods yet, said so the totals are not read as the whole day. */
  const notCounted = $derived(uncounted(day))
  const groupOf = (m: Metric) => health.metricInfo(m)?.group

  const DAY = 86_400_000
  const recentCheckin = $derived.by(() => {
    const latest = health.latestCheckin
    if (!latest) return false
    const at = Date.parse(latest.at)
    if (!Number.isFinite(at)) return false
    const age = Date.now() - at
    return age >= 0 && age < DAY
  })

  const count = (n: number) => Math.round(n).toLocaleString(locale())
  const pct = (share: number) => Math.round(share * 100)

  // ── the glance ─────────────────────────────────────────────────────────
  //
  // Readiness as the gauge, then one tile per thing worth a glance, and each
  // one opens the pane that says more about it.

  const score = $derived(dashboard?.readiness?.score ?? null)

  interface StripTile {
    key: string
    label: string
    value: string
    note: string
    view: HealthView
    /** What a press does, where that is not opening `view`. */
    pick?: () => void
  }

  const night = $derived(day?.sleep ?? null)

  const stripTiles = $derived.by((): StripTile[] => {
    if (!day) return []
    const dash = dashboard
    const latestMood =
      dash?.mind.moodByDay.find((m) => m.date === day.date) ?? dash?.mind.moodByDay.at(-1)
    const dueList = dash?.dosesDue ?? day.dosesDue
    const waiting = dueList.filter((d) => !d.dose).length
    return [
      {
        key: 'sleep',
        label: 'Last night',
        value: night ? durationText(night.asleepMin) : '—',
        note: night
          ? typeof night.score === 'number'
            ? `Sleep score ${Math.round(night.score)}`
            : 'No sleep score'
          : 'No sleep recorded',
        view: 'sleep',
      },
      {
        key: 'activity',
        label: 'Activity',
        value: act
          ? act.activeKcal > 0
            ? health.display('active_energy', act.activeKcal)
            : act.steps > 0
              ? `${count(act.steps)} steps`
              : '—'
          : '—',
        note: act
          ? act.activeKcal > 0
            ? `${count(act.steps)} steps`
            : act.exerciseMin > 0
              ? durationText(act.exerciseMin)
              : 'Nothing recorded'
          : 'Nothing recorded',
        view: 'activity',
      },
      {
        key: 'food',
        label: 'Eaten today',
        value: showFood && eaten ? health.display('dietary_energy', eaten.kcal) : '—',
        note:
          notCounted > 0
            ? uncountedLine(notCounted)
            : showFood && eaten
              ? `Protein ${health.display('dietary_protein', eaten.proteinG)}`
              : 'Log a meal',
        view: 'nutrition',
        pick: showFood || notCounted > 0 ? undefined : () => logMeal({ day: day.date }),
      },
      {
        key: 'mood',
        label: 'Mood',
        value: latestMood ? moodWord(latestMood.mean) : '—',
        note: !latestMood
          ? 'No mood logged'
          : latestMood.date === day.date
            ? ''
            : friendlyDate(latestMood.date),
        view: 'mind',
      },
      {
        key: 'medicines',
        label: 'Medications',
        value: String(waiting),
        note:
          waiting > 0
            ? `${waiting === 1 ? 'dose' : 'doses'} due`
            : dueList.length > 0
              ? 'All logged'
              : 'Nothing due',
        view: 'medications',
      },
    ]
  })

  // ── doses ──────────────────────────────────────────────────────────────

  const due = $derived(
    [...(day?.dosesDue ?? [])].sort((a, b) => Date.parse(a.dueAt) - Date.parse(b.dueAt)),
  )

  /** Doses being logged, so a double click is one dose and the buttons say so. */
  let pending = $state<Record<string, boolean>>({})
  const slot = (d: DueDose) => `${d.medicationId}|${d.dueAt}`

  async function mark(d: DueDose, status: DoseStatus) {
    const key = slot(d)
    if (pending[key]) return
    pending[key] = true
    try {
      await health.logDose(d.medicationId, { scheduledAt: d.dueAt, status })
    } finally {
      pending[key] = false
    }
  }

  function doseWords(d: DueDose): string {
    if (!d.dose) return d.overdue ? 'Overdue' : 'Due'
    if (d.dose.status === 'taken') return `Taken at ${formatInstantTime(d.dose.at)}`
    if (d.dose.status === 'skipped') return 'Skipped'
    return 'Marked missed'
  }

  // ── activity ───────────────────────────────────────────────────────────

  interface Goal {
    id: string
    name: string
    color: string
    /** What was done, and what it is out of, said quieter. */
    now: string
    of: string
    /** Said after those: the distance the steps came to. */
    more: string
    /** `0..=1` of its goal, or null where there is none. */
    share: number | null
  }

  /** "80 of 500 kcal": the unit is said once where both halves share it. */
  function bare(now: string, goal: string): string {
    const [a, ...restA] = figureRuns(now)
    const [b, ...restB] = figureRuns(goal)
    return a && b && restA.length === 0 && restB.length === 0 && a.unit === b.unit ? a.num : now
  }

  const movement = $derived.by((): Goal[] => {
    if (!act) return []
    const measure = (
      id: string,
      name: string,
      color: string,
      value: number,
      goal: number | undefined,
      say: (n: number) => string,
    ): Goal => {
      const has = !!goal && goal > 0
      return {
        id,
        name,
        color,
        now: has ? bare(say(value), say(goal)) : say(value),
        of: has ? `of ${say(goal)}` : '',
        more: '',
        share: has ? Math.min(1, Math.max(0, ratio(value, goal))) : null,
      }
    }
    const stand = goals?.standHours
    const steps = measure('steps', 'Steps', STEPS, act.steps, goals?.steps, count)
    if (act.distanceM > 0) {
      steps.more = health.display('walking_running_distance', act.distanceM)
    }
    return [
      measure('move', 'Active energy', MOVE, act.activeKcal, goals?.moveKcal, (n) =>
        health.display('active_energy', n),
      ),
      measure('exercise', 'Exercise', EXERCISE, act.exerciseMin, goals?.exerciseMin, durationText),
      {
        ...measure('stand', 'Stand', STAND, act.standHours, stand, (n) => plural(n, 'hour')),
        now: stand && stand > 0 ? String(act.standHours) : plural(act.standHours, 'hour'),
      },
      steps,
    ]
  })

  /** Move, exercise and stand always; steps only where there is a goal to
   *  close. */
  const rings = $derived(
    movement
      .filter((m) => m.id !== 'steps' || m.share !== null)
      .map((m) => ({ id: m.id, value: m.share ?? 0, color: m.color })),
  )
  const ringsLabel = $derived(
    movement.map((m) => [m.name, m.now, m.of].filter(Boolean).join(' ')).join(', '),
  )

  // ── sleep ──────────────────────────────────────────────────────────────

  const strip = $derived(sleepStrip(night))
  const stages = $derived(stageTotals(night))
  const nightLine = $derived(
    [
      typeof night?.score === 'number' ? `Score ${Math.round(night.score)}` : '',
      night?.sleepStart && night.sleepEnd
        ? `${formatInstantTime(night.sleepStart)} to ${formatInstantTime(night.sleepEnd)}`
        : '',
    ]
      .filter(Boolean)
      .join(' · '),
  )
  const stagesLabel = $derived(
    `Stages: ${stages.map(([s, m]) => `${stageName(s)} ${durationText(m)}`).join(', ')}`,
  )

  // ── latest readings ────────────────────────────────────────────────────

  interface Tile {
    key: string
    label: string
    value: string
    note: string
  }

  function age(l: Latest, date: string): string {
    return isoDate(new Date(l.at)) === date ? '' : relativeTime(l.at)
  }

  const vitals = $derived.by((): Tile[] => {
    if (!day) return []
    const list = day.latest
    const out: Tile[] = []
    for (const l of readingLatest(list, groupOf)) {
      const when = age(l, day.date)
      const dia =
        l.metric === 'blood_pressure_systolic'
          ? list.find((x) => x.metric === 'blood_pressure_diastolic')
          : undefined
      if (dia) {
        // One tile for a pressure: 122/78, and the one before it the same way.
        const n = (m: Metric, v: number) => Math.round(health.toDisplay(m, v))
        const unit = health.displayUnit(l.metric)
        const before =
          l.previous != null && dia.previous != null
            ? `${n(l.metric, l.previous)}/${n(dia.metric, dia.previous)} ${unit}`
            : ''
        out.push({
          key: l.metric,
          label: 'Blood pressure',
          value: `${n(l.metric, l.value)}/${n(dia.metric, dia.value)} ${unit}`,
          note: [
            before
              ? changeNote(
                  l.value,
                  l.previous,
                  `${n(l.metric, l.value)}/${n(dia.metric, dia.value)} ${unit}`,
                  before,
                )
              : '',
            when,
          ]
            .filter(Boolean)
            .join(' · '),
        })
        continue
      }
      out.push({
        key: l.metric,
        label: health.metricInfo(l.metric)?.name ?? l.metric,
        value: health.display(l.metric, l.value),
        note: [
          l.previous != null
            ? changeNote(
                l.value,
                l.previous,
                health.display(l.metric, l.value),
                health.display(l.metric, l.previous),
              )
            : '',
          when,
        ]
          .filter(Boolean)
          .join(' · '),
      })
    }
    return out
  })

  /** The line beside a reading, where the dashboard holds enough of that same
   *  metric to have a shape. */
  function trendOf(key: string): { values: number[]; words: string } | null {
    const t = dashboard?.trends.find((s) => s.metric === key)
    const metric = t?.metric
    if (!t || !metric || t.points.length < 3) return null
    const say = (p: (typeof t.points)[number]) =>
      `${health.display(metric, p.value)} on ${friendlyDate(p.date)}`
    return {
      values: t.points.map((p) => health.toDisplay(metric, p.value)),
      words: `${t.label}: ${say(t.points[0]!)}, ${say(t.points.at(-1)!)}`,
    }
  }

  // ── food ───────────────────────────────────────────────────────────────

  interface FoodTile {
    key: string
    label: string
    metric: Metric
    value: number
    target: number | null
  }

  const food = $derived.by((): FoodTile[] => {
    if (!eaten) return []
    const t = targets
    return [
      {
        key: 'kcal',
        label: 'Calories',
        metric: 'dietary_energy',
        value: eaten.kcal,
        target: t?.kcal ?? null,
      },
      {
        key: 'carbs',
        label: 'Carbs',
        metric: 'dietary_carbs',
        value: eaten.carbsG,
        target: t?.carbsG ?? null,
      },
      {
        key: 'protein',
        label: 'Protein',
        metric: 'dietary_protein',
        value: eaten.proteinG,
        target: t?.proteinG ?? null,
      },
    ]
  })

  /** Calories are the gauge; the rest are meters beside it. */
  const energy = $derived.by(() => {
    const [kcal] = food
    if (!kcal) return null
    const [run] = health.figure(kcal.metric, kcal.value)
    const target = kcal.target && kcal.target > 0 ? kcal.target : null
    const share = target ? kcal.value / target : null
    const full = health.display(kcal.metric, kcal.value)
    const goal = target ? health.display(kcal.metric, target) : ''
    return {
      share,
      figure: run?.num ?? full,
      label: target ? `of ${goal}` : `${run?.unit ?? ''} eaten`,
      words: target
        ? `${kcal.label}: ${full} of ${goal}, ${pct(Math.min(1, share ?? 0))}%`
        : `${kcal.label}: ${full} eaten`,
    }
  })

  // ── glucose ────────────────────────────────────────────────────────────

  const glucose = $derived(day?.glucose && day.glucose.readings > 0 ? day.glucose : null)

  /** The five consensus bands, each with the range it covers in the person's unit. */
  const bands = $derived.by(() => {
    const g = glucose
    if (!g) return []
    const at = (mgdl: number) => health.display('blood_glucose', mgdl)
    const share: Record<GlucoseBand, number> = {
      veryLow: g.veryLow,
      low: g.low,
      inRange: g.inRange,
      high: g.high,
      veryHigh: g.veryHigh,
    }
    const covers: Record<GlucoseBand, string> = {
      veryLow: `under ${at(54)}`,
      low: `${at(54)} to ${at(70)}`,
      inRange: `${at(70)} to ${at(180)}`,
      high: `${at(180)} to ${at(250)}`,
      veryHigh: `over ${at(250)}`,
    }
    return GLUCOSE_BANDS.map((band) => ({
      id: band,
      name: glucoseBandName(band),
      value: share[band],
      label: covers[band],
      color: GLUCOSE_COLORS[band],
    }))
  })

  // ── the rest ───────────────────────────────────────────────────────────

  const alerts = $derived(day?.alerts ?? [])
  const labs = $derived(day?.labsDue ?? [])
  const workouts = $derived(day?.workouts ?? [])

  /** A due day inside a sentence: "today", "Dec 2". */
  function dueDay(iso: string): string {
    const near = friendlyDate(iso)
    if (/^(Today|Yesterday|Tomorrow)$/.test(near)) return near.toLowerCase()
    return dateFormat({ month: 'short', day: 'numeric' }).format(new Date(`${iso}T12:00:00`))
  }

  const workoutDay = (start: string) =>
    dateFormat({ weekday: 'short', day: 'numeric', month: 'short' }).format(new Date(start))
</script>

<div class="panel" data-fill={type === 'healthSleep' || type === 'healthActivity' ? '' : undefined}>
  {#if !day}
    <Loading label="Reading {label.toLowerCase()}…" />
  {:else}
    {#if elsewhere}
      <p class="which">Showing {longDate(elsewhere)}</p>
    {/if}

    {#if type === 'healthGlance'}
      <div class="glance">
        <div class="glance-row">
          <div class="score">
            <button
              class="instrument"
              title={score != null ? `Readiness ${score} out of 100` : 'Readiness'}
              aria-label={score != null
                ? `Readiness: ${score} out of 100`
                : 'Readiness: not enough data'}
              onclick={() => inHealth(() => health.setView('training'))}
            >
              <Gauge
                size={124}
                value={score != null ? score / 100 : null}
                figure={score != null ? String(score) : '—'}
                label="Readiness"
                color="var(--fg)"
              />
            </button>
            {#if score == null}<span class="score-note">Not enough data</span>{/if}
          </div>
          <div class="top-strip">
            {#each stripTiles as tile (tile.key)}
              <div class="strip-tile">
                <StatTile
                  label={tile.label}
                  value={tile.value}
                  units={tile.key !== 'mood'}
                  note={tile.note}
                  onpick={tile.pick ?? (() => inHealth(() => health.setView(tile.view)))}
                />
              </div>
            {/each}
          </div>
        </div>
      </div>
    {:else if type === 'healthBody'}
      <!-- The body and the trends draw a frame and a name of their own;
           `.host` takes both off, as `WidgetCard` has already drawn them. -->
      <div class="host">
        <HealthBody initialLens={recentCheckin ? 'growth' : 'muscles'} />
      </div>
    {:else if type === 'healthTrends'}
      {#if dashboard}
        <div class="host">
          <HealthTrends
            series={dashboard.trends}
            days={health.dashboardDays}
            date={dashboard.date}
          />
        </div>
      {:else}
        <Loading label="Reading trends…" />
      {/if}
    {:else if type === 'healthInsights'}
      {#if !dashboard}
        <Loading label="Reading insights…" />
      {:else if dashboard.insights.length > 0}
        <div class="insights">
          {#each dashboard.insights.slice(0, 3) as insight (insight.key)}
            <p>{insight.text}</p>
          {/each}
        </div>
      {:else}
        <p class="quiet">Nothing to compare yet. This needs about two weeks of data.</p>
      {/if}
    {:else if type === 'healthDoses'}
      {#if due.length > 0}
        <ul class="doses">
          {#each due as d (slot(d))}
            <li class:taken={d.dose?.status === 'taken'}>
              <span class="at">{formatInstantTime(d.dueAt)}</span>
              <span class="what">
                <span class="name">{d.name}</span>
                <span class="state" class:late={!d.dose && d.overdue}>{doseWords(d)}</span>
              </span>
              {#if !d.dose}
                <span class="acts">
                  <button
                    class="btn btn-sm btn-outline"
                    disabled={pending[slot(d)]}
                    aria-label="Mark {d.name} taken"
                    onclick={() => void mark(d, 'taken')}>Taken</button
                  >
                  <button
                    class="btn btn-sm"
                    disabled={pending[slot(d)]}
                    aria-label="Skip {d.name}"
                    onclick={() => void mark(d, 'skipped')}>Skip</button
                  >
                </span>
              {/if}
            </li>
          {/each}
        </ul>
      {:else}
        <p class="quiet">No doses are due.</p>
      {/if}
      <div class="links">
        <button class="card-link" onclick={() => inHealth(() => health.setView('medications'))}
          >All medications</button
        >
      </div>
    {:else if type === 'healthActivity'}
      {#if hasActivity(act) && act}
        <div class="activity">
          <Rings {rings} size={148} label={ringsLabel} />
          <ul class="goals">
            {#each movement as m (m.id)}
              <li>
                <button
                  class="goal"
                  title={m.share !== null ? `${m.name}: ${pct(m.share)}% of the goal` : m.name}
                  onclick={() => inHealth(() => health.setView('activity'))}
                >
                  <span class="goal-name">
                    <span class="dot" style="background: {m.color}"></span>{m.name}
                  </span>
                  <span class="goal-figure">
                    <span class="part">{m.now}</span>
                    {#if m.of}<span class="part out-of">{m.of}</span>{/if}
                    {#if m.more}<span class="part out-of">· {m.more}</span>{/if}
                  </span>
                </button>
              </li>
            {/each}
          </ul>
        </div>
      {:else}
        <p class="quiet">No movement is recorded for this day.</p>
      {/if}
      <div class="links">
        <button class="card-link" onclick={() => inHealth(() => health.setView('activity'))}
          >Activity details</button
        >
      </div>
    {:else if type === 'healthSleep'}
      {#if night}
        <div class="night">
          <div>
            <p class="slept">
              <span class="viz-hero">
                <Figure runs={figureRuns(durationText(night.asleepMin))} />
              </span>
              <span class="slept-word">asleep</span>
            </p>
            {#if nightLine}<p class="night-line">{nightLine}</p>{/if}
          </div>
          <div class="plot">
            {#if strip.length > 0}<HealthHypnogram {strip} label={stagesLabel} />{/if}
          </div>
          {#if stages.length > 0}
            <ul class="key">
              {#each stages as [stage, min] (stage)}
                <li>
                  <span class="swatch" style="background: {SLEEP_STAGE_COLORS[stage]}"></span>
                  <span class="kname">{stageName(stage)}</span>
                  <span class="kval"><Figure text={durationText(min)} /></span>
                </li>
              {/each}
            </ul>
          {/if}
        </div>
      {:else}
        <p class="quiet">No sleep is recorded for this night.</p>
      {/if}
      <div class="links">
        <button class="card-link" onclick={() => inHealth(() => health.setView('sleep'))}
          >Sleep details</button
        >
      </div>
    {:else if type === 'healthVitals'}
      {#if vitals.length > 0}
        <div class="readings-box">
          <ul class="readings">
            {#each vitals.slice(0, MOST_READINGS) as t (t.key)}
              {@const trend = trendOf(t.key)}
              <li>
                <span class="reading-label">{t.label}</span>
                <span class="reading-row">
                  <span class="reading-value"><Figure runs={figureRuns(t.value)} /></span>
                  {#if trend}
                    <span class="spark" title={trend.words}>
                      <Sparkline
                        values={trend.values}
                        color="var(--app-health)"
                        width={84}
                        height={26}
                        label={trend.words}
                      />
                    </span>
                  {/if}
                </span>
                <span class="reading-note">{t.note}</span>
              </li>
            {/each}
          </ul>
        </div>
      {:else}
        <p class="quiet">No readings yet.</p>
      {/if}
      <div class="links">
        <button class="card-link" onclick={() => inHealth(() => health.setView('vitals'))}
          >All readings</button
        >
      </div>
    {:else if type === 'healthFood'}
      {#if showFood && energy}
        <div class="food">
          <div class="energy">
            <button
              class="instrument"
              aria-label={energy.words}
              onclick={() => inHealth(() => health.setView('nutrition'))}
            >
              <Gauge
                size={132}
                value={energy.share}
                figure={energy.figure}
                label={energy.label}
                color={FOOD}
              />
            </button>
            <span class="energy-name">Calories</span>
          </div>
          <div class="macros">
            {#each food.slice(1) as f (f.key)}
              {#if f.target && f.target > 0}
                <Meter
                  label={f.label}
                  value={f.value / f.target}
                  color={FOOD}
                  note="{health.display(f.metric, f.value)} of {health.display(f.metric, f.target)}"
                  onpick={() => inHealth(() => health.setView('nutrition'))}
                />
              {:else}
                <StatTile label={f.label} runs={health.figure(f.metric, f.value)} />
              {/if}
            {/each}
          </div>
        </div>
      {:else if notCounted === 0}
        <p class="quiet">
          {day.date === todayIso()
            ? 'Nothing logged yet today.'
            : 'Nothing is logged for this day.'}
        </p>
      {/if}
      {#if notCounted > 0}
        <p class="quiet">{uncountedLine(notCounted)}.</p>
      {/if}
      <div class="links">
        <button class="card-link log" onclick={() => logMeal({ day: day.date })}>
          <Icon name="plus" size={13} />Log a meal
        </button>
        <button class="card-link" onclick={() => inHealth(() => health.setView('nutrition'))}
          >Nutrition</button
        >
      </div>
    {:else if type === 'healthGlucose'}
      {#if glucose}
        <div>
          <div class="sugar">
            <p class="in-range">
              <span class="in-range-figure">{pct(glucose.inRange)}%</span>
              <span class="caption">in range</span>
            </p>
            {#if typeof glucose.mean === 'number'}
              <p class="average">
                <span class="average-figure">
                  <Figure runs={health.figure('blood_glucose', glucose.mean)} />
                </span>
                <span class="caption">average</span>
              </p>
            {/if}
          </div>
          <p class="quiet">
            {glucose.coverage < 0.7
              ? 'Part of the day has no readings yet'
              : plural(glucose.readings, 'reading')}
          </p>
        </div>
        <ShareBar slices={bands} keepOrder />
      {:else}
        <p class="quiet">No glucose readings for this day.</p>
      {/if}
    {:else if type === 'healthTiming'}
      {#if alerts.length > 0}
        <ul class="notes">
          {#each alerts as a, i (i)}
            <li>
              <span class="mark"><Icon name="info" size={15} /></span>
              <span class="msg">{a.message}</span>
              <span class="when">{formatInstantTime(a.at)}</span>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="quiet">Nothing to note about when medications were taken.</p>
      {/if}
    {:else if type === 'healthLabs'}
      {#if labs.length > 0}
        <ul class="notes labs">
          {#each labs as l, i (i)}
            <li>
              <span class="msg">
                <span class="name">{l.schedule.name}</span>
                {#if l.reason}<span class="why">{l.reason}</span>{/if}
              </span>
              <span class="when" class:late={l.overdue}>
                {l.overdue ? 'Overdue' : l.due ? `Due ${dueDay(l.due)}` : 'Due'}
              </span>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="quiet">No tests are coming due.</p>
      {/if}
      <div class="links">
        <button class="card-link" onclick={() => inHealth(() => health.setView('records'))}
          >Records</button
        >
      </div>
    {:else if type === 'healthWorkouts'}
      {#if workouts.length > 0}
        <div class="workouts">
          <ul class="rows">
            {#each workouts as w (w.id)}
              <li>
                <button
                  class="list-row workout"
                  onclick={() => inHealth(() => health.openWorkout(w.id))}
                >
                  <span class="what">
                    <span class="name">{w.name || activityName(w.activity)}</span>
                    <span class="when">{workoutDay(w.start)} · {formatInstantTime(w.start)}</span>
                  </span>
                  <span class="figs">
                    <span class="fig"
                      ><Figure text={durationText(minutesBetween(w.start, w.end))} /></span
                    >
                    <span class="fig">
                      {#if w.distanceM}<Figure
                          text={health.display('walking_running_distance', w.distanceM)}
                        />{/if}
                    </span>
                    <span class="fig">
                      {#if w.activeEnergyKcal}<Figure
                          text={health.display('active_energy', w.activeEnergyKcal)}
                        />{/if}
                    </span>
                  </span>
                </button>
              </li>
            {/each}
          </ul>
        </div>
      {:else}
        <p class="quiet">No workouts for this day.</p>
      {/if}
      <div class="links">
        <button class="card-link" onclick={() => inHealth(() => health.setView('activity'))}
          >All workouts</button
        >
      </div>
    {/if}
  {/if}
</div>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }

  .quiet,
  .which {
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
  }

  /* The link that was at the right of the block's heading, now at the foot of
     its body: what it opens, not "More". */
  .links {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--sp-4);
  }
  .log {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
  }

  /* The body and the trends are whole blocks with a frame and a name of their
     own. Inside a card the frame is the card's, so theirs goes, and what is
     left of the head (the lens, the window) sits at the right. */
  .host :global(.page-card) {
    padding: 0;
    border: 0;
    border-radius: 0;
    background: none;
    box-shadow: none;
  }
  .host :global(.page-card > .card-head) {
    justify-content: flex-end;
  }
  .host :global(.page-card > .card-head > h2.eyebrow) {
    display: none;
  }
  /* Beside the card's name rather than on a line under it. Not while the page
     is being arranged, when the card's own handles are there. */
  :global(.card:not(.editing)) .host {
    margin-top: calc(-28px - var(--sp-4));
  }
  :global(.card:not(.editing)) .host :global(.page-card > .card-head) {
    min-height: 28px;
    padding-left: 6rem;
  }
  :global([data-phone] .card:not(.editing)) .host :global(.page-card > .card-head) {
    padding-left: 0;
  }

  /* A gauge or a set of rings that is pressed. */
  .instrument {
    display: inline-flex;
    padding: 0;
    border: 0;
    border-radius: var(--radius-lg);
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
    transition: background var(--fast) var(--ease);
  }
  .instrument:hover {
    background: var(--bg-hover);
  }

  /* ── The glance ──
     Narrow, the gauge stands over the tiles, two of them and then three, so
     none is ever left on a line by itself. Wide, it is one band. */
  .glance {
    container-type: inline-size;
  }
  .glance-row {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-4);
  }
  .score {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-1);
  }
  .score .instrument {
    border-radius: 50%;
  }
  .score-note {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .top-strip {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    row-gap: var(--sp-4);
    align-self: stretch;
    min-width: 0;
  }
  .strip-tile {
    display: flex;
    grid-column: span 2;
    min-width: 0;
    padding-inline: var(--sp-2);
    border-left: 1px solid var(--border);
    --unit-size: var(--text-sm);
  }
  .strip-tile:nth-child(-n + 2) {
    grid-column: span 3;
  }
  /* The first of each line has nothing to be parted from. */
  .strip-tile:nth-child(1),
  .strip-tile:nth-child(3) {
    padding-left: 0;
    border-left: 0;
  }
  .strip-tile :global(.label) {
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 500;
  }
  .strip-tile :global(.tile .value) {
    font-size: var(--text-2xl);
    font-variant-numeric: tabular-nums;
  }
  .strip-tile :global(.note) {
    font-size: var(--text-xs);
  }
  @container (max-width: 26rem) {
    .strip-tile :global(.tile .value) {
      font-size: var(--text-xl);
    }
  }
  @container (min-width: 52rem) {
    .glance-row {
      flex-direction: row;
      gap: var(--sp-6);
    }
    .top-strip {
      flex: 1;
      align-self: center;
      grid-template-columns: repeat(5, minmax(0, 1fr));
    }
    .strip-tile,
    .strip-tile:nth-child(-n + 2) {
      grid-column: auto;
      padding-inline: var(--sp-3);
    }
    .strip-tile:nth-child(3) {
      padding-left: var(--sp-3);
      border-left: 1px solid var(--border);
    }
    .strip-tile:nth-child(1) {
      padding-left: 0;
    }
  }

  .insights {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
  }
  .insights p {
    margin: 0;
    color: var(--fg);
    font-size: var(--text-md);
    line-height: var(--leading-normal);
  }

  /* ── Activity ──
     The rings stand over their list only where the two do not fit side by
     side. In a card stretched by its neighbour they hold the middle. */
  .activity {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: var(--sp-4) var(--sp-5);
    margin-block: auto;
  }
  .goals {
    display: flex;
    flex: 1 1 9rem;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .goal {
    display: flex;
    flex-direction: column;
    gap: 1px;
    width: 100%;
    min-height: 40px;
    padding: var(--sp-1) var(--sp-2);
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: background var(--fast) var(--ease);
  }
  .goal:hover {
    background: var(--bg-hover);
  }
  .goal-name {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .goal-figure {
    color: var(--fg);
    font-size: var(--text-md);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .part {
    white-space: nowrap;
  }
  .out-of {
    color: var(--fg-subtle);
    font-weight: 400;
  }

  /* ── Last night ──
     The figure at the head, the stages' totals at the foot, and the night
     holds the middle of whatever height is left. */
  .night {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: var(--sp-4);
    container-type: inline-size;
  }
  .slept {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 var(--sp-2);
    margin: 0;
  }
  .slept .viz-hero {
    --unit-size: var(--text-lg);
    font-variant-numeric: tabular-nums;
  }
  .slept-word,
  .night-line {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .night-line {
    margin: var(--sp-1) 0 0;
    font-variant-numeric: tabular-nums;
  }
  .plot {
    display: flex;
    flex: 1;
    flex-direction: column;
    justify-content: center;
    min-width: 0;
  }
  .key {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-1) var(--sp-4);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .key li {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    white-space: nowrap;
  }
  @container (min-width: 32rem) {
    .key {
      display: flex;
      flex-wrap: wrap;
      column-gap: var(--sp-5);
    }
  }
  /* A rim in the text colour, so a swatch as pale as the card (the plain
     "Asleep" stage on a light theme, the deep one on glass) still shows. */
  .swatch {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1px color-mix(in oklab, var(--fg) 30%, transparent);
  }
  .kname {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .kval {
    color: var(--fg);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    --unit-size: 0.9em;
  }

  /* ── Latest readings ──
     Every tile keeps the same three lines, the figure's as tall as the line
     beside it, so a tile with no line is no shorter than one with. */
  .readings-box {
    container-type: inline-size;
  }
  .readings {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-4) var(--sp-5);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .readings li {
    display: grid;
    grid-row: span 3;
    grid-template-rows: subgrid;
    row-gap: 2px;
    align-content: start;
    min-width: 0;
  }
  .reading-label,
  .reading-note {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }
  .reading-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
    min-width: 0;
    min-height: 30px;
  }
  .reading-value {
    color: var(--fg);
    font-size: var(--text-xl);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.015em;
  }
  .spark {
    flex: 0 1 84px;
    min-width: 0;
    overflow: hidden;
  }
  @container (min-width: 48rem) {
    .readings {
      grid-template-columns: repeat(4, minmax(0, 1fr));
    }
  }

  /* ── Food ── */
  .food {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: var(--sp-4) var(--sp-5);
  }
  .energy {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: center;
  }
  .energy .instrument {
    border-radius: 50%;
  }
  .energy-name {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .macros {
    display: flex;
    flex: 1 1 10rem;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }

  /* ── Glucose ── */
  .sugar {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--sp-2) var(--sp-4);
    margin-bottom: var(--sp-1);
  }
  .in-range,
  .average {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
    margin: 0;
    white-space: nowrap;
  }
  .in-range-figure {
    color: var(--fg);
    font-size: var(--text-3xl);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.02em;
  }
  .average-figure {
    color: var(--fg-muted);
    font-size: var(--text-lg);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    --unit-size: var(--text-xs);
  }
  .caption {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }

  .doses,
  .notes,
  .rows {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .doses li,
  .notes li {
    display: flex;
    align-items: baseline;
    gap: var(--sp-3);
    min-width: 0;
    padding: var(--sp-2) 0;
  }
  .at {
    flex: none;
    width: 5.5em;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  /* A name and what is said about it share a baseline, and go to two lines
     only where they must. */
  .what,
  .labs .msg {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 1px var(--sp-3);
  }
  .name {
    min-width: 0;
    max-width: 100%;
    color: var(--fg);
    font-size: var(--text-base);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .state,
  .why {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .when {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  /* Under a name it is the row's second line, not a time at the row's end. */
  .what .when {
    font-size: var(--text-sm);
  }
  /* A dose already taken is done with: what is still due is what stands out. */
  .taken .name,
  .taken .at {
    color: var(--fg-subtle);
  }
  /* Late is said in words and in red, never in colour alone. */
  .late {
    color: var(--danger);
    font-weight: 500;
  }
  .acts {
    flex: none;
    display: flex;
    gap: var(--sp-2);
  }

  .notes .mark {
    flex: none;
    align-self: flex-start;
    display: grid;
    place-items: center;
    margin-top: 2px;
    color: var(--fg-subtle);
  }
  .notes .msg {
    flex: 1;
    min-width: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }
  .notes .when {
    flex: none;
    font-variant-numeric: tabular-nums;
  }

  /* The shared `.list-row` is drawn for a column of its own; inside a card it
     fills the card instead of being inset from it. The name and its figures
     are one group at the left, not a name at one end and numbers at the
     other. */
  .workouts {
    container-type: inline-size;
  }
  .workout {
    display: grid;
    grid-template-columns: minmax(9rem, 24rem) auto;
    justify-content: start;
    align-items: baseline;
    gap: var(--sp-3) var(--sp-6);
    width: 100%;
    margin-inline: 0;
    padding: var(--sp-2) var(--sp-3);
  }
  .figs {
    display: grid;
    grid-template-columns: repeat(3, 6.5rem);
    gap: var(--sp-3);
  }
  .workout .fig {
    color: var(--fg);
    font-size: var(--text-base);
    font-variant-numeric: tabular-nums;
    /* Units beside the digits are small, but not as small as a tile's. */
    --unit-size: 0.8em;
  }

  /* Where there is no room beside the name, a workout's figures go under it. */
  @container (max-width: 34rem) {
    .workout {
      grid-template-columns: minmax(0, 1fr);
      gap: var(--sp-1);
    }
    .figs {
      grid-template-columns: repeat(3, minmax(0, 1fr));
      gap: var(--sp-2);
    }
  }

  /* ── A phone ──────────────────────────────────────────────────────── */
  :global([data-phone]) .workout {
    min-height: 44px;
  }
  :global([data-phone]) .acts .btn {
    min-height: 40px;
  }
  :global([data-phone]) .strip-tile :global(.label),
  :global([data-phone]) .strip-tile :global(.note) {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .card-link {
    display: inline-flex;
    align-items: center;
    justify-content: flex-end;
    min-height: 40px;
    min-width: 40px;
    margin-block: -10px;
  }
</style>
