<script lang="ts">
  // "What am I doing right now."
  //
  // One line while something runs -- under the calendar's title, or in its
  // right-hand pane -- and, at the head of the list of what is not scheduled,
  // the way to start: the answer to the question the whole planned/actual
  // split exists for. Pressing
  // start writes an *actual* time block that begins now; pressing stop puts
  // an end on it. Two writes for a two-hour session, because between them
  // the length is drawn from the wall clock rather than from storage.
  //
  // What it offers to track, in order of how likely it is to be right:
  //
  //   1. whatever is running
  //   2. the thing you planned to be doing at this minute
  //   3. the meeting that is on right now
  //   4. anything at all, as a note to yourself

  import { calendar } from '../../lib/calendar/calendar.svelte'
  import { formatMinutes, timeOfDay } from '../../lib/format'
  import { minutesOfDay, todayIso } from '../../lib/time'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import type { BlockSubject } from '../../lib/types'

  let {
    place = 'list',
  }: {
    /** Where it stands. Only the list offers to start one. */
    place?: 'list' | 'title' | 'foot'
  } = $props()

  let note = $state('')

  /** The block or event covering this minute, if there is one. */
  const current = $derived.by(() => {
    const now = minutesOfDay(new Date(calendar.now))
    const iso = todayIso()
    return (
      calendar
        .slotsOn(iso, true)
        .filter((s) => !s.live && s.start <= now && s.end > now)
        // A block you made beats a meeting somebody else booked: if both are
        // on, the one you chose is the better guess at what you are doing.
        .sort((a, b) => (a.kind === 'block' ? -1 : 0) - (b.kind === 'block' ? -1 : 0))[0] ?? null
    )
  })

  const running = $derived(calendar.timer)

  async function startCurrent() {
    if (!current) return
    const subject: BlockSubject = current.block?.subject ?? { type: 'adhoc' }
    await calendar.startTimer(
      $state.snapshot(subject),
      current.block?.subject.type === 'adhoc' || !current.block ? current.title : '',
    )
  }

  async function startNote() {
    const title = note.trim()
    if (!title) return
    note = ''
    await calendar.startTimer({ type: 'adhoc' }, title)
  }

  /** Elapsed time, as a clock rather than a phrase: it is changing. */
  const elapsed = $derived.by(() => {
    const timer = running
    if (!timer) return '0:00'
    const secs = Math.max(0, Math.floor((calendar.now - Date.parse(timer.since)) / 1000))
    const h = Math.floor(secs / 3600)
    const m = Math.floor((secs % 3600) / 60)
    const s = secs % 60
    return h > 0
      ? `${h}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`
      : `${m}:${String(s).padStart(2, '0')}`
  })

  /** When it started, so "since 14:05" can be shown. */
  const startedAt = $derived.by(() => {
    const timer = running
    if (!timer) return ''
    return timeOfDay(new Date(timer.since))
  })

  const loggedToday = $derived(calendar.spentOn(todayIso()))
</script>

