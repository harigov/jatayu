<script lang="ts" generics="T">
  // A short list of things typed in one by one -- safe websites, pronunciations
  // -- each saved as it is added and as it is taken away.

  import type { Snippet } from 'svelte'

  let {
    label,
    items,
    key,
    name,
    empty,
    placeholder,
    add = 'Add',
    busy = false,
    onadd,
    onremove,
    item: row,
    form,
  }: {
    /** What the list is of, for a screen reader: "Safe websites". */
    label: string
    items: readonly T[]
    key: (item: T) => string
    /** An item's name: what is drawn, and what Remove says it removes. */
    name: (item: T) => string
    /** Said when there are none. */
    empty?: string
    placeholder?: string
    add?: string
    busy?: boolean
    /** Add what was typed. Answers what was wrong with it, or null. */
    onadd?: (typed: string) => Promise<string | null>
    onremove: (item: T) => unknown
    /** An item drawn some other way than by its name. */
    item?: Snippet<[T]>
    /** A form of its own, for an item of more than one part. */
    form?: Snippet
  } = $props()

  const id = $props.id()
  let typed = $state('')
  let problem = $state<string | null>(null)
  let adding = $state(false)

  async function submit(e: Event) {
    e.preventDefault()
    if (!onadd || !typed.trim() || adding) return
    adding = true
    try {
      problem = await onadd(typed.trim())
      if (problem === null) typed = ''
    } finally {
      adding = false
    }
  }
</script>

{#if items.length > 0}
  <ul class="set-list" aria-label={label}>
    {#each items as item (key(item))}
      <li>
        <span class="set-item"
          >{#if row}{@render row(item)}{:else}{name(item)}{/if}</span
        >
        <button
          type="button"
          class="btn btn-sm btn-ghost-danger"
          disabled={busy}
          aria-label="Remove {name(item)}"
          onclick={() => void onremove(item)}>Remove</button
        >
      </li>
    {/each}
  </ul>
{:else if empty}
  <p class="set-pad set-empty">{empty}</p>
{/if}
{#if form}{@render form()}{:else if onadd}
  <div class="set-pad">
    <form class="set-inline" onsubmit={submit}>
      <input
        class="field"
        type="text"
        aria-label="{add}: {label}"
        aria-describedby={problem ? id : undefined}
        {placeholder}
        autocomplete="off"
        spellcheck="false"
        bind:value={typed}
        oninput={() => (problem = null)}
      />
      <button class="btn btn-outline" type="submit" disabled={busy || adding || !typed.trim()}>
        {add}
      </button>
    </form>
    {#if problem}<p class="set-problem" {id} role="alert">{problem}</p>{/if}
  </div>
{/if}
