<script lang="ts">
  // Mind: how are you, mood over thirty days, meditation, the two-week
  // check-ins, and the list of aches and injuries.
  //
  // Safety is part of the screen, not a footnote: every check-in score is
  // shown with "A screening, not a diagnosis." beside it, and a PHQ-9 whose
  // ninth answer is above zero brings the support panel before the score.
  // The assistant cannot fill in a check-in; the form here is the only way
  // one is saved.

  import { health } from '../lib/health.svelte'
  import {
    BODY_REGIONS,
    BODY_SIDES,
    CHECKIN_ANSWERS,
    CHECKIN_DISCLAIMER,
    INSTRUMENTS,
    MOOD_ABOUT,
    MOOD_FEELINGS,
    MOOD_SCALE,
    SUPPORT_LINES,
    bodyRegionName,
    checkinBand,
    checkinScore,
    entryNeedsSupport,
    instrumentInfo,
    moodWord,
    newId,
    sideName,
  } from '../lib/health'
  import { dateFormat, formatInstantTime, plural } from '../lib/format'
  import { phone } from '../lib/phone.svelte'
  import { addDays, isoDate, todayIso } from '../lib/time'
  import type { BodyRegion, EntryKind, HealthEntry, Instrument, Side } from '../lib/types'
  import ColumnChart from './ColumnChart.svelte'
  import HealthBody from './HealthBody.svelte'
  import Icon from './Icon.svelte'
  import Loading from './Loading.svelte'

  const ACCENT = 'var(--app-health, var(--accent))'

  const summary = $derived(health.mind)
  const entries = $derived(health.healthEntries)
  const checkinsOn = $derived(health.settings?.mind?.checkins ?? false)

  // ── mood form ──────────────────────────────────────────────────────────

  let valence = $state<number | null>(null)
  let feelings = $state<string[]>([])
  let about = $state<string[]>([])
  let note = $state('')
  let savingMood = $state(false)

  function toggle(list: string[], word: string): string[] {
    return list.includes(word) ? list.filter((w) => w !== word) : [...list, word]
  }

  function blankEntry(kind: EntryKind): HealthEntry {
    const now = new Date()
    const stamp = now.toISOString()
    return {
      id: newId(),
      at: stamp,
      offsetMin: -now.getTimezoneOffset(),
      kind,
      note: '',
      createdAt: stamp,
      updatedAt: stamp,
    }
  }

  async function saveMood() {
    if (valence === null || savingMood) return
    savingMood = true
    const entry = blankEntry({
      type: 'mood',
      valence,
      feelings: [...feelings],
      about: [...about],
      momentary: false,
    })
    entry.note = note.trim()
    const saved = await health.saveHealthEntry(entry)
    savingMood = false
    if (saved) {
      valence = null
      feelings = []
      about = []
      note = ''
    }
  }

  const moodEntries = $derived(
    entries
      .filter((e) => e.kind.type === 'mood')
      .slice()
      .sort((a, b) => a.at.localeCompare(b.at)),
  )

  // ── mood chart: dots per entry and a 7-day average line ────────────────

  const today = $derived(todayIso())
  const monthStart = $derived(addDays(today, -29))

  function dayIndex(date: string): number {
    const a = Date.parse(`${monthStart}T12:00:00`)
    const b = Date.parse(`${date}T12:00:00`)
    return Math.round((b - a) / 86_400_000)
  }

  function localDate(at: string): string {
    return isoDate(new Date(at))
  }

  const moodInMonth = $derived(
    moodEntries.filter((e) => {
      const d = localDate(e.at)
      return d >= monthStart && d <= today
    }),
  )

  /** The chart's own width in pixels, so its text and dots stay their size
   *  rather than growing with a wide window. */
  let moodWidth = $state(320)

  const moodChart = $derived.by(() => {
    const W = Math.max(280, Math.round(moodWidth))
    const left = 78
    const right = 10
    const top = 16
    const plotW = W - left - right
    const plotH = 110
    const y = (value: number) => top + ((3 - value) / 6) * plotH
    const x = (day: number) => left + (Math.max(0, Math.min(29, day)) / 29) * plotW
    const dots = moodInMonth.map((e, i) => {
      const valenceValue = e.kind.type === 'mood' ? e.kind.valence : 0
      const d = localDate(e.at)
      return {
        entry: e,
        cx: x(dayIndex(d)) + ((i % 3) - 1) * 2,
        cy: y(valenceValue),
        label: `${dateFormat({ day: 'numeric', month: 'short' }).format(new Date(e.at))}: ${moodWord(valenceValue)}`,
      }
    })
    const byDate = new Map<string, number[]>()
    for (const e of moodInMonth) {
      if (e.kind.type !== 'mood') continue
      const d = localDate(e.at)
      byDate.set(d, [...(byDate.get(d) ?? []), e.kind.valence])
    }
    const points: { day: number; value: number; date: string }[] = []
    for (let i = 0; i < 30; i++) {
      const date = addDays(monthStart, i)
      const recent: number[] = []
      for (let j = 0; j < 7; j++) {
        const inner = addDays(date, -j)
        if (inner < monthStart) continue
        recent.push(...(byDate.get(inner) ?? []))
      }
      if (recent.length > 0) {
        points.push({
          day: i,
          value: recent.reduce((a, b) => a + b, 0) / recent.length,
          date,
        })
      }
    }
    const line = points
      .map((p, i) => `${i === 0 ? 'M' : 'L'}${x(p.day).toFixed(1)},${y(p.value).toFixed(1)}`)
      .join(' ')
    return { W, left, plotW, top, plotH, y, dots, line, points }
  })

  const latestMood = $derived(moodInMonth[moodInMonth.length - 1] ?? null)
  const latestMoodDay = $derived(summary?.moodByDay[summary.moodByDay.length - 1] ?? null)
  const weekAverage = $derived(
    (() => {
      const cutoff = addDays(today, -6)
      const recent = moodInMonth.filter((e) => localDate(e.at) >= cutoff)
      if (recent.length === 0) return null
      const sum = recent.reduce((n, e) => n + (e.kind.type === 'mood' ? e.kind.valence : 0), 0)
      return sum / recent.length
    })(),
  )

  // ── meditation ─────────────────────────────────────────────────────────

  const mindfulPoints = $derived.by(() => {
    const byDay = new Map((summary?.mindfulByDay ?? []).map((d) => [d.date, d] as const))
    return Array.from({ length: 30 }, (_, i) => {
      const date = addDays(monthStart, i)
      const day = byDay.get(date)
      const minutes = Math.round(day?.minutes ?? 0)
      return { date, value: minutes, label: `${minutes} min` }
    })
  })

  let medOpen = $state(false)
  let medMinutes = $state<number | null>(null)
  let medAt = $state('')
  let savingMed = $state(false)

  async function saveMeditation() {
    const minutes = Number(medMinutes)
    if (!Number.isFinite(minutes) || minutes <= 0 || savingMed) return
    savingMed = true
    const when = medAt ? new Date(medAt).toISOString() : undefined
    const done = await health.logMeditation(minutes, when)
    savingMed = false
    if (done) {
      medMinutes = null
      medAt = ''
      medOpen = false
    }
  }

  // ── check-ins ──────────────────────────────────────────────────────────

  async function toggleCheckins() {
    if (!health.settings) return
    await health.saveSettings({
      ...health.settings,
      mind: { checkins: !checkinsOn },
    })
  }

  const checkinEntries = $derived(
    entries
      .filter((e) => e.kind.type === 'checkin')
      .slice()
      .sort((a, b) => b.at.localeCompare(a.at)),
  )

  function latestOf(instrument: Instrument): HealthEntry | null {
    return (
      checkinEntries.find((e) => e.kind.type === 'checkin' && e.kind.instrument === instrument) ??
      null
    )
  }

  function dueText(instrument: Instrument): string {
    if (summary?.due.includes(instrument)) return 'Due now'
    const last = latestOf(instrument)
    if (!last) return 'Due now'
    return `Next due ${addDays(localDate(last.at), 14)}`
  }

  let interview = $state<Instrument | null>(null)
  let answers = $state<number[]>([])
  let step = $state(0)
  let savingCheckin = $state(false)
  let review = $state<HealthEntry | null>(null)

  function startCheckin(instrument: Instrument) {
    interview = instrument
    answers = Array.from({ length: instrumentInfo(instrument).questions.length }, () => -1)
    step = 0
    review = null
  }

  function cancelCheckin() {
    interview = null
    answers = []
    step = 0
  }

  const answeredAll = $derived(answers.length > 0 && answers.every((a) => a >= 0))
  const currentInfo = $derived(interview ? instrumentInfo(interview) : null)

  async function saveCheckin() {
    if (!interview || !answeredAll || savingCheckin) return
    savingCheckin = true
    const entry = blankEntry({
      type: 'checkin',
      instrument: interview,
      answers: [...answers],
      score: checkinScore(answers),
      needsSupport: interview === 'phq9' && (answers[8] ?? 0) > 0,
    })
    const saved = await health.saveHealthEntry(entry)
    savingCheckin = false
    if (saved) {
      review = saved
      interview = null
      answers = []
      step = 0
    }
  }

  const supportNow = $derived(
    (review !== null && entryNeedsSupport(review)) ||
      (summary?.latestCheckins.some((c) => c.needsSupport) ?? false),
  )

  function checkinScoreOf(entry: HealthEntry): number {
    return entry.kind.type === 'checkin' ? entry.kind.score : 0
  }

  // ── aches and injuries ─────────────────────────────────────────────────

  const painEntries = $derived(
    entries
      .filter((e) => e.kind.type === 'pain' || e.kind.type === 'injury')
      .slice()
      .sort((a, b) => b.at.localeCompare(a.at)),
  )

  let painRegion = $state<BodyRegion>('knee')
  let painSide = $state<Side>('both')
  let painIntensity = $state<number>(3)
  let savingPain = $state(false)

  async function savePain() {
    const intensity = Number(painIntensity)
    if (!Number.isFinite(intensity) || intensity < 0 || intensity > 10 || savingPain) return
    savingPain = true
    const entry = blankEntry({
      type: 'pain',
      region: painRegion,
      side: painSide,
      intensity: Math.round(intensity),
      quality: '',
    })
    const saved = await health.saveHealthEntry(entry)
    savingPain = false
    if (saved) painIntensity = 3
  }

  function formatDay(at: string): string {
    return `${dateFormat({ weekday: 'short', day: 'numeric', month: 'short' }).format(new Date(at))} · ${formatInstantTime(at)}`
  }