{#if running || place === 'list'}
  <section class="track {place}">
    {#if running}
      <p
        class="live"
        style="--c: {calendar.colorOfSubject(running.subject)}"
        title="Since {startedAt}"
      >
        <span class="pulse" aria-hidden="true"></span>
        <span class="title">{running.title || calendar.titleOfSubject(running.subject)}</span>
        <span aria-hidden="true">·</span>
        <span class="elapsed">{elapsed}</span>
        <span aria-hidden="true">·</span>
        <button
          class="btn btn-sm stop"
          aria-label="Stop tracking"
          onclick={() => calendar.stopTimer()}>Stop</button
        >
      </p>
    {:else}
      <div class="idle">
        {#if current}
          <button class="start" style="--c: {current.color}" onclick={startCurrent}>
            <Icon name="play" size={14} />
            <span class="startlabel">
              <span class="title">{current.title}</span>
              <span class="hint">Happening now. Track it.</span>
            </span>
          </button>
        {/if}
        <div class="noterow">
          <input
            class="notefield"
            placeholder="Or type what you’re doing"
            bind:value={note}
            onkeydown={(e) => {
              if (e.key === 'Enter') void startNote()
            }}
          />
          <IconButton
            icon="play"
            label="Start tracking"
            size="small"
            disabled={!note.trim()}
            onclick={startNote}
          />
        </div>
      </div>
    {/if}

    {#if place === 'list' && loggedToday > 0}
      <p class="tally">{formatMinutes(loggedToday)} logged today</p>
    {/if}
  </section>
{/if}

<style>
  .track {
    flex: none;
    min-width: 0;
  }
  /* In the title's second line, and as tall as its words. */
  .track.title .stop {
    height: 18px;
    min-height: 0;
    padding: 0 var(--sp-1);
  }
  .track.foot {
    padding: var(--sp-2) var(--sp-4);
    border-top: 1px solid var(--border);
  }

  /* ── Running ────────────────────────────────────────────────────────── */

  .live {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
    margin: 0;
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .pulse {
    position: relative;
    width: 8px;
    height: 8px;
    flex: none;
    border-radius: 50%;
    background: var(--c);
  }
  /* The ring that beats out from the dot, a few times as the strip appears
     and then still: the clock beside it says it is running. Scaled and faded
     rather than a growing shadow, which the compositor can run without
     repainting the window each frame -- and not forever, because a timer
     can run all day with the calendar open. */
  .pulse::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: 50%;
    background: color-mix(in oklab, var(--c) 55%, transparent);
    opacity: 0;
    animation: beat 2s var(--ease) 3;
  }
  @keyframes beat {
    0%,
    100% {
      transform: scale(1);
      opacity: 1;
    }
    60% {
      transform: scale(2.5);
      opacity: 0;
    }
  }

  .title {
    min-width: 0;
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--fg);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* Tabular, so the line does not jitter as the seconds tick over. */
  .elapsed {
    flex: none;
    font-variant-numeric: tabular-nums;
  }
  .stop {
    flex: none;
    color: var(--fg);
    font-weight: 500;
  }

  /* ── Idle ───────────────────────────────────────────────────────────── */

  .idle {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }

  /* An offer, so a quiet fill: the glyph says what pressing it does. */
  .start {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    width: 100%;
    padding: 6px var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-sunken);
    text-align: left;
    min-width: 0;
  }
  .start :global(svg) {
    flex: none;
    color: var(--fg-muted);
  }
  .start:hover {
    background: var(--bg-active);
  }
  .startlabel {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .hint {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }

  /* The play button sits inside the field's right edge. */
  .noterow {
    position: relative;
    display: flex;
    align-items: center;
  }
  .noterow :global(.icon-button) {
    position: absolute;
    right: 2px;
  }
  .notefield {
    flex: 1;
    min-width: 0;
    height: var(--ctl);
    padding: 0 36px 0 var(--sp-2);
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: var(--bg-sunken);
    font-size: var(--text-sm);
    user-select: text;
  }
  .notefield::placeholder {
    color: var(--fg-faint);
  }
  .notefield:focus {
    outline: none;
    border-color: var(--accent);
    background: var(--bg-raised);
  }

  .tally {
    margin-top: var(--sp-2);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* The line while one runs, and the page of what is not scheduled's first
     lines: buttons a finger can hit, a field it can type in. */
  :global([data-phone]) .track {
    padding: var(--sp-1) var(--sp-3);
  }
  :global([data-phone]) .track.list {
    padding-inline: 0;
  }
  :global([data-phone]) .track :global(.icon-button) {
    width: 44px;
    height: 44px;
  }
  :global([data-phone]) .live,
  :global([data-phone]) .title {
    font-size: var(--text-base);
  }
  :global([data-phone]) .stop {
    min-height: 44px;
  }
  :global([data-phone]) .notefield {
    height: 44px;
    padding-right: 48px;
    font-size: var(--text-md);
  }
  :global([data-phone]) .hint,
  :global([data-phone]) .tally {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .start {
    min-height: 52px;
  }
</style>
