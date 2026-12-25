<script lang="ts">
  // Who to keep in touch with: everybody on the Contacts shelf without a
  // circle, each with one to choose. A phone's address book is hundreds of
  // people, so this is where the few who matter are picked out without opening
  // a card for each. Saved as each is chosen, and the row stays where it is so
  // that a slip can be put right. See docs/plans/phone-contacts.md.

  import { api } from '../../lib/api'
  import { errorMessage } from '../../lib/errors'
  import { plural } from '../../lib/format'
  import {
    circleOptions,
    isContactShelf,
    personLine,
    personMatches,
    unchosen,
  } from '../../lib/library/keepintouch'
  import { library } from '../../lib/library/library.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { focusOnMount } from '../../lib/ui/focus'
  import type { Item, ItemId, KeepInTouchSettings } from '../../lib/types'
  import EmptyState from '../ui/EmptyState.svelte'
  import Loading from '../ui/Loading.svelte'
  import Sheet from '../ui/Sheet.svelte'

  let { onclose }: { onclose: () => void } = $props()

  /** As many rows as are drawn at once: a search finds the rest, and three
   *  thousand menus would take the page seconds to lay out. */
  const SHOWN = 200

  /** Read once, when the dialog opens, so that a row does not leave the list
   *  from under the finger that just chose its circle. */
  let people = $state.raw<Item[] | null>(null)
  let settings = $state.raw<KeepInTouchSettings | null>(null)
  let chosen = $state<Record<ItemId, string>>({})
  let query = $state('')
  let problem = $state<string | null>(null)

  async function load() {
    try {
      // What was typed into a card a moment ago is written before it is read.
      await library.flush()
      const shelf = (await api.kinds()).find(isContactShelf)
      const [items, status] = await Promise.all([
        shelf ? api.items({ kindId: shelf.id, limit: null }) : Promise.resolve([]),
        api.keepInTouch().catch(() => null),
      ])
      settings = status?.settings ?? null
      people = unchosen(items)
    } catch (e) {
      problem = errorMessage(e)
      people = []
    }
  }
  void load()

  const options = $derived(circleOptions(settings?.circles ?? []))
  const found = $derived((people ?? []).filter((p) => personMatches(p, query)))
  const count = $derived(Object.values(chosen).filter(Boolean).length)

  /** One save at a time, so that two choices for one person cannot cross. */
  let queue: Promise<void> = Promise.resolve()

  function choose(id: ItemId, circle: string): Promise<void> {
    const before = chosen[id] ?? ''
    chosen[id] = circle
    problem = null
    queue = queue.then(async () => {
      try {
        // The card as it is now: a phone's sync may have filled it in since.
        const item = await api.item(id)
        const facts = { ...item.facts }
        if (circle) facts.circle = circle
        else delete facts.circle
        await api.saveItems([{ ...item, facts, updatedAt: new Date().toISOString() }])
      } catch (e) {
        chosen[id] = before
        problem = errorMessage(e)
      }
    })
    return queue
  }

  async function done() {
    // What was chosen is written before whoever opened this counts again.
    await queue
    onclose()
    await library.changedElsewhere()
  }
</script>

<Sheet title="Choose who to keep in touch with" size="medium" onclose={done} onsubmit={done}>
  {#if people === null}
    <Loading centred />
  {:else}
    {#if settings && !settings.enabled}
      <p class="hint">Keep in touch is off, so nobody is suggested yet.</p>
    {/if}
    {#if problem}<p class="set-problem" role="alert">{problem}</p>{/if}
    {#if people.length === 0}
      {#if !problem}
        <EmptyState lead="Everybody in Contacts has a circle." symbol={null} centred={false} />
      {/if}
    {:else}
      <input
        class="field search"
        type="search"
        placeholder="Search by name, company or email"
        aria-label="Search people"
        bind:value={query}
        use:focusOnMount={!phone.on}
      />
      <ul>
        {#each found.slice(0, SHOWN) as person (person.id)}
          {@const line = personLine(person)}
          <li class:marked={!!chosen[person.id]}>
            <span class="who">
              <span class="name">{person.title}</span>
              {#if line}<span class="line">{line}</span>{/if}
            </span>
            <select
              class="field"
              aria-label={`Circle for ${person.title}`}
              value={chosen[person.id] ?? ''}
              onchange={(e) => void choose(person.id, e.currentTarget.value)}
            >
              <option value="">No circle</option>
              {#each options as option (option.value)}
                <option value={option.value}>{option.label}</option>
              {/each}
            </select>
          </li>
        {/each}
      </ul>
      {#if found.length === 0}
        <p class="hint">Nobody matches “{query.trim()}”.</p>
      {:else if found.length > SHOWN}
        <p class="hint">Search to find the rest of {plural(found.length, 'person', 'people')}.</p>
      {/if}
    {/if}
  {/if}
  {#snippet footer()}
    <span class="hint" role="status">{count} chosen</span>
    <span class="spacer"></span>
    <button type="button" class="btn btn-primary" onclick={() => void done()}>Done</button>
  {/snippet}
</Sheet>

<style>
  .search {
    width: 100%;
  }
  ul {
    margin: var(--sp-3) 0 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--sp-2) var(--sp-3);
    min-height: 44px;
    padding: var(--sp-2);
    /* Off the screen is not laid out: two hundred menus open quickly. */
    content-visibility: auto;
    contain-intrinsic-size: auto 52px;
  }
  li + li {
    border-top: 1px solid var(--border);
  }
  li.marked {
    background: var(--bg-active);
  }
  .who {
    display: flex;
    flex-direction: column;
    flex: 1 1 12ch;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .line {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  /* Beside the name, on a phone too: an address book is a long list. */
  select {
    flex: none;
    width: 14rem;
    max-width: 100%;
  }
  :global([data-phone]) select {
    width: 10rem;
    min-height: 44px;
  }
</style>