</script>

<div class="mind scroll">
  <div class="page">
    {#if !summary}
      <Loading centred />
    {:else}
      {#if supportNow}
        <section class="card page-card support" role="alert" aria-labelledby="mind-support">
          <h2 class="eyebrow" id="mind-support">You deserve support</h2>
          <ul>
            {#each SUPPORT_LINES as line (line)}
              <li>{line}</li>
            {/each}
          </ul>
        </section>
      {/if}

      <section class="card page-card" aria-labelledby="mind-how">
        <div class="card-head">
          <h2 class="eyebrow" id="mind-how">How are you?</h2>
          <span class="quiet">A mood is saved as you tell it</span>
        </div>
        <div class="scale" role="group" aria-label="Mood">
          {#each MOOD_SCALE as option (option.valence)}
            <button
              class="mood-btn"
              class:sel={valence === option.valence}
              aria-pressed={valence === option.valence}
              onclick={() => (valence = option.valence)}
            >
              <span class="cue" aria-hidden="true">{option.cue}</span>
              <span class="mood-label">{option.label}</span>
            </button>
          {/each}
        </div>

        <div class="chips-block">
          <h3 class="sub-head">Feelings</h3>
          <div class="chips" role="group" aria-label="Feelings">
            {#each MOOD_FEELINGS as word (word)}
              <button
                class="chip-btn"
                class:sel={feelings.includes(word)}
                aria-pressed={feelings.includes(word)}
                onclick={() => (feelings = toggle(feelings, word))}>{word}</button
              >
            {/each}
          </div>
        </div>

        <div class="chips-block">
          <h3 class="sub-head">What's affecting you?</h3>
          <div class="chips" role="group" aria-label="What's affecting you">
            {#each MOOD_ABOUT as word (word)}
              <button
                class="chip-btn"
                class:sel={about.includes(word)}
                aria-pressed={about.includes(word)}
                onclick={() => (about = toggle(about, word))}>{word}</button
              >
            {/each}
          </div>
        </div>

        <label class="form-row">
          <span>Note (optional)</span>
          <textarea
            class="field"
            rows="2"
            bind:value={note}
            placeholder="Anything worth remembering"
          ></textarea>
        </label>

        <div class="actions">
          <button
            class="btn btn-primary"
            disabled={valence === null || savingMood}
            onclick={saveMood}
          >
            Save
          </button>
        </div>
      </section>

      <section class="card page-card" aria-labelledby="mind-mood-chart">
        <div class="card-head">
          <h2 class="eyebrow" id="mind-mood-chart">Mood over 30 days</h2>
          <span class="quiet">
            {#if latestMoodDay}
              Latest mean {latestMoodDay.mean.toFixed(1)}
            {:else}
              No moods in 30 days
            {/if}
          </span>
        </div>
        {#if moodInMonth.length === 0}
          <p class="quiet">Log a mood above to see it here.</p>
        {:else}
          <svg
            class="mood-chart"
            bind:clientWidth={moodWidth}
            viewBox="0 -2 {moodChart.W} 150"
            height="152"
            role="img"
            aria-label="Mood entries over the last 30 days, with a 7-day average line"
          >
            <line
              x1={moodChart.left}
              x2={moodChart.left + moodChart.plotW}
              y1={moodChart.y(0)}
              y2={moodChart.y(0)}
              class="grid"
            />
            <line
              x1={moodChart.left}
              x2={moodChart.left + moodChart.plotW}
              y1={moodChart.top}
              y2={moodChart.top}
              class="grid"
            />
            <line
              x1={moodChart.left}
              x2={moodChart.left + moodChart.plotW}
              y1={moodChart.top + moodChart.plotH}
              y2={moodChart.top + moodChart.plotH}
              class="grid"
            />
            <text x="2" y={moodChart.top + 4} class="axis-text">+3 pleasant</text>
            <text x="2" y={moodChart.y(0) + 4} class="axis-text">0 neutral</text>
            <text x="2" y={moodChart.top + moodChart.plotH + 4} class="axis-text"
              >-3 unpleasant</text
            >
            {#if moodChart.line}
              <path d={moodChart.line} class="avg-line" />
            {/if}
            {#each moodChart.dots as dot (dot.entry.id)}
              <circle cx={dot.cx} cy={dot.cy} r="4" class="dot">
                <title>{dot.label}</title>
              </circle>
            {/each}
            <text x={moodChart.left} y={moodChart.top + moodChart.plotH + 18} class="axis-text">
              {monthStart.slice(5)}
            </text>
            <text
              x={moodChart.left + moodChart.plotW}
              y={moodChart.top + moodChart.plotH + 18}
              text-anchor="end"
              class="axis-text"
            >
              {today.slice(5)}
            </text>
          </svg>
          <p class="quiet">
            {plural(moodInMonth.length, 'entry', 'entries')} ·
            {#if weekAverage !== null}
              7-day average {weekAverage.toFixed(1)} ({moodWord(Math.round(weekAverage))})
            {:else}
              no 7-day average yet
            {/if}
            {#if latestMood && latestMood.kind.type === 'mood'}
              · latest {moodWord(latestMood.kind.valence)}
            {/if}
          </p>
        {/if}
      </section>

      <section class="card page-card" aria-labelledby="mind-meditation">
        <div class="card-head">
          <h2 class="eyebrow" id="mind-meditation">Meditation</h2>
          <span class="quiet">
            {summary.streak}
            {summary.streak === 1 ? 'day' : 'days'} in a row ·
            {plural(summary.sessions, 'session')} in 30 days
          </span>
        </div>
        <ColumnChart points={mindfulPoints} color={ACCENT} height={92} unit="min" />
        <div class="actions">
          <button class="btn" aria-expanded={medOpen} onclick={() => (medOpen = !medOpen)}>
            {medOpen ? 'Close' : 'Log a session'}
          </button>
        </div>
        {#if medOpen}
          <form
            class="inline-form"
            onsubmit={(e) => {
              e.preventDefault()
              void saveMeditation()
            }}
          >
            <label class="form-row small">
              <span>Minutes</span>
              <input
                class="field"
                type="number"
                min="1"
                max="1440"
                step="1"
                bind:value={medMinutes}
              />
            </label>
            <label class="form-row small">
              <span>When</span>
              <input class="field" type="datetime-local" bind:value={medAt} />
            </label>
            <button class="btn btn-primary" disabled={!medMinutes || medMinutes <= 0 || savingMed}>
              Save session
            </button>
          </form>
        {/if}
      </section>

      <section class="card page-card" aria-labelledby="mind-checkins">
        <div class="card-head">
          <h2 class="eyebrow" id="mind-checkins">Check-ins</h2>
          <button
            class="switch"
            role="switch"
            aria-checked={checkinsOn}
            aria-label="Two-week check-ins"
            onclick={toggleCheckins}
          >
            <span class="switch-knob" class:on={checkinsOn}></span>
            {checkinsOn ? 'On' : 'Off'}
          </button>
        </div>

        {#if !checkinsOn}
          <p class="quiet">
            A PHQ-9 and a GAD-7 every two weeks, only if you turn them on. They stay on this device,
            no reminder is sent, and the assistant cannot fill one in for you. A check-in is a
            screening, not a diagnosis.
          </p>
        {:else}
          <div class="checkin-cards">
            {#each INSTRUMENTS as info (info.instrument)}
              {@const last = latestOf(info.instrument)}
              <div class="checkin-card">
                <div class="checkin-top">
                  <span class="checkin-name">{info.label}</span>
                  <span class="chip">{dueText(info.instrument)}</span>
                </div>
                {#if last && last.kind.type === 'checkin'}
                  <p class="checkin-last">
                    Last {formatDay(last.at)}: {checkinScoreOf(last)} / {info.maxScore} ·
                    {checkinBand(info.instrument, checkinScoreOf(last))}
                    <span class="disclaimer">{CHECKIN_DISCLAIMER}</span>
                  </p>
                {:else}
                  <p class="quiet">No check-in yet.</p>
                {/if}
                <div class="actions">
                  <button
                    class="btn btn-primary"
                    disabled={interview !== null}
                    onclick={() => startCheckin(info.instrument)}>Start {info.label}</button
                  >
                </div>
              </div>
            {/each}
          </div>

          {#if review && review.kind.type === 'checkin'}
            {@const info = instrumentInfo(review.kind.instrument)}
            <div class="result">
              <h3 class="sub-head">Your {info.label} result</h3>
              {#if entryNeedsSupport(review)}
                <ul class="support-lines">
                  {#each SUPPORT_LINES as line (line)}
                    <li>{line}</li>
                  {/each}
                </ul>
              {/if}
              <p class="score-line">
                <strong>{checkinScoreOf(review)} / {info.maxScore}</strong>
                <span>{checkinBand(review.kind.instrument, checkinScoreOf(review))}</span>
                <span class="disclaimer">{CHECKIN_DISCLAIMER}</span>
              </p>
            </div>
          {/if}

          {#if interview && currentInfo}
            <form
              class="checkin-form"
              onsubmit={(e) => {
                e.preventDefault()
                void saveCheckin()
              }}
            >
              <div class="card-head">
                <h3 class="sub-head">{currentInfo.label}</h3>
                <button type="button" class="btn small-btn" onclick={cancelCheckin}>Cancel</button>
              </div>
              <p class="prompt">{currentInfo.prompt}</p>
              {#each currentInfo.questions as question, i (i)}
                {#if !phone.on || i === step}
                  <fieldset class="question">
                    <legend>{i + 1}. {question}</legend>
                    <div class="answers" role="radiogroup" aria-label="Answer">
                      {#each CHECKIN_ANSWERS as answer (answer.value)}
                        <button
                          type="button"
                          class="answer-btn"
                          class:sel={answers[i] === answer.value}
                          role="radio"
                          aria-checked={answers[i] === answer.value}
                          onclick={() => {
                            const next = [...answers]
                            next[i] = answer.value
                            answers = next
                          }}
                        >
                          {answer.label}
                          <span class="answer-score">{answer.value}</span>
                        </button>
                      {/each}
                    </div>
                  </fieldset>
                {/if}
              {/each}
              {#if interview === 'phq9' && (answers[8] ?? 0) > 0}
                <!-- At once, where they are, not only after a save that may
                     fail: the ninth answer is enough. -->
                <ul class="support-lines" role="alert">
                  {#each SUPPORT_LINES as line (line)}
                    <li>{line}</li>
                  {/each}
                </ul>
              {/if}
              <div class="form-nav">
                {#if phone.on}
                  <button
                    type="button"
                    class="btn"
                    disabled={step === 0}
                    onclick={() => (step = Math.max(0, step - 1))}>Back</button
                  >
                  <span class="quiet">Question {step + 1} of {currentInfo.questions.length}</span>
                  {#if step < currentInfo.questions.length - 1}
                    <button
                      type="button"
                      class="btn btn-primary"
                      onclick={() => (step = Math.min(currentInfo.questions.length - 1, step + 1))}
                      >Next</button
                    >
                  {:else}
                    <button class="btn btn-primary" disabled={!answeredAll || savingCheckin}>
                      Save check-in
                    </button>
                  {/if}
                {:else}
                  <button class="btn btn-primary" disabled={!answeredAll || savingCheckin}>
                    Save check-in
                  </button>
                {/if}
              </div>
            </form>
          {/if}

          {#each INSTRUMENTS as info (info.instrument)}
            {@const history = checkinEntries.filter(
              (e) => e.kind.type === 'checkin' && e.kind.instrument === info.instrument,
            )}
            {#if history.length > 0}
              <div class="history">
                <h3 class="sub-head">{info.label} history</h3>
                <ul>
                  {#each history.slice(0, 8) as entry (entry.id)}
                    {@const score = checkinScoreOf(entry)}
                    <li>
                      <span>{formatDay(entry.at)}</span>
                      <span class="history-score">
                        {score} / {info.maxScore} · {checkinBand(info.instrument, score)}
                      </span>
                      <span class="disclaimer">{CHECKIN_DISCLAIMER}</span>
                      <button
                        class="icon-btn"
                        aria-label="Delete {info.label} from {formatDay(entry.at)}"
                        title="Delete"
                        onclick={() => health.deleteHealthEntry(entry)}
                      >
                        <Icon name="trash" size={13} />
                      </button>
                    </li>
                  {/each}
                </ul>
              </div>
            {/if}
          {/each}
        {/if}
      </section>

      <HealthBody initialLens="pain" />

      <section class="card page-card" aria-labelledby="mind-aches">
        <div class="card-head">
          <h2 class="eyebrow" id="mind-aches">Aches and injuries</h2>
        </div>
        {#if painEntries.length === 0}
          <p class="quiet">Nothing logged.</p>
        {:else}
          <ul class="aches">
            {#each painEntries as entry (entry.id)}
              <li>
                <span class="ache-what">
                  {#if entry.kind.type === 'pain'}
                    {bodyRegionName(entry.kind.region)} · {sideName(entry.kind.side)} · intensity {entry
                      .kind.intensity}/10
                  {:else if entry.kind.type === 'injury'}
                    {entry.kind.name} · {bodyRegionName(entry.kind.region)} · {sideName(
                      entry.kind.side,
                    )}
                    {#if entry.kind.avoidLoading}· avoid loading{/if}
                    {#if entry.kind.healed}· healed {entry.kind.healed}{/if}
                  {/if}
                </span>
                <span class="quiet">{formatDay(entry.at)}</span>
                <button
                  class="icon-btn"
                  aria-label="Delete {entry.kind.type === 'injury' ? entry.kind.name : 'pain'}"
                  title="Delete"
                  onclick={() => health.deleteHealthEntry(entry)}
                >
                  <Icon name="trash" size={13} />
                </button>
              </li>
            {/each}
          </ul>
        {/if}

        <form
          class="inline-form wrap"
          onsubmit={(e) => {
            e.preventDefault()
            void savePain()
          }}
        >
          <label class="form-row small">
            <span>Region</span>
            <select class="field" bind:value={painRegion}>
              {#each BODY_REGIONS as region (region)}
                <option value={region}>{bodyRegionName(region)}</option>
              {/each}
            </select>
          </label>
          <label class="form-row small">
            <span>Side</span>
            <select class="field" bind:value={painSide}>
              {#each BODY_SIDES as side (side.value)}
                <option value={side.value}>{side.label}</option>
              {/each}
            </select>
          </label>
          <label class="form-row small">
            <span>Intensity (0–10)</span>
            <input
              class="field"
              type="number"
              min="0"
              max="10"
              step="1"
              bind:value={painIntensity}
            />
          </label>
          <button class="btn btn-primary" disabled={savingPain}>Add pain</button>
        </form>
      </section>
    {/if}
  </div>
</div>

<style>
  .mind {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .page {
    max-width: var(--page-w);
    margin: 0 auto;
    padding: var(--sp-2) var(--sp-6) var(--fab-clear);
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .card-head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--sp-2) var(--sp-3);
  }
  .quiet {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .sub-head {
    margin: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .scale {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(94px, 1fr));
    gap: var(--sp-2);
  }
  .mood-btn {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    min-height: 52px;
    padding: var(--sp-2);
    border-radius: var(--radius-md, 10px);
    border: 1px solid var(--border);
    background: var(--bg);
    color: var(--fg);
    font-size: var(--text-sm);
  }
  .mood-btn:hover {
    background: var(--bg-hover);
  }
  .mood-btn.sel {
    border-color: var(--app-health, var(--accent));
    background: color-mix(in oklab, var(--app-health, var(--accent)) 16%, transparent);
    font-weight: 600;
  }
  .cue {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    letter-spacing: 1px;
  }
  .mood-btn.sel .cue {
    color: var(--fg);
  }
  .chips-block {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .chip-btn {
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    padding: 4px 10px;
    background: var(--bg);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .chip-btn:hover {
    background: var(--bg-hover);
  }
  .chip-btn.sel {
    border-color: var(--app-health, var(--accent));
    background: color-mix(in oklab, var(--app-health, var(--accent)) 16%, transparent);
    color: var(--fg);
    font-weight: 600;
  }
  .form-row {
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
    gap: 4px;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .form-row.small {
    min-width: 120px;
  }
  .form-row textarea,
  .form-row input,
  .form-row select {
    width: 100%;
    box-sizing: border-box;
  }
  .mood-chart {
    width: 100%;
    height: 152px;
    display: block;
  }
  .form-row textarea {
    min-height: 4.5em;
    resize: vertical;
  }
  .grid {
    stroke: var(--border);
    stroke-width: 1;
  }
  .axis-text {
    fill: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .avg-line {
    fill: none;
    stroke: var(--app-health, var(--accent));
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
    opacity: 0.75;
  }
  .dot {
    fill: var(--app-health, var(--accent));
    stroke: var(--bg);
    stroke-width: 1.5;
  }
  .inline-form {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--sp-3);
  }
  .inline-form.wrap {
    align-items: flex-end;
  }
  .switch {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    padding: 4px 12px 4px 6px;
    background: var(--bg);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .switch-knob {
    width: 30px;
    height: 18px;
    border-radius: var(--radius-pill);
    background: var(--bg-sunken);
    position: relative;
    transition: background 0.15s;
  }
  .switch-knob::after {
    content: '';
    position: absolute;
    top: 2px;
    left: 2px;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--fg-faint);
    transition: transform 0.15s;
  }
  .switch-knob.on {
    background: var(--app-health, var(--accent));
  }
  .switch-knob.on::after {
    transform: translateX(12px);
    background: var(--bg);
  }
  .checkin-cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: var(--sp-3);
  }
  .checkin-card {
    border: 1px solid var(--border);
    border-radius: var(--radius-md, 10px);
    padding: var(--sp-3);
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .checkin-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  .checkin-name {
    font-weight: 600;
  }
  .chip {
    border-radius: var(--radius-pill);
    padding: 2px 8px;
    font-size: var(--text-xs);
    font-weight: 600;
    background: var(--bg-sunken);
    color: var(--fg-muted);
  }
  .checkin-last,
  .score-line {
    margin: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .disclaimer {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .prompt {
    margin: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .question {
    border: 0;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .question legend {
    padding: 0;
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 550;
  }
  .answers {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
    gap: var(--sp-2);
  }
  .answer-btn {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
    min-height: 44px;
    padding: var(--sp-2) var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-md, 10px);
    background: var(--bg);
    color: var(--fg);
    font-size: var(--text-sm);
    text-align: left;
  }
  .answer-btn:hover {
    background: var(--bg-hover);
  }
  .answer-btn.sel {
    border-color: var(--app-health, var(--accent));
    background: color-mix(in oklab, var(--app-health, var(--accent)) 16%, transparent);
    font-weight: 600;
  }
  .answer-score {
    color: var(--fg-faint);
    font-size: var(--text-xs);
  }
  .form-nav {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  .checkin-form,
  .result {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    border-top: 1px solid var(--border);
    padding-top: var(--sp-3);
  }
  .support {
    border-color: color-mix(in oklab, var(--warning) 45%, var(--border));
    background: color-mix(in oklab, var(--warning) 8%, var(--bg));
  }
  .support ul,
  .support-lines {
    margin: 0;
    padding-left: 1.2em;
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--fg);
  }
  .history {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .history ul,
  .aches {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .history li,
  .aches li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .history-score {
    color: var(--fg);
    font-weight: 550;
  }
  .ache-what {
    flex: 1;
    min-width: 140px;
    color: var(--fg);
  }
  .icon-btn {
    border: 0;
    background: transparent;
    color: var(--fg-subtle);
    padding: 4px;
    border-radius: 6px;
    cursor: pointer;
  }
  .icon-btn:hover {
    background: var(--bg-hover);
    color: var(--danger);
  }
  .small-btn {
    min-height: 32px;
    padding-inline: var(--sp-3);
  }
  @media (max-width: 520px) {
    .page {
      padding-inline: var(--sp-4);
    }
    .answers {
      grid-template-columns: 1fr;
    }
  }
</style>
