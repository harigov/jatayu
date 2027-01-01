<script lang="ts">
  // The conversation itself: what was said, what ran while it was said, and
  // the box to say the next thing in.
  //
  // Drawn in two places. The Assistant app gives it the whole window, because
  // that is where somebody sits down to talk; the rail gives it a column
  // beside whichever app is open, because that is where somebody asks about
  // what they are looking at. It is the same thread in both -- see
  // `agent.svelte.ts` -- so it is the same component, and the two differ
  // only in how much room they have and what they say when empty.
  //
  // The part that matters most here is what a turn shows *while it runs*. A
  // reply that searches twice, reads a page and checks a forecast takes the
  // better part of a minute, and the panel used to show three dots until the
  // first tool card appeared and then nothing at all -- so a turn that was
  // working and a turn that had wedged looked the same. Now a running turn
  // always ends in one line saying what it is doing and for how long, with a
  // Stop beside the composer; its plan, when it made one, ticks itself off
  // as it goes; and once it is over, a long list of steps folds away under
  // one line so the answer is what is left to read.

  import { onDestroy, tick, untrack } from 'svelte'
  import { dayBreaks, madePictures } from '../../lib/assistant/agent'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { lookOf } from '../../lib/assistant/companion'
  import { lookupFiles } from '../../lib/files/file-lookup'
  import { jobs } from '../../lib/assistant/jobs.svelte'
  import { askExamples } from '../../lib/ui/suggestions'
  import { PLAN_MESSAGES } from '../../lib/goals/plans'
  import { panels } from '../../lib/ui/panels.svelte'
  import type { ReaderPlaceRequest } from '../../lib/reader/reader.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { openFileLink } from '../../lib/files/open-file-link'
  import { dateFormat, daysBetween } from '../../lib/format'
  import { app } from '../../lib/state.svelte'
  import type { ConversationId, FileEntry, FileId, Job } from '../../lib/types'
  import { voice } from '../../lib/voice/voice.svelte'
  import ChatComposer from './ChatComposer.svelte'
  import AssistantCompanion from './AssistantCompanion.svelte'
  import ChatTurn from './ChatTurn.svelte'
  import FileViewer from '../files/FileViewer.svelte'
  import Icon from '../ui/Icon.svelte'

  let {
    variant,
  }: {
    /** `page` is the Assistant app; `rail` is the column beside any other. */
    variant: 'page' | 'rail'
  } = $props()

  /** The box below, which does the sending. */
  // Typed by what is called on it: `ReturnType<typeof Component>` reads as
  // `any` to the linter.
  let composer = $state<{ send: (text: string) => Promise<void> }>()
  const send = (text: string) => composer?.send(text)
  let scroller = $state<HTMLDivElement | null>(null)

  /** Which turn's copy button has just been pressed, for the tick. */
  let copied = $state<string | null>(null)
  let copiedTimer: ReturnType<typeof setTimeout> | null = null

  /**
   * Put a reply on the clipboard as the Markdown it arrived as.
   *
   * Deliberately the source rather than the rendered text: what comes back
   * is usually going somewhere that understands Markdown -- a note, an
   * issue, the entry you were writing -- and flattening the list you are
   * copying is not a kindness. Selecting by hand still gets the plain text,
   * which is the other half of why the log is selectable at all.
   */
  async function copy(id: string, text: string) {
    try {
      await navigator.clipboard.writeText(text)
      copied = id
      if (copiedTimer) clearTimeout(copiedTimer)
      copiedTimer = setTimeout(() => {
        copiedTimer = null
        copied = null
      }, 1600)
    } catch {
      /* a clipboard the webview refuses is not worth a dialog */
    }
  }
  onDestroy(() => {
    if (copiedTimer) clearTimeout(copiedTimer)
  })

  // ── The clock a running turn is on ──────────────────────────────────
  //
  // Ticks once a second while something is running and not at all
  // otherwise. The seconds are not decoration: "Searching the web · 4s" and
  // "Searching the web · 48s" are different situations, and the second is
  // the one where somebody reaches for Stop.

  let now = $state(Date.now())
  $effect(() => {
    if (!agent.busy) return
    now = Date.now()
    const timer = setInterval(() => (now = Date.now()), 1000)
    return () => clearInterval(timer)
  })

  // ── How much of the thread is drawn ────────────────────────────────
  //
  // The thread is one long conversation until somebody presses New, so it can
  // run to hundreds of turns, and drawing every one of them -- each reply's
  // Markdown, its cards, its pictures -- whenever the rail opened held the
  // window up for a visible moment. The newest turns are drawn, and "Show
  // earlier" brings back more at a time.
  //
  // Where the drawn part begins is fixed when a thread is first shown, not
  // counted back from the end, so a new exchange adds to the foot without
  // taking turns away from the top under somebody reading up there.

  const PAGE = 40
  let drawnFrom = $state<{ id: ConversationId | null; start: number } | null>(null)
  $effect(() => {
    const id = agent.conversationId
    untrack(() => {
      if (drawnFrom?.id !== id) {
        drawnFrom = { id, start: Math.max(0, agent.turns.length - PAGE) }
      }
    })
  })
  /** The first turn drawn: back to a question where one is near, so the
   *  first thing on screen is not an answer to something out of sight. */
  const first = $derived.by(() => {
    const turns = agent.turns
    const start =
      drawnFrom?.id === agent.conversationId ? drawnFrom.start : Math.max(0, turns.length - PAGE)
    let at = Math.min(start, turns.length)
    for (let back = 0; at > 0 && back < 4 && turns[at]?.role !== 'user'; back++) at--
    return at
  })
  const visible = $derived(first === 0 ? agent.turns : agent.turns.slice(first))

  // What Jatayu wrote in its own chat is seen once it is drawn here.
  $effect(() => {
    void agent.own?.updatedAt
    void agent.conversationId
    untrack(() => agent.sawOwn())
  })

  /** Where a day is named: a chat can run over weeks, and "tomorrow" said in
   *  one of them means nothing without the day it was said. */
  const breaks = $derived(dayBreaks(visible))

  function dayName(at: Date): string {
    const today = new Date()
    const ago = daysBetween(at, today)
    if (ago === 0) return 'Today'
    if (ago === 1) return 'Yesterday'
    return dateFormat({
      weekday: 'long',
      day: 'numeric',
      month: 'long',
      year: at.getFullYear() === today.getFullYear() ? undefined : 'numeric',
    }).format(at)
  }

  /** Draw more of the thread above, keeping what is on screen where it is. */
  async function showEarlier() {
    const from = scroller ? scroller.scrollHeight - scroller.scrollTop : null
    drawnFrom = { id: agent.conversationId, start: Math.max(0, first - PAGE) }
    await tick()
    if (scroller && from !== null) scroller.scrollTop = scroller.scrollHeight - from
  }

  /** Turns somebody has unfolded, by id. */
  let unfolded = $state<Record<string, boolean>>({})
  // ── Work it went away to do ─────────────────────────────────────────
  //
  // A `start_research` call returns at once, with the work still to be done,
  // so its plain card -- "Started research" -- is true for a moment and then
  // says nothing about the thing the person is waiting on. Once the job is
  // known the card is replaced by the job itself, which moves as it works and
  // can be cancelled. Until it is known the plain card stands, so a thread
  // never has a call with nothing drawn for it. `start_watch` and
  // `start_project` are the same: a watch's card says when it next looks.
  //
  // The call and the job are tied by the id the call's result names, when it
  // names one, and otherwise by the words: the job is the newest one this
  // conversation asked with those words. Asking the same thing twice is two
  // calls and two jobs, so each call takes the newest job not already taken,
  // newest call first.

  /** The calls that start a job: the kind each makes, and the argument that says what it is for. */
  const STARTERS: Record<string, { type: Job['kind']['type']; field: string }> = {
    start_research: { type: 'research', field: 'question' },
    start_watch: { type: 'watch', field: 'what' },
    start_project: { type: 'project', field: 'goal' },
  }

  const startsJob = (name: string) => Object.hasOwn(STARTERS, name)

  /** The words a job-starting call was made with. */
  function wordsOf(name: string, args: unknown): string {
    if (typeof args !== 'object' || args === null) return ''
    const words = (args as Record<string, unknown>)[STARTERS[name]?.field ?? '']
    return typeof words === 'string' ? words.trim() : ''
  }

  /** Whether a job is of the kind this call starts, and about exactly these words. */
  function asks(job: Job, name: string, words: string): boolean {
    const kind = job.kind
    if (kind.type !== STARTERS[name]?.type) return false
    switch (kind.type) {
      case 'research':
        return kind.question.trim() === words
      case 'watch':
        return kind.what.trim() === words
      case 'project':
        return kind.goal.trim() === words
      default:
        return false
    }
  }

  /** Each finished job-starting call on screen, by call id, with its job. */
  const startedJobs = $derived.by(() => {
    const found = new Map<string, Job>()
    const conversation = agent.conversationId
    if (!conversation) return found
    const mine = jobs.forConversation(conversation)
    if (mine.length === 0) return found
    const calls = agent.turns
      .flatMap((t) => t.cards)
      .filter((c) => startsJob(c.name) && c.state === 'done')
      .reverse()
    const taken = new Set<string>()
    for (const card of calls) {
      const job = mine.find((j) => !taken.has(j.id) && card.summary.includes(j.id))
      if (job) {
        taken.add(job.id)
        found.set(card.callId, job)
      }
    }
    for (const card of calls) {
      if (found.has(card.callId)) continue
      const words = wordsOf(card.name, card.arguments)
      const job = mine.find((j) => !taken.has(j.id) && asks(j, card.name, words))
      if (job) {
        taken.add(job.id)
        found.set(card.callId, job)
      }
    }
    return found
  })

  const hasResearch = $derived(agent.turns.some((t) => t.cards.some((c) => startsJob(c.name))))
  const researchDone = $derived(
    agent.turns.reduce(
      (n, t) => n + t.cards.filter((c) => startsJob(c.name) && c.state === 'done').length,
      0,
    ),
  )

  // The store is loaded when a thread shows one of these and not before, so a
  // vault that never asks for research never pays for the query. Untracked
  // because the store reads its own state while it loads, and an effect that
  // depended on that would load again whenever the load finished.
  $effect(() => {
    void agent.conversationId
    if (hasResearch) untrack(() => void jobs.start())
  })
  // A call that has just returned may have beaten its job to the store: the
  // list was asked for while the call was still running.
  $effect(() => {
    if (researchDone > 0) untrack(() => void jobs.refresh())
  })

  // ── When a job comes back here ──────────────────────────────────────
  //
  // A finished job writes a line into the conversation that asked, and the
  // assistant answers in it, with nobody pressing anything. Neither arrives as
  // a stream this thread is listening to, so the thread is read again when a
  // job asked from here changes state -- once when it finishes, once when the
  // answer has been given -- and not while a reply is being written into it,
  // which a reload would cut off. A change that arrives mid-reply waits for
  // the reply to end.

  let knownJobs = new Map<string, string>()
  let knownFor: string | null = null
  let stale = false
  $effect(() => {
    const id = agent.conversationId
    const next = new Map<string, string>(
      (id ? jobs.forConversation(id) : []).map((j) => [j.id, `${j.status}:${j.answered}`]),
    )
    const busy = agent.busy
    untrack(() => {
      // Jobs first seen, and any seen on opening a different thread, are not
      // news: they were already there when this thread was drawn.
      if (id === knownFor) {
        for (const [jobId, state] of next) {
          const before = knownJobs.get(jobId)
          if (before !== undefined && before !== state) stale = true
        }
      }
      knownFor = id
      knownJobs = next
      if (stale && id && !busy) {
        stale = false
        void agent.openThread(id)
      }
    })
  })

  // ── Following the reply as it streams ──────────────────────────────
  //
  // Only from the bottom: a person who has scrolled up to read something is
  // reading it, and yanking them back down every few tokens is the single
  // most irritating thing a chat panel can do.

  //
  // A phone is stricter: any drag upward stops the following, however short,
  // and nothing moves while a finger is on the log. A button goes back down.

  let pinned = $state(true)
  /** There is more under what is on screen than a line or two. */
  let below = $state(false)
  /** A finger is on the log. */
  let held = false
  let lastTop = 0
  let column = $state<HTMLDivElement | null>(null)

  function onScroll() {
    if (!scroller) return
    const top = scroller.scrollTop
    const left = scroller.scrollHeight - top - scroller.clientHeight
    // Under 8px is the foot itself: a bounce, or the log getting shorter.
    pinned = phone.on ? left < 8 || (top >= lastTop && left < 60) : left < 60
    lastTop = top
    below = left >= 60
  }

  function follow() {
    if (pinned && !held && scroller) scroller.scrollTop = scroller.scrollHeight
  }

  function toLatest() {
    pinned = true
    below = false
    follow()
  }

  /** How far a finger drags down the log before the keyboard is put away. */
  const KEYBOARD_AWAY = 40

  // Listened for on what was touched: a block of a streaming reply can be
  // replaced under the finger, and its end would then never reach the log.
  function touchDown(e: TouchEvent) {
    const target = e.target
    const from = e.touches[0]?.clientY
    if (!phone.on || !target || from === undefined) return
    held = true
    const move = (m: Event) => {
      const y = (m as TouchEvent).touches[0]?.clientY ?? from
      const box = document.activeElement
      if (y - from > KEYBOARD_AWAY && box instanceof HTMLTextAreaElement) {
        if (scroller?.parentElement?.contains(box)) box.blur()
      }
    }
    const up = () => {
      held = false
      target.removeEventListener('touchmove', move)
      target.removeEventListener('touchend', up)
      target.removeEventListener('touchcancel', up)
      follow()
    }
    target.addEventListener('touchmove', move, { passive: true })
    target.addEventListener('touchend', up)
    target.addEventListener('touchcancel', up)
  }

  /** Something unfolded on a phone is there to be read, not scrolled past. */
  function onUnfold(e: MouseEvent) {
    if (phone.on && e.target instanceof Element && e.target.closest('summary, .worked')) {
      pinned = false
    }
  }

  // The keyboard shortens the log, and a picture loading lengthens what is in
  // it; neither is a new word, so the effect below does not hear of them.
  $effect(() => {
    if (!phone.on || !scroller || !column) return
    const box = scroller
    const watch = new ResizeObserver(() => {
      // The greeting of an empty chat is read from its top.
      if (agent.turns.length > 0) follow()
      below = box.scrollHeight - box.scrollTop - box.clientHeight >= 60
    })
    watch.observe(box)
    watch.observe(column)
    return () => watch.disconnect()
  })

  $effect(() => {
    // Touch what should retrigger this: the turns, the text growing, a card
    // arriving, the status line appearing. The text grows once a frame at
    // most (see `DeltaBatch`), so this lays the log out no more often than it
    // is painted. Only what is drawn can move the foot of the log.
    visible.map((t) => t.text.length + t.cards.length + t.thinking.length)
    void agent.busy
    if (pinned && !held && scroller) scroller.scrollTop = scroller.scrollHeight
  })

  // Opening a different thread starts at its foot, wherever the last one
  // was scrolled to.
  $effect(() => {
    void agent.conversationId
    pinned = true
  })

  // ── Files in the thread ─────────────────────────────────────────────
  //
  // A message carries the ids of the files it was handed, and the assistant
  // names the ones it found or saved as `[name](files:<id>)`. Neither is a
  // file as such, so each is looked up in the catalog (once; see
  // `file-lookup.ts`) before it can be drawn, and pressing one opens it in
  // the viewer over the thread. A file the catalog does not know -- trashed
  // for good, or this vault has no catalog -- is `null`, and is said so.

  /** The files turns carry, by id; `undefined` until asked for. */
  let entries = $state<Record<FileId, FileEntry | null | undefined>>({})
  const carried = $derived(visible.flatMap((t) => [...t.files, ...madePictures(t)]))
  $effect(() => {
    const missing = carried.filter((id) => untrack(() => entries[id]) === undefined)
    if (missing.length === 0) return
    void lookupFiles(missing)
      .then((found) => {
        for (const id of missing) entries[id] = found.find((f) => f.id === id) ?? null
      })
      .catch(() => {
        for (const id of missing) entries[id] = null
      })
  })

  /** What the viewer is showing, and which of them. */
  let viewer = $state<{ files: FileEntry[]; index: number } | null>(null)

  /** Open one of a turn's files, with the turn's others a key away. */
  function openCarried(ids: FileId[], id: FileId) {
    const found = ids.flatMap((i) => entries[i] ?? [])
    const index = found.findIndex((f) => f.id === id)
    if (index >= 0) viewer = { files: found, index }
  }

  /** A `files:` link in a reply, which `renderMarkdown` draws as a button
   *  carrying the id -- and, when the assistant cited a place in a document,
   *  the page or the block. What it does is `openFileLink`'s; what it cannot
   *  play or read is shown in this thread's viewer. */
  function openLinked(id: FileId, place: ReaderPlaceRequest = {}, atMs: number | null = null) {
    return openFileLink(id, place, atMs, (file) => (viewer = { files: [file], index: 0 }))
  }

  /** An error whose sentence names where setup happens gets a way there. */
  const setupError = $derived(/settings|models/i.test(voice.error ?? ''))

  /** Escape ends a conversation, from wherever focus is -- the box it would
   *  have been pressed in is gone. Left alone when something nearer, a dialog
   *  or a menu, has already used it. */
  function onWindowKeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !voice.active || e.defaultPrevented) return
    e.preventDefault()
    e.stopPropagation()
    void voice.stop()
  }

  // ── When there is nothing yet ──────────────────────────────────────

  const web = $derived(agent.settings?.web === true)

  /**
   * What it can reach, from the apps this vault actually has: a sentence
   * that lists a shelf the vault does not hold promises what it cannot do.
   */
  const reach = $derived(
    [
      app.canShow('journal') && 'journal',
      app.supportsNotes && 'notes',
      app.supportsTasks && 'tasks',
      app.supportsCalendar && 'calendar',
      app.supportsLibrary && 'library',
      app.supportsMail && 'mail',
      app.supportsHealth && 'health',
      app.supportsFiles && 'files',
    ].filter((x): x is string => typeof x === 'string'),
  )
  const reachNote = $derived.by(() => {
    const list =
      reach.length > 1
        ? `${reach.slice(0, -1).join(', ')} and ${reach.at(-1)}`
        : (reach[0] ?? 'what is here')
    const asks = agent.settings?.confirmDestructive !== false ? ' It asks before deleting.' : ''
    return `${agent.displayName} can read and change your ${list}${web ? ', and search the web' : ''}.${asks}`
  })
  /** Starters for the open app, in the rail; the page has its own set. */
  const railStarts = $derived(askExamples(app.section))

  /** A bird floats over the top of the thread, and is its face: no sparkle. */
  const bird = $derived(agent.settings !== null && lookOf(agent.settings.companion) !== null)

  /**
   * Somewhere to start, on the page. Each is a thing it can actually do in
   * this vault with these settings -- a suggestion that ends in "web access
   * is off" is a demonstration of a limitation, not of the assistant.
   */
  const suggestions = $derived(
    web
      ? [
          'What’s on my plate today?',
          'What’s the weather this weekend?',
          PLAN_MESSAGES.week,
          'Find a quick recipe for dinner tonight and add what I need to my list',
        ]
      : [
          'What’s on my plate today?',
          PLAN_MESSAGES.week,
          'What have I been journaling about lately?',
          'Which goals haven’t I touched this month?',
        ],
  )

  const starts = $derived(variant === 'page' ? suggestions : railStarts)
