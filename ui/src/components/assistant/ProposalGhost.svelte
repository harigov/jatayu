<script lang="ts">
  // One proposal, drawn where its record would be.
  //
  // The one row style every app uses for work the assistant prepared and did
  // not do: a gold spark where the row's own mark would be, the reason under
  // it, and two answers on the row itself. What the record *looks like* is the
  // caller's business -- pass `children` to draw a task with the task row's
  // own formatting; leave it out and the caption is drawn. A message to be
  // sent has no tick: its row opens the draft in the composer, where its
  // recipients and words are read and it is sent. See docs/plans/dreaming.md.

  import type { Snippet } from 'svelte'
  import { slide } from 'svelte/transition'
  import { menu } from '../../lib/ui/menu.svelte'
  import { choose } from '../../lib/library/keepintouch'
  import { openRecord } from '../../lib/shell/open-record'
  import { leaving } from '../../lib/ui/leaving'
  import { declineItems, proposals, recordAs } from '../../lib/assistant/proposals.svelte'
  import type { DeclineReason, Proposal } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'

  let {
    proposal,
    compact = false,
    color = null,
    confirm = false,
    kind = '',
    onopen,
    onaccepted,
    children,
  }: {
    proposal: Proposal
    /** Buttons only, no reason line -- for a block on the time grid. */
    compact?: boolean
    /** The record's own colour, drawn faded. */
    color?: string | null
    /**
     * Accept means "that is true", not merely "put that there" -- the memory
     * list's own gesture on an inferred memory. Additive: every other caller
     * leaves this off and gets the ordinary accept. See `proposals.accept`
     * and docs/plans/dreaming.md's open question on the two gestures.
     */
    confirm?: boolean
    /** What it is, in a word before the reason, where one list holds several
     *  kinds: "Task", "Mail". */
    kind?: string
    /** Open the record in its app's own editor. Saving there is accept-with-edits. */
    onopen?: () => void
    onaccepted?: (p: Proposal) => void
    children?: Snippet
  } = $props()

  const reasons = Symbol('decline reasons')
  const choosing = $derived(menu.owner === reasons)
  const busy = $derived(proposals.isBusy(proposal.id))

  const draftId = $derived(proposal.payload.type === 'sendMail' ? proposal.payload.draftId : null)

  function openDraft(e: Event) {
    e.stopPropagation()
    if (draftId) void openRecord('mail', `draft:${draftId}`)
  }

  const open = $derived(draftId ? openDraft : onopen)

  /** What was just answered here, for how the row goes: a yes is seen as a
   *  tick first. `null` again if it could not be kept. */
  let answer = $state<'yes' | 'no' | null>(null)
  const hold = $derived(answer === 'yes' ? 320 : answer === 'no' ? 0 : null)

  async function say(yes: boolean, send: () => Promise<Proposal | null>) {
    answer = yes ? 'yes' : 'no'
    const closed = await send()
    if (!closed) answer = null
    return closed
  }

  async function accept(e: Event) {
    e.stopPropagation()
    const closed = await say(true, () => proposals.accept(proposal, null, confirm))
    if (closed) onaccepted?.(closed)
  }

  /**
   * "Which Rafa?" is answered by naming one, so a catch-up that fits several
   * people offers each of them in place of Accept.
   */
  const asked = $derived(recordAs(proposal, 'log'))
  const choices = $derived(
    asked && (asked.candidates?.length ?? 0) > 1 ? (asked.candidates ?? []) : [],
  )

  async function acceptAs(e: Event, itemId: string) {
    e.stopPropagation()
    const value = asked && choose(asked, itemId)
    if (!value) return
    const closed = await say(true, () => proposals.accept(proposal, { kind: 'log', value }))
    if (closed) onaccepted?.(closed)
  }

  function decline(reason: DeclineReason | null) {
    return say(false, () => proposals.decline(proposal, reason))
  }

  function toggleReasons(e: MouseEvent) {
    e.stopPropagation()
    if (choosing) menu.close()
    else menu.show(e, declineItems(decline), reasons)
  }
</script>

<div
  class="ghost proposal"
  class:compact
  style:--ghost-color={color ?? 'var(--accent)'}
  data-proposal={proposal.id}
  data-kind={proposal.kind}
  title={proposal.why || proposal.caption}
  out:slide={leaving(compact ? null : hold)}
