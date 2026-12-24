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
  // Forms follow the question each answers, as in Screen time: a ratio
  // against a goal is a meter (never a ring), a current value is a figure, a
  // day of glucose is a stacked bar with its keyed list, and sleep is one thin
  // strip of stages. Nothing here judges a number. A trend arrow says which
  // way a reading went, never whether that is good; timing notes are notices
  // after the fact, and the assistant is never the one to change a dose.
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
    formatNumber,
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
  } from '../../lib/health/healthpanels'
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
  import Figure from '../ui/Figure.svelte'
  import HealthBody from './HealthBody.svelte'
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

  // ── the strip ──────────────────────────────────────────────────────────
  //
  // One tile per thing worth a glance, and each one opens the pane that
  // says more about it.

  interface StripTile {
    key: string
    label: string
    value: string
    note: string
    view: HealthView
  }

  const night = $derived(day?.sleep ?? null)

  const stripTiles = $derived.by((): StripTile[] => {
    if (!day) return []
    const dash = dashboard
    const readiness = dash?.readiness
    const latestMood =
      dash?.mind.moodByDay.find((m) => m.date === day.date) ?? dash?.mind.moodByDay.at(-1)
    const dueList = dash?.dosesDue ?? day.dosesDue
    const waiting = dueList.filter((d) => !d.dose).length
    return [
      {
        key: 'readiness',
        label: 'Readiness',
        value: readiness?.score != null ? String(readiness.score) : '—',
        note: readiness?.score != null ? 'out of 100' : 'Not enough data',
        view: 'training',
      },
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
          showFood && eaten
            ? `Protein ${health.display('dietary_protein', eaten.proteinG)}`
            : 'Nothing logged',
        view: 'nutrition',
      },
      {
        key: 'mood',
        label: 'Mood',
        value: latestMood ? formatNumber(latestMood.mean, 1) : '—',
        note: latestMood ? moodWord(latestMood.mean) : 'No mood logged',
        view: 'mind',
      },
      {
        key: 'medicines',
        label: 'Medicines due',
        value: String(waiting),
        note:
          waiting > 0
            ? `${waiting === 1 ? 'dose' : 'doses'} to take`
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

  /** Steps as a fourth measure: "10,545 of 8,000 · 6.08 km", the distance
   *  said beside it because the two are one walk. */
  const stepsNote = $derived.by(() => {
    if (!act) return undefined
    const parts = [
      goals && goals.steps > 0 ? `${count(act.steps)} of ${count(goals.steps)}` : count(act.steps),
    ]
    if (act.distanceM > 0) parts.push(health.display('walking_running_distance', act.distanceM))
    return parts.join(' · ')
  })

  // ── sleep ──────────────────────────────────────────────────────────────

  const strip = $derived(sleepStrip(night))
  const stages = $derived(stageTotals(night))
  const slept = $derived(
    night?.sleepStart && night.sleepEnd
      ? `${formatInstantTime(night.sleepStart)} – ${formatInstantTime(night.sleepEnd)}`
      : undefined,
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
        label: 'Carbohydrate',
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

  const workoutDay = (start: string) =>
    dateFormat({ weekday: 'short', day: 'numeric', month: 'short' }).format(new Date(start))
</script>

<div class="panel">
  {#if !day}
    <Loading label="Reading {label.toLowerCase()}…" />
  {:else}
    {#if elsewhere}
      <p class="which">Showing {longDate(elsewhere)}</p>
    {/if}

    {#if type === 'healthGlance'}
      <div
        class="top-strip"
        style="--n: {stripTiles.length}; --half: {Math.ceil(stripTiles.length / 2)}"
      >
        {#each stripTiles as tile (tile.key)}
          <div class="strip-tile">
            <StatTile
              label={tile.label}
              value={tile.value}
              units
              note={tile.note}
              onpick={() => inHealth(() => health.setView(tile.view))}
            />
          </div>
        {/each}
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
        <ul class="insight-list">
          {#each dashboard.insights.slice(0, 3) as insight (insight.key)}
            <li>{insight.text}</li>
          {/each}
        </ul>
      {:else}
        <p class="quiet">
          Not enough days to compare yet: each comparison needs a week on both sides.
        </p>
      {/if}
    {:else if type === 'healthDoses'}
      {#if due.length > 0}
        <ul class="doses">
          {#each due as d (slot(d))}
            <li>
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
        <div class="meters">
          <Meter
            label="Move"
            value={ratio(act.activeKcal, goals?.moveKcal)}
            color={MOVE}
            note={goals && goals.moveKcal > 0
              ? `${health.display('active_energy', act.activeKcal)} of ${health.display('active_energy', goals.moveKcal)}`
              : health.display('active_energy', act.activeKcal)}
            onpick={() => inHealth(() => health.setView('activity'))}
          />
          <Meter
            label="Exercise"
            value={ratio(act.exerciseMin, goals?.exerciseMin)}
            color={EXERCISE}
            note={goals && goals.exerciseMin > 0
              ? `${durationText(act.exerciseMin)} of ${durationText(goals.exerciseMin)}`
              : durationText(act.exerciseMin)}
            onpick={() => inHealth(() => health.setView('activity'))}
          />
          <Meter
            label="Stand"
            value={ratio(act.standHours, goals?.standHours)}
            color={STAND}
            note={goals && goals.standHours > 0
              ? `${act.standHours} of ${plural(goals.standHours, 'hour')}`
              : plural(act.standHours, 'hour')}
            onpick={() => inHealth(() => health.setView('activity'))}
          />
          {#if goals && goals.steps > 0}
            <Meter
              label="Steps"
              value={ratio(act.steps, goals.steps)}
              color={STEPS}
              note={stepsNote}
              onpick={() => inHealth(() => health.setView('activity'))}
            />
          {:else}
            <StatTile label="Steps" value={count(act.steps)} note={stepsNote} />
          {/if}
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
          <div class="tiles sleep-tiles">
            <StatTile
              aligned
              label="Asleep"
              runs={figureRuns(durationText(night.asleepMin))}
              note={slept}
            />
            {#if typeof night.score === 'number'}
              <StatTile aligned label="Score" value={String(Math.round(night.score))} />
            {/if}
          </div>
          {#if strip.length > 0}
            <div
              class="strip"
              role="img"
              aria-label="Stages: {stages
                .map(([s, m]) => `${stageName(s)} ${durationText(m)}`)
                .join(', ')}"
            >
              {#each strip as s, i (i)}
                <span style="flex: {s.min}; background: {SLEEP_STAGE_COLORS[s.stage]}"></span>
              {/each}
            </div>
          {/if}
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
        <div class="tiles wide">
          {#each vitals.slice(0, MOST_READINGS) as t (t.key)}
            <StatTile
              aligned
              label={t.label}
              runs={figureRuns(t.value)}
              note={t.note || undefined}
            />
          {/each}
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
      {#if showFood}
        <div class="meters">
          {#each food as f (f.key)}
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
      {:else}
        <p class="quiet">Nothing is logged for this day.</p>
      {/if}
      <div class="links">
        <button class="card-link" onclick={() => inHealth(() => health.setView('nutrition'))}
          >Nutrition</button
        >
      </div>
    {:else if type === 'healthGlucose'}
      {#if glucose}
        <div class="tiles sleep-tiles">
          <StatTile
            aligned
            label="Time in range"
            value="{pct(glucose.inRange)}%"
            note={glucose.coverage < 0.7
              ? 'Part of the day has no readings yet'
              : plural(glucose.readings, 'reading')}
          />
          {#if typeof glucose.mean === 'number'}
            <StatTile aligned label="Average" runs={health.figure('blood_glucose', glucose.mean)} />
          {/if}
        </div>
        <ShareBar slices={bands} />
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
        <p class="quiet">Nothing to note about when medicines were taken.</p>
      {/if}
    {:else if type === 'healthLabs'}
      {#if labs.length > 0}
        <ul class="notes">
          {#each labs as l, i (i)}
            <li>
              <span class="msg">
                <span class="name">{l.schedule.name}</span>
                {#if l.reason}<span class="why">{l.reason}</span>{/if}
              </span>
              <span class="when" class:late={l.overdue}>
                {l.overdue ? 'Overdue' : l.due ? `Due ${friendlyDate(l.due)}` : 'Due'}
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
    /* Sentence-case labels, which are narrower than capitals, for every tile
       on a health card. */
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
    justify-content: flex-end;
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

  /* One band, a hairline between its cells. The strip stands a cell's
     padding to the left and clips the first line of every row. */
  .top-strip {
    display: grid;
    /* All in one line where they fit, or else in two even ones: never one
       left over on a line of its own. */
    grid-template-columns: repeat(
      auto-fit,
      minmax(max(8rem, min(100% / var(--half) - 1px, (8rem * var(--n) - 100%) * 999)), 1fr)
    );
    row-gap: var(--sp-4);
    margin-left: calc(-1 * var(--sp-3) - 1px);
    clip-path: inset(0 0 0 1px);
  }
  .strip-tile {
    min-width: 0;
    display: flex;
    padding-inline: var(--sp-3);
    border-left: 1px solid var(--border);
    --unit-size: var(--text-sm);
  }
  .strip-tile :global(.label) {
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 500;
  }
  .strip-tile :global(.value) {
    font-size: var(--text-2xl);
    font-variant-numeric: tabular-nums;
  }
  .strip-tile :global(.note) {
    font-size: var(--text-xs);
  }
  .insight-list {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin: 0;
    padding-left: 1.1em;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }

  .meters {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .tiles {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--sp-4) var(--sp-8);
  }
  /* Tiles that share their lines: every label, figure and note of a row is
     level with its neighbours' (`StatTile` `aligned`). */
  .tiles.sleep-tiles {
    display: grid;
    grid-template-columns: repeat(2, max-content);
    column-gap: var(--sp-8);
    row-gap: 0;
  }
  .tiles.wide {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(10.5rem, 1fr));
    align-items: start;
    gap: var(--sp-4) var(--sp-5);
  }

  .night {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }

  /* One strip for the night. A real width for each segment's flex share to
     resolve against, and a 1px gap in the surface as the separator. */
  .strip {
    display: flex;
    gap: 1px;
    width: 100%;
    height: 14px;
    border-radius: var(--radius-pill);
    overflow: hidden;
  }
  .strip span {
    min-width: 1px;
  }
  /* The legend is a table: stage on the left, time on the right, one row
     each, so it is as wide as the strip above it. */
  .key {
    display: grid;
    gap: var(--sp-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .key li {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  /* A rim in the text colour, so a swatch as pale as the card (the plain
     "Asleep" stage on a light theme, the deep one on glass) still shows. */
  .swatch {
    flex: none;
    width: 10px;
    height: 10px;
    border-radius: 3px;
    box-shadow: inset 0 0 0 1px color-mix(in oklab, var(--fg) 30%, transparent);
  }
  .kname {
    flex: 1;
    min-width: 0;
  }
  .kval {
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
    --unit-size: 0.9em;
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
    align-items: center;
    gap: var(--sp-3);
    min-width: 0;
    padding: var(--sp-2) 0;
  }
  .doses li + li,
  .notes li + li {
    border-top: 1px solid var(--border);
  }
  .at {
    flex: none;
    width: 5.5em;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  .what {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .name {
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
    display: grid;
    place-items: center;
    color: var(--fg-subtle);
  }
  .notes .msg {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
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
  .workout {
    display: grid;
    grid-template-columns: minmax(9rem, 16rem) auto;
    justify-content: start;
    align-items: center;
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

  /* ── A phone ────────────────────────────────────────────────────────
     A workout's figures go under its name, and readings and the glance go
     two to a row. */
  :global([data-phone]) .workout {
    grid-template-columns: minmax(0, 1fr);
    gap: var(--sp-1);
    min-height: 44px;
  }
  :global([data-phone]) .figs {
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--sp-2);
  }
  :global([data-phone]) .tiles.wide {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-3) var(--sp-4);
  }
  :global([data-phone]) .top-strip {
    grid-template-columns: repeat(2, minmax(0, 1fr));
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