</script>

<svelte:window onkeydown={onWindowKeydown} />

<div class="thread {variant}">
  <!-- A log, so a reply is read out when it arrives; busy while it is still
       being written, so it is heard once it is whole rather than word by word. -->
  <div
    class="log scroll"
    bind:this={scroller}
    onscroll={onScroll}
    ontouchstart={touchDown}
    onclickcapture={onUnfold}
    role="log"
    aria-live="polite"
    aria-relevant="additions"
    aria-busy={agent.busy}
    aria-label="Chat"
  >
    <div class="column" bind:this={column}>
      {#if agent.turns.length === 0}
        <div class="hello">
          {#if !bird}
            <span class="glyph"><Icon name="sparkle" size={30} weight={1.4} /></span>
          {:else if variant === 'page'}
            <!-- The rail's bird floats over its thread; the page's greets from
                 here, while there is nothing said to stand over. -->
            <AssistantCompanion width={76} height={64} />
          {/if}
          <h2>{variant === 'page' ? 'What can I do for you?' : 'Ask about anything in Jatayu'}</h2>
          <p>{reachNote}</p>
          {#if starts.length > 0}
            <div class="starts">
              {#each starts as s (s)}
                <button class="start" disabled={voice.active} onclick={() => void send(s)}
                  >{s}</button
                >
              {/each}
            </div>
          {/if}
          {#if variant === 'page' && !web}
            <p class="aside">
              Web access is off, so no searches, web pages or weather.
              <button class="link" onclick={() => panels.openSettings('web', 'access')}>
                Turn it on
              </button>
            </p>
          {/if}
        </div>
      {/if}

      {#if first > 0}
        <button class="btn btn-sm earlier" onclick={() => void showEarlier()}>Show earlier</button>
      {/if}

      {#each visible as turn (turn.id)}
        {@const day = breaks.get(turn.id)}
        {#if day}
          <div class="day" role="separator" aria-label={dayName(day)}>{dayName(day)}</div>
        {/if}
        <ChatTurn
          {turn}
          {entries}
          {startedJobs}
          {now}
          copied={copied === turn.id}
          unfolded={unfolded[turn.id]}
          oncopy={() => void copy(turn.id, turn.text)}
          onfold={() => (unfolded[turn.id] = !unfolded[turn.id])}
          onopen={openCarried}
          onlinked={openLinked}
          onsend={(text: string) => void send(text)}
        />
      {/each}
    </div>
  </div>

  {#if phone.on && !pinned && below}
    <div class="latest">
      <button class="btn btn-outline" aria-label="Scroll to the latest" onclick={toLatest}>
        <span class="down"><Icon name="chevron" size={18} weight={2} /></span>
      </button>
    </div>
  {/if}

  {#if agent.error}
    <p class="failed banner">{agent.error}</p>
  {/if}
  {#if voice.error && !voice.active}
    <p class="failed banner">
      {voice.error}
      {#if setupError}
        <button class="link" onclick={() => panels.openSettings('models')}>Open Models</button>
      {/if}
    </p>
  {/if}

  <ChatComposer
    bind:this={composer}
    {variant}
    onheld={(entry: FileEntry) => (entries[entry.id] = entry)}
  />
</div>

{#if viewer}
  <!-- Over the whole window, as the mail attachment viewer is: the files of
       one message, or the one a link named. -->
  <FileViewer
    files={viewer.files}
    index={viewer.index}
    onclose={() => (viewer = null)}
    onindex={(i: number) => viewer && (viewer.index = i)}
  />
{/if}

<style>
  .thread {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }

  .log {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    /* The window sets `user-select: none` so that dragging across a list of
       rows does not paint them blue. A conversation is the opposite case:
       it is prose, and an answer you cannot select is an answer you have to
       retype. Everything inside the log -- and the composer -- opts back in. */
    user-select: text;
    cursor: auto;
  }
  /* `--thread-top` is room for whatever floats over the top of the thread
     -- the bird and its name -- which the conversation scrolls under. */
  .column {
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
    padding: calc(var(--thread-top, 0px) + var(--sp-4)) var(--sp-4) var(--sp-6);
  }
  /* On the page, a reading column rather than the window's whole width: a
     line of prose 1400px long is a line nobody can find the start of the
     next one from. */
  .page .column {
    width: 100%;
    max-width: calc(var(--page-narrow) + var(--sp-6) * 2);
    margin: 0 auto;
    padding: var(--sp-8) var(--sp-6) var(--sp-10);
    gap: var(--sp-6);
  }

  /* ── Empty ───────────────────────────────────────────── */

  .hello {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-3);
    margin-top: var(--sp-4);
    text-align: center;
  }
  /* The assistant's own spark, where the bird would be. */
  .glyph {
    color: var(--wing-ink);
  }
  .hello h2 {
    margin: 0;
    font-size: var(--text-lg);
    font-weight: 600;
    letter-spacing: var(--track-title);
    text-wrap: balance;
  }
  .hello p {
    max-width: 46ch;
    margin: 0;
    color: var(--fg-muted);
    line-height: var(--leading-normal);
    text-wrap: balance;
  }
  .page .hello {
    margin-top: 8vh;
  }
  .starts {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--sp-2);
    width: 100%;
    margin-top: var(--sp-4);
  }
  .page .starts {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .start {
    padding: var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-hover);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
    text-align: left;
    transition:
      background var(--fast) var(--ease),
      color var(--fast) var(--ease);
  }
  .start:hover {
    background: var(--bg-active);
    color: var(--fg);
  }
  .hello .aside {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .link {
    color: var(--accent);
    font: inherit;
  }
  .link:hover {
    text-decoration: underline;
  }

  /* ── A turn ───────────────────────────────────────────────────────── */

  /* Over the oldest turn drawn, when there are older ones. */
  .earlier {
    align-self: center;
  }

  .day {
    align-self: center;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    user-select: none;
  }

  /* Takes no room of its own: the button stands over the foot of the log. */
  .latest {
    position: relative;
    height: 0;
  }
  .latest .btn {
    position: absolute;
    right: var(--sp-4);
    bottom: var(--sp-2);
    justify-content: center;
    width: 44px;
    height: 44px;
    padding: 0;
    border-radius: 50%;
    background: var(--bg-raised);
  }
  /* The icon set's one chevron points right. */
  .down {
    display: grid;
    place-items: center;
    rotate: 90deg;
  }

  .failed {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--danger);
  }
  .banner {
    padding: var(--sp-2) var(--sp-3);
    border-top: 1px solid var(--border);
  }
  .banner .link {
    color: var(--accent);
    font-size: inherit;
    font-weight: 500;
  }
  .banner .link:hover {
    text-decoration: underline;
  }

  /* ── A phone ────────────────────────────────────────────────────────
     A column the width of the screen less a margin. */
  :global([data-phone]) .page .column {
    gap: var(--sp-5);
    padding: var(--sp-4) var(--sp-4) var(--sp-6);
  }
  :global([data-phone]) .page .hello {
    margin-top: var(--sp-6);
  }
  :global([data-phone]) .thread .starts {
    grid-template-columns: minmax(0, 1fr);
  }
  :global([data-phone]) .start {
    min-height: 48px;
    font-size: var(--text-base);
  }
</style>