>
  {#if !compact}
    <span class="spark" class:done={answer === 'yes'} title="Suggested by Jatayu">
      <Icon name={answer === 'yes' ? 'tick' : 'sparkle'} size={14} />
    </span>
  {/if}
  <div class="body">
    {#if open}
      <button class="open" onclick={open} aria-label="Open suggestion: {proposal.caption}">
        {#if children}{@render children()}{:else}{proposal.caption}{/if}
      </button>
    {:else}
      <span class="caption">
        {#if children}{@render children()}{:else}{proposal.caption}{/if}
      </span>
    {/if}
    {#if !compact}
      <span class="why"
        >{#if kind}<span class="kind">{kind}</span>{/if}{proposal.why || 'Suggested'}</span
      >
    {/if}
  </div>

  <!-- `choosing`, not `open`: `.open` is the title button's class, and its
       faded, clipped look would land here too. -->
  <div class="answers" class:choosing class:several={choices.length > 1}>
    {#each choices as c (c.itemId)}
      <button
        class="yes"
        disabled={busy}
        onclick={(e) => acceptAs(e, c.itemId)}
        aria-label="It was {c.name}"
      >
        {#if compact}<Icon name="tick" size={13} />{/if}
        {c.name}
      </button>
    {:else}
      {#if draftId}
        <button class="yes" onclick={openDraft} aria-label="Open the draft to check and send it">
          <Icon name="eye" size={compact ? 13 : 15} />
        </button>
      {:else}
        <button class="yes" disabled={busy} onclick={accept} aria-label="Accept suggestion">
          <Icon name="tick" size={compact ? 13 : 15} />
        </button>
      {/if}
    {/each}
    <button
      class="no"
      disabled={busy}
      data-menu-trigger
      onclick={toggleReasons}
      aria-label="Dismiss suggestion"
      aria-haspopup="menu"
      aria-expanded={choosing}
    >
      {#if compact || choices.length <= 1}<Icon
          name="close"
          size={compact ? 13 : 15}
        />{:else}{choices.length > 2 ? 'None of them' : 'Neither'}{/if}
    </button>
  </div>
</div>

<style>
  /* What the assistant suggests, as a row among rows: its spark where a task
     has its ring, the words at full strength, the reason under them, and two
     quiet answers. It was a dashed, tinted box with a pill and two outlined
     buttons in it, which made the one thing on a page that is not real yet
     the loudest thing on it. */
  .ghost {
    position: relative;
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
    min-width: 0;
    padding: 6px 0;
    color: var(--fg);
    font-size: var(--text-base);
    line-height: var(--leading-snug);
  }
  .spark {
    flex: none;
    align-self: flex-start;
    display: grid;
    margin-top: 3px;
    color: var(--wing-ink);
  }
  .spark.done {
    color: var(--accent);
  }
  .body {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .caption,
  .open {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  .open {
    border: none;
    background: none;
    padding: 0;
    font: inherit;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }
  .ghost:not(.compact) .open:hover {
    text-decoration: underline;
    text-decoration-color: var(--fg-faint);
    text-underline-offset: 3px;
  }
  .why {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .kind {
    margin-right: var(--sp-2);
    color: var(--fg-muted);
    font-weight: 500;
  }
  /* A tick and a cross: two answers said in the width of one word, so the
     words being answered have the row. */
  .answers {
    display: flex;
    flex: none;
    align-self: flex-start;
    gap: 2px;
  }
  .answers > button {
    display: grid;
    place-items: center;
    width: var(--ctl-sm);
    height: var(--ctl-sm);
    border-radius: 50%;
    color: var(--fg-subtle);
    font: inherit;
    font-size: var(--text-sm);
    font-weight: 500;
    white-space: nowrap;
    cursor: pointer;
  }
  .answers > button.yes {
    background: var(--bg-active);
    color: var(--fg);
  }
  .answers > button:hover:not(:disabled) {
    background: color-mix(in oklab, var(--fg) 12%, transparent);
    color: var(--fg);
  }
  .answers > button.yes:hover:not(:disabled) {
    background: var(--accent);
    color: var(--fg-on-accent);
  }
  .answers > button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  /* Several to choose between -- which Rafa -- are named, on a line of their
     own under the question. */
  .ghost:has(.several) {
    flex-wrap: wrap;
  }
  .ghost:has(.several) .body {
    flex-basis: calc(100% - 22px);
  }
  .answers.several {
    flex: 1 1 100%;
    flex-wrap: wrap;
    margin-left: 22px;
  }
  .answers.several > button {
    width: auto;
    padding: 0 var(--sp-3);
    border-radius: var(--radius-pill);
  }

  /* A block on the time grid, or a chip on a row: outlined, not filled, in
     the colour it would have -- the way a calendar draws what is not yet
     agreed. It is often one lane of several, and two buttons side by side
     would fill it and hide what it is; so the words have the whole width, and
     the answers float over its far corner only while the pointer or the
     keyboard is on it -- or while its reasons are open. */
  .ghost.compact {
    align-items: flex-start;
    height: 100%;
    box-sizing: border-box;
    padding: 2px var(--sp-1);
    border: 1px solid color-mix(in oklab, var(--ghost-color) 55%, transparent);
    border-radius: var(--radius-sm);
    background: var(--bg-raised);
    color: var(--fg-muted);
    font-size: var(--text-xs);
  }
  /* Stacked, the way a real block on the grid reads: time, then title. */
  .compact .caption,
  .compact .open {
    display: flex;
    flex-direction: column;
    width: 100%;
  }
  .compact .caption > :global(*),
  .compact .open > :global(*) {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .compact .answers {
    position: absolute;
    right: 2px;
    bottom: 2px;
    border-radius: var(--radius-pill);
    background: var(--bg-raised);
    opacity: 0;
    pointer-events: none;
    transition: opacity var(--fast) var(--ease);
  }
  .compact .answers > button {
    width: 22px;
    height: 22px;
    padding: 0;
    justify-content: center;
  }
  .ghost.compact:hover .answers,
  .ghost.compact:focus-within .answers,
  .compact .answers.choosing {
    opacity: 1;
    pointer-events: auto;
  }

  /* A phone: the same row, its answers at a size a finger can hit. */
  :global([data-phone]) .ghost:not(.compact) .answers {
    gap: var(--sp-1);
  }
  :global([data-phone]) .ghost:not(.compact) .answers > button {
    height: 36px;
    min-width: 36px;
  }
  /* The title is the way into the record: a row to press, not a line of text. */
  :global([data-phone]) .ghost:not(.compact) .open {
    position: relative;
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }
  :global([data-phone]) .compact .answers > button {
    width: 30px;
    height: 30px;
  }
</style>
