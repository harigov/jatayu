<script lang="ts">
  // The Brief panel: the morning, evening or weekly brief, read inside its
  // expandable Overview card -- and the daily podcast, played from it.
  //
  // A brief is a short document -- the shape of the day in one sentence,
  // then a few sections of the model's prose -- and the panel is laid out
  // like one: a reading column for the words, and the pictures, which are
  // drawn from the digest the brief was written from rather than by the
  // model, a little wider beside them. Bottom line first, so the headline
  // is the loudest thing in the panel and the counts under it the next.
  //
  // Above it, its controls: switch kind, step through older briefs in the run
  // log, hear it through the player in the top bar, make one now, and change
  // what it covers and when (Settings → Briefs). The same controls work on a
  // phone, inside the expanded panel. See `docs/plans/briefs.md`.
  //
  // The daily podcast is a brief too, and its listen slot is what plays it:
  // the audio goes to the player -- the one in the top bar, which goes on when
  // somebody closes the panel -- and Up Next is among its controls, with
  // the show notes and the script it was recorded from below. Until its
  // audio is made the panel says so.

  import { onMount } from 'svelte'
  import { api } from '../../lib/api'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { askByVoice } from '../../lib/ui/action-pane.svelte'
  import { assistant } from '../../lib/assistant/assistant.svelte'
  import {
    KIND_INFO,
    SECTION_INFO,
    briefDay,
    entryLines,
    entryTap,
    entryTarget,
    greeting,
    hasFigure,
    listeningMinutes,
    podcastPlayRequest,
    quietDayOf,
    readingMinutes,
    scriptMinutes,
    sectionTitle,
  } from '../../lib/brief/brief'
  import { briefs } from '../../lib/brief/brief.svelte'
  import { formatClock, friendlyDate, timeOfDay } from '../../lib/format'
  import { listening } from '../../lib/player/listen.svelte'
  import { renderMarkdown } from '../../lib/editor/markdown'
  import { openEntryLink } from '../../lib/goals/plan-actions'
  import { panels } from '../../lib/ui/panels.svelte'
  import { details, phone } from '../../lib/phone/phone.svelte'
  import { player } from '../../lib/player/player.svelte'
  import { app, handle } from '../../lib/state.svelte'
  import { isoDate, todayIso } from '../../lib/time'
  import { openItem } from '../../lib/cards/open'
  import { calendar } from '../../lib/calendar/calendar.svelte'
  import { mail } from '../../lib/mail/mail.svelte'
  import { todo } from '../../lib/todo/todo.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu } from '../../lib/ui/menu'
  import { openExternal } from '../../lib/shell/open-external'
  import { swipeBetween } from '../../lib/ui/swipe-between'
  import {
    BRIEF_KINDS,
    type BriefEntry,
    type BriefKind,
    type BriefPart,
    type BriefSection,
    type ContentRef,
    type Delivered,
    type RoutineRun,
    type RoutineRunId,
  } from '../../lib/types'
  import { upnext } from '../../lib/feed/upnext.svelte'
  import BriefFigure from './BriefFigure.svelte'
  import BriefStats from './BriefStats.svelte'
  import BriefTimeline from './BriefTimeline.svelte'
  import BriefWeek from './BriefWeek.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Loading from '../ui/Loading.svelte'
  import { handedOver } from '../../lib/shell/handed-over'

  const { panel = 'brief' }: { panel?: string } = $props()
  const prefix = $derived(`brief-${panel.replace(/[^a-zA-Z0-9_-]/g, '-')}`)

  onMount(() => {
    // Once, where the store keeps itself current from then on (a routine or
    // a run changing reloads it): reopening the panel reads nothing again.
    // See `visit`.
    void briefs.visit()
    // Whether the podcast is already in Up Next is read from it.
    void upnext.load()
  })

  /** The kind somebody picked; until then, the newest brief's. */
  let chosen = $state<BriefKind | null>(null)
  /** The brief being read, when it is not the newest of its kind. */
  let picked = $state<RoutineRunId | null>(null)

  const KIND_SHORT: Record<BriefKind, string> = {
    morning: 'Morning',
    evening: 'Evening',
    weekly: 'Weekly',
    podcast: 'Podcast',
  }

  /** What each section's fold holds, for the line that opens it. Only the
   *  sections that have a picture are here. */
  const FOLD_NAMES: Partial<Record<BriefSection, string>> = {
    review: 'In numbers',
    week: 'Day by day',
    schedule: 'Timeline',
    people: 'Who you’re meeting',
    tasks: 'The list',
    mail: 'Waiting mail',
    weather: 'Forecast',
    goals: 'Where they stand',
    occasions: 'Dates coming up',
    reading: 'Stories',
  }

  /**
   * Each section's mark wears the colour of the app its facts come from --
   * the calendar's for the day, Mail's for the mail -- the way the app bar
   * draws them, so the page reads as made of the rest of the application.
   * Weather is no app's, and gets a sky of its own at the same lightness.
   */
  const SECTION_TINT: Record<BriefSection, string> = {
    review: 'var(--app-journal)',
    week: 'var(--app-calendar)',
    schedule: 'var(--app-calendar)',
    people: 'var(--app-library)',
    tasks: 'var(--app-todo)',
    mail: 'var(--app-mail)',
    weather: 'oklch(var(--app-lightness) var(--app-chroma) 232)',
    goals: 'var(--app-overview)',
    tidbit: 'var(--app-assistant)',
    occasions: 'var(--app-library)',
    reading: 'var(--app-feed)',
    growth: 'var(--app-assistant)',
  }

  /** The kinds worth a pill: those with a brief, or switched on at some point. */
  const kinds = $derived(
    BRIEF_KINDS.filter((k) => briefs.latestOf(k) !== null || briefs.routineOf(k) !== undefined),
  )
  const kind = $derived<BriefKind>(
    chosen && kinds.includes(chosen)
      ? chosen
      : (briefs.latest?.brief?.kind ?? kinds[0] ?? 'morning'),
  )
  /** This kind's briefs, newest first. */
  const history = $derived(briefs.briefs.filter((r) => r.brief?.kind === kind))
  const run = $derived(history.find((r) => r.id === picked) ?? history[0] ?? null)
  const brief = $derived(run?.brief ?? null)
  const digest = $derived(brief?.digest ?? null)
  const position = $derived(run ? history.indexOf(run) : -1)
  const older = $derived(position >= 0 ? (history[position + 1] ?? null) : null)
  const newer = $derived(position > 0 ? (history[position - 1] ?? null) : null)

  const anyRoutine = $derived(BRIEF_KINDS.some((k) => briefs.routineOf(k) !== undefined))
  const making = $derived(briefs.isMaking(kind))
  const hearing = $derived(run ? briefs.isListening(run) : false)
  const askVoice = $derived(askByVoice())

  function pickKind(k: BriefKind) {
    chosen = k
    picked = null
  }

  function makeNow(k: BriefKind = kind) {
    // The new one is shown when it arrives, wherever the reader had stepped
    // back to.
    picked = null
    chosen = k
    void briefs.makeNow(k)
  }

  function listen() {
    if (!run) return
    if (hearing) listening.stop()
    else void briefs.listen(run)
  }

  function openSettings() {
    panels.openSettings('briefs')
  }

  /** The forecast is shown under the day when no part of its own draws it. */
  const weatherUnderDay = $derived(
    !!digest?.weather && !brief?.parts.some((p) => p.section === 'weather'),
  )

  // ── A line's controls ────────────────────────────────────────────────

  /** The entries a part's lines are about: the numbered first part, and
   *  "Worth doing". None on a brief kept before there were entries. */
  function entriesOf(part: BriefPart): BriefEntry[] {
    if (!part.section && !part.title) return digest?.needs ?? []
    if (part.section === 'occasions') return digest?.worth ?? []
    return []
  }

  /** Only "Worth doing" is tapped; what needs them is only opened. */
  function tapOf(part: BriefPart, entry: BriefEntry) {
    return part.section === 'occasions' ? entryTap(entry, briefs.book) : null
  }

  async function open(entry: BriefEntry) {
    const target = entryTarget(entry)
    if (!target) return
    const { to, id } = target
    try {
      if (to === 'link') {
        if (!(await openExternal(id))) briefs.error = `Couldn’t open ${id}`
      } else if (to === 'thread') await mail.openFromElsewhere(id)
      else if (to === 'item') await openItem(id)
      else if (to === 'task') {
        if (handedOver('todo', id)) return
        if (!(await app.goTo('todo'))) return
        await todo.setScope({ kind: 'all' })
        await todo.open(id)
      } else {
        if (handedOver('calendar', `event:${id}`)) return
        if (!(await app.goTo('calendar'))) return
        // On its own day: an event the grid has not loaded cannot be drawn.
        const event = await api.event(id)
        calendar.goto(event.allDay ? event.localDate : isoDate(new Date(event.start)))
        calendar.selection = { kind: 'event', id }
      }
    } catch (e) {
      await handle(e)
    }
  }

  // ── A quiet day ──────────────────────────────────────────────────────

  const quietDay = $derived(briefs.book && brief ? quietDayOf(brief, todayIso()) : null)
  const keptQuiet = $derived(!!quietDay && !!briefs.book?.quiet.includes(quietDay))

  function setQuiet(on: boolean) {
    if (quietDay) void briefs.tap({ what: 'quiet', day: quietDay, on })
  }

  /** The ⋯. A phone has one row of controls, so what a desktop spells out
   *  beside Listen is in here. */
  function more(e: MouseEvent) {
    const at = (e.currentTarget as HTMLElement).getBoundingClientRect()
    menu.showAt(
      at.left,
      at.bottom + 4,
      tidyMenu([
        ...(phone.on
          ? [
              !!audioRef && {
                label: queued ? 'In Up Next' : 'Play next',
                icon: 'queue-add' as const,
                disabled: queued,
                run: queuePodcast,
              },
              {
                label: making ? 'Making it…' : 'Make one now',
                icon: 'sparkle' as const,
                disabled: making,
                run: () => makeNow(),
              },
              !!askVoice && {
                label: 'Ask',
                icon: 'mic' as const,
                disabled: askVoice.disabled,
                run: () => askVoice.run?.(),
              },
              { label: 'Brief settings', icon: 'settings' as const, run: openSettings },
              SEP,
            ]
          : []),
        !!quietDay && {
          label: 'Keep this day quiet',
          icon: 'moon' as const,
          checked: keptQuiet,
          run: () => setQuiet(!keptQuiet),
        },
      ]),
    )
  }

  // ── The daily podcast ────────────────────────────────────────────────

  const podcast = $derived(brief?.kind === 'podcast' ? brief : null)
  const audioRef = $derived<ContentRef | null>(
    podcast?.audio ? { type: 'file', id: podcast.audio } : null,
  )
  const current = $derived(audioRef !== null && player.isCurrent(audioRef))
  const playing = $derived(audioRef !== null && player.isPlaying(audioRef))
  const queued = $derived(audioRef !== null && upnext.isQueued(audioRef))

  /** How long after a podcast was written its audio is still expected. */
  const AUDIO_WAIT_MS = 30 * 60_000

  /** No audio yet, and the podcast is recent enough for it to be on its way. */
  const finishedMs = $derived(run ? Date.parse(run.finishedAt ?? run.startedAt) : Number.NaN)
  const recording = $derived(!!podcast && !podcast.audio && Date.now() - finishedMs < AUDIO_WAIT_MS)

  /** Play the podcast, or pause it, or take it up again where it was left. */
  function playPodcast() {
    if (!podcast) return
    if (audioRef && player.isCurrent(audioRef)) {
      player.toggle()
      return
    }
    const request = podcastPlayRequest(podcast)
    if (request) void player.play(request)
  }

  function queuePodcast() {
    if (audioRef && !queued) void upnext.add(audioRef)
  }

  /** Who says a line: the speaker's name when there are several, else nobody. */
  function said(speaker: string): string {
    const speakers = podcast?.script?.speakers ?? []
    if (speakers.length < 2) return ''
    return speakers.find((s) => s.id === speaker)?.name || speaker
  }

  /** About how many minutes the podcast takes to hear. */
  const podcastMinutes = $derived(
    podcast ? scriptMinutes(podcast.script) || listeningMinutes(podcast) : 0,
  )

  /**
   * Show the run's transcript in the Assistant app -- every tool it called
   * and every word it said -- as the routine log's "What it did, step by
   * step" does (`AssistantPanes.svelte`'s `openRun`).
   */
  async function openTranscript(r: RoutineRun) {
    const thread = r.conversationId
    if (!thread) return
    if (handedOver('assistant', `chat:${thread}`)) return
    assistant.openRun = r.id
    await agent.load()
    if (await app.goTo('assistant')) {
      details.open('assistant')
      await agent.openThread(thread)
    }
  }

  /** A press on a link to a journal page: one listener on the brief, since
   *  the links arrive inside `{@html}`. */
  function entryLinks(node: HTMLElement) {
    const onclick = (e: MouseEvent) => {
      const chip = e.target instanceof Element ? e.target.closest<HTMLElement>('.entry-chip') : null
      if (!chip?.dataset.entry) return
      e.preventDefault()
      void openEntryLink(chip.dataset.entry)
    }
    node.addEventListener('click', onclick)
    return { destroy: () => node.removeEventListener('click', onclick) }
  }

  /** Markdown for one line: **bold** and the rest, without the paragraph. */
  function inline(md: string): string {
    const html = renderMarkdown(md.trim(), { linkHosts: true })
    const one = /^<p>([\s\S]*)<\/p>$/.exec(html)
    return one && !one[1]!.includes('<p>') ? one[1]! : html
  }

  /** "tomorrow at 7:00 AM", "on Sunday at 8:00 AM" -- when a brief next comes. */
  function arrives(k: BriefKind): string | null {
    const routine = briefs.routineOf(k)
    if (!routine?.enabled || routine.trigger.type !== 'schedule') return null
    if (!routine.nextDue) return `at ${formatClock(routine.trigger.at)}`
    const next = new Date(routine.nextDue)
    const day = friendlyDate(isoDate(next))
    const on = day === 'Today' ? 'today' : day === 'Tomorrow' ? 'tomorrow' : `on ${day}`
    return `${on} at ${timeOfDay(next)}`
  }

  function sentLine(d: Delivered): string {
    if (d.ok) {
      if (d.to === 'email') return `Emailed to ${d.detail}`
      if (d.to === 'phone')
        return d.detail ? `Sent to your phone: ${d.detail}` : 'Sent to your phone'
      return `Sent to ${d.detail || 'your phone'}`
    }
    if (d.to === 'email') return `Not emailed: ${d.detail}`
    return `Not sent to your phone: ${d.detail}`
  }

  const madeAt = $derived(run ? (digest?.madeAt ?? run.finishedAt ?? run.startedAt) : null)
  const greetingLine = $derived(
    digest ? greeting(digest.firstName, digest.madeAt ? new Date(digest.madeAt) : undefined) : '',
  )
