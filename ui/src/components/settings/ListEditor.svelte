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
    nested = false,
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
    /** Inside another form: Enter adds here and does not send that one. */
    nested?: boolean
  } = $props()

  const id = $props.id()
  let typed = $state('')
  let problem = $state<string | null>(null)
  let adding = $state(false)

  function enter(e: KeyboardEvent) {
    if (!nested || e.key !== 'Enter' || e.isComposing) return
    void submit(e)
  }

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
    <svelte:element
      this={nested ? 'div' : 'form'}
      role={nested ? 'group' : undefined}
      class="set-inline"
      onsubmit={submit}
    >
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
        onkeydown={enter}
      />
      <button
        class="btn btn-outline"
        type={nested ? 'button' : 'submit'}
        disabled={busy || adding || !typed.trim()}
        onclick={nested ? submit : undefined}
      >
        {add}
      </button>
    </svelte:element>
    {#if problem}<p class="set-problem" {id} role="alert">{problem}</p>{/if}
  </div>
{/if}
