<script lang="ts">
  // Writing a card in HTML and CSS, with the card itself beside it as it will
  // look on the page. See docs/plans/custom-cards.md.
  //
  // The preview is cleaned by the service, by the rules a saved card is drawn
  // by, and what those rules left out is said under it. The same frame draws
  // both. A new card starts from one of a few (`card-starters.ts`), or is
  // described to Jatayu, who writes it and puts it on the page.

  import { api } from '../../lib/api'
  import { agent } from '../../lib/assistant/agent.svelte'
  import {
    altOf,
    pictureAt,
    pictureTag,
    startFrom,
    STARTERS,
    type Picture,
    type Starter,
  } from '../../lib/boards/card-starters'
  import { customCards, type CustomCardDraft } from '../../lib/boards/custom-cards.svelte'
  import { APPS, type Section } from '../../lib/apps'
  import { askAssistant } from '../../lib/goals/plan-actions'
  import { errorMessage } from '../../lib/state.svelte'
  import { debounce } from '../../lib/store/debounce'
  import { latest } from '../../lib/store/latest'
  import { focusOnMount } from '../../lib/ui/focus'
  import type { CustomCardId, CustomCardTry, FileEntry } from '../../lib/types'
  import CustomFrame from '../cards/CustomFrame.svelte'
  import FilePicker from '../files/FilePicker.svelte'
  import Segmented from '../ui/Segmented.svelte'
  import Sheet from '../ui/Sheet.svelte'

  const {
    id,
    page,
    onsaved,
    onclose,
  }: {
    /** The card to change, or null to make one. */
    id: CustomCardId | null
    /** The page this was opened from: an app's, or Home (`null`). */
    page: Section | null
    onsaved: (id: CustomCardId) => void
    onclose: () => void
  } = $props()

  const uid = $props.id()

  // The sheet is made again each time it is opened, so these are read once.
  // svelte-ignore state_referenced_locally
  const kept = customCards.get(id)?.card ?? null
  const first: CustomCardDraft = kept
    ? { id: kept.id, name: kept.name, html: kept.html, heading: kept.heading }
    : { id: null, heading: false, ...startFrom('quote', null) }

  let starter = $state<Starter>('quote')
  let name = $state(first.name)
  let html = $state(first.html)
  let heading = $state(first.heading)

  let saving = $state(false)
  let problem = $state<string | null>(null)

  /** What was there when it was last filled in, to know what is worth keeping. */
  let filled = $state.raw({ name: first.name, html: first.html })
  const written = $derived(name !== filled.name || html !== filled.html)
  const changed = $derived(written || heading !== first.heading)
  const ready = $derived(!saving && name.trim() !== '')

  // ── Starting ─────────────────────────────────────────────────────────

  type Written = Pick<CustomCardDraft, 'name' | 'html'>
  /** What was written over a starter, so going to look at another loses nothing. */
  const drafts = new Map<Starter, { now: Written; filled: Written }>()

  function fill(from: Starter, now: Written, with_: Written) {
    if (written && from !== starter) drafts.set(starter, { now: { name, html }, filled })
    starter = from
    name = now.name
    html = now.html
    filled = with_
    cursor = null
  }

  function start(from: Starter, picture: Picture | null = null) {
    const with_ = startFrom(from, picture)
    fill(from, with_, with_)
  }

  function choose(from: Starter) {
    if (from === starter) {
      // Another picture may be wanted; the words that are there are these.
      if (from === 'picture') picking = 'start'
      return
    }
    const before = drafts.get(from)
    drafts.delete(from)
    if (before) fill(from, before.now, before.filled)
    else if (from === 'picture') picking = 'start'
    else start(from)
  }

  // ── Pictures ─────────────────────────────────────────────────────────

  /** Choosing a picture: to start from, or to put where the cursor is. */
  let picking = $state<'start' | 'insert' | null>(null)
  /** The picture last started from. */
  let startedWith: Picture | null = null
  /** Where in the HTML the cursor last was. Null puts a picture at its end. */
  let cursor: { from: number; to: number } | null = null

  function remember(e: Event) {
    const { selectionStart, selectionEnd } = e.currentTarget as HTMLTextAreaElement
    cursor = { from: selectionStart, to: selectionEnd }
  }

  function chose([file]: FileEntry[]) {
    const why = picking
    picking = null
    if (!file) return
    const picture: Picture = { id: file.id, alt: altOf(file.name) }
    if (why === 'start') {
      const was = startedWith
      startedWith = picture
      if (starter !== 'picture' || !written) return start('picture', picture)
      // Another picture for a card that has been written on since: that
      // picture, and nothing else of it.
      if (was && html.includes(was.id)) {
        html = html.replaceAll(pictureTag(was), pictureTag(picture)).replaceAll(was.id, picture.id)
        return
      }
    }
    const { from, to } = cursor ?? { from: html.length, to: html.length }
    html = html.slice(0, from) + pictureAt(html, from, picture) + html.slice(to)
    cursor = null
  }

  // ── The preview ──────────────────────────────────────────────────────

  let drawn = $state.raw<CustomCardTry | null>(null)
  const turn = latest()
  async function draw(html: string) {
    const token = turn.next()
    try {
      const answer = await api.drawCustomCard(html)
      if (turn.isCurrent(token)) drawn = answer
    } catch (e) {
      if (turn.isCurrent(token)) problem = errorMessage(e)
    }
  }
  const drawSoon = debounce((html: string) => void draw(html), 300)
  void draw(first.html)
  let seen = first.html
  $effect(() => {
    // Not the first time: that one is drawn at once, above.
    if (html === seen) return
    seen = html
    drawSoon.call(html)
  })

  // ── Keeping it ───────────────────────────────────────────────────────

  /** The card as this began from, to know one changed since: on another device,
   *  or by Jatayu. Moved on once it has been said. */
  let from = kept?.updatedAt ?? null

  async function save(): Promise<CustomCardId | null> {
    if (saving) return null
    if (name.trim() === '') {
      problem = 'Give the card a name first.'
      return null
    }
    const now = customCards.get(id)?.card.updatedAt ?? null
    if (now !== null && now !== from) {
      from = now
      problem =
        'This card was changed somewhere else since you opened it. Save again to keep yours, or press Cancel to keep the other.'
      return null
    }
    saving = true
    problem = null
    try {
      const saved = await customCards.save({ id, name: name.trim(), html, heading })
      return saved.card.id
    } catch (e) {
      problem = errorMessage(e)
      return null
    } finally {
      saving = false
    }
  }

  async function done() {
    const at = await save()
    if (at) onsaved(at)
  }

  async function remove() {
    if (id && (await customCards.remove(id))) onclose()
  }

  // ── Asking Jatayu ────────────────────────────────────────────────────

  let wish = $state('')
  const where = $derived(page === null ? 'Home' : `the ${APPS[page].label} page`)

  async function ask() {
    const want = wish.trim()
    if (!want || saving) return
    // What was written here is what is to be changed, kept or not until now.
    if (changed && !(await save())) return
    const mine = `my custom card “${name.trim()}”`
    const request = id
      ? `Change ${mine}: ${want}`
      : changed
        ? `Change ${mine} and put it on ${where}: ${want}`
        : `Make a custom card and put it on ${where}: ${want}`
    // Last: what this was opened with goes with it.
    onclose()
    void askAssistant(request, 'new')
  }