</script>

{#snippet controls(entry: BriefEntry, tap: ReturnType<typeof entryTap>)}
  {@const target = entryTarget(entry)}
  <span class="acts">
    {#if tap}
      <button
        class="btn btn-sm tap"
        aria-label="{tap.done ? 'Undo' : tap.label}: {entry.who || entry.title}"
        onclick={() => void briefs.tap(tap.tap)}
      >
        {tap.done ? 'Undo' : tap.label}
      </button>
    {/if}
    {#if target}
      <IconButton
        icon="chevron"
        label={target.label}
        size="small"
        onclick={() => void open(entry)}
      />
    {/if}
  </span>
{/snippet}

{#snippet stepper()}
  <div class="step" role="group" aria-label="Brief history">
    <IconButton
      icon="chevron"
      label="Previous brief"
      size="small"
      class="back"
      disabled={!older}
      onclick={() => older && (picked = older.id)}
    />
    <span class="when">{brief ? friendlyDate(brief.day) : ''}</span>
    <IconButton
      icon="chevron"
      label="Next brief"
      size="small"
      disabled={!newer}
      onclick={() => newer && (picked = newer.id)}
    />
    {#if newer}
      <button class="btn btn-sm" onclick={() => (picked = null)}>Latest</button>
    {/if}
  </div>
{/snippet}

<div class="briefs">
  <div class="scroll body">
    {#if briefs.enabled && briefs.loaded}
      <div class="controls">
        {#if kinds.length > 1}
          <div class="kinds" role="group" aria-label="Which brief">
            {#each kinds as k (k)}
              <button
                class="kind"
                class:on={k === kind}
                aria-pressed={k === kind}
                onclick={() => pickKind(k)}
              >
                {KIND_SHORT[k]}
                {#if briefs.isMaking(k)}<span class="spinner" aria-hidden="true"></span>{/if}
              </button>
            {/each}
          </div>
        {/if}
        {#if run && !phone.on}{@render stepper()}{/if}
        <div class="tools">
          {#if phone.on}
            {#if run && !podcast}
              <IconButton
                icon={hearing ? 'stop' : 'play'}
                label={hearing ? 'Stop reading it aloud' : 'Hear this brief read aloud'}
                disabled={!listening.available}
                on={hearing}
                onclick={listen}
              />
            {:else if podcast && audioRef}
              <IconButton
                icon={playing ? 'pause' : 'play'}
                label={playing ? 'Pause' : current ? 'Resume' : 'Play'}
                onclick={playPodcast}
              />
            {/if}
            <IconButton icon="more" label="More for this brief" menu onclick={more} />
          {:else}
            {#if run && !podcast}
              <button
                class="btn btn-outline btn-sm"
                aria-pressed={hearing}
                disabled={!listening.available}
                title={listening.available
                  ? hearing
                    ? 'Stop reading it aloud'
                    : 'Hear this brief read aloud'
                  : 'You can’t listen in this window.'}
                onclick={listen}
              >
                <Icon name={hearing ? 'stop' : 'play'} size={13} />
                {hearing ? 'Stop' : 'Listen'}
              </button>
            {:else if podcast && audioRef}
              <button class="btn btn-outline btn-sm" onclick={playPodcast}>
                <Icon name={playing ? 'pause' : 'play'} size={13} />
                {playing ? 'Pause' : current ? 'Resume' : 'Play'}
              </button>
              <button class="btn btn-sm" disabled={queued} onclick={queuePodcast}>
                <Icon name="queue-add" size={13} />
                {queued ? 'In Up Next' : 'Play next'}
              </button>
            {/if}
            <button class="btn btn-sm" disabled={making} onclick={() => makeNow()}>
              {#if making}<span class="spinner" aria-hidden="true"></span>{/if}
              {making ? 'Making it…' : 'Make one now'}
            </button>
            {#if askVoice}
              <button
                class="btn btn-sm"
                disabled={askVoice.disabled}
                title={askVoice.label}
                aria-label="Ask"
                onclick={() => {
                  if (askVoice) askVoice.run?.()
                }}
              >
                <Icon name="mic" size={13} />
                <span class="word">Ask</span>
              </button>
            {/if}
            <button class="btn btn-sm" aria-label="Brief settings" onclick={openSettings}>
              <Icon name="settings" size={13} />
              <span class="word">Settings</span>
            </button>
            {#if quietDay}
              <IconButton
                icon="more"
                label="More for this brief"
                size="small"
                menu
                onclick={more}
              />
            {/if}
          {/if}
        </div>
      </div>
    {/if}

    {#if briefs.enabled && briefs.loaded && quietDay && keptQuiet}
      <p class="quiet-note text" role="status">
        <Icon name="moon" size={13} />
        <span>{briefDay(quietDay)} is kept quiet: no suggestions.</span>
        <button class="btn btn-sm" onclick={() => setQuiet(false)}>Undo</button>
      </p>
    {/if}

    {#if briefs.bookError}
      <p class="oops" role="alert">
        <span class="oops-icon"><Icon name="alert" size={14} weight={1.8} /></span>
        {briefs.bookError}
      </p>
    {/if}

    {#if briefs.error}
      <p class="oops" role="alert">
        <span class="oops-icon"><Icon name="alert" size={14} weight={1.8} /></span>
        {briefs.error}
      </p>
    {/if}

    {#if run && kind !== 'podcast' && !listening.available}
      <!-- Said on the page, not only in the disabled button's tooltip, which a
           phone has no way to show. -->
      <p class="hint text listen-note">You can’t listen in this window.</p>
    {/if}

    {#if !briefs.enabled}
      <EmptyState lead="Briefs aren’t available on this device"></EmptyState>
    {:else if !briefs.loaded}
      <Loading label="Loading your briefs…" centred />
    {:else if run && brief && digest}
      {#if making}
        <p class="writing text" role="status">
          <span class="spinner" aria-hidden="true"></span>
          {#if kind === 'podcast'}
            Making a new daily podcast: the script first, then the audio. It appears here in a few
            minutes.
          {:else}
            Writing a new {KIND_INFO[kind].name.toLowerCase()}. It appears here in a minute or two.
          {/if}
        </p>
      {/if}

      {#key run.id}
        <!-- A drag across it on a phone steps as the ‹ and › do. -->
        <article
          class="page"
          aria-labelledby={`${prefix}-headline`}
          use:entryLinks
          use:swipeBetween={{
            next: newer ? () => (picked = newer?.id ?? null) : null,
            prev: older ? () => (picked = older?.id ?? null) : null,
          }}
        >
          <header class="hero text">
            {#if phone.on}
              <!-- The way through older ones stands beside the date it changes. -->
              <div class="dated">
                <p class="kicker">{KIND_INFO[brief.kind].name}</p>
                {@render stepper()}
              </div>
            {:else}
              <p class="kicker">{KIND_INFO[brief.kind].name} · {briefDay(brief.day)}</p>
            {/if}
            {#if greetingLine}<p class="greet">{greetingLine}</p>{/if}
            <h1 class="headline" id={`${prefix}-headline`}>
              <!-- Safe by construction: `renderMarkdown` escapes its input
                   before any pattern runs (see `lib/editor/markdown.ts`). -->
              <!-- eslint-disable-next-line svelte/no-at-html-tags -->
              {@html inline(brief.headline)}
            </h1>
            <p class="meta">
              {#if podcast}
                {#if podcastMinutes > 0}<span>About {podcastMinutes} min to hear</span>{/if}
              {:else}
                <span>{readingMinutes(brief)} min read</span>
                <span class="sep-dot" aria-hidden="true">·</span>
                <span>{listeningMinutes(brief)} min to hear</span>
              {/if}
            </p>
          </header>

          {#if podcast}
            {#if !audioRef}
              <div class="text listen" role="group" aria-label="The podcast">
                {#if recording}
                  <p class="recording" role="status">
                    <span class="spinner" aria-hidden="true"></span>
                    The audio is being made. It will be here in a few minutes; the script is below.
                  </p>
                {:else}
                  <p class="recording" role="status">
                    <span class="note-icon"><Icon name="info" size={13} weight={1.7} /></span>
                    No audio was made for this one. The script is below.
                  </p>
                {/if}
              </div>
            {/if}
          {:else}
            <details class="fold glance wide">
              <summary>At a glance</summary>
              <BriefStats {digest} />
            </details>
          {/if}

          {#each brief.parts as part, i (i)}
            {@const section = part.section && part.section in SECTION_INFO ? part.section : null}
            <section
              class="part"
              class:intro={!section && !part.title}
              aria-labelledby={section || part.title ? `${prefix}-part-${i}` : undefined}
              aria-label={section || part.title ? undefined : 'Introduction'}
            >
              {#if section || part.title}
                <h2
                  class="part-title text"
                  id={`${prefix}-part-${i}`}
                  style="--tint: {section ? SECTION_TINT[section] : 'var(--accent)'}"
                >
                  {#if section}
                    <span class="mark" aria-hidden="true">
                      <Icon name={SECTION_INFO[section].icon} size={16} weight={1.7} />
                    </span>
                  {/if}
                  <span>{part.title || (section ? sectionTitle(section, brief.kind) : '')}</span>
                </h2>
              {/if}

              {#if part.body.trim()}
                {@const entries = entriesOf(part)}
                {@const listed = entries.length ? entryLines(part, entries) : null}
                <!-- Safe by construction, as the headline is. -->
                <!-- eslint-disable svelte/no-at-html-tags -->
                <div class="prose text">
                  {#if listed}
                    {#if listed.before}{@html renderMarkdown(listed.before, {
                        linkHosts: true,
                      })}{/if}
                    <svelte:element
                      this={listed.ordered ? 'ol' : 'ul'}
                      class="entries"
                      start={listed.ordered ? listed.start : undefined}
                    >
                      {#each listed.lines as { entry, text } (entry.id)}
                        {@const tap = tapOf(part, entry)}
                        <li>
                          <div class="entry-line" class:tappable={tap}>
                            <div class="said" class:done={tap?.done}>{@html inline(text)}</div>
                            {@render controls(entry, tap)}
                          </div>
                        </li>
                      {/each}
                    </svelte:element>
                    {#if listed.after}{@html renderMarkdown(listed.after, { linkHosts: true })}{/if}
                  {:else}
                    {@html renderMarkdown(part.body, { linkHosts: true })}
                  {/if}
                </div>
                <!-- eslint-enable svelte/no-at-html-tags -->
                {#if !listed}
                  {@const usable = entries.filter((e) => tapOf(part, e) || entryTarget(e))}
                  {#if usable.length}
                    <ul class="after-part text" aria-label="From this part">
                      {#each usable as entry (entry.id)}
                        {@const tap = tapOf(part, entry)}
                        <li class:done={tap?.done}>
                          <span class="name">{entry.who || entry.title}</span>
                          {@render controls(entry, tap)}
                        </li>
                      {/each}
                    </ul>
                  {/if}
                {/if}
              {/if}

              {#if (section === 'schedule' || section === 'week') && weatherUnderDay}
                <!-- The forecast has no part of its own now: it goes under the day. -->
                <details class="fold figure-fold wide">
                  <summary>{FOLD_NAMES.weather}</summary>
                  <div class="figure"><BriefFigure section="weather" {digest} /></div>
                </details>
              {/if}

              {#if section && hasFigure(section, digest)}
                <details class="fold figure-fold wide">
                  <!-- Named by what is in it: the heading above says the rest. -->
                  <summary>{FOLD_NAMES[section] ?? 'Details'}</summary>
                  <div class="figure">
                    {#if section === 'schedule'}
                      <BriefTimeline {digest} />
                    {:else if section === 'week'}
                      <BriefWeek {digest} />
                    {:else}
                      <BriefFigure {section} {digest} />
                    {/if}
                  </div>
                </details>
              {/if}
            </section>
          {/each}

          {#if podcast?.script && podcast.script.lines.length > 0}
            <section class="part" aria-labelledby={`${prefix}-script`}>
              <h2 class="part-title text" id={`${prefix}-script`} style="--tint: var(--app-feed)">
                <span class="mark" aria-hidden="true">
                  <Icon name="podcast" size={16} weight={1.7} />
                </span>
                <span>The script</span>
              </h2>
              <div class="prose text">
                {#each podcast.script.lines as line, i (i)}
                  <p>
                    {#if said(line.speaker)}<b class="speaker">{said(line.speaker)}</b>{/if}
                    {line.text}
                  </p>
                {/each}
              </div>
            </section>
          {/if}

          <footer class="foot text">
            <p class="made">
              {#if madeAt}<span>Made at {timeOfDay(new Date(madeAt))}</span>{/if}
              {#if run.conversationId}
                <span class="sep-dot" aria-hidden="true">·</span>
                <button class="link" onclick={() => void openTranscript(run)}>
                  See how it was written
                </button>
              {/if}
            </p>
            {#each run.delivered ?? [] as d, i (i)}
              <p class="note" class:failed={!d.ok}>
                <span class="note-icon">
                  <Icon
                    name={d.ok ? (d.to === 'email' ? 'mail' : 'share') : 'alert'}
                    size={13}
                    weight={1.7}
                  />
                </span>
                {sentLine(d)}
              </p>
            {/each}
            {#each digest.gaps as gap, i (i)}
              <p class="note">
                <span class="note-icon"><Icon name="info" size={13} weight={1.7} /></span>
                {gap}
              </p>
            {/each}
          </footer>
        </article>
      {/key}
    {:else if !anyRoutine}
      <EmptyState lead="A brief is your day on one page, ready before it starts.">
        {#snippet note()}
          Each morning Jatayu writes what matters from your calendar, tasks, mail, goals and the
          weather. Your AI provider reads them to write it, unless the model runs on your computer.
        {/snippet}
        {#snippet action()}
          <button class="btn btn-primary" disabled={making} onclick={() => makeNow('morning')}>
            {#if making}
              <span class="spinner on-accent" aria-hidden="true"></span> Writing your brief…
            {:else}
              Make my first brief
            {/if}
          </button>
          <button class="btn" onclick={openSettings}>Set up briefs</button>
        {/snippet}
      </EmptyState>
    {:else}
      {@const when = arrives(kind)}
      {@const routine = briefs.routineOf(kind)}
      <EmptyState
        lead={making
          ? `Writing your first ${KIND_INFO[kind].name.toLowerCase()}…`
          : when
            ? `Your first ${KIND_INFO[kind].name.toLowerCase()} arrives ${when}.`
            : routine && !routine.enabled
              ? `The ${KIND_INFO[kind].name.toLowerCase()} is turned off.`
              : `There is no ${KIND_INFO[kind].name.toLowerCase()} yet.`}
      >
        {#snippet note()}
          {#if making}
            It appears here in a minute or two.
          {:else}
            {KIND_INFO[kind].blurb}
          {/if}
        {/snippet}
        {#snippet action()}
          <button class="btn btn-primary" disabled={making} onclick={() => makeNow(kind)}>
            {#if making}
              <span class="spinner on-accent" aria-hidden="true"></span> Writing…
            {:else}
              Make one now
            {/if}
          </button>
          <button class="btn" onclick={openSettings}>Brief settings</button>
        {/snippet}
      </EmptyState>
    {/if}
  </div>
</div>

<style>
  .briefs {
    display: flex;
    flex-direction: column;
    min-width: 0;
    --tint: var(--app-overview);
    /* The reading column, and the wider one the pictures take. */
    --text-w: 660px;
    --wide-w: 880px;
  }

  /* The ring is the global `.spinner`; this only colours it for a button
     on the accent. */
  .spinner.on-accent {
    color: var(--fg-on-accent);
    opacity: 1;
  }

  /* ── The panel controls ───────────────────────────────────────────── */

  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    margin-bottom: var(--sp-6);
  }
  .kinds {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
  }
  .kind {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    height: var(--ctl-sm);
    padding: 0 var(--sp-3);
    border-radius: var(--radius-pill);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .kind:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .kind.on {
    background: var(--bg-active);
    color: var(--fg);
  }
  .step,
  .tools {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .tools {
    margin-left: auto;
    flex-wrap: wrap;
  }
  .when {
    min-width: 5.5rem;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    text-align: center;
  }
  /* The one chevron, turned round to point back. */
  .step :global(.icon-button.back) {
    rotate: 180deg;
  }
  /* ── The page ─────────────────────────────────────────────────────── */

  .body {
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 0;
  }

  .text {
    width: 100%;
    max-width: var(--text-w);
    margin-inline: auto;
  }
  .wide {
    width: 100%;
    max-width: var(--wide-w);
    margin-inline: auto;
  }

  .listen-note {
    margin-bottom: var(--sp-4);
  }

  .oops,
  .writing {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin: 0 auto var(--sp-5);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .oops {
    width: 100%;
    max-width: var(--text-w);
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    background: color-mix(in oklab, var(--danger) 8%, transparent);
  }
  .oops-icon {
    display: flex;
    flex: none;
    color: var(--danger);
  }
  .page {
    display: flex;
    flex-direction: column;
    animation: arrive var(--med) var(--ease);
  }
  @keyframes arrive {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
  }

  /* Bottom line first: a small kicker, the greeting, and the headline as
     the largest thing on the page. */
  .hero {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin-bottom: var(--sp-8);
    padding-bottom: var(--sp-6);
    border-bottom: 1px solid color-mix(in oklab, var(--border) 75%, transparent);
  }
  .kicker {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .greet {
    margin: var(--sp-1) 0 0;
    color: var(--fg-muted);
    font-family: var(--font-read);
    font-size: var(--text-lg);
    line-height: var(--leading-snug);
  }
  .headline {
    margin: 0;
    color: var(--fg);
    font-family: var(--font-read);
    font-size: clamp(var(--text-xl), 2.8vw + var(--text-xs), var(--text-2xl));
    font-weight: 400;
    letter-spacing: -0.018em;
    line-height: 1.22;
    text-wrap: balance;
  }
  /* What the headline marks as the one thing that matters. */
  .headline :global(strong) {
    font-weight: 600;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    margin: var(--sp-1) 0 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .sep-dot {
    color: var(--fg-faint);
  }

  /* A figure, a count or a forecast is kept behind a quiet fold: the brief is
     read first as prose, and the picture is there when somebody wants it. */
  .fold {
    margin: 0 auto var(--sp-4);
  }
  /* Words, on the reading column's left edge however wide the fold is. */
  .fold > summary {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    width: fit-content;
    margin-left: max(0px, calc((100% - var(--text-w)) / 2));
    padding: var(--sp-1) 0;
    color: var(--fg-subtle);
    font-family: var(--font-ui);
    font-size: var(--text-sm);
    font-weight: 500;
    line-height: 1.4;
    cursor: pointer;
    list-style: none;
  }
  /* The part spaces its own folds: no margin under one, and one after a
     closed one sits close, as two lines of a list. */
  .part > .fold.figure-fold {
    margin-bottom: 0;
  }
  .part > .figure-fold:not([open]) + .figure-fold {
    margin-top: calc(var(--sp-1) - var(--sp-4));
  }
  .fold > summary::-webkit-details-marker {
    display: none;
  }
  .fold > summary::before {
    content: '+';
  }
  .fold[open] > summary::before {
    content: '−';
  }
  .fold > summary:hover {
    color: var(--fg);
  }
  .fold[open] > summary {
    margin-bottom: var(--sp-3);
    color: var(--fg-muted);
  }

  /* Where the podcast has no audio, what it says instead of the figures a
     brief has. */
  .listen {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-3);
    margin-bottom: var(--sp-8);
  }
  .recording {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  /* Who says a line, when more than one voice does. */
  .speaker {
    margin-right: 0.4em;
    color: var(--fg-muted);
    font-family: var(--font-ui);
    font-size: 0.82em;
    font-weight: 600;
  }

  /* ── Sections ─────────────────────────────────────────────────────── */

  .part {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
  }
  .part + .part {
    position: relative;
    margin-top: var(--sp-8);
    padding-top: var(--sp-8);
  }
  /* The rule is as wide as the words, as the one under the headline is, and
     not as wide as a fold's picture. */
  .part + .part::before {
    content: '';
    position: absolute;
    top: 0;
    left: max(0px, calc((100% - var(--text-w)) / 2));
    width: min(100%, var(--text-w));
    border-top: 1px solid color-mix(in oklab, var(--border) 70%, transparent);
  }
  .part.intro + .part {
    margin-top: var(--sp-6);
    padding-top: 0;
  }
  .part.intro + .part::before {
    content: none;
  }

  /* In the reading column, as the words under it are (`.text`): only the
     block margins are its own, or it would sit at the page's left edge while
     the column is centred on a wide window. */
  .part-title {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    margin-block: 0;
    color: var(--fg);
    font-family: var(--font-ui);
    font-size: var(--text-md);
    font-weight: 600;
    letter-spacing: -0.01em;
    line-height: var(--leading-tight);
  }
  /* The section's mark, in the colour of the app its facts are from, the
     way a card on the Overview wears its own. */
  .mark {
    display: grid;
    flex: none;
    place-items: center;
    color: var(--tint);
  }

  .figure {
    min-width: 0;
  }

  /* The model's words: the reading face at the size the journal uses, with
     room between the lines. */
  .prose {
    color: var(--fg);
    font-family: var(--font-read);
    font-size: var(--text-prose);
    letter-spacing: 0.002em;
    line-height: 1.72;
    overflow-wrap: break-word;
  }
  .prose :global(> *) {
    margin: 0;
  }
  .prose :global(> * + *) {
    margin-top: 0.9em;
  }
  .prose :global(strong) {
    font-weight: 600;
  }
  .prose :global(ul),
  .prose :global(ol) {
    padding-left: 1.3em;
  }
  .prose :global(li + li) {
    margin-top: 0.4em;
  }
  .prose :global(li::marker) {
    color: var(--fg-faint);
  }
  .prose :global(a) {
    color: var(--accent);
    text-decoration: underline;
    text-decoration-thickness: 1px;
    text-underline-offset: 2px;
  }
  /* A journal page the brief names: a chip that opens it. */
  .briefs :global(.entry-chip) {
    max-width: 100%;
    padding: 0 var(--sp-2);
    border: 0;
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    color: var(--accent);
    font: inherit;
    font-size: 0.92em;
    overflow-wrap: anywhere;
    cursor: pointer;
  }

  .prose :global(blockquote) {
    margin-left: 0;
    padding-left: var(--sp-4);
    border-left: 2px solid var(--border-strong);
    color: var(--fg-muted);
  }
  .prose :global(h3),
  .prose :global(h4) {
    font-family: var(--font-ui);
    font-size: var(--text-base);
    font-weight: 600;
  }
  .prose :global(code) {
    padding: 1px 4px;
    border-radius: 4px;
    background: var(--bg-sunken);
    font-family: var(--font-mono);
    font-size: 0.88em;
  }
  .prose :global(hr) {
    border: none;
    border-top: 1px solid var(--border);
  }
  /* A paragraph with no heading before it, ahead of the sections: set a
     touch larger, as a standfirst. */
  .part.intro .prose {
    font-size: var(--text-lg);
    color: var(--fg-muted);
  }

  /* ── A line's controls ────────────────────────────────────────────
     The list reads as prose; what can be done with a line sits quietly at its
     end. */
  .entry-line {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
  }
  .said {
    flex: 1;
    min-width: 0;
  }
  .said :global(p) {
    margin: 0;
  }
  .said.done,
  .done .name {
    color: var(--fg-subtle);
  }
  .acts {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--sp-1);
    font-family: var(--font-ui);
    line-height: 1.4;
  }
  .tap {
    color: var(--fg-muted);
  }
  /* The list is what the first part is, so it reads at full strength; the
     sentence that closes it stays quiet. */
  .part.intro .entries {
    color: var(--fg);
    font-size: var(--text-prose);
  }
  .part.intro :global(.entries ~ *) {
    font-size: var(--text-prose);
  }
  .after-part {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2) var(--sp-4);
    margin-block: 0;
    padding: 0;
    list-style: none;
    font-size: var(--text-sm);
  }
  .after-part li {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
    max-width: 100%;
  }
  .after-part .name {
    overflow: hidden;
    max-width: 16rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .quiet-note {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    margin: calc(-1 * var(--sp-4)) auto var(--sp-5);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }

  /* ── Footer ───────────────────────────────────────────────────────── */

  .foot {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin-top: var(--sp-12);
    padding-top: var(--sp-4);
    border-top: 1px solid var(--border);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .made,
  .note {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    margin: 0;
  }
  .note {
    flex-wrap: nowrap;
    align-items: flex-start;
    line-height: var(--leading-snug);
  }
  .note-icon {
    display: flex;
    flex: none;
    margin-top: 2px;
    color: var(--fg-faint);
  }
  .note.failed .note-icon {
    color: var(--warning);
  }
  .note.failed {
    color: var(--fg-muted);
  }
  .link {
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .link:hover {
    text-decoration: underline;
  }

  /* ── A phone ──────────────────────────────────────────────────────
     The page has the screen's width less a narrow margin instead of the
     margins of a reading column, and what a finger presses is 40 px tall at
     least. */
  :global([data-phone]) .body {
    padding: 0;
  }
  :global([data-phone]) .acts .btn,
  :global([data-phone]) .quiet-note .btn {
    min-height: 44px;
  }
  :global([data-phone]) .acts :global(.icon-button),
  :global([data-phone]) .tools :global(.icon-button) {
    width: 44px;
    height: 44px;
  }
  /* A tap's words go under the line, which keeps the screen's width. */
  :global([data-phone]) .entry-line.tappable {
    flex-direction: column;
    gap: 0;
  }
  :global([data-phone]) .fold > summary {
    min-height: 40px;
  }
  /* One row: the kinds, which scroll if there are many, then Listen and ⋯. */
  :global([data-phone]) .controls {
    flex-wrap: nowrap;
    margin-bottom: var(--sp-4);
  }
  :global([data-phone]) .kinds {
    flex: 1;
    flex-wrap: nowrap;
    min-width: 0;
    overflow-x: auto;
  }
  :global([data-phone]) .kind {
    flex: none;
    height: 44px;
    padding: 0 var(--sp-3);
  }
  :global([data-phone]) .tools {
    flex: none;
  }
  .dated {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  :global([data-phone]) .step .btn {
    min-height: 44px;
  }
  :global([data-phone]) .fold {
    margin-bottom: var(--sp-6);
  }
  :global([data-phone]) .part + .part {
    margin-top: var(--sp-8);
  }
  :global([data-phone]) .foot {
    margin-top: var(--sp-8);
  }
  :global([data-phone]) .foot .link {
    display: inline-flex;
    align-items: center;
    min-height: 40px;
  }

  @media (prefers-reduced-motion: reduce) {
    .page {
      animation: none;
    }
  }
</style>
