<script lang="ts">
  // One field, one Enter, one reading.
  //
  // The shape the todo app's capture line already established, and for the
  // same reason: adding one thing should cost one line, and adding twelve
  // should cost twelve lines and twelve Enters. That rules out a dialog with
  // a name, a kind, a unit and a ceiling in it — which is exactly what
  // defining a tracker in a settings panel is, and exactly why a structured
  // note never gets made in the moment.
  //
  // Two things teach the grammar. The hint under the field says what is
  // possible; the preview above the button says what *this* line means, and
  // the preview is the one that works. "New tracker “swim” (in min) — 60"
  // is the only moment a wrong guess can be caught before it is made.
  //
  // The trackers already in the vault are listed below, because the
  // commonest log is of something logged before and a click beats typing.

  import { api } from '../../lib/api'
  import { slot } from '../../lib/assistant/quick.svelte'
  import {
    QUICK_TRACK_HINT,
    describeQuickTrack,
    isRecordable,
    parseQuickTrack,
  } from '../../lib/trackers/quicktrack'
  import { tracking } from '../../lib/trackers/tracking.svelte'
  import { formatValue } from '../../lib/trackers/tracker'
  import type { EntryId, JournalId, QuickReading, Tracker } from '../../lib/types'
  import Suggestions from '../ui/Suggestions.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import TrackerIcon from './TrackerIcon.svelte'

  interface Props {
    /** Where it was ticked. Both absent from the Overview and the tray. */
    journalId?: JournalId | null
    entryId?: EntryId | null
    /** The day to file it under. Defaults to whatever day the store is on. */
    date?: string
    onclose?: () => void
  }

  const { journalId = null, entryId = null, date, onclose }: Props = $props()

  let draft = $state('')
  /** A note under the field after something landed. Cleared on the next keystroke. */
  let said = $state('')

  // Queued, not guarded. A `busy` flag would silently eat the second line of
  // anybody typing faster than the disk, which is the bug `QuickAdd` was
  // written to avoid.
  let chain: Promise<unknown> = Promise.resolve()
  let field = $state<HTMLInputElement | null>(null)

  const parsed = $derived(parseQuickTrack(draft, tracking.trackers))
  const preview = $derived(describeQuickTrack(parsed))
  const ready = $derived(isRecordable(parsed))

  // ── the lines the grammar could not read ─────────────────────────────
  //
  // `quicktrack.ts` handles "swim 60min", "mood 7/10" and "floss", and for
  // those it is better than a model: instant, offline, and tested. So this
  // only ever runs on the residue -- a line the grammar found no target in --
  // and it runs *after* Enter, offering a chip rather than blocking the key.
  //
  // "three glasses of wine last night" is the case it is for.

  let readingChip = $state<QuickReading | null>(null)
  const readingSlot = slot<QuickReading | null>()

  async function askAbout(line: string) {
    await readingSlot.run(
      'tracker.parse',
      () => api.quickReadingFromLine(line),
      (found) => (readingChip = found ?? null),
    )
  }

  async function acceptReading() {
    const row = readingChip
    if (!row) return
    readingChip = null
    const tracker = await tracking.recordSuggested(row, {
      journalId: journalId ?? undefined,
      entryId: entryId ?? undefined,
      date,
    })
    if (tracker) said = `Logged ${tracker.name}.`
  }

  function submit() {
    const line = draft.trim()
    // A line the grammar cannot read is not refused any more: it is written
    // off to the quick model, which either offers a reading or does not.
    if (line && !ready) {
      draft = ''
      said = ''
      void askAbout(line)
      field?.focus()
      return
    }
    if (!line || !ready) return
    // Cleared synchronously, before any await: the field has to be empty and
    // focused by the time the next character arrives.
    draft = ''
    said = ''
    chain = chain
      .then(() => tracking.logLine(line, { journalId, entryId, date }))
      .then((done) => {
        if (!done) return
        said = done.created
          ? `Added “${done.tracker.name}” and logged it.`
          : `Logged ${done.tracker.name}.`
      })
      .catch(() => {
        /* already reported by the store's one error policy */
      })
      .finally(() => field?.focus())
  }

  /** One click for something logged before, at whatever it usually is. */
  function quick(tracker: Tracker) {
    said = ''
    chain = chain
      .then(() => tracking.log(tracker, tracker.defaultValue))
      .then(() => {
        said = `Logged ${tracker.name}.`
      })
      .catch(() => {})
      .finally(() => field?.focus())
  }

  export function focus() {
    field?.focus()
  }
