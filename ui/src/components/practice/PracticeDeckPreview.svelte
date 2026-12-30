<!--
  What is in a deck before any of it is kept: its name, which decks and
  columns come, a few cards as they will be asked, and what comes with them or
  cannot. The sheet around it asks for the preview again when a choice changes.
-->
<script lang="ts">
  import { humanBytes, plural, pluralWord } from '../../lib/format'
  import type {
    PracticeDeckColumns,
    PracticeDeckLeftOut,
    PracticeDeckPreview,
  } from '../../lib/types'
  import PracticeContentView from './PracticeContentView.svelte'

  let {
    preview,
    name = $bindable(),
    excluded,
    onexclude,
    columns,
    oncolumns,
  }: {
    preview: PracticeDeckPreview
    name: string
    /** The decks that are not ticked, by name. */
    excluded: string[]
    onexclude: (excluded: string[]) => void
    /** A table's columns as chosen, which the preview may not have caught up with. */
    columns: PracticeDeckColumns | null
    oncolumns: (columns: PracticeDeckColumns) => void
  } = $props()

  /** The most decks drawn: a shared collection can hold thousands. */
  const DRAWN = 200
  const SHOWN_ROWS = 5

  const LEFT_OUT: Record<PracticeDeckLeftOut, [string, string]> = {
    occlusion: ['card that hides part of a picture', 'cards that hide part of a picture'],
    blank: ['card with nothing on one side', 'cards with nothing on one side'],
    halfRow: ['row with only one side', 'rows with only one side'],
    missingMedia: [
      'picture or sound missing from the file',
      'pictures or sounds missing from the file',
    ],
    otherMedia: [
      'picture or sound of a kind that can’t be shown',
      'pictures or sounds of a kind that can’t be shown',
    ],
    remoteMedia: [
      'picture that would have been fetched from the internet',
      'pictures that would have been fetched from the internet',
    ],
  }

  let search = $state('')
  const found = $derived.by(() => {
    const wanted = search.trim().toLowerCase()
    return wanted
      ? preview.decks.filter((d) => d.name.toLowerCase().includes(wanted))
      : preview.decks
  })

  function tick(deck: string, on: boolean) {
    onexclude(on ? excluded.filter((d) => d !== deck) : [...excluded, deck])
  }

  const table = $derived(preview.table)
  const chosen = $derived(columns ?? table?.columns ?? null)
  const width = $derived(table ? Math.max(0, ...table.rows.map((r) => r.length)) : 0)
  const places = $derived(Array.from({ length: width }, (_, i) => i))

  function columnName(i: number): string {
    const first = table?.rows[0]?.[i]?.trim() ?? ''
    const short = first.length > 24 ? `${first.slice(0, 24)}…` : first
    return short ? `Column ${i + 1}: ${short}` : `Column ${i + 1}`
  }

  /** Choosing the column the other side has swaps the two. */
  function choose(side: 'front' | 'back', at: number) {
    if (!chosen) return
    const other = side === 'front' ? 'back' : 'front'
    const next = { ...chosen, [side]: at }
    if (chosen[other] === at) next[other] = chosen[side]
    oncolumns(next)
  }

  const media = $derived(
    [
      preview.pictures > 0 && plural(preview.pictures, 'picture'),
      preview.sounds > 0 && plural(preview.sounds, 'sound'),
    ]
      .filter(Boolean)
      .join(' and '),
  )

  function mediaOf(pictures: number, sounds: number): string {
    return [pictures > 0 && plural(pictures, 'picture'), sounds > 0 && plural(sounds, 'sound')]
      .filter(Boolean)
      .join(', ')
  }
</script>

<label>
  <span class="field-label">Name</span>
  <input class="field" bind:value={name} autocomplete="off" />
</label>

<p class="total" role="status">{plural(preview.cards, 'card')}</p>