</script>

{#if picking}
  <!-- On its own, and not inside the sheet, whose transform would hold it. -->
  <FilePicker title="Choose a picture" pictures onchoose={chose} onclose={() => (picking = null)} />
{:else}
  <Sheet
    title={id ? 'Edit card' : 'New custom card'}
    size="large"
    scrimCloses={!changed}
    {onclose}
    onsubmit={done}
  >
    {#if agent.supported}
      <form
        class="ask"
        onsubmit={(e) => {
          e.preventDefault()
          void ask()
        }}
      >
        <input
          class="field"
          aria-label={id ? 'What to change' : 'What to make'}
          placeholder={id
            ? 'Describe a change, such as “larger, on a dark background”'
            : 'Describe it, such as “a line of Rumi each day over a sunset”'}
          bind:value={wish}
        />
        <button class="btn btn-outline" disabled={!wish.trim() || saving}>Ask Jatayu</button>
      </form>
    {/if}

    {#if !id}
      <div class="start">
        <span class="field-label" id="{uid}-start">Or start from</span>
        <Segmented
          value={starter}
          options={STARTERS}
          onchange={choose}
          labelledby="{uid}-start"
          type="button"
        />
      </div>
    {/if}

    <div class="halves">
      <div class="write">
        <label>
          <span class="field-label">Name</span>
          <input class="field" maxlength="80" bind:value={name} use:focusOnMount />
        </label>
        <label class="check-row">
          <input type="checkbox" bind:checked={heading} />
          <span>Show the name on the card</span>
        </label>
        <label>
          <span class="field-label">HTML</span>
          <textarea
            class="field code"
            rows="14"
            spellcheck="false"
            autocapitalize="off"
            autocomplete="off"
            bind:value={html}
            onblur={remember}
          ></textarea>
        </label>
        <button
          type="button"
          class="btn btn-sm btn-outline insert"
          onclick={() => (picking = 'insert')}
        >
          Insert picture…
        </button>
      </div>

      <div class="look">
        <span class="field-label">Preview</span>
        <div class="preview">
          {#if heading}<h3>{name.trim() || 'Custom card'}</h3>{/if}
          {#if drawn}
            <CustomFrame name="Preview" body={drawn.body} style={drawn.style} />
          {/if}
        </div>
        {#if drawn && drawn.problems.length > 0}
          <ul class="problems" role="status">
            {#each drawn.problems as line (line)}<li>{line}</li>{/each}
          </ul>
        {:else}
          <p class="hint">
            CSS goes in a &lt;style&gt;. Scripts, links and pictures from the internet don’t work in
            a card.
          </p>
        {/if}
      </div>
    </div>

    {#if problem}<p class="error" role="alert">{problem}</p>{/if}

    {#snippet footer()}
      {#if id}
        <button class="btn btn-ghost-danger" disabled={saving} onclick={remove}>Delete</button>
      {/if}
      <span class="spacer"></span>
      <button class="btn" onclick={onclose}>Cancel</button>
      <button class="btn btn-primary" disabled={!ready} onclick={done}>Save</button>
    {/snippet}
  </Sheet>
{/if}

<style>
  .ask,
  .start {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin-bottom: var(--sp-4);
  }
  .ask .field {
    flex: 1;
    min-width: 0;
  }
  .start .field-label {
    margin: 0;
  }

  .halves {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: var(--sp-5);
  }
  .write {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .code {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    line-height: var(--leading-normal);
    white-space: pre;
    overflow: auto;
    resize: vertical;
    tab-size: 2;
  }
  .insert {
    align-self: flex-start;
  }

  /* In sight while the boxes beside it scroll. */
  .look {
    position: sticky;
    top: 0;
    align-self: start;
    min-width: 0;
  }
  /* As a card on the page is drawn: `WidgetCard`. */
  .preview {
    overflow: hidden;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
  }
  .preview h3 {
    margin: 0;
    padding: var(--sp-4) var(--sp-5) var(--sp-3);
    font-size: var(--text-base);
    font-weight: 600;
  }
  .look .hint {
    margin: var(--sp-2) 0 0;
  }
  .problems {
    display: grid;
    gap: var(--sp-1);
    margin: var(--sp-2) 0 0;
    padding: 0;
    color: var(--warning);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
    list-style: none;
  }

  /* Under 16 pixels an iPhone zooms the page to whatever is typed in. */
  :global([data-phone]) .code {
    font-size: var(--text-md);
  }
  :global([data-phone]) .halves {
    grid-template-columns: minmax(0, 1fr);
  }
  /* What it looks like first: under the boxes it would be off the screen. */
  :global([data-phone]) .look {
    position: static;
    order: -1;
  }
</style>
