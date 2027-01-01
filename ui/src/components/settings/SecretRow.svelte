<script lang="ts">
  // An API key, a token: typed once, never shown again.
  //
  // On its own it has its own Save (`onsave`). Inside a form that has a Save,
  // leave `onsave` out and take what is typed from `oninput`.

  import { untrack } from 'svelte'
  import InfoTip from '../ui/InfoTip.svelte'

  let {
    label = 'API key',
    hint,
    info,
    stored = false,
    storedNote,
    link,
    placeholder,
    disabled = false,
    child = false,
    plain = false,
    value = '',
    onsave,
    oninput,
    onremove,
  }: {
    label?: string
    hint?: string | null
    info?: string | null
    /** One is kept already. */
    stored?: boolean
    /** Said of the one kept: "Ends in 1234", "Shared with Small". */
    storedNote?: string | null
    /** Where to get one. */
    link?: { label: string; onclick: () => unknown }
    placeholder?: string
    disabled?: boolean
    child?: boolean
    /** Kept like a secret and not one, a region or a host name: seen as it
     *  is typed. */
    plain?: boolean
    /** What is typed, for a form that keeps it. */
    value?: string
    /** Answers whether it was taken; the box is emptied when it was. */
    onsave?: (key: string) => Promise<boolean>
    oninput?: (key: string) => unknown
    onremove?: () => unknown
  } = $props()

  const id = $props.id()
  let typed = $state('')
  // A form that kept what was typed while this row was away is still replacing.
  let replacing = $state(untrack(() => stored && !onsave && value !== ''))
  let busy = $state(false)
  const box = $derived(!stored || replacing)

  async function save(e: Event) {
    e.preventDefault()
    if (!onsave || !typed.trim() || busy) return
    busy = true
    try {
      if (await onsave(typed.trim())) {
        typed = ''
        replacing = false
      }
    } finally {
      busy = false
    }
  }
</script>

<div class="set-row stack" class:child class:disabled>
  <div class="set-words">
    <span class="set-name">
      <label for={id}>{label}</label>
      {#if info}<InfoTip text={info} {label} />{/if}
      {#if link && box}
        <button type="button" class="set-textlink end" onclick={() => void link.onclick()}
          >{link.label}</button
        >
      {/if}
    </span>
    {#if hint}<span class="set-hint" id="{id}-hint">{hint}</span>{/if}
  </div>
  {#if stored && !box}
    <div class="set-stored">
      <span>Saved{storedNote ? `. ${storedNote}` : ''}</span>
      <button
        type="button"
        class="btn btn-sm btn-outline"
        {disabled}
        onclick={() => (replacing = true)}
      >
        Replace
      </button>
      {#if onremove}
        <button
          type="button"
          class="btn btn-sm btn-outline btn-ghost-danger"
          {disabled}
          onclick={() => void onremove()}>Remove</button
        >
      {/if}
    </div>
  {:else}
    <form class="set-inline" onsubmit={save}>
      <input
        {id}
        class="field"
        type={plain ? 'text' : 'password'}
        autocomplete={plain ? 'off' : 'new-password'}
        autocapitalize="none"
        spellcheck="false"
        aria-describedby={hint ? `${id}-hint` : undefined}
        {placeholder}
        {disabled}
        value={onsave ? typed : value}
        oninput={(e) => {
          typed = e.currentTarget.value
          oninput?.(typed)
        }}
      />
      {#if onsave}
        <button class="btn btn-outline" type="submit" disabled={disabled || busy || !typed.trim()}>
          {busy ? 'Saving…' : 'Save'}
        </button>
      {/if}
      {#if replacing}
        <button
          type="button"
          class="btn"
          onclick={() => {
            replacing = false
            typed = ''
            oninput?.('')
          }}>Cancel</button
        >
      {/if}
    </form>
  {/if}
</div>