</script>

<div class="log">
  <!-- The grammar could not read it, so the model was asked. Offered, never
       applied: a number recorded on a misreading is a wrong point on a chart
       that nobody goes back and checks. -->
  {#if readingChip}
    <Suggestions
      scope={readingChip.name}
      items={[{ key: 'r', label: readingChip.label || readingChip.name }]}
      label="Log:"
      onaccept={() => void acceptReading()}
      ondismiss={() => readingSlot.dismiss(() => (readingChip = null))}
    />
  {/if}

  <div class="line">
    <Icon name="plus" size={14} />
    <!-- Focused on open: this popover exists to be typed into. -->
    <!-- svelte-ignore a11y_autofocus -->
    <input
      autofocus
      bind:this={field}
      bind:value={draft}
      placeholder="swim 60min"
      aria-label="Log a habit"
      oninput={() => (said = '')}
      onkeydown={(e) => {
        if (e.key === 'Enter') {
          e.preventDefault()
          submit()
        } else if (e.key === 'Escape') {
          e.preventDefault()
          onclose?.()
        }
      }}
    />
    <IconButton size="small" icon="check" label="Log it" disabled={!ready} onclick={submit} />
  </div>

  <!-- The preview replaces the hint the moment the line means something,
       exactly as the quick-add line's parsed chips replace its hint. -->
  {#if preview}
    <p class="preview" class:new={parsed.target?.kind === 'new'} aria-live="polite">{preview}</p>
  {:else if said}
    <p class="preview said" aria-live="polite">{said}</p>
  {:else}
    <p class="hint">{QUICK_TRACK_HINT}</p>
  {/if}

  {#if tracking.loggable.length > 0}
    <div class="known">
      {#each tracking.loggable as tracker (tracker.id)}
        <button
          class="chip"
          style="--c: {tracker.color}"
          title="Log {tracker.name} at {formatValue(tracker, tracker.defaultValue)}"
          onclick={() => quick(tracker)}
        >
          <TrackerIcon name={tracker.icon} color={tracker.color} size={18} />
          <span class="cname">{tracker.name}</span>
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .log {
    display: flex;
    min-width: 280px;
    max-width: 340px;
    flex-direction: column;
    padding: var(--sp-2);
  }

  .line {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    height: var(--ctl-lg);
    padding: 0 var(--sp-1) 0 var(--sp-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-raised);
    color: var(--fg-subtle);
  }
  .line:focus-within {
    border-color: var(--accent);
  }

  .line input {
    flex: 1 1 auto;
    min-width: 0;
    border: 0;
    background: none;
    color: var(--fg);
    font: inherit;
    font-size: var(--text-sm);
  }

  .line input:focus {
    outline: none;
  }

  .hint,
  .preview {
    margin: var(--sp-2) 0 0;
    padding: 0 var(--sp-1);
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    line-height: 1.5;
  }

  .preview {
    color: var(--fg-muted);
  }

  /* A line that would make something new says so louder than one that would
     not: it is the only case worth reading twice. */
  .preview.new {
    color: var(--fg);
    font-weight: 500;
  }

  .preview.said {
    color: var(--fg-subtle);
  }

  .known {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
    margin-top: var(--sp-2);
    padding-top: var(--sp-2);
    border-top: 1px solid var(--border);
  }

  .chip {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    min-height: var(--ctl-sm);
    padding: 0 var(--sp-3) 0 var(--sp-1);
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
  }

  .chip:hover {
    background: var(--bg-active);
  }

  .cname {
    font-size: var(--text-xs);
  }

  /* A phone: the field, its tick and the known trackers a finger tall, in
     a popover never wider than the screen. */
  :global([data-phone]) .log {
    min-width: 0;
    max-width: min(340px, 100vw - var(--sp-6));
  }
  :global([data-phone]) .line {
    height: 46px;
  }
  :global([data-phone]) .line input {
    align-self: stretch;
  }
  :global([data-phone]) .chip {
    min-height: 40px;
    padding-right: var(--sp-3);
  }
  :global([data-phone]) .hint,
  :global([data-phone]) .preview,
  :global([data-phone]) .cname {
    font-size: var(--text-sm);
  }
</style>