{#if preview.tooMany}
  <p class="error" role="alert">At most 10,000 cards at once: choose some of the decks.</p>
{/if}

{#if preview.decks.length > 1}
  <fieldset>
    <legend class="field-label">Decks</legend>
    {#if preview.decks.length > 12}
      <input
        class="field"
        type="search"
        placeholder="Search the decks"
        aria-label="Search the decks"
        bind:value={search}
      />
    {/if}
    <button
      type="button"
      class="btn btn-sm btn-outline all"
      onclick={() => onexclude(excluded.length ? [] : preview.decks.map((d) => d.name))}
    >
      {excluded.length ? 'Check all' : 'Uncheck all'}
    </button>
    <ul class="decks">
      {#each found.slice(0, DRAWN) as deck (deck.name)}
        <li>
          <label class="check-row">
            <input
              type="checkbox"
              checked={!excluded.includes(deck.name)}
              onchange={(e) => tick(deck.name, e.currentTarget.checked)}
            />
            <span>{deck.name} <small>{plural(deck.cards, 'card')}</small></span>
          </label>
        </li>
      {/each}
    </ul>
    {#if found.length > DRAWN}
      <p class="hint">
        The first {DRAWN} of {found.length.toLocaleString()} are shown. Search to find others.
      </p>
    {/if}
  </fieldset>
{/if}

{#if table && chosen}
  <div class="columns">
    <label>
      <span class="field-label">Question</span>
      <select
        class="field"
        value={chosen.front}
        onchange={(e) => choose('front', Number(e.currentTarget.value))}
      >
        {#each places as i (i)}<option value={i}>{columnName(i)}</option>{/each}
      </select>
    </label>
    <label>
      <span class="field-label">Answer</span>
      <select
        class="field"
        value={chosen.back}
        onchange={(e) => choose('back', Number(e.currentTarget.value))}
      >
        {#each places as i (i)}<option value={i}>{columnName(i)}</option>{/each}
      </select>
    </label>
    <button
      type="button"
      class="btn btn-outline"
      onclick={() => oncolumns({ ...chosen, front: chosen.back, back: chosen.front })}
    >
      Swap
    </button>
  </div>
  <div class="rows">
    <table>
      <tbody>
        {#each table.rows.slice(0, SHOWN_ROWS) as row, r (r)}
          <tr>
            {#each places as i (i)}
              <td class:used={i === chosen.front || i === chosen.back}>{row[i] ?? ''}</td>
            {/each}
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/if}

{#if preview.sample.length > 0}
  <div>
    <span class="field-label">How they will be asked</span>
    <ul class="sample">
      {#each preview.sample as card, i (i)}
        <li>
          <PracticeContentView content={{ text: card.front }} compact />
          <div class="answer"><PracticeContentView content={{ text: card.back }} compact /></div>
          {#if card.pictures > 0 || card.sounds > 0}
            <small>{mediaOf(card.pictures, card.sounds)}</small>
          {/if}
        </li>
      {/each}
    </ul>
  </div>
{/if}

<ul class="facts">
  {#if media}<li>{media}, {humanBytes(preview.mediaBytes)}</li>{/if}
  {#if preview.begun > 0}
    <li>
      {plural(preview.begun, 'card')}
      {pluralWord(preview.begun, 'keeps', 'keep')} what you know of
      {pluralWord(preview.begun, 'it', 'them')}, and when each is due
    </li>
  {/if}
  {#if preview.away > 0}
    <li>
      {preview.away.toLocaleString()}
      {pluralWord(preview.away, 'is', 'are')} suspended in Anki and
      {pluralWord(preview.away, 'comes', 'come')} put away
    </li>
  {/if}
  {#if preview.again}
    <li>
      {preview.again.fresh.toLocaleString()} new, {preview.again.changed.toLocaleString()} with new words,
      {preview.again.same.toLocaleString()} the same
    </li>
  {/if}
</ul>

{#if preview.leftOut.length > 0}
  <div>
    <span class="field-label">What can’t come</span>
    <ul class="facts">
      {#each preview.leftOut as left (left.what)}
        <li>{plural(left.count, ...LEFT_OUT[left.what])}</li>
      {/each}
    </ul>
  </div>
{/if}

<style>
  .total {
    margin: 0;
    font-weight: 600;
  }
  .error,
  .hint {
    margin: 0;
  }
  fieldset {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
    margin: 0;
    padding: 0;
    border: none;
  }
  .all {
    align-self: flex-start;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .decks {
    max-height: 240px;
    overflow-y: auto;
  }
  .decks .check-row {
    padding: var(--sp-1) 0;
  }
  .decks span {
    overflow-wrap: anywhere;
  }
  .decks small,
  .sample small {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .columns {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--sp-3);
  }
  .columns label {
    flex: 1;
    min-width: 160px;
  }
  .rows {
    overflow-x: auto;
  }
  table {
    min-width: 100%;
    border-collapse: collapse;
    font-size: var(--text-sm);
  }
  td {
    max-width: 220px;
    padding: var(--sp-1) var(--sp-2);
    overflow: hidden;
    border-bottom: 1px solid var(--border);
    color: var(--fg-subtle);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  td.used {
    color: var(--fg);
  }
  .sample li {
    padding: var(--sp-2) 0;
    border-bottom: 1px solid var(--border);
    overflow-wrap: anywhere;
  }
  .answer {
    color: var(--fg-muted);
  }
  .facts {
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .facts:empty {
    display: none;
  }
  :global([data-phone]) .decks .check-row {
    min-height: 44px;
    align-items: center;
  }
  :global([data-phone]) .all,
  :global([data-phone]) .columns .btn {
    min-height: 44px;
  }
</style>
